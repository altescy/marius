//! On-demand playback for media that some native players cannot open.
use super::button;
use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::prelude::*;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(super) enum Format {
    WebM,
    WebMAudio,
    Ogg,
}

const HEAD: &str = r#"<!doctype html>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; media-src blob:; base-uri 'none'; form-action 'none'">
<style>body{margin:0;font:14px system-ui;display:grid;place-items:center;height:100vh;color-scheme:light dark}
audio{width:100%}video{background:black;position:absolute;inset:0;width:100%;height:100%;object-fit:contain}</style>"#;

impl Format {
    fn page(self) -> String {
        let player = match self {
            Self::WebM => {
                r#"<video controls playsinline data-mime="video/webm" aria-label="WebM video"></video>"#
            }
            Self::WebMAudio => {
                r#"<audio controls data-mime="audio/webm" aria-label="WebM audio"></audio>"#
            }
            Self::Ogg => r#"<audio controls data-mime="audio/ogg" aria-label="Ogg audio"></audio>"#,
        };
        format!("{HEAD}{player}")
    }
}

// A seekable blob stays inside this page. Only re-encoded bytes enter the
// bundled script, never user-supplied HTML, URLs or playback attributes.
fn script(bytes: &[u8]) -> String {
    let mut js = String::from("(() => { const data = atob('");
    STANDARD.encode_string(bytes, &mut js);
    js.push_str(r#"');
    const bytes = new Uint8Array(data.length);
    for (let i = 0; i < data.length; ++i) bytes[i] = data.charCodeAt(i);
    const media = document.querySelector('video, audio');
    media.onerror = () => {
        document.body.textContent = 'Could not play this media. Check the file and installed codecs.';
        window.nsh?.postMessage('media-error');
    };
    media.src = URL.createObjectURL(new Blob([bytes], {type:media.dataset.mime}));
})();"#);
    js
}

pub(super) fn player(
    format: Format,
    bytes: Arc<[u8]>,
    retry: impl Fn(&'static str) + Copy + 'static,
) -> View {
    let open = signal(false);
    let (id, label) = match format {
        Format::WebM => ("show-webm", "Show WebM player"),
        Format::WebMAudio => ("show-webm-audio", "Show WebM audio player"),
        Format::Ogg => ("show-ogg", "Show Ogg player"),
    };
    view().w_full().child(
        when(
            move || open.get(),
            move || load(format, bytes.clone(), retry),
        )
        .otherwise(move || {
            view()
                .flex_row()
                .child(button(id, label, move || open.set(true)))
        }),
    )
}

fn load(format: Format, bytes: Arc<[u8]>, retry: impl Fn(&'static str) + Copy + 'static) -> View {
    let ready = signal(false);
    let js = stored(None);
    spawn(async move {
        let Ok(script) = blocking(move || script(&bytes)).await else {
            return retry("Could not prepare the media for playback.");
        };
        js.replace(Some(script));
        ready.set(true);
    });
    let container = match format {
        Format::WebM => view().self_center().max_w(px(800.0)),
        Format::WebMAudio | Format::Ogg => view().max_w(px(480.0)),
    };
    container.w_full().child(dynamic(move || {
        if !ready.get() {
            return text("Preparing media…").into_element();
        }
        // Move the potentially large script into the WebView only once.
        if let Some(script) = js.replace(None) {
            let player = web_view_html(format.page(), None)
                .allow_navigation([] as [&str; 0])
                .incognito(true)
                .scrollable(false)
                .injected_java_script(script)
                .on_error(move |_: &str| {
                    retry("Could not open the media player. Check your system WebView.")
                })
                .on_message(move |message: &str| {
                    if message == "media-error" {
                        retry("Could not play this media. Check the file and installed codecs.");
                    }
                })
                .w_full();
            return match format {
                Format::WebM => player.test_id("output-webm").aspect_ratio(16.0 / 9.0),
                Format::WebMAudio => player.test_id("output-webm-audio").h(px(60.0)),
                Format::Ogg => player.test_id("output-ogg").h(px(60.0)),
            }
            .into_element();
        }
        view().into_element()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_only_receives_encoded_media() {
        let payload = b"');window.notebookWasHere=true;//";
        let js = script(payload);
        assert!(!js.contains("notebookWasHere"));
        assert!(js.contains(&STANDARD.encode(payload)));
        assert!(
            Format::WebMAudio
                .page()
                .contains(r#"<audio controls data-mime="audio/webm""#)
        );
        for format in [Format::WebM, Format::WebMAudio, Format::Ogg] {
            let page = format.page();
            assert!(page.contains("default-src 'none'"));
            assert!(page.contains("media-src blob:"));
            assert!(!page.contains("autoplay"));
        }
    }
}
