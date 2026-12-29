use super::{Audio, AudioFormat};
use std::time::Duration;

pub(super) fn has_mp4_header(bytes: &[u8]) -> bool {
    let Some((size, rest)) = bytes.split_first_chunk() else {
        return false;
    };
    rest.starts_with(b"ftyp") && (16..bytes.len()).contains(&(u32::from_be_bytes(*size) as usize))
}

// Iterate one level of ISO media boxes. A size of zero extends to the end
// of the container, and one introduces a 64-bit size.
pub(super) fn mp4_boxes(mut bytes: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let kind = bytes.get(4..8)?;
        let (size, header) = match u32::from_be_bytes(*bytes.first_chunk()?) {
            0 => (bytes.len(), 8),
            1 => {
                let size = u64::from_be_bytes(*bytes[8..].first_chunk()?);
                (usize::try_from(size).ok()?, 16)
            }
            size => (size as usize, 8),
        };
        let payload = bytes.get(header..size)?;
        bytes = &bytes[size..];
        Some((kind, payload))
    })
}

// Use the movie timeline, which accounts for encoder delay. An unknown
// duration leaves timing to the system player.
fn movie_duration(header: &[u8]) -> Option<Duration> {
    let (scale_offset, ticks) = match header.first()? {
        0 => {
            let ticks = u32::from_be_bytes(*header.get(16..)?.first_chunk()?);
            if ticks == u32::MAX {
                return None;
            }
            (12, u64::from(ticks))
        }
        1 => (20, u64::from_be_bytes(*header.get(24..)?.first_chunk()?)),
        _ => return None,
    };
    let scale = u32::from_be_bytes(*header[scale_offset..].first_chunk()?);
    if scale == 0 || ticks == 0 || ticks == u64::MAX {
        return None;
    }
    Duration::try_from_secs_f64(ticks as f64 / f64::from(scale)).ok()
}

pub(super) fn m4a(bytes: Vec<u8>) -> Option<Audio> {
    if !has_mp4_header(&bytes) {
        return None;
    }
    let movie = movie_with_track(&bytes, b"soun")?;
    let duration = mp4_boxes(movie)
        .find(|(kind, _)| *kind == b"mvhd")
        .and_then(|(_, header)| movie_duration(header));
    Some(Audio {
        format: AudioFormat::M4a,
        bytes,
        duration,
    })
}

// Older QuickTime files may omit ftyp. Require embedded samples and
// the requested track handler in the movie's own track metadata.
pub(super) fn movie_with_track<'a>(bytes: &'a [u8], track_type: &[u8; 4]) -> Option<&'a [u8]> {
    if !mp4_boxes(bytes).any(|(kind, payload)| kind == b"mdat" && !payload.is_empty()) {
        return None;
    }
    let (_, movie) = mp4_boxes(bytes).find(|(kind, _)| *kind == b"moov")?;
    mp4_boxes(movie)
        .filter(|(kind, _)| *kind == b"trak")
        .flat_map(|(_, track)| mp4_boxes(track))
        .filter(|(kind, _)| *kind == b"mdia")
        .flat_map(|(_, media)| mp4_boxes(media))
        .any(|(kind, handler)| kind == b"hdlr" && handler.get(8..12) == Some(track_type))
        .then_some(movie)
}

const WEBM_SEGMENT: &[u8] = b"\x18\x53\x80\x67";

// Iterate one EBML level. The leading set bit marks the width of both
// fields and is part of the element ID, but not the payload length.
fn ebml_elements(mut bytes: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let id_width = bytes.first()?.leading_zeros() as usize + 1;
        if id_width > 4 {
            return None;
        }
        let (id, rest) = bytes.split_at_checked(id_width)?;
        let width = rest.first()?.leading_zeros() as usize + 1;
        if width > 8 {
            return None;
        }
        let (length, rest) = rest.split_at_checked(width)?;
        let marker = 1_u64 << (7 * width);
        let size = length.iter().fold(0_u64, |n, &b| (n << 8) | u64::from(b)) ^ marker;
        // Streaming WebM often leaves the Segment length unknown.
        let size = if size == marker - 1 {
            if id != WEBM_SEGMENT {
                return None;
            }
            rest.len()
        } else {
            usize::try_from(size).ok()?
        };
        let (payload, next) = rest.split_at_checked(size)?;
        bytes = next;
        Some((id, payload))
    })
}

