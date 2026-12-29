use std::time::Duration;

// The system player can count the final partial block as a whole block.
// STREAMINFO packs the 20-bit sample rate and 36-bit total sample count
// around the channel and bit-depth fields. Zero means the count is unknown.
pub(super) fn flac_duration(bytes: &[u8]) -> Option<Duration> {
    let info = u64::from_be_bytes(bytes.get(18..26)?.try_into().ok()?);
    let rate = info >> 44;
    let samples = info & ((1 << 36) - 1);
    (rate != 0 && samples != 0).then(|| Duration::from_secs_f64(samples as f64 / rate as f64))
}

pub(super) fn is_flac(bytes: &[u8]) -> bool {
    // A native FLAC stream begins with a 34-byte STREAMINFO block.
    // Follow the metadata lengths to the first audio frame.
    let Some(mut blocks) = bytes.strip_prefix(b"fLaC") else {
        return false;
    };
    if !matches!(blocks, [0 | 0x80, 0, 0, 34, ..]) {
        return false;
    }
    while let [flags, hi, mid, lo, rest @ ..] = blocks {
        let size = u32::from_be_bytes([0, *hi, *mid, *lo]) as usize;
        let Some(next) = rest.get(size..) else {
            return false;
        };
        if flags & 0x80 != 0 {
            return next.len() >= 8 && matches!(next, [0xff, 0xf8 | 0xf9, ..]);
        }
        blocks = next;
    }
    false
}

pub(super) fn is_ogg_audio(bytes: &[u8]) -> bool {
    // Ogg can also carry video. Check the identification packet on the
    // first page, whose segment lengths precede its payload.
    if !bytes.starts_with(b"OggS\0\x02") || bytes.len() < 27 {
        return false;
    }
    let Some((segments, payload)) = bytes[27..].split_at_checked(bytes[26] as usize) else {
        return false;
    };
    let page_len: usize = segments.iter().map(|&n| usize::from(n)).sum();
    if payload.len() < page_len {
        return false;
    }
    let Some(end) = segments.iter().position(|&n| n < 255) else {
        return false;
    };
    let packet = &payload[..end * 255 + usize::from(segments[end])];
    (packet.starts_with(b"\x01vorbis") && packet.len() >= 30)
        || (packet.starts_with(b"OpusHead") && packet.len() >= 19)
        || packet.starts_with(b"\x7fFLAC")
        || packet.starts_with(b"Speex   ")
}

// An optional ID3v2 tag uses four seven-bit length fields.
fn skip_id3v2(bytes: &[u8]) -> Option<&[u8]> {
    if !bytes.starts_with(b"ID3") {
        return Some(bytes);
    }
    let (tag, rest) = bytes.split_at_checked(10)?;
    if !(2..=4).contains(&tag[3]) || tag[6..].iter().any(|b| *b >= 128) {
        return None;
    }
    let size = tag[6..]
        .iter()
        .fold(0_usize, |n, &b| (n << 7) | usize::from(b));
    let footer = if tag[3] == 4 && tag[5] & 0x10 != 0 {
        10
    } else {
        0
    };
    rest.get(size + footer..)
}

// ADTS has no duration field. Count the 1024-sample AAC blocks instead
// of estimating from the bitrate of the first few frames.
pub(super) fn adts_duration(bytes: &[u8]) -> Option<Duration> {
    const RATES: [u32; 13] = [
        96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
    ];
    let mut frames = skip_id3v2(bytes)?;
    let mut blocks = 0_u64;
    let rate_index = (frames.get(2)? >> 2) & 15;
    let rate = RATES.get(usize::from(rate_index))?;
    while !frames.is_empty() {
        if frames.len() == 128 && frames.starts_with(b"TAG") {
            break; // Trailing ID3v1 metadata.
        }
        let &[0xff, flags, config, hi, mid, lo, count] = frames.first_chunk()? else {
            return None;
        };
        // Twelve sync bits, zero layer, and a consistent sample rate.
        if flags & 0xf6 != 0xf0 || (config >> 2) & 15 != rate_index {
            return None;
        }
        let size = (usize::from(hi & 3) << 11) | (usize::from(mid) << 3) | usize::from(lo >> 5);
        let header = if flags & 1 == 0 { 9 } else { 7 };
        if size <= header {
            return None;
        }
        frames = frames.get(size..)?;
        blocks += u64::from(count & 3) + 1;
    }
    (blocks > 0).then(|| Duration::from_secs_f64((blocks * 1024) as f64 / f64::from(*rate)))
}

