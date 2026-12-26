use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output(pub Arc<Value>);

impl serde::Serialize for Output {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl Output {
    pub fn new(value: Value) -> Self {
        Self(Arc::new(value))
    }

    pub fn update_display(&mut self, update: &Self) {
        if self.0["output_type"] == "execute_result" {
            let mut record = (*update.0).clone();
            record["output_type"] = "execute_result".into();
            record["execution_count"] = self.0["execution_count"].clone();
            self.0 = Arc::new(record);
        } else {
            self.0 = update.0.clone();
        }
    }

    pub(super) fn append_stream(&mut self, next: &Self) -> bool {
        if self.0["output_type"] != "stream"
            || next.0["output_type"] != "stream"
            || self.0["name"] != next.0["name"]
        {
            return false;
        }
        if let Some(chunk) = next.0["text"].as_str()
            && self.0["text"]
                .as_str()
                .is_some_and(|s| s.len() + chunk.len() <= 64_000)
            && let Value::String(text) = &mut Arc::make_mut(&mut self.0)["text"]
        {
            text.push_str(chunk);
            return true;
        }
        false
    }
}

pub fn multiline(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Array(lines) => lines.iter().map(Value::as_str).collect(),
        _ => None,
    }
}

#[derive(Debug, PartialEq)]
pub enum Display {
    Text(String),
    Error(String),
    Image(String),
}

impl Output {
    pub fn display(&self) -> Display {
        self.display_with_image_check(|_| true)
    }

    /// Inspect decoded image bytes once, falling back to other MIME types if rejected.
    pub fn display_with_image_check(&self, mut accept: impl FnMut(&[u8]) -> bool) -> Display {
        let raw = &self.0;
        match raw["output_type"].as_str() {
            Some("stream") => {
                let text = plain_value(&raw["text"], PREVIEW_BYTES).unwrap_or_default();
                if raw["name"] == "stderr" {
                    Display::Error(text)
                } else {
                    Display::Text(text)
                }
            }
            Some("error") => Display::Error(self.error_text(PREVIEW_BYTES)),
            _ => {
                use base64::{Engine, engine::general_purpose::STANDARD};
                for (mime, magic) in [
                    ("image/png", &b"\x89PNG\r\n\x1a\n"[..]),
                    ("image/jpeg", &b"\xff\xd8\xff"[..]),
                ] {
                    if let Some(mut data) = multiline(&raw["data"][mime]) {
                        data.retain(|c| !c.is_ascii_whitespace());
                        if data.len() <= 32 * 1024 * 1024
                            && STANDARD
                                .decode(&data)
                                .is_ok_and(|bytes| bytes.starts_with(magic) && accept(&bytes))
                        {
                            return Display::Image(format!("data:{mime};base64,{data}"));
                        }
                    }
                }
                if let Some(text) = plain_value(&raw["data"]["text/plain"], PREVIEW_BYTES) {
                    return Display::Text(text);
                }
                let types = raw["data"]
                    .as_object()
                    .map(|data| data.keys().cloned().collect::<Vec<_>>().join(", "))
                    .unwrap_or_default();
                Display::Text(format!("Unsupported output ({types})"))
            }
        }
    }

    /// The complete plain-text representation, without terminal colors or preview limits.
    pub fn full_text(&self) -> Option<String> {
        let raw = &self.0;
        match raw["output_type"].as_str() {
            Some("stream") => plain_value(&raw["text"], usize::MAX),
            Some("error") => Some(self.error_text(usize::MAX)),
            _ => plain_value(&raw["data"]["text/plain"], usize::MAX),
        }
    }

    fn error_text(&self, limit: usize) -> String {
        let raw = &self.0;
        if let Some(lines) = raw["traceback"]
            .as_array()
            .filter(|lines| !lines.is_empty())
        {
            let trace = lines
                .iter()
                .filter_map(Value::as_str)
                .enumerate()
                .flat_map(|(i, s)| (i > 0).then_some('\n').into_iter().chain(s.chars()));
            let text = plain(trace, limit);
            if !text.is_empty() {
                return text;
            }
        }
        let name = raw["ename"].as_str().unwrap_or("Error");
        let value = raw["evalue"].as_str().unwrap_or("");
        plain(name.chars().chain(": ".chars()).chain(value.chars()), limit)
    }
}

const PREVIEW_BYTES: usize = 64_000;
const TRUNCATED: &str = "\n… Output truncated in preview";

fn plain_value(value: &Value, limit: usize) -> Option<String> {
    match value {
        Value::String(text) => {
            let end = text.floor_char_boundary(limit.min(text.len()));
            let prefix = &text[..end];
            if !prefix.as_bytes().contains(&0x1b) {
                let mut text_out = prefix.to_owned();
                if end < text.len() {
                    text_out.push_str(TRUNCATED);
                }
                Some(text_out)
            } else {
                Some(plain(text.chars(), limit))
            }
        }
        Value::Array(lines) => Some(plain(
            lines.iter().filter_map(Value::as_str).flat_map(str::chars),
            limit,
        )),
        _ => None,
    }
}

fn plain(chars: impl Iterator<Item = char>, limit: usize) -> String {
    let mut chars = chars.peekable();
    let mut result = String::new();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.next_if_eq(&'[').is_some() {
            chars.find(|c| ('@'..='~').contains(c));
        } else if result.len() + c.len_utf8() > limit {
            result.push_str(TRUNCATED);
            break;
        } else {
            result.push(c);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn display_update_keeps_result_count_and_previous_snapshot() {
        let mut result = Output::new(json!({
            "output_type":"execute_result", "execution_count":7,
            "data":{"text/plain":"before"}, "metadata":{}
        }));
        let snapshot = result.clone();
        let update = Output::new(json!({
            "output_type":"display_data", "data":{"text/html":"after"},
            "metadata":{"custom":true}
        }));
        result.update_display(&update);
        assert_eq!(result.0["output_type"], "execute_result");
        assert_eq!(result.0["execution_count"], 7);
        assert_eq!(result.0["data"], update.0["data"]);
        assert_eq!(result.0["metadata"], update.0["metadata"]);
        assert_eq!(snapshot.0["data"]["text/plain"], "before");
    }

    #[test]
    fn full_text_preserves_multiline_results_and_removes_traceback_colors() {
        let result = Output::new(json!({
            "output_type": "execute_result",
            "data": {"text/plain": ["first\n", "日本語\n"]}
        }));
        assert_eq!(result.full_text().as_deref(), Some("first\n日本語\n"));
        let error = Output::new(json!({
            "output_type": "error",
            "traceback": ["Traceback", "\u{1b}[31mValueError\u{1b}[0m: bad value"]
        }));
        assert_eq!(
            error.full_text().as_deref(),
            Some("Traceback\nValueError: bad value")
        );
    }

    #[test]
    fn preview_limits_respect_utf8_and_never_change_stored_output() {
        let long = format!("{}🪐", "x".repeat(PREVIEW_BYTES - 1));
        let output = Output::new(json!({"output_type":"stream","name":"stdout","text":long}));
        let Display::Text(text) = output.display() else {
            panic!()
        };
        assert!(text.ends_with(TRUNCATED));
        assert_eq!(output.0["text"], long);
        assert_eq!(output.full_text().unwrap(), long);
        assert_eq!(
            plain_value(&json!(["\u{1b}[3", "1mred", "\u{1b}[0m"]), PREVIEW_BYTES).unwrap(),
            "red"
        );
        assert_eq!(
            plain_value(&json!("x".repeat(PREVIEW_BYTES)), PREVIEW_BYTES)
                .unwrap()
                .len(),
            PREVIEW_BYTES
        );
    }
}
