mod agent;
mod assistance;
mod cell;
mod completion;
#[cfg(target_os = "macos")]
mod default_app;
mod diagnostics;
mod editor;
mod execution;
mod files;
mod icons;
mod image_view;
mod kernels;
mod lines;
mod markdown;
mod outline;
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

use files::{Windows, Workspace};
use session::Session;
pub use theme::tokens;

#[component]
pub fn App() -> impl IntoElement {
    let windows = Windows::new();
    windows.bind();
    #[cfg(target_os = "macos")]
    spawn(default_app::offer());
    notebook_window(windows, Document::blank()).id("main")
}

fn notebook_window(windows: Windows, document: Document) -> desktop::Window {
    let mut bar = nsh_core::desktop::TitleBarOptions::default();
    bar.style = nsh_core::desktop::TitleBarStyle::Hidden;
    bar.height = Some(px(toolbar::HEIGHT));
    if nsh_core::element::os() == nsh_core::platform::Os::MacOs {
        // An explicit offset also sets the top edge of the 14-point buttons.
        let top = (toolbar::HEIGHT - 14.0) / 2.0;
        bar.controls_offset = Some(Point::new(px(18.0), px(top)));
    }
    let mut attributes = nsh_core::desktop::WindowAttributes::default();
    attributes.title_bar = Some(bar);
    attributes.min_size = Some(Some(Size::new(px(760.0), px(420.0))));
    attributes.close_on_press = Some(false);
    let (width, height) = crate::WINDOW_SIZE;
    let initial = std::cell::RefCell::new(Some(document));
    desktop::window()
        .title("Marius")
        .default_size(Size::new(px(width as f32), px(height as f32)))
        .attributes(attributes)
        .content(move || workspace(windows, initial.take().expect("window opened once")))
}

fn workspace(windows: Windows, document: Document) -> impl IntoElement {
    let workspace = Workspace::new(windows, document);
    // Each document owns its reactive graph, shortcuts and kernel lifetime.
    view().flex_1().child(each(
        move || vec![workspace.generation.get()],
        |generation| *generation,
        move |_, _| notebook(Session::new(workspace, workspace.take())),
    ))
}

fn notebook(session: Session) -> impl IntoElement {
    session.watch_outline();
    let cells = list(move || session.len(), move |at| cell::render(session, at))
        .key_at(move |index| session.rows.with(|rows| rows[index].id))
        .element_ref(&session.list)
        .test_id("notebook")
        .estimated_item_size(px(105.0))
        .content_padding_bottom(px(diagnostics::INSET))
        .on_scroll(move |event: &ScrollEvent| session.outline.on_scroll(event))
        .on_viewable_items_change(move |items: &ViewableItems| session.visible.set(items.viewable))
        .flex_1()
        .w_full();
    view()
        .flex_1()
        .bg(theme::SURFACE)
        .text_color(theme::TEXT)
        .child(toolbar::header(session))
        .child(
            view()
                .flex_row()
                .flex_1()
                .min_h(px(0.0))
                .on_layout(move |b: &Bounds<Points>| session.agent.viewport.set(b.size.width.0))
                .child(outline::sidebar(session))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(cells)
                        .child(diagnostics::render(session)),
                )
                .child(agent::render(session)),
        )
        .child(toolbar::status(session))
        .child(outline::popup(session))
        .child(palette::render(session))
        .child(server::render(session))
}

#[cfg(test)]
mod tests;
