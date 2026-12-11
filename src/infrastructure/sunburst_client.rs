// [LAYER: INFRASTRUCTURE]
//! OpenAI-compatible HTTP client for `gpt-image-2.6-sunburst` image generation
//! with cached-input prefix keys and local PNG artifact persistence.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine as _;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::domain::{
    aspect_ratio_to_sunburst_size, infer_provider_id_from_url_for_channel, ByokChannel,
    ByokKeySource, ByokVerificationState, ByokVerificationStatus, FabricError, SunburstQuality,
    LUNA_MODEL_ID, SUNBURST_MODEL_ID,
};
use crate::infrastructure::providers::common::{
    read_bounded_text_with_idle_timeout, DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS,
    MAX_PROVIDER_IMAGE_RESPONSE_BYTES, MAX_PROVIDER_TEXT_RESPONSE_BYTES,
};
use crate::infrastructure::r2_coherence::atomic_write_file;

/// Runtime configuration for the `gpt-image-2.6-sunburst` & `gpt-6-luna` BYOK HTTP clients.
#[derive(Debug, Clone)]
pub struct SunburstClientConfig {
    pub provider_id: String,
    pub api_key: Option<String>,
    pub key_source: ByokKeySource,
    pub persisted: bool,
    pub base_url: String,
    pub model: String,
    pub luna_model: String,
    pub timeout_ms: u64,
}

impl SunburstClientConfig {
    /// Builds the default BYOK client configuration for a specific modality channel (`image` or `text`)
    /// from channel-specific environment variables with `OPENAI_*` fallback.
    pub fn default_for_channel(channel: ByokChannel) -> Self {
        match channel {
            ByokChannel::Image => {
                let api_key = std::env::var("SUNBURST_API_KEY")
                    .ok()
                    .or_else(|| std::env::var("IMAGE_BYOK_API_KEY").ok())
                    .or_else(|| std::env::var("OPENAI_API_KEY").ok())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());

                let base_url = std::env::var("SUNBURST_BASE_URL")
                    .ok()
                    .or_else(|| std::env::var("IMAGE_BYOK_BASE_URL").ok())
                    .or_else(|| std::env::var("OPENAI_BASE_URL").ok())
                    .map(|s| s.trim().trim_end_matches('/').to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "https://api.openai.com/v1".to_string());

                let model = std::env::var("SUNBURST_MODEL")
                    .ok()
                    .or_else(|| std::env::var("IMAGE_BYOK_MODEL").ok())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| SUNBURST_MODEL_ID.to_string());

                let luna_model = std::env::var("LUNA_MODEL")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| LUNA_MODEL_ID.to_string());

                let key_source = if api_key.is_some() {
                    ByokKeySource::Environment
                } else {
                    ByokKeySource::None
                };

                Self {
                    provider_id: infer_provider_id_from_url_for_channel(
                        &base_url,
                        ByokChannel::Image,
                    ),
                    api_key,
                    key_source,
                    persisted: false,
                    base_url,
                    model,
                    luna_model,
                    timeout_ms: 90_000,
                }
            }
            ByokChannel::Text => {
                let api_key = std::env::var("LUNA_API_KEY")
                    .ok()
                    .or_else(|| std::env::var("TEXT_BYOK_API_KEY").ok())
                    .or_else(|| std::env::var("OPENAI_API_KEY").ok())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());

                let base_url = std::env::var("LUNA_BASE_URL")
                    .ok()
                    .or_else(|| std::env::var("TEXT_BYOK_BASE_URL").ok())
                    .or_else(|| std::env::var("OPENAI_BASE_URL").ok())
                    .map(|s| s.trim().trim_end_matches('/').to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "https://api.openai.com/v1".to_string());

                let luna_model = std::env::var("LUNA_MODEL")
                    .ok()
                    .or_else(|| std::env::var("TEXT_BYOK_MODEL").ok())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| LUNA_MODEL_ID.to_string());

                let key_source = if api_key.is_some() {
                    ByokKeySource::Environment
                } else {
                    ByokKeySource::None
                };

                Self {
                    provider_id: infer_provider_id_from_url_for_channel(
                        &base_url,
                        ByokChannel::Text,
                    ),
                    api_key,
                    key_source,
                    persisted: false,
                    base_url,
                    model: luna_model.clone(),
                    luna_model,
                    timeout_ms: 35_000,
                }
            }
        }
    }
}

impl Default for SunburstClientConfig {
    fn default() -> Self {
        Self::default_for_channel(ByokChannel::Image)
    }
}

/// Request parameters passed to `SunburstClient::generate_image`.
#[derive(Debug, Clone)]
pub struct SunburstGenerateRequest {
    pub prompt: String,
    pub aspect_ratio: Option<String>,
    pub quality: SunburstQuality,
    pub prompt_cache_key: Option<String>,
}

/// Raw usage counters parsed from the `gpt-image-2.6-sunburst` response when present.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SunburstApiUsage {
    pub text_input_tokens: Option<u64>,
    pub text_cached_input_tokens: Option<u64>,
    pub image_input_tokens: Option<u64>,
    pub image_cached_input_tokens: Option<u64>,
    pub image_output_tokens: Option<u64>,
}

/// Result of a `gpt-image-2.6-sunburst` generation call.
#[derive(Debug, Clone)]
pub struct SunburstGenerateResult {
    pub image_id: String,
    pub image_url: String,
    pub revised_prompt: Option<String>,
    pub usage: SunburstApiUsage,
}

/// Lightweight HTTP client for `gpt-image-2.6-sunburst`.
#[derive(Clone)]
pub struct SunburstClient {
    http: reqwest::Client,
}

impl Default for SunburstClient {
    fn default() -> Self {
        Self::new()
    }
}

