use super::*;

fn answer(app: &mut Headless, label: &str) {
    for _ in 0..50 {
        if app.pending_dialog().is_some() {
            break;
        }
        app.wait(Duration::from_millis(20)).unwrap();
    }
    app.answer_dialog(nsh_testing::DialogAnswer::Press(label.into()))
        .unwrap();
}

#[component]
fn BackgroundEdits() -> impl IntoElement {
    desktop::window().id("main").content(|| {
        let workspace = Workspace::new(super::super::files::Windows::new(), Document::blank());
        let s = Session::new(workspace, workspace.take());
        let selected = s.current();
        s.select(0, true);
        let id = s.insert_source(0, Kind::Markdown, "# First".into(), false);
        assert_eq!(s.selected.get(), 1);
        assert_eq!(s.current().id, selected.id);
        s.move_row(0, 1, true);
        assert_eq!(s.index_of(id), Some(1));
        assert_eq!(s.current().id, selected.id);
        assert!(s.editing.get());
        s.remove_row(1);
        assert_eq!(s.index_of(id), None);
        assert!(s.editing.get());
        s.undo_cell();
        assert_eq!(s.len(), 2);
        assert_eq!(s.current().id, selected.id);
        assert_eq!(s.index_of(id), None);
        s.rows
            .with(|rows| assert_eq!(rows[1].cell.with(|c| c.source().to_owned()), "# First"));
        super::super::notebook(s)
    })
}

#[test]
fn background_edits_preserve_selection_and_history() {
    let mut app = launch(Root::of::<BackgroundEdits>());
    app.wait_for("text:First").unwrap();
    app.press_key("z").unwrap();
    assert!(app.shows("Cell 2 of 2"));
    app.press_key("z").unwrap();
    assert!(app.shows("Cell 1 of 1"));
}

#[cfg(feature = "agent-probe")]
mod live {
    use super::*;
    use crate::ui::{files::Windows, kernels::Choice};

    #[component]
    fn AgentNotebook() -> impl IntoElement {
        desktop::window().id("main").content(|| {
            let mut doc = Document::blank();
            doc.cells[0] = Cell::new(CellId(1), "value = 6 + 7".into(), Kind::Code);
            doc.cells
                .push(Cell::new(CellId(2), "print(value)".into(), Kind::Code));
            let workspace = Workspace::new(Windows::new(), doc);
            let s = Session::new(workspace, workspace.take());
            s.apply_kernel(Choice::Python(
                std::env::var_os("MARIUS_TEST_PYTHON").unwrap().into(),
            ));
            s.ask_agent(
                "Use multiplication, run both cells and check the output.",
                false,
            );
            spawn(async move {
                let dir = tempfile::tempdir().unwrap();
                let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let model = format!("http://{}", socket.local_addr().unwrap());
                background(async move {
                    axum::serve(socket, agent_model::router("notebook"))
                        .await
                        .unwrap()
                });
                let program = std::env::var("MARIUS_TEST_AGENT").unwrap();
                let cmd = agent_model::agent(&program, dir.path(), &model).unwrap();
                s.agent_session(cmd, dir, crate::ui::agent::OnConnect::ChooseModel)
                    .await;
            });
            crate::ui::notebook(s)
        })
    }

    #[test]
    #[ignore = "requires MARIUS_TEST_AGENT, MARIUS_TEST_PYTHON and loopback sockets"]
    fn agent_notebook_round_trip() {
        round_trip(false);
    }

    #[test]
    #[ignore = "requires MARIUS_TEST_AGENT, MARIUS_TEST_PYTHON and loopback sockets"]
    fn agent_notebook_round_trip_with_preapproval() {
        round_trip(true);
    }

