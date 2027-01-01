use super::*;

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
