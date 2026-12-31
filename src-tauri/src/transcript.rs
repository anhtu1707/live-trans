use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub id: u64,
    pub start: f64,
    pub end: f64,
    pub source: String,
    pub source_status: String,
    pub translation: String,
    pub translation_status: String,
    pub translation_revision: u64,
    pub latency_ms: Option<u64>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub error: Option<String>,
    pub created_at_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub text: String,
    pub translation: String,
    pub translation_status: String,
    pub revision: u64,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptSnapshot {
    pub segments: Vec<Segment>,
    pub draft: Option<Draft>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TranscriptEvent {
    Reset,
    Segment { segment: Segment },
    Draft { draft: Option<Draft> },
    Eou { at: f64 },
}

pub struct TranscriptStore {
    segments: BTreeMap<u64, Segment>,
    draft: Option<Draft>,
    next_id: u64,
    next_revision: u64,
    max_segments: usize,
}

impl Default for TranscriptStore {
    fn default() -> Self {
        Self::new()
    }
}

impl TranscriptStore {
    pub fn new() -> Self {
        Self {
            segments: BTreeMap::new(),
            draft: None,
            next_id: 1,
            next_revision: 1,
            max_segments: 500,
        }
    }

    pub fn reset(&mut self) {
        self.segments.clear();
        self.draft = None;
    }

    pub fn snapshot(&self) -> TranscriptSnapshot {
        TranscriptSnapshot {
            segments: self.segments.values().cloned().collect(),
            draft: self.draft.clone(),
        }
    }

    pub fn create_segment(&mut self, source: String, start: f64, end: f64) -> Segment {
        let id = self.next_id;
        self.next_id += 1;
        let segment = Segment {
            id,
            start: start.max(0.0),
            end: end.max(start).max(0.0),
            source,
            source_status: "final".to_string(),
            translation: String::new(),
            translation_status: "pending".to_string(),
            translation_revision: 1,
            latency_ms: None,
            provider: None,
            model: None,
            error: None,
            created_at_ms: now_ms(),
        };
        self.segments.insert(id, segment.clone());
        while self.segments.len() > self.max_segments {
            if let Some(first_key) = self.segments.keys().next().copied() {
                self.segments.remove(&first_key);
            } else {
                break;
            }
        }
        segment
    }

    pub fn update_translation_text(
        &mut self,
        id: u64,
        revision: u64,
        full_text: &str,
    ) -> Option<Segment> {
        let segment = self.segments.get_mut(&id)?;
        if segment.translation_revision != revision {
            return None;
        }
        segment.translation = full_text.to_string();
        segment.translation_status = "streaming".to_string();
        segment.error = None;
        Some(segment.clone())
    }

    pub fn finish_translation(
        &mut self,
        id: u64,
        revision: u64,
        result: Result<String, String>,
        latency_ms: u64,
        provider: &str,
        model: &str,
    ) -> Option<Segment> {
        let segment = self.segments.get_mut(&id)?;
        if segment.translation_revision != revision {
            return None;
        }
        segment.latency_ms = Some(latency_ms);
        segment.provider = Some(provider.to_string());
        segment.model = Some(model.to_string());
        match result {
            Ok(text) => {
                segment.translation = text;
                segment.translation_status = "done".to_string();
                segment.error = None;
            }
            Err(err) => {
                segment.translation_status = "error".to_string();
                segment.error = Some(err);
            }
        }
        Some(segment.clone())
    }

    pub fn complete_local_segment(
        &mut self,
        id: u64,
        text: &str,
        reason: &str,
    ) -> Option<Segment> {
        let segment = self.segments.get_mut(&id)?;
        segment.translation = text.to_string();
        segment.translation_status = "done".to_string();
        segment.latency_ms = Some(0);
        segment.provider = Some("local".to_string());
        segment.model = Some(reason.to_string());
        segment.error = None;
        Some(segment.clone())
    }

    pub fn upsert_draft_source(&mut self, text: String) -> Option<Draft> {
        if text.trim().is_empty() {
            return None;
        }
        match self.draft.as_mut() {
            Some(draft) => {
                if draft.text == text {
                    return None;
                }
                draft.text = text;
                Some(draft.clone())
            }
            None => {
                self.draft = Some(Draft {
                    text,
                    translation: String::new(),
                    translation_status: "disabled".to_string(),
                    revision: 0,
                    error: None,
                });
                self.draft.clone()
            }
        }
    }

    pub fn clear_draft(&mut self) -> bool {
        self.draft.take().is_some()
    }

    pub fn has_draft(&self) -> bool {
        self.draft.is_some()
    }

    pub fn begin_draft_revision(&mut self, status: &str) -> Option<(u64, Draft)> {
        let draft = self.draft.as_mut()?;
        let revision = self.next_revision;
        self.next_revision += 1;
        draft.revision = revision;
        draft.translation_status = status.to_string();
        draft.error = None;
        Some((revision, draft.clone()))
    }

    pub fn set_draft_status(&mut self, status: &str, translation: Option<String>) -> Option<Draft> {
        let draft = self.draft.as_mut()?;
        draft.translation_status = status.to_string();
        if let Some(text) = translation {
            draft.translation = text;
        }
        Some(draft.clone())
    }

    pub fn update_draft_translation(
        &mut self,
        revision: u64,
        full_text: &str,
        status: &str,
    ) -> Option<Draft> {
        let draft = self.draft.as_mut()?;
        if draft.revision != revision {
            return None;
        }
        draft.translation = full_text.to_string();
        draft.translation_status = status.to_string();
        draft.error = None;
        Some(draft.clone())
    }

    pub fn set_draft_error(&mut self, error: String) -> Option<Draft> {
        let draft = self.draft.as_mut()?;
        draft.translation_status = "error".to_string();
        draft.error = Some(error);
        Some(draft.clone())
    }

    pub fn finish_draft_translation(
        &mut self,
        revision: u64,
        result: Result<String, String>,
    ) -> Option<Draft> {
        let draft = self.draft.as_mut()?;
        if draft.revision != revision {
            return None;
        }
        match result {
            Ok(text) => {
                draft.translation = text;
                draft.translation_status = "done".to_string();
                draft.error = None;
            }
            Err(err) => {
                draft.translation_status = "error".to_string();
                draft.error = Some(err);
            }
        }
        Some(draft.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_get_monotonic_ids_and_snapshot_sorted() {
        let mut store = TranscriptStore::new();
        let a = store.create_segment("one".into(), 0.0, 1.0);
        let b = store.create_segment("two".into(), 1.0, 2.0);
        assert!(b.id > a.id);
        let snapshot = store.snapshot();
        assert_eq!(snapshot.segments.len(), 2);
        assert_eq!(snapshot.segments[0].source, "one");
    }

    #[test]
    fn translation_updates_require_matching_revision() {
        let mut store = TranscriptStore::new();
        let seg = store.create_segment("hello".into(), 0.0, 1.0);
        assert!(store.update_translation_text(seg.id, 99, "stale").is_none());
        let updated = store
            .update_translation_text(seg.id, 1, "xin chào")
            .unwrap();
        assert_eq!(updated.translation_status, "streaming");
        assert_eq!(updated.translation, "xin chào");
        let done = store
            .finish_translation(seg.id, 1, Ok("xin chào".into()), 42, "openai", "gpt")
            .unwrap();
        assert_eq!(done.translation_status, "done");
        assert_eq!(done.latency_ms, Some(42));
        assert_eq!(done.provider.as_deref(), Some("openai"));
    }

    #[test]
    fn draft_lifecycle_and_stale_partial_results() {
        let mut store = TranscriptStore::new();
        let draft = store.upsert_draft_source("hel".into()).unwrap();
        assert_eq!(draft.translation_status, "disabled");
        assert!(store.upsert_draft_source("hel".into()).is_none());
        let (rev1, _) = store.begin_draft_revision("debouncing").unwrap();
        let updated = store.upsert_draft_source("hello".into()).unwrap();
        assert_eq!(updated.text, "hello");
        let (rev2, _) = store.begin_draft_revision("debouncing").unwrap();
        assert!(rev2 > rev1);
        assert!(store
            .update_draft_translation(rev1, "stale", "streaming")
            .is_none());
        let streaming = store
            .update_draft_translation(rev2, "xin chào", "streaming")
            .unwrap();
        assert_eq!(streaming.translation_status, "streaming");
        let done = store
            .finish_draft_translation(rev2, Ok("xin chào".into()))
            .unwrap();
        assert_eq!(done.translation_status, "done");
        assert!(store.clear_draft());
        assert!(!store.clear_draft());
        assert!(store.snapshot().draft.is_none());
    }

    #[test]
    fn max_segments_evicts_oldest() {
        let mut store = TranscriptStore::new();
        store.max_segments = 2;
        store.create_segment("a".into(), 0.0, 1.0);
        store.create_segment("b".into(), 1.0, 2.0);
        store.create_segment("c".into(), 2.0, 3.0);
        let sources: Vec<String> = store
            .snapshot()
            .segments
            .into_iter()
            .map(|s| s.source)
            .collect();
        assert_eq!(sources, vec!["b", "c"]);
    }
}
