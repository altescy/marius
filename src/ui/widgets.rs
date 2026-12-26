use super::{output::fallback, session::Session, theme, toolbar::button};
use marius::{
    kernel::widget::{self, Change},
    notebook::Output,
};
use nsh_base::{SliderValue, slider};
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

fn control(s: Session, id: String, output: Option<Output>, depth: u8, budget: usize) -> AnyElement {
    let key = stored(id);
    let state = computed(move || {
        s.widgets
            .0
            .with(|m| m.get(&key.get()).cloned().unwrap_or_default())
    });
    let kind =
        computed(move || state.with(|v| v["_model_name"].as_str().unwrap_or_default().to_owned()));
    let property =
        move |name: &str| state.with(|v| v[name].as_str().unwrap_or_default().to_owned());
    let number = move |name: &str, default| state.with(|v| v[name].as_f64().unwrap_or(default));
    let disabled = move || state.with(|v| v["disabled"] == true);
    let set = move |field: &str, value: Value| {
        if disabled() || state.with(|v| v[field] == value) {
            return;
        }
        let id = key.get();
        s.widgets
            .apply(Change::Update(id.clone(), json!({(field):value})));
        s.send_widget(widget::update(&id, field, value));
    };
    let caption = move || {
        text(move || property("description"))
            .text_color(theme::TEXT_SECONDARY)
            .text_size(px(13.0))
    };
    dynamic(move || match kind.get().as_str() {
        "IntSliderModel" | "FloatSliderModel" => {
            let integer = kind.get() == "IntSliderModel";
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(caption())
                .child(
                    slider()
                        .test_id("widget-slider")
                        .accessibility_label(move || SharedString::from(property("description")))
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
                        .min(move || number("min", 0.0))
                        .max(move || number("max", 100.0))
                        .step(move || number("step", 1.0).max(0.0))
                        .disabled(disabled)
                        .value(move || SliderValue::Single(number("value", 0.0)))
                        .on_change(move |change: &SliderValue| {
                            if let SliderValue::Single(n) = *change {
                                set(
                                    "value",
                                    if integer {
                                        json!(n.round() as i64)
                                    } else {
                                        json!(n)
                                    },
                                )
                            }
                        })
                        .w(px(220.0)),
                )
                .child(text(move || number("value", 0.0).to_string()).text_color(theme::TEXT))
                .into_element()
        }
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
                    property("description")
                ))
            },
            move || set("value", json!(!state.with(|v| v["value"] == true))),
        )
        .into_element(),
        "ButtonModel" => button(
            "widget-button",
            move || SharedString::from(property("description")),
            move || {
                if !disabled() {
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
        "LabelModel" => text(move || property("value"))
            .text_color(theme::TEXT)
            .into_element(),
        "TextModel" => view()
            .flex_row()
            .gap(px(8.0))
            .items_center()
            .child(caption())
            .child(
                view()
                    .p(px(6.0))
                    .border_1()
                    .border_color(theme::BORDER)
                    .rounded(px(5.0))
                    .flex_1()
                    .child(
                        input()
                            .test_id("widget-text")
                            .value(move || property("value"))
                            .placeholder(move || property("placeholder"))
                            .text_color(theme::TEXT)
                            .on_change(move |v: &str| set("value", json!(v))),
                    ),
            )
            .into_element(),
        "DropdownModel" => button(
            "widget-dropdown",
            move || {
                let selected = state.with(|v| {
                    v["index"]
                        .as_u64()
                        .and_then(|i| v["_options_labels"][i as usize].as_str())
                        .unwrap_or("Choose")
                        .to_owned()
                });
                SharedString::from(format!("{}  {selected} ▾", property("description")))
            },
            move || {
                if disabled() {
                    return;
                }
                let items = state.with(|v| {
                    v["_options_labels"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                        .filter_map(|(i, label)| {
                            Some(
                                MenuItem::new(label.as_str()?.to_owned())
                                    .on_select(move || set("index", json!(i))),
                            )
                        })
                        .collect::<Vec<_>>()
                });
                drop(desktop::popup_menu(items));
            },
        )
        .into_element(),
        "HBoxModel" | "VBoxModel" | "BoxModel" if depth < 6 && budget > 1 => {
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
            let container = if kind.get() == "HBoxModel" {
                view().flex_row().flex_wrap()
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
        _ => output.as_ref().map(fallback).unwrap_or_else(|| {
            text("Unsupported widget")
                .text_color(theme::TEXT_SECONDARY)
                .into_element()
        }),
    })
    .into_element()
}
