use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use capture_system_or_process_audio::{
    request, ByteOrder, CaptureManager, CaptureTarget, Channel, DefaultDeviceMode, Discovery,
    DiscoveryQuery, DitherMode, Format, Layout, MixerConfig, OnRootExit, OutputConverterConfig,
    ProcessScope, SampleType, Stop,
};

use super::processor::{AudioChannel, AudioProcessor, MeterState};
use super::{AudioSource, AudioSourceInfo, AudioSources};

pub const TARGET_RATE: u32 = 16_000;

pub struct CaptureRuntime {
    pub meter: Arc<MeterState>,
    pub duck_gain: Arc<AtomicU32>,
    pub channel: Arc<AudioChannel>,
    pub gain_db: f32,
    pub noise_gate_db: f32,
    pub on_error: Arc<dyn Fn(String) + Send + Sync>,
}

pub struct CaptureStart {
    pub handle: RunningCapture,
    pub warning: Option<String>,
}

pub struct RunningCapture {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl RunningCapture {
    fn new(stop: Arc<AtomicBool>, join: JoinHandle<()>) -> Self {
        Self {
            stop,
            join: Some(join),
        }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }

    pub fn is_finished(&self) -> bool {
        self.join.as_ref().map(|j| j.is_finished()).unwrap_or(true)
    }
}

impl Drop for RunningCapture {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(windows)]
fn windows_build_number() -> Option<u32> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm
        .open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion")
        .ok()?;
    if let Ok(text) = key.get_value::<String, _>("CurrentBuildNumber") {
        if let Ok(build) = text.trim().parse::<u32>() {
            return Some(build);
        }
    }
    key.get_value::<u32, _>("CurrentBuild").ok()
}

fn per_app_capability() -> (bool, Option<String>) {
    #[cfg(windows)]
    {
        let build = windows_build_number().unwrap_or(0);
        if build > 0 && build < 20_348 {
            return (
                false,
                Some(format!(
                    "Per-application capture uses WASAPI process loopback, which requires Windows 11 or Windows Server 2022 (build 20348 or newer). This PC runs build {build}, so selecting an application captures system audio instead. Choose System audio to capture every playing application."
                )),
            );
        }
    }
    (true, None)
}

pub fn list_sources() -> AudioSources {
    let microphones = list_microphones();
    let mut warning: Option<String> = None;
    let mut applications = Vec::new();
    let (per_app_supported, per_app_note) = per_app_capability();

    let query = DiscoveryQuery {
        include_applications: true,
        include_processes: false,
        include_output_devices: false,
        include_input_devices: false,
        ..Default::default()
    };
    match discover_applications(&query) {
        Ok(catalog) => {
            let self_pid = std::process::id();
            for target in catalog.applications {
                if target.pid() == Some(self_pid) {
                    continue;
                }
                if target.active_audio() == Some(false) {
                    continue;
                }
                let pid = target.pid().unwrap_or_default();
                let exe = target
                    .executable_path()
                    .map(|s| s.to_string())
                    .or_else(|| target.name().map(|s| s.to_string()));
                let name = target
                    .name()
                    .map(|s| s.to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        exe.as_ref().map(|path| {
                            std::path::Path::new(path)
                                .file_stem()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| path.clone())
                        })
                    })
                    .unwrap_or_else(|| format!("Process {pid}"));
                applications.push(AudioSourceInfo {
                    id: format!("app:{pid}"),
                    kind: "app".to_string(),
                    name,
                    detail: exe.map(|p| format!("PID {pid}  |  {p}")),
                    process_id: Some(pid),
                    is_default: false,
                    active_audio: target.active_audio(),
                });
            }
            applications.sort_by(|a, b| {
                b.active_audio
                    .unwrap_or(false)
                    .cmp(&a.active_audio.unwrap_or(false))
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            applications.dedup_by(|a, b| a.process_id == b.process_id);
        }
        Err(err) => {
            warning = Some(format!("Application audio discovery unavailable: {err}"));
        }
    }

    let loopback_supported = cfg!(any(windows, target_os = "linux", target_os = "macos"));
    let system = if loopback_supported {
        Some(AudioSourceInfo {
            id: "system".to_string(),
            kind: "system".to_string(),
            name: "System audio".to_string(),
            detail: Some(if cfg!(windows) {
                "Default output device loopback (WASAPI)".to_string()
            } else if cfg!(target_os = "linux") {
                "PipeWire / PulseAudio monitor".to_string()
            } else {
                "Core Audio process tap".to_string()
            }),
            process_id: None,
            is_default: false,
            active_audio: None,
        })
    } else {
        None
    };

    AudioSources {
        microphones,
        applications,
        system,
        platform: std::env::consts::OS.to_string(),
        loopback_supported,
        per_app_supported,
        per_app_note,
        warning,
    }
}