    fn round_trip(preapproved: bool) {
        let mut app = launch(Root::of::<AgentNotebook>());
        app.wait_for_within("id:agent-ready", Duration::from_secs(30))
            .unwrap();
        let menu = app
            .menu()
            .expect("Model menu before sending the first prompt");
        let selected = menu
            .iter()
            .find(|v| v.checked == Some(true))
            .unwrap_or(&menu[0]);
        app.choose_menu_item(&selected.label).unwrap();
        app.wait_for("id:agent-ready").unwrap();
        assert_eq!(app.screen().count("id:agent-attachment").unwrap(), 1);
        assert_eq!(app.screen().count("id:agent-review").unwrap(), 0);
        app.answer_dialogs_myself();
        if preapproved {
            app.press("id:agent-mode").unwrap();
            app.choose_menu_item("Allow auto-run…").unwrap();
            answer(&mut app, "Allow auto-run");
            app.wait_for("id:agent-auto-run").unwrap();
        }
        app.press_key("enter").unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(50);
        let mut accepted = Vec::new();
        while std::time::Instant::now() < deadline {
            app.wait(Duration::from_millis(80)).unwrap();
            if app.screen().count("id:agent-review").unwrap() > 0 {
                if app.shows("External agent permission") {
                    panic!("unexpected double permission");
                }
                for title in ["Edit cell 1", "Run cell 1", "Share output from cell 2"] {
                    if (title != "Run cell 1" || !preapproved)
                        && app.shows(title)
                        && !accepted.contains(&title)
                    {
                        accepted.push(title);
                    }
                }
                if app.screen().count("id:agent-allow-session").unwrap() > 0 {
                    assert!(!preapproved, "Menu grant should cover the first run");
                    assert!(!app.shows("Run cell 2"), "Second run should be automatic");
                    app.press("id:agent-allow-session").unwrap();
                    app.wait_for("text:Run & allow").unwrap();
                }
                app.press("id:agent-accept").unwrap();
            } else if app.screen().count("id:agent-ready").unwrap() > 0 {
                break;
            }
        }
        if preapproved {
            assert_eq!(accepted, ["Edit cell 1", "Share output from cell 2"]);
        } else {
            assert_eq!(
                accepted,
                ["Edit cell 1", "Run cell 1", "Share output from cell 2"]
            );
        }
        assert!(app.screen().count("id:agent-ready").unwrap() > 0);
        assert!(app.shows("42"));
        assert_eq!(app.shows("Session · Completed"), !preapproved);
        assert_eq!(app.screen().count("text:Auto · Completed").unwrap(), 1);
        assert_eq!(
            app.screen().count("id:agent-history").unwrap(),
            if preapproved { 4 } else { 5 },
            "{:?}",
            app.screen().texts()
        );
        if preapproved {
            app.wait_for("text:2 cell runs").unwrap();
            app.press("id:agent-group").unwrap();
            app.wait_for("text:Run cell 1").unwrap();
            app.wait_for("text:Run cell 2").unwrap();
            app.press("id:agent-group").unwrap();
        }
        assert_eq!(app.screen().count("id:agent-spinner").unwrap(), 0);
        app.press("id:agent-mode").unwrap();
        app.choose_menu_item("Stop auto-run").unwrap();
        assert_eq!(app.screen().count("id:agent-auto-run").unwrap(), 0);
        assert!(
            app.screen()
                .texts()
                .iter()
                .any(|s| s.contains("blocks") && s.contains("42"))
        );
        app.press("id:agent-clear").unwrap();
        answer(&mut app, "Clear conversation");
        app.wait_for("id:agent-offline").unwrap();
    }
}

#[component]
fn SlowAgentRun() -> impl IntoElement {
    use marius::agent::tools::{Operation, Revision};
    use tokio_util::sync::CancellationToken;
    desktop::window().id("main").content(|| {
        let mut doc = Document::blank();
        doc.cells[0] = Cell::new(
            CellId(1),
            "import time\ntime.sleep(6)\nraise ValueError('fixture')".into(),
            Kind::Code,
        );
        let workspace = Workspace::new(super::super::files::Windows::new(), doc);
        let s = Session::new(workspace, workspace.take());
        s.apply_kernel(super::super::kernels::Choice::Python(
            std::env::var_os("MARIUS_TEST_PYTHON").unwrap().into(),
        ));
        s.toggle_agent();
        s.agent.phase.set(super::super::agent::Phase::Working);
        let result = signal(String::new());
        spawn(async move {
            let request = |op| async move {
                let (send, receive) = tokio::sync::oneshot::channel();
                super::super::agent::handle(s, op, send, CancellationToken::new()).await;
                receive.await.unwrap().unwrap()
            };
            let run = request(Operation::Run(Revision {
                cell_id: 1,
                revision: 0,
            }))
            .await;
            assert_eq!(run["status"], "running");
            assert_eq!(run["poll_required"], true);
            let id = run["execution_id"].as_u64().unwrap();
            let status = loop {
                let status = request(Operation::Status(id)).await;
                if status["poll_required"] == false {
                    break status;
                }
            };
            assert_eq!(status["status"], "failed");
            assert_eq!(status["poll_required"], false);
            result.set("Polling finished".into());
        });
        view()
            .flex_1()
            .child(text(move || result.get()))
            .child(super::super::notebook(s))
    })
}

