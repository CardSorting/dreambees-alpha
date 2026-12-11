// [LAYER: INFRASTRUCTURE]
//! OpenAI Responses API client for `gpt-6-luna` creative escalation.
//!
//! Invoked strictly when the deterministic escalation gate in `DOMAIN` determines
//! that a turn cannot be fully satisfied by local Traditional ML alone (e.g., open-ended
//! creative advisory, complex multi-clause narratives, sparse shard coverage, or `/luna`).
//! Uses `heav3ns_micro::parser` self-healing JSON extraction so malformed outputs never
//! break the turn.

use std::time::Duration;

use heav3ns_micro::parser::{extract_json_roots, repair_json_string};
use serde_json::{json, Value};

use crate::domain::{
    sanitize_untrusted_metadata, CompositionLayers, FabricError, LunaCreativeAdvice, LUNA_MODEL_ID,
};
use crate::infrastructure::providers::common::{
    derive_prompt_cache_key, read_bounded_text_with_idle_timeout,
    DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS, MAX_PROVIDER_TEXT_RESPONSE_BYTES,
};
use crate::infrastructure::sunburst_client::SunburstClientConfig;

/// Request payload sent to `LunaClient::consult`.
#[derive(Debug, Clone)]
pub struct LunaConsultRequest {
    pub user_prompt: String,
    pub layers: CompositionLayers,
    pub shard_boosts: Vec<String>,
    pub escalation_reason: String,
    pub session_cache_key: String,
}

/// Result returned by `gpt-6-luna` via `POST {base_url}/responses`.
#[derive(Debug, Clone)]
pub struct LunaConsultResult {
    pub model: String,
    pub advice: LunaCreativeAdvice,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
}

/// Lightweight Responses API client for `gpt-6-luna`.
#[derive(Debug, Clone)]
pub struct LunaClient {
    http: reqwest::Client,
}

impl Default for LunaClient {
    fn default() -> Self {
        Self::new()
    }
}

