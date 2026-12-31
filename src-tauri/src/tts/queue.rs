use std::collections::VecDeque;

use crate::settings::TtsPolicy;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TtsItem {
    pub text: String,
    pub target_language: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum EnqueueDecision {
    Queued,
    RejectedFull { dropped_incoming: String },
    DroppedOld { dropped: Vec<String> },
    ReplacedLatest { dropped: Vec<String> },
}

pub struct TtsQueue {
    pending: VecDeque<TtsItem>,
    policy: TtsPolicy,
    max_pending: usize,
}

impl TtsQueue {
    pub fn new(policy: TtsPolicy, max_pending: usize) -> Self {
        Self {
            pending: VecDeque::new(),
            policy,
            max_pending: max_pending.max(1),
        }
    }

    pub fn set_config(&mut self, policy: TtsPolicy, max_pending: usize) {
        self.policy = policy;
        self.max_pending = max_pending.max(1);
        while self.pending.len() > self.max_pending {
            self.pending.pop_front();
        }
    }

    pub fn enqueue(&mut self, item: TtsItem) -> EnqueueDecision {
        match self.policy {
            TtsPolicy::Fifo => {
                if self.pending.len() >= self.max_pending {
                    EnqueueDecision::RejectedFull {
                        dropped_incoming: item.text,
                    }
                } else {
                    self.pending.push_back(item);
                    EnqueueDecision::Queued
                }
            }
            TtsPolicy::DropOld => {
                let mut dropped = Vec::new();
                while self.pending.len() >= self.max_pending {
                    if let Some(old) = self.pending.pop_front() {
                        dropped.push(old.text);
                    }
                }
                self.pending.push_back(item);
                if dropped.is_empty() {
                    EnqueueDecision::Queued
                } else {
                    EnqueueDecision::DroppedOld { dropped }
                }
            }
            TtsPolicy::ReplaceLatest => {
                let dropped: Vec<String> = self.pending.drain(..).map(|i| i.text).collect();
                self.pending.push_back(item);
                if dropped.is_empty() {
                    EnqueueDecision::Queued
                } else {
                    EnqueueDecision::ReplacedLatest { dropped }
                }
            }
        }
    }

    pub fn pop(&mut self) -> Option<TtsItem> {
        self.pending.pop_front()
    }

    pub fn clear(&mut self) -> Vec<TtsItem> {
        self.pending.drain(..).collect()
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(text: &str) -> TtsItem {
        TtsItem {
            text: text.to_string(),
            target_language: "vi".to_string(),
        }
    }

    #[test]
    fn fifo_preserves_order_and_rejects_when_full() {
        let mut q = TtsQueue::new(TtsPolicy::Fifo, 2);
        assert_eq!(q.enqueue(item("a")), EnqueueDecision::Queued);
        assert_eq!(q.enqueue(item("b")), EnqueueDecision::Queued);
        assert_eq!(
            q.enqueue(item("c")),
            EnqueueDecision::RejectedFull {
                dropped_incoming: "c".into()
            }
        );
        assert_eq!(q.len(), 2);
        assert_eq!(q.pop().unwrap().text, "a");
        assert_eq!(q.pop().unwrap().text, "b");
        assert!(q.pop().is_none());
    }

    #[test]
    fn drop_old_removes_oldest_pending_when_queue_is_full() {
        let mut q = TtsQueue::new(TtsPolicy::DropOld, 2);
        assert_eq!(q.enqueue(item("a")), EnqueueDecision::Queued);
        assert_eq!(q.enqueue(item("b")), EnqueueDecision::Queued);
        assert_eq!(
            q.enqueue(item("c")),
            EnqueueDecision::DroppedOld {
                dropped: vec!["a".into()]
            }
        );
        assert_eq!(q.len(), 2);
        assert_eq!(q.pop().unwrap().text, "b");
        assert_eq!(q.pop().unwrap().text, "c");
    }

    #[test]
    fn drop_old_handles_multiple_overflow_after_config_shrink() {
        let mut q = TtsQueue::new(TtsPolicy::DropOld, 4);
        for text in ["a", "b", "c"] {
            q.enqueue(item(text));
        }
        q.set_config(TtsPolicy::DropOld, 1);
        assert_eq!(q.len(), 1);
        assert_eq!(
            q.enqueue(item("d")),
            EnqueueDecision::DroppedOld {
                dropped: vec!["c".into()]
            }
        );
        assert_eq!(q.pop().unwrap().text, "d");
    }

    #[test]
    fn replace_latest_clears_pending_and_keeps_only_newest() {
        let mut q = TtsQueue::new(TtsPolicy::ReplaceLatest, 5);
        assert_eq!(q.enqueue(item("a")), EnqueueDecision::Queued);
        assert_eq!(
            q.enqueue(item("b")),
            EnqueueDecision::ReplacedLatest {
                dropped: vec!["a".into()]
            }
        );
        assert_eq!(
            q.enqueue(item("c")),
            EnqueueDecision::ReplacedLatest {
                dropped: vec!["b".into()]
            }
        );
        assert_eq!(q.len(), 1);
        assert_eq!(q.pop().unwrap().text, "c");
    }

    #[test]
    fn clear_returns_all_pending_items() {
        let mut q = TtsQueue::new(TtsPolicy::Fifo, 5);
        q.enqueue(item("a"));
        q.enqueue(item("b"));
        let cleared = q.clear();
        assert_eq!(
            cleared.into_iter().map(|i| i.text).collect::<Vec<_>>(),
            vec!["a", "b"]
        );
        assert!(q.is_empty());
    }
}
