use super::*;

#[test]
fn jump_recycles_rows_and_keeps_outputs_with_their_cells() {
    let mut app = start();
    assert_eq!(app.screen().count("id:cell-500").unwrap(), 0);
    app.press("id:middle").unwrap();
    app.wait_for("id:cell-500").unwrap();
    assert_eq!(app.screen().count("id:output-500").unwrap(), 0);
    app.press("id:long").unwrap();
    app.wait_for("id:output-500").unwrap();
    let height = |app: &Headless| {
        let layout = app.screen().layout("id:output-500").unwrap().unwrap();
        layout.bounds.size.height
    };
    let output_height = height(&app);
    app.press("id:last").unwrap();
    app.wait_for("id:cell-1000").unwrap();
    app.press("id:middle").unwrap();
    app.wait_for("id:output-500").unwrap();
    assert_eq!(height(&app), output_height);
    app.press("id:cell-actions").unwrap();
    app.choose_menu_item("Clear cell output").unwrap();
    app.wait_for_gone("id:output-500", Duration::from_secs(1))
        .unwrap();
}

#[test]
fn edits_survive_recycling_and_history_stays_local() {
    let mut app = start();
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    app.type_text("id:editor", "unique_marker").unwrap();
    app.press_key("escape").unwrap();
    app.press_key("down").unwrap();
    app.wait_for_gone("id:editor", Duration::from_secs(1))
        .unwrap();
    app.press_key("mod+z").unwrap();
    app.press("id:last").unwrap();
    app.wait_for("id:cell-1000").unwrap();
    app.press("id:first").unwrap();
    app.wait_for("id:cell-1").unwrap();
    // The previous diagnostic may still quote the identifier until the next check.
    let edited = "text:unique_markerimport math";
    app.wait_for(edited).unwrap();
    app.press_key("mod+z").unwrap();
    app.wait_for("text:unique_markeimport math").unwrap();
    app.press_key("mod+shift+z").unwrap();
    app.wait_for(edited).unwrap();
}

#[test]
fn output_growth_above_the_viewport_preserves_the_anchor() {
    let mut app = start();
    app.scroll("id:notebook", px(360.0)).unwrap();
    let top = |app: &Headless, selector| {
        let layout = app.screen().layout(selector).unwrap().unwrap();
        layout.bounds.origin.y.0
    };
    assert!(top(&app, "id:cell-1") < 0.0);
    let before = top(&app, "id:cell-6");
    assert!((56.0..744.0).contains(&before));
    app.press("id:short").unwrap();
    app.wait_for("id:output-1").unwrap();
    assert!((top(&app, "id:cell-6") - before).abs() < 1.0);
    app.press("id:long").unwrap();
    assert!((top(&app, "id:cell-6") - before).abs() < 1.0);
}

#[test]
fn code_preview_highlights_keywords_without_mounting_an_editor() {
    let mut app = start();
    app.wait_until("Python syntax colors", Duration::from_secs(5), |screen| {
        let Ok(keyword) = screen.span_style("text:import") else {
            return false;
        };
        let Ok(name) = screen.span_style("text:math") else {
            return false;
        };
        keyword.color != name.color
    })
    .unwrap();
    assert_eq!(app.screen().count("id:editor").unwrap(), 0);
    let height = |app: &Headless| {
        app.screen()
            .layout("id:cell-1")
            .unwrap()
            .unwrap()
            .bounds
            .size
            .height
    };
    let preview = height(&app);
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    assert_eq!(height(&app), preview);
}

#[test]
fn long_source_opens_as_one_editor_after_recycling() {
    let mut app = start();
    app.press("id:source").unwrap();
    app.wait_for("id:source-750").unwrap();
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("record-239"))
    );
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    app.type_text("id:editor", "x").unwrap();
    app.press_key("escape").unwrap();
    app.press("id:first").unwrap();
    app.press("id:source").unwrap();
    let edited = |app: &Headless| {
        app.screen()
            .texts()
            .iter()
            .any(|s| s.starts_with("xrecord-000"))
    };
    assert!(edited(&app));
    app.press_key("mod+z").unwrap();
    assert!(!edited(&app));
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|s| s.starts_with("record-000"))
    );
}

