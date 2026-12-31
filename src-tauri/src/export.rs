use crate::transcript::TranscriptSnapshot;

pub fn format_srt_time(seconds: f64) -> String {
    let total_ms = (seconds.max(0.0) * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_secs = total_ms / 1000;
    let secs = total_secs % 60;
    let total_mins = total_secs / 60;
    let mins = total_mins % 60;
    let hours = total_mins / 60;
    format!("{hours:02}:{mins:02}:{secs:02},{ms:03}")
}

fn format_clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let secs = total % 60;
    let mins = (total / 60) % 60;
    let hours = total / 3600;
    if hours > 0 {
        format!("{hours:02}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

fn target_text(segment: &crate::transcript::Segment) -> &str {
    if !segment.translation.trim().is_empty()
        && segment.translation_status != "error"
    {
        segment.translation.trim()
    } else {
        segment.source.trim()
    }
}

pub fn format_srt(snapshot: &TranscriptSnapshot) -> String {
    let mut out = String::new();
    let mut index = 1usize;
    for segment in &snapshot.segments {
        let text = target_text(segment);
        if text.is_empty() {
            continue;
        }
        let start = segment.start.max(0.0);
        let mut end = segment.end.max(start + 0.8);
        if end - start > 7.0 {
            end = start + 7.0;
        }
        out.push_str(&format!("{index}\n"));
        out.push_str(&format!(
            "{} --> {}\n",
            format_srt_time(start),
            format_srt_time(end)
        ));
        out.push_str(text);
        out.push_str("\n\n");
        index += 1;
    }
    out.trim_end().to_string()
}

pub fn format_txt(snapshot: &TranscriptSnapshot) -> String {
    let mut blocks = Vec::new();
    for segment in &snapshot.segments {
        let source = segment.source.trim();
        let translation = segment.translation.trim();
        if source.is_empty() && translation.is_empty() {
            continue;
        }
        let stamp = format_clock(segment.start);
        let mut block = String::new();
        block.push_str(&format!("[{stamp}] SOURCE  {source}"));
        if !translation.is_empty() {
            block.push_str(&format!("\n[{stamp}] TARGET  {translation}"));
        }
        blocks.push(block);
    }
    blocks.join("\n\n")
}

pub fn format_json(snapshot: &TranscriptSnapshot) -> String {
    serde_json::to_string_pretty(&snapshot.segments).unwrap_or_else(|_| "[]".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::Segment;

    fn segment(id: u64, start: f64, end: f64, source: &str, translation: &str) -> Segment {
        Segment {
            id,
            start,
            end,
            source: source.to_string(),
            source_status: "final".into(),
            translation: translation.to_string(),
            translation_status: if translation.is_empty() {
                "pending".into()
            } else {
                "done".into()
            },
            translation_revision: 1,
            latency_ms: Some(12),
            provider: Some("openai".into()),
            model: Some("gpt".into()),
            error: None,
            created_at_ms: 0,
        }
    }

    #[test]
    fn formats_srt_timestamps_and_skips_empty_segments() {
        let snapshot = TranscriptSnapshot {
            segments: vec![
                segment(1, 0.0, 1.25, "Hello", "Xin chào"),
                segment(2, 1.25, 2.0, "", ""),
                segment(3, 61.5, 65.0, "World", ""),
            ],
            draft: None,
        };
        let srt = format_srt(&snapshot);
        assert!(srt.starts_with("1\n00:00:00,000 --> 00:00:01,250\nXin chào\n\n2\n"));
        assert!(srt.contains("00:01:01,500 --> 00:01:05,000\nWorld"));
        assert!(!srt.contains("3\n"));
        assert_eq!(format_srt_time(3661.123), "01:01:01,123");
    }

    #[test]
    fn formats_bilingual_txt_with_timestamps() {
        let snapshot = TranscriptSnapshot {
            segments: vec![segment(1, 5.0, 8.0, "Hello", "Xin chào")],
            draft: None,
        };
        let txt = format_txt(&snapshot);
        assert_eq!(txt, "[00:05] SOURCE  Hello\n[00:05] TARGET  Xin chào");
    }

    #[test]
    fn json_export_contains_translated_segments() {
        let snapshot = TranscriptSnapshot {
            segments: vec![segment(1, 0.0, 1.0, "Hello", "Xin chào")],
            draft: None,
        };
        let json = format_json(&snapshot);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value[0]["source"], "Hello");
        assert_eq!(value[0]["translation"], "Xin chào");
    }
}
