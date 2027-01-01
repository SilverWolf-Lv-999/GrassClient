use crate::common::value::{ModeValue, Settings, StringValue};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiConfig {
    provider: String,
    apiKey: String,
    model: String,
    apiEndpoint: String,
}

impl AiConfig {
    pub fn api_key(&self) -> &str {
        &self.apiKey
    }

    pub fn model_name(&self) -> &str {
        if !self.model.trim().is_empty() {
            return self.model.trim();
        }
        match self.provider.as_str() {
            "DeepSeek" => "deepseek-chat",
            _ => "gpt-4o-mini",
        }
    }

    pub fn chat_endpoint(&self) -> Result<String, String> {
        if self.apiKey.trim().is_empty() {
            return Err("AI API key is required".into());
        }
        let endpoint = match self.provider.as_str() {
            "OpenAI" => "https://api.openai.com/v1",
            "DeepSeek" => "https://api.deepseek.com/v1",
            "Custom" => self.apiEndpoint.trim(),
            _ => return Err("Unsupported AI provider".into()),
        };
        if endpoint.is_empty() {
            return Err("Custom API endpoint is required".into());
        }
        if !endpoint.starts_with("https://") && !endpoint.starts_with("http://") {
            return Err("API endpoint must start with http:// or https://".into());
        }
        let endpoint = endpoint.trim_end_matches('/');
        Ok(if endpoint.ends_with("/chat/completions") {
            endpoint.to_owned()
        } else {
            format!("{endpoint}/chat/completions")
        })
    }
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: "OpenAI".into(),
            apiKey: String::new(),
            model: "gpt-4o-mini".into(),
            apiEndpoint: String::new(),
        }
    }
}

pub struct AiSettings {
    pub settings: Settings,
    pub provider: ModeValue,
    pub apiKey: StringValue,
    pub model: StringValue,
    pub apiEndpoint: StringValue,
}

impl AiSettings {
    pub fn snapshot(&self) -> AiConfig {
        AiConfig {
            provider: self.provider.get().to_owned(),
            apiKey: self.apiKey.get(),
            model: self.model.get(),
            apiEndpoint: self.apiEndpoint.get(),
        }
    }

    pub fn apply_provider_default(&self, provider: &str) {
        let model = self.model.get();
        match provider {
            "OpenAI"
                if model.is_empty()
                    || matches!(model.as_str(), "gpt-4o-mini" | "deepseek-chat") =>
            {
                self.model.set("gpt-4o-mini")
            }
            "DeepSeek"
                if model.is_empty()
                    || matches!(model.as_str(), "gpt-4o-mini" | "deepseek-chat") =>
            {
                self.model.set("deepseek-chat")
            }
            _ => {}
        }
    }
}

impl Default for AiSettings {
    fn default() -> Self {
        let mut settings = Settings::default();
        let provider = settings.register(
            "AIProvider",
            "Provider",
            ModeValue::new(&["OpenAI", "DeepSeek", "Custom"]),
        );
        let apiKey = settings.register("AIApiKey", "API key", StringValue::default());
        let model = settings.register("AIModel", "Model name", StringValue::default());
        model.set("gpt-4o-mini");
        let active = provider.clone();
        let apiEndpoint = settings.register_if(
            "AIApiEndpoint",
            "API endpoint",
            StringValue::default(),
            move || active.get() == "Custom",
        );
        Self {
            settings,
            provider,
            apiKey,
            model,
            apiEndpoint,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_endpoint_is_required_and_normalized() {
        let settings = AiSettings::default();
        let mut config = settings.snapshot();
        assert!(config.chat_endpoint().is_err());
        settings.provider.set("Custom");
        settings.apiKey.set("test-key");
        settings.apiEndpoint.set("https://example.com/v1");
        config = settings.snapshot();
        assert_eq!(
            config.chat_endpoint().unwrap(),
            "https://example.com/v1/chat/completions"
        );
        settings
            .apiEndpoint
            .set("https://example.com/custom/chat/completions");
        config = settings.snapshot();
        assert_eq!(
            config.chat_endpoint().unwrap(),
            "https://example.com/custom/chat/completions"
        );
    }

    #[test]
    fn provider_selection_updates_default_model() {
        let settings = AiSettings::default();
        settings.apply_provider_default("DeepSeek");
        assert_eq!(settings.model.get(), "deepseek-chat");
        settings.apply_provider_default("OpenAI");
        assert_eq!(settings.model.get(), "gpt-4o-mini");
        settings.model.set("custom-model");
        settings.apply_provider_default("DeepSeek");
        assert_eq!(settings.model.get(), "custom-model");
    }
}