pub(super) fn is_mp3(bytes: &[u8]) -> bool {
    let Some(bytes) = skip_id3v2(bytes) else {
        return false;
    };
    let [0xff, flags, rates, _, ..] = bytes else {
        return false;
    };
    // Eleven sync bits, Layer III, and a valid sample rate index.
    if flags & 0xe0 != 0xe0 || flags & 0x06 != 0x02 {
        return false;
    }
    let Some(&rate) = [44100, 48000, 32000].get(usize::from((rates >> 2) & 3)) else {
        return false;
    };
    // Require a full first frame. Later frames may use different bitrates.
    const MPEG1_KBPS: [usize; 16] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
    ];
    const MPEG2_KBPS: [usize; 16] = [
        0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0,
    ];
    let index = usize::from(rates >> 4);
    let (kbps, sample_rate, samples) = match (flags >> 3) & 3 {
        3 => (MPEG1_KBPS[index], rate, 1152),
        2 => (MPEG2_KBPS[index], rate / 2, 576),
        0 => (MPEG2_KBPS[index], rate / 4, 576),
        _ => return false,
    };
    let padding = usize::from((rates >> 1) & 1);
    kbps > 0 && bytes.len() >= samples * kbps * 1000 / (8 * sample_rate) + padding
}

// RIFF also wraps WebP and AVI. Walk the word-aligned WAVE chunks so
// metadata before the audio samples does not shift a fixed header offset.
pub(super) fn is_wav(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return false;
    }
    let mut chunks = &bytes[12..];
    let mut has_format = false;
    while let Some((header, rest)) = chunks.split_at_checked(8) {
        let size = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        if &header[..4] == b"data" {
            // Streaming encoders can leave the length unspecified.
            return has_format
                && !rest.is_empty()
                && (size == u32::MAX as usize || (1..=rest.len()).contains(&size));
        }
        if &header[..4] == b"fmt " {
            has_format = size >= 16;
        }
        let Some(next) = rest.get(size.saturating_add(size & 1)..) else {
            return false;
        };
        chunks = next;
    }
    false
}

// AIFF and AIFF-C use big-endian, word-aligned IFF chunks. SSND begins
// with an offset and a block size, followed by padding and the samples.
pub(super) fn is_aiff(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"FORM") || bytes.len() < 12 {
        return false;
    }
    let size = u32::from_be_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let Some(mut chunks) = bytes[8..].get(4..size) else {
        return false;
    };
    let common_size = match &bytes[8..12] {
        b"AIFF" => 18,
        b"AIFC" => 22,
        _ => return false,
    };
    let mut common = false;
    let mut samples = false;
    while let Some((header, rest)) = chunks.split_at_checked(8) {
        let size = u32::from_be_bytes(header[4..].try_into().unwrap()) as usize;
        let Some((payload, next)) = rest.split_at_checked(size) else {
            return false;
        };
        match &header[..4] {
            b"COMM" => common = size >= common_size && payload[..2] != [0, 0],
            b"SSND" if size > 8 => {
                let offset = u32::from_be_bytes(payload[..4].try_into().unwrap()) as usize;
                samples = offset < size - 8;
            }
            _ => {}
        }
        if common && samples {
            return true;
        }
        chunks = next.get(size & 1..).unwrap_or_default();
    }
    false
}

pub(super) fn is_au(bytes: &[u8]) -> bool {
    if bytes.len() < 24 || !bytes.starts_with(b".snd") {
        return false;
    }
    let field = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    let offset = field(4) as usize;
    let size = field(8);
    (24..bytes.len()).contains(&offset)
        && (size == u32::MAX || (1..=bytes.len() - offset).contains(&(size as usize)))
        && field(12) != 0
        && field(16) != 0
        && field(20) != 0
}

