// [LAYER: INFRASTRUCTURE]
//! Stability AI v2beta native image generation provider adapter.
//! Uses `Authorization: Bearer <sk-...>`, `GET {base_url}/v1/user/account` for verification,
//! and pure-Rust `multipart/form-data` against `POST {base_url}/v2beta/stable-image/generate/{ultra|core|sd3}`.

use std::path::Path;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::Value;

use crate::domain::{
    ByokAuthScheme, ByokChannel, ByokVerificationState, ByokVerificationStatus, ByokWireProtocol,
    FabricError,
};
use crate::infrastructure::providers::common::{
    extract_provider_error, persist_or_encode_b64_png, read_bounded_text_with_idle_timeout,
    DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS, MAX_PROVIDER_IMAGE_RESPONSE_BYTES,
    MAX_PROVIDER_TEXT_RESPONSE_BYTES,
};
use crate::infrastructure::providers::{ByokProviderAdapter, ProviderFuture};
use crate::infrastructure::sunburst_client::{
    SunburstApiUsage, SunburstClientConfig, SunburstGenerateRequest, SunburstGenerateResult,
};

#[derive(Debug, Default)]
pub struct StabilityProvider;

impl StabilityProvider {
    pub fn new() -> Self {
        Self
    }
}

fn stability_aspect_ratio(aspect_ratio: Option<&str>) -> &'static str {
    match aspect_ratio.map(str::trim) {
        Some("16:9") => "16:9",
        Some("9:16") => "9:16",
        Some("4:3") => "4:3",
        Some("3:4") => "3:4",
        _ => "1:1",
    }
}

fn stability_endpoint_segment(model: &str) -> (&'static str, Option<&str>) {
    let trimmed = model.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("core") {
        ("core", None)
    } else if lower.contains("sd3") {
        ("sd3", Some(trimmed))
    } else {
        ("ultra", None)
    }
}

/// Builds a standards-compliant `multipart/form-data` body with zero external dependencies.
fn build_multipart_fields(fields: &[(&str, &str)]) -> (String, Vec<u8>) {
    let boundary = format!("----DreambeesStability{}", uuid::Uuid::new_v4().simple());
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

impl ByokProviderAdapter for StabilityProvider {
    fn id(&self) -> &'static str {
        "stability"
    }

    fn display_name(&self) -> &'static str {
        "Stability AI"
    }

    fn supported_channels(&self) -> &'static [ByokChannel] {
        &[ByokChannel::Image]
    }

    fn wire_protocol(&self, _channel: ByokChannel) -> ByokWireProtocol {
        ByokWireProtocol::StabilityV2Beta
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
                    message: Some("Enter a Stability AI API key (sk-...) to verify.".to_string()),
                    http_status: None,
                    models_count: None,
                    model_found: None,
                    image_model_found: None,
                    luna_model_found: None,
                };
            };

            let endpoint = format!("{}/v1/user/account", config.base_url.trim_end_matches('/'));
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
                            "Could not reach Stability AI endpoint {}: {err}",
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
                "Stability AI verify",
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
                        "Stability AI rejected this API key (HTTP {code}): {detail}"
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

            ByokVerificationState {
                status: ByokVerificationStatus::Verified,
                checked_at,
                latency_ms: Some(latency_ms),
                message: Some(format!(
                    "Stability AI v2beta verified in {latency_ms}ms · Bearer key accepted."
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
        data_dir: Option<&'a Path>,
    ) -> ProviderFuture<'a, Result<SunburstGenerateResult, FabricError>> {
        Box::pin(async move {
            let api_key = config.api_key.as_deref().ok_or_else(|| {
                FabricError::BadRequest(
                    "Stability AI API key is not configured (connect one at /settings/byok/image)"
                        .to_string(),
                )
            })?;

            let (segment, sd3_model) = stability_endpoint_segment(&config.model);
            let endpoint = format!(
                "{}/v2beta/stable-image/generate/{segment}",
                config.base_url.trim_end_matches('/')
            );

            let aspect = stability_aspect_ratio(req.aspect_ratio.as_deref());
            let mut fields = vec![
                ("prompt", req.prompt.as_str()),
                ("output_format", "png"),
                ("aspect_ratio", aspect),
            ];
            if let Some(model_name) = sd3_model {
                fields.push(("model", model_name));
            }
            let (content_type, body) = build_multipart_fields(&fields);

            let response = http
                .post(&endpoint)
                .bearer_auth(api_key)
                .header("Accept", "application/json")
                .header("Content-Type", content_type)
                .timeout(Duration::from_millis(config.timeout_ms.max(15_000)))
                .body(body)
                .send()
                .await
                .map_err(|e| FabricError::Internal(format!("Stability AI request failed: {e}")))?;

            let status = response.status();
            let body_text = read_bounded_text_with_idle_timeout(
                response,
                MAX_PROVIDER_IMAGE_RESPONSE_BYTES,
                Duration::from_millis(DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS),
                "Stability AI",
            )
            .await?;

            if !status.is_success() {
                let err_msg = extract_provider_error(status.as_u16(), &endpoint, &body_text);
                return Err(FabricError::Internal(format!(
                    "Stability AI API error: {err_msg}"
                )));
            }

            let parsed: Value = serde_json::from_str(&body_text).map_err(|e| {
                FabricError::Internal(format!("invalid JSON from Stability AI: {e}"))
            })?;

            let image_id = format!("stab_{}", uuid::Uuid::new_v4().simple());
            let image_url = if let Some(b64) = parsed.get("image").and_then(Value::as_str) {
                persist_or_encode_b64_png(&image_id, b64, data_dir)?
            } else if let Some(url) = parsed.get("url").and_then(Value::as_str) {
                url.to_string()
            } else {
                return Err(FabricError::Internal(
                    "Stability AI response missing base64 image field".to_string(),
                ));
            };

            Ok(SunburstGenerateResult {
                image_id,
                image_url,
                revised_prompt: None,
                usage: SunburstApiUsage::default(),
            })
        })
    }
}
