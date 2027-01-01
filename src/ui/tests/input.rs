use super::*;
use crate::ui::App;

#[test]
fn outline_navigation_is_local_and_escape_restores_editing() {
    let mut app = launch(Root::of::<OutlineNotebook>());
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    app.press_key("right").unwrap();
    app.press("id:contents").unwrap();
    app.wait_for("id:heading-2").unwrap();
    app.press_key("down").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("id:editor").unwrap();
    app.press_key("x").unwrap();
    assert!(contains(&app, "#x Report"), "{:?}", app.screen().texts());
    app.press_key("mod+z").unwrap();
    app.press_key("mod+k").unwrap();
    app.wait_for("id:palette").unwrap();
    for key in ["t", "o", "c", "enter"] {
        app.press_key(key).unwrap();
    }
    app.wait_for("id:heading-2").unwrap();
    for key in ["down", "ctrl+n", "enter"] {
        app.press_key(key).unwrap();
    }
    app.wait_for("id:cell-90").unwrap();
    assert!(app.shows("Cell 90 of 120"));
}

#[test]
fn pinned_outline_tracks_markdown_edits_type_changes_and_undo() {
    let mut app = launch(Root::of::<App>());
    app.press("id:contents").unwrap();
    app.wait_for("id:contents-pin").unwrap();
    app.press("id:contents-pin").unwrap();
    app.wait_for("id:contents-sidebar").unwrap();
    app.press_key("m").unwrap();
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "# First").unwrap();
    app.wait_for("id:heading-0").unwrap();
    app.press_key("escape").unwrap();
    app.press_key("shift+b").unwrap();
    app.type_text("id:editor", "## Second").unwrap();
    app.wait_for("id:heading-1").unwrap();
    app.press_key("escape").unwrap();
    app.press_key("alt+up").unwrap();
    app.press("id:heading-0").unwrap();
    assert!(app.shows("Cell 1 of 2"));
    app.press_key("y").unwrap();
    app.wait_for_gone("id:heading-1", Duration::from_secs(1))
        .unwrap();
    app.press("id:heading-0").unwrap();
    assert!(app.shows("Cell 2 of 2"));
    app.press_key("z").unwrap();
    app.wait_for("id:heading-1").unwrap();
    app.press_key("escape").unwrap();
    assert_eq!(app.screen().count("id:contents-sidebar").unwrap(), 0);
}

fn contains(app: &Headless, text: &str) -> bool {
    app.screen().texts().iter().any(|v| v.contains(text))
}

#[test]
fn selecting_output_copies_text_independently_of_the_editor() {
    let mut app = start();
    app.press("id:short").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    app.press_key("mod+a").unwrap();
    let output = "text:record-000\nrecord-001";
    // Headless starts a drag in the center. Select back to the start of line two.
    let bounds = app.screen().layout(output).unwrap().unwrap().bounds;
    app.drag(
        output,
        Point::new(bounds.size.width * -0.5, px(5.0)),
        Default::default(),
    )
    .unwrap();
    app.press_key("mod+c").unwrap();
    assert_eq!(app.screen().clipboard(), Some("record-001"));
    app.press_key("mod+a").unwrap();
    app.press_key("mod+c").unwrap();
    assert_eq!(app.screen().clipboard(), Some("record-000\nrecord-001"));
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    app.press_key("mod+c").unwrap();
    assert_eq!(app.screen().clipboard(), Some("import math"));
}

#[test]
fn repeated_backspace_refreshes_server_filtered_member_candidates() {
    let mut app = launch(Root::of::<CompletionLayout>());
    app.wait_for("id:editor").unwrap();
    app.type_text("id:editor", "foo.timeit").unwrap();
    app.wait_for("text:timeit").unwrap();
    for _ in 0..2 {
        app.press_key("backspace").unwrap();
    }
    app.press_key("r").unwrap();
    app.wait_for("text:timer").unwrap();
    app.press_key("tab").unwrap();
    assert!(app.shows("foo.timer"));
}

#[test]
fn deleting_the_member_trigger_dismisses_completion_before_enter() {
    let mut app = launch(Root::of::<CompletionLayout>());
    app.wait_for("id:editor").unwrap();
    app.type_text("id:editor", "foo").unwrap();
    app.press_key(".").unwrap();
    app.wait_for("id:completion-list").unwrap();
    app.press_key("t").unwrap();
    app.press_key("backspace").unwrap();
    app.wait_for("id:completion-list").unwrap();
    app.press_key("backspace").unwrap();
    app.wait_for_gone("id:completion-list", Duration::from_secs(1))
        .unwrap();
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "x").unwrap();
    assert!(
        app.shows("foo") && app.shows("x"),
        "{:?}",
        app.screen().texts()
    );
}