fn list_microphones() -> Vec<AudioSourceInfo> {
    use cpal::traits::{DeviceTrait, HostTrait};

    let mut out = vec![AudioSourceInfo {
        id: "mic:default".to_string(),
        kind: "mic".to_string(),
        name: "Default microphone".to_string(),
        detail: Some("Follow system default input".to_string()),
        process_id: None,
        is_default: true,
        active_audio: None,
    }];
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.name().ok())
        .unwrap_or_default();
    if let Ok(devices) = host.input_devices() {
        let mut seen = Vec::new();
        for device in devices {
            let Ok(name) = device.name() else { continue };
            if name.is_empty() || seen.contains(&name) {
                continue;
            }
            seen.push(name.clone());
            let is_default = !default_name.is_empty() && name == default_name;
            out.push(AudioSourceInfo {
                id: format!("mic:{name}"),
                kind: "mic".to_string(),
                name: name.clone(),
                detail: Some("Input device".to_string()),
                process_id: None,
                is_default,
                active_audio: None,
            });
        }
    }
    out
}

fn discover_applications(
    query: &DiscoveryQuery,
) -> Result<capture_system_or_process_audio::core::discovery::TargetCatalog, String> {
    capture_system_or_process_audio::discover_query(query).map_err(|e| e.to_string())
}

pub fn start_capture(
    source: &AudioSource,
    fallback_system: bool,
    runtime: CaptureRuntime,
) -> Result<CaptureStart, String> {
    match source {
        AudioSource::Mic { device_id, .. } => {
            let handle = start_mic_capture(device_id.clone(), &runtime)?;
            Ok(CaptureStart {
                handle,
                warning: None,
            })
        }
        AudioSource::App { process_id, name } => {
            let (per_app_supported, per_app_note) = per_app_capability();
            if !per_app_supported {
                let reason = per_app_note.unwrap_or_else(|| {
                    "Per-application capture is not supported on this Windows build.".to_string()
                });
                if fallback_system {
                    let handle = start_system_capture(&runtime).map_err(|fallback_err| {
                        format!(
                            "Per-application capture is unavailable ({reason}); system audio fallback also failed ({fallback_err})"
                        )
                    })?;
                    return Ok(CaptureStart {
                        handle,
                        warning: Some(format!(
                            "{reason} Capturing system audio for {name} instead."
                        )),
                    });
                }
                return Err(reason);
            }
            let app_result = start_app_capture(*process_id, &runtime);
            match app_result {
                Ok(handle) => Ok(CaptureStart {
                    handle,
                    warning: None,
                }),
                Err(err) if fallback_system => {
                    let handle = start_system_capture(&runtime).map_err(|fallback_err| {
                        format!(
                            "Application capture failed ({err}); system audio fallback also failed ({fallback_err})"
                        )
                    })?;
                    Ok(CaptureStart {
                        handle,
                        warning: Some(format!(
                            "Application capture for {name} failed ({err}). Capturing system audio instead."
                        )),
                    })
                }
                Err(err) => Err(err),
            }
        }
        AudioSource::System => {
            let handle = start_system_capture(&runtime)?;
            Ok(CaptureStart {
                handle,
                warning: None,
            })
        }
    }
}

fn start_app_capture(process_id: u32, runtime: &CaptureRuntime) -> Result<RunningCapture, String> {
    let target = find_application_target(process_id)?;
    start_loopback_thread(target, runtime)
}

