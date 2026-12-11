// [LAYER: INFRASTRUCTURE]
//! Canonical `ByokProviderFactory`: registers and constructs per-provider adapter
//! instances by normalized provider ID or endpoint URL, and exposes the live
//! provider catalog for both Image Models and AI Text Models BYOK.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;

use crate::domain::{
    infer_provider_id_from_url_for_channel, normalize_byok_provider_id, ByokAuthScheme,
    ByokChannel, ByokWireProtocol, FabricError,
};
use crate::infrastructure::providers::anthropic::AnthropicProvider;
use crate::infrastructure::providers::bfl::BflProvider;
use crate::infrastructure::providers::cerebras::CerebrasProvider;
use crate::infrastructure::providers::cohere::CohereProvider;
use crate::infrastructure::providers::deepseek::DeepSeekProvider;
use crate::infrastructure::providers::fal::FalProvider;
use crate::infrastructure::providers::fireworks::FireworksProvider;
use crate::infrastructure::providers::gemini::GeminiProvider;
use crate::infrastructure::providers::groq::GroqProvider;
use crate::infrastructure::providers::ideogram::IdeogramProvider;
use crate::infrastructure::providers::local::LocalGatewayProvider;
use crate::infrastructure::providers::mistral::MistralProvider;
use crate::infrastructure::providers::openai::OpenAiProvider;
use crate::infrastructure::providers::openrouter::OpenRouterProvider;
use crate::infrastructure::providers::replicate::ReplicateProvider;
use crate::infrastructure::providers::stability::StabilityProvider;
use crate::infrastructure::providers::together::TogetherProvider;
use crate::infrastructure::providers::xai::XaiProvider;
use crate::infrastructure::providers::ByokProviderAdapter;
use crate::infrastructure::sunburst_client::SunburstClientConfig;

/// Public descriptor for a provider registered in `ByokProviderFactory`.
#[derive(Debug, Clone, Serialize)]
pub struct RegisteredProviderSummary {
    pub id: String,
    pub display_name: String,
    pub supported_channels: Vec<ByokChannel>,
    pub auth_scheme: ByokAuthScheme,
    pub image_protocol: Option<ByokWireProtocol>,
    pub text_protocol: Option<ByokWireProtocol>,
    pub supports_keyless: bool,
}

/// Factory managing all supported BYOK provider adapters.
#[derive(Clone)]
pub struct ByokProviderFactory {
    adapters: HashMap<&'static str, Arc<dyn ByokProviderAdapter>>,
    order: Vec<&'static str>,
}

impl Default for ByokProviderFactory {
    fn default() -> Self {
        Self::new()
    }
}

impl ByokProviderFactory {
    /// Constructs a factory pre-populated with all built-in essential provider adapters.
    pub fn new() -> Self {
        let mut factory = Self {
            adapters: HashMap::new(),
            order: Vec::new(),
        };
        factory.register(Arc::new(OpenAiProvider::new()));
        factory.register(Arc::new(AnthropicProvider::new()));
        factory.register(Arc::new(GeminiProvider::new()));
        factory.register(Arc::new(BflProvider::new()));
        factory.register(Arc::new(FalProvider::new()));
        factory.register(Arc::new(ReplicateProvider::new()));
        factory.register(Arc::new(IdeogramProvider::new()));
        factory.register(Arc::new(StabilityProvider::new()));
        factory.register(Arc::new(OpenRouterProvider::new()));
        factory.register(Arc::new(GroqProvider::new()));
        factory.register(Arc::new(XaiProvider::new()));
        factory.register(Arc::new(TogetherProvider::new()));
        factory.register(Arc::new(DeepSeekProvider::new()));
        factory.register(Arc::new(MistralProvider::new()));
        factory.register(Arc::new(CohereProvider::new()));
        factory.register(Arc::new(CerebrasProvider::new()));
        factory.register(Arc::new(FireworksProvider::new()));
        factory.register(Arc::new(LocalGatewayProvider::litellm()));
        factory.register(Arc::new(LocalGatewayProvider::ollama()));
        factory.register(Arc::new(LocalGatewayProvider::custom()));
        factory
    }

