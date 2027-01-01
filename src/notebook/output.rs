mod markup;
mod media;
mod plotly;

use super::{TablePreview, table::TableDisplay};
pub use media::{Audio, AudioFormat, Video, VideoFormat};
pub use plotly::Figures;
use serde_json::Value;
use std::sync::Arc;

pub const PLOTLY_MIME: &str = "application/vnd.plotly.v1+json";

/// Notebook-specific actions in precedence order. Static representations
/// retain their lazy iterator across renderer failures.
pub enum Presentation {
    Widget(String),
    Plotly(Option<DisplayCandidates>),
    /// Figures read from HTML, with the rest of the output when it adds content.
    PlotlyHtml(Figures, Option<Box<Presentation>>),
    Table(TablePreview),
    TableViewer(DisplayCandidates),
    Preview(DisplayCandidates),
}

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
    Audio(Audio),
    Video(Video),
    Latex(String),
    Markdown(String),
    Html(String),
    Json,
}

enum Candidate {
    Stream,
    Error,
    Media(media::Representation),
    Latex,
    Markdown,
    Html,
    Json,
    Text,
}

/// A single pass over an immutable output. Only the requested representation
/// is decoded, so callers can resume after a renderer rejects a valid header.
pub struct DisplayCandidates {
    output: Output,
    remaining: std::vec::IntoIter<Candidate>,
}

impl DisplayCandidates {
    pub fn output(&self) -> &Output {
        &self.output
    }

    /// Whether a remaining candidate may require media decoding or document parsing.
    pub fn requires_preparation(&self) -> bool {
        self.remaining.as_slice().iter().any(|candidate| {
            matches!(
                candidate,
                Candidate::Media(_) | Candidate::Markdown | Candidate::Html
            )
        })
    }

    pub fn is_empty(&self) -> bool {
        self.remaining.as_slice().is_empty()
    }

    pub fn has_non_html(&self) -> bool {
        self.remaining
            .as_slice()
            .iter()
            .any(|candidate| !matches!(candidate, Candidate::Html))
    }

    /// Inspect the decoded bytes before constructing the image data URL.
    pub fn next_with_image_check(
        &mut self,
        mut accept: impl FnMut(&[u8]) -> bool,
    ) -> Option<Display> {
        let raw = &self.output.0;
        let data = &raw["data"];
        self.remaining.find_map(|candidate| match candidate {
            Candidate::Stream => {
                let text = plain_value(&raw["text"], PREVIEW_BYTES).unwrap_or_default();
                Some(if raw["name"] == "stderr" {
                    Display::Error(text)
                } else {
                    Display::Text(text)
                })
            }
            Candidate::Error => Some(Display::Error(self.output.error_text(PREVIEW_BYTES))),
            Candidate::Media(media) => media.decode(data, &mut accept),
            Candidate::Latex => rich_source(&data["text/latex"]).map(Display::Latex),
            Candidate::Markdown => rich_source(&data["text/markdown"]).map(Display::Markdown),
            Candidate::Html => media::ipython_media(&data["text/html"])
                .or_else(|| static_html(&data["text/html"]).map(Display::Html)),
            Candidate::Json => Some(Display::Json),
            Candidate::Text => text_fallback(data, PREVIEW_BYTES).map(Display::Text),
        })
    }
}

impl Iterator for DisplayCandidates {
    type Item = Display;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_with_image_check(|_| true)
    }
}

impl Output {
    pub fn presentation(&self) -> Presentation {
        let data = &self.0["data"];
        if let Some(id) = data["application/vnd.jupyter.widget-view+json"]["model_id"].as_str() {
            return Presentation::Widget(id.to_owned());
        }
        if data[PLOTLY_MIME]["data"].is_array() {
            let candidates = self.display_candidates();
            return Presentation::Plotly(candidates.has_non_html().then_some(candidates));
        }
        let figures = plotly::figures(&data["text/html"]);
        if !figures.charts.is_empty() {
            let rest = self.static_presentation();
            let shown = !matches!(rest, Presentation::Preview(_)) || self.adds_to_html_chart();
            return Presentation::PlotlyHtml(figures, shown.then(|| Box::new(rest)));
        }
        self.static_presentation()
    }

