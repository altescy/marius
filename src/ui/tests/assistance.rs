use super::*;

#[test]
fn diagnostics_float_without_moving_the_editor() {
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let mut config =
            EngineConfig::new(Root::of::<DiagnosticNotebook>().tokens(crate::ui::tokens()));
        config.viewport = Size::new(px(760.0), px(420.0));
        config.environment.color_scheme = scheme;
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:source-2").unwrap();
        app.press("id:source-2").unwrap();
        app.wait_for("id:editor").unwrap();
        let bounds =
            |app: &Headless, selector| app.screen().layout(selector).unwrap().unwrap().bounds;
        let before = bounds(&app, "id:editor");
        app.press("id:toggle-first").unwrap();
        app.wait_for("id:issues-1").unwrap();
        let run = bounds(&app, "id:completed-1");
        let issue = bounds(&app, "id:issues-1");
        assert!(run.origin.y + run.size.height <= issue.origin.y);
        assert_eq!(before, bounds(&app, "id:editor"));
        assert_eq!(app.screen().count("id:cell-diagnostic").unwrap(), 0);
        app.press("id:toggle-current").unwrap();
        app.wait_for("id:cell-diagnostic").unwrap();
        let panel = bounds(&app, "id:cell-diagnostic");
        let cell = bounds(&app, "id:cell-2");
        assert_eq!(panel.origin.x, cell.origin.x);
        assert_eq!(panel.size.width, cell.size.width);
        assert_eq!(panel.origin.y + panel.size.height, px(376.0));
        let bg = crate::ui::theme::POPOVER;
        let color = if scheme == ColorScheme::Dark {
            bg.dark
        } else {
            bg.light
        };
        assert_eq!(
            app.screen()
                .view_style("id:cell-diagnostic")
                .unwrap()
                .unwrap()
                .background_color,
            Some(u32::from(Rgba::from(color)))
        );
        app.press("id:toggle-first").unwrap();
        app.wait_for_gone("id:issues-1", Duration::from_secs(1))
            .unwrap();
        assert_eq!(before, bounds(&app, "id:editor"));
        app.press("id:toggle-current").unwrap();
        app.wait_for_gone("id:cell-diagnostic", Duration::from_secs(1))
            .unwrap();
        assert_eq!(before, bounds(&app, "id:editor"));

        app.press("id:source-3").unwrap();
        app.wait_for("id:editor").unwrap();
        app.press("id:toggle-current").unwrap();
        app.wait_for("id:cell-diagnostic").unwrap();
        app.press_key("down").unwrap();
        app.wait_for("text:Second line warning").unwrap();
        let lifted = bounds(&app, "id:cell-diagnostic");
        assert!(lifted.origin.y + lifted.size.height < bounds(&app, "id:editor").origin.y);
        app.scroll("id:notebook", px(130.0)).unwrap();
        assert_eq!(bounds(&app, "id:cell-diagnostic"), panel);
    }
}

