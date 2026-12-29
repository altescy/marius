//! Prepare a notebook output and mount its preview for the lifetime of its row.
use super::{audio, copy_text, document::Document, json, theme, video, web_media, with_copy};
use crate::ui::{image_view, lines};
use marius::notebook::{Display, Output, multiline};
use nsh_core::{
    element::{self, Cursor},
    image::Natural,
    prelude::*,
};
use std::{io::Write, sync::Arc, time::Duration};
use tempfile::TempPath;

fn needs_background_preview(output: &Output) -> bool {
    let data = &output.0["data"];
    output.has_image()
        || output.has_audio_or_video()
        || !data["text/html"].is_null()
        || !data["text/markdown"].is_null()
}

#[test]
fn markdown_without_other_formats_is_parsed_in_the_background() {
    let table = format!(
        "|item|name|cost|value|\n|---|---|---|---|\n{}",
        "|1|book|300|10|\n".repeat(3900)
    );
    let output = Output::new(serde_json::json!({"data":{"text/markdown":table}}));
    assert!(matches!(output.display(), Display::Markdown(_)));
    assert!(needs_background_preview(&output));
}

pub(in crate::ui) fn fallback(output: &Output) -> AnyElement {
    let first_image = signal(0);
    if !needs_background_preview(output) {
        return Preview::new(output, 0).render(output, first_image);
    }
    // Decode media and parse documents off the UI thread, including on retries.
    let source = output.clone();
    let output = output.clone();
    let preview = signal_with(None, SignalEquals::Never);
    effect(move || {
        let start = first_image.get();
        let output = output.clone();
        spawn(async move {
            let content = blocking(move || Preview::new(&output, start))
                .await
                .unwrap_or_else(|_| {
                    Preview::Text("Could not preview the output.".into(), theme::ERROR)
                });
            preview.set(Some(content));
        });
    });
    dynamic(move || match preview.get() {
        Some(content) => content.render(&source, first_image),
        None => view().h(px(48.0)).into_element(),
    })
    .into_element()
}

#[derive(Clone)]
pub(super) enum Preview {
    Image(SharedString, Natural, usize),
    Video(Arc<TempPath>),
    Audio(Arc<TempPath>, Option<Duration>),
    WebMedia(web_media::Format, Arc<[u8]>),
    Document(Document),
    Json,
    Text(SharedString, AdaptiveColor),
}

// Native players need a seekable file. The preview signal owns its lifetime,
// so folding, recycling or replacing the output releases the file.
pub(super) fn stage_media(bytes: &[u8], suffix: &str) -> std::io::Result<Arc<TempPath>> {
    let mut file = tempfile::Builder::new().suffix(suffix).tempfile()?;
    file.write_all(bytes)?;
    Ok(Arc::new(file.into_temp_path()))
}

impl Preview {
    fn new(output: &Output, first_image: usize) -> Self {
        let mut image = None;
        let display = output.display_from_image(first_image, |index, bytes| {
            image = Natural::of(bytes).map(|size| (size, index));
            image.is_some()
        });
        match display {
            Display::Image(src) => {
                let (size, index) = image.expect("accepted image");
                Self::Image(src.into(), size, index)
            }
            Display::Audio(audio) => audio::prepare(audio),
            Display::Video(video) => video::prepare(video),
            Display::Latex(source) => Self::Document(Document::latex(source)),
            Display::Markdown(source) => Self::Document(Document::markdown(source)),
            Display::Html(source) => match Document::html(source) {
                Some(doc) => Self::Document(doc),
                None if output.has_json() => Self::Json,
                None => Self::Text(output.text_preview().into(), theme::TEXT),
            },
            Display::Json => Self::Json,
            Display::Text(text) => Self::Text(text.into(), theme::TEXT),
            Display::Error(text) => Self::Text(text.into(), theme::ERROR),
        }
    }

    fn render(self, output: &Output, first_image: Signal<usize>) -> AnyElement {
        match self {
            Self::Json => json::render(output),
            Self::Video(path) => video::player(&path),
            Self::Audio(path, length) => audio::player(&path, length),
            Self::WebMedia(format, bytes) => web_media::player(format, bytes),
            Self::Image(src, size, index) => {
                let preview = image_view::preview(src.clone(), size.points(1.0), move || {
                    first_image.set(index + 1);
                });
                match size {
                    // These formats are not available on every native clipboard.
                    Natural::Pixels(..)
                        if src.starts_with("data:image/avif;")
                            || src.starts_with("data:image/heic;") =>
                    {
                        with_copy(preview, "Copy image data URL", move || {
                            let src = src.clone();
                            copy_text(move || src.to_string());
                        })
                    }
                    Natural::Pixels(..) => with_copy(preview, "Copy image", move || {
                        let data = match src.strip_prefix("data:image/apng;") {
                            Some(encoded) => format!("data:image/png;{encoded}"),
                            None => src.to_string(),
                        };
                        element::set_clipboard_image(data)
                    }),
                    Natural::Vector(_) => {
                        let output = output.clone();
                        with_copy(preview, "Copy SVG source", move || {
                            let output = output.clone();
                            copy_text(move || {
                                multiline(&output.0["data"]["image/svg+xml"]).unwrap_or_default()
                            });
                        })
                    }
                }
            }
            Self::Document(doc) => doc.render(),
            Self::Text(value, color) => {
                let output = output.clone();
                let content = view()
                    .selectable(true)
                    .cursor(Cursor::Text)
                    .child(lines::render(value.clone(), color, 13.0, 19.0));
                with_copy(content, "Copy full output", move || {
                    let output = output.clone();
                    let value = value.clone();
                    copy_text(move || output.full_text().unwrap_or_else(|| value.to_string()));
                })
            }
        }
        .into_element()
    }
}