    /// Whether anything besides chart markup is worth showing next to a chart.
    fn adds_to_html_chart(&self) -> bool {
        let data = &self.0["data"];
        self.display_candidates()
            .remaining
            .as_slice()
            .iter()
            .any(|candidate| match candidate {
                Candidate::Html => static_html(&data["text/html"]).is_some_and(|s| has_text(&s)),
                // IPython describes the wrapper object instead of the chart.
                Candidate::Text => text_fallback(data, PREVIEW_BYTES)
                    .is_some_and(|s| s.trim() != "<IPython.core.display.HTML object>"),
                _ => true,
            })
    }

    fn static_presentation(&self) -> Presentation {
        if self.needs_table_check()
            && let Some(table) = self.table_display()
        {
            return match table {
                TableDisplay::Inline(preview) => Presentation::Table(preview),
                TableDisplay::Viewer => Presentation::TableViewer(self.display_candidates()),
            };
        }
        Presentation::Preview(self.display_candidates())
    }

    /// Collect only format keys in display order. Keep payloads in the shared output.
    pub fn display_candidates(&self) -> DisplayCandidates {
        let data = &self.0["data"];
        let mut candidates = Vec::new();
        match self.0["output_type"].as_str() {
            Some("stream") => candidates.push(Candidate::Stream),
            Some("error") => candidates.push(Candidate::Error),
            _ => {
                candidates.extend(media::representations(data).map(Candidate::Media));
                if !data["text/latex"].is_null() {
                    candidates.push(Candidate::Latex);
                }
                if !data["text/markdown"].is_null() {
                    candidates.push(Candidate::Markdown);
                }
                if !data["text/html"].is_null() {
                    candidates.push(Candidate::Html);
                }
                // A JSON null is a result too.
                if data.get("application/json").is_some() {
                    candidates.push(Candidate::Json);
                }
                if TEXT_FORMATS.iter().any(|mime| !data[*mime].is_null()) {
                    candidates.push(Candidate::Text);
                }
            }
        }
        DisplayCandidates {
            output: self.clone(),
            remaining: candidates.into_iter(),
        }
    }

    pub fn display(&self) -> Display {
        self.display_with_image_check(|_| true)
    }