#[test]
fn cell_controls_follow_selection_without_moving_sources_at_minimum_width() {
    let mut app = launch(Root::of::<crate::ui::App>());
    app.set_viewport(Size::new(px(760.0), px(420.0))).unwrap();
    let bounds = |app: &Headless, selector| app.screen().layout(selector).unwrap().unwrap().bounds;
    let header =
        |app: &Headless| ["id:run-all", "id:restart", "id:commands"].map(|id| bounds(app, id));
    let before = header(&app);
    let check = |app: &Headless, cell, code| {
        assert_eq!(header(app), before);
        assert_eq!(app.screen().count("id:kind").unwrap(), 1);
        assert_eq!(app.screen().count("id:run").unwrap(), usize::from(code));
        let source = bounds(app, cell);
        let kind = bounds(app, "id:kind");
        let actions = bounds(app, "id:cell-actions");
        assert!(kind.origin.x > source.origin.x + source.size.width / 2.0);
        assert!(actions.origin.x + actions.size.width <= source.origin.x + source.size.width);
        assert!(kind.origin.y + kind.size.height <= source.origin.y);
        assert!(source.origin.y - kind.origin.y <= px(34.0));
    };
    check(&app, "id:cell-1", true);
    app.press("id:add-code-after-1").unwrap();
    app.wait_for("id:editor").unwrap();
    check(&app, "id:cell-2", true);
    app.press_key("escape").unwrap();
    let positions = |app: &Headless| ["id:cell-1", "id:cell-2"].map(|id| bounds(app, id));
    let original = positions(&app);
    app.press_key("up").unwrap();
    check(&app, "id:cell-1", true);
    assert_eq!(positions(&app), original);
    for kind in ["Markdown", "Raw", "Code"] {
        app.press("id:kind").unwrap();
        app.choose_menu_item(kind).unwrap();
        assert!(app.shows(kind));
        check(&app, "id:cell-1", kind == "Code");
    }
    app.press("id:insert-after-1").unwrap();
    app.choose_menu_item("Markdown").unwrap();
    app.wait_for("id:editor").unwrap();
    check(&app, "id:cell-3", false);
    assert!(app.shows("Cell 2 of 3"));
    app.press_key("escape").unwrap();
    app.wait_for("text:Write Markdown…").unwrap();
}

#[test]
fn command_text_and_keyboard_highlight_follow_both_appearances() {
    use crate::ui::theme;
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let mut config =
            EngineConfig::new(Root::of::<crate::ui::App>().tokens(crate::ui::tokens()));
        config.viewport = Size::new(px(760.0), px(420.0));
        config.environment.color_scheme = scheme;
        let mut app = Headless::start(config).unwrap();
        let color = |role: AdaptiveColor| {
            if scheme == ColorScheme::Dark {
                role.dark
            } else {
                role.light
            }
        };
        app.wait_for("id:commands").unwrap();
        app.press("id:commands").unwrap();
        app.wait_for("text:Run cell").unwrap();
        let bounds = |selector| app.screen().layout(selector).unwrap().unwrap().bounds;
        assert!(bounds("text:Execution").origin.x < bounds("id:command-label-run").origin.x);
        let center = |selector| {
            let bounds = bounds(selector);
            bounds.origin.y.0 + bounds.size.height.0 / 2.0
        };
        for selector in ["id:command-label-run", "id:command-keys-run"] {
            let offset = center(selector) - center("role:option[Run cell]");
            assert!(offset.abs() <= 1.0, "{selector} offset {offset}");
        }
        let background = |app: &Headless, selector| {
            app.screen()
                .view_style(selector)
                .unwrap()
                .unwrap()
                .background_color
        };
        let foreground =
            |app: &Headless, selector| app.screen().span_style(selector).unwrap().color;
        assert_eq!(
            foreground(&app, "text:Run cell and advance"),
            color(theme::TEXT).into()
        );
        assert_eq!(
            foreground(&app, "text:Execution"),
            color(theme::ACCENT).into()
        );
        assert_eq!(
            foreground(&app, "text:Run all cells"),
            color(theme::TEXT_SECONDARY).into()
        );
        assert_eq!(
            background(&app, "id:command-panel"),
            Some(u32::from(Rgba::from(color(theme::POPOVER))))
        );
        assert_eq!(
            background(&app, "role:option[Run cell]"),
            Some(u32::from(Rgba::from(color(theme::SELECTION))))
        );
        app.press_key("down").unwrap();
        assert_eq!(
            background(&app, "role:option[Run cell and advance]"),
            Some(u32::from(Rgba::from(color(theme::SELECTION))))
        );
        let height = |app: &Headless| {
            app.screen()
                .layout("id:command-panel")
                .unwrap()
                .unwrap()
                .bounds
                .size
                .height
        };
        let full = height(&app);
        assert!(full > px(250.0) && full <= px(332.0), "{full:?}");
        for key in ["t", "h", "e", "m", "e"] {
            app.press_key(key).unwrap();
        }
        app.wait_for("text:Use system appearance").unwrap();
        assert!(height(&app) < full);
        app.press_key("z").unwrap();
        app.wait_for("text:No matching commands").unwrap();
        assert_eq!(
            foreground(&app, "text:No matching commands"),
            color(theme::TEXT_SECONDARY).into()
        );
    }
}

