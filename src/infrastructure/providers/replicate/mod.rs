// [LAYER: INFRASTRUCTURE]
//! Replicate Predictions native image generation provider adapter.
//! Uses `Authorization: Bearer <r8_...>`, `GET {base_url}/account` for verification,
//! and `POST {base_url}/models/{owner}/{name}/predictions` with `Prefer: wait=60`.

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
pub struct ReplicateProvider;

impl ReplicateProvider {
    pub fn new() -> Self {
        Self
    }
}

fn replicate_aspect_ratio(aspect_ratio: Option<&str>) -> &'static str {
    match aspect_ratio.map(str::trim) {
        Some("16:9") => "16:9",
        Some("9:16") => "9:16",
        Some("4:3") => "4:3",
        Some("3:4") => "3:4",
        _ => "1:1",
    }
}

impl ByokProviderAdapter for ReplicateProvider {
    fn id(&self) -> &'static str {
        "replicate"
    }

    fn display_name(&self) -> &'static str {
        "Replicate"
    }

    fn supported_channels(&self) -> &'static [ByokChannel] {
        &[ByokChannel::Image]
    }

    fn wire_protocol(&self, _channel: ByokChannel) -> ByokWireProtocol {
        ByokWireProtocol::ReplicatePredictions
    }

    fn auth_scheme(&self) -> ByokAuthScheme {
        ByokAuthScheme::Bearer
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
                    message: Some("Enter a Replicate API token (r8_...) to verify.".to_string()),
                    http_status: None,
                    models_count: None,
                    model_found: None,
                    image_model_found: None,
                    luna_model_found: None,
                };
            };

            let endpoint = format!("{}/account", config.base_url.trim_end_matches('/'));
            let started = Instant::now();
            let response = match http
                .get(&endpoint)
                .bearer_auth(api_key)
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
                            "Could not reach Replicate endpoint {}: {err}",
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
                "Replicate verify",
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
                        "Replicate rejected this API token (HTTP {code}): {detail}"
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
                    status: if code >= 500 || code == 404 {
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

            let username = serde_json::from_str::<Value>(&body_text)
                .ok()
                .and_then(|v| {
                    v.get("username")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                });
            let summary = match username {
                Some(user) => {
                    format!("Replicate verified in {latency_ms}ms · authenticated as @{user}.")
                }
                None => format!("Replicate verified in {latency_ms}ms · Bearer token accepted."),
            };

            ByokVerificationState {
                status: ByokVerificationStatus::Verified,
                checked_at,
                latency_ms: Some(latency_ms),
                message: Some(summary),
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
                    "Replicate API token is not configured (connect one at /settings/byok/image)"
                        .to_string(),
                )
            })?;

            let model_slug = config.model.trim().trim_start_matches('/');
            let endpoint = format!(
                "{}/models/{model_slug}/predictions",
                config.base_url.trim_end_matches('/')
            );

            let payload = json!({
                "input": {
                    "prompt": req.prompt,
                    "aspect_ratio": replicate_aspect_ratio(req.aspect_ratio.as_deref()),
                    "output_format": "png",
                }
            });

            let response = http
                .post(&endpoint)
                .bearer_auth(api_key)
                .header("Prefer", "wait=60")
                .timeout(Duration::from_millis(config.timeout_ms.max(15_000)))
                .json(&payload)
                .send()
                .await
                .map_err(|e| FabricError::Internal(format!("Replicate request failed: {e}")))?;

            let status = response.status();
            let body_text = read_bounded_text_with_idle_timeout(
                response,
                MAX_PROVIDER_TEXT_RESPONSE_BYTES,
                Duration::from_millis(DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS),
                "Replicate",
            )
            .await?;

            if !status.is_success() {
                let err_msg = extract_provider_error(status.as_u16(), &endpoint, &body_text);
                return Err(FabricError::Internal(format!(
                    "Replicate API error: {err_msg}"
                )));
            }

            let parsed: Value = serde_json::from_str(&body_text)
                .map_err(|e| FabricError::Internal(format!("invalid JSON from Replicate: {e}")))?;

            let image_url = parsed
                .get("output")
                .and_then(|out| {
                    out.as_str().or_else(|| {
                        out.as_array()
                            .and_then(|arr| arr.first())
                            .and_then(Value::as_str)
                    })
                })
                .ok_or_else(|| {
                    FabricError::Internal(
                        "Replicate prediction did not return an output image URL".to_string(),
                    )
                })?
                .to_string();

            Ok(SunburstGenerateResult {
                image_id: format!("rep_{}", uuid::Uuid::new_v4().simple()),
                image_url,
                revised_prompt: None,
                usage: SunburstApiUsage::default(),
            })
        })
    }
}
