// [LAYER: INFRASTRUCTURE]
//! Shared wire-protocol helpers reused across BYOK provider adapters:
//! OpenAI-compatible `/models`, `/images/generations`, `/responses`, and
//! `/chat/completions`, plus self-healing Luna JSON parsing and PNG persistence.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine as _;
use chrono::Utc;
use heav3ns_micro::parser::{extract_json_roots, repair_json_string};
use serde_json::{json, Value};

use crate::domain::{
    aspect_ratio_to_sunburst_size, sanitize_untrusted_metadata, ByokChannel, ByokVerificationState,
    ByokVerificationStatus, FabricError, LunaCreativeAdvice,
};
use crate::infrastructure::luna_client::{LunaClient, LunaConsultRequest, LunaConsultResult};
use crate::infrastructure::r2_coherence::atomic_write_file;
use crate::infrastructure::sunburst_client::{
    SunburstApiUsage, SunburstClient, SunburstClientConfig, SunburstGenerateRequest,
    SunburstGenerateResult,
};
use crate::plumbing::crypto::sha256_hex;

/// Maximum per-chunk idle window while streaming upstream HTTP response bodies (30s).
/// Converts half-open silent upstream TCP stalls into fast retryable timeout errors instead
/// of hanging an `ExternalBridge` bulkhead permit until full request timeout.
pub const DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS: u64 = 30_000;
/// Maximum response body size for text/JSON provider and verification calls (4 MiB).
pub const MAX_PROVIDER_TEXT_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
/// Maximum response body size for base64 image generation payloads (32 MiB).
pub const MAX_PROVIDER_IMAGE_RESPONSE_BYTES: usize = 32 * 1024 * 1024;

/// Derives a deterministic, prefix-stable `prompt_cache_key` (`<= 64` chars) from
/// `(provider_id, model, system_instructions, session_scope)` so upstream KV prefix caches
/// route multi-turn refinements and transient retries to the same warm cache shard.
pub fn derive_prompt_cache_key(
    provider_id: &str,
    model: &str,
    system_instructions: &str,
    session_scope: &str,
) -> String {
    let material = format!(
        "{}\0{}\0{}\0{}",
        provider_id.trim().to_ascii_lowercase(),
        model.trim(),
        system_instructions.trim(),
        session_scope.trim(),
    );
    let digest = sha256_hex(material.as_bytes());
    format!("db_pc_{}", &digest[..32])
}

