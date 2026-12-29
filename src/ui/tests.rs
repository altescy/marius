mod input;
#[cfg(unix)]
mod performance;

use std::time::Duration;

use super::{files::Workspace, session::Session};
use marius::{
    ipynb::Document,
    notebook::{Cell, CellId, Kind, Output},
};
use nsh_core::{
    element::{Root, desktop},
    prelude::*,
};
use serde_json::json;

fn numbered_lines(count: usize) -> String {
    (0..count)
        .map(|i| format!("record-{i:03}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[component]
fn LargeNotebook() -> impl IntoElement {
    desktop::window().id("main").content(|| {
        let mut doc = Document::blank();
        doc.cells = (1..=1000)
            .map(|i| {
                let code = match i {
                    1 => "import math".to_owned(),
                    2 => "# Reconstruct".to_owned(),
                    750 => numbered_lines(240),
                    _ => format!("print({i})\n").repeat(i as usize % 6 + 1),
                };
                Cell::new(CellId(i), code, Kind::Code)
            })
            .collect();
        let workspace = Workspace::new(super::files::Windows::new(), doc);
        let session = Session::new(workspace, workspace.take());
        let inject = move |lines: usize| {
            session.current().cell.update(|cell| {
                cell.outputs = vec![Output::new(
                    json!({"output_type":"stream","name":"stdout","text":numbered_lines(lines)}),
                )];
            })
        };
        let control = |id: &str, f: Box<dyn Fn()>| view().test_id(id).size(px(20.0)).on_press(f);
        view()
            .flex_1()
            .child(
                view()
                    .flex_row()
                    .child(control("first", Box::new(move || session.jump(0))))
                    .child(control("middle", Box::new(move || session.jump(499))))
                    .child(control("last", Box::new(move || session.jump(999))))
                    .child(control("short", Box::new(move || inject(2))))
                    .child(control("long", Box::new(move || inject(12))))
                    .child(control("stream", Box::new(move || inject(240))))
                    .child(control(
                        "halfway",
                        Box::new(move || session.list.scroll_to_offset(px(2180.), false)),
                    ))
                    .child(control(
                        "bottom",
                        Box::new(move || session.list.scroll_to_offset(px(4140.), false)),
                    ))
                    .child(control("source", Box::new(move || session.jump(749)))),
            )
            .child(super::notebook(session))
    })
}

use nsh_engine::EngineConfig;
use nsh_testing::Headless;

fn start() -> Headless {
    launch(Root::of::<LargeNotebook>())
}

#[component]
fn OutlineNotebook() -> impl IntoElement {
    desktop::window().id("main").content(|| {
        let mut doc = Document::blank();
        doc.cells = (1..=120)
            .map(|n| {
                let (source, kind) = match n {
                    1 => (
                        "# Report\n\n## **売上** [analysis](https://example.org)".into(),
                        Kind::Markdown,
                    ),
                    2 => ("# Raw".into(), Kind::Raw),
                    3 => ("~~~\n# Example\n~~~".into(), Kind::Markdown),
                    90 => ("Results\n-------".into(), Kind::Markdown),
                    120 => ("# Report".into(), Kind::Markdown),
                    _ => ("# Comment".into(), Kind::Code),
                };
                Cell::new(CellId(n), source, kind)
            })
            .collect();
        super::workspace(super::files::Windows::new(), doc)
    })
}

#[test]
fn outline_keeps_the_footer_and_scrolls_to_recycled_cells_in_both_appearances() {
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let mut config = EngineConfig::new(Root::of::<OutlineNotebook>().tokens(super::tokens()));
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
            ColorScheme::Dark => super::theme::SELECTION.dark,
            _ => super::theme::SELECTION.light,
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
        super::workspace(super::files::Windows::new(), doc)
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

fn launch(root: Root) -> Headless {
    let mut config = EngineConfig::new(root.tokens(super::tokens()));
    config.viewport = nsh_core::prelude::Size::new(px(980.0), px(780.0));
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.content_culling = true;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:cell-1").unwrap();
    app
}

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

#[component]
fn DiagnosticNotebook() -> impl IntoElement {
    use nsh_base::{EditorDiagnostic, EditorDiagnosticSeverity, EditorPosition, EditorRange};
    desktop::window().id("main").content(|| {
        let mut doc = Document::blank();
        // Keep the fixture independent of installed Python tools.
        std::sync::Arc::make_mut(&mut doc.fields).insert(
            "metadata".into(),
            json!({"kernelspec":{"name":"test","language":"julia"}}),
        );
        doc.cells = (1..=12)
            .map(|i| Cell::new(CellId(i), "a\nb".into(), Kind::Code))
            .collect();
        let workspace = Workspace::new(super::files::Windows::new(), doc);
        let session = Session::new(workspace, workspace.take());
        let toggle = move |i: usize| {
            let row = session.rows.with_untracked(|rows| rows[i]);
            if i == 0 {
                let revision = row.cell.with_untracked(Cell::source_revision);
                row.last_run
                    .set(Some((revision, marius::kernel::Outcome::Completed)));
            }
            row.diagnostics.update(|items| {
                if !items.is_empty() {
                    items.clear();
                    return;
                }
                let mut warning = EditorDiagnostic::default();
                warning.range =
                    EditorRange::new(EditorPosition::new(1, 0), EditorPosition::new(1, 1));
                warning.severity = EditorDiagnosticSeverity::Warning;
                warning.message = "Second line warning".into();
                if i != 0 {
                    let mut error = EditorDiagnostic::default();
                    error.message = "First line error".into();
                    items.push(error);
                }
                items.push(warning);
            });
        };
        view()
            .flex_1()
            .child(
                view()
                    .flex_row()
                    .child(
                        view()
                            .test_id("toggle-first")
                            .size(px(20.0))
                            .on_press(move || toggle(0)),
                    )
                    .child(
                        view()
                            .test_id("toggle-current")
                            .size(px(20.0))
                            .on_press(move || toggle(session.selected.get_untracked())),
                    ),
            )
            .child(super::notebook(session))
    })
}

#[test]
fn diagnostics_float_without_moving_the_editor() {
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let mut config =
            EngineConfig::new(Root::of::<DiagnosticNotebook>().tokens(super::tokens()));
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
        let bg = super::theme::POPOVER;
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
fn linux_file_popup_and_windows_menu_shortcut_save_the_document() {
    use nsh_core::platform::Os;
    let dir = tempfile::tempdir().unwrap();
    for os in [Os::Linux, Os::Windows] {
        let mut config = EngineConfig::new(Root::of::<super::App>().tokens(super::tokens()));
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
    let mut config = EngineConfig::new(Root::of::<super::App>().tokens(super::tokens()));
    config.environment.os = nsh_core::platform::Os::Linux;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:tools").unwrap();
    assert_eq!(app.screen().count("id:project-tools").unwrap(), 0);
    app.press("id:tools").unwrap();
    app.choose_menu_item("Off").unwrap();
    app.wait_for("text:Python tools off").unwrap();
}

#[test]
fn markdown_preview_typesets_inline_and_display_math_and_preserves_code() {
    let mut app = launch(Root::of::<super::App>());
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
fn edit_save_reopen_and_delete() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.ipynb");
    let mut app = launch(Root::of::<super::App>());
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

#[cfg(unix)]
fn prepare_python_notebook(doc: Document) -> (Headless, tempfile::TempDir) {
    use nsh_testing::DialogAnswer;
    use std::{fs, os::unix::fs::symlink};
    let python = std::env::var_os("MARIUS_TEST_PYTHON").unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let env = tmp.path().join(".venv/bin");
    let root = std::path::Path::new(&python)
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    if root.join("pyvenv.cfg").is_file() {
        symlink(root, tmp.path().join(".venv")).unwrap();
    } else {
        fs::create_dir_all(&env).unwrap();
        symlink(&python, env.join("python")).unwrap();
    }
    let path = tmp.path().join("analysis.ipynb");
    doc.save(path.clone()).unwrap();

    let mut app = launch(Root::of::<super::App>());
    app.on_dialog(|dialog| match dialog.title.as_deref() {
        Some("Run Python on this computer?") => DialogAnswer::Press("Run".into()),
        Some("Restart Python?") => DialogAnswer::Press("Restart".into()),
        _ => panic!("unexpected dialog: {dialog:?}"),
    });
    app.on_open_dialog(vec![path]).unwrap();
    (app, tmp)
}

#[cfg(unix)]
fn open_python_notebook(doc: Document) -> (Headless, tempfile::TempDir) {
    let (mut app, tmp) = prepare_python_notebook(doc);
    app.press_key("mod+o").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    app.wait_for("text:Python · .venv").unwrap();
    (app, tmp)
}

#[test]
fn cell_menu_enables_only_ranges_with_runnable_code() {
    let mut app = launch(crate::root());
    let available = |app: &mut Headless| {
        app.press("id:cell-actions").unwrap();
        let menu = app.menu().unwrap();
        app.close_menu().unwrap();
        ["Run above", "Run below"].map(|label| {
            !menu
                .iter()
                .find(|item| item.label == label)
                .unwrap()
                .disabled
        })
    };
    assert_eq!(available(&mut app), [false, false]);
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "1").unwrap();
    for key in ["escape", "shift+b"] {
        app.press_key(key).unwrap();
    }
    app.type_text("id:editor", "# Notes").unwrap();
    app.press_key("escape").unwrap();
    assert_eq!(available(&mut app), [true, false]);
    app.press_key("up").unwrap();
    assert_eq!(available(&mut app), [false, false]);
    app.press_key("down").unwrap();
    app.press_key("b").unwrap();
    app.type_text("id:editor", "2").unwrap();
    app.press_key("escape").unwrap();
    app.press_key("up").unwrap();
    assert_eq!(available(&mut app), [true, true]);
    app.press_key("up").unwrap();
    assert_eq!(available(&mut app), [false, true]);
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn cell_menu_runs_above_and_below_in_order_without_running_the_selection() {
    let mut doc = Document::blank();
    doc.cells[0].edit("value = 40");
    for (id, source, kind) in [
        (2, "raise AssertionError", Kind::Markdown),
        (3, "value += 1", Kind::Code),
        (4, "raise AssertionError", Kind::Code),
        (5, "value += 1", Kind::Code),
        (6, "raise AssertionError", Kind::Raw),
        (7, "   ", Kind::Code),
        (8, "print(value)", Kind::Code),
    ] {
        doc.cells.push(Cell::new(CellId(id), source.into(), kind));
    }
    let (mut app, tmp) = open_python_notebook(doc);
    for _ in 0..3 {
        app.press_key("down").unwrap();
    }
    app.press("id:cell-actions").unwrap();
    app.choose_menu_item("Run above").unwrap();
    app.wait_for_within("id:completed-3", Duration::from_secs(35))
        .unwrap();
    assert!(app.shows("Cell 4 of 8"));
    assert_eq!(app.screen().count("id:completed-5").unwrap(), 0);
    app.press("id:cell-actions").unwrap();
    app.choose_menu_item("Run below").unwrap();
    app.wait_for("text:Idle").unwrap();
    assert!(app.shows("Cell 4 of 8"));
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    let counts: Vec<_> = saved.cells.iter().map(|cell| cell.count).collect();
    assert_eq!(
        counts,
        [Some(1), None, Some(2), None, Some(3), None, None, Some(4)]
    );
    assert_eq!(saved.cells[7].outputs[0].0["text"], "42\n");
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn run_all_uses_ordered_code_snapshots_and_allows_individual_runs() {
    let mut doc = Document::blank();
    doc.cells[0].edit("value = 40");
    for (id, source, kind) in [
        (2, "raise AssertionError", Kind::Markdown),
        (3, "   ", Kind::Code),
        (4, "raise AssertionError", Kind::Raw),
        (
            5,
            "from pathlib import Path\nimport time\nprint('waiting', flush=True)\nfor _ in range(500):\n    if Path('resume').exists():\n        break\n    time.sleep(0.02)",
            Kind::Code,
        ),
        (6, "snapshot = value + 2", Kind::Code),
    ] {
        doc.cells.push(Cell::new(CellId(id), source.into(), kind));
    }
    let (mut app, tmp) = open_python_notebook(doc);
    app.press_key("down").unwrap();
    let button = |app: &Headless, selector| app.screen().layout(selector).unwrap().unwrap().bounds;
    let before = button(&app, "id:run-all");
    app.press("id:run-all").unwrap();
    app.wait_for_within("text:waiting", Duration::from_secs(35))
        .unwrap();
    assert!(app.shows("Cell 2 of 6"));
    assert!(app.shows("2/3"));
    assert_eq!(button(&app, "id:interrupt"), before);
    assert_eq!(app.screen().count("id:run-all").unwrap(), 0);
    app.wait_for("id:queued-6").unwrap();
    app.press("id:source-6").unwrap();
    app.press_key("mod+a").unwrap();
    app.type_text("id:editor", "print(snapshot + 1)").unwrap();
    app.press("id:run").unwrap();
    app.wait_for("text:Running · 2 queued").unwrap();
    std::fs::write(tmp.path().join("resume"), "").unwrap();
    app.wait_for("text:Idle").unwrap();
    app.wait_for("text:43").unwrap();
    assert_eq!(button(&app, "id:run-all"), before);
    assert_eq!(app.screen().count("id:run-progress").unwrap(), 0);
    assert!(app.shows("[4]"));
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn run_all_stop_is_local_to_the_window_and_cancels_the_tail() {
    let mut doc = Document::blank();
    doc.cells[0].edit("import time\nprint('waiting', flush=True)\ntime.sleep(20)");
    doc.cells
        .push(Cell::new(CellId(2), "tail = True".into(), Kind::Code));
    let (mut app, _tmp) = open_python_notebook(doc);
    app.press("id:run-all").unwrap();
    app.wait_for_within("text:waiting", Duration::from_secs(35))
        .unwrap();
    app.wait_for("id:queued-2").unwrap();
    app.press_key("mod+n").unwrap();
    app.wait_for("text:Untitled.ipynb").unwrap();
    assert_eq!(app.screen().count("id:interrupt").unwrap(), 1);
    assert_eq!(app.screen().count("id:run-all").unwrap(), 1);
    assert_eq!(app.screen().count("id:run-progress").unwrap(), 1);
    app.press_key("mod+.").unwrap();
    app.press_key("mod+w").unwrap();
    app.wait_for_gone("text:Untitled.ipynb", Duration::from_secs(3))
        .unwrap();
    assert!(app.shows("1/2"));
    app.press("id:interrupt").unwrap();
    app.wait_for("id:interrupted-1").unwrap();
    app.wait_for("id:run-all").unwrap();
    assert_eq!(app.screen().count("id:queued-2").unwrap(), 0);
    assert_eq!(app.screen().count("id:run-progress").unwrap(), 0);
    app.press("id:source-2").unwrap();
    app.press_key("mod+a").unwrap();
    app.type_text("id:editor", "print('tail' in globals())")
        .unwrap();
    app.press("id:run").unwrap();
    app.wait_for("text:False").unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn run_all_from_palette_stops_on_error() {
    let mut doc = Document::blank();
    doc.cells[0].edit("1 / 0");
    doc.cells
        .push(Cell::new(CellId(2), "print(99)".into(), Kind::Code));
    let (mut app, _tmp) = open_python_notebook(doc);
    app.press_key("mod+k").unwrap();
    for key in ["r", "u", "n", "space", "a", "l", "l"] {
        app.press_key(key).unwrap();
    }
    app.wait_for("text:Run all cells").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:error-1", Duration::from_secs(35))
        .unwrap();
    app.wait_for("text:Idle").unwrap();
    assert_eq!(app.screen().count("id:output-2").unwrap(), 0);
    assert_eq!(app.screen().count("id:queued-2").unwrap(), 0);
    assert_eq!(app.screen().count("id:run-progress").unwrap(), 0);
    app.wait_for("id:run-all").unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn notebook_windows_keep_independent_live_kernels() {
    let mut first = Document::blank();
    first.cells[0].edit("shared_value = 41");
    first.cells.push(Cell::new(
        CellId(2),
        "print(shared_value + 1)".into(),
        Kind::Code,
    ));
    let (mut app, tmp) = open_python_notebook(first);
    app.press_key("mod+enter").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();

    let mut second = Document::blank();
    second.cells[0].edit("print(globals().get('shared_value', 'independent'))");
    let path = tmp.path().join("second.ipynb");
    second.save(path.clone()).unwrap();
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:second.ipynb").unwrap();
    app.wait_until("both interpreters", Duration::from_secs(5), |screen| {
        screen.count("text:Python · .venv").unwrap() == 2
    })
    .unwrap();
    app.press_key("mod+enter").unwrap();
    app.wait_for_within("text:independent", Duration::from_secs(35))
        .unwrap();
    app.wait_until("both kernels idle", Duration::from_secs(5), |screen| {
        screen.count("text:Idle").unwrap() == 2
    })
    .unwrap();
    app.answer_dialogs_myself();
    app.quit_request().unwrap();
    app.answer_dialog(nsh_testing::DialogAnswer::Press("Discard and close".into()))
        .unwrap();
    app.answer_dialog(nsh_testing::DialogAnswer::Press("Cancel".into()))
        .unwrap();
    assert_eq!(app.screen().count("text:Idle").unwrap(), 2);
    app.press_key("mod+s").unwrap();
    app.wait_for("text:second.ipynb").unwrap();
    app.press_key("mod+w").unwrap();
    app.wait_for_gone("text:second.ipynb", Duration::from_secs(10))
        .unwrap();
    assert!(app.shows("Idle"));
    app.press_key("down").unwrap();
    app.press_key("mod+enter").unwrap();
    app.wait_for("id:completed-2").unwrap();
    assert!(app.shows("42"));
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn restart_confirms_and_uses_the_save_as_directory() {
    use nsh_testing::DialogAnswer;
    let mut doc = Document::blank();
    doc.cells[0].edit("import os; print(os.path.basename(os.getcwd()))");
    let (mut app, tmp) = open_python_notebook(doc);
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    let dir = tmp.path().join("new-working-directory");
    std::fs::create_dir(&dir).unwrap();
    app.on_save_dialog(Some(dir.join("copy.ipynb"))).unwrap();
    app.press_key("mod+shift+s").unwrap();
    app.wait_for("text:copy.ipynb").unwrap();
    app.answer_dialogs_myself();
    app.press("id:restart").unwrap();
    let description = app.pending_dialog().unwrap().message.as_deref().unwrap();
    assert!(
        description.contains(&dir.canonicalize().unwrap().display().to_string()),
        "{description}"
    );
    assert!(description.contains(".venv/bin/python"), "{description}");
    app.answer_dialog(DialogAnswer::Press("Cancel".into()))
        .unwrap();
    assert!(app.shows("Idle"));
    app.press("id:restart").unwrap();
    app.answer_dialog(DialogAnswer::Press("Restart".into()))
        .unwrap();
    app.wait_for_gone("id:completed-1", Duration::from_secs(3))
        .unwrap();
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|s| s.trim() == "new-working-directory")
    );
}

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

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn display_updates_replace_all_live_outputs_and_save_without_transient_ids() {
    let mut doc = Document::blank();
    doc.cells[0].edit("from IPython.display import display\nh = display('before', display_id='shared')\nh.update('after')");
    doc.cells.push(Cell::new(
        CellId(2),
        "h.display('another')\nh.update('final')".into(),
        Kind::Code,
    ));
    doc.cells.push(Cell::new(
        CellId(3),
        "from IPython.display import update_display\nupdate_display('new' if 'h' in globals() else 'stale', display_id='shared')".into(),
        Kind::Code,
    ));
    let (mut app, tmp) = open_python_notebook(doc);
    app.press_key("shift+enter").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    assert!(app.shows("'after'"));
    app.press_key("shift+enter").unwrap();
    app.wait_for("id:completed-2").unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    for cell in &saved.cells[..2] {
        assert_eq!(cell.outputs.len(), 1);
        assert_eq!(cell.outputs[0].0["data"]["text/plain"], "'final'");
        assert!(cell.outputs[0].0.get("transient").is_none());
    }
    app.press_key("up").unwrap();
    app.press("id:cell-actions").unwrap();
    app.choose_menu_item("Clear cell output").unwrap();
    app.press_key("down").unwrap();
    app.press("id:run").unwrap();
    app.wait_for("id:completed-3").unwrap();
    assert!(app.shows("'new'"));
    assert_eq!(app.screen().count("id:output-2").unwrap(), 0);
    assert_eq!(app.screen().count("id:output-3").unwrap(), 0);
    app.press("id:restart").unwrap();
    app.wait_for_gone("id:completed-3", Duration::from_secs(3))
        .unwrap();
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-3", Duration::from_secs(35))
        .unwrap();
    assert!(app.shows("'new'"));
    assert!(!app.shows("'stale'"));
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn rerunning_invalidates_only_this_cells_output_undo_and_redo() {
    let mut doc = Document::blank();
    doc.cells[0].edit("print('after')");
    doc.cells[0].count = Some(42);
    doc.cells[0].outputs.push(Output::new(json!({
        "output_type":"stream","name":"stdout","text":"before\n"
    })));
    doc.cells.push(doc.cells[0].duplicate(CellId(2)));
    let (mut app, tmp) = open_python_notebook(doc);
    for key in ["j", "mod+backspace", "k", "mod+backspace", "mod+enter"] {
        app.press_key(key).unwrap();
    }
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    app.press_key("z").unwrap();
    app.wait_for("id:output-2").unwrap();
    assert!(app.shows("after"));
    // Undo a new clear, then run again with that clear on the redo stack.
    for key in ["k", "mod+backspace", "z", "mod+enter"] {
        app.press_key(key).unwrap();
    }
    app.wait_for("text:[2]").unwrap();
    app.press_key("shift+z").unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    assert_eq!(saved.cells[0].count, Some(2));
    assert_eq!(saved.cells[0].outputs[0].0["text"], "after\n");
    assert_eq!(saved.cells[1].count, Some(42));
    assert_eq!(saved.cells[1].outputs[0].0["text"], "before\n");
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn execution_feedback_follows_the_cell_and_hides_on_edit_or_clear() {
    let (mut app, _tmp) = open_python_notebook(Document::blank());
    app.press_key("enter").unwrap();
    let label_x = |app: &Headless| {
        app.screen()
            .layout("id:gutter-1")
            .unwrap()
            .unwrap()
            .bounds
            .origin
            .x
    };
    let before = label_x(&app);
    app.type_text("id:editor", "42").unwrap();
    app.press_key("shift+enter").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    assert_eq!(label_x(&app), before);
    assert!(app.shows("Cell 2 of 2"));
    app.press_key("escape").unwrap();
    app.press_key("alt+up").unwrap();
    app.wait_for("id:completed-1").unwrap();
    app.press("id:restart").unwrap();
    app.wait_for_gone("id:completed-1", Duration::from_secs(3))
        .unwrap();
    app.wait_for("id:output-1").unwrap();
    assert!(app.shows("[1]"));
    app.press("id:source-1").unwrap();
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    app.press_key("mod+a").unwrap();
    app.type_text("id:editor", "1 / 0").unwrap();
    assert_eq!(app.screen().count("id:completed-1").unwrap(), 0);
    app.press("id:run").unwrap();
    app.wait_for("id:error-1").unwrap();
    assert_eq!(label_x(&app), before);
    app.press_key("mod+a").unwrap();
    app.type_text(
        "id:editor",
        "import time; print(\"working\", flush=True); time.sleep(15)",
    )
    .unwrap();
    app.press("id:run").unwrap();
    app.wait_for("id:running-1").unwrap();
    app.wait_for("text:working").unwrap();
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("ZeroDivisionError"))
    );
    app.press("id:interrupt").unwrap();
    app.wait_for("id:interrupted-1").unwrap();
    assert_eq!(label_x(&app), before);
    app.press("id:cell-actions").unwrap();
    app.choose_menu_item("Clear cell output").unwrap();
    assert_eq!(app.screen().count("id:interrupted-1").unwrap(), 0);
    assert_eq!(app.screen().count("id:output-1").unwrap(), 0);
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

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel, matplotlib and nbformat"]
fn run_save_and_validate_with_python() {
    use std::process::Command;
    let python = std::env::var_os("MARIUS_TEST_PYTHON").unwrap();
    let mut doc = Document::blank();
    doc.cells[0].edit("x = 21\nprint('ready')");
    doc.cells
        .push(Cell::new(CellId(2), "2 * x".into(), Kind::Code));
    doc.cells.push(Cell::new(
        CellId(3),
        "%matplotlib inline\nimport matplotlib.pyplot as plt\nplt.plot([1, 2])\nplt.show()".into(),
        Kind::Code,
    ));
    let (mut app, tmp) = open_python_notebook(doc);
    let path = tmp.path().join("analysis.ipynb");
    app.press_key("shift+enter").unwrap();
    app.wait_for_within("id:output-1", Duration::from_secs(35))
        .unwrap();
    app.press_key("shift+enter").unwrap();
    app.wait_for("text:42").unwrap();
    app.press("id:run").unwrap();
    app.wait_for_within("id:output-3", Duration::from_secs(35))
        .unwrap();
    app.wait_for_within("text:Idle", Duration::from_secs(35))
        .unwrap();
    app.wait_for("id:view-image").unwrap();
    let figure = app
        .screen()
        .layout("id:view-image")
        .unwrap()
        .unwrap()
        .bounds;
    assert!(figure.size.height > px(320.0), "{figure:?}");
    for id in 1..=3 {
        app.wait_for(&format!("id:completed-{id}")).unwrap();
    }
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let saved = Document::open(&path).unwrap();
    assert!(
        saved.cells[2]
            .outputs
            .iter()
            .any(|output| matches!(output.display(), marius::notebook::Display::Image(_)))
    );
    let validation = r#"
import nbformat, sys
n = nbformat.read(sys.argv[1], as_version=4)
nbformat.validate(n)
assert n.cells[1].outputs[0].data["text/plain"] == "42"
"#;
    assert!(
        Command::new(python)
            .args(["-I", "-c", validation])
            .arg(path)
            .status()
            .unwrap()
            .success()
    );

    app.press("id:add-code-after-3").unwrap();
    app.type_text(
        "id:editor",
        "import time; print('old', flush=True); time.sleep(8); print('late')",
    )
    .unwrap();
    app.press_key("shift+enter").unwrap();
    app.wait_for("id:output-4").unwrap();
    app.wait_for("id:running-4").unwrap();
    app.type_text("id:editor", "print('queued')").unwrap();
    app.press("id:run").unwrap();
    app.wait_for("id:queued-5").unwrap();
    app.wait_for("text:Running · 1 queued").unwrap();
    app.press("id:restart").unwrap();
    app.wait_for_within("text:Idle", Duration::from_secs(35))
        .unwrap();
    assert_eq!(app.screen().count("id:queued-5").unwrap(), 0);
    assert_eq!(app.screen().count("id:running-4").unwrap(), 0);
    app.press_key("mod+a").unwrap();
    app.type_text("id:editor", "print('x' in globals())")
        .unwrap();
    app.press("id:run").unwrap();
    app.wait_for("id:output-5").unwrap();
    assert!(app.screen().texts().iter().any(|s| s.trim() == "False"));
    assert!(!app.screen().texts().iter().any(|s| s.trim() == "late"));
}

#[test]
fn palette_filters_and_restores_the_active_editor() {
    let mut app = launch(Root::of::<super::App>());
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

#[component]
fn TableWindow() -> impl IntoElement {
    desktop::window().id("main").content(|| {
        super::table::render(std::sync::Arc::new(marius::notebook::Table {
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
    let mut app = launch(Root::of::<super::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:Python · .venv").unwrap();
    app.wait_for("text:ty + Ruff").unwrap();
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
    let mut app = launch(Root::of::<super::App>());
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
    let mut app = launch(Root::of::<super::App>());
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
    let mut app = launch(Root::of::<super::App>());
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
fn connection_panel_accepts_input_without_editing_the_cell() {
    let mut app = launch(Root::of::<super::App>());
    app.press_key("mod+shift+p").unwrap();
    app.wait_for("id:palette").unwrap();
    for letter in ["j", "u", "p", "y", "t", "e", "r"] {
        app.press_key(letter).unwrap();
    }
    app.press_key("enter").unwrap();
    app.wait_for("id:server-url").unwrap();
    app.type_text("id:server-url", "http://example.org")
        .unwrap();
    app.type_text("id:server-token", "test-only").unwrap();
    app.press("id:fetch-kernels").unwrap();
    app.wait_for("text:Use HTTPS or a loopback HTTP address.")
        .unwrap();
    app.press("id:close-panel").unwrap();
    app.wait_for("text:Untitled.ipynb").unwrap();
}

#[component]
fn CompletionLayout() -> impl IntoElement {
    use marius::python::Completion;
    use nsh_base::{Editor, EditorSelection, editor::EditorCompletionRequest};
    desktop::window().id("main").content(|| {
        let handle = component_ref::<Editor>();
        let menu = super::completion::Menu::new(handle);
        view().test_id("cell-1").pt(px(240.0)).pl(px(140.0)).child(
            view()
                .p(px(super::cell::SOURCE_PADDING))
                .child(
                    super::editor::source_editor(handle)
                        .completion(true)
                        .completion_trigger_characters(vec![".".into()])
                        .on_blur(move || menu.blur())
                        .on_selection_change(move |_: &Vec<EditorSelection>| menu.refresh())
                        .on_completion_request(move |request: &EditorCompletionRequest| {
                            menu.begin(request);
                            let item = |label: &str, documentation| Completion {
                                label: label.into(),
                                detail: Some(format!("module {label}")),
                                documentation,
                                sort_text: None,
                            };
                            let items = if request.position.line > 0 {
                                vec![
                                    item("sqrt", Some("Return the square root of x.".into())),
                                    item("isqrt", None),
                                ]
                            } else {
                                vec![
                                    item(
                                        "time",
                                        Some(format!("Time functions.\n\n{}", numbered_lines(80))),
                                    ),
                                    item("timeit", None),
                                    item(
                                        "timer",
                                        Some(format!("Timer.\n\n{}", numbered_lines(90))),
                                    ),
                                ]
                            };
                            menu.present(request.id, items);
                        }),
                )
                .child(menu.render()),
        )
    })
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
        let line_top = editor.bottom() - px(super::cell::SOURCE_HEIGHT);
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

#[component]
fn WidgetLayout() -> impl IntoElement {
    use marius::kernel::widget::Change;
    desktop::window().id("main").content(|| {
        let workspace = Workspace::new(super::files::Windows::new(), Document::blank());
        let session = Session::new(workspace, workspace.take());
        let widgets = session.widgets;
        for (id, model) in [
            ("tabs", json!({"_model_name":"TabModel", "selected_index":0, "titles":["Status","Controls"],
                "children":["IPY_MODEL_status","IPY_MODEL_controls"]})),
            ("status", json!({"_model_name":"HBoxModel","children":["IPY_MODEL_html","IPY_MODEL_progress"]})),
            ("html", json!({"_model_name":"HTMLModel","value":"<b>A &amp; B</b><script>hidden()</script>"})),
            ("progress", json!({"_model_name":"IntProgressModel","min":10,"max":30,"value":15,"bar_style":"warning"})),
            ("controls", json!({"_model_name":"VBoxModel","children":["IPY_MODEL_choice","IPY_MODEL_range","IPY_MODEL_multi"]})),
            ("choice", json!({"_model_name":"ToggleButtonsModel","_options_labels":["One","Two"],"index":0})),
            ("range", json!({"_model_name":"SelectionRangeSliderModel","_options_labels":["low","mid","high"],"index":[0,2]})),
            ("multi", json!({"_model_name":"SelectMultipleModel","description":"Colors","_options_labels":["Blue","Red"],"index":[1]})),
        ] {
            widgets.apply(Change::Open(id.into(), model));
        }
        view().test_id("cell-1")
            .child(super::toolbar::button("advance-progress","Advance",move || {
                widgets.apply(Change::Update("progress".into(),json!({"value":25,"bar_style":"info"})));
            }))
            .child(super::widgets::render(session, "tabs".into(),Output::new(json!({}))))
    })
}

#[test]
fn progress_tracks_live_values_and_styles_in_both_appearances() {
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let mut config = EngineConfig::new(Root::of::<WidgetLayout>().tokens(super::tokens()));
        config.environment.color_scheme = scheme;
        let mut app = Headless::start(config).unwrap();
        app.wait_for("text:A & B").unwrap();
        for (width, role) in [(55.0, super::theme::WARNING), (165.0, super::theme::INFO)] {
            let color = if scheme == ColorScheme::Dark {
                role.dark
            } else {
                role.light
            };
            let indicator = app
                .screen()
                .layout_nodes()
                .into_iter()
                .find(|node| node.bounds.size == Size::new(px(width), px(10.0)))
                .expect("progress fill");
            let style = app
                .screen()
                .view_style(&format!("view:{}", indicator.id))
                .unwrap()
                .unwrap();
            assert_eq!(style.background_color, Some(u32::from(Rgba::from(color))));
            app.press("id:advance-progress").unwrap();
        }
    }
}

#[test]
fn widget_choices_and_pages_track_indices() {
    let mut app = launch(Root::of::<WidgetLayout>());
    app.press("text:Controls").unwrap();
    app.wait_for("text:low – high").unwrap();
    app.press("text:Two").unwrap();
    app.wait_for("text:✓ Two").unwrap();
    app.press("id:widget-dropdown").unwrap();
    app.choose_menu_item("Blue").unwrap();
    app.wait_for("text:Colors  Blue, Red ▾").unwrap();
    app.press("text:Status").unwrap();
    app.wait_for("id:widget-progress").unwrap();
    app.press("text:Controls").unwrap();
    app.wait_for("text:✓ Two").unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipywidgets and tqdm"]
fn tqdm_auto_displays_live_progress_and_escaped_labels() {
    let mut doc = Document::blank();
    doc.cells[0].edit(
        r#"import time
from tqdm.auto import tqdm
for _ in tqdm(range(10), desc='A & B', mininterval=0):
    time.sleep(0.1)"#,
    );
    let (mut app, _tmp) = open_python_notebook(doc);
    app.press("id:run").unwrap();
    app.wait_for_within("id:widget-progress", Duration::from_secs(40))
        .unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(40))
        .unwrap();
    let labels = app.screen().texts();
    assert!(
        labels
            .iter()
            .any(|s| s.replace('\u{2007}', " ").contains("A & B") && s.contains("100%")),
        "{labels:?}"
    );
    assert!(labels.iter().any(|s| s.contains("10/10")));
    assert!(!app.shows("Unsupported widget"));
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipywidgets"]
fn deferred_widget_changes_reach_the_kernel_once_on_blur_or_release() {
    let mut doc = Document::blank();
    doc.cells[0].edit(
        r#"import ipywidgets as w
field = w.Textarea(continuous_update=False)
slider = w.IntSlider(value=50, continuous_update=False)
status = w.Label(value="initial")
events = []
def changed(change):
    events.append(str(change.new))
    status.value = "events: " + ", ".join(events)
field.observe(changed, names="value")
slider.observe(changed, names="value")
display(w.VBox([field, slider, status]))"#,
    );
    let (mut app, _tmp) = open_python_notebook(doc);
    app.press("id:run").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    app.type_text("id:widget-text", "abc").unwrap();
    app.wait(Duration::from_millis(150)).unwrap();
    assert!(app.shows("initial"));
    app.press_key("tab").unwrap();
    app.wait_for("text:events: abc").unwrap();
    app.drag_and_hold(
        "role:adjustable",
        Point::new(px(55.0), px(0.0)),
        Default::default(),
    )
    .unwrap();
    app.wait_for("text:75").unwrap();
    assert!(app.shows("events: abc"));
    app.drop_held().unwrap();
    app.wait_for("text:events: abc, 75").unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipywidgets"]
fn native_widget_interaction_and_retirement() {
    use nsh_testing::DialogAnswer;
    let python = std::path::PathBuf::from(std::env::var_os("MARIUS_TEST_PYTHON").unwrap());
    let tmp = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(
        python.parent().unwrap().parent().unwrap(),
        tmp.path().join(".venv"),
    )
    .unwrap();
    let path = tmp.path().join("widgets.ipynb");
    let mut doc = Document::blank();
    doc.cells[0].edit(
        r#"import ipywidgets as w
check=w.Checkbox(description="Check me")
label=w.Label(value="unchanged")
out = w.Output()
with out:
    handle = display('waiting', display_id=True)
def changed(e):
    label.value = 'updated'
    handle.update('callback')
check.observe(changed, names='value')
display(w.VBox([check,label,out]))"#,
    );
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<super::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:Python · .venv").unwrap();
    app.on_dialog(|dialog| match dialog.title.as_deref() {
        Some("Run Python on this computer?") => DialogAnswer::Press("Run".into()),
        Some("Restart Python?") => DialogAnswer::Press("Restart".into()),
        _ => panic!("{dialog:?}"),
    });
    app.press("id:run").unwrap();
    app.wait_for_within("id:widget-checkbox", Duration::from_secs(40))
        .unwrap();
    app.wait_for("text:unchanged").unwrap();
    app.wait_for("text:'waiting'").unwrap();
    app.wait_for("text:Idle").unwrap();
    app.press("id:widget-checkbox").unwrap();
    app.wait_for("text:updated").unwrap();
    app.wait_for("text:'callback'").unwrap();
    assert!(!app.shows("'waiting'"));
    app.press("id:restart").unwrap();
    app.wait_for_gone("id:widget-checkbox", Duration::from_secs(3))
        .unwrap();
    app.wait_for_within("text:Idle", Duration::from_secs(35))
        .unwrap();
}

#[test]
fn non_python_notebooks_do_not_default_to_python() {
    let mut doc = Document::blank();
    std::sync::Arc::make_mut(&mut doc.fields).insert(
        "metadata".into(),
        json!({"kernelspec":{"name":"missing-julia","display_name":"Julia","language":"julia"}}),
    );
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("julia.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<super::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:julia.ipynb").unwrap();
    app.wait_for("text:Choose kernel").unwrap();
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
    let mut app = launch(Root::of::<super::App>());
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
fn cancelling_window_close_keeps_edits_and_allows_saving() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("retained.ipynb");
    let mut app = launch(Root::of::<super::App>());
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
    let mut config = EngineConfig::new(Root::of::<super::App>().tokens(super::tokens()));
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
    let mut app = launch(Root::of::<super::App>());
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
    let mut app = launch(Root::of::<super::App>());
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
    let mut app = launch(Root::of::<super::App>());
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
    let mut app = launch(Root::of::<super::App>());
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
    let mut app = launch(Root::of::<super::App>());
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
fn run_all_requires_a_nonempty_code_cell_even_when_another_cell_is_selected() {
    let mut app = launch(Root::of::<super::App>());
    let enabled = |app: &Headless| {
        app.screen()
            .view_style("id:run-all")
            .unwrap()
            .unwrap()
            .effective_opacity
            == 1.0
    };
    assert!(!enabled(&app));
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "   ").unwrap();
    assert!(!enabled(&app));
    app.type_text("id:editor", "42").unwrap();
    assert!(enabled(&app));
    app.press_key("escape").unwrap();
    app.press_key("shift+b").unwrap();
    app.type_text("id:editor", "# Notes").unwrap();
    assert!(enabled(&app));
    assert_eq!(app.screen().count("id:run").unwrap(), 0);
    app.press_key("escape").unwrap();
    app.press_key("up").unwrap();
    app.press_key("r").unwrap();
    assert!(!enabled(&app));
}

#[test]
fn cell_controls_follow_selection_without_moving_sources_at_minimum_width() {
    let mut app = launch(Root::of::<super::App>());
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
    use super::theme;
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let mut config = EngineConfig::new(Root::of::<super::App>().tokens(super::tokens()));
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
    use super::theme;
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let mut config = EngineConfig::new(Root::of::<LargeNotebook>().tokens(super::tokens()));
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

#[test]
fn blank_notebook_offers_open_until_editing_or_loading_a_file() {
    let mut app = launch(Root::of::<super::App>());
    app.wait_for("id:open-notebook").unwrap();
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
    let mut app = launch(Root::of::<super::App>());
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
    let mut app = launch(Root::of::<super::App>());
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
    let mut app = launch(Root::of::<super::App>());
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

fn open_media(data: serde_json::Value, selector: &str) -> (Headless, tempfile::TempDir) {
    let mut doc = Document::blank();
    doc.cells[0].outputs.push(Output::new(json!({
        "output_type": "display_data",
        "metadata": {},
        "data": data
    })));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("figure.ipynb");
    doc.save(path.clone()).unwrap();
    let mut app = launch(Root::of::<super::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for(selector).unwrap();
    (app, tmp)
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
        let mut app = launch(Root::of::<super::App>());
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
        let mut app = launch(Root::of::<super::App>());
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