pub(super) fn webm_segment(bytes: &[u8]) -> Option<&[u8]> {
    // Matroska shares the EBML magic. Check the DocType as well.
    let mut elements = ebml_elements(bytes);
    let (id, header) = elements.next()?;
    let (_, doc_type) = ebml_elements(header).find(|(id, _)| *id == b"\x42\x82")?;
    if id != b"\x1a\x45\xdf\xa3" || doc_type != b"webm" {
        return None;
    }
    let (id, segment) = elements.next()?;
    (id == WEBM_SEGMENT).then_some(segment)
}

pub(super) fn is_webm_audio(bytes: &[u8]) -> bool {
    let Some(segment) = webm_segment(bytes) else {
        return false;
    };
    // Tracks > TrackEntry > TrackType (2 denotes audio).
    ebml_elements(segment)
        .filter(|(id, _)| *id == b"\x16\x54\xae\x6b")
        .flat_map(|(_, tracks)| ebml_elements(tracks))
        .filter(|(id, _)| *id == b"\xae")
        .flat_map(|(_, entry)| ebml_elements(entry))
        .any(|(id, value)| {
            id == b"\x83"
                && value.len() <= 8
                && matches!(value, [padding @ .., 2] if padding.iter().all(|&b| b == 0))
        })
}

#[cfg(test)]
mod tests {
    use super::super::{Display, Output, ipython_media};
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde_json::json;

    #[test]
    fn webm_requires_a_complete_ebml_header_with_the_right_doc_type() {
        let bytes = b"\x1a\x45\xdf\xa3\x40\x08\x42\x82\x40\x04webm\x18\x53\x80\x67\xff";
        assert_eq!(webm_segment(bytes), Some([].as_slice()));
        for n in 0..bytes.len() {
            assert!(webm_segment(&bytes[..n]).is_none());
        }
        for data in [
            "https://example.invalid/clip.webm".to_owned(),
            "not base64!".to_owned(),
            STANDARD.encode(b"\x1a\x45\xdf\xa3\x8b\x42\x82\x88matroska\x18\x53\x80\x67\xff"),
            STANDARD.encode(b"\x1a\x45\xdf\xa3\x80\x18\x53\x80\x67\xff\x42\x82\x84webm"),
        ] {
            let output = Output::new(json!({"data":{"video/webm":data, "text/plain":"fallback"}}));
            assert_eq!(output.display(), Display::Text("fallback".into()));
        }
    }

    #[test]
    fn webm_audio_requires_an_audio_track_even_in_ipython_wrappers() {
        // Unknown Segment size, a video track followed by a padded audio TrackType.
        let mut bytes = b"\x1a\x45\xdf\xa3\x87\x42\x82\x84webm\x18\x53\x80\x67\xff".to_vec();
        bytes
            .extend_from_slice(b"\x16\x54\xae\x6b\x8b\xae\x83\x83\x81\x01\xae\x84\x83\x82\x00\x02");
        for n in 0..bytes.len() {
            assert!(!is_webm_audio(&bytes[..n]));
        }
        for mime in ["audio/webm", "video/webm"] {
            let encoded = STANDARD.encode(&bytes);
            let html = json!(format!(
                r#"<audio autoplay><source src="data:{mime};base64,{encoded}"></audio>"#
            ));
            assert_eq!(
                ipython_media(&html),
                Some(Display::Audio(Audio {
                    format: AudioFormat::WebM,
                    bytes: bytes.clone(),
                    duration: None
                }))
            );
        }
        *bytes.last_mut().unwrap() = 1;
        for data in [
            STANDARD.encode(bytes),
            "not base64!".to_owned(),
            "https://example.invalid/clip.webm".to_owned(),
        ] {
            let output = Output::new(json!({"data":{"audio/webm":data,"text/plain":"fallback"}}));
            assert_eq!(output.display(), Display::Text("fallback".into()));
        }
    }