#[test]
#[ignore = "requires MARIUS_TEST_PYTHON with ipykernel and loopback sockets"]
fn slow_agent_run_stops_polling_on_failure() {
    let mut app = launch(Root::of::<SlowAgentRun>());
    app.wait_for("id:agent-accept").unwrap();
    app.press("id:agent-accept").unwrap();
    app.wait_for_within("text:Polling finished", Duration::from_secs(35))
        .unwrap();
    assert!(app.shows("Approved · Failed"));
    assert_eq!(app.screen().count("id:agent-history").unwrap(), 1);
    app.press("id:agent-details").unwrap();
    app.wait_for("text:Cell 1 · failed").unwrap();
    app.press("id:agent-raw").unwrap();
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|t| t.contains("\"failed\""))
    );
}

#[component]
fn ToolRequests() -> impl IntoElement {
    use marius::agent::tools::{Diagnostics, Edit, Operation, OutputPage, Page, Revision};
    use tokio_util::sync::CancellationToken;
    desktop::window().id("main").content(|| {
        let mut doc = Document::blank();
        let mut cell = Cell::new(CellId(1), "original".into(), Kind::Code);
        cell.outputs.push(Output::new(
            json!({"output_type":"stream","name":"stdout","text":"result"}),
        ));
        doc.cells[0] = cell;
        let workspace = Workspace::new(super::super::files::Windows::new(), doc);
        let s = Session::new(workspace, workspace.take());
        s.apply_kernel(super::super::kernels::Choice::Python("fixture-one".into()));
        s.toggle_agent();
        s.agent.phase.set(super::super::agent::Phase::Ready);
        let result = signal(String::new());
        let active = stored(CancellationToken::new());
        let request = move |id: &'static str, op: Operation| {
            view().test_id(id).size(px(20.)).on_press(move || {
                let token = CancellationToken::new();
                active.replace(token.clone());
                let (send, receive) = tokio::sync::oneshot::channel();
                result.set(String::new());
                spawn(super::super::agent::handle(s, op.clone(), send, token));
                spawn(async move {
                    result.set(match receive.await {
                        Ok(Ok(value)) if id == "permissions" => value["permissions"].to_string(),
                        Ok(Ok(value)) => value["status"].as_str().unwrap_or("shared").to_owned(),
                        Ok(Err(error)) if error.is::<marius::agent::tools::PermissionDenied>() => {
                            format!("Denied · {error}")
                        }
                        Ok(Err(error)) => error.to_string(),
                        Err(_) => "cancelled".into(),
                    });
                });
            })
        };
        let execute = move |id:&'static str, state:marius::agent::ToolState, calls:serde_json::Value| {
            view().test_id(id).size(px(20.)).on_press(move||{
                super::super::agent::activity(s,"exec".into(),"execute".into(),state,
                    Some(&json!({"code":"return await tools.marius.list_cells({ limit: 100 });"})),
                    Some(&json!({"metadata":{"toolCalls":calls,"truncated":false}})));
            })
        };
        use marius::agent::ToolState;
        let controls = view()
            .flex_row()
            .child(execute("start-wrapper",ToolState::Running,json!([])))
            .child(execute("end-wrapper",ToolState::Completed,json!([{"tool":"marius.list_cells","status":"completed"}])))
            .child(execute("mixed-wrapper",ToolState::Completed,json!([{"tool":"marius.list_cells","status":"completed"},{"tool":"other.query","status":"completed"}])))
            .child(execute("failed-wrapper",ToolState::Failed,json!([{"tool":"marius.list_cells","status":"completed"}])))
            .child(request("inspect", Operation::Notebook))
            .child(request("permissions", Operation::Notebook))
            .child(request("unknown-run", Operation::Status(999)))
            .child(request(
                "list",
                Operation::List(Page {
                    offset: None,
                    limit: None,
                }),
            ))
            .child(request(
                "diagnose",
                Operation::Diagnostics(Diagnostics { cell_id: None }),
            ))
            .child(
                view()
                    .test_id("working")
                    .size(px(20.))
                    .on_press(move || s.agent.phase.set(super::super::agent::Phase::Working)),
            )
            .child(request(
                "execute",
                Operation::Run(Revision {
                    cell_id: 1,
                    revision: 0,
                }),
            ))
            .child(
                view()
                    .test_id("switch-kernel")
                    .size(px(20.))
                    .on_press(move || {
                        s.apply_kernel(super::super::kernels::Choice::Python("fixture-two".into()));
                    }),
            )
            .child(request(
                "propose",
                Operation::Edit(Edit {
                    cell_id: 1,
                    revision: 0,
                    source: "replacement".into(),
                }),
            ))
            .child(request(
                "remove",
                Operation::Delete(Revision {
                    cell_id: 1,
                    revision: 1,
                }),
            ))
            .child(request(
                "share",
                Operation::Output(OutputPage {
                    cell_id: 1,
                    offset: None,
                    limit: None,
                }),
            ))
            .child(
                view()
                    .test_id("modify")
                    .size(px(20.))
                    .on_press(move || s.replace_source(s.current(), "local edit")),
            )
            .child(
                view()
                    .test_id("cancel-tool")
                    .size(px(20.))
                    .on_press(move || active.get().cancel()),
            )
            .child(text(move || result.get()));
        view()
            .flex_1()
            .child(controls)
            .child(super::super::notebook(s))
    })
}

