//! Read figures from the HTML that plotly.py writes, without running any of it.
use super::{
    Output, PLOTLY_MIME, bounded_multiline,
    markup::{Piece, pieces},
};
use serde_json::{Value, json};

// A standalone export embeds plotly.js (about 5 MB) beside the figure.
pub(super) const MAX_HTML_BYTES: usize = 32 * 1024 * 1024;
// Every figure gets its own button. Keep one result as light as a page of results.
const MAX_FIGURES: usize = 24;
// Each rejected call can scan the rest of its script. Bound malformed input.
const MAX_REJECTED: usize = 64;

#[derive(Default)]
pub struct Figures {
    pub charts: Vec<Output>,
    /// The result holds more calls than Marius reads.
    pub truncated: bool,
}

/// Extract each `Plotly.newPlot(id, data, layout, …)` call whose arguments are
/// JSON literals. Calls built from any other expression are ignored.
pub(super) fn figures(html: &Value) -> Figures {
    // Avoid joining the lines of unrelated results.
    let mentions_plot = match html {
        Value::String(s) => s.contains(Call::NewPlot.name()),
        Value::Array(lines) => lines
            .iter()
            .filter_map(Value::as_str)
            .any(|line| line.contains(Call::NewPlot.name())),
        _ => false,
    };
    let mut result = Figures::default();
    if !mentions_plot {
        return result;
    }
    let Some(html) = bounded_multiline(html, MAX_HTML_BYTES) else {
        return result;
    };
    let mut figures = Vec::new();
    let mut rejected = 0;
    'scripts: for piece in pieces(&html) {
        let Piece::Script(script) = piece else {
            continue;
        };
        // Frames arrive in a separate call for a chart in the same script.
        let first = figures.len();
        let mut last_id = "";
        let mut calls = Calls::new(script);
        while let Some((call, args)) = calls.next() {
            let after = match call {
                Call::NewPlot => figure(args).map(|(id, figure, after)| {
                    last_id = id;
                    figures.push(figure);
                    after
                }),
                Call::AddFrames => frames(args).map(|(id, frames, after)| {
                    if id == last_id
                        && let Some(figure) = figures[first..].last_mut()
                    {
                        figure["frames"] = frames;
                    }
                    after
                }),
            };
            if figures.len() > MAX_FIGURES {
                figures.pop();
                result.truncated = true;
                break 'scripts;
            }
            match after {
                Some(after) => calls.resume(after),
                None => rejected += 1,
            }
            if rejected == MAX_REJECTED {
                result.truncated = true;
                break 'scripts;
            }
        }
    }
    result.charts = figures
        .into_iter()
        .map(|figure| Output::new(json!({"data":{(PLOTLY_MIME):figure}})))
        .collect();
    result
}

fn figure(args: &str) -> Option<(&str, Value, &str)> {
    let (id, args) = quoted(args)?;
    let (data, args) = literal(comma(args)?)?;
    let (layout, after) = literal(comma(args)?)?;
    if !data.is_array() || !layout.is_object() {
        return None;
    }
    let mut figure = json!({});
    figure["data"] = data;
    figure["layout"] = layout;
    Some((id, figure, after))
}

fn frames(args: &str) -> Option<(&str, Value, &str)> {
    let (id, args) = quoted(args)?;
    let (frames, after) = literal(comma(args)?)?;
    frames.is_array().then_some((id, frames, after))
}

// Element IDs are quoted with either character, depending on the version.
fn quoted(source: &str) -> Option<(&str, &str)> {
    let source = source.trim_start();
    let quote = source.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    source[1..].split_once(quote)
}

fn comma(source: &str) -> Option<&str> {
    source.trim_start().strip_prefix(',')
}

fn literal(source: &str) -> Option<(Value, &str)> {
    let mut values = serde_json::Deserializer::from_str(source).into_iter();
    let value = values.next()?.ok()?;
    Some((value, &source[values.byte_offset()..]))
}

#[derive(Clone, Copy)]
enum Call {
    NewPlot,
    AddFrames,
}

impl Call {
    fn name(self) -> &'static str {
        match self {
            Self::NewPlot => "Plotly.newPlot(",
            Self::AddFrames => "Plotly.addFrames(",
        }
    }
}

/// Finds calls in code, skipping strings, template literals, comments and
/// regular expressions. This is a lexer for locating calls, not a JavaScript
/// parser: code nested in a template literal is skipped with the literal.
struct Calls<'a> {
    source: &'a str,
    at: usize,
    // Start of the latest token, to tell a regular expression from a division.
    token: Option<usize>,
}

