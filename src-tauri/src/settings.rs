use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::audio::AudioSource;

pub const PROVIDER_IDS: &[&str] = &[
    "openai",
    "anthropic",
    "gemini",
    "deepseek",
    "openrouter",
    "ollama",
    "lmstudio",
    "vllm",
    "custom",
    "local",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub default_base_url: String,
    pub requires_api_key: bool,
    pub supports_model_fetch: bool,
    pub adapter: String,
    pub description: String,
}

pub fn provider_catalog() -> Vec<ProviderInfo> {
    let entries = [
        (
            "openai",
            "OpenAI",
            "https://api.openai.com/v1",
            true,
            true,
            "openai-compatible",
            "OpenAI Chat Completions streaming API.",
        ),
        (
            "anthropic",
            "Anthropic",
            "https://api.anthropic.com/v1",
            true,
            true,
            "anthropic",
            "Claude Messages streaming API.",
        ),
        (
            "gemini",
            "Google Gemini",
            "https://generativelanguage.googleapis.com/v1beta",
            true,
            true,
            "gemini",
            "Gemini generateContent streaming API.",
        ),
        (
            "deepseek",
            "DeepSeek",
            "https://api.deepseek.com/v1",
            true,
            true,
            "openai-compatible",
            "DeepSeek OpenAI-compatible endpoint.",
        ),
        (
            "openrouter",
            "OpenRouter",
            "https://openrouter.ai/api/v1",
            true,
            true,
            "openai-compatible",
            "OpenRouter aggregated model gateway.",
        ),
        (
            "ollama",
            "Ollama (local)",
            "http://127.0.0.1:11434/v1",
            false,
            true,
            "openai-compatible",
            "Local Ollama OpenAI-compatible server.",
        ),
        (
            "lmstudio",
            "LM Studio (local)",
            "http://127.0.0.1:1234/v1",
            false,
            true,
            "openai-compatible",
            "Local LM Studio server.",
        ),
        (
            "vllm",
            "vLLM (local)",
            "http://127.0.0.1:8000/v1",
            false,
            true,
            "openai-compatible",
            "Local vLLM OpenAI-compatible server.",
        ),
        (
            "custom",
            "Custom OpenAI-compatible",
            "http://127.0.0.1:11434/v1",
            false,
            true,
            "openai-compatible",
            "Any server exposing /models and /chat/completions.",
        ),
        (
            "local",
            "Local offline (LibreTranslate)",
            "http://127.0.0.1:5000",
            false,
            false,
            "libretranslate",
            "Offline LibreTranslate-compatible HTTP server.",
        ),
    ];
    entries
        .iter()
        .map(|(id, name, base, requires_key, fetch, adapter, description)| ProviderInfo {
            id: id.to_string(),
            name: name.to_string(),
            default_base_url: base.to_string(),
            requires_api_key: *requires_key,
            supports_model_fetch: *fetch,
            adapter: adapter.to_string(),
            description: description.to_string(),
        })
        .collect()
}

pub fn provider_info(id: &str) -> Option<ProviderInfo> {
    provider_catalog().into_iter().find(|p| p.id == id)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProviderSettings {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl Default for ProviderSettings {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            api_key: String::new(),
            model: String::new(),
        }
    }
}