#[test]
fn pending_edit_survives_switch_to_auto_edit() {
    let mut app = launch(Root::of::<ToolRequests>());
    app.press("id:propose").unwrap();
    app.wait_for("id:agent-review").unwrap();
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Auto edit").unwrap();
    app.wait_for("id:agent-accept").unwrap();
    app.press("id:agent-accept").unwrap();
    app.wait_for("text:applied").unwrap();
    assert!(app.shows("replacement") && app.shows("Approved"));
    assert_eq!(app.screen().count("id:agent-history").unwrap(), 1);
}

#[test]
fn notebook_reports_current_permissions_after_mode_changes() {
    let mut app = launch(Root::of::<ToolRequests>());
    app.answer_dialogs_myself();
    let check = |app: &mut Headless, mode: &str, auto_run: bool, share_outputs: bool| {
        app.press("id:permissions").unwrap();
        let expected = json!({"mode":mode,"auto_run":auto_run,"share_outputs":share_outputs});
        app.wait_for(&format!("text:{expected}")).unwrap();
    };
    check(&mut app, "ask", false, false);
    for item in ["Auto edit", "Share output previews", "Allow auto-run…"] {
        app.press("id:agent-mode").unwrap();
        app.choose_menu_item(item).unwrap();
    }
    answer(&mut app, "Allow auto-run");
    app.wait_for("id:agent-auto-run").unwrap();
    check(&mut app, "auto_edit", true, true);
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Read only").unwrap();
    check(&mut app, "read_only", false, true);
}

#[test]
fn auto_run_can_be_granted_before_a_run_and_revoked() {
    let mut app = launch(Root::of::<ToolRequests>());
    app.answer_dialogs_myself();
    for choice in ["Cancel", "Allow auto-run"] {
        app.press("id:agent-mode").unwrap();
        app.choose_menu_item("Allow auto-run…").unwrap();
        answer(&mut app, choice);
        if choice == "Cancel" {
            assert_eq!(app.screen().count("id:agent-auto-run").unwrap(), 0);
        }
    }
    app.wait_for("id:agent-auto-run").unwrap();
    app.press("id:switch-kernel").unwrap();
    assert_eq!(app.screen().count("id:agent-auto-run").unwrap(), 0);
    for choice in ["Stop auto-run", "Read only"] {
        app.press("id:agent-mode").unwrap();
        app.choose_menu_item("Allow auto-run…").unwrap();
        answer(&mut app, "Allow auto-run");
        app.wait_for("id:agent-auto-run").unwrap();
        app.press("id:agent-mode").unwrap();
        app.choose_menu_item(choice).unwrap();
        assert_eq!(app.screen().count("id:agent-auto-run").unwrap(), 0);
    }
}