impl<'a> Calls<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            at: 0,
            token: None,
        }
    }

    /// Continue after arguments that have been read.
    fn resume(&mut self, rest: &'a str) {
        self.at = self.source.len() - rest.len();
        self.token = Some(self.at - 1);
    }

    /// The next call and the source following its opening parenthesis.
    fn next(&mut self) -> Option<(Call, &'a str)> {
        let bytes = self.source.as_bytes();
        while let Some(&c) = bytes.get(self.at) {
            let start = self.at;
            match (c, bytes.get(start + 1)) {
                (b'/', Some(b'/')) => {
                    self.at = find(bytes, start, |rest| rest[0] == b'\n');
                    continue;
                }
                (b'/', Some(b'*')) => {
                    self.at = find(bytes, start + 2, |rest| rest.starts_with(b"*/")) + 2;
                    continue;
                }
                (b'"' | b'\'' | b'`', _) => self.at = skip_string(bytes, start),
                (b'/', _) if self.expects_value() => self.at = skip_regex(bytes, start),
                _ if is_word(c) => {
                    self.at = find(bytes, start, |rest| !is_word(rest[0]));
                    // A word starts at an ASCII byte or a character boundary.
                    if c == b'P' {
                        for call in [Call::NewPlot, Call::AddFrames] {
                            if let Some(args) = self.source[start..].strip_prefix(call.name()) {
                                self.at = self.source.len() - args.len();
                                self.token = Some(self.at - 1);
                                return Some((call, args));
                            }
                        }
                    }
                }
                _ if c.is_ascii_whitespace() => {
                    self.at += 1;
                    continue;
                }
                _ => self.at += 1,
            }
            self.token = Some(start);
        }
        None
    }

    fn expects_value(&self) -> bool {
        let Some(token) = self.token else {
            return true;
        };
        let bytes = &self.source.as_bytes()[token..self.at];
        if is_word(bytes[0]) {
            let end = find(bytes, 0, |rest| !is_word(rest[0]));
            return matches!(
                &bytes[..end],
                b"return"
                    | b"typeof"
                    | b"case"
                    | b"in"
                    | b"of"
                    | b"delete"
                    | b"void"
                    | b"throw"
                    | b"new"
                    | b"else"
                    | b"do"
            );
        }
        !matches!(bytes[0], b')' | b']' | b'}' | b'"' | b'\'' | b'`' | b'/')
    }
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$') || !c.is_ascii()
}

fn find(bytes: &[u8], from: usize, matches: impl Fn(&[u8]) -> bool) -> usize {
    (from..bytes.len())
        .find(|i| matches(&bytes[*i..]))
        .unwrap_or(bytes.len())
}

// Only template literals span lines. Stop at a line end so that a stray
// quote cannot hide the rest of the script.
fn skip_string(bytes: &[u8], start: usize) -> usize {
    let quote = bytes[start];
    let mut at = start + 1;
    while let Some(&c) = bytes.get(at) {
        match c {
            b'\\' => at += 1,
            b'\n' if quote != b'`' => return at,
            _ if c == quote => return at + 1,
            _ => {}
        }
        at += 1;
    }
    bytes.len()
}

