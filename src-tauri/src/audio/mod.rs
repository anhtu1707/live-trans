use serde::{Deserialize, Serialize};

pub mod capture;
pub mod processor;
pub mod resampler;

pub use capture::{list_sources, start_capture, RunningCapture};
pub use processor::{AudioChannel, AudioProcessor, MeterState};
pub use resampler::StreamingResampler;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum AudioSource {
    Mic { device_id: String, name: String },
    App { process_id: u32, name: String },
    System,
}

impl Default for AudioSource {
    fn default() -> Self {
        Self::Mic {
            device_id: String::new(),
            name: "Default microphone".to_string(),
        }
    }
}

impl AudioSource {
    pub fn label(&self) -> String {
        match self {
            Self::Mic { device_id, name } => {
                if device_id.is_empty() {
                    "Default microphone".to_string()
                } else {
                    name.clone()
                }
            }
            Self::App { name, .. } => name.clone(),
            Self::System => "System audio".to_string(),
        }
    }

    pub fn kind_id(&self) -> &'static str {
        match self {
            Self::Mic { .. } => "mic",
            Self::App { .. } => "app",
            Self::System => "system",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSourceInfo {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub detail: Option<String>,
    pub process_id: Option<u32>,
    pub is_default: bool,
    pub active_audio: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSources {
    pub microphones: Vec<AudioSourceInfo>,
    pub applications: Vec<AudioSourceInfo>,
    pub system: Option<AudioSourceInfo>,
    pub platform: String,
    pub loopback_supported: bool,
    pub per_app_supported: bool,
    pub per_app_note: Option<String>,
    pub warning: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_source_serde_uses_camel_case_fields() {
        let mic = AudioSource::Mic {
            device_id: "USB Mic".into(),
            name: "USB Mic".into(),
        };
        let value = serde_json::to_value(&mic).unwrap();
        assert_eq!(value["kind"], "mic");
        assert_eq!(value["deviceId"], "USB Mic");
        assert!(value.get("device_id").is_none());

        let app = AudioSource::App {
            process_id: 4242,
            name: "Browser".into(),
        };
        let value = serde_json::to_value(&app).unwrap();
        assert_eq!(value["kind"], "app");
        assert_eq!(value["processId"], 4242);
        assert_eq!(value["name"], "Browser");

        let round: AudioSource = serde_json::from_value(value).unwrap();
        assert_eq!(round, app);
    }
}