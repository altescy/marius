use super::{output::fallback, session::Session, theme, toolbar::button};
use marius::{
    kernel::widget::{self, Change},
    notebook::Output,
};
use nsh_base::{SliderValue, progress, slider};
use nsh_core::{
    element::{
        desktop::{self, MenuItem},
        input,
    },
    prelude::*,
};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy)]
pub(super) struct Widgets(Signal<HashMap<String, Arc<Value>>>);

impl Widgets {
    pub fn new() -> Self {
        Self(signal(HashMap::new()))
    }
    pub fn clear(self) {
        self.0.set(HashMap::new());
    }
    pub fn update_display(self, id: &str, output: &Output) {
        let matches = |record: &Value| record["transient"]["display_id"] == id;
        let contains = |model: &Value| {
            model["_model_name"] == "OutputModel"
                && model["outputs"]
                    .as_array()
                    .is_some_and(|items| items.iter().any(matches))
        };
        if !self
            .0
            .with_untracked(|models| models.values().any(|model| contains(model)))
        {
            return;
        }
        self.0.update(|models| {
            for model in models.values_mut().filter(|model| contains(model)) {
                if let Some(records) = Arc::make_mut(model)["outputs"].as_array_mut() {
                    for record in records.iter_mut().filter(|r| matches(r)) {
                        record["data"] = output.0["data"].clone();
                        record["metadata"] = output.0["metadata"].clone();
                    }
                }
            }
        });
    }
    pub fn apply(self, change: Change) {
        self.0.update(|models| match change {
            Change::Open(key, state) if state.is_object() => {
                models.insert(key, Arc::new(state));
            }
            Change::Append(key, output, clear) => {
                if let Some(Value::Object(model)) = models.get_mut(&key).map(Arc::make_mut)
                    && let Some(records) = model
                        .entry("outputs")
                        .or_insert_with(|| json!([]))
                        .as_array_mut()
                {
                    if clear {
                        records.clear();
                    }
                    if records.len() >= 100 {
                        records.remove(0);
                    }
                    records.push(Arc::unwrap_or_clone(output.0));
                }
            }
            Change::Close(key) => {
                models.remove(&key);
            }
            Change::Update(key, Value::Object(patch)) => {
                if let Some(Value::Object(state)) = models.get_mut(&key).map(Arc::make_mut) {
                    state.extend(patch);
                }
            }
            _ => {}
        });
    }
}

pub(super) fn render(session: Session, id: String, output: Output) -> AnyElement {
    control(session, id, Some(output), 0, 256)
}

// HTML widgets (including the labels on either side of a tqdm bar) are
// untrusted. Decode character references without mounting a web view.
fn html_text(value: &str) -> String {
    if !value.contains(['<', '&']) {
        return value.to_owned();
    }
    let fragment = scraper::Html::parse_fragment(value);
    let mut result = String::new();
    for node in fragment.root_element().descendants() {
        match node.value() {
            scraper::Node::Text(t)
                if !node.ancestors().any(|parent| {
                    parent
                        .value()
                        .as_element()
                        .is_some_and(|e| matches!(e.name(), "script" | "style" | "template"))
                }) =>
            {
                result.push_str(t)
            }
            scraper::Node::Element(e) if e.name() == "br" => result.push('\n'),
            scraper::Node::Element(e)
                if matches!(e.name(), "div" | "p" | "li") && !result.is_empty() =>
            {
                result.push('\n')
            }
            _ => {}
        }
    }
    result
}

/// Explain why a widget has no native view. Names come from the kernel, so
/// keep them short and on one line.
fn unavailable(model: &Value) -> String {
    let short = |name: &str| {
        name.chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect::<String>()
    };
    let Some(name) = model["_model_name"].as_str() else {
        return "This widget is not connected to a kernel. Run the cell to display it.".into();
    };
    if matches!(
        name,
        "TabModel"
            | "AccordionModel"
            | "StackModel"
            | "HBoxModel"
            | "VBoxModel"
            | "BoxModel"
            | "GridBoxModel"
    ) {
        return "This widget layout is too large or deeply nested to display.".into();
    }
    let module = model["_model_module"].as_str().unwrap_or_default();
    if module.is_empty() || module.starts_with("@jupyter-widgets/") {
        let name = name.strip_suffix("Model").unwrap_or(name);
        return format!("Marius does not support the {} widget.", short(name));
    }
    // anywidget shares one model name, so prefer the Python class.
    let source = model["_anywidget_id"]
        .as_str()
        .and_then(|id| id.rsplit('.').next())
        .unwrap_or(module);
    format!(
        "Marius does not run custom JavaScript widgets ({}).",
        short(source)
    )
}

