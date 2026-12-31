use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::events::{partial_text, words_to_text, SttEvent, SttWord};
use super::tinyasr::TinyAsrSession;
use crate::audio::AudioChannel;

pub trait SttSession: Send {
    fn push(&mut self, samples: &[f32]) -> Result<Vec<SttEvent>, String>;
    fn finish(&mut self) -> Result<Vec<SttEvent>, String>;
}

impl SttSession for TinyAsrSession {
    fn push(&mut self, samples: &[f32]) -> Result<Vec<SttEvent>, String> {
        TinyAsrSession::push(self, samples)
    }

    fn finish(&mut self) -> Result<Vec<SttEvent>, String> {
        TinyAsrSession::finish(self)
    }
}

pub trait SttHandler: Send + Sync + 'static {
    fn on_draft(&self, text: &str);
    fn on_latency(&self, _ms: u64) {}
    fn on_commit(&self, text: &str, start: f64, end: f64, words: &[SttWord]);
    fn on_eou(&self, at: f64, p: f64);
    fn on_error(&self, message: String);
    fn on_finished(&self);
}

pub struct RunningStt {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl RunningStt {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for RunningStt {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn spawn_stt_worker(
    mut session: Box<dyn SttSession>,
    chunk_ms: u32,
    channel: Arc<AudioChannel>,
    handler: Arc<dyn SttHandler>,
) -> Result<RunningStt, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let chunk_samples = ((chunk_ms.max(40) as usize) * 16).max(1024);

    let join = thread::Builder::new()
        .name("live-trans-stt".to_string())
        .spawn(move || {
            let mut pending: Vec<f32> = Vec::with_capacity(chunk_samples * 2);
            let mut last_partial = String::new();
            let mut last_partial_at = Instant::now() - Duration::from_secs(1);
            let mut failed = false;

            let process_events = |events: Vec<SttEvent>,
                                      last_partial: &mut String,
                                      last_partial_at: &mut Instant| {
                for event in events {
                    match event {
                        SttEvent::Partial { open, tail } => {
                            let text = partial_text(&open, &tail);
                            let changed = text != *last_partial;
                            let elapsed = last_partial_at.elapsed();
                            if changed
                                && (text.is_empty()
                                    || elapsed >= Duration::from_millis(60)
                                    || text.len() <= last_partial.len())
                            {
                                *last_partial = text.clone();
                                *last_partial_at = Instant::now();
                                handler.on_draft(&text);
                            }
                        }
                        SttEvent::Commit { words } | SttEvent::Replace { words } => {
                            if words.is_empty() {
                                continue;
                            }
                            let text = words_to_text(&words);
                            if text.trim().is_empty() {
                                continue;
                            }
                            let start = words.first().map(|w| w.start).unwrap_or(0.0);
                            let end = words.last().map(|w| w.end).unwrap_or(start);
                            last_partial.clear();
                            *last_partial_at = Instant::now();
                            handler.on_commit(&text, start, end, &words);
                            handler.on_draft("");
                        }
                        SttEvent::Eou { at, p } => {
                            handler.on_eou(at, p);
                        }
                    }
                }
            };

            let push_chunk = |session: &mut Box<dyn SttSession>,
                                  samples: &[f32],
                                  last_partial: &mut String,
                                  last_partial_at: &mut Instant| -> bool {
                let started = Instant::now();
                let result = session.push(samples);
                handler.on_latency(started.elapsed().as_millis() as u64);
                match result {
                    Ok(events) => {
                        process_events(events, last_partial, last_partial_at);
                        true
                    }
                    Err(err) => {
                        handler.on_error(format!("TinyASR inference failed: {err}"));
                        false
                    }
                }
            };

            loop {
                let drained = channel.try_drain(&mut pending, 32_000);
                let mut offset = 0usize;
                while pending.len() - offset >= chunk_samples {
                    let ok = push_chunk(
                        &mut session,
                        &pending[offset..offset + chunk_samples],
                        &mut last_partial,
                        &mut last_partial_at,
                    );
                    offset += chunk_samples;
                    if !ok {
                        failed = true;
                        break;
                    }
                }
                if offset > 0 {
                    pending.drain(..offset);
                }
                if failed {
                    break;
                }
                if stop_thread.load(Ordering::SeqCst) {
                    if pending.is_empty() && drained == 0 {
                        break;
                    }
                    if drained == 0 && pending.is_empty() {
                        break;
                    }
                    if drained == 0 {
                        let ok = push_chunk(
                            &mut session,
                            &pending,
                            &mut last_partial,
                            &mut last_partial_at,
                        );
                        pending.clear();
                        if !ok {
                            failed = true;
                        }
                        break;
                    }
                    continue;
                }
                if drained == 0 {
                    thread::sleep(Duration::from_millis(4));
                }
            }

            if !failed {
                match session.finish() {
                    Ok(events) => {
                        process_events(events, &mut last_partial, &mut last_partial_at);
                    }
                    Err(err) => handler.on_error(format!("TinyASR finish failed: {err}")),
                }
                handler.on_draft("");
            }
            handler.on_finished();
        })
        .map_err(|e| format!("Cannot start STT worker: {e}"))?;