#[test]
fn selection_bar_tracks_the_straight_edge_and_gives_way_to_the_editor_border() {
    let mut app = start();
    let check_bar = |app: &Headless, id| {
        let screen = app.screen();
        assert_eq!(screen.count("id:cell-selection").unwrap(), 1);
        let cell = screen.layout(id).unwrap().unwrap().bounds;
        let radius = screen.view_style(id).unwrap().unwrap().corner_radii[0];
        let bar = screen.layout("id:cell-selection").unwrap().unwrap().bounds;
        assert_eq!(bar.origin.x + bar.size.width + px(5.0), cell.origin.x);
        assert_eq!(bar.origin.y, cell.origin.y + radius);
        assert_eq!(bar.size.height + radius * 2.0, cell.size.height);
    };
    check_bar(&app, "id:cell-1");
    let accent = app
        .screen()
        .view_style("id:cell-selection")
        .unwrap()
        .unwrap()
        .background_color
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    assert_eq!(app.screen().count("id:cell-selection").unwrap(), 0);
    let editor = app.screen().view_style("id:cell-1").unwrap().unwrap();
    assert_eq!(editor.border_colors, [accent; 4]);
    app.press_key("escape").unwrap();
    check_bar(&app, "id:cell-1");
    app.press("id:gutter-3").unwrap();
    check_bar(&app, "id:cell-3");
}

#[test]
fn split_button_follows_output_and_inserts_at_the_hovered_gap_in_both_appearances() {
    use crate::ui::theme;
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let mut config = EngineConfig::new(Root::of::<LargeNotebook>().tokens(crate::ui::tokens()));
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = Size::new(px(760.0), px(420.0));
        config.environment.color_scheme = scheme;
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:short").unwrap();
        app.press("id:short").unwrap();
        app.wait_for("id:output-1").unwrap();
        let fill = match scheme {
            ColorScheme::Dark => theme::SELECTION.dark,
            _ => theme::SELECTION.light,
        };
        let screen = app.screen();
        let split = screen.view_style("id:split-after-1").unwrap().unwrap();
        assert_eq!(split.background_color, Some(u32::from(Rgba::from(fill))));
        assert_eq!(screen.count("text:Run").unwrap(), 0);
        let bounds = |id| screen.layout(id).unwrap().unwrap().bounds;
        let output = bounds("id:output-1");
        let plus = bounds("id:add-code-after-1");
        let arrow = bounds("id:insert-after-1");
        assert!(output.origin.y + output.size.height <= plus.origin.y);
        assert!(plus.origin.x + plus.size.width <= arrow.origin.x);
        assert!(arrow.origin.y + arrow.size.height <= bounds("id:cell-2").origin.y);

        app.hover("id:add-code-after-2").unwrap();
        app.press("id:add-code-after-2").unwrap();
        app.wait_for("id:editor").unwrap();
        assert!(app.shows("Cell 3 of 1001"));
        assert!(app.shows("Code"));
    }
}