    /// Registers a provider adapter class under its canonical ID.
    pub fn register(&mut self, adapter: Arc<dyn ByokProviderAdapter>) {
        let id = adapter.id();
        if !self.adapters.contains_key(id) {
            self.order.push(id);
        }
        self.adapters.insert(id, adapter);
    }

    /// Resolves a provider adapter by normalized ID (falling back to `"custom"` if unknown).
    pub fn create(&self, provider_id: &str) -> Arc<dyn ByokProviderAdapter> {
        let normalized = normalize_byok_provider_id(provider_id);
        self.adapters
            .get(normalized.as_str())
            .or_else(|| self.adapters.get("custom"))
            .expect("custom provider must always be registered")
            .clone()
    }

    /// Resolves a provider adapter and validates that it supports the requested `ByokChannel`.
    pub fn create_checked(
        &self,
        channel: ByokChannel,
        provider_id: &str,
    ) -> Result<Arc<dyn ByokProviderAdapter>, FabricError> {
        let adapter = self.create(provider_id);
        if !adapter.supported_channels().contains(&channel) {
            return Err(FabricError::BadRequest(format!(
                "{} does not support the {} BYOK channel",
                adapter.display_name(),
                channel.as_str()
            )));
        }
        Ok(adapter)
    }

    /// Returns whether a provider ID is registered and supports the given `ByokChannel`.
    pub fn supports(&self, provider_id: &str, channel: ByokChannel) -> bool {
        let normalized = normalize_byok_provider_id(provider_id);
        self.adapters
            .get(normalized.as_str())
            .map(|adapter| adapter.supported_channels().contains(&channel))
            .unwrap_or(false)
    }

    /// Returns total number of registered provider adapter classes.
    pub fn registered_count(&self) -> usize {
        self.adapters.len()
    }