fn start_system_capture(runtime: &CaptureRuntime) -> Result<RunningCapture, String> {
    let target = CaptureTarget::default_output(DefaultDeviceMode::Follow);
    start_loopback_thread(target, runtime)
}

fn find_application_target(process_id: u32) -> Result<CaptureTarget, String> {
    let query = DiscoveryQuery {
        include_applications: true,
        include_processes: false,
        include_output_devices: false,
        include_input_devices: false,
        ..Default::default()
    };
    if let Ok(catalog) = discover_applications(&query) {
        if let Some(target) = catalog
            .applications
            .into_iter()
            .find(|t| t.pid() == Some(process_id))
        {
            return Ok(target);
        }
    }
    let discovery = Discovery::new();
    discovery
        .process(process_id, ProcessScope::Tree, OnRootExit::Stop)
        .map_err(|e| {
            format!(
                "Application process {process_id} is no longer available for loopback capture: {e}"
            )
        })
}

fn start_loopback_thread(
    target: CaptureTarget,
    runtime: &CaptureRuntime,
) -> Result<RunningCapture, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let meter = runtime.meter.clone();
    let duck_gain = runtime.duck_gain.clone();
    let channel = runtime.channel.clone();
    let gain_db = runtime.gain_db;
    let gate_db = runtime.noise_gate_db;
    let on_error = runtime.on_error.clone();

    let (tx, rx) = mpsc::channel::<Result<(), String>>();

    let join = thread::Builder::new()
        .name("live-trans-loopback".to_string())
        .spawn(move || {
            let mono = match Format::new(
                SampleType::I16,
                ByteOrder::Little,
                TARGET_RATE,
                1,
                Layout::Known(Arc::from([Channel::Mono])),
            ) {
                Ok(f) => f,
                Err(e) => {
                    let _ = tx.send(Err(format!("Invalid target audio format: {e:?}")));
                    return;
                }
            };
            let req = request(vec![target])
                .with_output_converter(Some(OutputConverterConfig::new(mono, DitherMode::None)))
                .with_mixer_config(MixerConfig {
                    silence_on_idle: true,
                    ..MixerConfig::default()
                });
            let mut manager = match CaptureManager::open(req) {
                Ok(m) => m,
                Err(e) => {
                    let _ = tx.send(Err(format!("Cannot open loopback capture: {e}")));
                    return;
                }
            };
            let bytes_per_frame = manager
                .output_format()
                .map(|f| f.bytes_per_frame())
                .unwrap_or(2);
            let mut processor = AudioProcessor::new(
                TARGET_RATE,
                gain_db,
                gate_db,
                meter,
                duck_gain,
                channel,
            );
            let frames_per_read = 320usize;
            let mut buf = vec![0u8; frames_per_read * bytes_per_frame];
            let _ = tx.send(Ok(()));
            let mut error_reported = false;

            while !stop_thread.load(Ordering::SeqCst) {
                match manager.read_into(&mut buf, frames_per_read, Duration::from_millis(100)) {
                    Ok(res) => {
                        if res.frames == 0 {
                            continue;
                        }
                        let byte_len = res.frames * bytes_per_frame;
                        let mut samples = Vec::with_capacity(res.frames);
                        for chunk in buf[..byte_len].chunks_exact(2) {
                            let value = i16::from_le_bytes([chunk[0], chunk[1]]);
                            samples.push(value as f32 / 32768.0);
                        }
                        processor.process_16k_mono(&samples);
                    }
                    Err(err) => {
                        if stop_thread.load(Ordering::SeqCst) {
                            break;
                        }
                        if !error_reported {
                            error_reported = true;
                            on_error(format!(
                                "Audio capture stopped because of an input error: {err:?}"
                            ));
                        }
                        thread::sleep(Duration::from_millis(40));
                    }
                }
            }
            manager.stop(Stop::Abort);
            manager.wait_cleanup(Duration::from_secs(2));
        })
        .map_err(|e| format!("Cannot start loopback capture thread: {e}"))?;

    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(RunningCapture::new(stop, join)),
        Ok(Err(err)) => {
            stop.store(true, Ordering::SeqCst);
            let _ = join.join();
            Err(err)
        }
        Err(_) => {
            stop.store(true, Ordering::SeqCst);
            Err("Loopback capture did not initialize in time".to_string())
        }
    }
}