#[test]
fn auto_run_indicator_fits_inside_permissions_without_shifting_chat() {
    let mut app = launch(Root::of::<ToolRequests>());
    app.answer_dialogs_myself();
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Auto edit").unwrap();
    app.drag(
        "id:agent-divider",
        Point::new(px(45.), px(0.)),
        Default::default(),
    )
    .unwrap();
    let bounds = |app: &Headless, id| app.screen().layout(id).unwrap().unwrap().bounds;
    let chat = bounds(&app, "id:agent-chat");
    let input = bounds(&app, "id:agent-input");
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Allow auto-run…").unwrap();
    answer(&mut app, "Allow auto-run");
    app.wait_for("id:agent-auto-run").unwrap();
    assert_eq!(bounds(&app, "id:agent-chat"), chat);
    assert_eq!(bounds(&app, "id:agent-input"), input);
    let mode = bounds(&app, "id:agent-mode");
    let indicator = bounds(&app, "id:agent-auto-run");
    let model = bounds(&app, "id:agent-model");
    assert!(mode.origin.x <= indicator.origin.x);
    assert!(indicator.origin.x + indicator.size.width <= mode.origin.x + mode.size.width);
    assert!(mode.origin.x + mode.size.width <= model.origin.x);
    assert_eq!(
        mode.origin.y + mode.size.height * 0.5,
        indicator.origin.y + indicator.size.height * 0.5
    );
    app.press("id:agent-auto-run").unwrap();
    app.choose_menu_item("Stop auto-run").unwrap();
    assert_eq!(app.screen().count("id:agent-auto-run").unwrap(), 0);
    assert_eq!(bounds(&app, "id:agent-chat"), chat);
}

#[test]
fn compact_tool_rows_in_both_appearances() {
    use crate::ui::theme;
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        let mut config = EngineConfig::new(Root::of::<ToolRequests>().tokens(crate::ui::tokens()));
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = Size::new(px(980.), px(780.));
        config.environment.color_scheme = scheme;
        let mut app = Headless::start(config).unwrap();
        let bounds = |app: &Headless, id| app.screen().layout(id).unwrap().unwrap().bounds;
        app.wait_for("id:inspect").unwrap();
        app.press("id:inspect").unwrap();
        app.wait_for("text:shared").unwrap();
        assert_eq!(bounds(&app, "id:agent-history").size.height, px(24.));
        assert_eq!(
            bounds(&app, "id:agent-raw").size,
            Size::new(px(22.), px(22.))
        );
        app.hover("id:agent-details").unwrap();
        let hover = if scheme == ColorScheme::Dark {
            theme::CONTROL_HOVER.dark
        } else {
            theme::CONTROL_HOVER.light
        };
        let style = app
            .screen()
            .view_style("id:agent-details")
            .unwrap()
            .unwrap();
        assert_eq!(style.background_color, Some(u32::from(Rgba::from(hover))));
        app.press("id:list").unwrap();
        app.wait_for("id:agent-group").unwrap();
        assert_eq!(bounds(&app, "id:agent-history").size.height, px(24.));
        app.press("id:unknown-run").unwrap();
        app.wait_for("text:Failed").unwrap();
        let group = bounds(&app, "id:agent-group");
        let next = bounds(&app, "id:agent-details");
        assert_eq!(next.origin.y - group.origin.y - group.size.height, px(4.));
    }
}

#[test]
fn consecutive_reads_expand_and_keep_individual_results() {
    let mut app = launch(Root::of::<ToolRequests>());
    for id in ["inspect", "list", "diagnose"] {
        app.press(&format!("id:{id}")).unwrap();
        app.wait_for("text:shared").unwrap();
    }
    app.wait_for("text:3 calls").unwrap();
    assert_eq!(app.screen().count("id:agent-history").unwrap(), 1);
    assert!(!app.shows("List cells"));
    app.press("id:agent-group").unwrap();
    app.wait_for("text:List cells").unwrap();
    assert_eq!(app.screen().count("id:agent-raw").unwrap(), 3);
    app.press("text:List cells").unwrap();
    app.wait_for("id:agent-go-to-cell").unwrap();
    app.press("id:inspect").unwrap();
    app.wait_for("text:4 calls").unwrap();
    assert_eq!(app.screen().count("id:agent-go-to-cell").unwrap(), 1);
    app.press("id:agent-group").unwrap();
    app.press("id:unknown-run").unwrap();
    app.wait_for("text:Failed").unwrap();
    assert!(app.shows("Execution status"));
    app.press("id:list").unwrap();
    app.wait_for("text:List cells").unwrap();
    assert_eq!(app.screen().count("id:agent-history").unwrap(), 3);
}

