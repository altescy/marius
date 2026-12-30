use super::*;

#[test]
fn linux_file_popup_and_windows_menu_shortcut_save_the_document() {
    use nsh_core::platform::Os;
    let dir = tempfile::tempdir().unwrap();
    for os in [Os::Linux, Os::Windows] {
        let mut config =
            EngineConfig::new(Root::of::<crate::ui::App>().tokens(crate::ui::tokens()));
        config.environment.os = os;
        config.viewport = Size::new(px(760.0), px(420.0));
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:cell-1").unwrap();
        assert_eq!(app.screen().count("id:save").unwrap(), 0);
        let path = dir.path().join(format!("{os:?}.ipynb"));
        app.on_save_dialog(Some(path.clone())).unwrap();
        if os == Os::Linux {
            app.press("id:file").unwrap();
            app.choose_menu_item("Save As…").unwrap();
        } else {
            assert_eq!(app.screen().count("id:file").unwrap(), 0);
            app.press_key("ctrl+shift+s").unwrap();
        }
        app.wait_for(&format!("text:{os:?}.ipynb")).unwrap();
        assert_eq!(Document::open(&path).unwrap().cells.len(), 1);
    }
}

#[test]
fn linux_tools_popup_has_one_footer_control() {
    let mut config = EngineConfig::new(Root::of::<crate::ui::App>().tokens(crate::ui::tokens()));
    config.environment.os = nsh_core::platform::Os::Linux;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:tools").unwrap();
    assert_eq!(app.screen().count("id:project-tools").unwrap(), 0);
    app.press("id:tools").unwrap();
    app.choose_menu_item("Off").unwrap();
    app.wait_for("text:Python tools off").unwrap();
}

#[test]
fn edit_save_reopen_and_delete() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.ipynb");
    let mut app = launch(Root::of::<crate::ui::App>());
    app.press("id:insert-after-1").unwrap();
    app.choose_menu_item("Markdown").unwrap();
    app.wait_for("id:editor").unwrap();
    app.type_text("id:editor", "# Observations").unwrap();
    app.press_key("shift+enter").unwrap();
    app.wait_for("id:cell-3").unwrap();
    app.type_text("id:editor", "print(42)").unwrap();
    app.press_key("escape").unwrap();
    app.on_save_dialog(Some(path.clone())).unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:notes.ipynb").unwrap();
    let doc = Document::open(&path).unwrap();
    assert_eq!(doc.cells[1].kind, Kind::Markdown);
    assert_eq!(doc.cells[1].source(), "# Observations");
    assert_eq!(doc.cells[2].source(), "print(42)");
    app.press_key("mod+n").unwrap();
    app.wait_for("text:Untitled.ipynb").unwrap();
    app.press_window_close("main").unwrap();
    app.wait_for_gone("text:notes.ipynb", Duration::from_secs(1))
        .unwrap();
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:print(42)").unwrap();
    app.press("id:cell-actions").unwrap();
    app.choose_menu_item("Delete cell").unwrap();
    assert!(app.shows("Cell 1 of 2"));
    app.press_key("mod+n").unwrap();
    assert!(app.shows("Cell 1 of 2"));
}

#[test]
fn cancelling_window_close_keeps_edits_and_allows_saving() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("retained.ipynb");
    let mut app = launch(Root::of::<crate::ui::App>());
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "keep_this_edit").unwrap();
    app.press_key("escape").unwrap();
    app.on_dialog(|dialog| {
        assert_eq!(dialog.title.as_deref(), Some("Leave this notebook?"));
        nsh_testing::DialogAnswer::Press("Cancel".into())
    });
    app.press_window_close("main").unwrap();
    app.wait_for("text:keep_this_edit").unwrap();
    app.on_save_dialog(Some(path.clone())).unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:retained.ipynb").unwrap();
    let saved = Document::open(&path).unwrap();
    assert_eq!(saved.cells[0].source(), "keep_this_edit");
}

#[test]
fn blank_notebook_offers_open_until_editing_or_loading_a_file() {
    let mut app = launch(Root::of::<crate::ui::App>());
    app.wait_for("id:open-notebook").unwrap();
    app.wait_for("id:start-hints").unwrap();
    app.press("id:source-1").unwrap();
    app.wait_for("id:editor").unwrap();
    assert_eq!(app.screen().count("id:open-notebook").unwrap(), 0);
    app.press_key("escape").unwrap();
    app.wait_for("id:open-notebook").unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("empty.ipynb");
    Document::blank().save(path.clone()).unwrap();
    app.on_open_dialog(vec![path]).unwrap();
    app.press("id:open-notebook").unwrap();
    app.wait_for("text:empty.ipynb").unwrap();
    assert_eq!(app.screen().count("id:open-notebook").unwrap(), 0);
    app.press_key("mod+n").unwrap();
    app.wait_for("id:open-notebook").unwrap();
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "x").unwrap();
    app.press_key("escape").unwrap();
    assert_eq!(app.screen().count("id:open-notebook").unwrap(), 0);
}

