mod assistance;
mod cell;
mod editor;
mod execution;
mod files;
mod icons;
mod image_view;
mod kernels;
mod lines;
mod output;
mod palette;
mod plot;
mod provision;
mod server;
mod session;
mod shortcuts;
mod table;
mod theme;
mod toolbar;
mod widgets;

use marius::ipynb::Document;
use nsh_core::{element::desktop, prelude::*};

use files::Workspace;
use session::Session;
pub use theme::tokens;

#[component]
pub fn App() -> impl IntoElement {
    let mut bar = nsh_core::desktop::TitleBarOptions::default();
    bar.style = nsh_core::desktop::TitleBarStyle::Hidden;
    bar.height = Some(px(toolbar::HEIGHT));
    let mut attributes = nsh_core::desktop::WindowAttributes::default();
    attributes.title_bar = Some(bar);
    attributes.min_size = Some(Some(Size::new(px(760.0), px(420.0))));
    attributes.close_on_press = Some(false);
    desktop::window()
        .id("main")
        .title("Marius")
        .attributes(attributes)
        .content(|| workspace(Document::blank()))
}

fn workspace(document: Document) -> impl IntoElement {
    let workspace = Workspace::new(document);
    // Each document owns its reactive graph, shortcuts and kernel lifetime.
    view().flex_1().child(each(
        move || vec![workspace.generation.get()],
        |generation| *generation,
        move |_, _| notebook(Session::new(workspace, workspace.take())),
    ))
}

fn notebook(session: Session) -> impl IntoElement {
    view()
        .flex_1()
        .bg(theme::SURFACE)
        .text_color(theme::TEXT)
        .child(toolbar::header(session))
        .child(
            list(move || session.len(), move |at| cell::render(session, at))
                .key_at(move |index| session.rows.with(|rows| rows[index].id))
                .element_ref(&session.list)
                .test_id("notebook")
                .estimated_item_size(px(105.0))
                .on_viewable_items_change(move |items: &ViewableItems| {
                    session.visible.set(items.viewable)
                })
                .flex_1()
                .w_full(),
        )
        .child(toolbar::status(session))
        .child(palette::render(session))
        .child(server::render(session))
}

#[cfg(test)]
mod tests;
