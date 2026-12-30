use super::files::message;
use base64::{engine::general_purpose::STANDARD, write::EncoderStringWriter};
use marius::notebook::{Output, PLOTLY_MIME as MIME};
use nsh_core::{
    element::{desktop, web_view_html},
    prelude::*,
};

const PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data: blob:; base-uri 'none'; form-action 'none'">
<style>body{margin:0;font:14px system-ui}#chart{width:100vw;height:100vh}</style>
<div id="chart">Loading Plotly…</div>"#;

fn script(output: &Output) -> Option<String> {
    let figure = &output.0["data"][MIME];
    let mut js = include_str!(concat!(env!("OUT_DIR"), "/plotly.min.js")).to_owned();
    js.push_str(
        r#"
;(() => {
    const chart = document.getElementById('chart');
    chart.textContent = '';
    function decode(data) {
        if (Uint8Array.fromBase64) return Uint8Array.fromBase64(data);
        const raw = atob(data);
        const bytes = new Uint8Array(raw.length);
        for (let i = 0; i < raw.length; ++i) bytes[i] = raw.charCodeAt(i);
        return bytes;
    }
    const figure = JSON.parse(new TextDecoder().decode(decode('"#,
    );
    let encoder = EncoderStringWriter::from_consumer(js, &STANDARD);
    let mut writer = std::io::BufWriter::new(encoder);
    serde_json::to_writer(&mut writer, figure).ok()?;
    let mut js = writer.into_inner().ok()?.into_inner();
    js.push_str(r#"')));
    const layout = {...figure.layout, autosize:true, width:undefined, height:undefined};
    const config = {responsive:true, displaylogo:false, showLink:false};
    document.addEventListener('click', e => { if (e.target.closest('a')) e.preventDefault(); }, true);
    Plotly.newPlot(chart, figure.data, layout, config)
        .then(() => figure.frames?.length && Plotly.addFrames(chart, figure.frames))
        .catch(e => chart.textContent = String(e));
})();"#
    );
    Some(js)
}

pub(super) fn open(output: Output) {
    if !output.0["data"][MIME]["data"].is_array() {
        return message("This Plotly figure is missing its data.");
    }
    desktop::open_window(
        desktop::window()
            .title("Plotly · Marius")
            .default_size(Size::new(px(900.0), px(600.0)))
            .content(move || {
                on_key("mod+w", |_| desktop::current_window().close());
                let page = element_ref();
                let output = output.clone();
                web_view_html(PAGE.to_owned(), None)
                    .element_ref(&page)
                    .allow_navigation([] as [&str; 0])
                    .incognito(true)
                    .java_script_enabled(true)
                    // Evaluate once the page is ready so the WebView configuration
                    // doesn't retain a multi-megabyte script for future navigations.
                    .on_load(move |_: &WebNavigation| {
                        let output = output.clone();
                        spawn(async move {
                            let Ok(Some(script)) = blocking(move || script(&output)).await else {
                                return page.inject_java_script(
                                    "document.getElementById('chart').textContent = 'Unable to prepare Plotly data.';".to_owned(),
                                );
                            };
                            page.inject_java_script(script);
                        });
                    })
                    .flex_1()
                    .w_full()
            }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn figure_is_data_only() {
        use base64::Engine;

        let attack = "</script><script>window.notebookWasHere=true</script>";
        let output =
            Output::new(json!({"data":{(MIME):{"data":[{"x":[attack]}]},"text/html":attack}}));
        let js = script(&output).unwrap();
        assert!(js.contains("Plotly.newPlot(chart"));
        assert!(!js.contains("notebookWasHere"));
        let (_, payload) = js.rsplit_once("new TextDecoder().decode(decode('").unwrap();
        let (encoded, _) = payload.split_once('\'').unwrap();
        let bytes = STANDARD.decode(encoded).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            output.0["data"][MIME]
        );
        assert!(PAGE.contains("default-src 'none'"));
    }
}
