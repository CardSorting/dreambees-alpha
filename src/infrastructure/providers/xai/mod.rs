// [LAYER: INFRASTRUCTURE]
//! xAI Grok provider adapter for both Grok Imagine 2.0 image generation (`/v1/images/generations`)
//! and Grok 4.7 / 4.20 text & reasoning (`/v1/chat/completions` + `/v1/models`).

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

#[derive(Debug, Default)]
pub struct XaiProvider;

impl XaiProvider {
    pub fn new() -> Self {
        Self
    }
}

impl ByokProviderAdapter for XaiProvider {
    fn id(&self) -> &'static str {
        "xai"
    }

    fn display_name(&self) -> &'static str {
        "xAI Grok"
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
        Box::pin(verify_openai_models_endpoint(http, channel, config, &[]))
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
            &[],
            false,
        ))
    }

    fn consult_text<'a>(
        &'a self,
        http: &'a reqwest::Client,
        config: &'a SunburstClientConfig,
        req: &'a LunaConsultRequest,
    ) -> ProviderFuture<'a, Result<LunaConsultResult, FabricError>> {
        Box::pin(consult_openai_chat_completions(http, config, req, &[]))
    }
}
