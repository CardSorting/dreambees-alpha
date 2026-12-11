// [LAYER: INFRASTRUCTURE]
//! `ByokProviderRouter`: resolves the target provider class through
//! `ByokProviderFactory`, enforces per-provider circuit breaking & latency
//! telemetry, applies bounded transient retries, and dispatches image
//! generation, text creative direction, and live verification probes across
//! heterogeneous wire protocols.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use chrono::Utc;

use crate::domain::{
    normalize_byok_provider_id, ByokChannel, ByokCircuitState, ByokProviderHealth,
    ByokRouteDescriptor, ByokVerificationState, ByokVerificationStatus, FabricError,
};
use crate::infrastructure::luna_client::{LunaClient, LunaConsultRequest, LunaConsultResult};
use crate::infrastructure::providers::factory::{ByokProviderFactory, RegisteredProviderSummary};
use crate::infrastructure::sunburst_client::{
    SunburstClientConfig, SunburstGenerateRequest, SunburstGenerateResult,
};
use crate::plumbing::SharedState;

const CIRCUIT_OPEN_THRESHOLD: u32 = 3;
const CIRCUIT_COOLDOWN: Duration = Duration::from_secs(30);
const TRANSIENT_RETRY_BACKOFF: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Default)]
struct ProviderCircuitEntry {
    success_count: u64,
    failure_count: u64,
    consecutive_failures: u32,
    avg_latency_ms: Option<f64>,
    last_error: Option<String>,
    last_success_at: Option<String>,
    last_failure_at: Option<String>,
    opened_until: Option<Instant>,
}

impl ProviderCircuitEntry {
    fn to_health(&self, provider_id: &str, now: Instant) -> ByokProviderHealth {
        let retry_after_secs = self
            .opened_until
            .and_then(|until| until.checked_duration_since(now))
            .map(|d| d.as_secs().max(1));

        let circuit_state = if retry_after_secs.is_some() {
            ByokCircuitState::Open
        } else if self.consecutive_failures > 0 {
            ByokCircuitState::Degraded
        } else {
            ByokCircuitState::Closed
        };

        ByokProviderHealth {
            provider_id: provider_id.to_string(),
            circuit_state,
            success_count: self.success_count,
            failure_count: self.failure_count,
            consecutive_failures: self.consecutive_failures,
            avg_latency_ms: self.avg_latency_ms.map(|v| v.round() as u64),
            last_error: self.last_error.clone(),
            last_success_at: self.last_success_at.clone(),
            last_failure_at: self.last_failure_at.clone(),
            retry_after_secs,
        }
    }

    fn record_success(&mut self, latency_ms: u64) {
        self.success_count = self.success_count.saturating_add(1);
        self.consecutive_failures = 0;
        self.opened_until = None;
        self.last_error = None;
        self.last_success_at = Some(Utc::now().to_rfc3339());
        self.avg_latency_ms = Some(match self.avg_latency_ms {
            Some(prev) => prev * 0.7 + (latency_ms as f64) * 0.3,
            None => latency_ms as f64,
        });
    }

    fn record_failure(&mut self, error: String, latency_ms: Option<u64>, now: Instant) {
        self.failure_count = self.failure_count.saturating_add(1);
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        self.last_error = Some(error);
        self.last_failure_at = Some(Utc::now().to_rfc3339());
        if let Some(ms) = latency_ms {
            self.avg_latency_ms = Some(match self.avg_latency_ms {
                Some(prev) => prev * 0.7 + (ms as f64) * 0.3,
                None => ms as f64,
            });
        }
        if self.consecutive_failures >= CIRCUIT_OPEN_THRESHOLD {
            self.opened_until = Some(now + CIRCUIT_COOLDOWN);
        }
    }
}

