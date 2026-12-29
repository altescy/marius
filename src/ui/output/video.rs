//! Video output with native controls or an on-demand WebM player.
use super::{
    preview::{Preview, stage_media},
    theme, web_media,
};
use marius::notebook::{Video, VideoFormat};
use nsh_core::prelude::*;

pub(super) fn prepare(video: Video) -> Preview {
    let suffix = match video.format {
        VideoFormat::WebM => return Preview::WebMedia(web_media::Format::WebM, video.bytes.into()),
        VideoFormat::Mp4 => ".mp4",
        VideoFormat::QuickTime => ".mov",
    };
    match stage_media(&video.bytes, suffix) {
        Ok(path) => Preview::Video(path),
        Err(_) => Preview::Text(
            "Could not prepare the video for playback.".into(),
            theme::ERROR,
        ),
    }
}

pub(super) fn player(path: &std::path::Path) -> View {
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
