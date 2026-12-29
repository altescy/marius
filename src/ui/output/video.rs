//! Video output with native controls or an on-demand WebM player.
use super::{
    preview::{Preview, stage_media},
    web_media,
};
use marius::notebook::{Video, VideoFormat};
use nsh_core::prelude::*;

pub(super) fn prepare(video: Video) -> Result<Preview, &'static str> {
    let suffix = match video.format {
        VideoFormat::WebM => {
            return Ok(Preview::WebMedia(
                web_media::Format::WebM,
                video.bytes.into(),
            ));
        }
        VideoFormat::Mp4 => ".mp4",
        VideoFormat::QuickTime => ".mov",
    };
    stage_media(&video.bytes, suffix)
        .map(Preview::Video)
        .map_err(|_| "Could not prepare the video for playback.")
}

pub(super) fn player(path: &std::path::Path, retry: impl Fn(&'static str) + 'static) -> View {
    let ratio = signal(16.0_f32 / 9.0);
    let url = url::Url::from_file_path(path).expect("absolute temporary file path");
    view()
        .self_center()
        .w_full()
        .max_w(move || px(800.0_f32.min(600.0 * ratio.get())))
        .child(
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
                .on_error(move |_: &str| {
                    retry("Could not play this video. Check the file and installed codecs.")
                }),
        )
}