/// Classifies whether an upstream error is transient and safe for a single bounded retry.
/// Never retries client/auth errors (`400`, `401`, `403`, `404`, `422`, `BadRequest`).
fn is_transient_error(err: &FabricError) -> bool {
    match err {
        FabricError::BadRequest(_) | FabricError::Unauthorized | FabricError::NotFound(_) => false,
        FabricError::Internal(msg) => {
            let lower = msg.to_ascii_lowercase();
            if lower.contains("401")
                || lower.contains("403")
                || lower.contains("400")
                || lower.contains("422")
                || lower.contains("invalid_api_key")
                || lower.contains("unauthorized")
            {
                return false;
            }
            lower.contains("429")
                || lower.contains("502")
                || lower.contains("503")
                || lower.contains("504")
                || lower.contains("timed out")
                || lower.contains("timeout")
                || lower.contains("connection reset")
                || lower.contains("temporarily unavailable")
        }
        _ => false,
    }
}

/// Multi-protocol router dispatching BYOK calls to provider-specific adapters with
/// health telemetry, circuit breaking, and bounded transient retry protection.
#[derive(Clone)]
pub struct ByokProviderRouter {
    http: reqwest::Client,
    factory: ByokProviderFactory,
    circuits: SharedState<HashMap<String, ProviderCircuitEntry>>,
}

