mod audio;
mod json;
mod web_media;

use super::{
    cell,
    icons::Icon,
    session::{Row, Session},
    theme,
    toolbar::{button, control},
};
use marius::notebook::{AudioFormat, Display, Output, VideoFormat, multiline};
use nsh_base::text_view;
use nsh_core::{
    element::{self, ClipboardWrite, Cursor},
    image::Natural,
    prelude::*,
};
use std::{io::Write, sync::Arc, time::Duration};
use tempfile::TempPath;

const PAGE: usize = 24;

pub(super) fn render(session: Session, row: Row) -> impl IntoElement {
    let count = computed(move || row.cell.with(|cell| cell.outputs.len()));
    when(
        move || count.get() > 0,
        move || {
            let page = signal(None::<usize>);
            view()
                .test_id(&format!("output-{}", row.id.0))
                .flex_row()
                .pt(px(4.0))
                .child(
                    view()
                        .w(px(super::cell::GUTTER))
                        .items_center()
                        .child(dynamic(move || {
                            let icon = if row.collapsed.get() {
                                Icon::Right
                            } else {
                                Icon::Chevron
                            };
                            control(
                                &format!("toggle-output-{}", row.id.0),
                                row.output_toggle_label(),
                                move || row.toggle_output(),
                            )
                            .size(px(26.0))
                            .child(icon.draw(15.0, theme::TEXT_SECONDARY))
                        })),
                )
                .child(
                    view().flex_1().min_w(px(0.0)).child(
                        when(
                            move || row.collapsed.get(),
                            move || {
                                view().flex_row().child(button(
                                    "show-output",
                                    move || {
                                        SharedString::from(match count.get() {
                                            1 => "Output hidden".to_string(),
                                            n => format!("{n} outputs hidden"),
                                        })
                                    },
                                    move || row.collapsed.set(false),
                                ))
                            },
                        )
                        .otherwise(move || expanded(session, row, count, page)),
                    ),
                )
        },
    )
}

fn expanded(
    session: Session,
    row: Row,
    count: Memo<usize>,
    page: Signal<Option<usize>>,
) -> impl IntoElement {
    // Follow new results until the reader chooses an earlier page.
    let latest = move || count.get().saturating_sub(1) / PAGE;
    let start = move || page.get().unwrap_or_else(latest).min(latest()) * PAGE;

    view()
        // Release the source editor before it can handle Copy for an output selection.
        .on_touch(move |event: &nsh_core::TouchEvent| {
            if event.phase == nsh_core::TouchPhase::Start
                && let Some(index) = session
                    .rows
                    .with_untracked(|rows| rows.get_index_of(&row.id))
            {
                session.select(index, false);
            }
        })
        .px(px(12.0))
        .py(px(4.0))
        .gap(px(4.0))
        .child(when(
            move || count.get() > PAGE,
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .child(button("earlier-results", "Earlier", move || {
                        page.set(Some((start() / PAGE).saturating_sub(1)))
                    }))
                    .child(
                        text(move || {
                            format!(
                                "{}–{} of {}",
                                start() + 1,
                                (start() + PAGE).min(count.get()),
                                count.get()
                            )
                        })
                        .text_color(theme::TEXT_SECONDARY),
                    )
                    .child(button("later-results", "Later", move || {
                        let next = start() / PAGE + 1;
                        page.set((next < latest()).then_some(next));
                    }))
                    .child(button("latest-results", "Latest", move || page.set(None)))
            },
        ))
        .child(each(
            move || {
                row.cell.with(|cell| {
                    cell.outputs
                        .iter()
                        .enumerate()
                        .skip(start())
                        .take(PAGE)
                        .map(|(index, out)| (index, out.clone()))
                        .collect::<Vec<_>>()
                })
            },
            // Immutable records retain their views across appends. Updating a
            // shared stream creates a new allocation for just that record.
            |(index, out)| (*index, std::sync::Arc::as_ptr(&out.0) as usize),
            move |item, _| {
                let (index, output) = item.get_untracked();
                render_output(session, row, index, &output)
            },
        ))
}

