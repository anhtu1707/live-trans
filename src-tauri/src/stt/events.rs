use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct SttWord {
    pub text: String,
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub end: f64,
    #[serde(default)]
    pub join: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SttEvent {
    Commit { words: Vec<SttWord> },
    Replace { words: Vec<SttWord> },
    Partial { open: Vec<SttWord>, tail: Vec<SttWord> },
    Eou { at: f64, p: f64 },
}

pub fn parse_events(json: &str) -> Result<Vec<SttEvent>, String> {
    let value: Value =
        serde_json::from_str(json).map_err(|e| format!("Invalid TinyASR event JSON: {e}"))?;
    let Some(array) = value.as_array() else {
        return Err("TinyASR event payload is not a JSON array".to_string());
    };
    let mut events = Vec::with_capacity(array.len());
    for item in array {
        let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
        if !matches!(kind, "commit" | "replace" | "partial" | "eou") {
            continue;
        }
        let event: SttEvent = serde_json::from_value(item.clone())
            .map_err(|e| format!("Invalid TinyASR '{kind}' event: {e}"))?;
        events.push(event);
    }
    Ok(events)
}

pub fn words_to_text(words: &[SttWord]) -> String {
    let mut out = String::new();
    for (index, word) in words.iter().enumerate() {
        let text = word.text.as_str();
        if text.is_empty() {
            continue;
        }
        if out.is_empty() {
            out.push_str(text);
        } else if word.join || index == 0 {
            out.push_str(text);
        } else {
            out.push(' ');
            out.push_str(text);
        }
    }
    out
}

pub fn partial_text(open: &[SttWord], tail: &[SttWord]) -> String {
    let mut all = Vec::with_capacity(open.len() + tail.len());
    all.extend_from_slice(open);
    all.extend_from_slice(tail);
    words_to_text(&all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_commit_partial_and_eou_events() {
        let json = r#"[
            {"type":"partial","open":[{"text":"Xin","start":0.2,"end":0.5}],"tail":[{"text":"chào","start":0.5,"end":0.9}]},
            {"type":"commit","words":[{"text":"Xin","start":0.1,"end":0.4},{"text":"chào.","start":0.4,"end":0.8}]},
            {"type":"eou","at":1.25,"p":0.93}
        ]"#;
        let events = parse_events(json).unwrap();
        assert_eq!(events.len(), 3);
        match &events[0] {
            SttEvent::Partial { open, tail } => {
                assert_eq!(partial_text(open, tail), "Xin chào");
            }
            other => panic!("unexpected event {other:?}"),
        }
        match &events[1] {
            SttEvent::Commit { words } => {
                assert_eq!(words_to_text(words), "Xin chào.");
                assert_eq!(words[0].start, 0.1);
            }
            other => panic!("unexpected event {other:?}"),
        }
        assert!(matches!(events[2], SttEvent::Eou { at, p } if (at - 1.25).abs() < 1e-9 && (p - 0.93).abs() < 1e-9));
    }

    #[test]
    fn join_flag_concatenates_without_spaces() {
        let words = vec![
            SttWord { text: "你".into(), start: 0.0, end: 0.2, join: false },
            SttWord { text: "好".into(), start: 0.2, end: 0.4, join: true },
            SttWord { text: "世界".into(), start: 0.4, end: 0.8, join: true },
        ];
        assert_eq!(words_to_text(&words), "你好世界");
    }

    #[test]
    fn empty_array_and_unknown_events_are_tolerated() {
        assert!(parse_events("[]").unwrap().is_empty());
        let events = parse_events(r#"[{"type":"language","code":"vi"}]"#).unwrap();
        assert!(events.is_empty());
        assert!(parse_events("not json").is_err());
        assert!(parse_events(r#"{"type":"eou"}"#).is_err());
    }
}