#[test]
fn cell_diagnostic_tracks_selection_and_caret_and_can_be_paged() {
    let mut app = launch(Root::of::<DiagnosticNotebook>());
    app.press("id:toggle-first").unwrap();
    app.wait_for("text:Second line warning").unwrap();
    assert_eq!(app.screen().count("id:next-issue").unwrap(), 0);
    app.press("id:gutter-2").unwrap();
    app.wait_for_gone("id:cell-diagnostic", Duration::from_secs(1))
        .unwrap();
    app.press("id:toggle-current").unwrap();
    app.wait_for("text:First line error").unwrap();
    app.press("id:previous-issue").unwrap();
    app.wait_for("text:Second line warning").unwrap();
    app.press("id:next-issue").unwrap();
    app.wait_for("text:First line error").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    app.press_key("down").unwrap();
    app.wait_for("text:Second line warning").unwrap();
    app.press_key("up").unwrap();
    app.wait_for("text:First line error").unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON pointing into a virtual environment with ty and Ruff"]
fn tools_default_on_formatting_is_undoable_and_completion_uses_prior_cells() {
    let python = std::path::PathBuf::from(std::env::var_os("MARIUS_TEST_PYTHON").unwrap());
    let tmp = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(
        python.parent().unwrap().parent().unwrap(),
        tmp.path().join(".venv"),
    )
    .unwrap();
    let mut doc = Document::blank();
    doc.cells[0].edit("x=  1");
    let path = tmp.path().join("tools.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:Python · .venv").unwrap();
    app.wait_for("text:ty + Ruff").unwrap();
    app.on_dialog(|dialog| {
        let paths = dialog.message.as_deref().unwrap();
        assert!(paths.contains("editor-tools/bin/ty"));
        assert!(paths.contains("editor-tools/bin/ruff"));
        nsh_testing::DialogAnswer::Press("OK".into())
    });
    app.press("id:tools").unwrap();
    app.choose_menu_item("Show tool paths…").unwrap();
    app.press_key("mod+shift+f").unwrap();
    app.wait_for("text:x = 1").unwrap();
    app.press_key("mod+z").unwrap();
    app.wait_for("text:x=  1").unwrap();
    app.press("id:add-code-after-1").unwrap();
    app.type_text("id:editor", "x.bit_l").unwrap();
    app.press_key("ctrl+space").unwrap();
    app.wait_for("text:bit_length").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("text:bit_length", Duration::from_secs(1))
        .unwrap();
    app.wait_for("id:editor").unwrap();
    app.press_key("ctrl+space").unwrap();
    app.wait_for("text:bit_length").unwrap();
    app.press_key("tab").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("text:x.bit_length").unwrap();
    app.press("id:tools").unwrap();
    app.choose_menu_item("Off").unwrap();
    app.wait_for("text:Python tools off").unwrap();
}

#[test]
#[ignore = "requires staged Marius editor tools"]
fn notebook_checks_offscreen_cells_and_uses_project_ruff_on_open() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("ruff.toml"), "[lint]\nselect = ['T201']\n").unwrap();
    let path = tmp.path().join("many.ipynb");
    let mut doc = Document::blank();
    doc.cells = (1..=80)
        .map(|id| {
            let (kind, source) = match id {
                1 => (Kind::Code, "x: int = 'abc'\nprint(x)"),
                2 => (Kind::Markdown, "print(markdown)"),
                3 => (Kind::Raw, "print(raw)"),
                80 => (Kind::Code, "y: str = x"),
                _ => (Kind::Code, "# more"),
            };
            Cell::new(CellId(id), source.into(), kind)
        })
        .collect();
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:ty + Ruff").unwrap();
    assert!(!app.shows("Use defaults"));
    app.wait_for("text:2 errors · 1 warning").unwrap();
    app.wait_for("id:issues-1").unwrap();
    assert_eq!(app.screen().count("id:editor").unwrap(), 0);
    assert_eq!(app.screen().count("id:cell-80").unwrap(), 0);
    app.wait_for("id:cell-diagnostic").unwrap();
    app.press("id:next-issue").unwrap();
    app.wait_for("text:Warning   Ln 2, Col 1   Ruff").unwrap();
    app.press("id:diagnostics").unwrap();
    app.wait_for("id:diagnostic-list").unwrap();
    app.wait_for("id:diagnostic-1-0").unwrap();
    app.wait_for("id:diagnostic-1-1").unwrap();
    app.wait_for("id:diagnostic-80-0").unwrap();
    assert!(app.shows("Warning    Cell 1    Ln 2, Col 1    Ruff"));
    app.press("id:diagnostic-80-0").unwrap();
    app.wait_for("id:issues-80").unwrap();
    app.wait_for("text:Cell 80 of 80").unwrap();
    app.wait_for("id:editor").unwrap();
    app.press("id:diagnostics").unwrap();
    app.wait_for("id:diagnostic-list").unwrap();
    for key in ["r", "u", "f", "f"] {
        app.press_key(key).unwrap();
    }
    app.wait_for_gone("id:diagnostic-80-0", Duration::from_secs(1))
        .unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("id:issues-1").unwrap();
    app.wait_for("text:Edit   ·   Ln 2, Col 1").unwrap();
    app.wait_for("text:Warning   Ln 2, Col 1   Ruff").unwrap();
    app.press_key("mod+a").unwrap();
    app.type_text("id:editor", "x = 'valid'").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:diagnostics", Duration::from_secs(5))
        .unwrap();
    app.press_key("enter").unwrap();
    app.press_key("mod+a").unwrap();
    app.type_text("id:editor", "x = 1").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("id:diagnostics").unwrap();
    app.press("id:diagnostics").unwrap();
    app.wait_for("id:diagnostic-80-0").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:diagnostic-list", Duration::from_secs(1))
        .unwrap();
    app.wait_for("text:Cell 1 of 80").unwrap();
    app.press("id:diagnostics").unwrap();
    app.press("id:diagnostic-80-0").unwrap();
    app.wait_for("id:issues-80").unwrap();
    app.press("id:tools").unwrap();
    app.choose_menu_item("Off").unwrap();
    app.wait_for_gone("id:issues-80", Duration::from_secs(1))
        .unwrap();
    app.wait_for_gone("id:diagnostics", Duration::from_secs(1))
        .unwrap();
}