#[test]
fn only_automatic_output_reads_are_grouped() {
    let mut app = launch(Root::of::<ToolRequests>());
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Share output previews").unwrap();
    for _ in 0..2 {
        app.press("id:share").unwrap();
        app.wait_for("text:shared").unwrap();
    }
    app.wait_for("text:2 output reads").unwrap();
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Share output previews").unwrap();
    app.press("id:share").unwrap();
    app.wait_for("id:agent-review").unwrap();
    app.press("id:agent-accept").unwrap();
    app.wait_for("text:Approved").unwrap();
    app.press("id:share").unwrap();
    app.wait_for("id:agent-review").unwrap();
    app.press("id:agent-reject").unwrap();
    app.wait_for("text:Rejected").unwrap();
    assert!(app.shows("2 output reads"));
    assert_eq!(app.screen().count("id:agent-history").unwrap(), 3);
}

#[test]
fn tool_results_open_as_previews_with_optional_json() {
    for (id, preview, key) in [
        ("inspect", "Cell 1 selected", "selected_cell_id"),
        ("list", "1 · Code · Output", "cell_id"),
        ("diagnose", "No diagnostics", "diagnostics"),
    ] {
        let mut app = launch(Root::of::<ToolRequests>());
        app.press(&format!("id:{id}")).unwrap();
        app.wait_for("text:shared").unwrap();
        app.drag(
            "id:agent-divider",
            Point::new(px(45.), px(0.)),
            Default::default(),
        )
        .unwrap();
        let header = |app: &Headless| {
            let bounds = |selector| app.screen().layout(selector).unwrap().unwrap().bounds;
            (bounds("id:agent-details"), bounds("id:agent-raw"))
        };
        let closed = header(&app);
        assert!(!app.shows("JSON"));
        app.press("id:agent-details").unwrap();
        app.wait_for(&format!("text:{preview}")).unwrap();
        assert!(
            !app.screen()
                .texts()
                .iter()
                .any(|v| v.contains(&format!("\"{key}\"")))
        );
        assert_eq!(header(&app), closed);
        assert!(!app.shows("JSON"));
        if id == "list" {
            app.wait_for("id:agent-go-to-cell").unwrap();
            app.press("id:agent-go-to-cell").unwrap();
        }
        app.press("id:agent-raw").unwrap();
        assert_eq!(header(&app), closed);
        assert!(
            app.screen()
                .texts()
                .iter()
                .any(|v| v.contains(&format!("\"{key}\"")))
        );
        app.press("id:agent-raw").unwrap();
        app.wait_for(&format!("text:{preview}")).unwrap();
        app.press("id:agent-details").unwrap();
        assert_eq!(app.screen().count("id:agent-detail-body").unwrap(), 0);
        app.press("id:agent-raw").unwrap();
        app.wait_for("id:agent-detail-body").unwrap();
        assert!(
            app.screen()
                .texts()
                .iter()
                .any(|v| v.contains(&format!("\"{key}\"")))
        );
        app.press("id:agent-details").unwrap();
        app.press("id:agent-details").unwrap();
        app.wait_for(&format!("text:{preview}")).unwrap();
    }
}

#[test]
fn waiting_indicator_yields_to_a_review_and_clear_can_be_cancelled() {
    let mut app = launch(Root::of::<ToolRequests>());
    app.press("id:working").unwrap();
    app.wait_for("id:agent-spinner").unwrap();
    app.wait_for("text:Waiting for reply…").unwrap();
    app.press("id:propose").unwrap();
    app.wait_for("id:agent-review").unwrap();
    assert_eq!(app.screen().count("id:agent-spinner").unwrap(), 0);
    app.answer_dialogs_myself();
    app.press("id:agent-clear").unwrap();
    answer(&mut app, "Cancel");
    app.wait_for("id:agent-review").unwrap();
    app.press("id:agent-accept").unwrap();
    app.wait_for("text:applied").unwrap();
    app.wait_for("id:agent-spinner").unwrap();
    app.answer_dialogs_myself();
    app.press("id:agent-clear").unwrap();
    answer(&mut app, "Clear conversation");
    app.wait_for("id:agent-offline").unwrap();
    assert_eq!(app.screen().count("id:agent-spinner").unwrap(), 0);
    assert_eq!(app.screen().count("id:agent-history").unwrap(), 0);
}

