use super::*;

#[test]
fn outline_keeps_the_footer_and_scrolls_to_recycled_cells_in_both_appearances() {
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let mut config =
            EngineConfig::new(Root::of::<OutlineNotebook>().tokens(crate::ui::tokens()));
        config.viewport = Size::new(px(760.0), px(420.0));
        config.environment.color_scheme = scheme;
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:contents").unwrap();
        let bounds = |app: &Headless, id| app.screen().layout(id).unwrap().unwrap().bounds;
        let before = bounds(&app, "id:notebook");
        let footer = bounds(&app, "id:contents");
        app.press("text:Cell 1 of 120").unwrap();
        app.wait_for("id:heading-3").unwrap();
        assert!(!app.shows("Table of contents"));
        assert_eq!(app.screen().count("id:heading-4").unwrap(), 0);
        assert!(app.shows("売上 analysis"));
        let panel = bounds(&app, "id:contents-popup");
        assert_eq!(panel.origin.x, footer.origin.x);
        assert!(panel.origin.y + panel.size.height <= footer.origin.y);
        assert_eq!(bounds(&app, "id:notebook"), before);
        let fill = match scheme {
            ColorScheme::Dark => crate::ui::theme::SELECTION.dark,
            _ => crate::ui::theme::SELECTION.light,
        };
        assert_eq!(
            app.screen()
                .view_style("id:heading-0")
                .unwrap()
                .unwrap()
                .background_color,
            Some(u32::from(Rgba::from(fill)))
        );
        app.press("id:heading-2").unwrap();
        app.wait_for("id:cell-90").unwrap();
        assert!(app.shows("Cell 90 of 120"));
        assert_eq!(app.screen().count("id:contents-popup").unwrap(), 0);
        app.press("id:contents").unwrap();
        app.press("id:contents-pin").unwrap();
        app.wait_for("id:contents-sidebar").unwrap();
        assert!(!app.shows("Table of contents"));
        assert!(bounds(&app, "id:notebook").origin.x > before.origin.x);
        assert_eq!(bounds(&app, "id:contents").origin.x, footer.origin.x);
        app.press("id:heading-3").unwrap();
        app.wait_for("id:cell-120").unwrap();
        app.wait_for("id:current-heading-3").unwrap();
        assert!(app.shows("Cell 120 of 120"));
        app.press("id:heading-0").unwrap();
        app.wait_for("id:cell-1").unwrap();
        app.press("id:contents-pin").unwrap();
        app.wait_for("id:contents-popup").unwrap();
        app.press("id:contents-close").unwrap();
        assert_eq!(bounds(&app, "id:notebook"), before);
    }
}

#[component]
fn LongOutline() -> impl IntoElement {
    desktop::window().id("main").content(|| {
        let mut doc = Document::blank();
        doc.cells = (1..=100)
            .map(|i| Cell::new(CellId(i), format!("# Chapter {i}"), Kind::Markdown))
            .collect();
        let body = "売上 📈\n\n".repeat(75);
        doc.cells.push(Cell::new(
            CellId(101),
            format!("# Appendix\n\n{body}## Final details\n\n{body}"),
            Kind::Markdown,
        ));
        crate::ui::workspace(crate::ui::files::Windows::new(), doc)
    })
}

#[test]
fn pinned_outline_tracks_scrolling_independently_of_selection() {
    let mut app = launch(Root::of::<LongOutline>());
    app.press("id:contents").unwrap();
    app.wait_for("id:heading-0").unwrap();
    app.press("id:contents-pin").unwrap();
    app.wait_for("id:current-heading-0").unwrap();
    // Keep the selection visible while scrolling back past it.
    app.press("id:heading-4").unwrap();
    app.wait_for("id:current-heading-4").unwrap();
    let y = |app: &Headless, id| app.screen().layout(id).unwrap().unwrap().bounds.origin.y;
    let delta = y(&app, "id:cell-3") - y(&app, "id:cell-5");
    app.wheel("id:notebook", Point::new(px(0.0), delta + px(12.0)))
        .unwrap();
    app.wait_for("id:current-heading-2").unwrap();
    assert!(app.shows("Cell 5 of 101"));
    app.wheel("id:notebook", Point::new(px(0.0), px(5000.0)))
        .unwrap();
    app.wait_until("outline scrolled", Duration::from_secs(2), |screen| {
        (25..90).any(|i| screen.count(&format!("id:current-heading-{i}")).unwrap() > 0)
    })
    .unwrap();
    assert!(app.shows("Cell 5 of 101"));
    app.wheel("id:notebook", Point::new(px(0.0), px(-8000.0)))
        .unwrap();
    app.wait_for("id:current-heading-0").unwrap();
}

#[test]
fn pinned_outline_tracks_sections_in_one_markdown_cell() {
    let mut app = launch(Root::of::<LongOutline>());
    app.press_key("shift+g").unwrap();
    app.wait_for("id:cell-101").unwrap();
    app.press("id:contents").unwrap();
    app.wait_for("id:heading-101").unwrap();
    app.press("id:contents-pin").unwrap();
    app.wait_for("id:heading-101").unwrap();
    app.press("id:heading-101").unwrap();
    app.wait_for("id:current-heading-101").unwrap();
    app.wheel("id:notebook", Point::new(px(0.0), px(-300.0)))
        .unwrap();
    app.wait_for("id:current-heading-100").unwrap();
    app.wheel("id:notebook", Point::new(px(0.0), px(500.0)))
        .unwrap();
    app.wait_for("id:current-heading-101").unwrap();
    assert!(app.shows("Cell 101 of 101"));
}

