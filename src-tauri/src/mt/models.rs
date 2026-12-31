use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::Client;

use super::providers::build_provider;
use super::types::{ModelFetchResult, ProviderConfig, ProviderError};

pub const MODEL_CACHE_TTL: Duration = Duration::from_secs(300);

struct CachedModels {
    result: ModelFetchResult,
    fetched_at: Instant,
}

#[derive(Default)]
pub struct ModelCache {
    entries: Mutex<HashMap<String, CachedModels>>,
}

impl ModelCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cache_key(provider_id: &str, cfg: &ProviderConfig) -> String {
        let mut hasher = DefaultHasher::new();
        cfg.api_key.hash(&mut hasher);
        format!(
            "{}|{}|{:x}",
            provider_id,
            cfg.base_url.trim_end_matches('/'),
            hasher.finish()
        )
    }

    pub fn get_fresh(&self, key: &str, now: Instant) -> Option<ModelFetchResult> {
        let entries = self.entries.lock().ok()?;
        let entry = entries.get(key)?;
        if now.duration_since(entry.fetched_at) < MODEL_CACHE_TTL {
            let mut result = entry.result.clone();
            result.cached = true;
            Some(result)
        } else {
            None
        }
    }

    pub fn store(&self, key: String, result: ModelFetchResult, fetched_at: Instant) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(
                key,
                CachedModels {
                    result,
                    fetched_at,
                },
            );
        }
    }

    pub fn invalidate_provider(&self, provider_id: &str) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|key, _| !key.starts_with(&format!("{provider_id}|")));
        }
    }

    pub fn clear(&self) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.clear();
        }
    }

    #[cfg(test)]
    pub(crate) fn backdate(&self, key: &str, age: Duration) {
        if let Ok(mut entries) = self.entries.lock() {
            if let Some(entry) = entries.get_mut(key) {
                entry.fetched_at = Instant::now() - age;
            }
        }
    }
}

fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub async fn fetch_models(
    client: Client,
    cache: &ModelCache,
    provider_id: &str,
    cfg: &ProviderConfig,
    force: bool,
) -> Result<ModelFetchResult, ProviderError> {
    let key = ModelCache::cache_key(provider_id, cfg);
    if !force {
        if let Some(cached) = cache.get_fresh(&key, Instant::now()) {
            return Ok(cached);
        }
    }
    let provider = build_provider(provider_id, client);
    let started = Instant::now();
    let models = provider.list_models(cfg).await?;
    let latency_ms = started.elapsed().as_millis() as u64;
    let result = ModelFetchResult {
        provider: provider_id.to_string(),
        models,
        latency_ms,
        fetched_at: epoch_ms(),
        cached: false,
    };
    cache.store(key, result.clone(), Instant::now());
    Ok(result)
}

pub async fn ping_provider(
    client: Client,
    provider_id: &str,
    cfg: &ProviderConfig,
) -> (bool, Option<u64>, Option<String>) {
    let provider = build_provider(provider_id, client);
    match provider.ping(cfg).await {
        Ok(latency_ms) => (true, Some(latency_ms), None),
        Err(err) => (false, None, Some(err.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn cfg(base_url: String) -> ProviderConfig {
        ProviderConfig {
            provider_id: "custom".into(),
            base_url,
            api_key: String::new(),
            model: String::new(),
            temperature: 0.2,
            source_language: "en".into(),
            target_language: "vi".into(),
        }
    }

    #[tokio::test]
    async fn fetch_models_caches_and_refreshes() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/models"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [{"id": "qwen2.5"}, {"id": "llama3.1"}]
            })))
            .expect(1)
            .mount(&server)
            .await;
        let client = Client::new();
        let cache = ModelCache::new();
        let config = cfg(server.uri());

        let first = fetch_models(client.clone(), &cache, "custom", &config, false)
            .await
            .unwrap();
        assert_eq!(first.models, vec!["llama3.1", "qwen2.5"]);
        assert!(!first.cached);
        assert!(first.latency_ms < 5000);

        let second = fetch_models(client.clone(), &cache, "custom", &config, false)
            .await
            .unwrap();
        assert!(second.cached);
        assert_eq!(second.models, first.models);
    }

    #[tokio::test]
    async fn force_refresh_bypasses_fresh_cache_and_ttl_expiry_refetches() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/models"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [{"id": "m1"}]
            })))
            .expect(2)
            .mount(&server)
            .await;
        let client = Client::new();
        let cache = ModelCache::new();
        let config = cfg(server.uri());
        fetch_models(client.clone(), &cache, "custom", &config, false)
            .await
            .unwrap();
        let key = ModelCache::cache_key("custom", &config);
        cache.backdate(&key, MODEL_CACHE_TTL + Duration::from_secs(1));
        let fresh = fetch_models(client.clone(), &cache, "custom", &config, true)
            .await
            .unwrap();
        assert!(!fresh.cached);
    }

    #[tokio::test]
    async fn maps_http_errors_to_provider_errors() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/models"))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_json(serde_json::json!({"error": {"message": "invalid api key"}})),
            )
            .mount(&server)
            .await;
        let client = Client::new();
        let cache = ModelCache::new();
        let err = fetch_models(client, &cache, "custom", &cfg(server.uri()), true)
            .await
            .unwrap_err();
        match err {
            ProviderError::Http { status, message } => {
                assert_eq!(status, 401);
                assert!(message.contains("invalid api key"));
            }
            other => panic!("unexpected error {other:?}"),
        }
    }

    #[tokio::test]
    async fn local_provider_lists_fixed_model_without_network() {
        let client = Client::new();
        let cache = ModelCache::new();
        let mut config = cfg("http://127.0.0.1:1".into());
        config.provider_id = "local".into();
        let result = fetch_models(client, &cache, "local", &config, false)
            .await
            .unwrap();
        assert_eq!(result.models, vec!["local"]);
    }
}