    pub fn display_with_image_check(&self, accept: impl FnMut(&[u8]) -> bool) -> Display {
        self.display_candidates()
            .next_with_image_check(accept)
            .unwrap_or_else(|| Display::Text(self.text_preview()))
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

    /// Limit plain output before copying it out of the notebook.
    pub fn plain_preview(&self, limit: usize) -> Option<String> {
        let raw = &self.0;
        match raw["output_type"].as_str() {
            Some("stream") => plain_value(&raw["text"], limit),
            Some("error") => Some(self.error_text(limit)),
            _ => plain_value(&raw["data"]["text/plain"], limit),
        }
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

/// HTML within the preview limit. Scripts never render, so a large library
/// embedded beside the content does not count toward the limit.
fn static_html(value: &Value) -> Option<String> {
    if let Some(source) = rich_source(value) {
        return Some(source);
    }
    let source = bounded_multiline(value, plotly::MAX_HTML_BYTES)?;
    let mut result = String::new();
    for piece in markup::pieces(&source) {
        if let markup::Piece::Static(content) = piece {
            if content.len() > PREVIEW_BYTES - result.len() {
                return None;
            }
            result.push_str(content);
        }
    }
    (!result.trim().is_empty()).then_some(result)
}

fn has_text(html: &str) -> bool {
    let fragment = scraper::Html::parse_fragment(html);
    fragment.root_element().descendants().any(|node| {
        node.value()
            .as_text()
            .is_some_and(|text| !text.trim().is_empty())
            && !node.ancestors().any(|parent| {
                parent
                    .value()
                    .as_element()
                    .is_some_and(|e| matches!(e.name(), "script" | "style" | "template" | "title"))
            })
    })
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

const TEXT_FORMATS: [&str; 3] = ["text/plain", "text/latex", "text/markdown"];

fn text_fallback(data: &Value, limit: usize) -> Option<String> {
    TEXT_FORMATS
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
    fn widget_then_plotly_take_priority_over_a_valid_table() {
        let mut data = json!({"application/vnd.dataresource+json":{
            "schema":{"fields":[{"name":"A"}]}, "data":[{"A":42}]
        }});
        let present = |data: &Value| Output::new(json!({"data":data})).presentation();
        assert!(matches!(present(&data), Presentation::Table(_)));
        data[PLOTLY_MIME] = json!({"data":[]});
        assert!(matches!(present(&data), Presentation::Plotly(None)));
        data["text/plain"] = json!("summary");
        assert!(matches!(present(&data), Presentation::Plotly(Some(_))));
        data["application/vnd.jupyter.widget-view+json"] = json!({"model_id":"slider"});
        assert!(matches!(present(&data), Presentation::Widget(id) if id == "slider"));
    }

    #[test]
    fn html_charts_keep_only_useful_static_content() {
        let chart = "<div><script>Plotly.newPlot('a',[],{})</script></div>";
        let rest = |data: Value| match Output::new(json!({"data":data})).presentation() {
            Presentation::PlotlyHtml(figures, rest) => {
                assert_eq!(figures.charts.len(), 1);
                rest.map(|rest| *rest)
            }
            _ => panic!("missing chart"),
        };
        let label = "<IPython.core.display.HTML object>";
        assert!(rest(json!({"text/html":chart})).is_none());
        assert!(rest(json!({"text/html":chart,"text/plain":label})).is_none());
        assert!(matches!(
            rest(json!({"text/html":chart,"text/plain":"summary"})),
            Some(Presentation::Preview(_))
        ));
        assert!(matches!(
            rest(json!({"text/html":format!("<h2>Sales</h2>{chart}"),"text/plain":label})),
            Some(Presentation::Preview(_))
        ));
        // A default export embeds plotly.js, far beyond the preview limit.
        let library = format!("<script>{}</script>", "x".repeat(5_000_000));
        let export = format!("<h2>Sales</h2><div>{library}{chart}</div>");
        let Some(Presentation::Preview(mut candidates)) =
            rest(json!({"text/html":export,"text/plain":label}))
        else {
            panic!("missing heading")
        };
        assert_eq!(
            candidates.next(),
            Some(Display::Html("<h2>Sales</h2><div><div></div></div>".into()))
        );
        assert!(
            rest(json!({"text/html":format!("{library}{chart}"),"text/plain":label})).is_none()
        );
        let table = "<table class='dataframe'><thead><tr><th>A</th></tr></thead><tbody><tr><td>1</td></tr></tbody></table>";
        assert!(matches!(
            rest(json!({"text/html":format!("{table}{chart}")})),
            Some(Presentation::Table(_))
        ));
        let output = Output::new(json!({"data":{"text/html":chart,(PLOTLY_MIME):{"data":[]}}}));
        assert!(matches!(output.presentation(), Presentation::Plotly(None)));
    }

    #[test]
    fn candidates_keep_priority_and_resume_without_rechecking_images() {
        let output = Output::new(json!({"data":{
            "text/plain":"fallback", "application/json":null, "text/html":"<p>summary</p>",
            "text/markdown":"**Result**", "text/latex":"x^2",
            "image/jpeg":"/9j/", "image/png":"invalid!", "image/svg+xml":"<svg/>"
        }}));
        let mut candidates = output.display_candidates();
        let mut checked = Vec::new();
        for _ in 0..2 {
            let image = candidates.next_with_image_check(|bytes| {
                checked.push(bytes.to_vec());
                true
            });
            assert!(matches!(image, Some(Display::Image(_))));
        }
        assert_eq!(checked, [b"<svg/>".to_vec(), vec![255, 216, 255]]);
        assert_eq!(
            candidates.collect::<Vec<_>>(),
            [
                Display::Latex("x^2".into()),
                Display::Markdown("**Result**".into()),
                Display::Html("<p>summary</p>".into()),
                Display::Json,
                Display::Text("fallback".into())
            ]
        );
    }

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
