use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures_util::StreamExt;
use reqwest::{header, Client, Response};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::sse::{SseEvent, SseParser};
use super::types::{ProviderConfig, ProviderError, TranslateRequest};
use crate::settings::provider_info;

pub type DeltaCallback<'a> = &'a (dyn Fn(&str) + Send + Sync);

#[async_trait]
pub trait TranslationProvider: Send + Sync {
    fn id(&self) -> &'static str;
    async fn list_models(&self, cfg: &ProviderConfig) -> Result<Vec<String>, ProviderError>;
    async fn ping(&self, cfg: &ProviderConfig) -> Result<u64, ProviderError>;
    async fn translate(
        &self,
        cfg: &ProviderConfig,
        req: &TranslateRequest,
        cancel: &CancellationToken,
        on_delta: DeltaCallback<'_>,
    ) -> Result<String, ProviderError>;
}

pub fn build_provider(provider_id: &str, client: Client) -> Box<dyn TranslationProvider> {
    let adapter = provider_info(provider_id)
        .map(|p| p.adapter)
        .unwrap_or_else(|| "openai-compatible".to_string());
    match adapter.as_str() {
        "anthropic" => Box::new(AnthropicProvider { client }),
        "gemini" => Box::new(GeminiProvider { client }),
        "libretranslate" => Box::new(LibreTranslateProvider { client }),
        _ => Box::new(OpenAiCompatibleProvider { client }),
    }
}

fn network_error(err: reqwest::Error) -> ProviderError {
    ProviderError::Network(err.without_url().to_string())
}

fn truncate(text: &str, max_chars: usize) -> String {
    let mut out: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}

fn extract_error_message(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        if let Some(msg) = value
            .pointer("/error/message")
            .and_then(Value::as_str)
            .or_else(|| value.get("error").and_then(Value::as_str))
            .or_else(|| value.get("message").and_then(Value::as_str))
            .or_else(|| value.get("detail").and_then(Value::as_str))
        {
            return truncate(msg, 400);
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "empty response".to_string()
    } else {
        truncate(trimmed, 400)
    }
}

async fn ensure_success(response: Response) -> Result<Response, ProviderError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let body = response.text().await.unwrap_or_default();
    Err(ProviderError::Http {
        status: status.as_u16(),
        message: extract_error_message(&body),
    })
}

async fn send_cancellable(
    request: reqwest::RequestBuilder,
    cancel: &CancellationToken,
) -> Result<Response, ProviderError> {
    tokio::select! {
        _ = cancel.cancelled() => Err(ProviderError::Cancelled),
        result = request.send() => result.map_err(network_error),
    }
}

async fn read_text_cancellable(
    response: Response,
    cancel: &CancellationToken,
) -> Result<String, ProviderError> {
    tokio::select! {
        _ = cancel.cancelled() => Err(ProviderError::Cancelled),
        result = response.text() => result.map_err(network_error),
    }
}

pub fn language_name(code: &str) -> String {
    let lower = code.trim().to_lowercase();
    let base = lower.split('-').next().unwrap_or(&lower);
    let name = match base {
        "vi" => "Vietnamese",
        "en" => "English",
        "zh" => "Chinese",
        "ja" => "Japanese",
        "ko" => "Korean",
        "fr" => "French",
        "de" => "German",
        "es" => "Spanish",
        "ru" => "Russian",
        "th" => "Thai",
        "id" => "Indonesian",
        "ms" => "Malay",
        "pt" => "Portuguese",
        "it" => "Italian",
        "hi" => "Hindi",
        "ar" => "Arabic",
        "tr" => "Turkish",
        "nl" => "Dutch",
        "pl" => "Polish",
        "uk" => "Ukrainian",
        "fil" => "Filipino",
        "km" => "Khmer",
        "lo" => "Lao",
        "my" => "Burmese",
        "bn" => "Bengali",
        "ur" => "Urdu",
        "fa" => "Persian",
        "he" => "Hebrew",
        "sv" => "Swedish",
        "da" => "Danish",
        "no" => "Norwegian",
        "fi" => "Finnish",
        "cs" => "Czech",
        "sk" => "Slovak",
        "hu" => "Hungarian",
        "ro" => "Romanian",
        "el" => "Greek",
        "bg" => "Bulgarian",
        "sr" => "Serbian",
        "hr" => "Croatian",
        "sl" => "Slovenian",
        "lt" => "Lithuanian",
        "lv" => "Latvian",
        "et" => "Estonian",
        _ => code.trim(),
    };
    name.to_string()
}

