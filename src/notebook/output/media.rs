//! Embedded media selection and validation for notebook MIME bundles.
mod audio;
mod containers;

use super::{Display, Output, bounded_multiline};
use audio::{adts_duration, is_aiff, is_au, is_caf, is_flac, is_mp3, is_ogg_audio, is_wav};
use base64::{Engine, engine::general_purpose::STANDARD};
use containers::{has_mp4_header, is_webm_audio, m4a, movie_with_track, mp4_boxes, webm_segment};
use serde_json::Value;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioFormat {
    Wav,
    Aiff,
    Aifc,
    Au,
    Caf,
    Mp3,
    Flac,
    M4a,
    Aac,
    Ogg,
    WebM,
}

#[derive(Debug, PartialEq)]
pub struct Audio {
    pub format: AudioFormat,
    pub bytes: Vec<u8>,
    pub duration: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoFormat {
    Mp4,
    QuickTime,
    WebM,
}

#[derive(Debug, PartialEq)]
pub struct Video {
    pub format: VideoFormat,
    pub bytes: Vec<u8>,
}

const MAX_SVG_BYTES: usize = 16 * 1024 * 1024;

// Only canonical MIME names enter the renderer. Parameters (such as
// codecs=opus) and aliases remain intact in the saved notebook.
struct Mime(&'static str, &'static [&'static str]);

impl Mime {
    fn matches(&self, key: &str) -> bool {
        let name = key.split(';').next().unwrap_or_default().trim();
        self.0.eq_ignore_ascii_case(name)
            || self.1.iter().any(|alias| alias.eq_ignore_ascii_case(name))
    }
}

fn representations<'a>(
    data: &'a Value,
    formats: &'static [Mime],
) -> impl Iterator<Item = (&'static str, &'a Value)> {
    formats.iter().flat_map(move |mime| {
        data.as_object()
            .into_iter()
            .flatten()
            .filter_map(move |(key, value)| {
                (!value.is_null() && mime.matches(key)).then_some((mime.0, value))
            })
    })
}

// Prefer animations, then widely supported alternatives before images
// that need an optional system codec.
const BITMAPS: &[Mime] = &[
    Mime("image/webp", &[]),
    Mime("image/gif", &[]),
    Mime("image/apng", &[]),
    Mime("image/png", &["image/x-png"]),
    Mime("image/jpeg", &["image/jpg", "image/pjpeg"]),
    Mime("image/bmp", &["image/x-ms-bmp"]),
    Mime("image/tiff", &["image/tif"]),
    Mime("image/avif", &[]),
    Mime("image/heic", &["image/heif"]),
];
const MAX_MEDIA_BASE64: usize = 32 * 1024 * 1024;
const MEDIA: &[Mime] = &[
    Mime("video/mp4", &["video/x-m4v", "video/m4v"]),
    Mime("video/webm", &[]),
    Mime("video/quicktime", &["video/mov"]),
    Mime(
        "audio/wav",
        &["audio/x-wav", "audio/wave", "audio/vnd.wave"],
    ),
    Mime("audio/flac", &["audio/x-flac"]),
    Mime(
        "audio/mp4",
        &["audio/m4a", "audio/x-m4a", "audio/mp4a-latm"],
    ),
    Mime("audio/aac", &["audio/x-aac"]),
    Mime("audio/mpeg", &["audio/mp3"]),
    Mime(
        "audio/ogg",
        &["audio/opus", "audio/x-ogg", "application/ogg"],
    ),
    Mime("audio/webm", &[]),
    Mime(
        "audio/aiff",
        &["audio/x-aiff", "audio/aifc", "audio/x-aifc"],
    ),
    Mime("audio/basic", &["audio/au", "audio/x-au"]),
    Mime("audio/caf", &["audio/x-caf"]),
];

fn decode(mut data: String) -> Option<Vec<u8>> {
    data.retain(|c| !c.is_ascii_whitespace());
    STANDARD.decode(data).ok()
}

fn media(mime: &str, bytes: Vec<u8>) -> Option<Display> {
    if mime.starts_with("video/") {
        let format = match mime {
            "video/mp4"
                if has_mp4_header(&bytes) && movie_with_track(&bytes, b"vide").is_some() =>
            {
                VideoFormat::Mp4
            }
            "video/quicktime" if movie_with_track(&bytes, b"vide").is_some() => {
                VideoFormat::QuickTime
            }
            "video/webm" if webm_segment(&bytes).is_some() => VideoFormat::WebM,
            _ => return None,
        };
        return Some(Display::Video(Video { format, bytes }));
    }
    let (format, duration) = match mime {
        // Python can label an embedded .m4a as audio/mp4a-latm.
        "audio/mp4" => return m4a(bytes).map(Display::Audio),
        "audio/aac" => (AudioFormat::Aac, Some(adts_duration(&bytes)?)),
        "audio/webm" if is_webm_audio(&bytes) => (AudioFormat::WebM, None),
        "audio/wav" if is_wav(&bytes) => (AudioFormat::Wav, None),
        "audio/aiff" if is_aiff(&bytes) => {
            let format = if &bytes[8..12] == b"AIFC" {
                AudioFormat::Aifc
            } else {
                AudioFormat::Aiff
            };
            (format, None)
        }
        "audio/basic" if is_au(&bytes) => (AudioFormat::Au, None),
        "audio/caf" if is_caf(&bytes) => (AudioFormat::Caf, None),
        "audio/flac" if is_flac(&bytes) => (AudioFormat::Flac, audio::flac_duration(&bytes)),
        "audio/mpeg" if is_mp3(&bytes) => (AudioFormat::Mp3, None),
        "audio/ogg" if is_ogg_audio(&bytes) => (AudioFormat::Ogg, None),
        _ => return None,
    };
    Some(Display::Audio(Audio {
        format,
        bytes,
        duration,
    }))
}

// IPython defaults to WAV for Audio(data=...) and uses "None" for an
// extension missing from the system MIME database. Route only recognized
// audio containers through the same checks as an explicit MIME bundle.
fn embedded_audio(bytes: Vec<u8>) -> Option<Display> {
    let mime = match bytes.first_chunk::<4>()? {
        b"RIFF" => "audio/wav",
        b"FORM" => "audio/aiff",
        b".snd" => "audio/basic",
        b"caff" => "audio/caf",
        b"fLaC" => "audio/flac",
        b"OggS" => "audio/ogg",
        b"\x1a\x45\xdf\xa3" => "audio/webm",
        _ if has_mp4_header(&bytes) => "audio/mp4",
        _ if is_mp3(&bytes) => "audio/mpeg",
        _ => "audio/aac",
    };
    media(mime, bytes)
}

// IPython.display.Audio and Video emit standalone HTML wrappers. Only
// extract the embedded bytes, never URLs, playback attributes or scripts.
pub(super) fn ipython_media(html: &Value) -> Option<Display> {
    let first = html
        .as_str()
        .or_else(|| {
            html.as_array()?
                .iter()
                .filter_map(Value::as_str)
                .find(|line| !line.trim().is_empty())
        })?
        .trim_start();
    let (closing, prefix) = if first.starts_with("<video ") {
        ("</video>", "video/")
    } else if first.starts_with("<audio ") {
        ("</audio>", "audio/")
    } else {
        return None;
    };
    let source = bounded_multiline(html, MAX_MEDIA_BASE64)?;
    let (_, body) = source.trim_end().strip_suffix(closing)?.split_once('>')?;
    let (mime, payload) = body
        .trim_start()
        .strip_prefix(r#"<source src="data:"#)?
        .split_once(";base64,")?;
    let (data, _) = payload.split_once('"')?;
    let format = MEDIA.iter().find(|format| format.matches(mime));
    if prefix == "audio/"
        && (matches!(mime, "None" | "application/octet-stream")
            || format.is_some_and(|f| f.0 == "audio/wav"))
    {
        return embedded_audio(decode(data.to_owned())?);
    }
    let mime = format?.0;
    // Python guesses video MIME types from extensions even for Audio.
    let mime = match (prefix, mime) {
        ("audio/", "video/webm") => "audio/webm",
        ("audio/", "video/mp4") => "audio/mp4",
        _ if mime.starts_with(prefix) => mime,
        _ => return None,
    };
    media(mime, decode(data.to_owned())?)
}

fn matches_bitmap(mime: &str, bytes: &[u8]) -> bool {
    match mime {
        "image/webp" => {
            // RIFF also contains other media. The four-byte size precedes the format tag.
            bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")
        }
        "image/gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "image/png" | "image/apng" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
        "image/bmp" => bytes.len() >= 26 && bytes.starts_with(b"BM"),
        "image/tiff" => {
            bytes.len() >= 8 && (bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*"))
        }
        "image/avif" | "image/heic" => {
            let Some((b"ftyp", brands)) = mp4_boxes(bytes).next() else {
                return false;
            };
            let ([major, _version, compatible @ ..], []) = brands.as_chunks::<4>() else {
                return false;
            };
            std::iter::once(major)
                .chain(compatible)
                .any(|brand| match mime {
                    "image/avif" => matches!(brand, b"avif" | b"avis"),
                    _ => matches!(
                        brand,
                        b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1"
                    ),
                })
        }
        _ => false,
    }
}

impl Output {
    pub fn has_audio_or_video(&self) -> bool {
        representations(&self.0["data"], MEDIA).next().is_some()
    }

    pub fn has_image(&self) -> bool {
        let data = &self.0["data"];
        !data["image/svg+xml"].is_null() || representations(data, BITMAPS).next().is_some()
    }

    pub(super) fn embedded_media(
        &self,
        first_image: usize,
        mut accept: impl FnMut(usize, &[u8]) -> bool,
    ) -> Option<Display> {
        let data = &self.0["data"];
        if first_image == 0
            && let Some(display) = representations(data, MEDIA).find_map(|(mime, value)| {
                bounded_multiline(value, MAX_MEDIA_BASE64)
                    .and_then(decode)
                    .and_then(|bytes| media(mime, bytes))
            })
        {
            return Some(display);
        }
        let svg = data
            .get("image/svg+xml")
            .map(|value| ("image/svg+xml", value));
        let images = svg.into_iter().chain(representations(data, BITMAPS));
        for (index, (mime, value)) in images.enumerate().skip(first_image) {
            if mime == "image/svg+xml" {
                // Jupyter stores SVG as XML, unlike its base64-encoded bitmaps.
                if let Some(svg) = bounded_multiline(value, MAX_SVG_BYTES)
                    && svg
                        .trim_start_matches('\u{feff}')
                        .trim_start()
                        .starts_with('<')
                    && svg.contains("<svg")
                    && accept(index, svg.as_bytes())
                {
                    let mut uri = String::from("data:image/svg+xml;base64,");
                    STANDARD.encode_string(svg, &mut uri);
                    return Some(Display::Image(uri));
                }
            } else if let Some(mut data) = bounded_multiline(value, MAX_MEDIA_BASE64) {
                data.retain(|c| !c.is_ascii_whitespace());
                if STANDARD
                    .decode(&data)
                    .is_ok_and(|bytes| matches_bitmap(mime, &bytes) && accept(index, &bytes))
                {
                    return Some(Display::Image(format!("data:{mime};base64,{data}")));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ipython_audio_detects_encoded_bytes_without_trusting_a_default_mime() {
        let au = b".snd\0\0\0\x18\0\0\0\x02\0\0\0\x01\0\0\x1f\x40\0\0\0\x01\x01\x02";
        for mime in ["None", "application/octet-stream", "audio/wav"] {
            let html = |data: &[u8]| {
                json!(format!(
                    r#"<audio controls><source src="data:{mime};base64,{}"></audio>"#,
                    STANDARD.encode(data)
                ))
            };
            assert_eq!(
                ipython_media(&html(au)),
                Some(Display::Audio(Audio {
                    format: AudioFormat::Au,
                    bytes: au.to_vec(),
                    duration: None
                }))
            );
            assert_eq!(ipython_media(&html(b"https://example.invalid")), None);
        }
        let output =
            Output::new(json!({"data":{"audio/wav":STANDARD.encode(au),"text/plain":"fallback"}}));
        assert_eq!(output.display(), Display::Text("fallback".into()));
    }

    #[test]
    fn mime_parameters_and_aliases_never_enter_the_generated_url() {
        let key = "IMAGE/JPG; name=example.jpg";
        let data = STANDARD.encode(b"\xff\xd8\xff\xdb");
        let output = Output::new(json!({"data":{(key):data}}));
        assert!(output.has_image());
        assert_eq!(
            output.display(),
            Display::Image(format!("data:image/jpeg;base64,{data}"))
        );
        assert_eq!(output.0["data"][key], data);
    }

    #[test]
    fn heif_checks_major_and_compatible_brands_and_rejects_video() {
        let heic = STANDARD.encode(b"\0\0\0\x14ftypmif1\0\0\0\0heic");
        for key in ["image/heic", "image/heif"] {
            let output = Output::new(json!({"data":{(key):heic}}));
            assert_eq!(
                output.display(),
                Display::Image(format!("data:image/heic;base64,{heic}"))
            );
        }
        let video = STANDARD.encode(b"\0\0\0\x14ftypisom\0\0\0\0mp42");
        for mime in [
            "image/avif",
            "image/heic",
            "image/bmp",
            "image/tiff",
            "image/apng",
        ] {
            let output = Output::new(json!({"data":{(mime):video,"text/plain":"fallback"}}));
            assert_eq!(output.display(), Display::Text("fallback".into()));
        }
    }

    #[test]
    fn webp_rejects_other_riff_media_and_truncated_headers() {
        for bytes in [
            b"RIFF\x04\x00\x00\x00WAVE".as_slice(),
            b"RIFF",
            b"XXXX1234WEBP",
        ] {
            let output = Output::new(json!({"data":{
                "image/webp":STANDARD.encode(bytes), "text/plain":"fallback"
            }}));
            assert_eq!(output.display(), Display::Text("fallback".into()));
        }
    }

    #[test]
    fn gif87a_uses_the_original_bytes_and_invalid_gif_falls_back() {
        let gif = "R0lGODdhKAAUAIEAAP8AAAAAAAAAAAAAACwAAAAAKAAUAEAIMAABCBxIsKDBgwgTKlzIsKHDhxAjSpxIsaLFixgzatzIsaPHjyBDihxJsqTJkxQDAgA7";
        let output = Output::new(json!({"data":{"image/gif":gif,"text/plain":"red"}}));
        assert!(output.has_image());
        assert_eq!(
            output.display(),
            Display::Image(format!("data:image/gif;base64,{gif}"))
        );
        assert_eq!(
            output.display_with_image_check(|_| false),
            Display::Text("red".into())
        );
        let invalid = Output::new(json!({"data":{"image/gif":"R0lGODhh","text/plain":"fallback"}}));
        assert_eq!(invalid.display(), Display::Text("fallback".into()));
    }

    #[test]
    fn svg_is_raw_xml_and_rejected_images_fall_through_to_other_formats() {
        let svg = ["<svg viewBox=\"0 0 10 10\">\n", "<text>図</text></svg>"];
        let png = STANDARD.encode(b"\x89PNG\r\n\x1a\n");
        let output = Output::new(json!({"data":{
            "image/svg+xml":svg, "image/png":png, "text/plain":"figure"
        }}));
        let encoded = STANDARD.encode(svg.concat());
        assert_eq!(
            output.display(),
            Display::Image(format!("data:image/svg+xml;base64,{encoded}"))
        );
        assert_eq!(
            output.display_with_image_check(|bytes| bytes.starts_with(b"\x89PNG")),
            Display::Image(format!("data:image/png;base64,{png}"))
        );
        assert_eq!(
            output.display_with_image_check(|_| false),
            Display::Text("figure".into())
        );
        assert_eq!(output.0["data"]["image/svg+xml"], json!(svg));
    }
}
