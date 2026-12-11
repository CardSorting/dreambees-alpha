// [LAYER: INFRASTRUCTURE]
//! OpenRouter multi-provider gateway adapter with attribution headers
//! (`HTTP-Referer` & `X-Title`) for both Image and AI Text generation.

use std::path::Path;

use crate::domain::{
    ByokAuthScheme, ByokChannel, ByokVerificationState, ByokWireProtocol, FabricError,
};
use crate::infrastructure::luna_client::{LunaConsultRequest, LunaConsultResult};
use crate::infrastructure::providers::common::{
    consult_openai_chat_completions, generate_openai_compatible_image,
    verify_openai_models_endpoint,
};
use crate::infrastructure::providers::{ByokProviderAdapter, ProviderFuture};
use crate::infrastructure::sunburst_client::{
    SunburstClientConfig, SunburstGenerateRequest, SunburstGenerateResult,
};

const OPENROUTER_HEADERS: &[(&str, &str)] = &[
    ("HTTP-Referer", "https://dreambees.local"),
    ("X-Title", "Dreambees Nova Studio"),
];

#[derive(Debug, Default)]
pub struct OpenRouterProvider;

impl OpenRouterProvider {
    pub fn new() -> Self {
        Self
    }
}

impl ByokProviderAdapter for OpenRouterProvider {
    fn id(&self) -> &'static str {
        "openrouter"
    }

    fn display_name(&self) -> &'static str {
        "OpenRouter"
    }

    fn supported_channels(&self) -> &'static [ByokChannel] {
        &[ByokChannel::Image, ByokChannel::Text]
    }

    fn wire_protocol(&self, channel: ByokChannel) -> ByokWireProtocol {
        match channel {
            ByokChannel::Image => ByokWireProtocol::OpenAiImages,
            ByokChannel::Text => ByokWireProtocol::OpenAiChat,
        }
    }

    fn auth_scheme(&self) -> ByokAuthScheme {
        ByokAuthScheme::Bearer
    }

    fn verify<'a>(
        &'a self,
        http: &'a reqwest::Client,
        channel: ByokChannel,
        config: &'a SunburstClientConfig,
    ) -> ProviderFuture<'a, ByokVerificationState> {
        Box::pin(verify_openai_models_endpoint(
            http,
            channel,
            config,
            OPENROUTER_HEADERS,
        ))
    }

    fn generate_image<'a>(
        &'a self,
        http: &'a reqwest::Client,
        config: &'a SunburstClientConfig,
        req: &'a SunburstGenerateRequest,
        data_dir: Option<&'a Path>,
    ) -> ProviderFuture<'a, Result<SunburstGenerateResult, FabricError>> {
        Box::pin(generate_openai_compatible_image(
            http,
            config,
            req,
            data_dir,
            OPENROUTER_HEADERS,
            false,
        ))
    }

    fn consult_text<'a>(
        &'a self,
        http: &'a reqwest::Client,
        config: &'a SunburstClientConfig,
        req: &'a LunaConsultRequest,
    ) -> ProviderFuture<'a, Result<LunaConsultResult, FabricError>> {
        Box::pin(consult_openai_chat_completions(
            http,
            config,
            req,
            OPENROUTER_HEADERS,
        ))
    }
}
