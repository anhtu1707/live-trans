use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::Client;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::providers::build_provider;
use super::scheduler::{AcceptOutcome, TranslationScheduler};
use super::types::{JobKind, ProviderError, TranslateRequest, TranslationJob};

pub trait TranslationSink: Send + Sync + 'static {
    fn on_delta(&self, job: &TranslationJob, full_text: &str);
    fn on_complete(&self, job: &TranslationJob, result: Result<String, ProviderError>);
}

pub struct TranslationWorker {
    task: tauri::async_runtime::JoinHandle<()>,
}

impl TranslationWorker {
    pub fn abort(&self) {
        self.task.abort();
    }
}

pub fn spawn_translation_worker(
    client: Client,
    mut rx: mpsc::UnboundedReceiver<TranslationJob>,
    sink: Arc<dyn TranslationSink>,
) -> TranslationWorker {
    let task = tauri::async_runtime::spawn(async move {
        let mut scheduler = TranslationScheduler::default();
        let mut active_final: Option<JoinHandle<()>> = None;
        let mut active_partial: Option<(JoinHandle<()>, CancellationToken)> = None;
        let mut channel_open = true;

        let accept_job = |job: TranslationJob,
                          scheduler: &mut TranslationScheduler,
                          active_partial: &mut Option<(JoinHandle<()>, CancellationToken)>| {
            match scheduler.accept(job, Instant::now()) {
                AcceptOutcome::QueuedFinal { .. } => {
                    if let Some((handle, token)) = active_partial.take() {
                        token.cancel();
                        handle.abort();
                    }
                }
                AcceptOutcome::CoalescedPartial { .. } => {
                    if let Some((handle, token)) = active_partial.take() {
                        token.cancel();
                        handle.abort();
                    }
                }
            }
        };

        loop {
            while let Ok(job) = rx.try_recv() {
                accept_job(job, &mut scheduler, &mut active_partial);
            }

            if active_final.is_none() && active_partial.is_none() {
                if let Some(job) = scheduler.pop_final() {
                    let handle = spawn_job(client.clone(), job, sink.clone(), CancellationToken::new());
                    active_final = Some(handle);
                } else if let Some(job) = scheduler.take_partial_if_due(Instant::now()) {
                    let token = CancellationToken::new();
                    let handle = spawn_job(
                        client.clone(),
                        job,
                        sink.clone(),
                        token.clone(),
                    );
                    active_partial = Some((handle, token));
                }
            }

            if !channel_open
                && active_final.is_none()
                && active_partial.is_none()
                && scheduler.is_empty()
            {
                break;
            }

            let has_final = active_final.is_some();
            let has_partial = active_partial.is_some();
            let deadline = scheduler.next_deadline();
            let can_wait_deadline =
                !has_final && !has_partial && deadline.is_some();
            let deadline_sleep = async {
                if let Some(deadline) = deadline {
                    tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)).await;
                }
            };
            let final_done = async {
                if let Some(handle) = active_final.as_mut() {
                    let _ = handle.await;
                }
            };
            let partial_done = async {
                if let Some((handle, _)) = active_partial.as_mut() {
                    let _ = handle.await;
                }
            };

            tokio::select! {
                incoming = rx.recv(), if channel_open => {
                    match incoming {
                        Some(job) => accept_job(job, &mut scheduler, &mut active_partial),
                        None => channel_open = false,
                    }
                }
                _ = final_done, if has_final => {
                    active_final = None;
                }
                _ = partial_done, if has_partial => {
                    active_partial = None;
                }
                _ = deadline_sleep, if can_wait_deadline => {}
            }
        }
    });
    TranslationWorker { task }
}

