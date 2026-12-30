use super::*;

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn ipython_audio_mime_and_embedded_audio_survive_save() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut doc = Document::blank();
    doc.cells[0].edit(&format!(
        r#"from IPython.display import Audio, display
from base64 import b64decode
clip = '{WAV}'
display({{"audio/wav": clip, "text/plain": "fallback"}}, raw=True)
display(Audio(data=b64decode(clip), autoplay=True))
display({{"audio/mpeg": "{MP3}", "text/plain": "fallback"}}, raw=True)
display(Audio(filename="clip.mp3"))
display({{"audio/flac": "{FLAC}", "text/plain": "fallback"}}, raw=True)
display(Audio(filename="clip.flac"))
display({{"audio/mp4": "{M4A}", "text/plain": "fallback"}}, raw=True)
display(Audio(filename="clip.m4a"))
display({{"audio/aac": "{AAC}", "text/plain": "fallback"}}, raw=True)
display(Audio(filename="clip.aac"))
display({{"audio/aiff": "{AIFF}"}}, raw=True)
display(Audio(filename="clip.aiff"))
display({{"audio/aifc": "{AIFC}"}}, raw=True)
display(Audio(data=b64decode("{AIFC}")))
display({{"audio/basic": "{AU}"}}, raw=True)
display(Audio(filename="clip.au"))
display({{"audio/caf": "{CAF}"}}, raw=True)
display(Audio(filename="clip.caf"))
display({{"audio/ogg": "{OGG}", "text/plain": "fallback"}}, raw=True)
display(Audio(filename="clip.ogg", autoplay=True))
display({{"audio/webm": "{WEBM_AUDIO}", "text/plain": "fallback"}}, raw=True)
Audio(filename="clip.webm", autoplay=True)"#
    ));
    let (mut app, tmp) = open_python_notebook(doc);
    for (extension, data) in [
        ("mp3", MP3),
        ("flac", FLAC),
        ("m4a", M4A),
        ("aac", AAC),
        ("aiff", AIFF),
        ("au", AU),
        ("caf", CAF),
        ("ogg", OGG),
        ("webm", WEBM_AUDIO),
    ] {
        std::fs::write(
            tmp.path().join(format!("clip.{extension}")),
            STANDARD.decode(data).unwrap(),
        )
        .unwrap();
    }
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    app.wait_until(
        "native and web audio controls",
        Duration::from_secs(5),
        |screen| {
            screen.count("id:play-audio").unwrap() == 18
                && screen.count("id:show-ogg").unwrap() == 2
                && screen.count("id:show-webm-audio").unwrap() == 2
        },
    )
    .unwrap();
    assert!(
        !app.audio_calls()
            .iter()
            .any(|call| call.command == "resume")
    );
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    let outputs = &saved.cells[0].outputs;
    let expected = [
        ("audio/wav", WAV),
        ("audio/mpeg", MP3),
        ("audio/flac", FLAC),
        ("audio/mp4", M4A),
        ("audio/aac", AAC),
        ("audio/aiff", AIFF),
        ("audio/aifc", AIFC),
        ("audio/basic", AU),
        ("audio/caf", CAF),
        ("audio/ogg", OGG),
        ("audio/webm", WEBM_AUDIO),
    ];
    assert_eq!(outputs.len(), 2 * expected.len());
    for ([direct, embedded], (mime, data)) in outputs.as_chunks::<2>().0.iter().zip(expected) {
        assert_eq!(direct.0["data"][mime], data);
        assert_eq!(direct.display(), embedded.display());
    }
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn ipython_video_mime_and_embedded_video_survive_save() {
    let mut doc = Document::blank();
    doc.cells[0].edit(&format!(
        r#"from IPython.display import Video, display
clip = '{MP4}'
display({{"video/mp4": clip, "text/plain": "fallback"}}, raw=True)
display(Video(data=clip, embed=True, mimetype="video/mp4"))
webm = '{WEBM}'
display({{"video/webm": webm, "text/plain": "fallback"}}, raw=True)
display(Video(data=webm, embed=True, mimetype="video/webm"))
for mime in ("video/quicktime", "video/x-m4v"):
    display({{mime: clip}}, raw=True)
    display(Video(data=clip, embed=True, mimetype=mime))"#
    ));
    let (mut app, tmp) = open_python_notebook(doc);
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    app.wait_until(
        "native and WebM video outputs",
        Duration::from_secs(5),
        |screen| {
            screen.count("id:output-video").unwrap() == 6
                && screen.count("id:show-webm").unwrap() == 2
        },
    )
    .unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    let outputs = &saved.cells[0].outputs;
    assert_eq!(outputs[0].0["data"]["video/mp4"], MP4);
    assert_eq!(outputs[0].display(), outputs[1].display());
    assert_eq!(outputs[2].0["data"]["video/webm"], WEBM);
    assert_eq!(outputs[2].display(), outputs[3].display());
    assert_eq!(outputs[4].display(), outputs[5].display());
    assert_eq!(outputs[6].display(), outputs[7].display());
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn ipython_keeps_complete_bitmap_outputs_on_save() {
    let mut doc = Document::blank();
    doc.cells[0].edit(&format!(
        r#"from base64 import b64decode
from IPython.display import Image, display
display(Image(data=b64decode('{ANIMATED_GIF}'), format='gif'))
display(Image(data=b64decode('{ANIMATED_WEBP}'), format='webp'))
display({{"image/apng": "{APNG}"}}, raw=True)
display({{"image/bmp": "{BMP}"}}, raw=True)
display({{"image/tiff": "{TIFF}"}}, raw=True)
display({{"image/avif": "{AVIF}"}}, raw=True)"#
    ));
    let (mut app, tmp) = open_python_notebook(doc);
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    app.wait_until("six images", Duration::from_secs(5), |screen| {
        screen.count("id:view-image").unwrap() == 6
    })
    .unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    let expected = [
        ("image/gif", ANIMATED_GIF),
        ("image/webp", ANIMATED_WEBP),
        ("image/apng", APNG),
        ("image/bmp", BMP),
        ("image/tiff", TIFF),
        ("image/avif", AVIF),
    ];
    assert_eq!(saved.cells[0].outputs.len(), expected.len());
    for (output, (mime, data)) in saved.cells[0].outputs.iter().zip(expected) {
        assert_eq!(output.0["data"][mime], data);
    }
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel and matplotlib"]
fn matplotlib_svg_output_renders_and_survives_save() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut doc = Document::blank();
    doc.cells[0].edit(
        r#"%matplotlib inline
from matplotlib_inline.backend_inline import set_matplotlib_formats
import matplotlib.pyplot as plt
set_matplotlib_formats('svg')
plt.plot([0, 1], [0, 1], color='red', linewidth=8)
plt.show()"#,
    );
    let (mut app, tmp) = open_python_notebook(doc);
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    app.wait_for("id:view-image").unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    let output = saved.cells[0]
        .outputs
        .iter()
        .find(|o| !o.0["data"]["image/svg+xml"].is_null())
        .unwrap();
    let marius::notebook::Display::Image(uri) = output.display() else {
        panic!("expected an SVG image");
    };
    let bytes = STANDARD
        .decode(uri.strip_prefix("data:image/svg+xml;base64,").unwrap())
        .unwrap();
    let raster = nsh_core::svg::rasterize(&bytes, 480).unwrap();
    let (pixels, _) = raster.pixels.as_chunks::<4>();
    assert!(pixels.contains(&[255, 0, 0, 255]));
}

// A 480 × 320 monochrome PNG and a looping 40 × 20 GIF89a (red, then blue).
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAeAAAAFAAQAAAABMs5LWAAAAKklEQVR4nO3BAQ0AAADCoPdPbQ43oAAAAAAAAAAAAAAAAAAAAAAAAIAXA0xAAAHTKSJxAAAAAElFTkSuQmCC";
const ANIMATED_GIF: &str = "R0lGODlhKAAUAIEAAP8AAAAAAAAAAAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQADAAAACwAAAAAKAAUAAAIMAABCBxIsKDBgwgTKlzIsKHDhxAjSpxIsaLFixgzatzIsaPHjyBDihxJsqTJkxQDAgAh+QQBHgABACwAAAAAKAAUAIEAAP8AAAAAAAAAAAAIMAABCBxIsKDBgwgTKlzIsKHDhxAjSpxIsaLFixgzatzIsaPHjyBDihxJsqTJkxQDAgA7";

// 40 × 20 WebP images with VP8, VP8L and animated VP8X headers.
const LOSSY_WEBP: &str = "UklGRj4AAABXRUJQVlA4IDIAAADwAgCdASooABQAPm02l0ikIyIhJWgAgA2JaQAAKUNt8AD+8Bvf+6T9T5H/pLpcWgAAAA==";
const LOSSLESS_WEBP: &str = "UklGRh4AAABXRUJQVlA4TBEAAAAvJ8AEAAdQqgoVrf+BiOh/AAA=";
const ANIMATED_WEBP: &str = "UklGRogAAABXRUJQVlA4WAoAAAACAAAAJwAAEwAAQU5JTQYAAAAAAAAAAABBTk1GKgAAAAAAAAAAACcAABMAACADAAJWUDhMEQAAAC8nwAQAB9C7IpSt/4GI6H8AAEFOTUYqAAAAAAAAAAAAJwAAEwAAhAMAAFZQOEwRAAAALyfABAAHUKPSNbX/gYjofwAA";

// 16 mono samples at 8 kHz in four audio containers.
const AIFF: &str = "Rk9STQAAAE5BSUZGQ09NTQAAABIAAQAAABAAEEAL+gAAAAAAAABTU05EAAAAKAAAAAAAAAAAAAAAFQApADkARwBPAFIATwBIADsAKwAXAAP/7v/a/8g=";
const AIFC: &str = "Rk9STQAAAGBBSUZDRlZFUgAAAASigFFAQ09NTQAAABgAAQAAABAAEEAL+gAAAAAAAABzb3d0AABTU05EAAAAKAAAAAAAAAAAAAAVACkAOQBHAE8AUgBPAEgAOwArABcAAwDu/9r/yP8=";
const AU: &str = "LnNuZAAAACAAAAAQAAAAAQAAH0AAAAABAAAAAAAAAAD//Pr49vX19fb4+vz/fHp4";
const CAF: &str = "Y2FmZgABAABkZXNjAAAAAAAAACBAv0AAAAAAAGxwY20AAAACAAAAAgAAAAEAAAABAAAAEGNoYW4AAAAAAAAADABkAAEAAAAAAAAAAGRhdGEAAAAAAAAAJAAAAAAAABUAKQA5AEcATwBSAE8ASAA7ACsAFwADAO7/2v/I/w==";

// 40 × 20 images in four formats. The APNG has two frames.
const APNG: &str = "iVBORw0KGgoAAAANSUhEUgAAACgAAAAUCAIAAABwJOjsAAAACGFjVEwAAAACAAAAAPONk3AAAAAaZmNUTAAAAAAAAAAoAAAAFAAAAAAAAAAAAAkAFAAA85U/ZgAAAHVJREFUeJxjlFgxgWEgAAsZeiQ6NmAKvqgIIMkQRpJ8jNVK8qxnJNJiglaSaj0T1W0lUj0TwwABJqp7l0hdTLSwlRi9TAwDBJhGLR7pQf2CxBKYeL1MFOonWxcTwwABJmIUkeppYtQzDvZqkYGQ9bRtCFARAACFhykFqu69qAAAABpmY1RMAAAAAQAAACgAAAAUAAAAAAAAAAAACQAUAABo5tWyAAAAeWZkQVQAAAACeJxjfDrTlGEgAAsZerync2MKbs38SpIhjCT5GKuV5FnPSKTFBK0k1XomqttKpHomhgECTFT3LpG6mGhhKzF6mRgGCDCNWjzSg3oriSUw8XqZKNRPti4mhgECTMQoItXTxKhnHOzVIgMh62nbEKAiAADx2itXXGiVRgAAAABJRU5ErkJggg==";
const BMP: &str = "Qk3eAAAAAAAAAD4AAAAoAAAAKAAAABQAAAABAAEAAAAAAKAAAADEDgAAxA4AAAIAAAACAAAAAAAAAP///wCqqq1VVQAAAFVVIKqqAAAAqmUEKqoAAABKmEFKqQAAAKqiFAUqAAAAVVCAlVUAAACqohICqgAAAFVQQElVAAAApIQJAVUAAABVQUApSgAAAKqUEQFVAAAAVUBERKkAAACqkgARVQAAAFVAqoKqAAAApVIAJVUAAABUkCSFSgAAAKqogAlVAAAAVVQSKqoAAACqqoCqqgAAAFVVVVVVAAAA";
const TIFF: &str = "SUkqANwAAACABhUJCBQSBwWEQeFQaGQmGwuHRGIROHxWJRaKReNRmORiPQ4YDAgSGRyKSSeTSKNx+OyuXS2YR6USWaTObSmaS+WTudT2OzeazigUOhSqYz6eUef0Wg02iU6mSSkVOlUlIU+sVGtU2qVauxes1CxWGgV+q12yVu02OmWavVW13G1XMgW67RS5Wy9Wu72+d3nAXSZ33CQPA3vBVvC36wYnEY+w4vF4fKW2z5fGXjHZWuZjJXDN6G9Z/M37OXzPanSzrTzjSa/VQW87DV7HbbXcSuAgAAoAAAEDAAEAAAAoAAAAAQEDAAEAAAAUAAAAAgEDAAMAAABaAQAAAwEDAAEAAAAFAAAABgEDAAEAAAACAAAAEQEEAAEAAAAIAAAAFQEDAAEAAAADAAAAFgEDAAEAAAAUAAAAFwEEAAEAAADTAAAAHAEDAAEAAAABAAAAAAAAAAgACAAIAA==";
const AVIF: &str = "AAAAIGZ0eXBhdmlmAAAAAGF2aWZtaWYxbWlhZk1BMUIAAADrbWV0YQAAAAAAAAAhaGRscgAAAAAAAAAAcGljdAAAAAAAAAAAAAAAAAAAAAAOcGl0bQAAAAAAAQAAAB5pbG9jAAAAAEQAAAEAAQAAAAEAAAETAAAAbAAAAChpaW5mAAAAAAABAAAAGmluZmUCAAAAAAEAAGF2MDFDb2xvcgAAAABqaXBycAAAAEtpcGNvAAAAFGlzcGUAAAAAAAAAKAAAABQAAAAQcGl4aQAAAAADCAgIAAAADGF2MUOBAAwAAAAAE2NvbHJuY2x4AAEADQAGgAAAABdpcG1hAAAAAAAAAAEAAQQBAoMEAAAAdG1kYXQSAAoJGBUnm0QENBoQMl1FMeHhmUCCCCeUAAAC8Jk2M5qGY0tIjIOhDshe6O09t03sSIXxShmDi1thJY5N/LG0W0drPuNodRGRFnGDW6N6/o+OO93Ebo8kBOqU0ulDjt2uxa42SPmQIOSemBA=";

// Thirteen mono AAC-LC frames in ADTS at 48 kHz.
const AAC: &str = "//FMQAF//AAAIAf/8UxAAX/8AAAgB//xTEABf/wAACAH//FMQAF//AAAIAf/8UxAAX/8AAAgB//xTEABf/wAACAH//FMQAF//AAAIAf/8UxAAX/8AAAgB//xTEABf/wAACAH//FMQAF//AAAIAf/8UxAAX/8AAAgB//xTEABf/wAACAH//FMQAF//AAAIAc=";

// A 100 ms AAC track in a fast-start M4A file.
const M4A: &str = "AAAAHGZ0eXBNNEEgAAACAE00QSBpc29taXNvMgAAAs5tb292AAAAbG12aGQAAAAAAAAAAAAAAAAAAD6AAAAGQAABAAABAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAACAAACHXRyYWsAAABcdGtoZAAAAAMAAAAAAAAAAAAAAAEAAAAAAAAGQAAAAAAAAAAAAAAAAQEAAAAAAQAAAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAACRlZHRzAAAAHGVsc3QAAAAAAAAAAQAABkAAAAQAAAEAAAAAAZVtZGlhAAAAIG1kaGQAAAAAAAAAAAAAAAAAAD6AAAAMAFXEAAAAAAAtaGRscgAAAAAAAAAAc291bgAAAAAAAAAAAAAAAFNvdW5kSGFuZGxlcgAAAAFAbWluZgAAABBzbWhkAAAAAAAAAAAAAAAkZGluZgAAABxkcmVmAAAAAAAAAAEAAAAMdXJsIAAAAAEAAAEEc3RibAAAAGpzdHNkAAAAAAAAAAEAAABabXA0YQAAAAAAAAABAAAAAAAAAAAAAQAQAAAAAD6AAAAAAAA2ZXNkcwAAAAADgICAJQABAASAgIAXQBUAAAAAAQ2IAAAB9AWAgIAFFAhW5QAGgICAAQIAAAAYc3R0cwAAAAAAAAABAAAAAwAABAAAAAAcc3RzYwAAAAAAAAABAAAAAQAAAAMAAAABAAAAFHN0c3oAAAAAAAAABAAAAAMAAAAUc3RjbwAAAAAAAAABAAAC+gAAABpzZ3BkAQAAAHJvbGwAAAACAAAAAf//AAAAHHNiZ3AAAAAAcm9sbAAAAAEAAAADAAAAAQAAAD11ZHRhAAAANW1ldGEAAAAAAAAAIWhkbHIAAAAAAAAAAG1kaXJhcHBsAAAAAAAAAAAAAAAACGlsc3QAAAAIZnJlZQAAABRtZGF0AAAgBwAAIAcAACAH";

// A short mono FLAC with padding and a Vorbis comment.
const FLAC: &str = "ZkxhQwAAACIEAAQAAAALAAALA+gA8AAABQCjcUkvFsCUBQdDWQlgPv6IAQAAKgAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAIQAAA4GAAAAZmZtcGVnAAAAAP/4pQgAqgAAAEd3//iFCAHuAAAANRE=";

// An 80 ms mono Opus clip in an Ogg container.
const OGG: &str = "T2dnUwACAAAAAAAAAABd+umxAAAAAK7j4zcBE09wdXNIZWFkAQE4AYA+AAAAAABPZ2dTAAAAAAAAAAAAAF366bEBAAAASpl0xgEuT3B1c1RhZ3MGAAAAZmZtcGVnAQAAABQAAABlbmNvZGVyPUxhdmMgbGlib3B1c09nZ1MABDgQAAAAAAAAXfrpsQIAAADaMQ9dBQgJCAgISAvkwTbsxYBIB8lyJ+FE6lBIB8l5yMlXwEgHyXnIyVfASAfJecjJV8A=";

// Four MPEG-2 Layer III frames of mono silence at 16 kHz.
const MP3: &str = "//MYxAAAAANIAAAAAExBTUU0LjFVVVVVVVVVVVVVVVVVVVVV//MYxBcAAANIAAAAAFVVVVVVVVVVVVVVVVVVVVVVVVVVVVVV//MYxC4AAANIAAAAAFVVVVVVVVVVVVVVVVVVVVVVVVVVVVVV//MYxEUAAANIAAAAAFVVVVVVVVVVVVVVVVVVVVVVVVVVVVVV";

// Sixteen 16-bit mono PCM samples at 8 kHz.
const WAV: &str = "UklGRkQAAABXQVZFZm10IBAAAAABAAEAQB8AAIA+AAACABAAZGF0YSAAAAAAAP9/AAABgAAA/38AAAGAAAD/fwAAAYAAAP9/AAABgA==";

// 60 ms of silent mono Opus in a WebM container.
const WEBM_AUDIO: &str = "GkXfo59ChoEBQveBAULygQRC84EIQoKEd2VibUKHgQRChYECGFOAZwEAAAAAAAHgEU2bdLpNu4tTq4QVSalmU6yBoU27i1OrhBZUrmtTrIHGTbuMU6uEElTDZ1OsggE8TbuMU6uEHFO7a1OsggHK7AEAAAAAAABZAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAVSalmoCrXsYMPQkBNgIRMYXZmV0GETGF2ZkSJiEBRAAAAAAAAFlSua/GuAQAAAAAAAGjXgQFzxYgAAAAAAAAAAZyBACK1nIN1bmSIgQCGhkFfT1BVU1aqg2MuoFa7hATEtACDgQIj44OEATEtAOGRn4EBtYhA53AAAAAAAGJkgRBV7oEAY6KTT3B1c0hlYWQBATgBgLsAAAAAABJUw2fRc3POY8CLY8WIAAAAAAAAAAFnyJlFo4dFTkNPREVSRIeMTGF2YyBsaWJvcHVzZ8ihRaOIRFVSQVRJT05Eh5MwMDowMDowMC4wNjgwMDAwMDAAH0O2dbPngQCjh4EAAID4//6jh4EAFYD4//6jh4EAKYD4//6gk6GHgQA9APj//puBB3WihADN/mAcU7trkbuPs4EAt4r3gQHxggGS8IED";

// Two 64 × 36 VP9 frames, teal then purple.
const WEBM: &str = "GkXfo59ChoEBQveBAULygQRC84EIQoKEd2VibUKHgQJChYECGFOAZwEAAAAAAAHvEU2bdLpNu4tTq4QVSalmU6yBoU27i1OrhBZUrmtTrIHGTbuMU6uEElTDZ1OsggEiTbuMU6uEHFO7a1OsggHZ7AEAAAAAAABZAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAVSalmoCrXsYMPQkBNgIRMYXZmV0GETGF2ZkSJiECfQAAAAAAAFlSua9euAQAAAAAAAE7XgQFzxYgAAAAAAAAAAZyBACK1nIN1bmSIgQCGhVZfVlA5g4EBI+ODhDuaygDgkLCBQLqBJJqBAlWwhFW5gQFV7oEA7AEAAAAAAAACAAASVMNn1HNz0WPAi2PFiAAAAAAAAAABZ8icRaOHRU5DT0RFUkSHj0xhdmMgbGlidnB4LXZwOWfIoUWjiERVUkFUSU9ORIeTMDA6MDA6MDIuMDAwMDAwMDAwAB9DtnXZ54EAo66BAACAgkmDQgAD8AI2ADgkHBhKAAAwYAAAE7//9k4AACP///+X5P////9SIwAAo6SBA+gAhgBAkvABQAAADGAAAG8Gb//yNED///7rxf///bQJAAAcU7trkbuPs4EAt4r3gQHxggF78IED";

// Two 64 × 36 H.264 frames, teal then purple.
const MP4: &str = "AAAAIGZ0eXBpc29tAAACAGlzb21pc28yYXZjMW1wNDEAAAMRbW9vdgAAAGxtdmhkAAAAAAAAAAAAAAAAAAAD6AAAB9AAAQAAAQAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAgAAAjt0cmFrAAAAXHRraGQAAAADAAAAAAAAAAAAAAABAAAAAAAAB9AAAAAAAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAABAAAAAAEAAAAAkAAAAAAAkZWR0cwAAABxlbHN0AAAAAAAAAAEAAAfQAAAAAAABAAAAAAGzbWRpYQAAACBtZGhkAAAAAAAAAAAAAAAAAABAAAAAgABVxAAAAAAALWhkbHIAAAAAAAAAAHZpZGUAAAAAAAAAAAAAAABWaWRlb0hhbmRsZXIAAAABXm1pbmYAAAAUdm1oZAAAAAEAAAAAAAAAAAAAACRkaW5mAAAAHGRyZWYAAAAAAAAAAQAAAAx1cmwgAAAAAQAAAR5zdGJsAAAAunN0c2QAAAAAAAAAAQAAAKphdmMxAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAAEAAJABIAAAASAAAAAAAAAABFUxhdmM2My4yNC4xMDAgbGlieDI2NAAAAAAAAAAAAAAAGP//AAAAMGF2Y0MBQsAK/+EAGGdCwArZBH+fARAAAAMAEAAAAwAg8SJkgAEABWjLg8sgAAAAEHBhc3AAAAABAAAAAQAAABRidHJ0AAAAAAAAAQgAAAAAAAAAGHN0dHMAAAAAAAAAAQAAAAIAAEAAAAAAHHN0c2MAAAAAAAAAAQAAAAEAAAACAAAAAQAAABRzdHN6AAAAAAAAACEAAAACAAAAFHN0Y28AAAAAAAAAAQAAA0EAAABidWR0YQAAAFptZXRhAAAAAAAAACFoZGxyAAAAAAAAAABtZGlyYXBwbAAAAAAAAAAAAAAAAC1pbHN0AAAAJal0b28AAAAdZGF0YQAAAAEAAAAATGF2ZjYzLjE2LjEwMAAAAAhmcmVlAAAASm1kYXQAAAAdZYiEBXxGKAAKoMcAARuI4AAq2ycnJ111111114AAAAAdZYiCAV8RigADRbHAAE4aOAAKQ0nJyddddddddeA=";

fn open_image_notebook() -> (Headless, tempfile::TempDir) {
    open_figure(json!({"image/png": PNG}))
}

fn open_figure(data: serde_json::Value) -> (Headless, tempfile::TempDir) {
    open_media(data, "id:view-image")
}

#[test]
fn audio_controls_play_pause_seek_replay_and_release_on_fold() {
    check_audio("audio/wav", WAV, "wav");
    check_audio("audio/mpeg", MP3, "mp3");
    check_audio("audio/flac", FLAC, "flac");
    check_audio("audio/mp4", M4A, "m4a");
    check_audio("audio/aac", AAC, "aac");
    check_audio("audio/aiff", AIFF, "aiff");
    check_audio("audio/x-aiff", AIFC, "aifc");
    check_audio("audio/basic", AU, "au");
    check_audio("audio/x-caf", CAF, "caf");
}

fn check_audio(mime: &str, source: &str, extension: &str) {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let (first, rest) = source.split_at(17);
    let data = json!({(mime):[first, "\n", rest], "text/plain":"fallback"});
    let (mut app, _tmp) = open_media(data, "id:play-audio");
    // Headless audio reports one minute unless the file provides the duration.
    let (start, end) = match extension {
        "flac" => ("text:0 / 80 ms", "text:80 / 80 ms"),
        "m4a" => ("text:0 / 100 ms", "text:100 / 100 ms"),
        "aac" => ("text:0 / 277 ms", "text:277 / 277 ms"),
        _ => ("text:0:00 / 1:00", "text:1:00 / 1:00"),
    };
    app.wait_for(start).unwrap();
    assert!(!app.shows("fallback"));
    let calls = app.audio_calls();
    assert!(!calls.iter().any(|call| call.command == "resume"));
    let src = &calls
        .iter()
        .find(|call| call.command == "open")
        .unwrap()
        .src;
    let path = url::Url::parse(src).unwrap().to_file_path().unwrap();
    assert_eq!(path.extension().unwrap(), extension);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        STANDARD.decode(source).unwrap()
    );
    app.press("id:play-audio").unwrap();
    app.wait_for("id:pause-audio").unwrap();
    app.press("id:pause-audio").unwrap();
    app.wait_for("id:play-audio").unwrap();
    app.drag(
        "label:Playback position",
        point(px(20.0), px(0.0)),
        Default::default(),
    )
    .unwrap();
    assert!(
        app.audio_calls()
            .iter()
            .any(|call| call.command == "seek" && call.position.unwrap() > Duration::ZERO)
    );
    app.press("id:play-audio").unwrap();
    app.end_audio().unwrap();
    app.wait_for(end).unwrap();
    app.press("id:play-audio").unwrap();
    app.wait_for(start).unwrap();
    app.press("id:toggle-output-1").unwrap();
    app.wait_for("text:Output hidden").unwrap();
    assert_eq!(app.audio_calls().last().unwrap().command, "close");
    assert!(!path.exists());
}

