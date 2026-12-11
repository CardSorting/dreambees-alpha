// [LAYER: INFRASTRUCTURE]
//! Local & custom OpenAI-compatible gateway provider adapters:
//! - `LiteLlmProvider` (`litellm`) for self-hosted LiteLLM / Flux / SD image & text proxies
//! - `OllamaProvider` (`ollama`) for local Ollama / vLLM text inference servers
//! - `CustomProvider` (`custom`) for arbitrary OpenAI-compatible endpoints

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

#[derive(Debug)]
pub struct LocalGatewayProvider {
    id: &'static str,
    display_name: &'static str,
    channels: &'static [ByokChannel],
    keyless: bool,
    luna: LunaClient,
}

impl LocalGatewayProvider {
    pub fn litellm() -> Self {
        Self {
            id: "litellm",
            display_name: "Local / LiteLLM Proxy",
            channels: &[ByokChannel::Image, ByokChannel::Text],
            keyless: true,
            luna: LunaClient::new(),
        }
    }

    pub fn ollama() -> Self {
        Self {
            id: "ollama",
            display_name: "Local Ollama / LiteLLM",
            channels: &[ByokChannel::Text],
            keyless: true,
            luna: LunaClient::new(),
        }
    }

    pub fn custom() -> Self {
        Self {
            id: "custom",
            display_name: "Custom OpenAI-Compatible Endpoint",
            channels: &[ByokChannel::Image, ByokChannel::Text],
            keyless: false,
            luna: LunaClient::new(),
        }
    }
}

impl ByokProviderAdapter for LocalGatewayProvider {
    fn id(&self) -> &'static str {
        self.id
    }

    fn display_name(&self) -> &'static str {
        self.display_name
    }

    fn supported_channels(&self) -> &'static [ByokChannel] {
        self.channels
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

    fn supports_keyless(&self) -> bool {
        self.keyless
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
        Box::pin(async move {
            if self.id == "custom" {
                match consult_openai_chat_completions(http, config, req, &[]).await {
                    Ok(res) => Ok(res),
                    Err(FabricError::Internal(msg))
                        if msg.contains("HTTP 404") || msg.contains("HTTP 405") =>
                    {
                        self.luna.consult(config, req).await
                    }
                    Err(err) => Err(err),
                }
            } else {
                consult_openai_chat_completions(http, config, req, &[]).await
            }
        })
    }
}