#[test]
fn completion_accepts_pointer_and_keyboard_after_scrolling() {
    for pointer in [true, false] {
        let mut app = launch(Root::of::<CompletionLayout>());
        app.wait_for("id:editor").unwrap();
        app.press_key("t").unwrap();
        app.wait_for("id:completion-docs").unwrap();
        app.wheel("id:completion-docs", Point::new(px(0.0), px(400.0)))
            .unwrap();
        if pointer {
            app.press("text:timeit").unwrap();
        } else {
            app.press_key("down").unwrap();
            app.press_key("enter").unwrap();
        }
        app.wait_for_gone("id:completion-list", Duration::from_secs(1))
            .unwrap();
        app.wait_for("text:timeit").unwrap();
        app.press_key("space").unwrap();
        app.press_key("t").unwrap();
        app.wait_for("id:completion-list").unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:completion-list", Duration::from_secs(1))
            .unwrap();
        app.wait_for("text:timeit t").unwrap();
    }
}

#[test]
fn composition_prevents_notebook_shortcuts() {
    let mut app = launch(Root::of::<App>());
    app.press_key("enter").unwrap();
    for key in [
        "mod+k",
        "mod+shift+m",
        "mod+shift+p",
        "mod+z",
        "escape",
        "shift+enter",
        "alt+enter",
        "mod+enter",
    ] {
        app.compose("id:editor", "\u{304b}\u{306a}").unwrap();
        app.press_key(key).unwrap();
        assert!(app.shows("Cell 1 of 1"), "{key}");
        assert_eq!(app.screen().count("id:command-panel").unwrap(), 0, "{key}");
        assert_eq!(app.screen().count("id:editor").unwrap(), 1, "{key}");
    }
}

#[test]
fn cancelled_composition_stays_clean_and_return_commits_one_undo_step() {
    let mut app = launch(Root::of::<App>());
    app.press_key("enter").unwrap();
    app.compose("id:editor", "\u{304b}\u{306a}").unwrap();
    app.compose("id:editor", "").unwrap();
    app.press_key("escape").unwrap();
    assert!(app.shows("Write code…"));
    assert!(app.shows("Untitled.ipynb"));
    app.press_key("enter").unwrap();
    app.compose("id:editor", "\u{304b}\u{306a}").unwrap();
    let converted = "\u{4eee}\u{540d}";
    app.compose("id:editor", converted).unwrap();
    assert!(app.shows("Untitled.ipynb"));
    app.press_key("enter").unwrap();
    assert_eq!(app.screen().count("id:editor").unwrap(), 1);
    app.press_key("escape").unwrap();
    assert!(app.shows(converted));
    app.press_key("mod+z").unwrap();
    assert!(app.shows("Write code…"));
    app.press_key("mod+shift+z").unwrap();
    assert!(app.shows(converted));
}

#[test]
fn escape_clears_selection_before_leaving_edit_mode() {
    let mut app = start();
    app.press_key("enter").unwrap();
    app.press_key("mod+a").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("id:editor").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("id:source-1").unwrap();
}

#[test]
fn navigation_and_reordering_preserve_cell_identity() {
    let mut app = start();
    app.press_key("j").unwrap();
    app.press_key("a").unwrap();
    app.type_text("id:editor", "jklamby").unwrap();
    app.press_key("escape").unwrap();
    assert!(app.shows("Cell 2 of 1001"));
    app.press_key("alt+up").unwrap();
    assert!(app.shows("Cell 1 of 1001"));
    app.press_key("mod+z").unwrap();
    assert!(app.shows("jklamb"));
    app.press_key("mod+shift+z").unwrap();
    app.press_key("alt+down").unwrap();
    app.press_key("k").unwrap();
    assert!(app.shows("Cell 1 of 1001"));
    app.press_key("mod+down").unwrap();
    app.wait_for("id:cell-1000").unwrap();
    app.press_key("mod+up").unwrap();
    app.wait_for("id:cell-1").unwrap();
    assert!(app.shows("jklamby"));
}

#[test]
fn run_and_insert_creates_a_new_cell_between_existing_cells() {
    let mut app = start();
    app.press_key("m").unwrap();
    app.press_key("enter").unwrap();
    app.press_key("alt+enter").unwrap();
    app.wait_for("id:editor").unwrap();
    assert!(app.shows("Cell 2 of 1001"));
    app.type_text("id:editor", "new_code").unwrap();
    app.press_key("escape").unwrap();
    assert!(app.shows("new_code"));
    assert!(app.shows("# Reconstruct"));
}

#[test]
fn pressing_a_preview_places_the_caret_on_the_clicked_line() {
    let mut app = start();
    app.press_key("l").unwrap();
    app.press_at("id:source-3", Point::new(px(92.), px(44.)))
        .unwrap();
    app.wait_for("id:editor").unwrap();
    app.wait_for("text:Edit   ·   Ln 2, Col 9").unwrap();
    app.type_text("id:editor", "x").unwrap();
    app.press_key("escape").unwrap();
    assert!(
        contains(&app, "print(3)\nprint(3)x\n"),
        "{:?}",
        app.screen().texts()
    );
}