fn percentage(state: &Value) -> f32 {
    let min = state["min"].as_f64().unwrap_or(0.0);
    let max = state["max"].as_f64().unwrap_or(100.0);
    if max <= min {
        return 0.0;
    }
    let value = state["value"].as_f64().unwrap_or(min);
    (100.0 * ((value - min) / (max - min)).clamp(0.0, 1.0)) as f32
}

#[derive(Clone, Copy)]
struct Widget {
    state: Memo<Arc<Value>>,
    key: Stored<String>,
    session: Session,
}

impl Widget {
    fn string(self, field: &str) -> String {
        self.state
            .with(|v| v[field].as_str().unwrap_or_default().to_owned())
    }

    fn number(self, field: &str, default: f64) -> f64 {
        self.state.with(|v| v[field].as_f64().unwrap_or(default))
    }

    fn disabled(self) -> bool {
        self.state.with(|v| v["disabled"] == true)
    }

    fn continuous(self, default: bool) -> bool {
        self.state
            .with_untracked(|v| v["continuous_update"].as_bool().unwrap_or(default))
    }

    fn set(self, field: &str, value: Value) {
        if self.disabled() || self.state.with(|v| v[field] == value) {
            return;
        }
        let id = self.key.get();
        self.session
            .widgets
            .apply(Change::Update(id.clone(), json!({(field):value})));
        self.session.send_widget(widget::update(&id, field, value));
    }

    fn caption(self) -> impl IntoElement {
        when(
            move || !self.string("description").is_empty(),
            move || {
                text(move || self.string("description"))
                    .text_color(theme::TEXT_SECONDARY)
                    .text_size(px(13.0))
            },
        )
    }
}