fn system_prompt(source: &str, target: &str) -> String {
    format!(
        "You are a realtime speech translation engine. Translate the user's text from {} to {}. Return only the translation, with no explanations, no quotes, and no notes. Preserve meaning, tone, names, numbers and punctuation. If the text is already in {}, return it unchanged.",
        language_name(source),
        language_name(target),
        language_name(target)
    )
}

struct Utf8ChunkDecoder {
    buffer: Vec<u8>,
}

impl Utf8ChunkDecoder {
    fn new() -> Self {
        Self { buffer: Vec::new() }
    }

    fn push(&mut self, bytes: &[u8]) -> String {
        self.buffer.extend_from_slice(bytes);
        match std::str::from_utf8(&self.buffer) {
            Ok(text) => {
                let out = text.to_string();
                self.buffer.clear();
                out
            }
            Err(err) => {
                let valid = err.valid_up_to();
                let out = String::from_utf8_lossy(&self.buffer[..valid]).to_string();
                self.buffer.drain(..valid);
                out
            }
        }
    }

    fn finish(&mut self) -> String {
        let out = String::from_utf8_lossy(&self.buffer).to_string();
        self.buffer.clear();
        out
    }
}

fn extract_text_value(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| item.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        Value::Object(map) => map
            .get("text")
            .and_then(Value::as_str)
            .map(|s| s.to_string())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn parse_openai_sse(event: &SseEvent) -> Result<Option<String>, ProviderError> {
    let data = event.data.trim();
    if data.is_empty() || data == "[DONE]" || data == "keep-alive" {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(data)
        .map_err(|e| ProviderError::Parse(format!("invalid OpenAI stream chunk: {e}")))?;
    if let Some(msg) = value
        .pointer("/error/message")
        .and_then(Value::as_str)
        .or_else(|| value.get("error").and_then(Value::as_str))
    {
        return Err(ProviderError::Parse(format!("provider stream error: {msg}")));
    }
    if let Some(delta) = value
        .pointer("/choices/0/delta/content")
        .filter(|v| !v.is_null())
    {
        return Ok(Some(extract_text_value(delta)));
    }
    if let Some(msg) = value
        .pointer("/choices/0/message/content")
        .filter(|v| !v.is_null())
    {
        return Ok(Some(extract_text_value(msg)));
    }
    if let Some(content) = value
        .pointer("/choices/0/text")
        .filter(|v| !v.is_null())
    {
        return Ok(Some(extract_text_value(content)));
    }
    if let Some(message) = value.get("message").and_then(|m| m.get("content")) {
        return Ok(Some(extract_text_value(message)));
    }
    Ok(None)
}

fn parse_openai_json(body: &str) -> Result<String, ProviderError> {
    let value: Value = serde_json::from_str(body)
        .map_err(|e| ProviderError::Parse(format!("invalid OpenAI-compatible response: {e}")))?;
    if let Some(msg) = value
        .pointer("/error/message")
        .and_then(Value::as_str)
        .or_else(|| value.get("error").and_then(Value::as_str))
    {
        return Err(ProviderError::Parse(format!("provider error: {msg}")));
    }
    if let Some(content) = value.pointer("/choices/0/message/content") {
        return Ok(extract_text_value(content));
    }
    if let Some(content) = value.pointer("/choices/0/text") {
        return Ok(extract_text_value(content));
    }
    if let Some(content) = value.get("message").and_then(|m| m.get("content")) {
        return Ok(extract_text_value(content));
    }
    Err(ProviderError::Parse(
        "response did not contain translation content".to_string(),
    ))
}

fn extract_model_ids(value: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let arrays = [
        value.get("data").and_then(Value::as_array),
        value.get("models").and_then(Value::as_array),
        value.as_array(),
    ];
    for array in arrays.into_iter().flatten() {
        for item in array {
            let id = item
                .as_str()
                .map(|s| s.to_string())
                .or_else(|| item.get("id").and_then(Value::as_str).map(|s| s.to_string()))
                .or_else(|| item.get("name").and_then(Value::as_str).map(|s| s.to_string()))
                .or_else(|| {
                    item.get("model")
                        .and_then(Value::as_str)
                        .map(|s| s.to_string())
                });
            if let Some(id) = id {
                let id = id.trim().to_string();
                if !id.is_empty() && !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    }
    out.sort_by_key(|s| s.to_lowercase());
    out
}

struct OpenAiCompatibleProvider {
    client: Client,
}

#[async_trait]
impl TranslationProvider for OpenAiCompatibleProvider {
    fn id(&self) -> &'static str {
        "openai-compatible"
    }

    async fn list_models(&self, cfg: &ProviderConfig) -> Result<Vec<String>, ProviderError> {
        let url = format!("{}/models", cfg.base_url.trim_end_matches('/'));
        let mut req = self
            .client
            .get(url)
            .timeout(Duration::from_secs(15))
            .header(header::ACCEPT, "application/json");
        if !cfg.api_key.trim().is_empty() {
            req = req.bearer_auth(cfg.api_key.trim());
        }
        let response = req.send().await.map_err(network_error)?;
        let response = ensure_success(response).await?;
        let body = response.text().await.map_err(network_error)?;
        let value: Value = serde_json::from_str(&body)
            .map_err(|e| ProviderError::Parse(format!("invalid /models response: {e}")))?;
        let models = extract_model_ids(&value);
        if models.is_empty() {
            return Err(ProviderError::Parse(
                "The /models endpoint returned no models".to_string(),
            ));
        }
        Ok(models)
    }

    async fn ping(&self, cfg: &ProviderConfig) -> Result<u64, ProviderError> {
        let start = Instant::now();
        self.list_models(cfg).await?;
        Ok(start.elapsed().as_millis() as u64)
    }

    async fn translate(
        &self,
        cfg: &ProviderConfig,
        req: &TranslateRequest,
        cancel: &CancellationToken,
        on_delta: DeltaCallback<'_>,
    ) -> Result<String, ProviderError> {
        cfg.validate()?;
        let url = format!(
            "{}/chat/completions",
            cfg.base_url.trim_end_matches('/')
        );
        let body = json!({
            "model": cfg.model_or_local(),
            "stream": true,
            "temperature": cfg.temperature,
            "messages": [
                {"role": "system", "content": system_prompt(&req.source_language, &req.target_language)},
                {"role": "user", "content": req.text}
            ]
        });
        let mut builder = self
            .client
            .post(url)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "text/event-stream, application/json")
            .json(&body);
        if !cfg.api_key.trim().is_empty() {
            builder = builder.bearer_auth(cfg.api_key.trim());
        }
        let response = send_cancellable(builder, cancel).await?;
        let response = ensure_success(response).await?;
        let is_sse = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.to_lowercase().contains("text/event-stream"))
            .unwrap_or(false);

        if !is_sse {
            let text = read_text_cancellable(response, cancel).await?;
            let content = parse_openai_json(&text)?;
            if !content.is_empty() {
                on_delta(&content);
            }
            return Ok(content.trim().to_string());
        }

        let mut stream = response.bytes_stream();
        let mut decoder = Utf8ChunkDecoder::new();
        let mut parser = SseParser::new();
        let mut full = String::new();
        loop {
            let next = tokio::select! {
                _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
                next = stream.next() => next,
            };
            match next {
                Some(Ok(bytes)) => {
                    let text = decoder.push(&bytes);
                    for event in parser.push(&text) {
                        if let Some(delta) = parse_openai_sse(&event)? {
                            if !delta.is_empty() {
                                full.push_str(&delta);
                                on_delta(&delta);
                            }
                        }
                    }
                }
                Some(Err(err)) => return Err(network_error(err)),
                None => break,
            }
        }
        let tail = decoder.finish();
        if !tail.is_empty() {
            for event in parser.push(&tail) {
                if let Some(delta) = parse_openai_sse(&event)? {
                    if !delta.is_empty() {
                        full.push_str(&delta);
                        on_delta(&delta);
                    }
                }
            }
        }
        for event in parser.finish() {
            if let Some(delta) = parse_openai_sse(&event)? {
                if !delta.is_empty() {
                    full.push_str(&delta);
                    on_delta(&delta);
                }
            }
        }
        Ok(full.trim().to_string())
    }
}

struct AnthropicProvider {
    client: Client,
}

fn parse_anthropic_sse(event: &SseEvent) -> Result<Option<String>, ProviderError> {
    let data = event.data.trim();
    if data.is_empty() {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(data)
        .map_err(|e| ProviderError::Parse(format!("invalid Anthropic stream chunk: {e}")))?;
    let kind = value
        .get("type")
        .and_then(Value::as_str)
        .or(event.event.as_deref())
        .unwrap_or("");
    match kind {
        "content_block_delta" => {
            let delta = value.get("delta");
            if delta.and_then(|d| d.get("type")).and_then(Value::as_str) == Some("text_delta") {
                return Ok(delta
                    .and_then(|d| d.get("text"))
                    .and_then(Value::as_str)
                    .map(|s| s.to_string()));
            }
            Ok(None)
        }
        "error" => {
            let msg = value
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("Anthropic stream error");
            Err(ProviderError::Parse(format!("provider stream error: {msg}")))
        }
        _ => Ok(None),
    }
}

fn parse_anthropic_json(body: &str) -> Result<String, ProviderError> {
    let value: Value = serde_json::from_str(body)
        .map_err(|e| ProviderError::Parse(format!("invalid Anthropic response: {e}")))?;
    if let Some(msg) = value
        .pointer("/error/message")
        .and_then(Value::as_str)
    {
        return Err(ProviderError::Parse(format!("provider error: {msg}")));
    }
    let text = value
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();
    if text.is_empty() {
        return Err(ProviderError::Parse(
            "response did not contain translation content".to_string(),
        ));
    }
    Ok(text)
}

#[async_trait]
impl TranslationProvider for AnthropicProvider {
    fn id(&self) -> &'static str {
        "anthropic"
    }

    async fn list_models(&self, cfg: &ProviderConfig) -> Result<Vec<String>, ProviderError> {
        if cfg.api_key.trim().is_empty() {
            return Err(ProviderError::Config(
                "Anthropic requires an API key.".to_string(),
            ));
        }
        let url = format!(
            "{}/models?limit=1000",
            cfg.base_url.trim_end_matches('/')
        );
        let response = self
            .client
            .get(url)
            .timeout(Duration::from_secs(15))
            .header("x-api-key", cfg.api_key.trim())
            .header("anthropic-version", "2023-06-01")
            .send()
            .await
            .map_err(network_error)?;
        let response = ensure_success(response).await?;
        let body = response.text().await.map_err(network_error)?;
        let value: Value = serde_json::from_str(&body)
            .map_err(|e| ProviderError::Parse(format!("invalid Anthropic /models response: {e}")))?;
        let models = extract_model_ids(&value);
        if models.is_empty() {
            return Err(ProviderError::Parse(
                "The Anthropic /models endpoint returned no models".to_string(),
            ));
        }
        Ok(models)
    }

    async fn ping(&self, cfg: &ProviderConfig) -> Result<u64, ProviderError> {
        let start = Instant::now();
        self.list_models(cfg).await?;
        Ok(start.elapsed().as_millis() as u64)
    }

    async fn translate(
        &self,
        cfg: &ProviderConfig,
        req: &TranslateRequest,
        cancel: &CancellationToken,
        on_delta: DeltaCallback<'_>,
    ) -> Result<String, ProviderError> {
        cfg.validate()?;
        if cfg.api_key.trim().is_empty() {
            return Err(ProviderError::Config(
                "Anthropic requires an API key.".to_string(),
            ));
        }
        let url = format!("{}/messages", cfg.base_url.trim_end_matches('/'));
        let body = json!({
            "model": cfg.model,
            "max_tokens": 2048,
            "temperature": cfg.temperature,
            "stream": true,
            "system": system_prompt(&req.source_language, &req.target_language),
            "messages": [{"role": "user", "content": req.text}]
        });
        let builder = self
            .client
            .post(url)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "text/event-stream, application/json")
            .header("x-api-key", cfg.api_key.trim())
            .header("anthropic-version", "2023-06-01")
            .json(&body);
        let response = send_cancellable(builder, cancel).await?;
        let response = ensure_success(response).await?;
        let is_sse = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.to_lowercase().contains("text/event-stream"))
            .unwrap_or(false);
        if !is_sse {
            let text = read_text_cancellable(response, cancel).await?;
            let content = parse_anthropic_json(&text)?;
            on_delta(&content);
            return Ok(content.trim().to_string());
        }
        let mut stream = response.bytes_stream();
        let mut decoder = Utf8ChunkDecoder::new();
        let mut parser = SseParser::new();
        let mut full = String::new();
        loop {
            let next = tokio::select! {
                _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
                next = stream.next() => next,
            };
            match next {
                Some(Ok(bytes)) => {
                    let text = decoder.push(&bytes);
                    for event in parser.push(&text) {
                        if let Some(delta) = parse_anthropic_sse(&event)? {
                            if !delta.is_empty() {
                                full.push_str(&delta);
                                on_delta(&delta);
                            }
                        }
                    }
                }
                Some(Err(err)) => return Err(network_error(err)),
                None => break,
            }
        }
        for event in parser.finish() {
            if let Some(delta) = parse_anthropic_sse(&event)? {
                if !delta.is_empty() {
                    full.push_str(&delta);
                    on_delta(&delta);
                }
            }
        }
        Ok(full.trim().to_string())
    }
}