impl SunburstClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .pool_max_idle_per_host(8)
            .tcp_nodelay(true)
            .build()
            .unwrap_or_default();
        Self { http }
    }

    /// Directory where locally persisted `gpt-image-2.6-sunburst` PNGs live.
    pub fn generated_dir(data_dir: &Path) -> PathBuf {
        data_dir.join("r2").join("generated")
    }

    /// Calls `POST {base_url}/images/generations` with `model: "gpt-image-2.6-sunburst"`.
    pub async fn generate_image(
        &self,
        config: &SunburstClientConfig,
        req: &SunburstGenerateRequest,
        data_dir: Option<&Path>,
    ) -> Result<SunburstGenerateResult, FabricError> {
        let api_key = config.api_key.as_deref().ok_or_else(|| {
            FabricError::BadRequest(
                "OPENAI_API_KEY (or Settings -> Sunburst API key) is not configured".to_string(),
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
            "quality": req.quality.as_str(),
            "n": 1,
        });

        if let Some(ref cache_key) = req.prompt_cache_key {
            if !cache_key.trim().is_empty() {
                payload["user"] = json!(cache_key);
            }
        }

        let response = self
            .http
            .post(&endpoint)
            .bearer_auth(api_key)
            .timeout(Duration::from_millis(config.timeout_ms.max(5_000)))
            .json(&payload)
            .send()
            .await
            .map_err(|e| FabricError::Internal(format!("sunburst request failed: {e}")))?;

        let status = response.status();
        let body_text = read_bounded_text_with_idle_timeout(
            response,
            MAX_PROVIDER_IMAGE_RESPONSE_BYTES,
            Duration::from_millis(DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS),
            "sunburst",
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
                    let preview: String = body_text.chars().take(240).collect();
                    format!("HTTP {status}: {preview}")
                });
            return Err(FabricError::Internal(format!(
                "gpt-image-2.6-sunburst API error: {err_msg}"
            )));
        }

        let parsed: Value = serde_json::from_str(&body_text).map_err(|e| {
            FabricError::Internal(format!("invalid JSON from gpt-image-2.6-sunburst: {e}"))
        })?;

        let item = parsed
            .get("data")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .ok_or_else(|| {
                FabricError::Internal("gpt-image-2.6-sunburst returned no image data".to_string())
            })?;

        let revised_prompt = item
            .get("revised_prompt")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);

        let image_id = format!("sb_{}", uuid::Uuid::new_v4().simple());

        let image_url = if let Some(b64) = item.get("b64_json").and_then(Value::as_str) {
            if let Some(dir) = data_dir {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .map_err(|e| {
                        FabricError::Internal(format!("failed to decode sunburst base64 PNG: {e}"))
                    })?;
                let gen_dir = Self::generated_dir(dir);
                fs::create_dir_all(&gen_dir).map_err(|e| {
                    FabricError::Internal(format!("failed to create generated dir: {e}"))
                })?;
                let filename = format!("{image_id}.png");
                atomic_write_file(&gen_dir.join(&filename), &bytes)?;
                format!("/api/micro/generated/{filename}")
            } else {
                format!("data:image/png;base64,{b64}")
            }
        } else if let Some(url) = item.get("url").and_then(Value::as_str) {
            url.to_string()
        } else {
            return Err(FabricError::Internal(
                "gpt-image-2.6-sunburst response missing both b64_json and url".to_string(),
            ));
        };

        let usage = parse_sunburst_usage(parsed.get("usage"));

        Ok(SunburstGenerateResult {
            image_id,
            image_url,
            revised_prompt,
            usage,
        })
    }

    /// Probes `GET {base_url}/models` for a specific BYOK channel (`image` or `text`)
    /// to verify credentials, endpoint reachability, latency, and model availability.
    pub async fn verify_channel_connection(
        &self,
        channel: ByokChannel,
        config: &SunburstClientConfig,
    ) -> ByokVerificationState {
        let checked_at = Some(Utc::now().to_rfc3339());
        let endpoint = format!("{}/models", config.base_url.trim_end_matches('/'));
        let started = Instant::now();

        let mut req = self.http.get(&endpoint).timeout(Duration::from_secs(10));
        if let Some(ref key) = config.api_key {
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                req = req.bearer_auth(trimmed);
            }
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
            "sunburst verify",
        )
        .await
        .unwrap_or_default();
        let latency_ms = started.elapsed().as_millis() as u64;

        let provider_error = serde_json::from_str::<Value>(&body_text)
            .ok()
            .and_then(|v| {
                v.get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .or_else(|| {
                        v.get("message")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned)
                    })
            });

        if code == 401 || code == 403 {
            let detail =
                provider_error.unwrap_or_else(|| "The provider rejected this API key.".to_string());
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
            let detail = provider_error.unwrap_or_else(|| {
                let preview: String = body_text.chars().take(180).collect();
                if preview.is_empty() {
                    format!("HTTP {code} from {endpoint}")
                } else {
                    format!("HTTP {code}: {preview}")
                }
            });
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

        // Parse OpenAI-compatible model catalog `{ "data": [{ "id": "..." }] }` when present.
        let mut models_count = None;
        let mut model_found = None;
        let mut image_model_found = None;
        let mut luna_model_found = None;

        if let Ok(parsed) = serde_json::from_str::<Value>(&body_text) {
            if let Some(arr) = parsed.get("data").and_then(Value::as_array) {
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

    /// Legacy alias probing the combined image/text configuration.
    pub async fn verify_connection(&self, config: &SunburstClientConfig) -> ByokVerificationState {
        self.verify_channel_connection(ByokChannel::Image, config)
            .await
    }
}

fn parse_sunburst_usage(usage: Option<&Value>) -> SunburstApiUsage {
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
