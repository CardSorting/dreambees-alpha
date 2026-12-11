// [LAYER: INFRASTRUCTURE]
//! Anthropic Claude native provider adapter (`x-api-key` + `anthropic-version: 2023-06-01`,
//! `POST /v1/messages`, and `GET /v1/models` verification).

use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::{json, Value};

use crate::domain::{
    ByokAuthScheme, ByokChannel, ByokVerificationState, ByokVerificationStatus, ByokWireProtocol,
    FabricError,
};
use crate::infrastructure::luna_client::{LunaClient, LunaConsultRequest, LunaConsultResult};
use crate::infrastructure::providers::common::{
    build_luna_user_input, extract_provider_error, parse_luna_advice_text,
    read_bounded_text_with_idle_timeout, DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS,
    LUNA_SYSTEM_INSTRUCTIONS, MAX_PROVIDER_TEXT_RESPONSE_BYTES,
};
use crate::infrastructure::providers::{ByokProviderAdapter, ProviderFuture};
use crate::infrastructure::sunburst_client::SunburstClientConfig;

const ANTHROPIC_API_VERSION: &str = "2023-06-01";

#[derive(Debug, Default)]
pub struct AnthropicProvider;

impl AnthropicProvider {
    pub fn new() -> Self {
        Self
    }
}

