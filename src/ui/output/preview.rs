//! Prepare a notebook output and mount its preview for the lifetime of its row.
use super::{audio, copy_text, document::Document, json, theme, video, web_media, with_copy};
use crate::ui::{image_view, lines};
use marius::notebook::{Display, DisplayCandidates, Output, multiline};
use nsh_core::{
    element::{self, Cursor},
    image::Natural,
    prelude::*,
};
use std::{io::Write, sync::Arc, time::Duration};
use tempfile::TempPath;

#[test]
fn markdown_without_other_formats_is_parsed_in_the_background() {
    let table = format!(
        "|item|name|cost|value|\n|---|---|---|---|\n{}",
        "|1|book|300|10|\n".repeat(3900)
    );
    let output = Output::new(serde_json::json!({"data":{"text/markdown":table}}));
    assert!(matches!(output.display(), Display::Markdown(_)));
    assert!(output.display_candidates().requires_preparation());
}

pub(super) fn render(mut candidates: DisplayCandidates) -> AnyElement {
    let output = candidates.output().clone();
    if !candidates.requires_preparation() {
        return Preview::prepare(&mut candidates, None).render(&output, |_| {});
    }

    // The worker owns the iterator while preparing a candidate. Return it to
    // this row before mounting the view so even immediate failures can resume.
    let remaining = stored(Some(candidates));
    let preview = signal_with(None, SignalEquals::Never);
    let retry = signal_with(None, SignalEquals::Never);
    effect(move || {
        let error = retry.get();
        let Some(mut candidates) = remaining.replace(None) else {
            return;
        };
        spawn(async move {
            let result = blocking(move || {
                let content = Preview::prepare(&mut candidates, error);
                (content, candidates)
            })
            .await;
            let content = match result {
                Ok((content, candidates)) => {
                    remaining.replace(Some(candidates));
                    content
                }
                Err(_) => Preview::Text("Could not preview the output.".into(), theme::ERROR),
            };
            preview.set(Some(content));
        });
    });
    dynamic(move || match preview.get() {
        Some(content) => {
            // A player can emit several failure events for the same source.
            let failed = stored(false);
            content.render(&output, move |message| {
                if !failed.replace(true) {
                    retry.set(Some(message));
                }
            })
        }
        None => view().h(px(48.0)).into_element(),
    })
    .into_element()
}

#[derive(Clone)]
pub(super) enum Preview {
    Image(SharedString, Natural),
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
    fn prepare(candidates: &mut DisplayCandidates, mut error: Option<&'static str>) -> Self {
        let mut size = None;
        while let Some(display) = candidates.next_with_image_check(|bytes| {
            size = Natural::of(bytes);
            size.is_some()
        }) {
            let result = match display {
                Display::Image(src) => {
                    return Self::Image(src.into(), size.expect("accepted image"));
                }
                Display::Audio(audio) => audio::prepare(audio),
                Display::Video(video) => video::prepare(video),
                Display::Latex(source) => return Self::Document(Document::latex(source)),
                Display::Markdown(source) => return Self::Document(Document::markdown(source)),
                Display::Html(source) => match Document::html(&source, candidates.output()) {
                    Some(doc) => return Self::Document(doc),
                    None => continue,
                },
                Display::Json => return Self::Json,
                Display::Text(text) => return Self::Text(text.into(), theme::TEXT),
                Display::Error(text) => return Self::Text(text.into(), theme::ERROR),
            };
            match result {
                Ok(preview) => return preview,
                Err(message) => error = Some(message),
            }
        }
        match error {
            Some(message) => Self::Text(message.into(), theme::ERROR),
            None => Self::Text(candidates.output().text_preview().into(), theme::TEXT),
        }
    }

    fn render(self, output: &Output, retry: impl Fn(&'static str) + Copy + 'static) -> AnyElement {
        match self {
            Self::Json => json::render(output),
            Self::Video(path) => video::player(&path, retry),
            Self::Audio(path, length) => audio::player(&path, length, retry),
            Self::WebMedia(format, bytes) => web_media::player(format, bytes, retry),
            Self::Image(src, size) => {
                let preview = image_view::preview(src.clone(), size.points(1.0), move || {
                    retry("Could not decode this image. Check the file and installed codecs.");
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