struct GeminiProvider {
    client: Client,
}

fn extract_gemini_text(value: &Value) -> Result<String, ProviderError> {
    if let Some(msg) = value
        .pointer("/error/message")
        .and_then(Value::as_str)
    {
        return Err(ProviderError::Parse(format!("provider error: {msg}")));
    }
    let mut out = String::new();
    if let Some(candidates) = value.get("candidates").and_then(Value::as_array) {
        for candidate in candidates {
            if let Some(parts) = candidate
                .pointer("/content/parts")
                .and_then(Value::as_array)
            {
                for part in parts {
                    if let Some(text) = part.get("text").and_then(Value::as_str) {
                        out.push_str(text);
                    }
                }
            }
        }
    }
    Ok(out)
}

fn parse_gemini_sse(event: &SseEvent) -> Result<Option<String>, ProviderError> {
    let data = event.data.trim();
    if data.is_empty() {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(data)
        .map_err(|e| ProviderError::Parse(format!("invalid Gemini stream chunk: {e}")))?;
    let text = extract_gemini_text(&value)?;
    Ok(if text.is_empty() { None } else { Some(text) })
}

fn parse_gemini_json(body: &str) -> Result<String, ProviderError> {
    let value: Value = serde_json::from_str(body)
        .map_err(|e| ProviderError::Parse(format!("invalid Gemini response: {e}")))?;
    let mut out = String::new();
    if let Some(items) = value.as_array() {
        for item in items {
            out.push_str(&extract_gemini_text(item)?);
        }
    } else {
        out.push_str(&extract_gemini_text(&value)?);
    }
    if out.is_empty() {
        return Err(ProviderError::Parse(
            "response did not contain translation content".to_string(),
        ));
    }
    Ok(out)
}

#[async_trait]
impl TranslationProvider for GeminiProvider {
    fn id(&self) -> &'static str {
        "gemini"
    }

    async fn list_models(&self, cfg: &ProviderConfig) -> Result<Vec<String>, ProviderError> {
        if cfg.api_key.trim().is_empty() {
            return Err(ProviderError::Config(
                "Gemini requires an API key.".to_string(),
            ));
        }
        let url = format!("{}/models", cfg.base_url.trim_end_matches('/'));
        let response = self
            .client
            .get(url)
            .query(&[("key", cfg.api_key.trim()), ("pageSize", "1000")])
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(network_error)?;
        let response = ensure_success(response).await?;
        let body = response.text().await.map_err(network_error)?;
        let value: Value = serde_json::from_str(&body)
            .map_err(|e| ProviderError::Parse(format!("invalid Gemini /models response: {e}")))?;
        let mut models = Vec::new();
        if let Some(items) = value.get("models").and_then(Value::as_array) {
            for item in items {
                let supports = item
                    .get("supportedGenerationMethods")
                    .and_then(Value::as_array)
                    .map(|methods| {
                        methods
                            .iter()
                            .filter_map(Value::as_str)
                            .any(|m| m == "generateContent" || m == "streamGenerateContent")
                    })
                    .unwrap_or(true);
                if !supports {
                    continue;
                }
                if let Some(name) = item.get("name").and_then(Value::as_str) {
                    let id = name.strip_prefix("models/").unwrap_or(name).trim().to_string();
                    if !id.is_empty() && !models.contains(&id) {
                        models.push(id);
                    }
                }
            }
        }
        models.sort_by_key(|s| s.to_lowercase());
        if models.is_empty() {
            return Err(ProviderError::Parse(
                "The Gemini /models endpoint returned no generation models".to_string(),
            ));
        }
        Ok(models)
    }

    async fn ping(&self, cfg: &ProviderConfig) -> Result<u64, ProviderError> {
        let start = Instant::now();
        self.list_models(cfg).await?;
        Ok(start.elapsed().as_millis() as u64)
    }

    async fn translate(
        &self,
        cfg: &ProviderConfig,
        req: &TranslateRequest,
        cancel: &CancellationToken,
        on_delta: DeltaCallback<'_>,
    ) -> Result<String, ProviderError> {
        cfg.validate()?;
        if cfg.api_key.trim().is_empty() {
            return Err(ProviderError::Config(
                "Gemini requires an API key.".to_string(),
            ));
        }
        let model = cfg.model.strip_prefix("models/").unwrap_or(&cfg.model);
        let url = format!(
            "{}/models/{}:streamGenerateContent",
            cfg.base_url.trim_end_matches('/'),
            model
        );
        let body = json!({
            "systemInstruction": {"parts": [{"text": system_prompt(&req.source_language, &req.target_language)}]},
            "contents": [{"role": "user", "parts": [{"text": req.text}]}],
            "generationConfig": {"temperature": cfg.temperature}
        });
        let builder = self
            .client
            .post(url)
            .query(&[("alt", "sse"), ("key", cfg.api_key.trim())])
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "text/event-stream, application/json")
            .json(&body);
        let response = send_cancellable(builder, cancel).await?;
        let response = ensure_success(response).await?;
        let is_sse = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.to_lowercase().contains("text/event-stream"))
            .unwrap_or(false);
        if !is_sse {
            let text = read_text_cancellable(response, cancel).await?;
            let content = parse_gemini_json(&text)?;
            on_delta(&content);
            return Ok(content.trim().to_string());
        }
        let mut stream = response.bytes_stream();
        let mut decoder = Utf8ChunkDecoder::new();
        let mut parser = SseParser::new();
        let mut full = String::new();
        loop {
            let next = tokio::select! {
                _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
                next = stream.next() => next,
            };
            match next {
                Some(Ok(bytes)) => {
                    let text = decoder.push(&bytes);
                    for event in parser.push(&text) {
                        if let Some(delta) = parse_gemini_sse(&event)? {
                            full.push_str(&delta);
                            on_delta(&delta);
                        }
                    }
                }
                Some(Err(err)) => return Err(network_error(err)),
                None => break,
            }
        }
        for event in parser.finish() {
            if let Some(delta) = parse_gemini_sse(&event)? {
                full.push_str(&delta);
                on_delta(&delta);
            }
        }
        Ok(full.trim().to_string())
    }
}

