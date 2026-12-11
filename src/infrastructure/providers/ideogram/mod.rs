// [LAYER: INFRASTRUCTURE]
//! Ideogram v3 native image generation provider adapter.
//! Uses Ideogram's native `Api-Key` header and `POST {base_url}/v1/ideogram-v3/generate`.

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
    DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS, MAX_PROVIDER_TEXT_RESPONSE_BYTES,
};
use crate::infrastructure::providers::{ByokProviderAdapter, ProviderFuture};
use crate::infrastructure::sunburst_client::{
    SunburstApiUsage, SunburstClientConfig, SunburstGenerateRequest, SunburstGenerateResult,
};

#[derive(Debug, Default)]
pub struct IdeogramProvider;

impl IdeogramProvider {
    pub fn new() -> Self {
        Self
    }
}

fn ideogram_aspect_ratio(aspect_ratio: Option<&str>) -> &'static str {
    match aspect_ratio.map(str::trim) {
        Some("16:9") => "16x9",
        Some("9:16") => "9x16",
        Some("4:3") => "4x3",
        Some("3:4") => "3x4",
        _ => "1x1",
    }
}

fn ideogram_rendering_speed(model: &str) -> &'static str {
    let lower = model.trim().to_ascii_lowercase();
    if lower.contains("turbo") {
        "TURBO"
    } else if lower.contains("balanced") || lower.contains("default") {
        "DEFAULT"
    } else {
        "QUALITY"
    }
}

impl ByokProviderAdapter for IdeogramProvider {
    fn id(&self) -> &'static str {
        "ideogram"
    }

    fn display_name(&self) -> &'static str {
        "Ideogram v3"
    }

    fn supported_channels(&self) -> &'static [ByokChannel] {
        &[ByokChannel::Image]
    }

    fn wire_protocol(&self, _channel: ByokChannel) -> ByokWireProtocol {
        ByokWireProtocol::IdeogramV3
    }

    fn auth_scheme(&self) -> ByokAuthScheme {
        ByokAuthScheme::IdeogramApiKey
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
                    message: Some("Enter an Ideogram Api-Key to verify.".to_string()),
                    http_status: None,
                    models_count: None,
                    model_found: None,
                    image_model_found: None,
                    luna_model_found: None,
                };
            };

            let endpoint = format!(
                "{}/v1/ideogram-v3/generate",
                config.base_url.trim_end_matches('/')
            );
            let started = Instant::now();
            // Ideogram rejects invalid keys with 401/403 before validating method/payload.
            let response = match http
                .get(&endpoint)
                .header("Api-Key", api_key)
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
                            "Could not reach Ideogram endpoint {}: {err}",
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
                "Ideogram verify",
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
                        "Ideogram rejected this Api-Key (HTTP {code}): {detail}"
                    )),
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
                    "Ideogram v3 endpoint verified in {latency_ms}ms · Api-Key accepted."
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
                    "Ideogram Api-Key is not configured (connect one at /settings/byok/image)"
                        .to_string(),
                )
            })?;

            let endpoint = format!(
                "{}/v1/ideogram-v3/generate",
                config.base_url.trim_end_matches('/')
            );

            let payload = json!({
                "prompt": req.prompt,
                "aspect_ratio": ideogram_aspect_ratio(req.aspect_ratio.as_deref()),
                "rendering_speed": ideogram_rendering_speed(&config.model),
                "magic_prompt": "AUTO",
            });

            let response = http
                .post(&endpoint)
                .header("Api-Key", api_key)
                .timeout(Duration::from_millis(config.timeout_ms.max(15_000)))
                .json(&payload)
                .send()
                .await
                .map_err(|e| FabricError::Internal(format!("Ideogram request failed: {e}")))?;

            let status = response.status();
            let body_text = read_bounded_text_with_idle_timeout(
                response,
                MAX_PROVIDER_TEXT_RESPONSE_BYTES,
                Duration::from_millis(DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS),
                "Ideogram",
            )
            .await?;

            if !status.is_success() {
                let err_msg = extract_provider_error(status.as_u16(), &endpoint, &body_text);
                return Err(FabricError::Internal(format!(
                    "Ideogram API error: {err_msg}"
                )));
            }

            let parsed: Value = serde_json::from_str(&body_text)
                .map_err(|e| FabricError::Internal(format!("invalid JSON from Ideogram: {e}")))?;

            let first = parsed
                .get("data")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .ok_or_else(|| {
                    FabricError::Internal("Ideogram response missing data[0]".to_string())
                })?;

            let image_url = first
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    FabricError::Internal("Ideogram response missing data[0].url".to_string())
                })?
                .to_string();

            let revised_prompt = first
                .get("prompt")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);

            Ok(SunburstGenerateResult {
                image_id: format!("ideo_{}", uuid::Uuid::new_v4().simple()),
                image_url,
                revised_prompt,
                usage: SunburstApiUsage::default(),
            })
        })
    }
}