#[test]
fn webm_and_ogg_open_inline_only_on_request_and_close_on_fold() {
    check_web_media("video/webm", WEBM, "id:show-webm", "id:output-webm");
    check_web_media(
        "audio/webm",
        WEBM_AUDIO,
        "id:show-webm-audio",
        "id:output-webm-audio",
    );
    check_web_media("audio/ogg", OGG, "id:show-ogg", "id:output-ogg");
    check_web_media("audio/opus", OGG, "id:show-ogg", "id:output-ogg");
    check_web_media(
        "audio/webm; codecs=opus",
        WEBM_AUDIO,
        "id:show-webm-audio",
        "id:output-webm-audio",
    );
}

fn check_web_media(mime: &str, source: &str, show: &str, output: &str) {
    let (first, rest) = source.split_at(73);
    let data = json!({(mime):[first, "\n", rest], "image/png":PNG, "text/plain":"fallback"});
    let (mut app, _tmp) = open_media(data, show);
    assert!(!app.shows("fallback"));
    assert_eq!(app.screen().count("id:view-image").unwrap(), 0);
    assert_eq!(app.screen().count(output).unwrap(), 0);
    app.press(show).unwrap();
    app.wait_for(output).unwrap();
    app.set_viewport(Size::new(px(490.0), px(780.0))).unwrap();
    let player = app.screen().layout(output).unwrap().unwrap();
    assert_eq!(player.bounds.size.width, px(360.0));
    if mime.starts_with("audio/") {
        assert_eq!(player.bounds.size.height, px(60.0));
    }
    app.press("id:toggle-output-1").unwrap();
    app.wait_for("text:Output hidden").unwrap();
    assert_eq!(app.screen().count(output).unwrap(), 0);
    app.press("id:show-output").unwrap();
    app.wait_for(show).unwrap();
}

