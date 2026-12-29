mod media;

use serde_json::Value;
use std::{sync::Arc, time::Duration};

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
    Mp4(Vec<u8>),
    QuickTime(Vec<u8>),
    WebM(Vec<u8>),
    WebMAudio(Vec<u8>),
    M4a(Vec<u8>, Option<Duration>),
    Aac(Vec<u8>, Duration),
    Wav(Vec<u8>),
    Aiff(Vec<u8>),
    Au(Vec<u8>),
    Caf(Vec<u8>),
    Mp3(Vec<u8>),
    Flac(Vec<u8>),
    Ogg(Vec<u8>),
    Latex(String),
    Markdown(String),
    Html(String),
    Json,
}

impl Output {
    pub fn display(&self) -> Display {
        self.display_with_image_check(|_| true)
    }

    /// Inspect decoded image bytes once, falling back to other MIME types if rejected.
    pub fn display_with_image_check(&self, mut accept: impl FnMut(&[u8]) -> bool) -> Display {
        self.display_from_image(0, |_, bytes| accept(bytes))
    }

    /// Start at zero for the whole bundle. If a decoder later rejects an accepted
    /// image, resume at its index plus one without decoding earlier candidates.
    pub fn display_from_image(
        &self,
        first_image: usize,
        accept: impl FnMut(usize, &[u8]) -> bool,
    ) -> Display {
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
                if let Some(display) = self.embedded_media(first_image, accept) {
                    return display;
                }
                if let Some(source) = rich_source(&raw["data"]["text/latex"]) {
                    return Display::Latex(source);
                }
                if let Some(source) = rich_source(&raw["data"]["text/markdown"]) {
                    return Display::Markdown(source);
                }
                if let Some(display) = media::ipython_media(&raw["data"]["text/html"]) {
                    return display;
                }
                if let Some(source) = rich_source(&raw["data"]["text/html"]) {
                    return Display::Html(source);
                }
                if self.has_json() {
                    return Display::Json;
                }
                if first_image > 0 {
                    return match text_fallback(&raw["data"], PREVIEW_BYTES) {
                        Some(text) => Display::Text(text),
                        None => Display::Error(
                            "Could not decode this image. Check the file and installed codecs."
                                .into(),
                        ),
                    };
                }
                Display::Text(self.text_preview())
            }
        }
    }

    pub fn has_json(&self) -> bool {
        // A JSON null is a result too. Indexing alone cannot distinguish it from absence.
        self.0["data"].get("application/json").is_some()
    }

    /// Bounded text for a MIME bundle whose rich content cannot be displayed.
    pub fn text_preview(&self) -> String {
        let data = &self.0["data"];
        if let Some(text) = text_fallback(data, PREVIEW_BYTES) {
            return text;
        }
        if !data["text/html"].is_null() {
            return "No static HTML preview available.".into();
        }
        let types = data
            .as_object()
            .map(|data| data.keys().cloned().collect::<Vec<_>>().join(", "))
            .unwrap_or_default();
        format!("Unsupported output ({types})")
    }

    /// The complete plain-text representation, without terminal colors or preview limits.
    pub fn full_text(&self) -> Option<String> {
        let raw = &self.0;
        match raw["output_type"].as_str() {
            Some("stream") => plain_value(&raw["text"], usize::MAX),
            Some("error") => Some(self.error_text(usize::MAX)),
            _ => text_fallback(&raw["data"], usize::MAX)
                .or_else(|| multiline(&raw["data"]["text/html"]))
                .or_else(|| {
                    raw["data"]
                        .get("application/json")
                        .map(|value| format!("{value:#}"))
                }),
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

// Only parse complete documents. Check the size before joining notebook lines.
fn rich_source(value: &Value) -> Option<String> {
    bounded_multiline(value, PREVIEW_BYTES).filter(|s| !s.trim().is_empty())
}

fn bounded_multiline(value: &Value, limit: usize) -> Option<String> {
    match value {
        Value::String(s) if s.len() <= limit => {}
        Value::Array(lines) => {
            let mut remaining = limit;
            for line in lines {
                remaining = remaining.checked_sub(line.as_str()?.len())?;
            }
        }
        _ => return None,
    }
    multiline(value)
}

fn text_fallback(data: &Value, limit: usize) -> Option<String> {
    ["text/plain", "text/latex", "text/markdown"]
        .into_iter()
        .find_map(|mime| plain_value(&data[mime], limit))
}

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
    fn json_results_distinguish_null_from_absence_and_preserve_numbers() {
        for value in [
            "null",
            "true",
            r#""hello""#,
            "18446744073709551617",
            "0.1234567890123456789",
        ] {
            let output = Output::new(
                serde_json::from_str(&format!(r#"{{"data":{{"application/json":{value}}}}}"#))
                    .unwrap(),
            );
            assert_eq!(output.display(), Display::Json);
            assert_eq!(output.full_text().as_deref(), Some(value));
        }
        let plain = Output::new(json!({"data":{"text/plain":"null"}}));
        assert_eq!(plain.display(), Display::Text("null".into()));
    }

    #[test]
    fn latex_precedes_plain_text_but_keeps_the_original_bundle() {
        let output = Output::new(json!({"data": {
            "text/latex": ["$$\n", "x^2\n", "$$"], "text/plain": "x**2"
        }}));
        assert_eq!(output.display(), Display::Latex("$$\nx^2\n$$".into()));
        assert_eq!(output.full_text().as_deref(), Some("x**2"));
        assert_eq!(output.0["data"]["text/latex"][1], "x^2\n");
    }

    #[test]
    fn html_preview_preserves_the_bundle_and_never_shows_partial_markup() {
        let html = ["<b>一</b>\n", "<p>二</p>"];
        let output = Output::new(json!({"data":{"text/html":html,"text/plain":"fallback"}}));
        assert_eq!(output.display(), Display::Html(html.concat()));
        assert_eq!(output.text_preview(), "fallback");
        assert_eq!(output.0["data"]["text/html"], json!(html));

        let large = format!("<p>{}</p>", "x".repeat(PREVIEW_BYTES));
        let output = Output::new(json!({"data":{"text/html":large}}));
        assert!(matches!(output.display(), Display::Text(text) if !text.contains("<p>")));
        assert_eq!(output.full_text().as_deref(), Some(large.as_str()));
    }

    #[test]
    fn markdown_precedes_plain_text_and_leaves_streams_literal() {
        let source = "**Result** $x^2$";
        let output = Output::new(json!({"data":{"text/markdown":source, "text/plain":"result"}}));
        assert_eq!(output.display(), Display::Markdown(source.into()));
        assert_eq!(output.full_text().as_deref(), Some("result"));
        let stream = Output::new(json!({"output_type":"stream", "text":source}));
        assert_eq!(stream.display(), Display::Text(source.into()));
    }

    #[test]
    fn incomplete_or_empty_rich_output_falls_back_to_text() {
        let source = "x".repeat(PREVIEW_BYTES + 1);
        for mime in ["text/latex", "text/markdown"] {
            let output = Output::new(json!({"data":{(mime):source}}));
            assert!(matches!(output.display(), Display::Text(s) if s.ends_with(TRUNCATED)));
            assert_eq!(output.full_text().as_deref(), Some(source.as_str()));
            for value in [json!(["x", &source[1..]]), json!("  "), json!(["x", 42])] {
                let output = Output::new(json!({"data":{(mime):value,"text/plain":"result"}}));
                assert_eq!(output.display(), Display::Text("result".into()));
            }
        }
    }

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
