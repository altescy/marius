use super::*;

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
    app.wait_for("id:kernel-folder-changed").unwrap();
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

#[test]
fn connection_panel_accepts_input_without_editing_the_cell() {
    let mut app = launch(Root::of::<crate::ui::App>());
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
    let mut app = launch(Root::of::<crate::ui::App>());
    app.on_open_dialog(vec![path]).unwrap();
    app.press_key("mod+o").unwrap();
    app.wait_for("text:julia.ipynb").unwrap();
    app.wait_for("text:Choose kernel").unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel"]
fn kernel_reselection_and_cancelled_switch_keep_live_variables() {
    use nsh_testing::DialogAnswer;
    let mut doc = Document::blank();
    doc.cells[0].edit("value = 42");
    doc.cells
        .push(Cell::new(CellId(2), "print(value)".into(), Kind::Code));
    let (mut app, tmp) = open_python_notebook(doc);
    app.press_key("shift+enter").unwrap();
    app.wait_for_within("id:completed-1", Duration::from_secs(35))
        .unwrap();
    app.answer_dialogs_myself();
    app.press("id:environment").unwrap();
    let checked = app
        .menu()
        .unwrap()
        .into_iter()
        .find(|e| e.checked == Some(true))
        .unwrap();
    app.choose_menu_item(&checked.label).unwrap();
    assert!(app.shows("Idle") && app.pending_dialog().is_none());
    let other = tmp.path().join("other-python");
    std::fs::write(&other, "").unwrap();
    for answer in ["Cancel", "Switch"] {
        app.on_open_dialog(vec![other.clone()]).unwrap();
        app.press("id:environment").unwrap();
        app.choose_menu_item("Choose Python executable…").unwrap();
        assert_eq!(
            app.pending_dialog().unwrap().title.as_deref(),
            Some("Switch kernel?")
        );
        app.answer_dialog(DialogAnswer::Press(answer.into()))
            .unwrap();
        if answer == "Cancel" {
            app.press("id:run").unwrap();
            app.wait_for("id:completed-2").unwrap();
            assert!(app.shows("42"));
        }
    }
    app.wait_for("text:Disconnected").unwrap();
}

#[test]
#[ignore = "requires local sockets"]
fn editing_server_settings_invalidates_results_and_pending_requests() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    let (received, pending) = std::sync::mpsc::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        for i in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0; 4096];
            assert!(stream.read(&mut buf).unwrap() > 0);
            if i == 1 {
                received.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            let data = json!({"kernelspecs":{format!("python{i}"):{"spec":{"language":"python"}}}})
                .to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                data.len(),
                data
            )
            .unwrap();
        }
    });
    let mut app = launch(crate::root());
    app.press("id:environment").unwrap();
    app.choose_menu_item("Connect to Jupyter Server…").unwrap();
    app.type_text("id:server-url", &address).unwrap();
    app.press("id:fetch-kernels").unwrap();
    app.wait_for("id:kernel-0").unwrap();
    app.type_text("id:server-token", "test-only").unwrap();
    assert_eq!(app.screen().count("id:kernel-0").unwrap(), 0);
    app.press("id:fetch-kernels").unwrap();
    pending.recv_timeout(Duration::from_secs(5)).unwrap();
    app.type_text("id:server-url", "other/").unwrap();
    assert!(!app.shows("Looking for kernels…"));
    release.send(()).unwrap();
    app.press("id:fetch-kernels").unwrap();
    app.wait_for("text:python2 · python").unwrap();
    server.join().unwrap();
    assert!(!app.shows("python1 · python"));
    app.type_text("id:server-url", "third/").unwrap();
    assert_eq!(app.screen().count("id:kernel-0").unwrap(), 0);
}
