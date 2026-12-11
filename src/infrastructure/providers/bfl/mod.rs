// [LAYER: INFRASTRUCTURE]
//! Black Forest Labs (FLUX) native image generation provider adapter.
//! Uses BFL's `x-key` authentication header, `POST {base_url}/{model}`, and
//! optional async polling via `polling_url` / `get_result`.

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
pub struct BflProvider;

impl BflProvider {
    pub fn new() -> Self {
        Self
    }
}

fn bfl_dimensions(aspect_ratio: Option<&str>) -> (u32, u32) {
    match aspect_ratio.map(str::trim) {
        Some("16:9") => (1344, 768),
        Some("9:16") => (768, 1344),
        Some("4:3") => (1152, 896),
        Some("3:4") => (896, 1152),
        _ => (1024, 1024),
    }
}

impl ByokProviderAdapter for BflProvider {
    fn id(&self) -> &'static str {
        "bfl"
    }

    fn display_name(&self) -> &'static str {
        "Black Forest Labs · FLUX"
    }

    fn supported_channels(&self) -> &'static [ByokChannel] {
        &[ByokChannel::Image]
    }

    fn wire_protocol(&self, _channel: ByokChannel) -> ByokWireProtocol {
        ByokWireProtocol::BflFlux
    }

    fn auth_scheme(&self) -> ByokAuthScheme {
        ByokAuthScheme::BflXKey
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
                    message: Some("Enter a Black Forest Labs x-key to verify.".to_string()),
                    http_status: None,
                    models_count: None,
                    model_found: None,
                    image_model_found: None,
                    luna_model_found: None,
                };
            };

            // Probe `GET {base_url}/get_result?id=probe` (or `/models` on proxies) with `x-key`.
            // BFL returns 401/403 for invalid keys and 200/400/404/422 for authenticated requests.
            let endpoint = format!(
                "{}/get_result?id=probe",
                config.base_url.trim_end_matches('/')
            );
            let started = Instant::now();
            let response = match http
                .get(&endpoint)
                .header("x-key", api_key)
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
                            "Could not reach BFL endpoint {}: {err}",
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
                "BFL verify",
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
                    message: Some(format!("BFL rejected this x-key (HTTP {code}): {detail}")),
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
                    "BFL FLUX endpoint verified in {latency_ms}ms · x-key accepted."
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
                    "Black Forest Labs API key is not configured (connect one at /settings/byok/image)"
                        .to_string(),
                )
            })?;
            let (width, height) = bfl_dimensions(req.aspect_ratio.as_deref());
            let endpoint = format!(
                "{}/{}",
                config.base_url.trim_end_matches('/'),
                config.model.trim_start_matches('/')
            );

            let payload = json!({
                "prompt": req.prompt,
                "width": width,
                "height": height,
            });

            let response = http
                .post(&endpoint)
                .header("x-key", api_key)
                .timeout(Duration::from_millis(config.timeout_ms.max(10_000)))
                .json(&payload)
                .send()
                .await
                .map_err(|e| FabricError::Internal(format!("BFL request failed: {e}")))?;

            let status = response.status();
            let body_text = read_bounded_text_with_idle_timeout(
                response,
                MAX_PROVIDER_TEXT_RESPONSE_BYTES,
                Duration::from_millis(DEFAULT_PROVIDER_CHUNK_IDLE_TIMEOUT_MS),
                "BFL",
            )
            .await?;

            if !status.is_success() {
                let err_msg = extract_provider_error(status.as_u16(), &endpoint, &body_text);
                return Err(FabricError::Internal(format!("BFL API error: {err_msg}")));
            }

            let parsed: Value = serde_json::from_str(&body_text)
                .map_err(|e| FabricError::Internal(format!("invalid JSON from BFL: {e}")))?;

            // Direct result if proxy returned `result.sample` or `url`, otherwise poll `polling_url`.
            let direct_url = parsed
                .get("result")
                .and_then(|r| r.get("sample"))
                .and_then(Value::as_str)
                .or_else(|| parsed.get("url").and_then(Value::as_str))
                .map(ToOwned::to_owned);

            let image_url = if let Some(url) = direct_url {
                url
            } else {
                let polling_url = parsed
                    .get("polling_url")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .or_else(|| {
                        parsed.get("id").and_then(Value::as_str).map(|id| {
                            format!(
                                "{}/get_result?id={}",
                                config.base_url.trim_end_matches('/'),
                                id
                            )
                        })
                    })
                    .ok_or_else(|| {
                        FabricError::Internal("BFL response missing polling_url and id".to_string())
                    })?;

                let mut resolved = None;
                for _ in 0..30 {
                    tokio::time::sleep(Duration::from_millis(600)).await;
                    let poll_resp = http
                        .get(&polling_url)
                        .header("x-key", api_key)
                        .timeout(Duration::from_secs(10))
                        .send()
                        .await
                        .map_err(|e| FabricError::Internal(format!("BFL poll failed: {e}")))?;
                    let poll_text = read_bounded_text_with_idle_timeout(
                        poll_resp,
                        MAX_PROVIDER_TEXT_RESPONSE_BYTES,
                        Duration::from_secs(10),
                        "BFL poll",
                    )
                    .await
                    .unwrap_or_default();
                    let poll_val: Value = serde_json::from_str(&poll_text).unwrap_or_default();
                    let state = poll_val.get("status").and_then(Value::as_str).unwrap_or("");
                    if state.eq_ignore_ascii_case("Ready") {
                        resolved = poll_val
                            .get("result")
                            .and_then(|r| r.get("sample"))
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned);
                        break;
                    }
                    if state.eq_ignore_ascii_case("Error")
                        || state.eq_ignore_ascii_case("Content Moderated")
                    {
                        return Err(FabricError::Internal(format!(
                            "BFL generation failed with status: {state}"
                        )));
                    }
                }
                resolved.ok_or_else(|| {
                    FabricError::Internal(
                        "BFL image generation timed out while polling".to_string(),
                    )
                })?
            };

            Ok(SunburstGenerateResult {
                image_id: format!("bfl_{}", uuid::Uuid::new_v4().simple()),
                image_url,
                revised_prompt: None,
                usage: SunburstApiUsage::default(),
            })
        })
    }
}