fn start_mic_capture(device_id: String, runtime: &CaptureRuntime) -> Result<RunningCapture, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let meter = runtime.meter.clone();
    let duck_gain = runtime.duck_gain.clone();
    let channel = runtime.channel.clone();
    let gain_db = runtime.gain_db;
    let gate_db = runtime.noise_gate_db;
    let on_error = runtime.on_error.clone();

    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    let join = thread::Builder::new()
        .name("live-trans-mic".to_string())
        .spawn(move || {
            use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
            use cpal::{Sample, SampleFormat};

            let host = cpal::default_host();
            let device = if device_id.is_empty() {
                host.default_input_device()
            } else {
                host.input_devices().ok().and_then(|mut devices| {
                    devices.find(|d| d.name().map(|n| n == device_id).unwrap_or(false))
                })
            };
            let Some(device) = device else {
                let _ = tx.send(Err(format!(
                    "Microphone not found: {}",
                    if device_id.is_empty() {
                        "system default input"
                    } else {
                        device_id.as_str()
                    }
                )));
                return;
            };
            let supported = match device.default_input_config() {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(Err(format!("Cannot read microphone format: {e}")));
                    return;
                }
            };
            let sample_rate = supported.sample_rate().0;
            let channels = supported.channels() as usize;
            let sample_format = supported.sample_format();
            let config: cpal::StreamConfig = supported.into();
            let processor = Arc::new(Mutex::new(AudioProcessor::new(
                sample_rate,
                gain_db,
                gate_db,
                meter,
                duck_gain,
                channel,
            )));

            let error_callback = {
                let on_error = on_error.clone();
                move |err: cpal::StreamError| {
                    on_error(format!("Microphone stream error: {err}"));
                }
            };

            macro_rules! build_stream {
                ($ty:ty) => {{
                    let processor = processor.clone();
                    let error_callback = error_callback.clone();
                    device.build_input_stream(
                        &config,
                        move |data: &[$ty], _: &cpal::InputCallbackInfo| {
                            let converted: Vec<f32> = data
                                .iter()
                                .map(|s| f32::from_sample(*s))
                                .collect();
                            let mut guard = match processor.lock() {
                                Ok(guard) => guard,
                                Err(poisoned) => poisoned.into_inner(),
                            };
                            guard.process_interleaved(&converted, channels, sample_rate);
                        },
                        error_callback,
                        None,
                    )
                }};
            }

            let stream = match sample_format {
                SampleFormat::F32 => build_stream!(f32),
                SampleFormat::I16 => build_stream!(i16),
                SampleFormat::U16 => build_stream!(u16),
                SampleFormat::I32 => build_stream!(i32),
                SampleFormat::U32 => build_stream!(u32),
                SampleFormat::I8 => build_stream!(i8),
                SampleFormat::U8 => build_stream!(u8),
                SampleFormat::F64 => build_stream!(f64),
                other => {
                    let _ = tx.send(Err(format!(
                        "Unsupported microphone sample format: {other}"
                    )));
                    return;
                }
            };
            let stream = match stream {
                Ok(s) => s,
                Err(e) => {
                    let _ = tx.send(Err(format!("Cannot open microphone stream: {e}")));
                    return;
                }
            };
            if let Err(e) = stream.play() {
                let _ = tx.send(Err(format!("Cannot start microphone stream: {e}")));
                return;
            }
            let _ = tx.send(Ok(()));
            while !stop_thread.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(25));
            }
            drop(stream);
        })
        .map_err(|e| format!("Cannot start microphone thread: {e}"))?;

    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(RunningCapture::new(stop, join)),
        Ok(Err(err)) => {
            stop.store(true, Ordering::SeqCst);
            let _ = join.join();
            Err(err)
        }
        Err(_) => {
            stop.store(true, Ordering::SeqCst);
            Err("Microphone did not initialize in time".to_string())
        }
    }
}