    Ok(RunningStt {
        stop,
        join: Some(join),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stt::events::SttWord;
    use std::sync::Mutex;

    struct FakeSession {
        step: usize,
    }

    impl SttSession for FakeSession {
        fn push(&mut self, _samples: &[f32]) -> Result<Vec<SttEvent>, String> {
            self.step += 1;
            match self.step {
                1 => Ok(vec![SttEvent::Partial {
                    open: vec![SttWord {
                        text: "xin".into(),
                        start: 0.0,
                        end: 0.3,
                        join: false,
                    }],
                    tail: vec![],
                }]),
                2 => Ok(vec![
                    SttEvent::Commit {
                        words: vec![
                            SttWord {
                                text: "Xin".into(),
                                start: 0.1,
                                end: 0.4,
                                join: false,
                            },
                            SttWord {
                                text: "chào.".into(),
                                start: 0.4,
                                end: 0.9,
                                join: false,
                            },
                        ],
                    },
                    SttEvent::Eou { at: 1.1, p: 0.9 },
                ]),
                _ => Ok(vec![]),
            }
        }

        fn finish(&mut self) -> Result<Vec<SttEvent>, String> {
            Ok(vec![SttEvent::Eou { at: 1.2, p: 0.2 }])
        }
    }

    #[derive(Default)]
    struct RecordingHandler {
        events: Mutex<Vec<String>>,
    }

    impl SttHandler for RecordingHandler {
        fn on_draft(&self, text: &str) {
            self.events.lock().unwrap().push(format!("draft:{text}"));
        }
        fn on_commit(&self, text: &str, start: f64, end: f64, _words: &[SttWord]) {
            self.events
                .lock()
                .unwrap()
                .push(format!("commit:{text}:{start}:{end}"));
        }
        fn on_eou(&self, at: f64, p: f64) {
            self.events.lock().unwrap().push(format!("eou:{at}:{p}"));
        }
        fn on_error(&self, message: String) {
            self.events.lock().unwrap().push(format!("error:{message}"));
        }
        fn on_finished(&self) {
            self.events.lock().unwrap().push("finished".to_string());
        }
    }

    #[test]
    fn worker_dispatches_partial_commit_eou_and_finishes() {
        let channel = AudioChannel::new(5);
        channel.push(&vec![0.0f32; 3200]);
        let handler = Arc::new(RecordingHandler::default());
        let session = Box::new(FakeSession { step: 0 });
        let mut running = spawn_stt_worker(
            session,
            100,
            channel.clone(),
            handler.clone(),
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            let events = handler.events.lock().unwrap();
            if events.iter().any(|e| e.starts_with("eou:")) {
                drop(events);
                break;
            }
            drop(events);
            thread::sleep(Duration::from_millis(10));
        }
        running.stop();
        let events = handler.events.lock().unwrap().clone();
        assert!(events.contains(&"draft:xin".to_string()), "{events:?}");
        assert!(
            events.contains(&"commit:Xin chào.:0.1:0.9".to_string()),
            "{events:?}"
        );
        assert!(events.contains(&"eou:1.1:0.9".to_string()), "{events:?}");
        assert_eq!(events.last().map(String::as_str), Some("finished"));
    }
}