#[test]
fn undo_and_redo_restore_a_mid_line_caret_after_unicode_composition() {
    let mut app = launch(Root::of::<App>());
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "🪐tail").unwrap();
    app.press_key("home").unwrap();
    app.press_key("right").unwrap();
    app.compose("id:editor", "\u{4eee}\u{540d}").unwrap();
    app.press_key("enter").unwrap();
    assert!(contains(&app, "Ln 1, Col 5"));
    app.press_key("mod+z").unwrap();
    assert!(contains(&app, "Ln 1, Col 3"), "{:?}", app.screen().texts());
    app.press_key("mod+shift+z").unwrap();
    assert!(contains(&app, "Ln 1, Col 5"));
    app.type_text("id:editor", "!").unwrap();
    app.press_key("escape").unwrap();
    assert!(app.shows("🪐\u{4eee}\u{540d}!tail"));
}

#[test]
fn modal_input_does_not_trigger_notebook_navigation_or_run() {
    let mut app = start();
    app.press_key("mod+shift+p").unwrap();
    app.wait_for("id:palette").unwrap();
    for key in ["a", "j", "k", "b", "y", "alt+enter"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("Cell 1 of 1000"));
    // The first Escape clears the search query.
    app.press_key("escape").unwrap();
    app.wait_for("text:Run cell").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:palette", Duration::from_secs(1))
        .unwrap();
    app.press_key("j").unwrap();
    assert!(app.shows("Cell 2 of 1000"));
}

#[test]
fn editor_uses_line_commands_instead_of_moving_cells() {
    let mut app = start();
    app.press_key("enter").unwrap();
    app.press_key("mod+down").unwrap();
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "x").unwrap();
    app.press_key("alt+up").unwrap();
    app.press_key("escape").unwrap();
    assert!(app.shows("Cell 1 of 1000"));
    assert!(contains(&app, "x\nimport math"));
}

#[test]
fn non_apple_keymaps_keep_editor_input_and_notebook_redo_separate() {
    for os in [
        nsh_core::platform::Os::Windows,
        nsh_core::platform::Os::Linux,
    ] {
        let mut config = EngineConfig::new(Root::of::<App>());
        config.environment.os = os;
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:cell-1").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for("id:editor").unwrap();
        for key in ["a", "b", "j", "k", "l", "m", "y"] {
            app.press_key(key).unwrap();
        }
        assert!(app.shows("Cell 1 of 1"));
        app.press_key("ctrl+z").unwrap();
        app.press_key("escape").unwrap();
        assert!(app.shows("abjklm"));
        app.press_key("ctrl+y").unwrap();
        assert!(app.shows("abjklmy"));
    }
}

#[test]
fn paging_cell_diagnostics_keeps_the_editor_focused() {
    let mut app = launch(Root::of::<DiagnosticNotebook>());
    app.press("id:gutter-2").unwrap();
    app.press("id:toggle-current").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    app.press("id:next-issue").unwrap();
    app.wait_for("text:Second line warning").unwrap();
    app.press_key("down").unwrap();
    app.wait_for("text:Edit   ·   Ln 2, Col 1").unwrap();
    assert!(app.shows("Cell 2 of 12"));
}

#[test]
fn control_navigation_shares_the_palette_selection_on_all_desktops() {
    use nsh_core::platform::Os;
    for os in [Os::MacOs, Os::Windows, Os::Linux] {
        let mut config = EngineConfig::new(Root::of::<App>().tokens(crate::ui::tokens()));
        config.environment.os = os;
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:cell-1").unwrap();
        app.answer_dialogs_myself();
        app.press_key("enter").unwrap();
        app.type_text("id:editor", "keep").unwrap();
        app.press_key("mod+k").unwrap();
        app.wait_for("id:palette").unwrap();
        for key in ["i", "n", "s", "e", "r", "t", "space", "c", "o", "d", "e"] {
            app.press_key(key).unwrap();
        }
        app.wait_for("text:Esc → A").unwrap();
        // Wrap from above to below, then mix arrow and Control navigation.
        for key in ["ctrl+p", "up", "ctrl+n", "enter"] {
            app.press_key(key).unwrap();
        }
        assert!(
            app.shows("Cell 2 of 2"),
            "{os:?} {:?}",
            app.screen().texts()
        );
        assert!(app.shows("keep"));
        app.press_key("mod+k").unwrap();
        app.wait_for("text:Recent").unwrap();
        app.press_key("mod+k").unwrap();
        app.wait_for("id:editor").unwrap();
        app.press_key("escape").unwrap();
        app.press_key("mod+n").unwrap();
        assert!(app.pending_dialog().is_none(), "{os:?}");
        assert_eq!(app.window_ids().unwrap().len(), 2, "{os:?}");
        app.press_key("mod+w").unwrap();
        assert_eq!(app.window_ids().unwrap(), ["main"], "{os:?}");
        assert!(app.shows("keep"));
        app.press_key("mod+w").unwrap();
        assert_eq!(
            app.pending_dialog().and_then(|d| d.title.as_deref()),
            Some("Leave this notebook?"),
            "{os:?}"
        );
    }
}

