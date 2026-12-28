//! Native playback controls for embedded audio.
use super::{Icon, control, theme};
use nsh_base::{SliderValue, slider};
use nsh_core::{audio::AudioEvent, prelude::*};
use std::{future::poll_fn, path::Path, time::Duration};

// The system player can count the final partial block as a whole block.
// STREAMINFO packs the 20-bit sample rate and 36-bit total sample count
// around the channel and bit-depth fields. Zero means the count is unknown.
pub(super) fn flac_duration(bytes: &[u8]) -> Option<Duration> {
    let info = u64::from_be_bytes(bytes.get(18..26)?.try_into().ok()?);
    let rate = info >> 44;
    let samples = info & ((1 << 36) - 1);
    (rate != 0 && samples != 0).then(|| Duration::from_secs_f64(samples as f64 / rate as f64))
}

// AVFoundation rejects files shorter than 128 bytes. Insert a PADDING
// block after the validated STREAMINFO in the playback copy only.
#[cfg(target_os = "macos")]
pub(super) fn pad_short_flac(mut bytes: Vec<u8>) -> Vec<u8> {
    const STREAMINFO_END: usize = 4 + 4 + 34;
    if bytes.len() < 128 {
        let last = bytes[4] & 0x80;
        bytes[4] = 0;
        let mut padding = vec![0; (128 - bytes.len()).max(4)];
        padding[0] = last | 1;
        padding[3] = (padding.len() - 4) as u8;
        bytes.splice(STREAMINFO_END..STREAMINFO_END, padding);
    }
    bytes
}

fn playback_time(position: Duration, length: Duration) -> String {
    if !length.is_zero() && length < Duration::from_secs(1) {
        return format!("{} / {} ms", position.as_millis(), length.as_millis());
    }
    let stamp = |s: u64| format!("{}:{:02}", s / 60, s % 60);
    format!(
        "{} / {}",
        stamp(position.as_secs()),
        stamp(length.as_secs())
    )
}

#[test]
fn subsecond_audio_uses_milliseconds() {
    let position = Duration::from_millis(40);
    assert_eq!(
        playback_time(position, Duration::from_millis(80)),
        "40 / 80 ms"
    );
    assert_eq!(
        playback_time(position, Duration::from_secs(1)),
        "0:00 / 0:01"
    );
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn short_flac_padding_moves_the_last_block_flag_and_preserves_the_payload() {
    for last in [0, 0x80] {
        let mut bytes = b"fLaC\0\0\0\x22".to_vec();
        bytes[4] = last;
        bytes.resize(42, 0);
        if last == 0 {
            bytes.extend_from_slice(b"\x81\0\0\0");
        }
        bytes.extend_from_slice(b"\xff\xf8\xa5\x08\x00\xaa\x00\x00\x00\x47\x77");
        let padded = pad_short_flac(bytes.clone());
        assert_eq!(padded.len(), 128);
        assert_eq!(padded[4], 0);
        assert_eq!(padded[42], last | 1);
        assert_eq!(&padded[46 + padded[45] as usize..], &bytes[42..]);
        assert_eq!(pad_short_flac(padded.clone()), padded);
    }
}

pub(super) fn player(path: &Path, known_length: Option<Duration>) -> View {
    let url = url::Url::from_file_path(path).expect("absolute temporary file path");
    let audio = stored(audio_player(url.as_str(), Default::default()));
    let playing = signal(false);
    let failed = signal(false);
    let position = signal(Duration::ZERO);
    let length = signal(known_length.unwrap_or_default());
    audio.with(|player| player.preload());
    spawn(async move {
        // Borrow only while polling so pointer actions can use the same player.
        while let Some(event) = poll_fn(|cx| audio.with(|player| player.poll_next(cx))).await {
            match event {
                AudioEvent::Load {
                    duration: Some(total),
                } => length.set(known_length.unwrap_or(total)),
                AudioEvent::Playing => playing.set(true),
                AudioEvent::Paused => playing.set(false),
                AudioEvent::Progress {
                    position: current,
                    duration,
                } => {
                    position.set(known_length.map_or(current, |total| current.min(total)));
                    if let Some(total) = known_length.or(duration) {
                        length.set(total);
                    }
                }
                AudioEvent::Ended => {
                    playing.set(false);
                    position.set(length.get_untracked());
                }
                AudioEvent::Failed { .. } => {
                    failed.set(true);
                    break;
                }
                _ => {}
            }
        }
    });

    view()
        .test_id("output-audio")
        .w_full()
        .max_w(px(480.0))
        .child(
            when(
                move || failed.get(),
                || {
                    text("Could not play this audio. Check the file and installed codecs.")
                        .text_color(theme::ERROR)
                },
            )
            .otherwise(move || controls(audio, playing, position, length)),
        )
}

fn controls(
    audio: Stored<AudioPlayer>,
    playing: Signal<bool>,
    position: Signal<Duration>,
    length: Signal<Duration>,
) -> View {
    let toggle = dynamic(move || {
        let (id, label, icon) = if playing.get() {
            ("pause-audio", "Pause audio", Icon::Pause)
        } else {
            ("play-audio", "Play audio", Icon::Play)
        };
        control(id, label, move || {
            audio.with(|player| {
                if playing.get_untracked() {
                    player.pause();
                } else {
                    let total = length.get_untracked();
                    if !total.is_zero() && position.get_untracked() >= total {
                        player.seek(Duration::ZERO);
                    }
                    player.play();
                }
            })
        })
        .child(icon.draw(16.0, theme::ACCENT))
    });
    let timeline = slider()
        .test_id("audio-seek")
        .accessibility_label("Playback position")
        .track_style(|s| s.w_full().h(px(30.0)).justify_center())
        .indicator_style(|s| s.h(px(4.0)).rounded(px(2.0)).bg(theme::BORDER))
        .range_style(|s| s.bg(theme::ACCENT).rounded(px(2.0)))
        .thumb_style(|s| s.size(px(12.0)).rounded(px(6.0)).bg(theme::ACCENT))
        .min(0.0)
        .max(move || length.get().as_secs_f64().max(0.001))
        .disabled(move || length.get().is_zero())
        .step(move || {
            if length.get().as_secs() == 0 {
                0.001
            } else {
                0.01
            }
        })
        .value(move || SliderValue::Single(position.get().as_secs_f64()))
        .on_change(move |value: &SliderValue| {
            if let SliderValue::Single(seconds) = *value {
                audio.with(|player| player.seek(Duration::from_secs_f64(seconds)));
            }
        })
        .flex_1();
    view()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .rounded(px(10.0))
        .bg(theme::SURFACE_SUBTLE)
        .p(px(4.0))
        .pr(px(12.0))
        .child(toggle)
        .child(timeline)
        .child(
            text(move || playback_time(position.get(), length.get()))
                .font_family("monospace")
                .text_color(theme::TEXT_SECONDARY)
                .text_size(px(12.0)),
        )
}