#[test]
#[ignore = "requires staged Marius editor tools"]
fn tool_errors_are_separate_from_cell_diagnostics_and_can_be_retried() {
    use nsh_testing::DialogAnswer;
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("ruff.toml");
    let pyproject = tmp.path().join("pyproject.toml");
    std::fs::write(&pyproject, "[tool.ruff\n").unwrap();
    std::fs::write(&config, "bad-option = true\n").unwrap();
    let path = tmp.path().join("retry.ipynb");
    let mut doc = Document::blank();
    doc.cells = vec![Cell::new(
        CellId(1),
        "x: int = 'abc'\nprint(x)".into(),
        Kind::Code,
    )];
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:ty + Ruff ⚠").unwrap();
    app.on_dialog(|dialog| {
        assert!(
            dialog
                .message
                .as_deref()
                .unwrap()
                .contains("pyproject.toml")
        );
        DialogAnswer::Press("OK".into())
    });
    app.press("id:tools").unwrap();
    app.choose_menu_item("Show tool errors…").unwrap();
    std::fs::write(&pyproject, "[project]\nname = 'example'\n").unwrap();
    app.press("id:tools").unwrap();
    app.choose_menu_item("Retry setup").unwrap();
    app.wait_for_gone("text:ty + Ruff ⚠", Duration::from_secs(1))
        .unwrap();
    app.wait_for("text:ty + Ruff ⚠").unwrap();
    app.wait_for("id:diagnostics").unwrap();
    app.press("id:diagnostics").unwrap();
    app.wait_for("id:diagnostic-1-0").unwrap();
    assert_eq!(app.screen().count("id:diagnostic-1-1").unwrap(), 0);
    app.press_key("escape").unwrap();
    app.on_dialog(|dialog| {
        assert_eq!(dialog.title.as_deref(), Some("Python tool errors"));
        let detail = dialog.message.as_deref().unwrap();
        assert!(detail.contains("Ruff"));
        assert!(detail.contains("bad-option"));
        DialogAnswer::Press("OK".into())
    });
    app.press("id:tools").unwrap();
    app.choose_menu_item("Show tool errors…").unwrap();
    std::fs::write(config, "[lint]\nselect = ['T201']\n").unwrap();
    app.press("id:tools").unwrap();
    app.choose_menu_item("Retry setup").unwrap();
    app.wait_for("text:1 error · 1 warning").unwrap();
    app.wait_for_gone("text:ty + Ruff ⚠", Duration::from_secs(1))
        .unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires staged Marius editor tools"]
fn project_detection_keeps_the_bundled_tools_until_approved() {
    use nsh_testing::DialogAnswer;
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let bin = tmp.path().join(".venv/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(tmp.path().join(".venv/pyvenv.cfg"), "version = 3.12.0\n").unwrap();
    std::fs::write(tmp.path().join("pyrightconfig.json"), "{}").unwrap();
    for name in ["ty", "ruff", "python", "pyright-langserver"] {
        let path = bin.join(name);
        std::fs::write(
            &path,
            "#!/bin/sh\ntouch \"$(dirname \"$0\")/invoked\"\necho 'missing server dependency' >&2\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = tmp.path().join("example.ipynb");
    Document::blank().save(path.clone()).unwrap();
    let mut app = launch(Root::of::<crate::ui::App>());
    app.answer_dialogs_myself();
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:example.ipynb").unwrap();
    app.wait_for("text:ty + Ruff").unwrap();
    assert_eq!(
        app.pending_dialog().and_then(|d| d.title.as_deref()),
        Some("Use these Python tools?")
    );
    app.answer_dialog(DialogAnswer::Press("Cancel".into()))
        .unwrap();
    app.wait_for("text:ty + Ruff").unwrap();
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "'demo'.upp").unwrap();
    app.press_key("ctrl+space").unwrap();
    app.wait_for("text:upper").unwrap();
    app.press_key("escape").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:editor", Duration::from_secs(1))
        .unwrap();
    assert!(!bin.join("invoked").exists());
    app.on_dialog(|_| DialogAnswer::Press("Cancel".into()));
    app.press("id:tools").unwrap();
    app.choose_menu_item("Project · Pyright + Ruff").unwrap();
    app.wait_for("text:ty + Ruff").unwrap();
    assert!(!bin.join("invoked").exists());
    app.on_dialog(|dialog| {
        assert_eq!(dialog.title.as_deref(), Some("Use these Python tools?"));
        DialogAnswer::Press("Use once".into())
    });
    app.press("id:tools").unwrap();
    app.choose_menu_item("Project · Pyright + Ruff").unwrap();
    app.wait_for("text:Pyright + Ruff ⚠").unwrap();
    assert_eq!(app.screen().count("id:project-tools").unwrap(), 0);
    assert!(!app.shows("Use defaults"));
    app.on_dialog(|dialog| {
        assert_eq!(dialog.title.as_deref(), Some("Python tool errors"));
        let detail = dialog.message.as_deref().unwrap();
        assert!(detail.contains("Pyright"));
        assert!(detail.contains("pyright-langserver"));
        assert!(detail.contains("missing server dependency"));
        DialogAnswer::Press("OK".into())
    });
    app.press("id:tools").unwrap();
    app.choose_menu_item("Show tool errors…").unwrap();

    // Keep the notebook open across a project settings change. No launch
    // may reuse the old consent, even for an already selected project.
    std::fs::remove_file(bin.join("invoked")).unwrap();
    std::fs::write(
        tmp.path().join("pyrightconfig.json"),
        r#"{"typeCheckingMode":"basic"}"#,
    )
    .unwrap();
    app.answer_dialogs_myself();
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "x").unwrap();
    app.wait_for("text:ty + Ruff").unwrap();
    assert_eq!(
        app.pending_dialog().and_then(|d| d.title.as_deref()),
        Some("Use these Python tools?")
    );
    assert!(!bin.join("invoked").exists());
    app.answer_dialog(DialogAnswer::Press("Cancel".into()))
        .unwrap();
    app.press("id:tools").unwrap();
    app.choose_menu_item("Default · ty + Ruff").unwrap();
    app.on_save_dialog(Some(tmp.path().join("renamed.ipynb")))
        .unwrap();
    app.press_key("mod+shift+s").unwrap();
    app.wait_for("text:renamed.ipynb").unwrap();
    app.wait_for("text:ty + Ruff").unwrap();
    assert!(app.pending_dialog().is_none());
    app.wait_for("text:ty + Ruff").unwrap();
    app.press("id:tools").unwrap();
    app.choose_menu_item("Off").unwrap();
    app.wait_for("text:Python tools off").unwrap();
    app.press("id:tools").unwrap();
    app.choose_menu_item("Default · ty + Ruff").unwrap();
    app.wait_for("text:ty + Ruff").unwrap();
}

#[test]
fn completion_clears_the_last_line_of_a_growing_cell() {
    let mut app = launch(Root::of::<CompletionLayout>());
    app.wait_for("id:editor").unwrap();
    app.type_text("id:editor", "import math").unwrap();
    for _ in 0..3 {
        app.press_key("enter").unwrap();
    }
    for key in ["m", "a", "t", "h", ".", "s", "q"] {
        app.press_key(key).unwrap();
    }
    app.wait_for("text:sqrt").unwrap();
    for height in [780.0, 420.0] {
        app.set_viewport(Size::new(px(980.0), px(height))).unwrap();
        let bounds = |id| app.screen().layout(id).unwrap().unwrap().bounds;
        let editor = bounds("id:editor");
        let line_top = editor.bottom() - px(crate::ui::cell::SOURCE_HEIGHT);
        for id in ["id:completion-list", "id:completion-docs"] {
            let panel = bounds(id);
            let gap = if height == 780.0 {
                panel.origin.y - editor.bottom()
            } else {
                line_top - panel.bottom()
            };
            assert!((2.0..=4.0).contains(&gap.0), "{panel:?} {editor:?}");
        }
    }
}

#[test]
fn completion_follows_text_wrapping_on_resize() {
    let mut app = launch(Root::of::<CompletionLayout>());
    app.wait_for("id:editor").unwrap();
    let text = format!("{}\nmath.sq", "a".repeat(84));
    app.type_text("id:editor", &text).unwrap();
    app.press_key("ctrl+space").unwrap();
    app.wait_for("text:sqrt").unwrap();
    let mut last = None;
    for width in [980.0, 760.0, 980.0] {
        app.set_viewport(Size::new(px(width), px(780.0))).unwrap();
        let bounds = |id| app.screen().layout(id).unwrap().unwrap().bounds;
        let editor = bounds("id:editor");
        assert_ne!(last, Some(editor.size.height));
        last = Some(editor.size.height);
        for id in ["id:completion-list", "id:completion-docs"] {
            let panel = bounds(id);
            let gap = panel.origin.y - editor.bottom();
            assert!((2.0..=4.0).contains(&gap.0), "{panel:?} {editor:?}");
        }
    }
}

#[test]
fn completion_documentation_scrolls_without_displacing_the_list() {
    for size in [
        Size::new(px(980.0), px(780.0)),
        Size::new(px(760.0), px(420.0)),
    ] {
        let mut app = launch(Root::of::<CompletionLayout>());
        app.set_viewport(size).unwrap();
        app.wait_for("id:editor").unwrap();
        app.press_key("t").unwrap();
        app.wait_for("id:completion-docs").unwrap();
        let bounds =
            |app: &Headless, selector| app.screen().layout(selector).unwrap().unwrap().bounds;
        let first = bounds(&app, "text:timeit");
        let docs = bounds(&app, "id:completion-docs");
        let start = bounds(&app, "id:completion-doc-text");
        let list = bounds(&app, "id:completion-list");
        let editor = bounds(&app, "id:editor");
        assert!(docs.origin.x > list.right());
        assert!(
            docs.right() <= size.width && docs.bottom() <= size.height,
            "{docs:?}"
        );
        assert!(
            list.origin.y >= editor.bottom() || list.bottom() <= editor.origin.y,
            "{list:?} {editor:?}"
        );
        assert!(list.size.width > px(340.0));
        assert!(
            app.screen()
                .texts()
                .iter()
                .any(|s| s.ends_with("record-079"))
        );
        app.wheel("id:completion-docs", Point::new(px(0.0), px(5000.0)))
            .unwrap();
        let end = bounds(&app, "id:completion-doc-text");
        assert!(
            end.origin.y < start.origin.y && end.bottom() <= docs.bottom(),
            "{start:?} {end:?} {docs:?}"
        );
        assert_eq!(first, bounds(&app, "text:timeit"));
        app.press_key("up").unwrap();
        assert_eq!(start.origin, bounds(&app, "id:completion-doc-text").origin);
        assert!(app.screen().texts().iter().any(|s| s.starts_with("Timer.")));
        app.press_key("down").unwrap();
        assert_eq!(start, bounds(&app, "id:completion-doc-text"));
        app.press_key("down").unwrap();
        app.wait_for_gone("id:completion-docs", Duration::from_secs(1))
            .unwrap();
        assert_eq!(first, bounds(&app, "text:timeit"));
        app.press_key("up").unwrap();
        app.wait_for("id:completion-docs").unwrap();
        assert_eq!(start, bounds(&app, "id:completion-doc-text"));
        app.press_key("tab").unwrap();
        app.wait_for("text:time").unwrap();
        app.wait_for_gone("id:completion-list", Duration::from_secs(1))
            .unwrap();
    }
}

#[test]
#[ignore = "requires staged Marius editor tools"]
fn notebook_analysis_timings() {
    use std::time::Instant;
    for size in [100, 1000, 5000] {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("timing.ipynb");
        let mut doc = Document::blank();
        doc.cells = (1..=size)
            .map(|i| Cell::new(CellId(i), format!("v{i} = {i}"), Kind::Code))
            .collect();
        doc.save(path.clone()).unwrap();
        let mut app = launch(Root::of::<crate::ui::App>());
        app.on_open_dialog(vec![path]).unwrap();
        app.press_key("mod+o").unwrap();
        app.wait_for("text:timing.ipynb").unwrap();
        app.wait_for("text:ty + Ruff").unwrap();
        app.press_key("enter").unwrap();
        app.press_key("mod+a").unwrap();
        let start = Instant::now();
        app.type_text("id:editor", "x: int = 'bad'").unwrap();
        let input = start.elapsed();
        let analysis = Instant::now();
        app.wait_for_within("id:issues-1", Duration::from_secs(30))
            .unwrap();
        let after_edit = analysis.elapsed();
        assert!(!app.shows("ty + Ruff ⚠"));
        drop(app);

        // Measure a fresh open separately. An immediate edit can start
        // completions before the first scheduled diagnostic pass.
        let mut doc = Document::open(&tmp.path().join("timing.ipynb")).unwrap();
        let path = tmp.path().join("cold.ipynb");
        doc.cells.last_mut().unwrap().edit("last: str = v1");
        doc.save(path.clone()).unwrap();
        let mut app = launch(Root::of::<crate::ui::App>());
        app.on_open_dialog(vec![path]).unwrap();
        let open = Instant::now();
        app.press_key("mod+o").unwrap();
        app.wait_for_within("text:1 error", Duration::from_secs(30))
            .unwrap();
        let cold = open.elapsed();
        assert!(!app.shows("ty + Ruff ⚠"));
        eprintln!(
            "{size} cells: headless edit {input:?}, diagnostics after edit {after_edit:?}, open to diagnostics {cold:?}"
        );

        // The last cell depends on the first, even when it is offscreen.
        app.press("id:diagnostics").unwrap();
        app.wait_for(&format!("id:diagnostic-{size}-0")).unwrap();
        app.press_key("escape").unwrap();
        app.press_key("enter").unwrap();
        app.press_key("mod+a").unwrap();
        app.type_text("id:editor", "v1 = 'valid'").unwrap();
        app.wait_for_gone("id:diagnostics", Duration::from_secs(30))
            .unwrap();
        assert!(!app.shows("ty + Ruff ⚠"));
    }
}