    #[test]
    fn movie_duration_handles_both_header_versions_and_unknown_lengths() {
        let mut v0 = [0u8; 20];
        v0[12..16].copy_from_slice(&44100_u32.to_be_bytes());
        v0[16..].copy_from_slice(&529200_u32.to_be_bytes());
        assert_eq!(movie_duration(&v0), Some(Duration::from_secs(12)));
        v0[16..].fill(0xff);
        assert_eq!(movie_duration(&v0), None);

        let mut v1 = [0u8; 32];
        v1[0] = 1;
        v1[24..].copy_from_slice(&4800_u64.to_be_bytes());
        assert_eq!(movie_duration(&v1), None);
        v1[20..24].copy_from_slice(&48000_u32.to_be_bytes());
        assert_eq!(movie_duration(&v1), Some(Duration::from_millis(100)));
        assert_eq!(movie_duration(&v1[..31]), None);
        v1[24..].fill(0xff);
        assert_eq!(movie_duration(&v1), None);
    }

    #[test]
    fn m4a_uses_the_audio_handler_and_accepts_metadata_after_samples() {
        let mut file = b"\0\0\0\x10ftypisom\0\0\0\0".to_vec();
        // Extended-size media data followed by moov/trak/mdia/hdlr.
        file.extend_from_slice(b"\0\0\0\x01mdat\0\0\0\0\0\0\0\x11x");
        file.extend_from_slice(b"\0\0\0\x2cmoov\0\0\0\x24trak\0\0\0\x1cmdia");
        file.extend_from_slice(b"\0\0\0\x14hdlr\0\0\0\0\0\0\0\0soun");
        for mime in ["audio/mp4", "audio/x-m4a", "audio/m4a", "audio/mp4a-latm"] {
            let output = Output::new(json!({"data":{(mime):STANDARD.encode(&file)}}));
            assert_eq!(
                output.display(),
                Display::Audio(Audio {
                    format: AudioFormat::M4a,
                    bytes: file.clone(),
                    duration: None
                })
            );
        }
        let video = Output::new(json!({"data":{
            "video/mp4":STANDARD.encode(&file), "text/plain":"audio only"
        }}));
        assert_eq!(video.display(), Display::Text("audio only".into()));
        for n in 0..file.len() {
            assert!(m4a(file[..n].to_vec()).is_none());
        }
        file.truncate(file.len() - 4);
        file.extend_from_slice(b"vide");
        let mov = &file[16..];
        assert_eq!(movie_with_track(mov, b"vide").unwrap().len(), 36);
        assert!(movie_with_track(&mov[17..], b"vide").is_none());
        let output = Output::new(json!({"data":{
            "audio/mp4":STANDARD.encode(file), "text/plain":"fallback"
        }}));
        assert_eq!(output.display(), Display::Text("fallback".into()));
    }

    #[test]
    fn mp4_rejects_paths_urls_and_invalid_containers() {
        for data in [
            "/tmp/clip.mp4".to_owned(),
            "https://example.invalid/clip.mp4".to_owned(),
            STANDARD.encode(b"#EXTM3U\nhttps://example.invalid/clip.mp4"),
            STANDARD.encode(b"\0\0\0\x20ftypisom"),
            STANDARD.encode(b"\0\0\0\x10ftypisom\0\0\0\0"),
            STANDARD.encode(b"\0\0\0\x10ftypisom\0\0\0\0x"),
        ] {
            for mime in ["video/mp4", "video/quicktime", "video/x-m4v", "audio/mp4"] {
                let output = Output::new(json!({"data":{
                    (mime):data, "text/plain":"fallback"
                }}));
                assert_eq!(output.display(), Display::Text("fallback".into()));
            }
        }
        let external = r#"<video controls><source src="https://example.invalid/clip.mp4" type="video/mp4"></video>"#;
        let output = Output::new(json!({"data":{"text/html":external}}));
        assert_eq!(output.display(), Display::Html(external.into()));
    }
}