#[test]
fn control_navigation_skips_disabled_commands_and_handles_empty_results() {
    let mut app = launch(Root::of::<App>());
    app.press_key("m").unwrap();
    app.press_key("p").unwrap();
    app.wait_for("id:palette").unwrap();
    for key in ["z", "z", "z", "ctrl+n", "ctrl+p", "enter"] {
        app.press_key(key).unwrap();
    }
    app.wait_for("text:No matching commands").unwrap();
    app.press_key("escape").unwrap();
    // Skip Interrupt and Restart, then return to Run cell and insert below.
    for key in ["down", "down", "ctrl+n", "ctrl+p", "enter"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("Cell 2 of 2"));
    app.wait_for("id:editor").unwrap();
}

#[test]
fn shortcuts_are_searchable_and_fuzzy_commands_restore_the_editor() {
    let mut app = launch(Root::of::<App>());
    app.press_key("shift+/").unwrap();
    app.wait_for("id:shortcuts").unwrap();
    for key in ["t", "h", "e", "m", "e"] {
        app.press_key(key).unwrap();
    }
    app.wait_for("text:No matching shortcuts").unwrap();
    for key in ["escape", "r", "c", "a", "enter"] {
        app.press_key(key).unwrap();
    }
    app.wait_for("id:editor").unwrap();
    assert!(app.shows("Cell 2 of 2"));
    app.press_key("mod+k").unwrap();
    for key in ["s", "t", "o", "p"] {
        app.press_key(key).unwrap();
    }
    app.wait_for("text:Interrupt execution").unwrap();
    app.press_key("mod+k").unwrap();
    app.wait_for("id:editor").unwrap();
    for key in ["p", "e", "t", "w", "o", "r", "g", "shift+/", "escape"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("petworg?"));
}

#[test]
fn command_mode_handles_markdown_raw_reordering_and_output() {
    let mut app = start();
    app.press("id:short").unwrap();
    app.press_key("o").unwrap();
    app.wait_for("text:Output hidden").unwrap();
    app.press_key("o").unwrap();
    app.wait_for("id:output-1").unwrap();
    app.press_key("mod+backspace").unwrap();
    app.wait_for_gone("id:output-1", Duration::from_secs(1))
        .unwrap();
    for key in ["shift+g", "shift+a", "escape"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("Cell 1000 of 1001"));
    assert!(app.shows("Markdown"));
    app.press_key("r").unwrap();
    assert!(app.shows("Raw"));
    app.press_key("alt+j").unwrap();
    assert!(app.shows("Cell 1001 of 1001"));
    app.press_key("alt+k").unwrap();
    app.press_key("backspace").unwrap();
    assert!(app.shows("Cell 1000 of 1000"));
    for key in ["g", "shift+b", "escape"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("Cell 2 of 1001"));
    assert!(app.shows("Markdown"));
}

#[test]
fn diagnostics_use_the_same_control_keys_from_edit_mode() {
    let mut app = launch(Root::of::<DiagnosticNotebook>());
    app.press("id:gutter-2").unwrap();
    app.press("id:toggle-current").unwrap();
    app.press_key("enter").unwrap();
    app.press_key("f8").unwrap();
    app.wait_for("text:Second line warning").unwrap();
    app.press_key("shift+f8").unwrap();
    app.wait_for("text:First line error").unwrap();
    app.press_key("mod+shift+m").unwrap();
    app.wait_for("id:diagnostic-list").unwrap();
    app.press_key("ctrl+n").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("text:Edit   ·   Ln 2, Col 1").unwrap();
}

#[test]
fn saving_and_closing_follow_the_focused_notebook() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.ipynb");
    let second = dir.path().join("second.ipynb");
    let mut app = launch(crate::root());
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "first_value").unwrap();
    app.press_key("escape").unwrap();
    app.press_key("mod+n").unwrap();
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "second_value").unwrap();
    app.press_key("escape").unwrap();
    app.on_save_dialog(Some(second.clone())).unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:second.ipynb").unwrap();
    assert_eq!(
        Document::open(&second).unwrap().cells[0].source(),
        "second_value"
    );
    app.press("text:first_value").unwrap();
    app.on_save_dialog(Some(first.clone())).unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:first.ipynb").unwrap();
    assert_eq!(
        Document::open(&first).unwrap().cells[0].source(),
        "first_value"
    );
    app.press_key("mod+w").unwrap();
    assert_eq!(app.window_ids().unwrap().len(), 1);
    assert!(app.shows("second.ipynb"));
    assert!(!app.quit());
}

#[test]
fn quit_checks_all_windows_before_closing_any() {
    use nsh_testing::DialogAnswer;
    let mut app = launch(crate::root());
    app.answer_dialogs_myself();
    app.press_key("b").unwrap();
    app.press_key("escape").unwrap();
    app.press_key("mod+n").unwrap();
    app.press_key("m").unwrap();
    let ids = app.window_ids().unwrap();
    assert_eq!(ids.len(), 2);
    app.quit_request().unwrap();
    app.answer_dialog(DialogAnswer::Press("Discard and close".into()))
        .unwrap();
    app.answer_dialog(DialogAnswer::Press("Cancel".into()))
        .unwrap();
    assert!(!app.quit());
    assert_eq!(app.window_ids().unwrap(), ids);
    app.quit_request().unwrap();
    for _ in 0..2 {
        app.answer_dialog(DialogAnswer::Press("Discard and close".into()))
            .unwrap();
    }
    assert!(app.quit());
}

