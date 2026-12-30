use super::*;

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
    app.wait_for("id:stale-1").unwrap();
    app.press("id:run").unwrap();
    app.wait_for("id:error-1").unwrap();
    assert_eq!(app.screen().count("id:stale-1").unwrap(), 0);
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
fn run_all_requires_a_nonempty_code_cell_even_when_another_cell_is_selected() {
    let mut app = launch(Root::of::<crate::ui::App>());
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

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn active_cell_type_is_locked_even_for_history_replay() {
    let mut doc = Document::blank();
    doc.cells[0].edit("from pathlib import Path\nimport time\nprint('first', flush=True)\nfor _ in range(500):\n    if Path('resume').exists():\n        break\n    time.sleep(0.02)\nprint('second')");
    let (mut app, tmp) = open_python_notebook(doc);
    for key in ["m", "y", "mod+enter"] {
        app.press_key(key).unwrap();
    }
    app.wait_for_within("text:first", Duration::from_secs(35))
        .unwrap();
    for key in ["m", "y", "z"] {
        app.press_key(key).unwrap();
    }
    assert!(app.shows("first"));
    std::fs::write(tmp.path().join("resume"), "").unwrap();
    app.wait_for("id:completed-1").unwrap();
    app.press_key("mod+s").unwrap();
    app.wait_for("text:analysis.ipynb").unwrap();
    let doc = Document::open(&tmp.path().join("analysis.ipynb")).unwrap();
    assert_eq!(doc.cells[0].outputs[0].0["text"], "first\nsecond\n");
    app.press_key("z").unwrap();
    assert!(app.shows("MD"));
}

#[test]
fn saved_results_mark_edits_and_follow_clear_and_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("results.ipynb");
    let mut doc = Document::blank();
    doc.cells[0].edit("1");
    doc.cells[0].count = Some(1);
    doc.cells[0].append_output(Output::new(
        json!({"output_type":"stream","name":"stdout","text":"one"}),
    ));
    doc.save(path.clone()).unwrap();
    let mut app = launch(crate::root());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:results.ipynb").unwrap();
    assert_eq!(app.screen().count("id:stale-1").unwrap(), 0);
    app.press_key("enter").unwrap();
    app.type_text("id:editor", "2").unwrap();
    app.wait_for("id:stale-1").unwrap();
    app.press_key("escape").unwrap();
    app.press_key("mod+backspace").unwrap();
    assert_eq!(app.screen().count("id:stale-1").unwrap(), 0);
    app.press_key("z").unwrap();
    app.wait_for("id:stale-1").unwrap();
    app.press_key("mod+z").unwrap();
    assert_eq!(app.screen().count("id:stale-1").unwrap(), 0);
    assert!(app.shows("results.ipynb"));
}
