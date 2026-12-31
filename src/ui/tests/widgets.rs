use super::*;

#[component]
fn WidgetLayout() -> impl IntoElement {
    use marius::kernel::widget::Change;
    desktop::window().id("main").content(|| {
        let workspace = Workspace::new(crate::ui::files::Windows::new(), Document::blank());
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
            .child(crate::ui::toolbar::button("advance-progress","Advance",move || {
                widgets.apply(Change::Update("progress".into(),json!({"value":25,"bar_style":"info"})));
            }))
            .child(crate::ui::widgets::render(session, "tabs".into(),Output::new(json!({}))))
    })
}

#[test]
fn progress_tracks_live_values_and_styles_in_both_appearances() {
    use nsh_core::platform::ColorScheme;
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let mut config = EngineConfig::new(Root::of::<WidgetLayout>().tokens(crate::ui::tokens()));
        config.environment.color_scheme = scheme;
        let mut app = Headless::start(config).unwrap();
        app.wait_for("text:A & B").unwrap();
        for (width, role) in [
            (55.0, crate::ui::theme::WARNING),
            (165.0, crate::ui::theme::INFO),
        ] {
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
    app.wait_for_gone("id:widget-unavailable", Duration::from_secs(3))
        .unwrap();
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
    let mut app = launch(Root::of::<crate::ui::App>());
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

#[component]
fn UnavailableWidgets() -> impl IntoElement {
    use marius::kernel::widget::Change;
    desktop::window().id("main").content(|| {
        let workspace = Workspace::new(crate::ui::files::Windows::new(), Document::blank());
        let session = Session::new(workspace, workspace.take());
        for (id, model) in [
            ("figure", json!({"_model_name":"AnyModel","_model_module":"anywidget",
                "_anywidget_id":"plotly.graph_objs._figurewidget.FigureWidget","_esm":"hidden()"})),
            ("map", json!({"_model_name":"LeafletMapModel","_model_module":"jupyter-leaflet"})),
            ("date", json!({"_model_name":"DatePickerModel","_model_module":"@jupyter-widgets/controls"})),
        ] {
            session.widgets.apply(Change::Open(id.into(), model));
        }
        let output = |data| Output::new(json!({"output_type":"display_data","data":data}));
        let render = move |id: &str, data| {
            crate::ui::widgets::render(session, id.into(), output(data))
        };
        let bare = json!({"application/vnd.jupyter.widget-view+json":{"model_id":"x"}});
        view()
            .test_id("cell-1")
            .child(render("figure", json!({"text/plain":"Static alternative"})))
            .child(render("map", bare.clone()))
            .child(render("date", bare.clone()))
            .child(render("saved", bare))
    })
}

#[test]
fn unavailable_widgets_explain_why_and_keep_static_alternatives() {
    let mut app = launch(Root::of::<UnavailableWidgets>());
    app.wait_for("text:Static alternative").unwrap();
    for message in [
        "Marius does not run custom JavaScript widgets (FigureWidget).",
        "Marius does not run custom JavaScript widgets (jupyter-leaflet).",
        "Marius does not support the DatePicker widget.",
        "This widget is not connected to a kernel. Run the cell to display it.",
    ] {
        assert!(app.shows(message), "{message}");
    }
    assert!(!app.screen().texts().iter().any(|s| s.contains("hidden()")));
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("Unsupported output"))
    );
}