#[test]
fn mac_reopen_can_create_another_notebook_after_the_last_close() {
    let mut app = launch(crate::root());
    app.press_window_close("main").unwrap();
    assert!(app.window_ids().unwrap().is_empty());
    assert!(!app.quit());
    app.reopen().unwrap();
    app.wait_for("id:cell-1").unwrap();
    assert_eq!(app.window_ids().unwrap().len(), 1);
    app.press_key("mod+n").unwrap();
    assert_eq!(app.window_ids().unwrap().len(), 2);
}

#[test]
fn file_events_reuse_clean_blanks_and_refocus_an_existing_document() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first file.ipynb");
    let second = dir.path().join("second.ipynb");
    let third = dir.path().join("third.ipynb");
    for path in [&first, &second, &third] {
        Document::blank().save(path.clone()).unwrap();
    }
    let mut app = launch(crate::root());
    let url = url::Url::from_file_path(&first).unwrap();
    app.open_with_url(url.as_str()).unwrap();
    app.wait_for("text:first file.ipynb").unwrap();
    assert_eq!(app.window_ids().unwrap(), ["main"]);
    app.press_key("b").unwrap();
    app.press_key("escape").unwrap();
    app.on_open_dialog(vec![second, third]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:second.ipynb").unwrap();
    app.wait_for("text:third.ipynb").unwrap();
    assert_eq!(app.window_ids().unwrap().len(), 3);
    app.open_with_url(url.as_str()).unwrap();
    let start = std::time::Instant::now();
    while !app.window_state("main").unwrap().unwrap().focused {
        assert!(start.elapsed() < Duration::from_secs(2));
        app.wait(Duration::from_millis(10)).unwrap();
    }
    assert_eq!(app.window_ids().unwrap().len(), 3);
    app.press_key("mod+s").unwrap();
    app.wait_for("text:first file.ipynb").unwrap();
    assert_eq!(Document::open(&first).unwrap().cells.len(), 2);
}