/// Reads an HTTP response body chunk-by-chunk with both a strict byte cap (`max_bytes`)
/// and a per-chunk idle timeout (`chunk_idle_timeout`), preventing silent half-open TCP
/// stalls and runaway upstream payloads from exhausting memory or bulkhead permits.
pub async fn read_bounded_text_with_idle_timeout(
    mut response: reqwest::Response,
    max_bytes: usize,
    chunk_idle_timeout: Duration,
    label: &str,
) -> Result<String, FabricError> {
    if let Some(cl) = response.content_length() {
        if cl as usize > max_bytes {
            return Err(FabricError::Internal(format!(
                "{label} response body ({cl} bytes) exceeds {max_bytes} byte safety cap"
            )));
        }
    }
    let mut buf = Vec::new();
    let cap = max_bytes.max(1024);
    let idle = chunk_idle_timeout.max(Duration::from_millis(50));
    loop {
        let next = tokio::time::timeout(idle, response.chunk())
            .await
            .map_err(|_| {
                FabricError::Internal(format!(
                    "{label} response read timed out after {}ms idle chunk wait",
                    idle.as_millis()
                ))
            })?
            .map_err(|e| FabricError::Internal(format!("{label} response read failed: {e}")))?;
        let Some(chunk) = next else {
            break;
        };
        let slice: &[u8] = chunk.as_ref();
        if buf.len().saturating_add(slice.len()) > cap {
            return Err(FabricError::Internal(format!(
                "{label} response body exceeded {cap} byte safety cap"
            )));
        }
        buf.extend_from_slice(slice);
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

pub const LUNA_SYSTEM_INSTRUCTIONS: &str = concat!(
    "You are Dreambees Nova's concise Creative Director working alongside a local Traditional ML visual shard index and image renderer. ",
    "Return STRICT JSON with keys: ",
    "\"assistant_reply\" (2-3 crisp sentences of concrete art direction), ",
    "optional \"subject\", \"environment\", \"lighting_mood\", \"style_medium\", \"camera_framing\" (only include fields that should change; never alter locked layers), ",
    "and \"refinement_suggestions\" (array of 3-4 short actionable next-step prompts)."
);

/// Builds the sanitized composition context prompt passed to text providers.
pub fn build_luna_user_input(req: &LunaConsultRequest) -> String {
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

    format!(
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
    )
}

/// Extracts a human-readable error message from a JSON or plain-text provider error body.
pub fn extract_provider_error(status: u16, endpoint: &str, body_text: &str) -> String {
    serde_json::from_str::<Value>(body_text)
        .ok()
        .and_then(|v| {
            v.get("error")
                .and_then(|e| {
                    e.get("message")
                        .and_then(Value::as_str)
                        .or_else(|| e.as_str())
                })
                .map(ToOwned::to_owned)
                .or_else(|| {
                    v.get("message")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                })
                .or_else(|| {
                    v.get("detail")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                })
        })
        .unwrap_or_else(|| {
            let preview: String = body_text.chars().take(180).collect();
            if preview.is_empty() {
                format!("HTTP {status} from {endpoint}")
            } else {
                format!("HTTP {status}: {preview}")
            }
        })
}

/// Self-healing Luna JSON parser shared across OpenAI, Anthropic, Gemini, OpenRouter, Groq, xAI, Together, and Ollama.
pub fn parse_luna_advice_text(raw: &str) -> LunaCreativeAdvice {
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

/// Persists base64-encoded PNG bytes into `data_dir/r2/generated/{image_id}.png` or returns a data URL.
pub fn persist_or_encode_b64_png(
    image_id: &str,
    b64: &str,
    data_dir: Option<&Path>,
) -> Result<String, FabricError> {
    if let Some(dir) = data_dir {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| FabricError::Internal(format!("failed to decode base64 PNG: {e}")))?;
        let gen_dir = SunburstClient::generated_dir(dir);
        fs::create_dir_all(&gen_dir)
            .map_err(|e| FabricError::Internal(format!("failed to create generated dir: {e}")))?;
        let filename = format!("{image_id}.png");
        atomic_write_file(&gen_dir.join(&filename), &bytes)?;
        Ok(format!("/api/micro/generated/{filename}"))
    } else {
        Ok(format!("data:image/png;base64,{b64}"))
    }
}

/// Standard OpenAI-compatible `GET {base_url}/models` verification probe with optional extra headers.
pub async fn verify_openai_models_endpoint(
    http: &reqwest::Client,
    channel: ByokChannel,
    config: &SunburstClientConfig,
    extra_headers: &[(&str, &str)],
) -> ByokVerificationState {
    let checked_at = Some(Utc::now().to_rfc3339());
    let endpoint = format!("{}/models", config.base_url.trim_end_matches('/'));
    let started = Instant::now();

    let mut req = http.get(&endpoint).timeout(Duration::from_secs(10));
    if let Some(ref key) = config.api_key {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            req = req.bearer_auth(trimmed);
        }
    }
    for (name, val) in extra_headers {
        req = req.header(*name, *val);
    }

    let response = match req.send().await {
        Ok(resp) => resp,
        Err(err) => {
            let latency_ms = started.elapsed().as_millis() as u64;
            let msg = if err.is_timeout() {
                format!(
                    "Timed out reaching {} after {}ms. Check the base URL or network firewall.",
                    config.base_url, latency_ms
                )
            } else if err.is_connect() {
                format!(
                    "Could not connect to {}. Verify the endpoint URL and that the server is reachable.",
                    config.base_url
                )
            } else {
                format!("Connection failed for {}: {err}", config.base_url)
            };
            return ByokVerificationState {
                status: ByokVerificationStatus::Unreachable,
                checked_at,
                latency_ms: Some(latency_ms),
                message: Some(msg),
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
        "models verify",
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
            message: Some(format!("Authentication failed (HTTP {code}): {detail}")),
            http_status: Some(code),
            models_count: None,
            model_found: None,
            image_model_found: None,
            luna_model_found: None,
        };
    }

    if !status.is_success() {
        let detail = extract_provider_error(code, &endpoint, &body_text);
        let verification_status = if code == 404 || code >= 500 {
            ByokVerificationStatus::Unreachable
        } else {
            ByokVerificationStatus::Error
        };
        return ByokVerificationState {
            status: verification_status,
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
    let mut image_model_found = None;
    let mut luna_model_found = None;

    if let Ok(parsed) = serde_json::from_str::<Value>(&body_text) {
        let arr = parsed
            .get("data")
            .and_then(Value::as_array)
            .or_else(|| parsed.as_array());
        if let Some(arr) = arr {
            let ids: Vec<&str> = arr
                .iter()
                .filter_map(|item| item.get("id").and_then(Value::as_str))
                .collect();
            models_count = Some(ids.len());
            if !ids.is_empty() {
                let target_model = match channel {
                    ByokChannel::Image => config.model.as_str(),
                    ByokChannel::Text => config.luna_model.as_str(),
                };
                let found_target = ids.iter().any(|id| id.eq_ignore_ascii_case(target_model));
                model_found = Some(found_target);
                match channel {
                    ByokChannel::Image => {
                        image_model_found = Some(found_target);
                        luna_model_found = Some(
                            ids.iter()
                                .any(|id| id.eq_ignore_ascii_case(&config.luna_model)),
                        );
                    }
                    ByokChannel::Text => {
                        luna_model_found = Some(found_target);
                    }
                }
            }
        }
    }

    let summary = match models_count {
        Some(count) => format!(
            "Verified in {latency_ms}ms · {count} model{} available on endpoint.",
            if count == 1 { "" } else { "s" }
        ),
        None => format!("Verified in {latency_ms}ms · endpoint accepted credentials."),
    };

    ByokVerificationState {
        status: ByokVerificationStatus::Verified,
        checked_at,
        latency_ms: Some(latency_ms),
        message: Some(summary),
        http_status: Some(code),
        models_count,
        model_found,
        image_model_found,
        luna_model_found,
    }
}

/// Executes an OpenAI-compatible `POST {base_url}/images/generations` call with optional extra headers.
pub async fn generate_openai_compatible_image(
    http: &reqwest::Client,
    config: &SunburstClientConfig,
    req: &SunburstGenerateRequest,
    data_dir: Option<&Path>,
    extra_headers: &[(&str, &str)],
    include_quality_and_user: bool,
) -> Result<SunburstGenerateResult, FabricError> {
    let api_key = config.api_key.as_deref().ok_or_else(|| {
        FabricError::BadRequest(
            "Image BYOK API key is not configured (connect one at /settings/byok/image)"
                .to_string(),
        )
    })?;

    let endpoint = format!(
        "{}/images/generations",
        config.base_url.trim_end_matches('/')
    );
    let size = aspect_ratio_to_sunburst_size(req.aspect_ratio.as_deref());

    let mut payload = json!({
        "model": config.model,
        "prompt": req.prompt,
        "size": size,
        "n": 1,
    });
    if include_quality_and_user {
        payload["quality"] = json!(req.quality.as_str());
        if let Some(ref cache_key) = req.prompt_cache_key {
            if !cache_key.trim().is_empty() {
                payload["user"] = json!(cache_key);
            }
        }
    }

    let mut builder = http
        .post(&endpoint)
        .bearer_auth(api_key)
        .timeout(Duration::from_millis(config.timeout_ms.max(5_000)))
        .json(&payload);
    for (name, val) in extra_headers {
        builder = builder.header(*name, *val);
    }

    let response = builder
        .send()
        .await
        .map_err(|e| FabricError::Internal(format!("image generation request failed: {e}")))?;

    let status = response.status();
    let body_text = read_bounded_text_with_idle_timeout(
        response,
        MAX_PROVIDER_IMAGE_RESPONSE_BYTES,
        Duration::from_millis(DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS),
        "image generation",
    )
    .await?;

    if !status.is_success() {
        let err_msg = extract_provider_error(status.as_u16(), &endpoint, &body_text);
        return Err(FabricError::Internal(format!(
            "{} image API error: {err_msg}",
            config.model
        )));
    }

    let parsed: Value = serde_json::from_str(&body_text).map_err(|e| {
        FabricError::Internal(format!(
            "invalid JSON from image provider {}: {e}",
            config.model
        ))
    })?;

    let item = parsed
        .get("data")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .ok_or_else(|| FabricError::Internal(format!("{} returned no image data", config.model)))?;

    let revised_prompt = item
        .get("revised_prompt")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let image_id = format!("sb_{}", uuid::Uuid::new_v4().simple());
    let image_url = if let Some(b64) = item.get("b64_json").and_then(Value::as_str) {
        persist_or_encode_b64_png(&image_id, b64, data_dir)?
    } else if let Some(url) = item.get("url").and_then(Value::as_str) {
        url.to_string()
    } else {
        return Err(FabricError::Internal(
            "image provider response missing both b64_json and url".to_string(),
        ));
    };

    let usage = parse_openai_image_usage(parsed.get("usage"));

    Ok(SunburstGenerateResult {
        image_id,
        image_url,
        revised_prompt,
        usage,
    })
}

/// Executes an OpenAI-compatible `POST {base_url}/chat/completions` creative direction turn.
pub async fn consult_openai_chat_completions(
    http: &reqwest::Client,
    config: &SunburstClientConfig,
    req: &LunaConsultRequest,
    extra_headers: &[(&str, &str)],
) -> Result<LunaConsultResult, FabricError> {
    let model = LunaClient::resolve_luna_model_for_config(config);
    let endpoint = format!("{}/chat/completions", config.base_url.trim_end_matches('/'));
    let user_input = build_luna_user_input(req);
    let prompt_cache_key = derive_prompt_cache_key(
        &config.provider_id,
        &model,
        LUNA_SYSTEM_INSTRUCTIONS,
        &req.session_cache_key,
    );

    let mut payload = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": LUNA_SYSTEM_INSTRUCTIONS },
            { "role": "user", "content": user_input }
        ],
        "max_tokens": 360,
        "temperature": 0.4,
    });
    if config.provider_id.eq_ignore_ascii_case("openai")
        || config
            .base_url
            .to_ascii_lowercase()
            .contains("api.openai.com")
    {
        payload["prompt_cache_key"] = json!(prompt_cache_key);
    }
    if !req.session_cache_key.trim().is_empty() {
        payload["user"] = json!(req.session_cache_key);
    }

    let mut builder = http
        .post(&endpoint)
        .timeout(Duration::from_millis(
            config.timeout_ms.clamp(5_000, 35_000),
        ))
        .json(&payload);
    if let Some(ref key) = config.api_key {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            builder = builder.bearer_auth(trimmed);
        }
    }
    for (name, val) in extra_headers {
        builder = builder.header(*name, *val);
    }

    let response = builder
        .send()
        .await
        .map_err(|e| FabricError::Internal(format!("text AI request failed: {e}")))?;

    let status = response.status();
    let body_text = read_bounded_text_with_idle_timeout(
        response,
        MAX_PROVIDER_TEXT_RESPONSE_BYTES,
        Duration::from_millis(DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS),
        "text AI",
    )
    .await?;

    if !status.is_success() {
        let err_msg = extract_provider_error(status.as_u16(), &endpoint, &body_text);
        return Err(FabricError::Internal(format!(
            "text AI API error ({model}): {err_msg}"
        )));
    }

    let parsed: Value = serde_json::from_str(&body_text)
        .map_err(|e| FabricError::Internal(format!("invalid JSON from text AI ({model}): {e}")))?;

    let content = parsed
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            FabricError::Internal(format!("text AI ({model}) returned empty content"))
        })?;

    let advice = parse_luna_advice_text(content);
    let usage = parsed.get("usage");
    let input_tokens = usage
        .and_then(|u| u.get("prompt_tokens").or_else(|| u.get("input_tokens")))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cached_input_tokens = usage
        .and_then(|u| u.get("prompt_tokens_details"))
        .and_then(|d| d.get("cached_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output_tokens = usage
        .and_then(|u| {
            u.get("completion_tokens")
                .or_else(|| u.get("output_tokens"))
        })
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

fn parse_openai_image_usage(usage: Option<&Value>) -> SunburstApiUsage {
    let Some(u) = usage else {
        return SunburstApiUsage::default();
    };
    let details = u.get("input_tokens_details");
    let cached_details = details.and_then(|d| d.get("cached_tokens_details"));

    let text_input_tokens = details
        .and_then(|d| d.get("text_tokens"))
        .and_then(Value::as_u64)
        .or_else(|| u.get("input_tokens").and_then(Value::as_u64));

    let image_input_tokens = details
        .and_then(|d| d.get("image_tokens"))
        .and_then(Value::as_u64);

    let text_cached_input_tokens = cached_details
        .and_then(|d| d.get("text_tokens"))
        .and_then(Value::as_u64)
        .or_else(|| {
            details
                .and_then(|d| d.get("cached_tokens"))
                .and_then(Value::as_u64)
        });

    let image_cached_input_tokens = cached_details
        .and_then(|d| d.get("image_tokens"))
        .and_then(Value::as_u64);

    let image_output_tokens = u.get("output_tokens").and_then(Value::as_u64).or_else(|| {
        u.get("output_tokens_details")
            .and_then(|d| d.get("image_tokens"))
            .and_then(Value::as_u64)
    });

    SunburstApiUsage {
        text_input_tokens,
        text_cached_input_tokens,
        image_input_tokens,
        image_cached_input_tokens,
        image_output_tokens,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn derive_prompt_cache_key_is_deterministic_and_scoped_by_prefix_and_session() {
        let k1 = derive_prompt_cache_key("openai", "gpt-6-luna", LUNA_SYSTEM_INSTRUCTIONS, "sess1");
        let k2 = derive_prompt_cache_key("OpenAI", "gpt-6-luna", LUNA_SYSTEM_INSTRUCTIONS, "sess1");
        let k3 = derive_prompt_cache_key("openai", "gpt-6-luna", LUNA_SYSTEM_INSTRUCTIONS, "sess2");
        assert_eq!(k1, k2);
        assert_ne!(k1, k3);
        assert!(k1.starts_with("db_pc_"));
        assert!(k1.len() <= 64);
    }

    #[tokio::test]
    async fn read_bounded_text_aborts_silent_half_open_tcp_stall_and_caps_oversized_body() {
        // 1. Silent half-open stall: sends headers + partial chunk, then stalls forever.
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.expect("accept");
            let mut req_buf = [0u8; 512];
            let _ = sock.read(&mut req_buf).await;
            let _ = sock
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n{\"a\":\r\n",
                )
                .await;
            let _ = sock.flush().await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });

        let client = reqwest::Client::new();
        let resp = client
            .get(format!("http://{addr}/stall"))
            .send()
            .await
            .expect("send");
        let t0 = Instant::now();
        let err = read_bounded_text_with_idle_timeout(
            resp,
            64 * 1024,
            Duration::from_millis(80),
            "stall-probe",
        )
        .await
        .expect_err("must time out on silent stall");
        let elapsed = t0.elapsed();
        assert!(
            err.to_string().contains("timed out"),
            "unexpected error: {err}"
        );
        assert!(
            elapsed < Duration::from_secs(1),
            "idle timeout took too long: {elapsed:?}"
        );
        server.abort();

        // 2. Oversized body cap: rejects bodies larger than max_bytes.
        let listener2 = TcpListener::bind("127.0.0.1:0").await.expect("bind2");
        let addr2 = listener2.local_addr().expect("addr2");
        let server2 = tokio::spawn(async move {
            let (mut sock, _) = listener2.accept().await.expect("accept2");
            let mut req_buf = [0u8; 512];
            let _ = sock.read(&mut req_buf).await;
            let payload = "x".repeat(4096);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                payload.len()
            );
            let _ = sock.write_all(head.as_bytes()).await;
            let _ = sock.write_all(payload.as_bytes()).await;
            let _ = sock.flush().await;
        });

        let resp2 = client
            .get(format!("http://{addr2}/big"))
            .send()
            .await
            .expect("send2");
        let cap_err =
            read_bounded_text_with_idle_timeout(resp2, 1024, Duration::from_secs(2), "cap-probe")
                .await
                .expect_err("must reject oversized body");
        assert!(cap_err.to_string().contains("safety cap"));
        let _ = server2.await;
    }
}