struct LibreTranslateProvider {
    client: Client,
}

#[async_trait]
impl TranslationProvider for LibreTranslateProvider {
    fn id(&self) -> &'static str {
        "libretranslate"
    }

    async fn list_models(&self, _cfg: &ProviderConfig) -> Result<Vec<String>, ProviderError> {
        Ok(vec!["local".to_string()])
    }

    async fn ping(&self, cfg: &ProviderConfig) -> Result<u64, ProviderError> {
        let start = Instant::now();
        let url = format!("{}/languages", cfg.base_url.trim_end_matches('/'));
        let response = self
            .client
            .get(url)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(network_error)?;
        let response = ensure_success(response).await?;
        let _ = response.bytes().await.map_err(network_error)?;
        Ok(start.elapsed().as_millis() as u64)
    }

    async fn translate(
        &self,
        cfg: &ProviderConfig,
        req: &TranslateRequest,
        cancel: &CancellationToken,
        on_delta: DeltaCallback<'_>,
    ) -> Result<String, ProviderError> {
        cfg.validate()?;
        let url = format!("{}/translate", cfg.base_url.trim_end_matches('/'));
        let mut body = json!({
            "q": req.text,
            "source": if req.source_language.trim().is_empty() { "auto" } else { req.source_language.trim() },
            "target": req.target_language.trim(),
            "format": "text"
        });
        if !cfg.api_key.trim().is_empty() {
            body["api_key"] = Value::String(cfg.api_key.trim().to_string());
        }
        let builder = self
            .client
            .post(url)
            .header(header::CONTENT_TYPE, "application/json")
            .json(&body);
        let response = send_cancellable(builder, cancel).await?;
        let response = ensure_success(response).await?;
        let text = read_text_cancellable(response, cancel).await?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| ProviderError::Parse(format!("invalid LibreTranslate response: {e}")))?;
        let translated = value
            .get("translatedText")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                ProviderError::Parse("LibreTranslate response missing translatedText".to_string())
            })?
            .to_string();
        if !translated.is_empty() {
            on_delta(&translated);
        }
        Ok(translated.trim().to_string())
    }
}