#[test]
fn save_as_cannot_overwrite_another_open_notebook() {
    use nsh_testing::DialogAnswer;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("owned.ipynb");
    Document::blank().save(path.clone()).unwrap();
    let mut app = launch(crate::root());
    app.on_open_dialog(vec![path.clone()]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:owned.ipynb").unwrap();
    app.press_key("mod+n").unwrap();
    app.press_key("b").unwrap();
    app.answer_dialogs_myself();
    let subdir = dir.path().join("subdir");
    std::fs::create_dir(&subdir).unwrap();
    app.on_save_dialog(Some(subdir.join("../owned.ipynb")))
        .unwrap();
    app.press_key("mod+shift+s").unwrap();
    let start = std::time::Instant::now();
    while app.pending_dialog().is_none() {
        assert!(start.elapsed() < Duration::from_secs(2));
        app.wait(Duration::from_millis(10)).unwrap();
    }
    assert!(
        app.pending_dialog()
            .unwrap()
            .message
            .as_ref()
            .unwrap()
            .contains("another window")
    );
    app.answer_dialog(DialogAnswer::Press("OK".into())).unwrap();
    assert_eq!(Document::open(&path).unwrap().cells.len(), 1);
    let copy = dir.path().join("copy.ipynb");
    app.on_save_dialog(Some(copy.clone())).unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:copy.ipynb").unwrap();
    assert_eq!(Document::open(&copy).unwrap().cells.len(), 2);
}

#[test]
fn cell_clipboard_is_a_snapshot_and_duplicate_does_not_replace_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("copies.ipynb");
    let mut doc = Document::blank();
    doc.cells[0].edit("original");
    doc.cells[0].count = Some(42);
    doc.cells[0].outputs.push(Output::new(json!({
        "output_type":"stream", "name":"stdout", "text":"result"
    })));
    doc.cells
        .push(Cell::new(CellId(2), "# Heading".into(), Kind::Markdown));
    let source = dir.path().join("source.ipynb");
    let outputs = doc.cells[0].outputs.clone();
    doc.save(source.clone()).unwrap();
    let mut app = launch(Root::of::<App>());
    app.on_open_dialog(vec![source]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:source.ipynb").unwrap();
    assert!(!app.shows("Commands"));
    for key in ["v", "shift+v", "c", "z"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("source.ipynb"));
    assert!(app.shows("Cell 1 of 2"));
    for key in ["mod+backspace", "j", "d", "shift+v", "v"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("Cell 4 of 5"));
    app.press_key("mod+z").unwrap();
    app.on_save_dialog(Some(path.clone())).unwrap();
    app.press_key("mod+shift+s").unwrap();
    app.wait_for("text:copies.ipynb").unwrap();
    let saved = Document::open(&path).unwrap();
    assert_eq!(
        saved.cells.iter().map(Cell::source).collect::<Vec<_>>(),
        ["original", "# Heading", "original", "original", "# Heading"]
    );
    assert!(saved.cells[0].outputs.is_empty());
    for i in [2, 3] {
        assert_eq!(saved.cells[i].count, Some(42));
        assert_eq!(saved.cells[i].outputs, outputs);
    }
    assert_eq!(saved.cells[4].kind, Kind::Markdown);
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let ids: std::collections::HashSet<_> = raw["cells"]
        .as_array()
        .unwrap()
        .iter()
        .map(|cell| cell["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 5);
}

#[test]
fn undoing_the_last_cut_preserves_text_history_and_the_replacement() {
    let mut app = launch(Root::of::<App>());
    app.press_key("enter").unwrap();
    for key in ["c", "x", "v", "d", "z", "shift+v", "shift+z", "escape"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("cxvdzVZ"));
    app.press_key("x").unwrap();
    assert!(app.shows("Cell 1 of 1"));
    assert!(app.shows("Write code…"));
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "replacement").unwrap();
    app.press_key("escape").unwrap();
    app.press_key("z").unwrap();
    assert!(app.shows("cxvdzVZ"));
    assert_eq!(app.screen().count("id:cell-1").unwrap(), 0);
    app.press_key("mod+z").unwrap();
    assert!(app.shows("cxvdzV"));
    app.press_key("shift+z").unwrap();
    assert!(app.shows("replacement"));
    app.press_key("z").unwrap();
    assert!(app.shows("cxvdzV"));
    app.press_key("v").unwrap();
    assert!(app.shows("cxvdzVZ"));
    app.press_key("shift+z").unwrap();
    assert!(app.shows("Cell 2 of 2"));
}

#[test]
fn structural_undo_follows_operations_across_navigation_and_recycling() {
    let mut app = start();
    app.press("id:short").unwrap();
    for key in ["m", "alt+j", "x", "shift+g", "z"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("Cell 2 of 1000"));
    assert!(app.shows("Markdown"));
    app.press_key("z").unwrap();
    assert!(app.shows("Cell 1 of 1000"));
    app.press_key("z").unwrap();
    assert!(app.shows("Code"));
    assert!(contains(&app, "record-000"));
    app.press_key("mod+backspace").unwrap();
    assert!(!contains(&app, "record-000"));
    app.press_key("z").unwrap();
    assert!(contains(&app, "record-000"));
    app.press_key("shift+z").unwrap();
    assert!(!contains(&app, "record-000"));
    app.press_key("b").unwrap();
    app.type_text("id:editor", "remember me").unwrap();
    for key in ["escape", "shift+g", "z"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("Cell 1 of 1000"));
    assert!(!app.shows("remember me"));
    app.press_key("shift+z").unwrap();
    assert!(app.shows("Cell 2 of 1001"));
    assert!(app.shows("remember me"));
    app.press_key("delete").unwrap();
    assert!(!app.shows("remember me"));
    app.press_key("z").unwrap();
    assert!(app.shows("remember me"));
}

#[test]
fn clipboard_crosses_notebook_windows_but_undo_does_not() {
    let mut app = launch(crate::root());
    app.press_key("shift+b").unwrap();
    app.type_text("id:editor", "shared").unwrap();
    for key in ["escape", "c", "mod+n", "v"] {
        app.press_key(key).unwrap();
    }
    assert_eq!(app.window_ids().unwrap().len(), 2);
    assert_eq!(app.screen().count("text:shared").unwrap(), 2);
    app.press_key("z").unwrap();
    app.press_key("z").unwrap();
    assert_eq!(app.screen().count("text:shared").unwrap(), 1);
}

#[test]
fn edit_menu_keeps_text_roles_and_tracks_the_active_notebook() {
    use nsh_core::desktop::{DesktopCommand, MenuItem, MenuRole};

    fn submenu<'a>(items: &'a [MenuItem], name: &str) -> &'a [MenuItem] {
        items
            .iter()
            .find_map(|item| match item {
                MenuItem::Submenu { label, items, .. } if label == name => Some(items.as_slice()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {name} menu"))
    }

    fn edit(app: &Headless) -> &[MenuItem] {
        let bar = app
            .screen()
            .commands()
            .iter()
            .rev()
            .find_map(|(_, command)| {
                if let nsh_core::Command::Desktop(command) = command
                    && let DesktopCommand::SetMenu(Some(items)) = &**command
                {
                    return Some(items.as_ref());
                }
                None
            })
            .unwrap();
        submenu(bar, "Edit")
    }

    let mut app = launch(crate::root());
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    let roles = edit(&app)
        .iter()
        .filter_map(|item| match item {
            MenuItem::Action(action) => Some((action.label.as_str(), action.role.unwrap())),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        roles,
        [
            ("Undo", MenuRole::Undo),
            ("Redo", MenuRole::Redo),
            ("Cut", MenuRole::Cut),
            ("Copy", MenuRole::Copy),
            ("Paste", MenuRole::Paste),
            ("Select All", MenuRole::SelectAll),
        ]
    );

    let enabled = |app: &Headless, label: &str| {
        submenu(edit(app), "Cell")
            .iter()
            .find_map(|item| match item {
                MenuItem::Action(action) if action.label == label => Some(action.enabled),
                _ => None,
            })
            .unwrap()
    };
    assert!(!enabled(&app, "Paste cell below"));
    assert!(!enabled(&app, "Undo cell operation"));
    app.press_key("escape").unwrap();
    app.press_key("c").unwrap();
    app.press_key("v").unwrap();
    assert!(enabled(&app, "Undo cell operation"));
    assert!(enabled(&app, "Move cell up"));
    app.press_key("mod+n").unwrap();
    assert!(enabled(&app, "Paste cell below"));
    assert!(!enabled(&app, "Undo cell operation"));
    assert!(!enabled(&app, "Move cell up"));
}

#[test]
fn cell_menu_and_palette_share_clipboard_and_history() {
    let mut app = start();
    app.press("id:cell-actions").unwrap();
    app.choose_menu_item("Copy cell").unwrap();
    app.press_key("j").unwrap();
    app.press_key("mod+k").unwrap();
    for key in ["p", "a", "s", "t", "e", "enter"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("Cell 3 of 1001"));
    app.press("id:cell-actions").unwrap();
    app.choose_menu_item("Undo cell operation").unwrap();
    assert!(app.shows("Cell 2 of 1000"));
    app.press("id:cell-actions").unwrap();
    app.choose_menu_item("Redo cell operation").unwrap();
    assert!(app.shows("Cell 3 of 1001"));
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn undo_cut_ignores_results_from_the_removed_execution() {
    let mut doc = Document::blank();
    doc.cells[0].edit(
        "from pathlib import Path\nimport time\nprint('started', flush=True)\nfor _ in range(500):\n    if Path('resume').exists():\n        break\n    time.sleep(0.02)\nprint('late')",
    );
    let (mut app, tmp) = open_python_notebook(doc);
    app.press_key("mod+enter").unwrap();
    app.wait_for_within("text:started", Duration::from_secs(35))
        .unwrap();
    app.press_key("x").unwrap();
    app.press_key("z").unwrap();
    assert!(app.shows("started"));
    std::fs::write(tmp.path().join("resume"), "").unwrap();
    app.wait_for("text:Idle").unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    assert_eq!(saved.cells[0].count, None);
    assert_eq!(saved.cells[0].outputs.len(), 1);
    assert_eq!(saved.cells[0].outputs[0].0["text"], "started\n");
}

#[test]
fn composition_is_transient_until_commit_and_escape_returns_to_navigation() {
    let mut app = start();
    app.press_key("down").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    let reading = "\u{306b}\u{307b}\u{3093}";
    let committed = "\u{65e5}\u{672c}";
    app.compose("id:editor", reading).unwrap();
    app.compose("id:editor", committed).unwrap();
    app.type_text("id:editor", committed).unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:editor", Duration::from_secs(1))
        .unwrap();
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|s| s.starts_with(&format!("{committed}# Reconstruct")))
    );
    app.press_key("mod+z").unwrap();
    assert!(
        app.screen()
            .texts()
            .iter()
            .all(|s| !s.contains(reading) && !s.contains(committed))
    );
    app.press_key("up").unwrap();
    assert!(app.shows("Cell 1 of 1000"));
}

#[test]
fn composing_input_suppresses_notebook_shortcuts() {
    let mut app = start();
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    app.compose("id:editor", "\u{306b}").unwrap();
    app.press_key("shift+enter").unwrap();
    assert!(app.shows("Cell 1 of 1000"));
    assert_eq!(app.screen().count("id:editor").unwrap(), 1);
}

#[test]
fn caret_survives_a_round_trip_to_the_last_cell() {
    let mut app = start();
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "before").unwrap();
    app.press("id:last").unwrap();
    app.wait_for("id:cell-1000").unwrap();
    app.press("id:first").unwrap();
    app.wait_for("id:cell-1").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("id:editor").unwrap();
    app.type_text("id:editor", "after").unwrap();
    app.press_key("escape").unwrap();
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|s| s.starts_with("beforeafterimport"))
    );
}

