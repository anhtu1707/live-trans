use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub provider_id: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub temperature: f32,
    pub source_language: String,
    pub target_language: String,
}

impl ProviderConfig {
    pub fn validate(&self) -> Result<(), ProviderError> {
        if self.base_url.trim().is_empty() {
            return Err(ProviderError::Config(
                "Provider base URL is empty. Set it in Settings > Translation.".to_string(),
            ));
        }
        if self.model.trim().is_empty() && self.provider_id != "local" {
            return Err(ProviderError::Config(
                "No translation model is selected. Fetch models and choose one in the provider selector."
                    .to_string(),
            ));
        }
        Ok(())
    }

    pub fn model_or_local(&self) -> String {
        if self.model.trim().is_empty() && self.provider_id == "local" {
            "local".to_string()
        } else {
            self.model.trim().to_string()
        }
    }
}

#[derive(Clone, Debug)]
pub struct TranslateRequest {
    pub text: String,
    pub source_language: String,
    pub target_language: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelFetchResult {
    pub provider: String,
    pub models: Vec<String>,
    pub latency_ms: u64,
    pub fetched_at: u64,
    pub cached: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PingResult {
    pub ok: bool,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum ProviderError {
    #[error("cancelled")]
    Cancelled,
    #[error("configuration error: {0}")]
    Config(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("HTTP {status}: {message}")]
    Http { status: u16, message: String },
    #[error("response parse error: {0}")]
    Parse(String),
}

impl ProviderError {
    pub fn is_cancelled(&self) -> bool {
        matches!(self, ProviderError::Cancelled)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    Partial,
    Final,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TranslationJob {
    pub segment_id: Option<u64>,
    pub revision: u64,
    pub kind: JobKind,
    pub text: String,
    pub config: ProviderConfig,
    pub debounce_ms: u64,
    pub max_retries: u32,
    pub queued_at_ms: u64,
}
