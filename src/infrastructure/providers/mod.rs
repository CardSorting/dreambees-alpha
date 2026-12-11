// [LAYER: INFRASTRUCTURE]
//! Scalable BYOK provider architecture: per-provider adapter directories,
//! a canonical `ByokProviderFactory`, and a multi-protocol `ByokProviderRouter`.

pub mod anthropic;
pub mod bfl;
pub mod cerebras;
pub mod cohere;
pub mod common;
pub mod deepseek;
pub mod factory;
pub mod fal;
pub mod fireworks;
pub mod gemini;
pub mod groq;
pub mod ideogram;
pub mod local;
pub mod mistral;
pub mod openai;
pub mod openrouter;
pub mod replicate;
pub mod router;
pub mod stability;
pub mod together;
pub mod xai;

use std::future::Future;
use std::path::Path;
use std::pin::Pin;

use crate::domain::{
    ByokAuthScheme, ByokChannel, ByokVerificationState, ByokWireProtocol, FabricError,
};
use crate::infrastructure::luna_client::{LunaConsultRequest, LunaConsultResult};
use crate::infrastructure::sunburst_client::{
    SunburstClientConfig, SunburstGenerateRequest, SunburstGenerateResult,
};

pub use factory::{ByokProviderFactory, RegisteredProviderSummary};
pub use router::ByokProviderRouter;

/// Boxed `Send` future returned by `ByokProviderAdapter` async methods (zero proc-macro overhead).
pub type ProviderFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Uniform interface implemented by every essential BYOK provider class.
pub trait ByokProviderAdapter: Send + Sync {
    /// Canonical provider identifier (e.g. `"openai"`, `"anthropic"`, `"bfl"`, `"fal"`).
    fn id(&self) -> &'static str;

    /// Human-readable provider display name.
    fn display_name(&self) -> &'static str;

    /// Channels supported by this provider (`Image`, `Text`, or both).
    fn supported_channels(&self) -> &'static [ByokChannel];

    /// Primary wire protocol spoken for a given channel.
    fn wire_protocol(&self, channel: ByokChannel) -> ByokWireProtocol;

    /// Authentication header scheme required by this provider.
    fn auth_scheme(&self) -> ByokAuthScheme;

    /// Whether this provider allows unauthenticated local/proxy requests.
    fn supports_keyless(&self) -> bool {
        false
    }

    /// Probes connectivity, authentication, latency, and model availability.
    fn verify<'a>(
        &'a self,
        http: &'a reqwest::Client,
        channel: ByokChannel,
        config: &'a SunburstClientConfig,
    ) -> ProviderFuture<'a, ByokVerificationState>;

    /// Generates an image through this provider's native or OpenAI-compatible wire protocol.
    fn generate_image<'a>(
        &'a self,
        _http: &'a reqwest::Client,
        _config: &'a SunburstClientConfig,
        _req: &'a SunburstGenerateRequest,
        _data_dir: Option<&'a Path>,
    ) -> ProviderFuture<'a, Result<SunburstGenerateResult, FabricError>> {
        let name = self.display_name().to_string();
        Box::pin(async move {
            Err(FabricError::BadRequest(format!(
                "{name} does not support image generation; configure it under AI Text Models BYOK"
            )))
        })
    }

    /// Runs a Luna creative art-direction turn through this provider's text generation protocol.
    fn consult_text<'a>(
        &'a self,
        _http: &'a reqwest::Client,
        _config: &'a SunburstClientConfig,
        _req: &'a LunaConsultRequest,
    ) -> ProviderFuture<'a, Result<LunaConsultResult, FabricError>> {
        let name = self.display_name().to_string();
        Box::pin(async move {
            Err(FabricError::BadRequest(format!(
                "{name} does not support text generation; configure it under Image Models BYOK"
            )))
        })
    }
}
