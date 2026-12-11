// [LAYER: INFRASTRUCTURE]
//! OpenAI provider adapter (`gpt-image-2.6-sunburst` / `gpt-image-1` image generation
//! and `gpt-6-luna` / `gpt-4.1` text direction via `/v1/responses` with `/v1/chat/completions` fallback).

use std::path::Path;

use crate::domain::{
    ByokAuthScheme, ByokChannel, ByokVerificationState, ByokWireProtocol, FabricError,
};
use crate::infrastructure::luna_client::{LunaClient, LunaConsultRequest, LunaConsultResult};
use crate::infrastructure::providers::common::{
    consult_openai_chat_completions, generate_openai_compatible_image,
    verify_openai_models_endpoint,
};
use crate::infrastructure::providers::{ByokProviderAdapter, ProviderFuture};
use crate::infrastructure::sunburst_client::{
    SunburstClientConfig, SunburstGenerateRequest, SunburstGenerateResult,
};

#[derive(Debug, Default)]
pub struct OpenAiProvider {
    luna: LunaClient,
}

impl OpenAiProvider {
    pub fn new() -> Self {
        Self {
            luna: LunaClient::new(),
        }
    }
}

impl ByokProviderAdapter for OpenAiProvider {
    fn id(&self) -> &'static str {
        "openai"
    }

    fn display_name(&self) -> &'static str {
        "OpenAI"
    }

    fn supported_channels(&self) -> &'static [ByokChannel] {
        &[ByokChannel::Image, ByokChannel::Text]
    }

    fn wire_protocol(&self, channel: ByokChannel) -> ByokWireProtocol {
        match channel {
            ByokChannel::Image => ByokWireProtocol::OpenAiImages,
            ByokChannel::Text => ByokWireProtocol::OpenAiResponses,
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
            true,
        ))
    }

    fn consult_text<'a>(
        &'a self,
        http: &'a reqwest::Client,
        config: &'a SunburstClientConfig,
        req: &'a LunaConsultRequest,
    ) -> ProviderFuture<'a, Result<LunaConsultResult, FabricError>> {
        Box::pin(async move {
            match self.luna.consult_with_client(http, config, req).await {
                Ok(res) => Ok(res),
                Err(FabricError::Internal(msg))
                    if msg.contains("HTTP 404") || msg.contains("HTTP 405") =>
                {
                    consult_openai_chat_completions(http, config, req, &[]).await
                }
                Err(err) => Err(err),
            }
        })
    }
}