#[test]
fn edit_review_rechecks_source_and_permissions() {
    let mut app = launch(Root::of::<ToolRequests>());
    app.press("id:propose").unwrap();
    app.wait_for("text:Edit cell 1").unwrap();
    let header = app.screen().layout("id:agent-details").unwrap().unwrap();
    assert_eq!(header.bounds.size.height, px(38.));
    assert_eq!(app.screen().count("id:agent-allow-session").unwrap(), 0);
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|t| t.contains("-original") && t.contains("+replacement"))
    );
    assert_eq!(app.screen().count("id:agent-chat").unwrap(), 1);
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Read only").unwrap();
    app.press("id:agent-accept").unwrap();
    app.wait_for("text:Denied · Notebook switched to read only")
        .unwrap();
    app.wait_for("text:Approved · Failed").unwrap();
    app.press("id:agent-details").unwrap();
    app.wait_for("id:agent-detail-body").unwrap();
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|t| t.contains("+replacement"))
    );
    app.press("id:agent-details").unwrap();
    app.press("id:propose").unwrap();
    app.wait_for("text:Denied · Notebook is read only").unwrap();
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Ask").unwrap();
    app.press("id:propose").unwrap();
    app.wait_for("id:agent-review").unwrap();
    app.press("id:modify").unwrap();
    app.press("id:agent-accept").unwrap();
    app.wait_for("text:Cell changed. Read it again before continuing.")
        .unwrap();
    assert!(app.shows("local edit"));
}

#[test]
fn run_needs_approval_for_the_same_kernel_even_in_auto_edit() {
    let mut app = launch(Root::of::<ToolRequests>());
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Read only").unwrap();
    app.press("id:execute").unwrap();
    app.wait_for("text:Denied · Notebook is read only").unwrap();
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Auto edit").unwrap();
    app.press("id:execute").unwrap();
    app.wait_for("text:Run cell 1").unwrap();
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|t| t.contains("fixture-one") && t.contains("original"))
    );
    assert!(app.shows("Run once"));
    app.press("id:agent-allow-session").unwrap();
    app.wait_for("text:Run & allow").unwrap();
    app.press("id:switch-kernel").unwrap();
    app.press("id:agent-accept").unwrap();
    app.wait_for("text:Kernel changed").unwrap();
    assert_eq!(app.screen().count("id:agent-auto-run").unwrap(), 0);
    app.press("id:execute").unwrap();
    app.wait_for("text:Run cell 1").unwrap();
    app.press("id:agent-reject").unwrap();
    app.wait_for("text:Denied · User declined the request")
        .unwrap();
    assert!(app.shows("Disconnected"));
}

#[test]
fn stale_and_cancelled_runs_do_not_grant_auto_run() {
    let mut app = launch(Root::of::<ToolRequests>());
    app.press("id:execute").unwrap();
    app.wait_for("id:agent-allow-session").unwrap();
    app.press("id:agent-allow-session").unwrap();
    app.press("id:cancel-tool").unwrap();
    app.wait_for("text:cancelled").unwrap();
    assert_eq!(app.screen().count("id:agent-auto-run").unwrap(), 0);

    app.press("id:execute").unwrap();
    app.wait_for("text:Run once").unwrap();
    app.press("id:agent-allow-session").unwrap();
    app.press("id:modify").unwrap();
    app.press("id:agent-accept").unwrap();
    app.wait_for("text:Cell changed. Read it again before continuing.")
        .unwrap();
    assert_eq!(app.screen().count("id:agent-auto-run").unwrap(), 0);
}

