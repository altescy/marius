use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Only Plotly is used in the chart window. Extract the bundled renderer
    // once at build time so opening a chart never assembles the MathJax bundle.
    let bundle = plotly::Plot::offline_js_sources();
    let (renderer, _) = bundle
        .strip_prefix("<script type=\"text/javascript\">")
        .and_then(|scripts| scripts.split_once("</script>"))
        .expect("expected Plotly as the first offline script");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("plotly.min.js"), renderer).unwrap();
}