    /// Returns registered provider IDs in canonical display order.
    pub fn registered_ids(&self) -> Vec<&'static str> {
        self.order.clone()
    }

    /// Resolves the best provider adapter for a runtime `SunburstClientConfig` and `ByokChannel`.
    /// Uses explicit `config.provider_id` when known and compatible, otherwise infers from `base_url`.
    pub fn resolve_for_config(
        &self,
        channel: ByokChannel,
        config: &SunburstClientConfig,
    ) -> Arc<dyn ByokProviderAdapter> {
        let explicit = normalize_byok_provider_id(&config.provider_id);
        if explicit != "custom" {
            if let Some(adapter) = self.adapters.get(explicit.as_str()) {
                return adapter.clone();
            }
        }
        let inferred = infer_provider_id_from_url_for_channel(&config.base_url, channel);
        self.create(&inferred)
    }

    /// Lists all registered provider adapters in canonical display order.
    pub fn catalog(&self) -> Vec<RegisteredProviderSummary> {
        self.order
            .iter()
            .filter_map(|id| self.adapters.get(id))
            .map(|adapter| {
                let channels = adapter.supported_channels().to_vec();
                let image_protocol = channels
                    .contains(&ByokChannel::Image)
                    .then(|| adapter.wire_protocol(ByokChannel::Image));
                let text_protocol = channels
                    .contains(&ByokChannel::Text)
                    .then(|| adapter.wire_protocol(ByokChannel::Text));
                RegisteredProviderSummary {
                    id: adapter.id().to_string(),
                    display_name: adapter.display_name().to_string(),
                    supported_channels: channels,
                    auth_scheme: adapter.auth_scheme(),
                    image_protocol,
                    text_protocol,
                    supports_keyless: adapter.supports_keyless(),
                }
            })
            .collect()
    }

    /// Lists registered provider adapters that support a given modality channel.
    pub fn catalog_for_channel(&self, channel: ByokChannel) -> Vec<RegisteredProviderSummary> {
        self.catalog()
            .into_iter()
            .filter(|entry| entry.supported_channels.contains(&channel))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_resolves_all_essential_providers_by_id_and_alias() {
        let factory = ByokProviderFactory::new();

        assert_eq!(factory.create("openai").id(), "openai");
        assert_eq!(factory.create("claude").id(), "anthropic");
        assert_eq!(factory.create("google").id(), "gemini");
        assert_eq!(factory.create("flux").id(), "bfl");
        assert_eq!(factory.create("fal-ai").id(), "fal");
        assert_eq!(factory.create("groq").id(), "groq");
        assert_eq!(factory.create("grok").id(), "xai");
        assert_eq!(factory.create("together").id(), "together");
        assert_eq!(factory.create("replicate").id(), "replicate");
        assert_eq!(factory.create("ideogram").id(), "ideogram");
        assert_eq!(factory.create("stability-ai").id(), "stability");
        assert_eq!(factory.create("deepseek").id(), "deepseek");
        assert_eq!(factory.create("mistral-ai").id(), "mistral");
        assert_eq!(factory.create("cohere").id(), "cohere");
        assert_eq!(factory.create("cerebras").id(), "cerebras");
        assert_eq!(factory.create("fireworks-ai").id(), "fireworks");
        assert_eq!(factory.create("openrouter").id(), "openrouter");
        assert_eq!(factory.create("litellm").id(), "litellm");
        assert_eq!(factory.create("ollama").id(), "ollama");
        assert_eq!(factory.create("unknown-xyz").id(), "custom");
        assert_eq!(factory.registered_count(), 20);

        assert!(factory.supports("ideogram", ByokChannel::Image));
        assert!(!factory.supports("ideogram", ByokChannel::Text));
        assert!(factory.supports("deepseek", ByokChannel::Text));
        assert!(!factory.supports("deepseek", ByokChannel::Image));
        assert!(factory
            .create_checked(ByokChannel::Image, "deepseek")
            .is_err());
        assert!(factory
            .create_checked(ByokChannel::Text, "replicate")
            .is_err());

        let image_ids: Vec<String> = factory
            .catalog_for_channel(ByokChannel::Image)
            .into_iter()
            .map(|p| p.id)
            .collect();
        assert!(image_ids.contains(&"openai".to_string()));
        assert!(image_ids.contains(&"bfl".to_string()));
        assert!(image_ids.contains(&"fal".to_string()));
        assert!(image_ids.contains(&"replicate".to_string()));
        assert!(image_ids.contains(&"ideogram".to_string()));
        assert!(image_ids.contains(&"stability".to_string()));
        assert!(image_ids.contains(&"gemini".to_string()));
        assert!(image_ids.contains(&"together".to_string()));
        assert!(!image_ids.contains(&"anthropic".to_string()));
        assert!(!image_ids.contains(&"deepseek".to_string()));

        let text_ids: Vec<String> = factory
            .catalog_for_channel(ByokChannel::Text)
            .into_iter()
            .map(|p| p.id)
            .collect();
        assert!(text_ids.contains(&"anthropic".to_string()));
        assert!(text_ids.contains(&"gemini".to_string()));
        assert!(text_ids.contains(&"groq".to_string()));
        assert!(text_ids.contains(&"xai".to_string()));
        assert!(text_ids.contains(&"deepseek".to_string()));
        assert!(text_ids.contains(&"mistral".to_string()));
        assert!(text_ids.contains(&"cohere".to_string()));
        assert!(text_ids.contains(&"cerebras".to_string()));
        assert!(text_ids.contains(&"fireworks".to_string()));
        assert!(text_ids.contains(&"ollama".to_string()));
        assert!(!text_ids.contains(&"bfl".to_string()));
        assert!(!text_ids.contains(&"ideogram".to_string()));
    }
}