impl ProviderSettings {
    pub fn effective_base_url(&self, provider: &str) -> String {
        let trimmed = self.base_url.trim().trim_end_matches('/').to_string();
        if trimmed.is_empty() {
            provider_info(provider)
                .map(|p| p.default_base_url)
                .unwrap_or_default()
        } else {
            trimmed
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioSettings {
    pub source: AudioSource,
    pub gain_db: f32,
    pub noise_gate_db: f32,
    pub app_fallback_system: bool,
    pub stt_low_cpu: bool,
    pub stt_beam: u32,
    pub stt_threads: u32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            source: AudioSource::default(),
            gain_db: 0.0,
            noise_gate_db: -90.0,
            app_fallback_system: true,
            stt_low_cpu: false,
            stt_beam: 4,
            stt_threads: 4,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SttSettings {
    pub library_path: String,
    pub asr_model_path: String,
    pub vad_model_path: String,
    pub jargon_context: String,
}

impl Default for SttSettings {
    fn default() -> Self {
        Self {
            library_path: String::new(),
            asr_model_path: String::new(),
            vad_model_path: String::new(),
            jargon_context: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TranslationSettings {
    pub provider: String,
    pub source_language: String,
    pub target_language: String,
    pub providers: HashMap<String, ProviderSettings>,
    pub partial_enabled: bool,
    pub partial_debounce_ms: u64,
    pub temperature: f32,
    pub max_retries: u32,
}

impl Default for TranslationSettings {
    fn default() -> Self {
        Self {
            provider: "ollama".to_string(),
            source_language: "en".to_string(),
            target_language: "vi".to_string(),
            providers: HashMap::new(),
            partial_enabled: true,
            partial_debounce_ms: 450,
            temperature: 0.2,
            max_retries: 2,
        }
    }
}

impl TranslationSettings {
    pub fn provider_settings(&self, provider: &str) -> ProviderSettings {
        self.providers.get(provider).cloned().unwrap_or_default()
    }

    pub fn base_url_for(&self, provider: &str) -> String {
        self.provider_settings(provider)
            .effective_base_url(provider)
    }

    pub fn api_key_for(&self, provider: &str) -> String {
        self.provider_settings(provider).api_key
    }

    pub fn model_for(&self, provider: &str) -> String {
        self.provider_settings(provider).model
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TtsPolicy {
    Fifo,
    DropOld,
    ReplaceLatest,
}

impl Default for TtsPolicy {
    fn default() -> Self {
        Self::DropOld
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TtsProviderKind {
    Vieneu,
    OpenAiCompatible,
    System,
}

impl Default for TtsProviderKind {
    fn default() -> Self {
        Self::Vieneu
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TtsFallback {
    None,
    OpenAiCompatible,
    System,
}

impl Default for TtsFallback {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TtsSettings {
    pub enabled: bool,
    pub provider: TtsProviderKind,
    pub vieneu_path: String,
    pub auto_spawn: bool,
    pub host: String,
    pub port: u16,
    pub vieneu_model: String,
    pub voice: String,
    pub speed: f32,
    pub volume: f32,
    pub policy: TtsPolicy,
    pub max_pending: usize,
    pub fallback: TtsFallback,
    pub fallback_base_url: String,
    pub fallback_api_key: String,
    pub fallback_model: String,
    pub fallback_voice: String,
    pub mic_ducking: bool,
}

impl Default for TtsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: TtsProviderKind::Vieneu,
            vieneu_path: String::new(),
            auto_spawn: true,
            host: "127.0.0.1".to_string(),
            port: 18080,
            vieneu_model: "q8".to_string(),
            voice: "hai_dang".to_string(),
            speed: 1.0,
            volume: 0.9,
            policy: TtsPolicy::DropOld,
            max_pending: 3,
            fallback: TtsFallback::System,
            fallback_base_url: "https://api.openai.com/v1".to_string(),
            fallback_api_key: String::new(),
            fallback_model: "tts-1".to_string(),
            fallback_voice: "alloy".to_string(),
            mic_ducking: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OverlayMode {
    Bilingual,
    Translation,
    Source,
}

impl Default for OverlayMode {
    fn default() -> Self {
        Self::Bilingual
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OverlayConfig {
    pub lines: u8,
    pub font_size: u16,
    pub background_opacity: f32,
    pub mode: OverlayMode,
    pub click_through: bool,
    pub locked: bool,
    pub width: u32,
    pub height: u32,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            lines: 3,
            font_size: 22,
            background_opacity: 0.72,
            mode: OverlayMode::Bilingual,
            click_through: false,
            locked: false,
            width: 860,
            height: 190,
        }
    }
}

impl OverlayConfig {
    pub fn sanitize(&mut self) {
        self.lines = self.lines.clamp(1, 6);
        self.font_size = self.font_size.clamp(12, 56);
        self.background_opacity = self.background_opacity.clamp(0.0, 1.0);
        self.width = self.width.clamp(420, 2400);
        self.height = self.height.clamp(80, 900);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub audio: AudioSettings,
    pub stt: SttSettings,
    pub translation: TranslationSettings,
    pub tts: TtsSettings,
    pub overlay: OverlayConfig,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            audio: AudioSettings::default(),
            stt: SttSettings::default(),
            translation: TranslationSettings::default(),
            tts: TtsSettings::default(),
            overlay: OverlayConfig::default(),
        }
    }
}

impl Settings {
    pub fn with_defaults(_data_dir: &Path) -> Self {
        let mut s = Self::default();

        s.translation
            .providers
            .entry("openai".to_string())
            .or_default();
        s.translation
            .providers
            .entry("anthropic".to_string())
            .or_default();
        s.translation
            .providers
            .entry("gemini".to_string())
            .or_default();
        s.translation
            .providers
            .entry("deepseek".to_string())
            .or_default();
        s.translation
            .providers
            .entry("openrouter".to_string())
            .or_default();
        for id in ["ollama", "lmstudio", "vllm", "custom"] {
            s.translation
                .providers
                .insert(id.to_string(), ProviderSettings::default());
        }
        s.translation
            .providers
            .insert("local".to_string(), ProviderSettings::default());
        s
    }

    pub fn sanitize(&mut self) {
        if self.theme != "light" {
            self.theme = "dark".to_string();
        }
        if !PROVIDER_IDS.contains(&self.translation.provider.as_str()) {
            self.translation.provider = "ollama".to_string();
        }
        self.translation.source_language = self.translation.source_language.trim().to_lowercase();
        if self.translation.source_language.is_empty() {
            self.translation.source_language = "en".to_string();
        }
        self.translation.target_language = self.translation.target_language.trim().to_lowercase();
        if self.translation.target_language.is_empty() {
            self.translation.target_language = "vi".to_string();
        }
        self.translation.partial_debounce_ms = self.translation.partial_debounce_ms.clamp(100, 3000);
        self.translation.temperature = self.translation.temperature.clamp(0.0, 1.5);
        self.translation.max_retries = self.translation.max_retries.min(5);
        self.audio.gain_db = self.audio.gain_db.clamp(-24.0, 24.0);
        self.audio.noise_gate_db = self.audio.noise_gate_db.clamp(-90.0, -10.0);
        self.audio.stt_beam = self.audio.stt_beam.clamp(1, 8);
        self.audio.stt_threads = self.audio.stt_threads.clamp(1, 32);
        self.tts.speed = self.tts.speed.clamp(0.5, 2.0);
        self.tts.volume = self.tts.volume.clamp(0.0, 1.0);
        self.tts.max_pending = self.tts.max_pending.clamp(1, 32);
        if self.tts.port == 0 {
            self.tts.port = 18080;
        }
        if self.tts.host.trim().is_empty() {
            self.tts.host = "127.0.0.1".to_string();
        }
        if self.tts.voice.trim().is_empty() {
            self.tts.voice = "hai_dang".to_string();
        }
        if self.tts.vieneu_model.trim().is_empty() {
            self.tts.vieneu_model = "q8".to_string();
        }
        self.overlay.sanitize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_leave_binary_and_model_paths_on_auto_detect() {
        let dir = Path::new("/tmp/live-trans-data");
        let s = Settings::with_defaults(dir);
        assert!(s.stt.library_path.is_empty());
        assert!(s.stt.asr_model_path.is_empty());
        assert!(s.stt.vad_model_path.is_empty());
        assert!(s.tts.vieneu_path.is_empty());
        assert_eq!(s.translation.source_language, "en");
        assert_eq!(s.translation.target_language, "vi");
        assert_eq!(s.overlay.lines, 3);
    }

    #[test]
    fn sanitize_clamps_values_and_repairs_invalid_provider() {
        let mut s = Settings::default();
        s.translation.provider = "unknown".into();
        s.translation.source_language = "  VI ".into();
        s.translation.target_language = "".into();
        s.overlay.lines = 99;
        s.overlay.background_opacity = 3.0;
        s.tts.volume = -1.0;
        s.audio.stt_threads = 0;
        s.sanitize();
        assert_eq!(s.translation.provider, "ollama");
        assert_eq!(s.translation.source_language, "vi");
        assert_eq!(s.translation.target_language, "vi");
        assert_eq!(s.overlay.lines, 6);
        assert_eq!(s.overlay.background_opacity, 1.0);
        assert_eq!(s.tts.volume, 0.0);
        assert_eq!(s.audio.stt_threads, 1);
    }

    #[test]
    fn provider_defaults_and_overrides_resolve() {
        let mut s = TranslationSettings::default();
        assert_eq!(s.base_url_for("openai"), "https://api.openai.com/v1");
        s.providers.insert(
            "openai".into(),
            ProviderSettings {
                base_url: "http://localhost:1234/v1/".into(),
                api_key: "sk-test".into(),
                model: "gpt-test".into(),
            },
        );
        assert_eq!(s.base_url_for("openai"), "http://localhost:1234/v1");
        assert_eq!(s.api_key_for("openai"), "sk-test");
        assert_eq!(s.model_for("openai"), "gpt-test");
    }
}