#[test]
fn hover_insertion_preserves_layout_and_targets_the_gap_after_recycling() {
    let mut app = start();
    let opacity = |app: &Headless, selector| {
        app.screen()
            .view_style(selector)
            .unwrap()
            .unwrap()
            .effective_opacity
    };
    let bounds = |app: &Headless, selector| app.screen().layout(selector).unwrap().unwrap().bounds;
    let before = bounds(&app, "id:cell-2");
    assert_eq!(opacity(&app, "id:gap-after-1"), 1.0);
    assert_eq!(opacity(&app, "id:gap-after-2"), 0.0);
    app.hover("id:add-code-after-2").unwrap();
    assert_eq!(opacity(&app, "id:gap-after-2"), 1.0);
    assert_eq!(bounds(&app, "id:cell-2"), before);
    app.hover("id:source-2").unwrap();
    assert_eq!(opacity(&app, "id:gap-after-2"), 0.0);
    app.press_key("down").unwrap();
    assert_eq!(opacity(&app, "id:gap-after-1"), 0.0);
    assert_eq!(opacity(&app, "id:gap-after-2"), 1.0);
    app.press("id:middle").unwrap();
    app.wait_for("id:insert-after-501").unwrap();
    app.hover("id:insert-after-501").unwrap();
    app.press("id:insert-after-501").unwrap();
    app.choose_menu_item("Markdown").unwrap();
    app.wait_for("id:editor").unwrap();
    assert!(app.shows("Cell 502 of 1001"));
    assert!(app.shows("Markdown"));
    app.press_key("escape").unwrap();
    app.press("id:first").unwrap();
    app.wait_for("id:insert-after-0").unwrap();
    app.hover("id:insert-after-0").unwrap();
    app.press("id:insert-after-0").unwrap();
    app.choose_menu_item("Raw").unwrap();
    app.wait_for("id:editor").unwrap();
    assert!(app.shows("Cell 1 of 1002"));
    assert!(app.shows("Raw"));
}

#[cfg(unix)]
#[test]
#[ignore = "requires staged Marius editor tools and MARIUS_TEST_PYTHON"]
fn compact_footer_preserves_edit_mode_with_many_diagnostics() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("research-data-science-python/bin");
    std::fs::create_dir_all(&dir).unwrap();
    let python = dir.join("python");
    std::os::unix::fs::symlink(std::env::var_os("MARIUS_TEST_PYTHON").unwrap(), &python).unwrap();
    let path = tmp.path().join("notes.ipynb");
    let mut doc = Document::blank();
    doc.cells = (1..=120)
        .map(|i| {
            Cell::new(
                CellId(i),
                format!("import os as os{i}\nx{i}: int = 'a'"),
                Kind::Code,
            )
        })
        .collect();
    doc.save(path.clone()).unwrap();
    let mut app = launch(crate::root());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:notes.ipynb").unwrap();
    app.on_open_dialog(vec![python]).unwrap();
    app.press("id:environment").unwrap();
    app.choose_menu_item("Choose Python executable…").unwrap();
    app.wait_for("text:Python · research-data-scienc").unwrap();
    app.wait_for("id:diagnostics").unwrap();
    app.set_viewport(Size::new(px(760.0), px(420.0))).unwrap();
    app.press_key("shift+g").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:Edit").unwrap();
    let mut end = px(0.0);
    for id in [
        "contents",
        "editor-mode",
        "diagnostics",
        "tools",
        "environment",
        "kernel-status",
    ] {
        let bounds = app
            .screen()
            .layout(&format!("id:{id}"))
            .unwrap()
            .unwrap()
            .bounds;
        assert!(
            bounds.origin.x >= end && bounds.size.width > px(0.0),
            "{id}: {bounds:?}"
        );
        end = bounds.origin.x + bounds.size.width;
    }
    assert!(end <= px(760.0), "{end:?}");
    app.set_viewport(Size::new(px(980.0), px(780.0))).unwrap();
    app.wait_for("text:Edit   ·   Ln 1, Col 1").unwrap();
}
