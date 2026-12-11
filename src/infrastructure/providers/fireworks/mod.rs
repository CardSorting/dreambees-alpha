// [LAYER: INFRASTRUCTURE]
//! Fireworks AI serverless open-weights text inference provider adapter (`/inference/v1/chat/completions`).

use crate::domain::{
    ByokAuthScheme, ByokChannel, ByokVerificationState, ByokWireProtocol, FabricError,
};
use crate::infrastructure::luna_client::{LunaConsultRequest, LunaConsultResult};
use crate::infrastructure::providers::common::{
    consult_openai_chat_completions, verify_openai_models_endpoint,
};
use crate::infrastructure::providers::{ByokProviderAdapter, ProviderFuture};
use crate::infrastructure::sunburst_client::SunburstClientConfig;

#[derive(Debug, Default)]
pub struct FireworksProvider;

impl FireworksProvider {
    pub fn new() -> Self {
        Self
    }
}

impl ByokProviderAdapter for FireworksProvider {
    fn id(&self) -> &'static str {
        "fireworks"
    }

    fn display_name(&self) -> &'static str {
        "Fireworks AI"
    }

    fn supported_channels(&self) -> &'static [ByokChannel] {
        &[ByokChannel::Text]
    }

    fn wire_protocol(&self, _channel: ByokChannel) -> ByokWireProtocol {
        ByokWireProtocol::OpenAiChat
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

    fn consult_text<'a>(
        &'a self,
        http: &'a reqwest::Client,
        config: &'a SunburstClientConfig,
        req: &'a LunaConsultRequest,
    ) -> ProviderFuture<'a, Result<LunaConsultResult, FabricError>> {
        Box::pin(consult_openai_chat_completions(http, config, req, &[]))
    }
}