fn control(s: Session, id: String, output: Option<Output>, depth: u8, budget: usize) -> AnyElement {
    let key = stored(id);
    let state = computed(move || {
        s.widgets
            .0
            .with(|m| m.get(&key.get()).cloned().unwrap_or_default())
    });
    let kind =
        computed(move || state.with(|v| v["_model_name"].as_str().unwrap_or_default().to_owned()));
    let widget = Widget {
        state,
        key,
        session: s,
    };
    dynamic(move || match kind.get().as_str() {
        "IntProgressModel" | "FloatProgressModel" => progress_bar(widget),
        model @ ("IntSliderModel"
        | "FloatSliderModel"
        | "IntRangeSliderModel"
        | "FloatRangeSliderModel"
        | "SelectionSliderModel"
        | "SelectionRangeSliderModel") => slider_control(widget, model),
        "CheckboxModel" | "ToggleButtonModel" => button(
            "widget-checkbox",
            move || {
                SharedString::from(format!(
                    "{}  {}",
                    if state.with(|v| v["value"] == true) {
                        "☑"
                    } else {
                        "☐"
                    },
                    widget.string("description")
                ))
            },
            move || widget.set("value", json!(!state.with(|v| v["value"] == true))),
        )
        .into_element(),
        "ButtonModel" => button(
            "widget-button",
            move || SharedString::from(widget.string("description")),
            move || {
                if !widget.disabled() {
                    s.send_widget(widget::click(&key.get()))
                }
            },
        )
        .into_element(),
        "OutputModel" => state.with(|v| {
            let outputs = v["outputs"]
                .as_array()
                .into_iter()
                .flatten()
                .take(100)
                .map(|value| fallback(&Output::new(value.clone())));
            view().gap(px(4.0)).children(outputs).into_element()
        }),
        "LabelModel" | "HTMLModel" | "HTMLMathModel" => {
            let html = kind.get() != "LabelModel";
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(widget.caption())
                .child(
                    text(move || {
                        let value = widget.string("value");
                        if html { html_text(&value) } else { value }
                    })
                    .text_color(theme::TEXT),
                )
                .into_element()
        }
        "ValidModel" => text(move || {
            let mark = if state.with(|v| v["value"] == true) {
                "✓".to_owned()
            } else {
                format!("✗ {}", widget.string("readout"))
            };
            format!("{} {mark}", widget.string("description"))
        })
        .text_color(theme::TEXT)
        .into_element(),
        name @ ("TextModel"
        | "TextareaModel"
        | "IntTextModel"
        | "BoundedIntTextModel"
        | "FloatTextModel"
        | "BoundedFloatTextModel") => text_input(widget, name),
        "RadioButtonsModel" | "ToggleButtonsModel"
            if state.with(|v| {
                v["_options_labels"]
                    .as_array()
                    .is_some_and(|labels| labels.len() <= 50)
            }) =>
        {
            choice_buttons(widget, kind.get() == "RadioButtonsModel")
        }
        "RadioButtonsModel"
        | "ToggleButtonsModel"
        | "DropdownModel"
        | "SelectModel"
        | "SelectMultipleModel" => dropdown(widget),
        "TabModel" | "AccordionModel" | "StackModel" if depth < 6 && budget > 1 => {
            pages(widget, &kind.get(), depth, budget)
        }
        "HBoxModel" | "VBoxModel" | "BoxModel" | "GridBoxModel" if depth < 6 && budget > 1 => {
            let children = state.with(|v| {
                v["children"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(50.min(budget - 1))
                    .filter_map(|c| Some(c.as_str()?.strip_prefix("IPY_MODEL_")?.to_owned()))
                    .collect::<Vec<_>>()
            });
            let share = (budget - 1) / children.len().max(1);
            let container = if matches!(kind.get().as_str(), "HBoxModel" | "GridBoxModel") {
                view().flex_row().flex_wrap().items_center()
            } else {
                view()
            };
            container
                .gap(px(8.0))
                .children(
                    children
                        .into_iter()
                        .map(|id| control(s, id, None, depth + 1, share)),
                )
                .into_element()
        }
        _ => {
            let alternative = output
                .as_ref()
                .filter(|output| !output.display_candidates().is_empty())
                .map(fallback);
            view()
                .gap(px(4.0))
                .child(
                    text(state.with(|v| unavailable(v)))
                        .test_id("widget-unavailable")
                        .text_color(theme::TEXT_SECONDARY),
                )
                .child(alternative)
                .into_element()
        }
    })
    .into_element()
}

fn pages(widget: Widget, model: &str, depth: u8, budget: usize) -> AnyElement {
    let state = widget.state.get();
    let selected = state["selected_index"].as_u64().map(|n| n as usize);
    let accordion = model == "AccordionModel";
    let mut content = view().gap(px(4.0));
    let mut tabs = view().flex_row().flex_wrap();
    for (i, child) in state["children"]
        .as_array()
        .into_iter()
        .flatten()
        .take(50.min(budget - 1))
        .enumerate()
    {
        let open = selected == Some(i);
        if model != "StackModel" {
            let title = state["titles"][i]
                .as_str()
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Page {}", i + 1));
            let mark = match (accordion, open) {
                (true, true) => "▾ ",
                (true, false) => "▸ ",
                (false, true) => "✓ ",
                (false, false) => "",
            };
            let header = button("widget-page", format!("{mark}{title}"), move || {
                widget.set(
                    "selected_index",
                    if accordion && open {
                        Value::Null
                    } else {
                        json!(i)
                    },
                );
            });
            if accordion {
                content = content.child(header);
            } else {
                tabs = tabs.child(header);
            }
        }
        if open && let Some(id) = child.as_str().and_then(|c| c.strip_prefix("IPY_MODEL_")) {
            content = content.child(control(
                widget.session,
                id.to_owned(),
                None,
                depth + 1,
                budget - 1,
            ));
        }
    }
    if model == "TabModel" {
        content = view().child(tabs).child(content);
    }
    content.into_element()
}

fn progress_bar(widget: Widget) -> AnyElement {
    let state = widget.state;

    let color = move || match widget.string("bar_style").as_str() {
        "danger" => theme::ERROR,
        "warning" => theme::WARNING,
        "info" => theme::INFO,
        _ => theme::ACCENT,
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(widget.caption())
        .child(
            progress()
                .test_id("widget-progress")
                .accessibility_label(move || SharedString::from(widget.string("description")))
                .value(move || state.with(|v| percentage(v)))
                .track_style(|s| {
                    s.w(px(220.0))
                        .h(px(10.0))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(theme::BORDER)
                })
                .indicator_style(move |s| s.h_full().rounded_full().bg(color)),
        )
        .into_element()
}

fn slider_control(widget: Widget, model: &str) -> AnyElement {
    let state = widget.state;

    let selection = model.starts_with("Selection");
    let field = if selection { "index" } else { "value" };
    let integer = !model.starts_with("Float");
    let range = model.contains("Range");
    let draft = signal(None::<SliderValue>);
    effect(move || {
        if widget.disabled() {
            draft.set(None);
        }
    });
    let commit = move |change: SliderValue| {
        let encode = |n: f64| {
            if integer {
                json!(n.round() as i64)
            } else {
                json!(n)
            }
        };
        widget.set(
            field,
            match change {
                SliderValue::Single(n) => encode(n),
                SliderValue::Range(lo, hi) => json!([encode(lo), encode(hi)]),
            },
        );
    };
    let label = move |n: f64| {
        if selection {
            state.with(|v| {
                v["_options_labels"][n as usize]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
        } else {
            n.to_string()
        }
    };
    let value = move || {
        if let Some(change) = draft.get() {
            return change;
        }
        state.with(|v| {
            let value = &v[field];
            if range {
                SliderValue::Range(
                    value[0].as_f64().unwrap_or_default(),
                    value[1].as_f64().unwrap_or_default(),
                )
            } else {
                SliderValue::Single(value.as_f64().unwrap_or_default())
            }
        })
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(widget.caption())
        .child(
            slider()
                .test_id("widget-slider")
                .accessibility_label(move || SharedString::from(widget.string("description")))
                .track_style(|s| s.w(px(220.0)).h(px(26.0)).justify_center())
                .indicator_style(|s| s.h(px(5.0)).rounded(px(3.0)).bg(theme::BORDER))
                .range_style(|s| s.bg(theme::ACCENT).rounded(px(3.0)))
                .thumb_style(|s| {
                    s.size(px(15.0))
                        .rounded(px(8.0))
                        .bg(theme::ACCENT)
                        .border_1()
                        .border_color(theme::SURFACE)
                })
                .min(move || widget.number("min", 0.0))
                .max(move || {
                    if selection {
                        state.with(|v| {
                            v["_options_labels"]
                                .as_array()
                                .map_or(0, Vec::len)
                                .saturating_sub(1) as f64
                        })
                    } else {
                        widget.number("max", 100.0)
                    }
                })
                .step(move || widget.number("step", 1.0).max(0.0))
                .disabled(move || widget.disabled())
                .value(value)
                .on_change(move |change: &SliderValue| {
                    if widget.continuous(true) {
                        commit(*change);
                    } else {
                        draft.set(Some(*change));
                    }
                })
                .on_change_end(move |change: &SliderValue| {
                    if draft.get_untracked().is_some() {
                        draft.set(None);
                        commit(*change);
                    }
                })
                .w(px(220.0)),
        )
        .child(when(
            move || state.with(|v| v["readout"] != false),
            move || {
                text(move || match value() {
                    SliderValue::Single(n) => label(n),
                    SliderValue::Range(lo, hi) => format!("{} – {}", label(lo), label(hi)),
                })
                .text_color(theme::TEXT)
            },
        ))
        .into_element()
}

fn choice_buttons(widget: Widget, radio: bool) -> AnyElement {
    let state = widget.state;

    let options = state.with(|v| {
        v["_options_labels"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(i, label)| {
                let mark = match (radio, v["index"] == i) {
                    (true, true) => "◉ ",
                    (true, false) => "○ ",
                    (false, true) => "✓ ",
                    (false, false) => "",
                };
                Some(button(
                    "widget-option",
                    format!("{mark}{}", label.as_str()?),
                    move || widget.set("index", json!(i)),
                ))
            })
            .collect::<Vec<_>>()
    });
    let buttons = if radio {
        view().items_start()
    } else {
        view().flex_row().flex_wrap()
    };
    view()
        .flex_row()
        .gap(px(8.0))
        .child(widget.caption())
        .child(buttons.children(options))
        .into_element()
}

fn dropdown(widget: Widget) -> AnyElement {
    let state = widget.state;
    button(
        "widget-dropdown",
        move || {
            let selected = state.with(|v| {
                let labels = &v["_options_labels"];
                let label = |index: &Value| labels[index.as_u64()? as usize].as_str();
                if let Some(indices) = v["index"].as_array()
                    && !indices.is_empty()
                {
                    indices
                        .iter()
                        .filter_map(label)
                        .collect::<Vec<_>>()
                        .join(", ")
                } else {
                    label(&v["index"]).unwrap_or("Choose").to_owned()
                }
            });
            SharedString::from(format!("{}  {selected} ▾", widget.string("description")))
        },
        move || {
            if widget.disabled() {
                return;
            }
            let items = state.with(|v| {
                v["_options_labels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .filter_map(|(i, label)| {
                        let checked = v["index"]
                            .as_array()
                            .map_or_else(|| v["index"] == i, |indices| indices.contains(&json!(i)));
                        Some(
                            MenuItem::new(label.as_str()?.to_owned())
                                .checked(checked)
                                .on_select(move || {
                                    let next = state.with(|v| select_index(&v["index"], i));
                                    widget.set("index", next);
                                }),
                        )
                    })
                    .collect::<Vec<_>>()
            });
            drop(desktop::popup_menu(items));
        },
    )
    .into_element()
}

fn select_index(current: &Value, i: usize) -> Value {
    let Some(indices) = current.as_array() else {
        return json!(i);
    };
    let mut indices = indices.clone();
    if indices.contains(&json!(i)) {
        indices.retain(|n| n != i);
    } else {
        indices.push(json!(i));
        indices.sort_by_key(Value::as_u64);
    }
    Value::Array(indices)
}

fn text_input(widget: Widget, model: &str) -> AnyElement {
    let text = matches!(model, "TextModel" | "TextareaModel");
    let integer = model.contains("Int");
    let draft = signal(None::<String>);
    let send = move |raw: &str| {
        if text {
            widget.set("value", json!(raw));
        } else if let Some(value) = widget
            .state
            .with_untracked(|v| parse_number(v, integer, raw.trim()))
        {
            widget.set("value", value);
        }
    };
    let commit = move || {
        if let Some(raw) = draft.get_untracked() {
            send(&raw);
            draft.set(None);
        }
    };
    let field = input()
        .test_id("widget-text")
        .multiline(model == "TextareaModel")
        .readonly(move || widget.disabled())
        .placeholder(move || widget.string("placeholder"))
        .text_color(theme::TEXT)
        .value(move || {
            draft.get().unwrap_or_else(|| {
                if text {
                    widget.string("value")
                } else {
                    widget.state.with(|v| v["value"].to_string())
                }
            })
        })
        .on_change(move |raw: &str| {
            let continuous = widget.continuous(text);
            // Keep incomplete numbers such as "-" or "1." editable.
            draft.set((!text || !continuous).then(|| raw.to_owned()));
            if continuous {
                send(raw);
            }
        })
        .on_submit(move |_: &str| commit())
        .on_blur(commit);
    view()
        .flex_row()
        .gap(px(8.0))
        .items_center()
        .child(widget.caption())
        .child(
            view()
                .p(px(6.0))
                .border_1()
                .border_color(theme::BORDER)
                .rounded(px(5.0))
                .min_w(px(100.0))
                .flex_1()
                .child(field),
        )
        .into_element()
}

fn parse_number(state: &Value, integer: bool, text: &str) -> Option<Value> {
    if integer {
        let n = text.parse::<i64>().ok()?;
        Some(json!(
            n.max(state["min"].as_i64().unwrap_or(i64::MIN))
                .min(state["max"].as_i64().unwrap_or(i64::MAX))
        ))
    } else {
        let n = text.parse::<f64>().ok().filter(|n| n.is_finite())?;
        Some(json!(
            n.max(state["min"].as_f64().unwrap_or(f64::MIN))
                .min(state["max"].as_f64().unwrap_or(f64::MAX))
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_fields_preserve_types_and_reject_incomplete_edits() {
        let bounds = json!({"min": -2, "max": 8});
        assert_eq!(parse_number(&bounds, true, "42"), Some(json!(8)));
        assert_eq!(parse_number(&bounds, true, "1.5"), None);
        assert_eq!(parse_number(&bounds, false, "-1.5"), Some(json!(-1.5)));
        assert_eq!(parse_number(&bounds, false, "-"), None);
        assert_eq!(parse_number(&bounds, false, "NaN"), None);
    }

    #[test]
    fn progress_clamps_out_of_range_and_degenerate_updates() {
        assert_eq!(percentage(&json!({"value": -1})), 0.0);
        assert_eq!(percentage(&json!({"min": 2, "max": 2, "value": 2})), 0.0);
        assert_eq!(percentage(&json!({"max": 0.25, "value": 0.5})), 100.0);
    }
}