pub(super) fn is_caf(bytes: &[u8]) -> bool {
    // The first chunk is the 32-byte audio description. CAF chunk lengths
    // are signed 64-bit integers, with -1 for open-ended audio data.
    if !bytes.starts_with(b"caff\0\x01\0\0desc\0\0\0\0\0\0\0\x20") || bytes.len() < 52 {
        return false;
    }
    let mut chunks = &bytes[52..];
    while let Some((header, rest)) = chunks.split_at_checked(12) {
        let size = i64::from_be_bytes(header[4..].try_into().unwrap());
        if &header[..4] == b"data" {
            // Four bytes of edit count precede the samples.
            return rest.len() > 4 && (size == -1 || (5..=rest.len() as i64).contains(&size));
        }
        let Some(next) = usize::try_from(size).ok().and_then(|n| rest.get(n..)) else {
            return false;
        };
        chunks = next;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::{Audio, AudioFormat, Display, Output, ipython_media};
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde_json::json;

    #[test]
    fn audio_containers_require_samples_within_the_declared_bounds() {
        let mut aiff = b"FORM\0\0\0\x30AIFFCOMM\0\0\0\x12\0\x01".to_vec();
        aiff.resize(38, 0);
        aiff.extend_from_slice(b"SSND\0\0\0\x0a\0\0\0\0\0\0\0\0\x01\x02");
        let mut caf = b"caff\0\x01\0\0desc\0\0\0\0\0\0\0\x20".to_vec();
        caf.resize(52, 0);
        caf.extend_from_slice(b"data\0\0\0\0\0\0\0\x06\0\0\0\0\x01\x02");
        let mut au = b".snd\0\0\0\x18\0\0\0\x02\0\0\0\x01\0\0\x1f\x40\0\0\0\x01\x01\x02".to_vec();
        for (mime, bytes) in [
            ("audio/aiff", &aiff),
            ("audio/basic", &au),
            ("audio/x-caf", &caf),
        ] {
            for n in 0..=bytes.len() {
                let output = Output::new(
                    json!({"data":{(mime):STANDARD.encode(&bytes[..n]),"text/plain":"fallback"}}),
                );
                assert_eq!(
                    output.display() == Display::Text("fallback".into()),
                    n < bytes.len()
                );
            }
        }
        aiff[46..50].copy_from_slice(&2_u32.to_be_bytes());
        assert!(!is_aiff(&aiff));
        caf[56..64].fill(0xff);
        assert!(is_caf(&caf));
        au[8..12].fill(0xff);
        assert!(is_au(&au));
        au[4..8].fill(0xff);
        assert!(!is_au(&au));
    }

    #[test]
    fn flac_requires_streaminfo_and_audio_after_the_last_metadata_block() {
        let bytes = STANDARD.decode("ZkxhQwAAACIEAAQAAAALAAALA+gA8AAABQCjcUkvFsCUBQdDWQlgPv6IhAAADgYAAABmZm1wZWcAAAAA//ilCACqAAAAR3f/+IUIAe4AAAA1EQ==").unwrap();
        for mime in ["audio/flac", "audio/x-flac"] {
            let output = Output::new(json!({"data":{(mime):STANDARD.encode(&bytes)}}));
            assert_eq!(
                output.display(),
                Display::Audio(Audio {
                    format: AudioFormat::Flac,
                    bytes: bytes.clone(),
                    duration: Some(Duration::from_millis(80))
                })
            );
        }
        // The first frame starts after STREAMINFO and a comment block.
        for n in 0..68 {
            assert!(!is_flac(&bytes[..n]));
        }
        for (offset, replacement) in [(0, b'F'), (4, 1), (7, 33), (42, 4), (43, 0xff), (60, 0)] {
            let mut invalid = bytes.clone();
            invalid[offset] = replacement;
            let output = Output::new(json!({"data":{
                "audio/flac":STANDARD.encode(invalid), "text/plain":"fallback"
            }}));
            assert_eq!(output.display(), Display::Text("fallback".into()));
        }
    }

    #[test]
    fn ogg_audio_checks_the_first_packet_and_rejects_video_or_incomplete_pages() {
        // Vorbis identification page with two channels at 44.1 kHz.
        let mut page = b"OggS\0\x02".to_vec();
        page.resize(26, 0);
        page.extend_from_slice(b"\x01\x1e\x01vorbis\0\0\0\0\x02\x44\xac\0\0");
        page.extend_from_slice(&[0; 12]);
        page.extend_from_slice(b"\xbb\x01");
        let encoded = STANDARD.encode(&page);
        let html = json!([
            "\n",
            "<audio controls autoplay>\n",
            format!(r#"<source src="data:audio/ogg;base64,{encoded}" type="audio/ogg" />"#),
            "\n</audio>\n"
        ]);
        assert_eq!(
            ipython_media(&html),
            Some(Display::Audio(Audio {
                format: AudioFormat::Ogg,
                bytes: page.clone(),
                duration: None
            }))
        );
        for n in 0..page.len() {
            assert!(!is_ogg_audio(&page[..n]));
        }
        page[28..35].copy_from_slice(b"\x80theora");
        for data in [
            STANDARD.encode(page),
            "not base64!".to_owned(),
            "https://example.invalid/clip.ogg".to_owned(),
        ] {
            let output = Output::new(json!({"data":{"audio/ogg":data,"text/plain":"fallback"}}));
            assert_eq!(output.display(), Display::Text("fallback".into()));
        }
    }

    #[test]
    fn aac_counts_adts_blocks_and_preserves_the_original_tags() {
        // 48 kHz mono, one unprotected frame and one with a CRC.
        let mut tagged = b"ID3\x04\0\0\0\0\0\x03abc".to_vec();
        tagged.extend_from_slice(b"\xff\xf1\x4c\x40\x01\x7f\xfc\0\0\x20\x07");
        tagged.extend_from_slice(b"\xff\xf0\x4c\x40\x01\xbf\xfc\0\0\0\0\x20\x07");
        tagged.extend_from_slice(b"TAG");
        tagged.resize(tagged.len() + 125, 0);
        for mime in ["audio/aac", "audio/x-aac"] {
            let output = Output::new(json!({"data":{(mime):STANDARD.encode(&tagged)}}));
            assert_eq!(
                output.display(),
                Display::Audio(Audio {
                    format: AudioFormat::Aac,
                    bytes: tagged.clone(),
                    duration: Some(Duration::from_secs_f64(2048.0 / 48000.0))
                })
            );
        }
        assert!(!is_mp3(&tagged));
    }

    #[test]
    fn aac_falls_back_for_truncated_frames_reserved_rates_and_non_audio() {
        let frame = b"\xff\xf1\x4c\x40\x01\x7f\xfc\0\0\x20\x07";
        for n in 0..frame.len() {
            assert!(adts_duration(&frame[..n]).is_none());
        }
        for data in [
            STANDARD.encode(b"\xff\xfb\x4c\x40\x01\x7f\xfc\0\0\x20\x07"),
            STANDARD.encode(b"\xff\xf1\x7c\x40\x01\x7f\xfc\0\0\x20\x07"),
            STANDARD.encode(b"\xff\xf1\x4c\x40\0\0\0"),
            STANDARD.encode(b"\xff\xf0\x4c\x40\x01\x3f\xfc\0\0"),
            STANDARD.encode([&frame[..], &frame[..10]].concat()),
            "not base64!".to_string(),
            "https://example.invalid/clip.aac".to_string(),
        ] {
            let output = Output::new(json!({"data":{"audio/aac":data,"text/plain":"fallback"}}));
            assert_eq!(output.display(), Display::Text("fallback".into()));
        }
    }

    #[test]
    fn mp3_skips_id3_metadata_but_keeps_it_in_the_audio() {
        // A 128-byte ID3v2.4 tag followed by a 128 kbps, 44.1 kHz frame.
        let mut tagged = b"ID3\x04\0\0\0\0\x01\0".to_vec();
        tagged.resize(10 + 128, 0);
        tagged.extend_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
        tagged.resize(10 + 128 + 417, 0);
        for mime in ["audio/mpeg", "audio/mp3"] {
            let output = Output::new(json!({"data":{(mime):STANDARD.encode(&tagged)}}));
            assert_eq!(
                output.display(),
                Display::Audio(Audio {
                    format: AudioFormat::Mp3,
                    bytes: tagged.clone(),
                    duration: None
                })
            );
        }
        for n in 0..tagged.len() {
            assert!(!is_mp3(&tagged[..n]));
        }
        tagged[6] = 0x80;
        assert!(!is_mp3(&tagged));
    }

    #[test]
    fn mp3_falls_back_for_invalid_frames_and_non_audio_sources() {
        let mut aac = vec![0xff, 0xf1, 0x50, 0x80];
        aac.resize(1024, 0);
        for data in [
            "https://example.invalid/music.mp3".to_string(),
            "not base64!".to_string(),
            STANDARD.encode(b"ID3\x04\0\0\x7f\x7f\x7f\x7f"),
            STANDARD.encode(b"\xff\xfb\x90\x00"),
            STANDARD.encode(aac),
        ] {
            let output = Output::new(json!({"data":{"audio/mpeg":data,"text/plain":"fallback"}}));
            assert_eq!(output.display(), Display::Text("fallback".into()));
        }
    }

    #[test]
    fn wav_accepts_padded_chunks_and_ipython_audio_without_loading_links() {
        let wave = b"RIFF\x30\0\0\0WAVEJUNK\x01\0\0\0x\0fmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x02\0\0\0\0\0";
        let source = format!(
            r#"<source src="data:audio/x-wav;base64,{}" type="audio/x-wav" />"#,
            STANDARD.encode(wave)
        );
        let html = json!(["\n", "<audio controls autoplay>\n", source, "\n</audio>\n"]);
        assert_eq!(
            ipython_media(&html),
            Some(Display::Audio(Audio {
                format: AudioFormat::Wav,
                bytes: wave.to_vec(),
                duration: None
            }))
        );
        for n in 0..wave.len() {
            assert!(!is_wav(&wave[..n]));
        }
        let linked =
            json!(r#"<audio controls><source src="https://example.invalid/clip.wav"></audio>"#);
        assert_eq!(ipython_media(&linked), None);
        for data in [
            "not base64".to_string(),
            STANDARD.encode(b"RIFF\x04\0\0\0WEBP"),
            STANDARD.encode(b"RIFF\x04\0\0\0WAVE"),
        ] {
            let output = Output::new(json!({"data":{"audio/wav":data,"text/plain":"fallback"}}));
            assert_eq!(output.display(), Display::Text("fallback".into()));
        }
    }
}