#[test]
fn media_failures_resume_the_same_bundle_through_html_and_json() {
    use nsh_core::{EventKind, EventPayload, PayloadValue};
    let (mut app, _tmp) = open_media(
        json!({
            "text/plain": "plain fallback",
            "application/json": {"items": 42},
            "text/html": "<script></script>",
            "image/png": PNG,
            "video/webm": WEBM,
            "video/mp4": MP4
        }),
        "id:output-video",
    );
    // Simulate the platform rejecting a container with a valid header.
    let video = app.screen().id("id:output-video").unwrap();
    app.engine().control().dispatch_event(
        video,
        EventKind::Error,
        EventPayload::Error {
            message: "Unsupported codec".into(),
        },
    );
    app.wait_for("id:show-webm").unwrap();
    assert_eq!(app.screen().count("id:output-webm").unwrap(), 0);
    app.press("id:show-webm").unwrap();
    app.wait_for("id:output-webm").unwrap();
    let web = app.screen().id("id:output-webm").unwrap();
    app.engine().control().dispatch_event(
        web,
        EventKind::Message,
        EventPayload::Map(vec![("data", PayloadValue::Str("media-error".into()))]),
    );
    app.wait_for("id:view-image").unwrap();
    app.fail_images("data:image/png*").unwrap();
    app.wait_for("id:json-branch-[]").unwrap();
    assert!(app.shows(r#""items": 42"#));
    assert!(!app.shows("plain fallback"));
    app.press("id:toggle-output-1").unwrap();
    app.wait_for("text:Output hidden").unwrap();
    app.press("id:show-output").unwrap();
    app.wait_for("id:output-video").unwrap();
}

#[test]
fn truncated_mp4_falls_back_to_png() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let bytes = STANDARD.decode(MP4).unwrap();
    for clip in [&bytes[..33], &bytes[..bytes.len() - 1]] {
        let (app, _tmp) =
            open_figure(json!({"video/mp4": STANDARD.encode(clip), "image/png": PNG}));
        assert_eq!(app.screen().count("id:output-video").unwrap(), 0);
    }
}

#[test]
fn native_video_precedes_png_and_remounts_after_folding() {
    for mime in ["video/mp4", "video/quicktime", "video/x-m4v"] {
        check_native_video(mime);
    }
}

fn check_native_video(mime: &str) {
    let (first, rest) = MP4.split_at(71);
    let data = json!({(mime):[first, "\n", rest], "image/png":PNG, "text/plain":"fallback"});
    let (mut app, _tmp) = open_media(data, "id:output-video");
    assert!(!app.shows("fallback"));
    assert_eq!(app.screen().count("id:view-image").unwrap(), 0);
    app.set_viewport(Size::new(px(490.0), px(780.0))).unwrap();
    let player = app.screen().layout("id:output-video").unwrap().unwrap();
    assert_eq!(player.bounds.size.width, px(360.0));
    assert!((player.bounds.size.height.0 - 202.5).abs() < 1.0);
    app.press("id:toggle-output-1").unwrap();
    app.wait_for("text:Output hidden").unwrap();
    assert_eq!(app.screen().count("id:output-video").unwrap(), 0);
    app.press("id:show-output").unwrap();
    app.wait_for("id:output-video").unwrap();
}

#[test]
fn image_decode_errors_try_the_next_image_then_plain_text() {
    let (mut app, _tmp) = open_figure(json!({
        "image/webp": LOSSLESS_WEBP, "image/png": PNG, "text/plain": "Figure description"
    }));
    let image = app.screen().layout("id:view-image").unwrap().unwrap();
    assert_eq!(image.bounds.size, Size::new(px(40.0), px(20.0)));
    app.fail_images("data:image/webp*").unwrap();
    app.wait_until("PNG fallback", Duration::from_secs(2), |screen| {
        screen
            .layout("id:view-image")
            .unwrap()
            .is_some_and(|image| image.bounds.size == Size::new(px(480.0), px(320.0)))
    })
    .unwrap();
    app.fail_images("data:image/png*").unwrap();
    app.wait_for("text:Figure description").unwrap();
    assert_eq!(app.screen().count("id:view-image").unwrap(), 0);
}

#[test]
fn image_decode_error_is_visible_without_alternatives() {
    let (mut app, _tmp) = open_image_notebook();
    app.fail_images("data:image/png*").unwrap();
    app.wait_for("text:Could not decode this image. Check the file and installed codecs.")
        .unwrap();
}

#[test]
fn static_webp_uses_the_intrinsic_size_for_lossy_and_lossless_images() {
    for source in [LOSSY_WEBP, LOSSLESS_WEBP] {
        let (app, _tmp) = open_figure(json!({"image/webp":source}));
        let image = app.screen().layout("id:view-image").unwrap().unwrap();
        assert_eq!(image.bounds.size, Size::new(px(40.0), px(20.0)));
    }
}

#[test]
fn animated_images_precede_still_png_and_open_in_the_image_viewer() {
    check_animated_image("image/gif", ANIMATED_GIF);
    check_animated_image("image/webp", ANIMATED_WEBP);
    check_animated_image("image/apng", APNG);
}

#[test]
fn additional_bitmap_outputs_open_at_their_natural_size() {
    for (mime, source) in [
        ("image/bmp", BMP),
        ("image/tiff", TIFF),
        ("image/avif", AVIF),
    ] {
        let (mut app, _tmp) = open_figure(json!({(mime):source,"text/plain":"fallback"}));
        let image = app.screen().layout("id:view-image").unwrap().unwrap();
        assert_eq!(image.bounds.size, Size::new(px(40.0), px(20.0)));
        app.press("id:view-image").unwrap();
        app.wait_for("id:image-viewport").unwrap();
    }
}

fn check_animated_image(mime: &str, source: &str) {
    let (first, rest) = source.split_at(80);
    let data = json!({(mime):[first, "\n", rest], "image/png":PNG, "text/plain":"fallback"});
    let output = Output::new(json!({"data":data}));
    assert_eq!(
        output.display(),
        marius::notebook::Display::Image(format!("data:{mime};base64,{source}"))
    );
    let (mut app, _tmp) = open_figure(data);
    let image = app.screen().layout("id:view-image").unwrap().unwrap();
    assert_eq!(image.bounds.size, Size::new(px(40.0), px(20.0)));
    assert!(!app.shows("fallback"));
    app.press("id:view-image").unwrap();
    app.wait_for("id:image-viewport").unwrap();
}

#[test]
fn svg_output_uses_its_viewbox_opens_the_viewer_and_copies_xml() {
    let svg = [
        "<?xml version=\"1.0\"?>\n",
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 120">"#,
        r#"<rect width="300" height="120" fill="blue"/></svg>"#,
    ];
    let (mut app, _tmp) = open_figure(json!({"image/svg+xml":svg, "text/plain":"fallback"}));
    let bounds = app
        .screen()
        .layout("id:view-image")
        .unwrap()
        .unwrap()
        .bounds;
    assert_eq!(bounds.size, Size::new(px(300.0), px(120.0)));
    assert!(!app.shows("fallback"));
    app.hover("id:copy-output").unwrap();
    app.press("id:copy-output").unwrap();
    let source = svg.concat();
    app.wait_until("SVG copied", Duration::from_secs(2), |screen| {
        screen.clipboard() == Some(source.as_str())
    })
    .unwrap();
    app.press("id:view-image").unwrap();
    app.wait_for("id:image-viewport").unwrap();
    app.press("id:zoom-in").unwrap();
}

#[test]
fn inline_image_reserves_only_its_displayed_height() {
    let (mut app, _tmp) = open_image_notebook();
    for (width, w, h) in [
        (980.0, 480.0, 320.0),
        (490.0, 360.0, 240.0),
        (980.0, 480.0, 320.0),
    ] {
        app.set_viewport(Size::new(px(width), px(780.0))).unwrap();
        let bounds = |id| app.screen().layout(id).unwrap().unwrap().bounds;
        let image = bounds("id:view-image");
        assert_eq!(image.size, Size::new(px(w), px(h)));
        assert_eq!(image.center().x, bounds("id:cell-1").center().x);
        assert_eq!(bounds("id:gap-after-1").origin.y - image.bottom(), px(4.0));
    }
}

#[test]
fn image_outputs_open_in_a_separate_zoomable_window() {
    let (mut app, _tmp) = open_image_notebook();
    app.press("id:view-image").unwrap();
    app.wait_for("id:image-viewport").unwrap();
    app.press("id:zoom-in").unwrap();
    app.press("id:zoom-fit").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:image-viewport", Duration::from_secs(1))
        .unwrap();
}