fn skip_regex(bytes: &[u8], start: usize) -> usize {
    let mut class = false;
    let mut at = start + 1;
    while let Some(&c) = bytes.get(at) {
        match c {
            b'\\' => at += 1,
            b'\n' => return at,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return at + 1,
            _ => {}
        }
        at += 1;
    }
    bytes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(html: &str) -> Vec<Value> {
        figures(&json!(html))
            .charts
            .iter()
            .map(|output| output.0["data"][PLOTLY_MIME].clone())
            .collect()
    }

    #[test]
    fn reads_plotly_exports_as_data() {
        // The shape written by plotly.io.to_html, with escaped markup, typed
        // arrays, animation frames and a post script.
        let lines = json!([
            "<div>            <script src=\"https://cdn.plot.ly/plotly-4.4.0.min.js\"></script>\n",
            "<div id=\"a-1\" class=\"plotly-graph-div\"></div>            <script>\n",
            "if (document.getElementById(\"a-1\")) {                    Plotly.newPlot(    \"a-1\",    ",
            r#"[{"x":{"dtype":"i1","bdata":"AAEC"},"y":[1,null,2.50],"type":"scatter"}],   "#,
            r#"{"title":{"text":"\u003c\u002fscript\u003e Plotly.newPlot( 日本語"}},  {"responsive": true}  )"#,
            ".then(function(){\n   Plotly.addFrames('a-1', [{\"data\":[{\"y\":[3,4]}]}]);\n })",
            ".then(function(){ window.notebookWasHere = true })};            </script>        </div>"
        ]);
        let outputs = figures(&lines).charts;
        assert_eq!(outputs.len(), 1);
        assert_eq!(
            outputs[0].0["data"][PLOTLY_MIME],
            json!({
                "data":[{"x":{"dtype":"i1","bdata":"AAEC"},"y":[1,null,serde_json::from_str::<Value>("2.50").unwrap()],"type":"scatter"}],
                "layout":{"title":{"text":"</script> Plotly.newPlot( 日本語"}},
                "frames":[{"data":[{"y":[3,4]}]}]
            })
        );
        assert!(!outputs[0].0.to_string().contains("notebookWasHere"));
    }

    #[test]
    fn keeps_charts_and_their_frames_apart() {
        let figures = read(
            "<script>Plotly.newPlot('a',[],{})</script><script>\
             Plotly.newPlot('b',[{\"y\":[1]}],{}); \
             Plotly.newPlot('c',[{\"y\":[2]}],{}).then(() => Plotly.addFrames('c',[{}]))</script>",
        );
        assert_eq!(
            figures,
            [
                json!({"data":[],"layout":{}}),
                json!({"data":[{"y":[1]}],"layout":{}}),
                json!({"data":[{"y":[2]}],"layout":{},"frames":[{}]}),
            ]
        );
    }

    #[test]
    fn ignores_expressions_text_and_incomplete_calls() {
        for html in [
            r#"<script>Plotly.newPlot("a", window.data, {})</script>"#,
            r#"<script>Plotly.newPlot("a", [{"x":fetch("https://example.invalid")}], {})</script>"#,
            r#"<script>Plotly.newPlot("a", [], layout)</script>"#,
            r#"<script>Plotly.newPlot("a", {}, [])</script>"#,
            r#"<script>Plotly.newPlot(element, [], {})</script>"#,
            r#"<script>Plotly.newPlot("a", [{"x":[1,2</script>"#,
            r#"<script>Plotly.newPlot(</script>"#,
            r#"<pre>Plotly.newPlot("a", [], {})</pre>"#,
        ] {
            assert!(read(html).is_empty(), "{html}");
        }
        let oversized = format!(
            "<script>Plotly.newPlot('a',[],{{}})</script>{}",
            " ".repeat(MAX_HTML_BYTES)
        );
        assert!(read(&oversized).is_empty());
    }

    #[test]
    fn limits_charts_and_reports_the_rest() {
        let html = |count| {
            let call = "Plotly.newPlot('a',[],{});Plotly.addFrames('a',[{}]);";
            json!(format!("<script>{}</script>", call.repeat(count)))
        };
        let exact = figures(&html(MAX_FIGURES));
        assert_eq!((exact.charts.len(), exact.truncated), (MAX_FIGURES, false));
        let many = figures(&html(10_000));
        assert_eq!((many.charts.len(), many.truncated), (MAX_FIGURES, true));
        assert_eq!(many.charts[MAX_FIGURES - 1], many.charts[0]);
        let malformed = figures(&json!(format!(
            "<script>Plotly.newPlot('a',[],{{}});{}</script>",
            "Plotly.newPlot(x);".repeat(MAX_REJECTED)
        )));
        assert_eq!((malformed.charts.len(), malformed.truncated), (1, true));
    }

    #[test]
    fn calls_in_strings_and_comments_are_not_charts() {
        let example = r#"Plotly.newPlot("example", [], {})"#;
        for code in [
            format!("// it's {example}\n"),
            format!("/* {example} */"),
            format!("const s = '{example}';"),
            format!(r"const s = 'it\'s {example}';"),
            format!("const s = `\n{example}`;"),
            format!("const s = /['\"`/]/; // {example}\n"),
            format!("return /'/.test(x) ? '{example}' : 1 / 2;"),
            format!("My{example}"),
        ] {
            assert!(
                read(&format!("<script>{code}</script>")).is_empty(),
                "{code}"
            );
            // Skipping must end where the literal does.
            let html = format!(r#"<script>{code}; Plotly.newPlot("a",[],{{}})</script>"#);
            assert_eq!(read(&html).len(), 1, "{code}");
        }
    }

    #[test]
    fn frames_may_mention_plotly_calls() {
        let frames = json!([{"data":[{"text":["Plotly.newPlot( and Plotly.addFrames("]}]}]);
        let html = format!(
            "<script>Plotly.newPlot('a',[],{{}}).then(function(){{ Plotly.addFrames('a', {frames}); }})</script>"
        );
        assert_eq!(
            read(&html),
            [json!({"data":[],"layout":{},"frames":frames})]
        );
    }
}