#[test]
fn long_outline_reveals_the_current_item_and_a_heading_inside_a_recycled_cell() {
    let mut app = launch(Root::of::<LongOutline>());
    app.set_viewport(Size::new(px(760.0), px(420.0))).unwrap();
    app.press_key("shift+g").unwrap();
    app.wait_for("id:cell-101").unwrap();
    app.press("id:contents").unwrap();
    app.wait_for("id:heading-101").unwrap();
    let y = |app: &Headless, id| app.screen().layout(id).unwrap().unwrap().bounds.origin.y;
    assert!(y(&app, "id:heading-101") < y(&app, "id:contents"));
    app.press("id:heading-101").unwrap();
    app.idle(Duration::from_millis(50)).unwrap();
    let target = y(&app, "text:Final details");
    assert!(
        target >= y(&app, "id:notebook") && target < y(&app, "id:contents"),
        "{target:?}"
    );
    app.press("id:contents").unwrap();
    app.wait_for("id:heading-101").unwrap();
    assert!(y(&app, "id:heading-101") < y(&app, "id:contents"));
    app.press_key("escape").unwrap();
    app.press_key("g").unwrap();
    app.wait_for("id:cell-1").unwrap();
    assert_eq!(app.screen().count("id:cell-101").unwrap(), 0);
    app.press("id:contents").unwrap();
    app.wait_for("id:heading-0").unwrap();
    app.wheel("id:contents-list", Point::new(px(0.0), px(4200.0)))
        .unwrap();
    app.wait_for("id:heading-101").unwrap();
    app.press("id:heading-101").unwrap();
    app.wait_for("id:cell-101").unwrap();
    app.idle(Duration::from_millis(50)).unwrap();
    let target = y(&app, "text:Final details");
    assert!(
        target >= y(&app, "id:notebook") && target < y(&app, "id:contents"),
        "{target:?}"
    );
}

#[test]
fn markdown_preview_typesets_inline_and_display_math_and_preserves_code() {
    let mut app = launch(Root::of::<crate::ui::App>());
    app.press("id:insert-after-1").unwrap();
    app.choose_menu_item("Markdown").unwrap();
    app.wait_for("id:editor").unwrap();
    app.type_text(
        "id:editor",
        "Compare $x^2$ with `$y^2$`.\n\n$$\n\\frac{1}{2}\n$$",
    )
    .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("label:x^2").unwrap();
    assert!(app.screen().texts().iter().any(|s| s.contains("$y^2$")));

    // NSH labels typeset formulas with their TeX. The fallback is plain code.
    let bounds = |selector| app.screen().layout(selector).unwrap().unwrap().bounds;
    let inline = bounds("label:x^2");
    let display = bounds(r"label:\frac{1}{2}");
    assert!(inline.size.width > px(0.0));
    assert!(display.size.height > inline.size.height);
    assert!(display.origin.y > inline.origin.y);
}

#[test]
fn large_markdown_preview_and_outline_follow_the_current_revision() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("large.ipynb");
    let mut doc = Document::blank();
    doc.cells[0] = Cell::new(
        CellId(1),
        format!("# Before\n\n{}", "body text ".repeat(1200)),
        Kind::Markdown,
    );
    doc.save(path.clone()).unwrap();
    let mut app = launch(crate::root());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:large.ipynb").unwrap();
    app.press("id:contents").unwrap();
    app.wait_for("id:heading-0").unwrap();
    app.press("id:contents-pin").unwrap();
    app.wait_until("heading and preview", Duration::from_secs(5), |screen| {
        screen.count("text:Before").unwrap() == 2
    })
    .unwrap();
    app.press_key("enter").unwrap();
    app.press_key("mod+a").unwrap();
    app.type_text("id:editor", "# After").unwrap();
    app.press_key("escape").unwrap();
    app.wait_until(
        "updated heading and preview",
        Duration::from_secs(5),
        |screen| screen.count("text:After").unwrap() == 2,
    )
    .unwrap();
    assert!(!app.shows("Before"));
}

#[test]
#[ignore = "measures typing with a pinned outline"]
fn outline_typing_analysis_timings() {
    use std::time::Instant;
    for size in [100, 1000, 5000] {
        let mut doc = Document::blank();
        // Exclude completion and diagnostics from the UI measurement.
        std::sync::Arc::make_mut(&mut doc.fields).insert(
            "metadata".into(),
            json!({"kernelspec":{"name":"test","language":"julia"}}),
        );
        doc.cells.extend((2..=size).map(|n| {
            if n % 5 == 0 {
                Cell::new(CellId(n), format!("## Section {n}"), Kind::Markdown)
            } else {
                Cell::new(CellId(n), format!("x{n} = {n}"), Kind::Code)
            }
        }));
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("typing.ipynb");
        doc.save(path.clone()).unwrap();
        let mut app = launch(crate::root());
        app.on_open_dialog(vec![path]).unwrap();
        app.press_key("mod+o").unwrap();
        app.wait_for("text:typing.ipynb").unwrap();
        app.press("id:contents").unwrap();
        app.wait_for("id:heading-0").unwrap();
        app.press("id:contents-pin").unwrap();
        app.wait_for("id:contents-sidebar").unwrap();
        app.press("id:source-1").unwrap();
        app.wait_for("id:editor").unwrap();
        app.press_key("x").unwrap();
        let mut samples = Vec::new();
        for _ in 0..60 {
            let start = Instant::now();
            app.press_key("x").unwrap();
            samples.push(start.elapsed());
        }
        samples.sort_unstable();
        eprintln!(
            "{size} cells with outline: median {:?}, p95 {:?}",
            samples[30], samples[56]
        );
    }
}