impl ByokProviderAdapter for AnthropicProvider {
    fn id(&self) -> &'static str {
        "anthropic"
    }

    fn display_name(&self) -> &'static str {
        "Anthropic Claude"
    }

    fn supported_channels(&self) -> &'static [ByokChannel] {
        &[ByokChannel::Text]
    }

    fn wire_protocol(&self, _channel: ByokChannel) -> ByokWireProtocol {
        ByokWireProtocol::AnthropicMessages
    }

    fn auth_scheme(&self) -> ByokAuthScheme {
        ByokAuthScheme::AnthropicApiKey
    }

    fn verify<'a>(
        &'a self,
        http: &'a reqwest::Client,
        _channel: ByokChannel,
        config: &'a SunburstClientConfig,
    ) -> ProviderFuture<'a, ByokVerificationState> {
        Box::pin(async move {
            let checked_at = Some(Utc::now().to_rfc3339());
            let Some(api_key) = config
                .api_key
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return ByokVerificationState {
                    status: ByokVerificationStatus::InvalidKey,
                    checked_at,
                    latency_ms: Some(0),
                    message: Some("Enter an Anthropic API key (sk-ant-...) to verify.".to_string()),
                    http_status: None,
                    models_count: None,
                    model_found: None,
                    image_model_found: None,
                    luna_model_found: None,
                };
            };

            let endpoint = format!("{}/models", config.base_url.trim_end_matches('/'));
            let started = Instant::now();
            let response = match http
                .get(&endpoint)
                .header("x-api-key", api_key)
                .header("anthropic-version", ANTHROPIC_API_VERSION)
                .timeout(Duration::from_secs(10))
                .send()
                .await
            {
                Ok(resp) => resp,
                Err(err) => {
                    let latency_ms = started.elapsed().as_millis() as u64;
                    return ByokVerificationState {
                        status: ByokVerificationStatus::Unreachable,
                        checked_at,
                        latency_ms: Some(latency_ms),
                        message: Some(format!(
                            "Could not reach Anthropic endpoint {}: {err}",
                            config.base_url
                        )),
                        http_status: None,
                        models_count: None,
                        model_found: None,
                        image_model_found: None,
                        luna_model_found: None,
                    };
                }
            };

            let status = response.status();
            let code = status.as_u16();
            let body_text = read_bounded_text_with_idle_timeout(
                response,
                MAX_PROVIDER_TEXT_RESPONSE_BYTES,
                Duration::from_secs(10),
                "Anthropic verify",
            )
            .await
            .unwrap_or_default();
            let latency_ms = started.elapsed().as_millis() as u64;

            if code == 401 || code == 403 {
                let detail = extract_provider_error(code, &endpoint, &body_text);
                return ByokVerificationState {
                    status: ByokVerificationStatus::InvalidKey,
                    checked_at,
                    latency_ms: Some(latency_ms),
                    message: Some(format!(
                        "Anthropic rejected this x-api-key (HTTP {code}): {detail}"
                    )),
                    http_status: Some(code),
                    models_count: None,
                    model_found: None,
                    image_model_found: None,
                    luna_model_found: None,
                };
            }

            if !status.is_success() {
                let detail = extract_provider_error(code, &endpoint, &body_text);
                return ByokVerificationState {
                    status: if code == 404 || code >= 500 {
                        ByokVerificationStatus::Unreachable
                    } else {
                        ByokVerificationStatus::Error
                    },
                    checked_at,
                    latency_ms: Some(latency_ms),
                    message: Some(detail),
                    http_status: Some(code),
                    models_count: None,
                    model_found: None,
                    image_model_found: None,
                    luna_model_found: None,
                };
            }

            let mut models_count = None;
            let mut model_found = None;
            if let Ok(parsed) = serde_json::from_str::<Value>(&body_text) {
                if let Some(arr) = parsed.get("data").and_then(Value::as_array) {
                    let ids: Vec<&str> = arr
                        .iter()
                        .filter_map(|item| item.get("id").and_then(Value::as_str))
                        .collect();
                    models_count = Some(ids.len());
                    if !ids.is_empty() {
                        model_found = Some(
                            ids.iter()
                                .any(|id| id.eq_ignore_ascii_case(&config.luna_model)),
                        );
                    }
                }
            }

            let summary = match models_count {
                Some(count) => format!(
                    "Anthropic verified in {latency_ms}ms · {count} Claude model{} available.",
                    if count == 1 { "" } else { "s" }
                ),
                None => format!("Anthropic verified in {latency_ms}ms."),
            };

            ByokVerificationState {
                status: ByokVerificationStatus::Verified,
                checked_at,
                latency_ms: Some(latency_ms),
                message: Some(summary),
                http_status: Some(code),
                models_count,
                model_found,
                image_model_found: None,
                luna_model_found: model_found,
            }
        })
    }

    fn consult_text<'a>(
        &'a self,
        http: &'a reqwest::Client,
        config: &'a SunburstClientConfig,
        req: &'a LunaConsultRequest,
    ) -> ProviderFuture<'a, Result<LunaConsultResult, FabricError>> {
        Box::pin(async move {
            let api_key = config.api_key.as_deref().ok_or_else(|| {
                FabricError::BadRequest(
                    "Anthropic API key is not configured (connect one at /settings/byok/text)"
                        .to_string(),
                )
            })?;
            let model = LunaClient::resolve_luna_model_for_config(config);
            let endpoint = format!("{}/messages", config.base_url.trim_end_matches('/'));
            let user_input = build_luna_user_input(req);

            let payload = json!({
                "model": model,
                "max_tokens": 360,
                "system": [{
                    "type": "text",
                    "text": LUNA_SYSTEM_INSTRUCTIONS,
                    "cache_control": { "type": "ephemeral" }
                }],
                "messages": [{
                    "role": "user",
                    "content": user_input
                }]
            });

            let response = http
                .post(&endpoint)
                .header("x-api-key", api_key)
                .header("anthropic-version", ANTHROPIC_API_VERSION)
                .timeout(Duration::from_millis(
                    config.timeout_ms.clamp(5_000, 35_000),
                ))
                .json(&payload)
                .send()
                .await
                .map_err(|e| FabricError::Internal(format!("Anthropic request failed: {e}")))?;

            let status = response.status();
            let body_text = read_bounded_text_with_idle_timeout(
                response,
                MAX_PROVIDER_TEXT_RESPONSE_BYTES,
                Duration::from_millis(DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS),
                "Anthropic",
            )
            .await?;

            if !status.is_success() {
                let err_msg = extract_provider_error(status.as_u16(), &endpoint, &body_text);
                return Err(FabricError::Internal(format!(
                    "Anthropic API error ({model}): {err_msg}"
                )));
            }

            let parsed: Value = serde_json::from_str(&body_text).map_err(|e| {
                FabricError::Internal(format!("invalid JSON from Anthropic ({model}): {e}"))
            })?;

            let text_blocks: Vec<&str> = parsed
                .get("content")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| item.get("text").and_then(Value::as_str))
                        .collect()
                })
                .unwrap_or_default();

            let combined = text_blocks.join("\n");
            if combined.trim().is_empty() {
                return Err(FabricError::Internal(format!(
                    "Anthropic ({model}) returned empty content"
                )));
            }

            let advice = parse_luna_advice_text(&combined);
            let usage = parsed.get("usage");
            let input_tokens = usage
                .and_then(|u| u.get("input_tokens"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let cached_input_tokens = usage
                .and_then(|u| u.get("cache_read_input_tokens"))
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
        })
    }
}