fn spawn_job(
    client: Client,
    job: TranslationJob,
    sink: Arc<dyn TranslationSink>,
    cancel: CancellationToken,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let provider = build_provider(&job.config.provider_id, client);
        let req = TranslateRequest {
            text: job.text.clone(),
            source_language: job.config.source_language.clone(),
            target_language: job.config.target_language.clone(),
        };
        let attempts = if job.kind == JobKind::Final {
            job.max_retries + 1
        } else {
            1
        };
        let mut last_error: Option<ProviderError> = None;
        for attempt in 0..attempts {
            if cancel.is_cancelled() {
                return;
            }
            let acc = Mutex::new(String::new());
            let job_for_delta = job.clone();
            let sink_for_delta = sink.clone();
            let on_delta = move |delta: &str| {
                let mut full = match acc.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                full.push_str(delta);
                sink_for_delta.on_delta(&job_for_delta, &full);
            };
            let result = provider
                .translate(&job.config, &req, &cancel, &on_delta)
                .await;
            match result {
                Ok(text) => {
                    sink.on_complete(&job, Ok(text));
                    return;
                }
                Err(err) => {
                    if err.is_cancelled() {
                        return;
                    }
                    last_error = Some(err);
                    if attempt + 1 < attempts {
                        let delay = Duration::from_millis(300 * 2u64.pow(attempt as u32));
                        tokio::select! {
                            _ = cancel.cancelled() => return,
                            _ = tokio::time::sleep(delay) => {}
                        }
                    }
                }
            }
        }
        if let Some(err) = last_error {
            sink.on_complete(&job, Err(err));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mt::types::ProviderConfig;
    use serde_json::json;
    use std::sync::Mutex as StdMutex;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    struct EchoResponder;

    impl Respond for EchoResponder {
        fn respond(&self, request: &Request) -> ResponseTemplate {
            let body: serde_json::Value =
                serde_json::from_slice(&request.body).unwrap_or_default();
            let text = body
                .pointer("/messages/1/content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{"message": {"content": format!("T:{text}")}}]
            }))
        }
    }

    #[derive(Default)]
    struct Recorder {
        deltas: StdMutex<Vec<(u64, String)>>,
        complete: StdMutex<Vec<(u64, Result<String, String>)>>,
    }

    impl TranslationSink for Recorder {
        fn on_delta(&self, job: &TranslationJob, full_text: &str) {
            self.deltas
                .lock()
                .unwrap()
                .push((job.segment_id.unwrap_or(0), full_text.to_string()));
        }

        fn on_complete(&self, job: &TranslationJob, result: Result<String, ProviderError>) {
            self.complete.lock().unwrap().push((
                job.segment_id.unwrap_or(0),
                result.map_err(|e| e.to_string()),
            ));
        }
    }

    fn final_job(segment: u64, text: &str, base_url: String) -> TranslationJob {
        TranslationJob {
            segment_id: Some(segment),
            revision: 1,
            kind: JobKind::Final,
            text: text.to_string(),
            config: ProviderConfig {
                provider_id: "custom".into(),
                base_url,
                api_key: String::new(),
                model: "echo".into(),
                temperature: 0.0,
                source_language: "en".into(),
                target_language: "vi".into(),
            },
            debounce_ms: 100,
            queued_at_ms: 0,
            max_retries: 0,
        }
    }

    #[tokio::test]
    async fn worker_processes_final_jobs_in_fifo_order() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(EchoResponder)
            .mount(&server)
            .await;
        let recorder = Arc::new(Recorder::default());
        let (tx, rx) = mpsc::unbounded_channel();
        let worker = spawn_translation_worker(Client::new(), rx, recorder.clone());
        tx.send(final_job(1, "one", server.uri())).unwrap();
        tx.send(final_job(2, "two", server.uri())).unwrap();
        tx.send(final_job(3, "three", server.uri())).unwrap();
        drop(tx);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if recorder.complete.lock().unwrap().len() == 3 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let results = recorder.complete.lock().unwrap().clone();
        assert_eq!(results.len(), 3, "expected three completions");
        assert_eq!(results[0], (1, Ok("T:one".to_string())));
        assert_eq!(results[1], (2, Ok("T:two".to_string())));
        assert_eq!(results[2], (3, Ok("T:three".to_string())));
        worker.abort();
    }

    #[tokio::test]
    async fn worker_reports_final_error_after_retries() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(
                ResponseTemplate::new(500)
                    .set_body_json(json!({"error": {"message": "upstream down"}})),
            )
            .mount(&server)
            .await;
        let recorder = Arc::new(Recorder::default());
        let (tx, rx) = mpsc::unbounded_channel();
        let worker = spawn_translation_worker(Client::new(), rx, recorder.clone());
        let mut job = final_job(9, "hello", server.uri());
        job.max_retries = 1;
        tx.send(job).unwrap();
        drop(tx);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !recorder.complete.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let results = recorder.complete.lock().unwrap().clone();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].0, 9);
        assert!(matches!(&results[0].1, Err(message) if message.contains("upstream down")));
        worker.abort();
    }
}