#[test]
fn auto_edit_still_reviews_deletion_and_output() {
    let mut app = launch(Root::of::<ToolRequests>());
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Auto edit").unwrap();
    app.press("id:propose").unwrap();
    app.wait_for("text:applied").unwrap();
    app.press("id:remove").unwrap();
    app.wait_for("text:Delete cell 1").unwrap();
    app.press("id:agent-reject").unwrap();
    app.wait_for("text:Denied · User declined the request")
        .unwrap();
    assert!(app.shows("replacement"));
    assert!(app.shows("Rejected"));
    app.press("id:share").unwrap();
    app.wait_for("text:Share output from cell 1").unwrap();
    app.press("id:agent-reject").unwrap();
    app.wait_for("text:Denied · Output sharing declined")
        .unwrap();
    app.press("id:share").unwrap();
    app.wait_for("id:agent-review").unwrap();
    app.press("id:cancel-tool").unwrap();
    app.wait_for("text:cancelled").unwrap();
    assert_eq!(app.screen().count("id:agent-review").unwrap(), 0);
}

#[test]
fn output_permission_only_lasts_for_one_connection() {
    let mut app = launch(Root::of::<ToolRequests>());
    app.press("id:agent-mode").unwrap();
    app.choose_menu_item("Share output previews").unwrap();
    app.press("id:share").unwrap();
    app.wait_for("text:shared").unwrap();
    assert!(app.shows("Auto"));
    assert_eq!(app.screen().count("id:agent-review").unwrap(), 0);
    app.answer_dialogs_myself();
    app.press("id:agent-clear").unwrap();
    answer(&mut app, "Clear conversation");
    app.wait_for("id:agent-offline").unwrap();
    assert_eq!(app.screen().count("id:agent-history").unwrap(), 0);
    app.press("id:share").unwrap();
    app.wait_for("id:agent-review").unwrap();
}

#[test]
fn launch_options_reject_invalid_environment_without_saving() {
    let mut app = launch(crate::root());
    app.press("id:agent").unwrap();
    app.press("id:agent-options").unwrap();
    app.wait_for("id:agent-env").unwrap();
    app.type_text("id:agent-env", "missing_equals").unwrap();
    app.press("id:custom-save").unwrap();
    app.wait_for("text:Use NAME=value, one per line.").unwrap();
    app.press("id:custom-cancel").unwrap();
    app.wait_for("id:agent-input").unwrap();
}

#[test]
fn switching_agents_and_closing_a_clean_notebook_protect_the_draft() {
    let mut app = launch(crate::root());
    app.answer_dialogs_myself();
    app.press("id:agent").unwrap();
    app.type_text("id:agent-input", "unsent").unwrap();
    app.press("id:agent-select").unwrap();
    let other = app
        .menu()
        .unwrap()
        .iter()
        .find(|v| v.checked == Some(false))
        .unwrap()
        .label
        .clone();
    app.choose_menu_item(&other).unwrap();
    answer(&mut app, "Clear and switch");
    app.wait_for("id:agent-send").unwrap();
    app.press("id:agent").unwrap();
    app.quit_request().unwrap();
    assert!(
        app.pending_dialog()
            .unwrap()
            .message
            .as_deref()
            .unwrap()
            .contains("agent conversation")
    );
    answer(&mut app, "Cancel");
    app.press("id:agent").unwrap();
    app.wait_for("id:agent-send").unwrap();
}

#[test]
fn only_successful_notebook_wrappers_with_matching_activity_are_folded() {
    for (end, matched, expected) in [
        ("end-wrapper", true, 1),
        ("end-wrapper", false, 1),
        ("mixed-wrapper", true, 2),
        ("failed-wrapper", true, 2),
    ] {
        let mut app = launch(Root::of::<ToolRequests>());
        app.press("id:start-wrapper").unwrap();
        app.wait_for("text:Running").unwrap();
        if matched {
            app.press("id:list").unwrap();
            app.wait_for("text:shared").unwrap();
        }
        app.press(&format!("id:{end}")).unwrap();
        assert_eq!(app.screen().count("id:agent-history").unwrap(), expected);
        assert_eq!(app.shows("List cells"), matched);
        if expected == 1 {
            app.press("id:agent-details").unwrap();
            assert!(!app.screen().texts().iter().any(|v| v.contains("metadata")));
            if matched {
                app.wait_for("id:agent-go-to-cell").unwrap();
            }
        }
    }
}
