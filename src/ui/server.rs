use super::{icons::Icon, kernels::Choice, session::Session, theme, toolbar::button};
use marius::kernel::remote::Server;
use nsh_core::{
    element::{input, scroll},
    prelude::*,
};

pub(super) fn render(s: Session) -> impl IntoElement {
    when(
        move || s.server_open.get(),
        move || {
            view()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .p(px(24.0))
                .child(
                    view()
                        .absolute()
                        .inset_0()
                        .bg(theme::scrim())
                        .on_press(move || s.server_open.set(false)),
                )
                .child(
                    view()
                        .w(px(590.0))
                        .h_full()
                        .max_h(px(470.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(theme::BORDER)
                        .bg(theme::POPOVER)
                        .p(px(20.0))
                        .gap(px(12.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .child(
                                    text("Jupyter Server")
                                        .flex_1()
                                        .text_size(px(18.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::TEXT),
                                )
                                .child(
                                    super::toolbar::control("close-panel", "Close", move || {
                                        s.server_open.set(false)
                                    })
                                    .child(Icon::Close.draw(18.0, theme::TEXT)),
                                ),
                        )
                        .child(remote(s)),
                )
        },
    )
}

fn field(
    id: &str,
    hint: &str,
    secret: bool,
    value: Signal<String>,
    invalidate: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .p(px(10.0))
        .rounded(px(6.0))
        .bg(theme::SURFACE_SUBTLE)
        .border_1()
        .border_color(theme::BORDER)
        .child(
            input()
                .test_id(id)
                .placeholder(hint)
                .placeholder_color(|| nsh_core::element::color(theme::TEXT_SECONDARY))
                .auto_focus(!secret)
                .masked(secret)
                .text_color(theme::TEXT)
                .on_change(move |v: &str| {
                    value.set(v.to_owned());
                    invalidate();
                }),
        )
}

fn remote(s: Session) -> impl IntoElement {
    let url = signal(String::new());
    let token = signal(String::new());
    let status = signal(String::new());
    let busy = signal(false);
    let kernels = stored(Vec::new());
    let labels = signal(Vec::<String>::new());
    let generation = stored(0_u64);
    let invalidate = move || {
        generation.with(|g| *g += 1);
        kernels.with(Vec::clear);
        labels.set(vec![]);
        busy.set(false);
        status.set(String::new());
    };
    let submit = move || {
        if busy.get_untracked() {
            return;
        }
        let address = url.get_untracked();
        let credential = token.get_untracked();
        invalidate();
        let request = generation.get();
        busy.set(true);
        status.set("Looking for kernels…".into());
        spawn(async move {
            let result = background(async move {
                let server = Server::new(&address, &credential)?;
                server.kernels().await
            })
            .await;
            if generation.get() != request {
                return;
            }
            busy.set(false);
            match result {
                Ok(Ok(choices)) => {
                    let names = choices
                        .iter()
                        .map(|k| format!("{} · {}", k.name, k.language))
                        .collect();
                    status.set(format!(
                        "Select a kernel on {}",
                        choices[0].server.address()
                    ));
                    kernels.replace(choices);
                    labels.set(names);
                }
                Ok(Err(e)) => status.set(format!("{e:#}")),
                Err(e) => status.set(e.to_string()),
            }
        });
    };
    view()
        .flex_1()
        .gap(px(10.0))
        .child(
            text("Enter the server base URL and a token. Credentials stay in memory.")
                .text_color(theme::TEXT_SECONDARY),
        )
        .child(field(
            "server-url",
            "https://server.example/user/me/",
            false,
            url,
            invalidate,
        ))
        .child(field(
            "server-token",
            "Token (optional)",
            true,
            token,
            invalidate,
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(button("fetch-kernels", "List kernels", submit))
                .child(
                    text(move || status.get())
                        .text_size(px(13.0))
                        .text_color(theme::TEXT_SECONDARY)
                        .flex_1(),
                ),
        )
        .child(scroll().flex_1().child(dynamic(move || {
            view().children(labels.get().into_iter().enumerate().map(|(index, label)| {
                button(&format!("kernel-{index}"), label, move || {
                    let Some(kernel) = kernels.with(|v| v.get(index).cloned()) else {
                        return;
                    };
                    s.server_open.set(false);
                    s.choose_kernel(Choice::Remote(kernel));
                })
                .into_element()
            }))
        })))
}
