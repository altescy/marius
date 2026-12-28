//! Inline figures and a separate native zoomable view of the same image.
use super::{icons::Icon, theme, toolbar};
use nsh_core::{
    element::{desktop, scroll},
    prelude::*,
};

const MAX_ZOOM: f32 = 8.0;

pub(super) fn preview(src: SharedString, size: Size<Points>) -> impl IntoElement {
    let failed = signal(false);
    when(
        move || failed.get(),
        || {
            text("Could not decode this image. Check the file and installed codecs.")
                .text_color(theme::ERROR)
        },
    )
    .otherwise(move || thumbnail(src.clone(), size, failed))
}

fn thumbnail(src: SharedString, size: Size<Points>, failed: Signal<bool>) -> impl IntoElement {
    let ratio = size.width.0 / size.height.0;
    let max_width = size.width.min(px(720.0 * ratio));
    let open = src.clone();
    // Constrain the parent so the aspect ratio uses the displayed width during layout.
    view().self_center().w_full().max_w(max_width).child(
        view()
            .test_id("view-image")
            .role(AccessibilityRole::Button)
            .label("Enlarge image")
            .group()
            .cursor_pointer()
            .w_full()
            .aspect_ratio(ratio)
            .on_press(move || open_window(open.clone()))
            .child(
                image(src)
                    .on_error(move |_: &str| failed.set(true))
                    .w_full()
                    .h_full()
                    .object_fit(nsh_core::ResizeMode::Contain),
            )
            .child(
                view()
                    .absolute()
                    .opacity(0.0)
                    .group_hover(|style| style.opacity(1.0))
                    .top(px(6.0))
                    .right(px(6.0))
                    .bg(theme::POPOVER.opacity(0.9))
                    .rounded(px(6.0))
                    .p(px(5.0))
                    .child(Icon::Expand.draw(16.0, theme::TEXT)),
            ),
    )
}

fn open_window(src: SharedString) {
    desktop::open_window(
        desktop::window()
            .title("Image · Marius")
            .default_size(Size::new(px(960.0), px(720.0)))
            .content(move || viewer(src.clone())),
    );
}

pub(super) fn viewer(src: SharedString) -> impl IntoElement {
    let viewport = signal(Size::new(px(1.0), px(1.0)));
    let surface = element_ref();
    let zoom = signal(1.0_f32);
    let set = move |value: f32| {
        let scale = value.clamp(1.0, MAX_ZOOM);
        surface.zoom_to(scale, None, !nsh_core::element::reduce_motion());
    };
    let more = move || set(zoom.get_untracked() * 1.5);
    let less = move || set(zoom.get_untracked() / 1.5);
    let fit = move || set(1.0);
    on_key("mod+w", |_| desktop::current_window().close());
    on_key("escape", |_| desktop::current_window().close());
    on_key("mod+=", move |_| more());
    on_key("mod+-", move |_| less());
    on_key("mod+0", move |_| fit());
    view()
        .flex_1()
        .bg(theme::SURFACE_SUBTLE)
        .child(
            view()
                .flex_row()
                .justify_center()
                .items_center()
                .gap(px(5.0))
                .bg(theme::SURFACE)
                .h(px(44.0))
                .border_b_1()
                .border_color(theme::BORDER)
                .child(
                    toolbar::control("zoom-out", "Zoom out", less)
                        .child(Icon::Minus.draw(17.0, theme::TEXT)),
                )
                .child(toolbar::button("zoom-fit", "Fit", fit))
                .child(
                    toolbar::control("zoom-in", "Zoom in", more)
                        .child(Icon::Plus.draw(17.0, theme::TEXT)),
                ),
        )
        .child(
            scroll()
                .test_id("image-viewport")
                .element_ref(&surface)
                .flex_1()
                .w_full()
                .on_layout(move |bounds: &Bounds<Points>| viewport.set(bounds.size))
                .zoom_range(1.0, MAX_ZOOM)
                .center_content(true)
                .on_scroll(move |event: &ScrollEvent| zoom.set(event.zoom_scale))
                .child(
                    image(src)
                        .w(move || viewport.get().width)
                        .h(move || viewport.get().height)
                        .object_fit(nsh_core::ResizeMode::Contain),
                ),
        )
}