#[test]
fn dirty_tracks_saved_contents_across_source_and_cell_history() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = launch(crate::root());
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "a").unwrap();
    app.press_key("mod+z").unwrap();
    assert!(app.shows("Untitled.ipynb"));
    app.press_key("mod+shift+z").unwrap();
    app.press_key("escape").unwrap();
    app.on_save_dialog(Some(tmp.path().join("saved.ipynb")))
        .unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:saved.ipynb").unwrap();
    for key in ["d", "alt+up", "delete", "z", "z", "z"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("saved.ipynb"));
    app.press_key("mod+z").unwrap();
    assert!(app.shows("● saved.ipynb"));
    app.press_key("mod+shift+z").unwrap();
    assert!(app.shows("saved.ipynb"));
    app.press_key("delete").unwrap();
    assert!(app.shows("● saved.ipynb"));
    app.press_key("z").unwrap();
    assert!(app.shows("saved.ipynb"));
}

#[test]
fn save_on_close_waits_for_success_and_respects_cancel() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("kept.ipynb");
    let mut app = launch(crate::root());
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "saved_on_close").unwrap();
    app.press_key("escape").unwrap();
    app.on_dialog(|dialog| {
        assert_eq!(
            dialog
                .buttons
                .iter()
                .map(|b| b.text.as_str())
                .collect::<Vec<_>>(),
            ["Cancel", "Save", "Discard and close"]
        );
        nsh_testing::DialogAnswer::Press("Save".into())
    });
    app.on_save_dialog(None).unwrap();
    app.press_window_close("main").unwrap();
    assert!(app.shows("● Untitled.ipynb"));
    app.on_save_dialog(Some(path.clone())).unwrap();
    app.press_window_close("main").unwrap();
    app.wait_for_gone("id:notebook", Duration::from_secs(5))
        .unwrap();
    assert_eq!(
        Document::open(&path).unwrap().cells[0].source(),
        "saved_on_close"
    );
}

fn wait_for_dialog(app: &mut Headless) {
    let start = std::time::Instant::now();
    while app.pending_dialog().is_none() {
        assert!(start.elapsed() < Duration::from_secs(5));
        app.wait(Duration::from_millis(10)).unwrap();
    }
}

#[test]
fn save_conflict_on_close_preserves_both_versions() {
    use nsh_testing::DialogAnswer;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("shared.ipynb");
    Document::blank().save(path.clone()).unwrap();
    let mut app = launch(crate::root());
    app.on_open_dialog(vec![path.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:shared.ipynb").unwrap();
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "local").unwrap();
    app.press_key("escape").unwrap();
    std::fs::write(&path, "external").unwrap();
    app.answer_dialogs_myself();
    app.press_window_close("main").unwrap();
    app.answer_dialog(DialogAnswer::Press("Save".into()))
        .unwrap();
    wait_for_dialog(&mut app);
    assert!(
        app.pending_dialog()
            .unwrap()
            .message
            .as_ref()
            .unwrap()
            .contains("changed on disk")
    );
    app.answer_dialog(DialogAnswer::Press("OK".into())).unwrap();
    assert!(app.shows("● shared.ipynb"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "external");
    let copy = tmp.path().join("copy.ipynb");
    app.on_save_dialog(Some(copy.clone())).unwrap();
    app.press_key("mod+shift+s").unwrap();
    app.wait_for("text:copy.ipynb").unwrap();
    assert_eq!(Document::open(&copy).unwrap().cells[0].source(), "local");
}

#[test]
fn save_then_cancel_quit_keeps_both_windows_open() {
    use nsh_testing::DialogAnswer;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("first.ipynb");
    let mut app = launch(crate::root());
    app.press_key("m").unwrap();
    app.press_key("mod+n").unwrap();
    app.press_key("r").unwrap();
    app.on_save_dialog(Some(path.clone())).unwrap();
    app.answer_dialogs_myself();
    app.quit_request().unwrap();
    app.answer_dialog(DialogAnswer::Press("Save".into()))
        .unwrap();
    wait_for_dialog(&mut app);
    assert_eq!(
        app.pending_dialog().unwrap().title.as_deref(),
        Some("Leave this notebook?")
    );
    app.answer_dialog(DialogAnswer::Press("Cancel".into()))
        .unwrap();
    assert!(!app.quit());
    assert_eq!(app.window_ids().unwrap().len(), 2);
    assert_ne!(Document::open(&path).unwrap().cells[0].kind, Kind::Code);
    app.quit_request().unwrap();
    app.answer_dialog(DialogAnswer::Press("Discard and close".into()))
        .unwrap();
    assert!(app.quit());
}