#[test]
fn palette_filters_and_restores_the_active_editor() {
    let mut app = launch(Root::of::<crate::ui::App>());
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "hello").unwrap();
    app.press_key("mod+shift+p").unwrap();
    app.wait_for("id:palette").unwrap();
    for key in ["d", "a", "r", "k"] {
        app.press_key(key).unwrap();
    }
    app.press_key("enter").unwrap();
    app.wait_for_gone("id:palette", Duration::from_secs(1))
        .unwrap();
    app.wait_for("id:editor").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("id:source-1").unwrap();
    assert!(app.screen().texts().iter().any(|t| t.contains("hello")));
    app.press("id:commands").unwrap();
    app.wait_for("id:palette").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:palette", Duration::from_secs(1))
        .unwrap();
}

#[test]
fn agent_composer_owns_return_and_keeps_the_unsent_draft() {
    let mut app = launch(crate::root());
    app.press_key("mod+shift+a").unwrap();
    app.wait_for("id:agent-input").unwrap();
    let layout = |selector| app.screen().layout(selector).unwrap().unwrap().bounds;
    let cell = layout("id:cell-1");
    assert!(cell.origin.x + cell.size.width <= layout("id:agent-panel").origin.x);
    assert_eq!(app.screen().count("id:agent-close").unwrap(), 0);
    assert_eq!(app.screen().count("id:agent-model").unwrap(), 1);
    assert!(app.shows("Model"));
    app.type_text("id:agent-input", "work").unwrap();
    assert_eq!(app.screen().count("id:agent-model").unwrap(), 1);
    assert!(app.shows("Model"));
    app.press_key("shift+enter").unwrap();
    assert!(app.shows("Cell 1 of 1"));
    app.compose("id:agent-input", "仮名").unwrap();
    app.press_key("enter").unwrap();
    assert_eq!(app.screen().count("id:agent-send").unwrap(), 1);
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:agent-panel", Duration::from_secs(1))
        .unwrap();
    app.press("id:agent").unwrap();
    app.wait_for("id:agent-send").unwrap();
    app.press("id:agent-attach").unwrap();
    app.choose_menu_item("Attach cell").unwrap();
    app.wait_for("id:agent-attachment").unwrap();
    app.press("id:agent-attachment").unwrap();
    app.wait_for_gone("id:agent-attachment", Duration::from_secs(1))
        .unwrap();
}

