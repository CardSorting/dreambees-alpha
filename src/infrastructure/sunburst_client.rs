// [LAYER: INFRASTRUCTURE]
//! OpenAI-compatible HTTP client for `gpt-image-2.6-sunburst` image generation
//! with cached-input prefix keys and local PNG artifact persistence.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::domain::{
    aspect_ratio_to_sunburst_size, FabricError, SunburstQuality, SUNBURST_MODEL_ID,
};
use crate::infrastructure::r2_coherence::atomic_write_file;

/// Runtime configuration for the `gpt-image-2.6-sunburst` HTTP client.
#[derive(Debug, Clone)]
pub struct SunburstClientConfig {
    pub api_key: Option<String>,
    pub base_url: String,
    pub model: String,
    pub timeout_ms: u64,
}

impl Default for SunburstClientConfig {
    fn default() -> Self {
        let api_key = std::env::var("SUNBURST_API_KEY")
            .ok()
            .or_else(|| std::env::var("OPENAI_API_KEY").ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let base_url = std::env::var("SUNBURST_BASE_URL")
            .ok()
            .or_else(|| std::env::var("OPENAI_BASE_URL").ok())
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "https://api.openai.com/v1".to_string());

        let model = std::env::var("SUNBURST_MODEL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| SUNBURST_MODEL_ID.to_string());

        Self {
            api_key,
            base_url,
            model,
            timeout_ms: 90_000,
        }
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
        let body_text = response
            .text()
            .await
            .map_err(|e| FabricError::Internal(format!("sunburst response read failed: {e}")))?;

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
