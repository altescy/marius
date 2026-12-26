use super::*;
use crate::ui::App;

fn contains(app: &Headless, text: &str) -> bool {
    app.screen().texts().iter().any(|v| v.contains(text))
}

#[test]
fn composition_prevents_notebook_shortcuts() {
    let mut app = launch(Root::of::<App>());
    app.press_key("enter").unwrap();
    for key in [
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
        assert_eq!(app.screen().count("id:palette").unwrap(), 0, "{key}");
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