pub fn default_client() -> Client {
    Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(120))
        .user_agent("LiveTrans/0.1")
        .build()
        .unwrap_or_else(|_| Client::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_models_from_multiple_shapes() {
        let openai = json!({"data":[{"id":"gpt-a"},{"id":"gpt-b"},{"id":"gpt-a"}]});
        assert_eq!(extract_model_ids(&openai), vec!["gpt-a", "gpt-b"]);
        let ollama = json!({"models":[{"name":"llama3:latest"},{"name":"qwen2.5:7b"}]});
        assert_eq!(
            extract_model_ids(&ollama),
            vec!["llama3:latest", "qwen2.5:7b"]
        );
        let bare = json!(["m1", "m2"]);
        assert_eq!(extract_model_ids(&bare), vec!["m1", "m2"]);
    }

    #[test]
    fn parses_openai_chunks_and_errors() {
        let chunk = SseEvent {
            event: None,
            data: r#"{"choices":[{"delta":{"content":"Xin chào"}}]}"#.into(),
        };
        assert_eq!(parse_openai_sse(&chunk).unwrap().as_deref(), Some("Xin chào"));
        let done = SseEvent {
            event: None,
            data: "[DONE]".into(),
        };
        assert_eq!(parse_openai_sse(&done).unwrap(), None);
        let err = SseEvent {
            event: None,
            data: r#"{"error":{"message":"bad key"}}"#.into(),
        };
        assert!(parse_openai_sse(&err).is_err());
    }

    #[test]
    fn parses_anthropic_and_gemini_chunks() {
        let a = SseEvent {
            event: Some("content_block_delta".into()),
            data: r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"hello"}}"#.into(),
        };
        assert_eq!(parse_anthropic_sse(&a).unwrap().as_deref(), Some("hello"));
        let g = SseEvent {
            event: None,
            data: r#"{"candidates":[{"content":{"parts":[{"text":"xin chào"}]}}]}"#.into(),
        };
        assert_eq!(parse_gemini_sse(&g).unwrap().as_deref(), Some("xin chào"));
    }

    #[test]
    fn utf8_decoder_handles_split_multibyte_characters() {
        let bytes = "Xin chào".as_bytes();
        let mut decoder = Utf8ChunkDecoder::new();
        let mut out = String::new();
        for chunk in bytes.chunks(2) {
            out.push_str(&decoder.push(chunk));
        }
        out.push_str(&decoder.finish());
        assert_eq!(out, "Xin chào");
    }

    #[test]
    fn system_prompt_names_languages() {
        let p = system_prompt("en", "vi");
        assert!(p.contains("English"));
        assert!(p.contains("Vietnamese"));
    }
}
