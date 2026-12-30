use super::*;

#[component]
fn TableWindow() -> impl IntoElement {
    desktop::window().id("main").content(|| {
        crate::ui::table::render(std::sync::Arc::new(marius::notebook::Table {
            original_shape: None,
            columns: vec!["Name".into(), "Count".into()],
            rows: vec![
                vec!["Saturn".into(), "10".into()],
                vec!["Earth".into(), "2".into()],
            ],
        }))
    })
}

#[test]
fn table_filters_the_displayed_rows() {
    let mut app = Headless::start(EngineConfig::new(Root::of::<TableWindow>())).unwrap();
    app.wait_for("text:2 / 2 rows").unwrap();
    app.press("id:sort-1").unwrap();
    app.wait_for("text:Count ↑").unwrap();
    app.type_text("id:filter", "sat").unwrap();
    app.wait_for("text:1 / 2 rows").unwrap();
    assert!(app.shows("Saturn"));
    assert!(!app.shows("Earth"));
}

#[test]
fn inline_table_scrolls_and_expands_without_losing_the_column_or_the_output() {
    let mut doc = Document::blank();
    let fields = (0..30)
        .map(|i| json!({"name":format!("col{i}")}))
        .collect::<Vec<_>>();
    let records = (0..2000)
        .map(|i| json!({"col0":format!("row-{i}"), "col29":format!("last-{i}")}))
        .collect::<Vec<_>>();
    doc.cells[0].outputs.push(Output::new(
        json!({"output_type":"display_data","metadata":{},
        "data":{"application/vnd.dataresource+json":{"schema":{"fields":fields},"data":records},
        "text/plain":"fallback text"}}),
    ));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("frame.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("id:inline-table").unwrap();
    app.press("id:cell-actions").unwrap();
    app.choose_menu_item("Collapse output").unwrap();
    app.wait_for("text:Output hidden").unwrap();
    app.press_key("mod+shift+p").unwrap();
    app.wait_for("id:palette").unwrap();
    for key in ["s", "h", "o", "w"] {
        app.press_key(key).unwrap();
    }
    app.wait_for("text:Show output").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("id:inline-table").unwrap();
    assert!(app.shows("row-7") && app.shows("col5"));
    assert!(!app.shows("row-8") && !app.shows("col29") && !app.shows("fallback text"));
    app.hover("id:copy-output").unwrap();
    app.press("id:copy-output").unwrap();
    app.wait_until("table copied", Duration::from_secs(2), |screen| {
        screen.clipboard().is_some()
    })
    .unwrap();
    let copied = app.screen().clipboard().unwrap();
    assert!(copied.starts_with("col0\tcol1\t"));
    assert_eq!(copied.lines().count(), 2001);
    assert!(copied.ends_with("\tlast-1999"));
    let bounds = |app: &Headless, selector| app.screen().layout(selector).unwrap().unwrap().bounds;
    let before = bounds(&app, "id:inline-table");
    app.wait_for("id:table-right").unwrap();
    app.wheel("id:inline-table", Point::new(px(4500.0), px(0.0)))
        .unwrap();
    app.wait_for("text:last-7").unwrap();
    let heading = bounds(&app, "text:col29");
    assert_eq!(heading.origin.x, bounds(&app, "text:last-7").origin.x);
    app.press("id:table-more").unwrap();
    app.wait_for("text:24 of 2000 rows  ×  30 columns").unwrap();
    assert!(bounds(&app, "id:inline-table").size.height > before.size.height);
    assert_eq!(bounds(&app, "text:col29").origin.x, heading.origin.x);
    app.wheel("id:inline-table", Point::new(px(0.0), px(380.0)))
        .unwrap();
    app.wait_for("text:last-23").unwrap();
    assert!(!app.shows("last-24"));
    app.press("id:table-less").unwrap();
    app.wait_for("text:8 of 2000 rows  ×  30 columns").unwrap();
    assert_eq!(bounds(&app, "id:inline-table").size, before.size);
    assert!(!app.shows("last-23"));
    app.press("id:view-table").unwrap();
    app.wait_for("text:2000 / 2000 rows").unwrap();
}

#[test]
fn partial_dataframe_reports_shape_in_both_views() {
    let mut doc = Document::blank();
    let html = r#"<table class="dataframe"><thead><tr><th></th><th>A</th></tr></thead>
        <tbody><tr><th>0</th><td>1</td></tr>
        <tr><th>...</th><td>...</td></tr>
        <tr><th>99</th><td>42</td></tr></tbody></table><p>100 rows × 1 columns</p>"#;
    doc.cells[0].outputs.push(Output::new(json!({
        "output_type":"display_data","metadata":{},"data":{"text/html":html}
    })));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("partial.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    let notice = "text:Partial output · Original shape 100 × 1";
    app.wait_for(notice).unwrap();
    app.wait_for("text:2 rows  ×  2 columns").unwrap();
    app.press("id:view-table").unwrap();
    app.wait_for("text:2 / 2 rows").unwrap();
    app.wait_for(notice).unwrap();
}

#[test]
fn html_table_keeps_the_index_and_remembers_expansion_when_folded() {
    check_html_index(None);
    check_html_index(Some("Station"));
}

fn check_html_index(name: Option<&str>) {
    let header = (1..=14)
        .map(|n| format!("<th>Month-{n}</th>"))
        .collect::<String>();
    let rows = (1..=10)
        .map(|n| format!("<tr><th>{n}</th>{}</tr>", "<td>42</td>".repeat(14)))
        .collect::<String>();
    let index_header = name
        .map(|label| format!("<tr><th>{label}</th>{}</tr>", "<th></th>".repeat(14)))
        .unwrap_or_default();
    let markup = format!(
        r#"<table class="dataframe"><thead><tr><th></th>{header}</tr>{index_header}</thead><tbody>{rows}</tbody></table>"#
    );
    let mut doc = Document::blank();
    doc.cells[0].outputs.push(Output::new(
        json!({"output_type":"display_data","metadata":{}, "data":{"text/html":[markup], "text/plain":"plain fallback"}}),
    ));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("months.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("id:table-right").unwrap();
    let x = |app: &Headless, selector| {
        app.screen()
            .layout(selector)
            .unwrap()
            .unwrap()
            .bounds
            .origin
            .x
    };
    assert!(!app.shows("plain fallback"));
    let label = if name.is_some() {
        "text:Station"
    } else {
        "text:Index"
    };
    let index = x(&app, label);
    let first = x(&app, "text:Month-1");
    app.press("id:table-right").unwrap();
    app.wait_for("text:Month-14").unwrap();
    assert_eq!(x(&app, label), index);
    assert!(x(&app, "text:Month-1") < first);
    app.press("id:table-left").unwrap();
    assert_eq!(x(&app, "text:Month-1"), first);
    app.press("id:table-more").unwrap();
    app.wait_for("text:10 rows  ×  15 columns").unwrap();
    assert_eq!(app.screen().count("id:table-more").unwrap(), 0);
    app.press("id:toggle-output-1").unwrap();
    app.wait_for("text:Output hidden").unwrap();
    app.press("id:show-output").unwrap();
    app.wait_for("text:10 rows  ×  15 columns").unwrap();
    app.press("id:table-less").unwrap();
    app.wait_for("text:8 of 10 rows  ×  15 columns").unwrap();
}

#[test]
fn html_prose_does_not_advertise_a_table_viewer() {
    let (app, _tmp) = open_media(
        json!({"text/html":"<p>Inspect this dataframe</p>"}),
        "text:Inspect this dataframe",
    );
    assert_eq!(app.screen().count("id:view-table").unwrap(), 0);
}
