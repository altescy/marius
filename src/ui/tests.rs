mod agent;
#[cfg(feature = "agent-probe")]
#[path = "../../tests/agent_probe/model.rs"]
mod agent_model;
mod assistance;
mod execution;
mod files;
mod input;
mod kernels;
mod layout;
mod media;
mod outline;
mod output;
#[cfg(unix)]
mod performance;
mod table;
mod widgets;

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

fn launch(root: Root) -> Headless {
    let mut config = EngineConfig::new(root.tokens(super::tokens()));
    config.viewport = nsh_core::prelude::Size::new(px(980.0), px(780.0));
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.content_culling = true;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:cell-1").unwrap();
    app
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
                row.set_last_run(Some(marius::kernel::Outcome::Completed));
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
                            let mut items = if request.position.line > 0 {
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
                            // Simulate a server that only returns matches for this prefix.
                            items.retain(|item| item.label.starts_with(&request.query));
                            menu.present(request.id, items);
                        }),
                )
                .child(menu.render()),
        )
    })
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
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for(selector).unwrap();
    (app, tmp)
}
