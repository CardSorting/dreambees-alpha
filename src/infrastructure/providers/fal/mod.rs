// [LAYER: INFRASTRUCTURE]
//! fal.ai native image generation provider adapter.
//! Uses `Authorization: Key <key>` and `POST {base_url}/{model}` returning `images[0].url`.

use std::path::Path;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::{json, Value};

use crate::domain::{
    ByokAuthScheme, ByokChannel, ByokVerificationState, ByokVerificationStatus, ByokWireProtocol,
    FabricError,
};
use crate::infrastructure::providers::common::{
    extract_provider_error, read_bounded_text_with_idle_timeout,
    DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS, MAX_PROVIDER_IMAGE_RESPONSE_BYTES,
    MAX_PROVIDER_TEXT_RESPONSE_BYTES,
};
use crate::infrastructure::providers::{ByokProviderAdapter, ProviderFuture};
use crate::infrastructure::sunburst_client::{
    SunburstApiUsage, SunburstClientConfig, SunburstGenerateRequest, SunburstGenerateResult,
};

#[derive(Debug, Default)]
pub struct FalProvider;

impl FalProvider {
    pub fn new() -> Self {
        Self
    }
}

fn fal_image_size(aspect_ratio: Option<&str>) -> &'static str {
    match aspect_ratio.map(str::trim) {
        Some("16:9") => "landscape_16_9",
        Some("9:16") => "portrait_16_9",
        Some("4:3") => "landscape_4_3",
        Some("3:4") => "portrait_4_3",
        _ => "square_hd",
    }
}

impl ByokProviderAdapter for FalProvider {
    fn id(&self) -> &'static str {
        "fal"
    }

    fn display_name(&self) -> &'static str {
        "fal.ai"
    }

    fn supported_channels(&self) -> &'static [ByokChannel] {
        &[ByokChannel::Image]
    }

    fn wire_protocol(&self, _channel: ByokChannel) -> ByokWireProtocol {
        ByokWireProtocol::FalRun
    }

    fn auth_scheme(&self) -> ByokAuthScheme {
        ByokAuthScheme::FalKey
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
                    message: Some(
                        "Enter a fal.ai API key (key_id:key_secret) to verify.".to_string(),
                    ),
                    http_status: None,
                    models_count: None,
                    model_found: None,
                    image_model_found: None,
                    luna_model_found: None,
                };
            };

            let endpoint = format!(
                "{}/{}",
                config.base_url.trim_end_matches('/'),
                config.model.trim_start_matches('/')
            );
            let started = Instant::now();
            // Send an OPTIONS/GET probe with `Authorization: Key ...` to validate reachability & auth.
            let response = match http
                .get(&endpoint)
                .header("Authorization", format!("Key {api_key}"))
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
                            "Could not reach fal.ai endpoint {}: {err}",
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

            let code = response.status().as_u16();
            let body_text = read_bounded_text_with_idle_timeout(
                response,
                MAX_PROVIDER_TEXT_RESPONSE_BYTES,
                Duration::from_secs(10),
                "fal.ai verify",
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
                    message: Some(format!("fal.ai rejected this key (HTTP {code}): {detail}")),
                    http_status: Some(code),
                    models_count: None,
                    model_found: None,
                    image_model_found: None,
                    luna_model_found: None,
                };
            }

            if code >= 500 {
                let detail = extract_provider_error(code, &endpoint, &body_text);
                return ByokVerificationState {
                    status: ByokVerificationStatus::Unreachable,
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

            ByokVerificationState {
                status: ByokVerificationStatus::Verified,
                checked_at,
                latency_ms: Some(latency_ms),
                message: Some(format!(
                    "fal.ai endpoint verified in {latency_ms}ms · Key auth accepted."
                )),
                http_status: Some(code),
                models_count: None,
                model_found: None,
                image_model_found: None,
                luna_model_found: None,
            }
        })
    }

    fn generate_image<'a>(
        &'a self,
        http: &'a reqwest::Client,
        config: &'a SunburstClientConfig,
        req: &'a SunburstGenerateRequest,
        _data_dir: Option<&'a Path>,
    ) -> ProviderFuture<'a, Result<SunburstGenerateResult, FabricError>> {
        Box::pin(async move {
            let api_key = config.api_key.as_deref().ok_or_else(|| {
                FabricError::BadRequest(
                    "fal.ai API key is not configured (connect one at /settings/byok/image)"
                        .to_string(),
                )
            })?;
            let endpoint = format!(
                "{}/{}",
                config.base_url.trim_end_matches('/'),
                config.model.trim_start_matches('/')
            );

            let payload = json!({
                "prompt": req.prompt,
                "image_size": fal_image_size(req.aspect_ratio.as_deref()),
                "num_images": 1,
            });

            let response = http
                .post(&endpoint)
                .header("Authorization", format!("Key {api_key}"))
                .timeout(Duration::from_millis(config.timeout_ms.max(10_000)))
                .json(&payload)
                .send()
                .await
                .map_err(|e| FabricError::Internal(format!("fal.ai request failed: {e}")))?;

            let status = response.status();
            let body_text = read_bounded_text_with_idle_timeout(
                response,
                MAX_PROVIDER_IMAGE_RESPONSE_BYTES,
                Duration::from_millis(DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS),
                "fal.ai",
            )
            .await?;

            if !status.is_success() {
                let err_msg = extract_provider_error(status.as_u16(), &endpoint, &body_text);
                return Err(FabricError::Internal(format!(
                    "fal.ai API error: {err_msg}"
                )));
            }

            let parsed: Value = serde_json::from_str(&body_text)
                .map_err(|e| FabricError::Internal(format!("invalid JSON from fal.ai: {e}")))?;

            let image_url = parsed
                .get("images")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|img| img.get("url"))
                .and_then(Value::as_str)
                .or_else(|| {
                    parsed
                        .get("image")
                        .and_then(|img| img.get("url"))
                        .and_then(Value::as_str)
                })
                .ok_or_else(|| {
                    FabricError::Internal("fal.ai response missing images[0].url".to_string())
                })?
                .to_string();

            Ok(SunburstGenerateResult {
                image_id: format!("fal_{}", uuid::Uuid::new_v4().simple()),
                image_url,
                revised_prompt: None,
                usage: SunburstApiUsage::default(),
            })
        })
    }
}