#[component]
fn ChatSelection() -> impl IntoElement {
    desktop::window().id("main").content(|| {
        let workspace = Workspace::new(super::super::files::Windows::new(), Document::blank());
        let s = Session::new(workspace, workspace.take());
        s.toggle_agent();
        s.agent
            .sample_exchange("12341234", "**Answer**\n\nselect-me");
        super::super::notebook(s)
    })
}

#[test]
fn question_copy_appears_below_the_bubble_without_shifting_the_reply() {
    let mut app = launch(Root::of::<ChatSelection>());
    app.wait_for("id:agent-answer").unwrap();
    let bounds = |app: &Headless, id| app.screen().layout(id).unwrap().unwrap().bounds;
    let opacity = |app: &Headless| {
        app.screen()
            .view_style("id:agent-copy-question")
            .unwrap()
            .unwrap()
            .effective_opacity
    };
    let question = bounds(&app, "id:agent-question");
    let copy = bounds(&app, "id:agent-copy-question");
    let reply = bounds(&app, "id:agent-answer");
    assert!(question.origin.x > reply.origin.x);
    assert_eq!(
        question.origin.x + question.size.width,
        copy.origin.x + copy.size.width
    );
    assert!(copy.origin.y >= question.origin.y + question.size.height);
    assert!(reply.origin.y > copy.origin.y + copy.size.height);
    assert_eq!(opacity(&app), 0.);
    app.hover("id:agent-question").unwrap();
    assert_eq!(opacity(&app), 1.);
    app.hover("id:agent-copy-question").unwrap();
    assert_eq!(opacity(&app), 1.);
    assert_eq!(bounds(&app, "id:agent-answer"), reply);
    app.hover("id:agent-answer").unwrap();
    assert_eq!(opacity(&app), 0.);
}

#[test]
fn chat_messages_support_selection_and_full_source_copy() {
    let mut app = launch(Root::of::<ChatSelection>());
    app.wait_for("id:agent-answer").unwrap();
    for (line, expected, id, whole) in [
        // The drag starts at the center of the fitted bubble, between identical halves.
        ("12341234", "1234", "agent-copy-question", "12341234"),
        (
            "select-me",
            "select-me",
            "agent-copy-answer",
            "**Answer**\n\nselect-me",
        ),
    ] {
        app.type_text("id:agent-input", "draft").unwrap();
        app.press_key("mod+a").unwrap();
        let selector = format!("text:{line}");
        let bounds = app.screen().layout(&selector).unwrap().unwrap().bounds;
        app.drag(
            &selector,
            Point::new(bounds.size.width * -0.5, px(0.)),
            Default::default(),
        )
        .unwrap();
        app.press_key("mod+c").unwrap();
        assert_eq!(app.screen().clipboard(), Some(expected));
        app.press(&format!("id:{id}")).unwrap();
        app.wait_until("copy message", Duration::from_secs(1), |screen| {
            screen.clipboard() == Some(whole)
        })
        .unwrap();
    }
}

#[test]
fn chat_divider_drags_horizontally() {
    let mut app = launch(Root::of::<ChatSelection>());
    let width = |app: &Headless| {
        app.screen()
            .layout("id:agent-panel")
            .unwrap()
            .unwrap()
            .bounds
            .size
            .width
    };
    let initial = width(&app);
    app.drag(
        "id:agent-divider",
        Point::new(px(-45.), px(0.)),
        Default::default(),
    )
    .unwrap();
    assert!(width(&app) > initial);
}
