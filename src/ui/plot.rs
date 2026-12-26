use super::files::message;
use base64::{Engine, engine::general_purpose::STANDARD};
use marius::notebook::Output;
use nsh_core::{
    element::{desktop, web_view_html},
    prelude::*,
};

pub(super) const MIME: &str = "application/vnd.plotly.v1+json";

const PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data: blob:; base-uri 'none'; form-action 'none'">
<style>body{margin:0;font:14px system-ui}#chart{width:100vw;height:100vh}</style>
<div id="chart">Loading Plotly…</div>"#;

fn script(output: &Output) -> Option<String> {
    let figure = &output.0["data"][MIME];
    figure["data"].as_array()?;
    let bytes = serde_json::to_vec(figure).ok()?;
    let encoded = STANDARD.encode(bytes);
    // Inject only the bundled Plotly library. No page scripts or notebook HTML are allowed.
    let sources = plotly::Plot::offline_js_sources();
    let library = sources
        .strip_prefix("<script type=\"text/javascript\">")?
        .split_once("</script>")?
        .0;
    Some(format!(
        r#"{library}
;(() => {{
    const chart = document.getElementById('chart');
    chart.textContent = '';
    const figure = JSON.parse(new TextDecoder().decode(Uint8Array.from(atob('{encoded}'), c => c.charCodeAt(0))));
    const layout = {{...figure.layout, autosize:true, width:undefined, height:undefined}};
    const config = {{responsive:true, displaylogo:false, showLink:false}};
    document.addEventListener('click', e => {{ if (e.target.closest('a')) e.preventDefault(); }}, true);
    Plotly.newPlot(chart, figure.data, layout, config)
        .then(() => figure.frames?.length && Plotly.addFrames(chart, figure.frames))
        .catch(e => chart.textContent = String(e));
}})();"#
    ))
}

pub(super) fn open(output: Output) {
    spawn(async move {
        let Ok(Some(script)) = blocking(move || script(&output)).await else {
            return message("This Plotly figure is missing its data or renderer.");
        };
        desktop::open_window(
            desktop::window()
                .title("Plotly · Marius")
                .default_size(Size::new(px(900.0), px(600.0)))
                .content(move || {
                    on_key("mod+w", |_| desktop::current_window().close());
                    web_view_html(PAGE.to_owned(), None)
                        .allow_navigation([] as [&str; 0])
                        .java_script_enabled(true)
                        .injected_java_script(script.clone())
                        .flex_1()
                        .w_full()
                }),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn figure_is_data_only() {
        let attack = "</script><script>window.notebookWasHere=true</script>";
        let output =
            Output::new(json!({"data":{(MIME):{"data":[{"x":[attack]}]},"text/html":attack}}));
        let js = script(&output).unwrap();
        assert!(js.contains("Plotly.newPlot(chart"));
        assert!(!js.contains("notebookWasHere"));
        assert!(PAGE.contains("default-src 'none'"));
    }
}