fn render_output(session: Session, row: Row, index: usize, output: &Output) -> AnyElement {
    let data = &output.0["data"];
    if let Some(id) = data["application/vnd.jupyter.widget-view+json"]["model_id"].as_str() {
        return super::widgets::render(session, id.to_owned(), output.clone());
    }
    if !data[super::plot::MIME]["data"].is_array() {
        return if output.has_table() {
            super::table::inline(row, index, output.clone()).into_element()
        } else {
            fallback(output)
        };
    }
    let plot = output.clone();
    let mut content = view().gap(px(4.0)).child(view().flex_row().child(button(
        "view-plot",
        "Open interactive Plotly chart ↗",
        move || super::plot::open(plot.clone()),
    )));
    if !data["text/plain"].is_null()
        || !data["text/latex"].is_null()
        || !data["text/markdown"].is_null()
        || output.has_json()
        || output.has_audio_or_video()
        || output.has_image()
    {
        content = content.child(fallback(output));
    }
    content.into_element()
}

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

pub(super) fn fallback(output: &Output) -> AnyElement {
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

pub(super) fn with_copy(
    content: impl IntoElement,
    label: &'static str,
    copy: impl Fn() + 'static,
) -> View {
    // Keep the button in the right margin so it never covers selectable text.
    view()
        .group()
        .mr(px(-28.0))
        .pr(px(28.0))
        .child(content)
        .child(
            control("copy-output", label, copy)
                .absolute()
                .right(px(0.0))
                .top(px(0.0))
                .size(px(21.0))
                .opacity(0.0)
                .group_hover(|s| s.opacity(1.0))
                .child(Icon::Copy.draw(15.0, theme::TEXT_SECONDARY)),
        )
}

pub(super) fn copy_text(prepare: impl FnOnce() -> String + Send + 'static) {
    spawn(async move {
        if let Ok(text) = blocking(prepare).await
            && element::set_clipboard_text(text).await != ClipboardWrite::Failed
        {
            return;
        }
        super::files::message("Could not copy the output to the clipboard.");
    });
}

#[derive(Clone)]
enum Preview {
    Image(SharedString, Natural, usize),
    Video(Arc<TempPath>),
    Audio(Arc<TempPath>, Option<Duration>),
    WebMedia(web_media::Format, Arc<[u8]>),
    Document(text_view::Document, SharedString, &'static str),
    Json,
    Text(SharedString, AdaptiveColor),
}

// Native players need a seekable file. The preview signal owns its lifetime,
// so folding, recycling or replacing the output releases the file.
fn stage_media(bytes: &[u8], suffix: &str) -> std::io::Result<TempPath> {
    let mut file = tempfile::Builder::new().suffix(suffix).tempfile()?;
    file.write_all(bytes)?;
    Ok(file.into_temp_path())
}

fn player(path: &std::path::Path) -> View {
    let failed = signal(false);
    let ratio = signal(16.0_f32 / 9.0);
    let url = url::Url::from_file_path(path).expect("absolute temporary file path");
    view()
        .self_center()
        .w_full()
        .max_w(move || px(800.0_f32.min(600.0 * ratio.get())))
        .child(
            when(
                move || failed.get(),
                || {
                    text("Could not play this video. Check the file and installed codecs.")
                        .text_color(theme::ERROR)
                },
            )
            .otherwise(move || {
                video(url.to_string())
                    .test_id("output-video")
                    .label("Video output")
                    .controls(true)
                    .paused(true)
                    .w_full()
                    .aspect_ratio(move || ratio.get())
                    .on_load(move |info: &VideoInfo| {
                        let size = info.size;
                        if size.width.0 > 0 && size.height.0 > 0 {
                            ratio.set((size.width.0 as f32 / size.height.0 as f32).clamp(0.5, 3.0));
                        }
                    })
                    .on_error(move |_: &str| failed.set(true))
            }),
        )
}

fn formula_body(source: &str) -> &str {
    let source = source.trim();
    for (open, close) in [("$$", "$$"), ("$", "$"), (r"\[", r"\]"), (r"\(", r"\)")] {
        if let Some(body) = source
            .strip_prefix(open)
            .and_then(|s| s.strip_suffix(close))
        {
            return body.trim();
        }
    }
    source
}

impl Preview {
    fn video(bytes: &[u8], suffix: &str) -> Self {
        match stage_media(bytes, suffix) {
            Ok(path) => Self::Video(Arc::new(path)),
            Err(_) => Self::Text(
                "Could not prepare the video for playback.".into(),
                theme::ERROR,
            ),
        }
    }

    fn audio(bytes: &[u8], suffix: &str, duration: Option<Duration>) -> Self {
        match stage_media(bytes, suffix) {
            Ok(path) => Self::Audio(Arc::new(path), duration),
            Err(_) => Self::Text(
                "Could not prepare the audio for playback.".into(),
                theme::ERROR,
            ),
        }
    }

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
            Display::Audio(audio) => {
                let suffix = match audio.format {
                    AudioFormat::Ogg => {
                        return Self::WebMedia(web_media::Format::Ogg, audio.bytes.into());
                    }
                    AudioFormat::WebM => {
                        return Self::WebMedia(web_media::Format::WebMAudio, audio.bytes.into());
                    }
                    AudioFormat::M4a => ".m4a",
                    AudioFormat::Aac => ".aac",
                    AudioFormat::Wav => ".wav",
                    AudioFormat::Aiff => ".aiff",
                    AudioFormat::Aifc => ".aifc",
                    AudioFormat::Au => ".au",
                    AudioFormat::Caf => ".caf",
                    AudioFormat::Mp3 => ".mp3",
                    AudioFormat::Flac => ".flac",
                };
                let bytes = audio.bytes;
                #[cfg(target_os = "macos")]
                let bytes = if audio.format == AudioFormat::Flac {
                    audio::pad_short_flac(bytes)
                } else {
                    bytes
                };
                Self::audio(&bytes, suffix, audio.duration)
            }
            Display::Video(video) => match video.format {
                VideoFormat::WebM => Self::WebMedia(web_media::Format::WebM, video.bytes.into()),
                VideoFormat::Mp4 => Self::video(&video.bytes, ".mp4"),
                VideoFormat::QuickTime => Self::video(&video.bytes, ".mov"),
            },
            Display::Latex(source) => {
                let formula = text_view::Block::Math {
                    tex: formula_body(&source).to_owned(),
                };
                Self::Document(
                    text_view::Document::new(vec![formula]),
                    source.into(),
                    "Copy LaTeX",
                )
            }
            Display::Markdown(source) => Self::Document(
                cell::parse_markdown(&source),
                source.into(),
                "Copy Markdown",
            ),
            Display::Html(source) => {
                // Read static content only. Never pass notebook HTML to a WebView.
                let doc = cell::document_parser().html(&source);
                if doc.blocks.is_empty() {
                    if output.has_json() {
                        return Self::Json;
                    }
                    return Self::Text(output.text_preview().into(), theme::TEXT);
                }
                Self::Document(doc, source.into(), "Copy HTML")
            }
            Display::Json => Self::Json,
            Display::Text(text) => Self::Text(text.into(), theme::TEXT),
            Display::Error(text) => Self::Text(text.into(), theme::ERROR),
        }
    }

    fn render(self, output: &Output, first_image: Signal<usize>) -> AnyElement {
        match self {
            Self::Json => json::render(output),
            Self::Video(path) => player(&path),
            Self::Audio(path, length) => audio::player(&path, length),
            Self::WebMedia(format, bytes) => web_media::player(format, bytes),
            Self::Image(src, size, index) => {
                let preview =
                    super::image_view::preview(src.clone(), size.points(1.0), move || {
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
            Self::Document(doc, source, label) => {
                with_copy(cell::document_view(doc), label, move || {
                    let source = source.clone();
                    copy_text(move || source.to_string());
                })
            }
            Self::Text(value, color) => {
                let output = output.clone();
                let content = view()
                    .selectable(true)
                    .cursor(Cursor::Text)
                    .child(super::lines::render(value.clone(), color, 13.0, 19.0));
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