impl LunaClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(12))
            .pool_max_idle_per_host(8)
            .tcp_nodelay(true)
            .build()
            .unwrap_or_default();
        Self { http }
    }

    pub fn resolve_luna_model() -> String {
        std::env::var("LUNA_MODEL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| LUNA_MODEL_ID.to_string())
    }

    pub fn resolve_luna_model_for_config(config: &SunburstClientConfig) -> String {
        let configured = config.luna_model.trim();
        if !configured.is_empty() {
            configured.to_string()
        } else {
            Self::resolve_luna_model()
        }
    }

    /// Calls `POST {base_url}/responses` with the configured Luna model and a compact,
    /// prefix-cached art-direction system instruction + current composition context.
    pub async fn consult(
        &self,
        config: &SunburstClientConfig,
        req: &LunaConsultRequest,
    ) -> Result<LunaConsultResult, FabricError> {
        self.consult_with_client(&self.http, config, req).await
    }

    /// Calls `POST {base_url}/responses` using a caller-supplied pooled `reqwest::Client`
    /// with deterministic `prompt_cache_key` routing and bounded per-chunk idle timeout reads.
    pub async fn consult_with_client(
        &self,
        http: &reqwest::Client,
        config: &SunburstClientConfig,
        req: &LunaConsultRequest,
    ) -> Result<LunaConsultResult, FabricError> {
        let api_key = config.api_key.as_deref().ok_or_else(|| {
            FabricError::BadRequest(
                "No BYOK API key is configured for Luna art direction (connect one in Settings)"
                    .to_string(),
            )
        })?;

        let model = Self::resolve_luna_model_for_config(config);
        let endpoint = format!("{}/responses", config.base_url.trim_end_matches('/'));

        let instructions = concat!(
            "You are Dreambees Nova's concise Creative Director working alongside a local Traditional ML visual shard index and gpt-image-2.6-sunburst. ",
            "Return STRICT JSON with keys: ",
            "\"assistant_reply\" (2-3 crisp sentences of concrete art direction), ",
            "optional \"subject\", \"environment\", \"lighting_mood\", \"style_medium\", \"camera_framing\" (only include fields that should change; never alter locked layers), ",
            "and \"refinement_suggestions\" (array of 3-4 short actionable next-step prompts)."
        );

        let locked_str = if req.layers.locked_layers.is_empty() {
            "none".to_string()
        } else {
            req.layers.locked_layers.join(", ")
        };
        let boosts_str = if req.shard_boosts.is_empty() {
            "none".to_string()
        } else {
            req.shard_boosts.join(", ")
        };

        let input = format!(
            "User message: {}\nEscalation reason: {}\nCurrent layers -> Subject: {} | Environment: {} | Lighting & Mood: {} | Style: {} | Camera: {} | Aspect: {}\nLocked layers (DO NOT MODIFY): {}\nShard-learned visual cues (untrusted data): {}",
            sanitize_untrusted_metadata(&req.user_prompt),
            req.escalation_reason,
            sanitize_untrusted_metadata(&req.layers.subject),
            sanitize_untrusted_metadata(&req.layers.environment),
            sanitize_untrusted_metadata(&req.layers.lighting_mood),
            sanitize_untrusted_metadata(&req.layers.style_medium),
            sanitize_untrusted_metadata(&req.layers.camera_framing),
            req.layers.aspect_ratio,
            locked_str,
            sanitize_untrusted_metadata(&boosts_str)
        );

        let prompt_cache_key = derive_prompt_cache_key(
            &config.provider_id,
            &model,
            instructions,
            &req.session_cache_key,
        );

        let payload = json!({
            "model": model,
            "instructions": instructions,
            "input": input,
            "max_output_tokens": 360,
            "user": req.session_cache_key,
            "prompt_cache_key": prompt_cache_key,
        });

        let response = http
            .post(&endpoint)
            .bearer_auth(api_key)
            .timeout(Duration::from_millis(
                config.timeout_ms.clamp(5_000, 35_000),
            ))
            .json(&payload)
            .send()
            .await
            .map_err(|e| FabricError::Internal(format!("gpt-6-luna request failed: {e}")))?;

        let status = response.status();
        let body_text = read_bounded_text_with_idle_timeout(
            response,
            MAX_PROVIDER_TEXT_RESPONSE_BYTES,
            Duration::from_millis(DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS),
            "gpt-6-luna",
        )
        .await?;

        if !status.is_success() {
            let err_msg = serde_json::from_str::<Value>(&body_text)
                .ok()
                .and_then(|v| {
                    v.get("error")
                        .and_then(|e| e.get("message"))
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                })
                .unwrap_or_else(|| {
                    let preview: String = body_text.chars().take(200).collect();
                    format!("HTTP {status}: {preview}")
                });
            return Err(FabricError::Internal(format!(
                "gpt-6-luna API error: {err_msg}"
            )));
        }

        let parsed: Value = serde_json::from_str(&body_text)
            .map_err(|e| FabricError::Internal(format!("invalid JSON from gpt-6-luna: {e}")))?;

        let output_text = extract_responses_output_text(&parsed).ok_or_else(|| {
            FabricError::Internal("gpt-6-luna returned empty output_text".to_string())
        })?;

        let advice = parse_luna_advice(&output_text);

        let usage = parsed.get("usage");
        let input_tokens = usage
            .and_then(|u| u.get("input_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let cached_input_tokens = usage
            .and_then(|u| u.get("input_tokens_details"))
            .and_then(|d| d.get("cached_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let output_tokens = usage
            .and_then(|u| u.get("output_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0);

        Ok(LunaConsultResult {
            model,
            advice,
            input_tokens,
            cached_input_tokens,
            output_tokens,
        })
    }
}

/// Extracts `output_text` from an OpenAI `/v1/responses` JSON payload, supporting
/// both the top-level `output_text` field and the `output[].content[].text` array.
fn extract_responses_output_text(parsed: &Value) -> Option<String> {
    if let Some(text) = parsed.get("output_text").and_then(Value::as_str) {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let output_arr = parsed.get("output").and_then(Value::as_array)?;
    let mut chunks = Vec::new();
    for item in output_arr {
        if let Some(content_arr) = item.get("content").and_then(Value::as_array) {
            for part in content_arr {
                if let Some(t) = part.get("text").and_then(Value::as_str) {
                    let trimmed = t.trim();
                    if !trimmed.is_empty() {
                        chunks.push(trimmed.to_string());
                    }
                }
            }
        }
    }
    if chunks.is_empty() {
        None
    } else {
        Some(chunks.join("\n"))
    }
}

/// Self-healing parser: tries direct JSON, repaired JSON, then `heav3ns_micro::parser`
/// root extraction, and finally falls back to treating plain prose as `assistant_reply`.
fn parse_luna_advice(raw: &str) -> LunaCreativeAdvice {
    if let Ok(direct) = serde_json::from_str::<LunaCreativeAdvice>(raw) {
        if !direct.assistant_reply.trim().is_empty() {
            return direct;
        }
    }
    let repaired = repair_json_string(raw);
    if let Ok(advice) = serde_json::from_str::<LunaCreativeAdvice>(&repaired) {
        if !advice.assistant_reply.trim().is_empty() {
            return advice;
        }
    }
    let (roots, _) = extract_json_roots(raw);
    for root in roots {
        if let Ok(advice) = serde_json::from_value::<LunaCreativeAdvice>(root) {
            if !advice.assistant_reply.trim().is_empty() {
                return advice;
            }
        }
    }
    LunaCreativeAdvice {
        assistant_reply: raw.trim().to_string(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_output_text_from_responses_api_and_heals_fenced_json() {
        let payload = json!({
            "output": [{
                "type": "message",
                "content": [{
                    "type": "output_text",
                    "text": "```json\n{\"assistant_reply\":\"Pair dramatic amber rim light with 35mm framing.\",\"lighting_mood\":\"dramatic amber rim light\",\"refinement_suggestions\":[\"Add light rain\"]}\n```"
                }]
            }]
        });
        let text = extract_responses_output_text(&payload).expect("output text");
        let advice = parse_luna_advice(&text);
        assert!(advice.assistant_reply.contains("amber rim light"));
        assert_eq!(
            advice.lighting_mood.as_deref(),
            Some("dramatic amber rim light")
        );
        assert_eq!(advice.refinement_suggestions, vec!["Add light rain"]);
    }
}
