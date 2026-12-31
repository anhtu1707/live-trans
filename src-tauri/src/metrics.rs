use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde::Serialize;
use sysinfo::{Pid, System};

#[derive(Default)]
pub struct Metrics {
    pub cpu_percent_bits: AtomicU32,
    pub memory_mb_bits: AtomicU32,
    pub stt_latency_ms: AtomicU64,
    pub mt_latency_ms: AtomicU64,
    pub translation_requests: AtomicU64,
    pub translation_errors: AtomicU64,
    pub session_started_at_ms: AtomicU64,
}

impl Metrics {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn set_cpu_memory(&self, cpu_percent: f32, memory_mb: f32) {
        self.cpu_percent_bits
            .store(cpu_percent.to_bits(), Ordering::Relaxed);
        self.memory_mb_bits
            .store(memory_mb.to_bits(), Ordering::Relaxed);
    }

    pub fn cpu_memory(&self) -> (f32, f32) {
        (
            f32::from_bits(self.cpu_percent_bits.load(Ordering::Relaxed)),
            f32::from_bits(self.memory_mb_bits.load(Ordering::Relaxed)),
        )
    }

    pub fn reset_session_counters(&self) {
        self.stt_latency_ms.store(0, Ordering::Relaxed);
        self.mt_latency_ms.store(0, Ordering::Relaxed);
        self.translation_requests.store(0, Ordering::Relaxed);
        self.translation_errors.store(0, Ordering::Relaxed);
        self.session_started_at_ms.store(0, Ordering::Relaxed);
    }
}

pub fn start_resource_monitor(metrics: Arc<Metrics>) {
    let _ = thread::Builder::new()
        .name("live-trans-metrics".to_string())
        .spawn(move || {
            let pid = Pid::from_u32(std::process::id());
            let mut system = System::new();
            let mut first = true;
            loop {
                system.refresh_process(pid);
                if let Some(process) = system.process(pid) {
                    let memory_mb = process.memory() as f32 / (1024.0 * 1024.0);
                    let cpu = if first { 0.0 } else { process.cpu_usage() };
                    metrics.set_cpu_memory(cpu, memory_mb);
                }
                first = false;
                thread::sleep(Duration::from_secs(1));
            }
        });
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricsSnapshot {
    pub rms: f32,
    pub peak: f32,
    pub cpu_percent: f32,
    pub memory_mb: f32,
    pub stt_latency_ms: u64,
    pub mt_latency_ms: u64,
    pub tts_queue_depth: usize,
    pub tts_speaking: bool,
    pub tts_dropped: u64,
    pub dropped_audio_samples: u64,
    pub session_elapsed_secs: u64,
    pub translation_requests: u64,
    pub translation_errors: u64,
}
