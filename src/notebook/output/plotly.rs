//! Read figures from the HTML that plotly.py writes, without running any of it.
use super::{Output, PLOTLY_MIME, bounded_multiline};
use serde_json::{Value, json};

// A standalone export embeds plotly.js (about 5 MB) beside the figure.
const MAX_HTML_BYTES: usize = 32 * 1024 * 1024;
// Each rejected call can scan the rest of its script. Bound malformed input.
const MAX_REJECTED: usize = 64;
const NEW_PLOT: &str = "Plotly.newPlot(";
const ADD_FRAMES: &str = "Plotly.addFrames(";

/// Extract each `Plotly.newPlot(id, data, layout, …)` call whose arguments are
/// JSON literals. Calls built from any other expression are ignored.
pub(super) fn figures(html: &Value) -> Vec<Output> {
    // Avoid joining the lines of unrelated results.
    let mentions_plot = match html {
        Value::String(s) => s.contains(NEW_PLOT),
        Value::Array(lines) => lines
            .iter()
            .filter_map(Value::as_str)
            .any(|line| line.contains(NEW_PLOT)),
        _ => false,
    };
    if !mentions_plot {
        return Vec::new();
    }
    let Some(html) = bounded_multiline(html, MAX_HTML_BYTES) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    let mut rejected = 0;
    let mut rest = html.as_str();
    while let Some((_, script)) = rest.split_once("<script") {
        let (script, after) = script.split_once("</script").unwrap_or((script, ""));
        rest = after;
        let mut calls = script;
        while let Some((_, args)) = calls.split_once(NEW_PLOT) {
            calls = args;
            if let Some((figure, after)) = figure(args) {
                result.push(Output::new(json!({"data":{(PLOTLY_MIME):figure}})));
                calls = after;
            } else {
                rejected += 1;
                if rejected == MAX_REJECTED {
                    return result;
                }
            }
        }
    }
    result
}

fn figure(args: &str) -> Option<(Value, &str)> {
    let (id, args) = quoted(args)?;
    let (data, args) = literal(comma(args)?)?;
    let (layout, after) = literal(comma(args)?)?;
    if !data.is_array() || !layout.is_object() {
        return None;
    }
    let mut figure = json!({});
    figure["data"] = data;
    figure["layout"] = layout;
    // Animation frames follow in a separate call for the same chart, before
    // any other chart in the script.
    let own = after.split(NEW_PLOT).next().unwrap_or(after);
    if let Some((_, args)) = own.split_once(ADD_FRAMES)
        && let Some((target, args)) = quoted(args)
        && target == id
        && let Some((frames, _)) = comma(args).and_then(literal)
        && frames.is_array()
    {
        figure["frames"] = frames;
    }
    Some((figure, after))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn read(html: &str) -> Vec<Value> {
        figures(&json!(html))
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
        let outputs = figures(&lines);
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
}
