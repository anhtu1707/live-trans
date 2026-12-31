use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::types::{JobKind, TranslationJob};

#[derive(Debug, PartialEq)]
pub enum AcceptOutcome {
    QueuedFinal {
        dropped_partial: Option<TranslationJob>,
    },
    CoalescedPartial {
        replaced_partial: Option<TranslationJob>,
    },
}

#[derive(Default)]
pub struct TranslationScheduler {
    finals: VecDeque<TranslationJob>,
    pending_partial: Option<TranslationJob>,
    partial_deadline: Option<Instant>,
}

impl TranslationScheduler {
    pub fn accept(&mut self, job: TranslationJob, now: Instant) -> AcceptOutcome {
        match job.kind {
            JobKind::Final => {
                let dropped_partial = self.pending_partial.take();
                self.partial_deadline = None;
                self.finals.push_back(job);
                AcceptOutcome::QueuedFinal { dropped_partial }
            }
            JobKind::Partial => {
                let debounce = Duration::from_millis(job.debounce_ms.max(50));
                let replaced_partial = self.pending_partial.replace(job);
                self.partial_deadline = Some(now + debounce);
                AcceptOutcome::CoalescedPartial { replaced_partial }
            }
        }
    }

    pub fn pop_final(&mut self) -> Option<TranslationJob> {
        self.finals.pop_front()
    }

    pub fn take_partial_if_due(&mut self, now: Instant) -> Option<TranslationJob> {
        if self.pending_partial.is_some()
            && self.partial_deadline.map(|d| d <= now).unwrap_or(false)
        {
            self.partial_deadline = None;
            self.pending_partial.take()
        } else {
            None
        }
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        if self.pending_partial.is_some() {
            self.partial_deadline
        } else {
            None
        }
    }

    pub fn pending_finals(&self) -> usize {
        self.finals.len()
    }

    pub fn has_pending_partial(&self) -> bool {
        self.pending_partial.is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.finals.is_empty() && self.pending_partial.is_none()
    }

    pub fn clear(&mut self) {
        self.finals.clear();
        self.pending_partial = None;
        self.partial_deadline = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mt::types::ProviderConfig;

    fn job(kind: JobKind, segment: u64, text: &str) -> TranslationJob {
        TranslationJob {
            segment_id: Some(segment),
            revision: 1,
            kind,
            text: text.to_string(),
            config: ProviderConfig {
                provider_id: "custom".into(),
                base_url: "http://localhost".into(),
                api_key: String::new(),
                model: "m".into(),
                temperature: 0.2,
                source_language: "en".into(),
                target_language: "vi".into(),
            },
            debounce_ms: 400,
            queued_at_ms: 0,
            max_retries: 0,
        }
    }

    #[test]
    fn finals_are_translated_in_fifo_order() {
        let mut scheduler = TranslationScheduler::default();
        let now = Instant::now();
        for (i, text) in ["one", "two", "three"].iter().enumerate() {
            scheduler.accept(job(JobKind::Final, i as u64 + 1, text), now);
        }
        assert_eq!(scheduler.pending_finals(), 3);
        let order: Vec<String> = std::iter::from_fn(|| scheduler.pop_final())
            .map(|job| job.text)
            .collect();
        assert_eq!(order, vec!["one", "two", "three"]);
        assert!(scheduler.is_empty());
    }

    #[test]
    fn partial_jobs_coalesce_to_the_latest_text_and_reset_debounce() {
        let mut scheduler = TranslationScheduler::default();
        let start = Instant::now();
        let first = scheduler.accept(job(JobKind::Partial, 1, "hello"), start);
        assert!(matches!(
            first,
            AcceptOutcome::CoalescedPartial {
                replaced_partial: None
            }
        ));
        let second = scheduler.accept(
            job(JobKind::Partial, 1, "hello wor"),
            start + Duration::from_millis(200),
        );
        match second {
            AcceptOutcome::CoalescedPartial {
                replaced_partial: Some(prev),
            } => assert_eq!(prev.text, "hello"),
            other => panic!("unexpected outcome {other:?}"),
        }
        let third = scheduler.accept(
            job(JobKind::Partial, 1, "hello world"),
            start + Duration::from_millis(350),
        );
        assert!(matches!(third, AcceptOutcome::CoalescedPartial { .. }));

        assert!(scheduler
            .take_partial_if_due(start + Duration::from_millis(500))
            .is_none());
        assert!(scheduler
            .take_partial_if_due(start + Duration::from_millis(740))
            .is_none());
        let due = scheduler
            .take_partial_if_due(start + Duration::from_millis(750))
            .expect("partial should be due after 400ms from the last update");
        assert_eq!(due.text, "hello world");
        assert!(!scheduler.has_pending_partial());
    }

    #[test]
    fn final_job_cancels_pending_partial_and_takes_priority() {
        let mut scheduler = TranslationScheduler::default();
        let now = Instant::now();
        scheduler.accept(job(JobKind::Partial, 1, "draft"), now);
        let outcome = scheduler.accept(job(JobKind::Final, 1, "final"), now);
        match outcome {
            AcceptOutcome::QueuedFinal {
                dropped_partial: Some(dropped),
            } => assert_eq!(dropped.text, "draft"),
            other => panic!("unexpected outcome {other:?}"),
        }
        assert!(!scheduler.has_pending_partial());
        assert!(scheduler.next_deadline().is_none());
        assert_eq!(scheduler.pop_final().unwrap().text, "final");
    }

    #[test]
    fn clear_discards_all_pending_work() {
        let mut scheduler = TranslationScheduler::default();
        let now = Instant::now();
        scheduler.accept(job(JobKind::Final, 1, "a"), now);
        scheduler.accept(job(JobKind::Partial, 2, "b"), now);
        scheduler.clear();
        assert!(scheduler.is_empty());
        assert!(scheduler.next_deadline().is_none());
    }
}
