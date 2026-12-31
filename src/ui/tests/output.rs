use super::*;

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn ipython_json_display_and_execution_results_keep_metadata_and_arrays() {
    let mut doc = Document::blank();
    doc.cells[0].edit(
        r#"from IPython.display import JSON, display
display(JSON({"report": {"count": 42}}, expanded=True, root="Results"))
JSON(["first", "second"])"#,
    );
    let (mut app, tmp) = open_python_notebook(doc);
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    app.wait_for(r#"text:"count": 42"#).unwrap();
    app.wait_for(r#"text:1: "second""#).unwrap();
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|s| s.starts_with("Results: "))
    );
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    let outputs = &saved.cells[0].outputs;
    assert_eq!(
        outputs[0].0["metadata"]["application/json"]["root"],
        "Results"
    );
    assert_eq!(
        outputs[1].0["data"]["application/json"],
        json!(["first", "second"])
    );
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn ipython_html_shows_visible_results_and_falls_back_for_scripts() {
    let mut doc = Document::blank();
    doc.cells[0].edit(
        r#"from IPython.display import HTML, display
display({"text/html": "<script>ignored()</script>", "text/plain": "Static alternative"}, raw=True)
HTML("<h3>Live result</h3><ul><li>First item</li></ul>")"#,
    );
    let (mut app, tmp) = open_python_notebook(doc);
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    app.wait_for("text:Static alternative").unwrap();
    app.wait_for("text:Live result").unwrap();
    app.wait_for("text:First item").unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    let outputs = &saved.cells[0].outputs;
    assert_eq!(
        outputs[0].0["data"]["text/html"],
        "<script>ignored()</script>"
    );
    assert_eq!(
        outputs[1].0["data"]["text/html"],
        "<h3>Live result</h3><ul><li>First item</li></ul>"
    );
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn ipython_markdown_renders_display_and_execution_results() {
    let mut doc = Document::blank();
    doc.cells[0].edit(
        r#"from IPython.display import Markdown, display
display(Markdown("**Area** $a^2$"))
Markdown(r"""$$
\sqrt{2}
$$""")"#,
    );
    let (mut app, tmp) = open_python_notebook(doc);
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    app.wait_for("label:a^2").unwrap();
    app.wait_for(r"label:\sqrt{2}").unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    let outputs = &saved.cells[0].outputs;
    assert_eq!(outputs[0].0["data"]["text/markdown"], "**Area** $a^2$");
    assert_eq!(outputs[1].0["data"]["text/markdown"], "$$\n\\sqrt{2}\n$$");
}

#[test]
fn paging_outputs_limits_visible_records_without_changing_the_file() {
    let mut doc = Document::blank();
    doc.cells[0].outputs = (0..50)
        .map(|i| {
            Output::new(json!({
                "output_type": "display_data", "metadata": {},
                "data": {"text/plain": format!("Result {i}")}
            }))
        })
        .collect();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("paging.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:Result 49").unwrap();
    assert!(!app.shows("Result 47"));
    app.press("id:earlier-results").unwrap();
    app.wait_for("text:Result 24").unwrap();
    app.wait_for("text:Result 47").unwrap();
    assert!(!app.shows("Result 49"));
    app.press("id:earlier-results").unwrap();
    app.wait_for("text:Result 0").unwrap();
    app.press("id:later-results").unwrap();
    app.wait_for("text:Result 24").unwrap();
    app.press("id:latest-results").unwrap();
    app.wait_for("text:Result 49").unwrap();
    app.press("id:add-code-after-1").unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:paging.ipynb").unwrap();
    let saved = Document::open(&path).unwrap();
    assert_eq!(saved.cells.len(), 2);
    assert_eq!(saved.cells[0].outputs.len(), 50);
}

#[test]
fn json_output_expands_pages_and_copies_values_outside_the_preview() {
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        check_json_output(scheme);
    }
}

fn check_json_output(scheme: nsh_core::platform::ColorScheme) {
    let data = json!({"items":(0..23).collect::<Vec<_>>(),"empty":{},"ok":true,
        "note":"日本語\n\"quoted\"", "unused":null, "long":"🪐".repeat(20_000)});
    let mut doc = Document::blank();
    doc.cells[0].outputs.push(Output::new(json!({
        "output_type":"display_data", "metadata":{"application/json":{"root":"Results"}},
        "data":{"application/json":data,"text/plain":"plain fallback"}
    })));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("json.ipynb");
    doc.save(path.clone()).unwrap();
    let mut config = EngineConfig::new(Root::of::<crate::ui::App>().tokens(crate::ui::tokens()));
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.environment.color_scheme = scheme;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:open-notebook").unwrap();
    app.on_open_dialog(vec![path]).unwrap();
    app.press("id:open-notebook").unwrap();
    app.wait_for(r#"text:"ok": true"#).unwrap();
    assert!(app.shows(r#""unused": null"#));
    assert!(app.shows(r#""empty": {}"#));
    assert!(app.shows(r#""note": "日本語\n\"quoted\"""#));
    assert!(!app.shows("plain fallback"));
    app.press("id:json-branch-[0]").unwrap();
    app.wait_for("text:0: 0").unwrap();
    assert!(!app.shows("22: 22"));
    app.press("id:json-next").unwrap();
    app.wait_for("text:22: 22").unwrap();
    app.press("id:json-prev").unwrap();
    app.wait_for("text:0: 0").unwrap();
    app.press("id:json-branch-[]").unwrap();
    assert!(!app.shows("0: 0"));
    app.hover("id:copy-output").unwrap();
    app.press("id:copy-output").unwrap();
    let expected = format!("{data:#}");
    app.wait_until("complete JSON copied", Duration::from_secs(2), |screen| {
        screen.clipboard() == Some(expected.as_str())
    })
    .unwrap();
}

#[test]
fn html_output_renders_static_content_and_copies_the_original_source() {
    let html = [
        "<h2>Sales &amp; costs</h2>\n",
        "<p><strong>Summary</strong></p>",
        "<table><tr><th>Period</th></tr><tr><td>April</td></tr></table>",
        r#"<p><a href="https://example.invalid/">Details</a> <img src="https://example.invalid/pixel" alt="Chart"></p>"#,
        "<style>secret-style</style><script>secret-script</script>",
        "<iframe>secret-frame</iframe><p hidden>secret-paragraph</p>",
    ];
    let mut doc = Document::blank();
    doc.cells[0].outputs.push(Output::new(json!({
        "output_type":"display_data", "metadata":{},
        "data":{"text/html":html, "text/plain":"plain fallback"}
    })));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("html.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:Sales & costs").unwrap();
    assert!(app.shows("Summary") && app.shows("April") && app.shows("Details Chart"));
    assert!(!app.shows("plain fallback"));
    assert!(!app.screen().texts().iter().any(|s| s.contains("secret-")));
    app.hover("id:copy-output").unwrap();
    app.press("id:copy-output").unwrap();
    let source = html.concat();
    app.wait_until("HTML copied", Duration::from_secs(2), |screen| {
        screen.clipboard() == Some(source.as_str())
    })
    .unwrap();
}

#[test]
fn html_without_static_content_falls_back_to_json_before_plain_text() {
    let data = json!({
        "text/html": "<script></script>",
        "application/json": {"items": 42},
        "text/plain": "plain fallback"
    });
    let (app, _tmp) = open_media(data, "id:json-branch-[]");
    assert!(app.shows(r#""items": 42"#));
    assert!(!app.shows("plain fallback"));

    let data = json!({"text/html": "<script></script>", "application/json": null});
    let (_app, _tmp) = open_media(data, "text:JSON: null");
}

#[test]
fn markdown_output_renders_math_and_copies_the_original_markup() {
    let lines = [
        "## Results\n\n",
        "Compare $x^2$ with `$y^2$`.\n\n",
        "$$\n",
        "\\frac{1}{2}\n",
        "$$",
    ];
    let mut doc = Document::blank();
    doc.cells[0].outputs.push(Output::new(json!({
        "output_type":"display_data", "metadata":{},
        "data":{"text/markdown":lines, "text/plain":"plain fallback"}
    })));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("markdown.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:Results").unwrap();
    app.wait_for("label:x^2").unwrap();
    app.wait_for(r"label:\frac{1}{2}").unwrap();
    assert!(app.screen().texts().iter().any(|s| s.contains("$y^2$")));
    assert!(!app.shows("plain fallback"));
    app.hover("id:copy-output").unwrap();
    app.press("id:copy-output").unwrap();
    let source = lines.concat();
    app.wait_until("Markdown copied", Duration::from_secs(2), |screen| {
        screen.clipboard() == Some(source.as_str())
    })
    .unwrap();
}

#[test]
fn latex_output_typesets_sympy_results_and_copies_the_source() {
    let source = r"$\displaystyle \frac{1}{2}$";
    let mut doc = Document::blank();
    doc.cells[0].outputs.push(Output::new(json!({
        "output_type":"execute_result", "execution_count":1, "metadata":{},
        "data":{"text/latex":source, "text/plain":"1/2"}
    })));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("formula.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for(r"label:\displaystyle \frac{1}{2}").unwrap();
    assert!(!app.shows("1/2"));
    app.hover("id:copy-output").unwrap();
    app.press("id:copy-output").unwrap();
    app.wait_until("LaTeX copied", Duration::from_secs(2), |screen| {
        screen.clipboard() == Some(source)
    })
    .unwrap();
}

#[test]
fn latex_display_data_accepts_bare_and_delimited_math_and_shows_invalid_tex() {
    let mut doc = Document::blank();
    doc.cells[0].outputs = [
        json!(r"\sqrt{x}"),
        json!(["$$\n", "x^2\n", "$$"]),
        json!(r"\[ y^2 \]"),
        json!(r"\( z^2 \)"),
        json!(r"\frac{1}{"),
    ]
    .map(|source| {
        Output::new(json!({
            "output_type":"display_data", "metadata":{}, "data":{"text/latex":source}
        }))
    })
    .into();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("formulas.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for(r"text:\frac{1}{").unwrap();
    for tex in [r"\sqrt{x}", "x^2", "y^2", "z^2"] {
        assert_eq!(app.screen().count(&format!("label:{tex}")).unwrap(), 1);
    }
}

#[test]
fn invalid_images_fall_back_to_text_after_background_validation() {
    let mut doc = Document::blank();
    doc.cells[0].outputs.push(Output::new(json!({
        "output_type": "display_data", "metadata": {},
        "data": {"image/svg+xml":"<svg><broken></svg>", "image/png":"invalid!", "text/plain":"Figure description"}
    })));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("image.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:Figure description").unwrap();
}

#[test]
fn copy_output_includes_unmounted_lines() {
    let mut app = start();
    app.press("id:stream").unwrap();
    app.wait_for("id:output-1").unwrap();
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("record-239"))
    );
    app.hover("id:copy-output").unwrap();
    app.press("id:copy-output").unwrap();
    let expected = numbered_lines(240);
    app.wait_until("all lines copied", Duration::from_secs(2), |screen| {
        screen.clipboard() == Some(expected.as_str())
    })
    .unwrap();
}

#[test]
fn long_output_recycles_blocks_on_the_notebook_scroll_axis() {
    let mut app = start();
    app.press("id:stream").unwrap();
    app.wait_for("id:output-1").unwrap();
    let mounted =
        |app: &Headless, value: &str| app.screen().texts().iter().any(|s| s.contains(value));
    assert!(mounted(&app, "record-000"));
    assert!(!mounted(&app, "record-239"));
    app.press("id:halfway").unwrap();
    assert!(mounted(&app, "record-120"));
    app.press("id:bottom").unwrap();
    assert!(mounted(&app, "record-239"));
    assert!(mounted(&app, "# Reconstruct"));
    app.press("id:first").unwrap();
    assert!(mounted(&app, "record-000"));
    assert!(!mounted(&app, "record-239"));
}

#[test]
fn folding_outputs_unmounts_content_and_follows_cell_identity() {
    let mut app = start();
    app.press("id:stream").unwrap();
    app.wait_for("id:output-1").unwrap();
    app.press("id:toggle-output-1").unwrap();
    app.wait_for("text:Output hidden").unwrap();
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("record-000"))
    );
    app.press_key("alt+down").unwrap();
    app.press("id:last").unwrap();
    app.press("id:first").unwrap();
    app.wait_for("text:Output hidden").unwrap();
    app.press("id:toggle-output-1").unwrap();
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("record-000"))
    );
}

#[test]
fn html_charts_open_without_placeholder_text() {
    let chart = |id: &str| {
        format!(
            r#"<div id="{id}"></div><script>Plotly.newPlot("{id}", [{{"y":[1]}}], {{}})</script>"#
        )
    };
    let label = "<IPython.core.display.HTML object>";
    let (app, _tmp) = open_media(
        json!({"text/html":chart("a"), "text/plain":label}),
        "text:Open interactive Plotly chart ↗",
    );
    assert!(!app.shows(label) && !app.shows("No static HTML preview available."));

    let html = format!("<h2>Sales</h2>{}{}", chart("a"), chart("b"));
    let (mut app, _tmp) = open_media(
        json!({"text/html":html, "text/plain":label}),
        "text:Open interactive Plotly chart 2 ↗",
    );
    assert!(app.shows("Open interactive Plotly chart 1 ↗"));
    app.wait_for("text:Sales").unwrap();
    assert!(!app.shows(label));
}

#[test]
fn html_with_many_charts_limits_buttons_and_says_so() {
    let html = format!(
        "<script>{}</script>",
        "Plotly.newPlot('a',[],{});".repeat(10_000)
    );
    let (app, _tmp) = open_media(json!({"text/html":html}), "id:plots-truncated");
    assert_eq!(app.screen().count("id:view-plot").unwrap(), 24);
    assert!(app.shows("Only the first 24 charts in this output are available."));
}

#[test]
fn large_scripts_do_not_hide_static_html_and_copies_keep_them() {
    let html = format!("<h2>Sales</h2><script>{}</script>", "x".repeat(100_000));
    let (mut app, _tmp) = open_media(json!({"text/html":html}), "text:Sales");
    app.hover("id:copy-output").unwrap();
    app.press("id:copy-output").unwrap();
    app.wait_until("complete HTML copied", Duration::from_secs(2), |screen| {
        screen.clipboard() == Some(html.as_str())
    })
    .unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel and plotly"]
fn plotly_html_exports_open_as_charts() {
    let mut doc = Document::blank();
    doc.cells[0].edit(
        r#"import plotly.graph_objects as go
from IPython.display import HTML, display
figure = go.Figure(go.Scatter(y=[1, 2]), frames=[go.Frame(data=[go.Scatter(y=[3, 4])])])
display(HTML("<h2>Sales</h2>" + figure.to_html(full_html=False)))
HTML(figure.to_html(include_plotlyjs="cdn", post_script='// Plotly.newPlot("example", [], {})'))"#,
    );
    let (mut app, _tmp) = open_python_notebook(doc);
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(40))
        .unwrap();
    app.wait_until("both charts", Duration::from_secs(20), |screen| {
        screen
            .count("text:Open interactive Plotly chart ↗")
            .unwrap()
            == 2
    })
    .unwrap();
    app.wait_for("text:Sales").unwrap();
    assert!(!app.shows("<IPython.core.display.HTML object>"));
}