impl Default for ByokProviderRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl ByokProviderRouter {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .pool_max_idle_per_host(8)
            .tcp_nodelay(true)
            .build()
            .unwrap_or_default();
        Self {
            http,
            factory: ByokProviderFactory::new(),
            circuits: SharedState::new(HashMap::new()),
        }
    }

    pub fn factory(&self) -> &ByokProviderFactory {
        &self.factory
    }

    /// Returns the registered provider catalog across all channels or scoped to a single channel.
    pub fn catalog(&self, channel: Option<ByokChannel>) -> Vec<RegisteredProviderSummary> {
        match channel {
            Some(ch) => self.factory.catalog_for_channel(ch),
            None => self.factory.catalog(),
        }
    }

    /// Describes how the router will dispatch requests for a channel & config.
    pub fn describe_route(
        &self,
        channel: ByokChannel,
        config: &SunburstClientConfig,
    ) -> ByokRouteDescriptor {
        let adapter = self.factory.resolve_for_config(channel, config);
        let model = match channel {
            ByokChannel::Image => config.model.clone(),
            ByokChannel::Text => LunaClient::resolve_luna_model_for_config(config),
        };
        ByokRouteDescriptor {
            provider_id: adapter.id().to_string(),
            display_name: adapter.display_name().to_string(),
            channel,
            wire_protocol: adapter.wire_protocol(channel),
            auth_scheme: adapter.auth_scheme(),
            base_url: config.base_url.clone(),
            model,
            supports_keyless: adapter.supports_keyless(),
        }
    }

    /// Returns whether the resolved provider for `(channel, config)` allows keyless local requests.
    pub fn allows_keyless(&self, channel: ByokChannel, config: &SunburstClientConfig) -> bool {
        self.factory
            .resolve_for_config(channel, config)
            .supports_keyless()
    }

    /// Returns the current health and circuit-breaker state for a provider ID.
    pub fn health_snapshot(&self, provider_id: &str) -> ByokProviderHealth {
        let normalized = normalize_byok_provider_id(provider_id);
        let now = Instant::now();
        let guard = self.circuits.read();
        guard
            .get(&normalized)
            .map(|entry| entry.to_health(&normalized, now))
            .unwrap_or_else(|| ByokProviderHealth::healthy_default(normalized))
    }

    /// Returns live health telemetry for every registered provider in canonical factory order.
    pub fn all_health_snapshots(&self) -> Vec<ByokProviderHealth> {
        let now = Instant::now();
        let guard = self.circuits.read();
        self.factory
            .registered_ids()
            .into_iter()
            .map(|id| {
                guard
                    .get(id)
                    .map(|entry| entry.to_health(id, now))
                    .unwrap_or_else(|| ByokProviderHealth::healthy_default(id))
            })
            .collect()
    }

    /// Clears circuit-breaker failure state for a specific provider (or all providers when `None`).
    pub fn reset_circuit(&self, provider_id: Option<&str>) {
        let mut guard = self.circuits.write();
        match provider_id {
            Some(raw) if !raw.trim().is_empty() => {
                let normalized = normalize_byok_provider_id(raw);
                guard.remove(&normalized);
            }
            _ => {
                guard.clear();
            }
        }
    }

    fn check_circuit_open(&self, provider_id: &str, display_name: &str) -> Result<(), FabricError> {
        let now = Instant::now();
        let guard = self.circuits.read();
        if let Some(entry) = guard.get(provider_id) {
            if let Some(until) = entry.opened_until {
                if let Some(remaining) = until.checked_duration_since(now) {
                    let secs = remaining.as_secs().max(1);
                    return Err(FabricError::Internal(format!(
                        "{display_name} circuit breaker is open after {} consecutive failures; retry in {secs}s or reset circuit in Settings",
                        entry.consecutive_failures
                    )));
                }
            }
        }
        Ok(())
    }

    fn record_success(&self, provider_id: &str, latency_ms: u64) {
        let mut guard = self.circuits.write();
        guard
            .entry(provider_id.to_string())
            .or_default()
            .record_success(latency_ms);
    }

    fn record_failure(&self, provider_id: &str, error: String, latency_ms: Option<u64>) {
        let now = Instant::now();
        let mut guard = self.circuits.write();
        guard
            .entry(provider_id.to_string())
            .or_default()
            .record_failure(error, latency_ms, now);
    }

    /// Dispatches a live verification probe to the resolved provider adapter and updates health telemetry.
    /// Verification probes intentionally bypass an open circuit so users can actively recover a provider.
    pub async fn verify(
        &self,
        channel: ByokChannel,
        config: &SunburstClientConfig,
    ) -> ByokVerificationState {
        let adapter = self.factory.resolve_for_config(channel, config);
        let state = adapter.verify(&self.http, channel, config).await;
        match state.status {
            ByokVerificationStatus::Verified => {
                self.record_success(adapter.id(), state.latency_ms.unwrap_or(0));
            }
            ByokVerificationStatus::InvalidKey
            | ByokVerificationStatus::Unreachable
            | ByokVerificationStatus::Error => {
                let msg = state
                    .message
                    .clone()
                    .unwrap_or_else(|| "verification failed".to_string());
                self.record_failure(adapter.id(), msg, state.latency_ms);
            }
            ByokVerificationStatus::Unverified => {}
        }
        state
    }

    /// Dispatches an image generation request through the resolved image provider adapter
    /// with circuit-breaker gating and a single bounded retry on transient errors.
    pub async fn generate_image(
        &self,
        config: &SunburstClientConfig,
        req: &SunburstGenerateRequest,
        data_dir: Option<&Path>,
    ) -> Result<SunburstGenerateResult, FabricError> {
        let adapter = self.factory.resolve_for_config(ByokChannel::Image, config);
        self.check_circuit_open(adapter.id(), adapter.display_name())?;

        let started = Instant::now();
        let mut attempt = 0u8;
        loop {
            match adapter
                .generate_image(&self.http, config, req, data_dir)
                .await
            {
                Ok(result) => {
                    self.record_success(adapter.id(), started.elapsed().as_millis() as u64);
                    return Ok(result);
                }
                Err(err) if attempt == 0 && is_transient_error(&err) => {
                    attempt = 1;
                    tokio::time::sleep(TRANSIENT_RETRY_BACKOFF).await;
                }
                Err(err) => {
                    let elapsed = started.elapsed().as_millis() as u64;
                    if !matches!(err, FabricError::BadRequest(_)) {
                        self.record_failure(adapter.id(), err.to_string(), Some(elapsed));
                    }
                    return Err(err);
                }
            }
        }
    }

    /// Dispatches a text/Luna creative direction turn through the resolved text provider adapter
    /// with circuit-breaker gating and a single bounded retry on transient errors.
    pub async fn consult_text(
        &self,
        config: &SunburstClientConfig,
        req: &LunaConsultRequest,
    ) -> Result<LunaConsultResult, FabricError> {
        let adapter = self.factory.resolve_for_config(ByokChannel::Text, config);
        self.check_circuit_open(adapter.id(), adapter.display_name())?;

        let started = Instant::now();
        let mut attempt = 0u8;
        loop {
            match adapter.consult_text(&self.http, config, req).await {
                Ok(result) => {
                    self.record_success(adapter.id(), started.elapsed().as_millis() as u64);
                    return Ok(result);
                }
                Err(err) if attempt == 0 && is_transient_error(&err) => {
                    attempt = 1;
                    tokio::time::sleep(TRANSIENT_RETRY_BACKOFF).await;
                }
                Err(err) => {
                    let elapsed = started.elapsed().as_millis() as u64;
                    if !matches!(err, FabricError::BadRequest(_)) {
                        self.record_failure(adapter.id(), err.to_string(), Some(elapsed));
                    }
                    return Err(err);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ByokAuthScheme, ByokWireProtocol};

    #[test]
    fn router_describes_native_wire_protocols_and_auth_schemes() {
        let router = ByokProviderRouter::new();

        let mut anthropic_cfg = SunburstClientConfig::default_for_channel(ByokChannel::Text);
        anthropic_cfg.provider_id = "anthropic".to_string();
        anthropic_cfg.base_url = "https://api.anthropic.com/v1".to_string();
        anthropic_cfg.luna_model = "claude-sonnet-5-5".to_string();
        let anthropic_route = router.describe_route(ByokChannel::Text, &anthropic_cfg);
        assert_eq!(anthropic_route.provider_id, "anthropic");
        assert_eq!(
            anthropic_route.wire_protocol,
            ByokWireProtocol::AnthropicMessages
        );
        assert_eq!(anthropic_route.auth_scheme, ByokAuthScheme::AnthropicApiKey);

        let mut bfl_cfg = SunburstClientConfig::default_for_channel(ByokChannel::Image);
        bfl_cfg.provider_id = "bfl".to_string();
        bfl_cfg.base_url = "https://api.bfl.ai/v1".to_string();
        bfl_cfg.model = "flux-3.1-image".to_string();
        let bfl_route = router.describe_route(ByokChannel::Image, &bfl_cfg);
        assert_eq!(bfl_route.provider_id, "bfl");
        assert_eq!(bfl_route.wire_protocol, ByokWireProtocol::BflFlux);
        assert_eq!(bfl_route.auth_scheme, ByokAuthScheme::BflXKey);

        let mut fal_cfg = SunburstClientConfig::default_for_channel(ByokChannel::Image);
        fal_cfg.provider_id = "fal".to_string();
        fal_cfg.base_url = "https://fal.run".to_string();
        fal_cfg.model = "fal-ai/flux-2-pro".to_string();
        let fal_route = router.describe_route(ByokChannel::Image, &fal_cfg);
        assert_eq!(fal_route.wire_protocol, ByokWireProtocol::FalRun);
        assert_eq!(fal_route.auth_scheme, ByokAuthScheme::FalKey);

        let mut replicate_cfg = SunburstClientConfig::default_for_channel(ByokChannel::Image);
        replicate_cfg.provider_id = "replicate".to_string();
        replicate_cfg.base_url = "https://api.replicate.com/v1".to_string();
        replicate_cfg.model = "black-forest-labs/flux-2-pro".to_string();
        let replicate_route = router.describe_route(ByokChannel::Image, &replicate_cfg);
        assert_eq!(
            replicate_route.wire_protocol,
            ByokWireProtocol::ReplicatePredictions
        );
        assert_eq!(replicate_route.auth_scheme, ByokAuthScheme::Bearer);

        let mut ideogram_cfg = SunburstClientConfig::default_for_channel(ByokChannel::Image);
        ideogram_cfg.provider_id = "ideogram".to_string();
        ideogram_cfg.base_url = "https://api.ideogram.ai".to_string();
        ideogram_cfg.model = "ideogram-v3-quality".to_string();
        let ideogram_route = router.describe_route(ByokChannel::Image, &ideogram_cfg);
        assert_eq!(ideogram_route.wire_protocol, ByokWireProtocol::IdeogramV3);
        assert_eq!(ideogram_route.auth_scheme, ByokAuthScheme::IdeogramApiKey);

        let mut stability_cfg = SunburstClientConfig::default_for_channel(ByokChannel::Image);
        stability_cfg.provider_id = "stability".to_string();
        stability_cfg.base_url = "https://api.stability.ai".to_string();
        stability_cfg.model = "stable-image-ultra".to_string();
        let stability_route = router.describe_route(ByokChannel::Image, &stability_cfg);
        assert_eq!(
            stability_route.wire_protocol,
            ByokWireProtocol::StabilityV2Beta
        );
        assert_eq!(stability_route.auth_scheme, ByokAuthScheme::Bearer);

        let mut deepseek_cfg = SunburstClientConfig::default_for_channel(ByokChannel::Text);
        deepseek_cfg.provider_id = "deepseek".to_string();
        deepseek_cfg.base_url = "https://api.deepseek.com/v1".to_string();
        deepseek_cfg.luna_model = "deepseek-flash".to_string();
        let deepseek_route = router.describe_route(ByokChannel::Text, &deepseek_cfg);
        assert_eq!(deepseek_route.provider_id, "deepseek");
        assert_eq!(deepseek_route.wire_protocol, ByokWireProtocol::OpenAiChat);
    }

    #[test]
    fn router_circuit_breaker_opens_fast_fails_and_resets() {
        let router = ByokProviderRouter::new();
        assert_eq!(
            router.health_snapshot("replicate").circuit_state,
            ByokCircuitState::Closed
        );

        router.record_failure("replicate", "HTTP 503".to_string(), Some(120));
        let h1 = router.health_snapshot("replicate");
        assert_eq!(h1.circuit_state, ByokCircuitState::Degraded);
        assert_eq!(h1.consecutive_failures, 1);
        assert!(router.check_circuit_open("replicate", "Replicate").is_ok());

        router.record_failure("replicate", "HTTP 503".to_string(), Some(180));
        router.record_failure("replicate", "HTTP 503".to_string(), Some(210));
        let h3 = router.health_snapshot("replicate");
        assert_eq!(h3.circuit_state, ByokCircuitState::Open);
        assert_eq!(h3.consecutive_failures, 3);
        assert!(h3.retry_after_secs.is_some());
        assert!(router.check_circuit_open("replicate", "Replicate").is_err());

        // Reset restores healthy closed state
        router.reset_circuit(Some("replicate"));
        let reset = router.health_snapshot("replicate");
        assert_eq!(reset.circuit_state, ByokCircuitState::Closed);
        assert_eq!(reset.consecutive_failures, 0);
        assert!(router.check_circuit_open("replicate", "Replicate").is_ok());
    }

    #[test]
    fn transient_error_classifier_skips_auth_and_retries_upstream_5xx() {
        assert!(!is_transient_error(&FabricError::BadRequest(
            "missing key".to_string()
        )));
        assert!(!is_transient_error(&FabricError::Internal(
            "API error: HTTP 401 unauthorized".to_string()
        )));
        assert!(is_transient_error(&FabricError::Internal(
            "API error: HTTP 429 rate limited".to_string()
        )));
        assert!(is_transient_error(&FabricError::Internal(
            "API error: HTTP 503 service unavailable".to_string()
        )));
    }
}
