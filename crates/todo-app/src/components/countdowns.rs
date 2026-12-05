//! Countdown configuration ("下班 18:00"), opened from the chip in the toolbar.

use chrono::NaiveTime;
use dioxus::prelude::*;
use todo_core::{Countdown, CountdownRepeat, Weekday, Weekdays};

use crate::{
    components::{Icon, Switch},
    state::App,
};

#[component]
pub fn CountdownPanel(app: App) -> Element {
    let mut name = use_signal(String::new);
    let mut mode = use_signal(|| CountdownRepeat::Daily);
    let mut day = use_signal(|| "1".to_string());
    let mut time = use_signal(|| "18:00".to_string());

    let list: Vec<Countdown> =
        app.with_store(|store| store.countdown_list().into_iter().cloned().collect());
    let now = app.runtime.read().now;
    let current = *mode.read();
    let weekdays = match current {
        CountdownRepeat::Weekly { weekdays } => weekdays,
        _ => Weekdays::NONE,
    };

    rsx! {
        div { class: "scrim", onclick: move |_| app.close_panel() }
        div {
            class: "popover",
            style: "top:104px; right:33px; width:340px",
            onclick: move |evt| evt.stop_propagation(),
            // Keys typed here must not reach the list shortcuts, except Escape,
            // which closes the panel.
            onkeydown: move |evt| {
                evt.stop_propagation();
                if evt.data().key() == Key::Escape && !evt.data().is_composing() {
                    app.close_panel();
                }
            },

            if list.is_empty() {
                p { class: "status", style: "margin:6px 10px 10px", "还没有倒计时。添加一个（比如“下班 18:00”），主窗口会显示还剩多久。" }
            }
            for countdown in list {
                {
                    let id = countdown.id;
                    let left = countdown.next_occurrence(now).map(|at| todo_core::query::remaining_label(at - now)).unwrap_or_default();
                    rsx! {
                        div { class: "menu-item", key: "{id}",
                            div { style: "flex:1;min-width:0",
                                div { style: "overflow:hidden;text-overflow:ellipsis;white-space:nowrap", "{countdown.name}" }
                                div { class: "hint", style: "margin:0", "{countdown.describe()}" }
                            }
                            span { class: "hint", "{left}" }
                            Switch {
                                on: countdown.enabled,
                                onchange: Callback::new(move |on| app.edit(|store| {
                                    let _ = store.update_countdown(id, chrono::Utc::now(), |c| c.enabled = on);
                                })),
                            }
                            button {
                                class: "icon-btn",
                                title: "删除",
                                onclick: move |_| app.edit(|store| store.delete_countdown(id, chrono::Utc::now())),
                                Icon { name: "trash" }
                            }
                        }
                    }
                }
            }

            div { class: "menu-sep" }
            div { style: "padding:6px 8px 8px",
                div { class: "field",
                    input {
                        r#type: "text",
                        placeholder: "事项名称，如：下班",
                        initial_value: "",
                        oninput: move |evt| name.set(evt.value()),
                        onkeydown: move |evt| {
                            if evt.data().key() == Key::Enter && !evt.data().is_composing() {
                                evt.prevent_default();
                                add(app, name, mode, day, time);
                            }
                        },
                    }
                }
                div { class: "field",
                    div { class: "seg",
                        for (label, value) in [("每日", CountdownRepeat::Daily), ("每周", CountdownRepeat::Weekly { weekdays: Weekdays::WORKDAYS }), ("每月", CountdownRepeat::Monthly { day: 1 })] {
                            button {
                                key: "{label}",
                                class: if same_kind(*mode.read(), value) { "on" } else { "" },
                                onclick: move |_| mode.set(value),
                                "{label}"
                            }
                        }
                    }
                }
                if matches!(current, CountdownRepeat::Weekly { .. }) {
                    div { class: "field",
                        div { class: "chips",
                            for weekday in Weekday::ALL {
                                button {
                                    key: "{weekday.index()}",
                                    class: if weekdays.contains(weekday) { "chip on" } else { "chip" },
                                    onclick: move |_| {
                                        let weekdays = if weekdays.contains(weekday) { weekdays.without(weekday) } else { weekdays.with(weekday) };
                                        mode.set(CountdownRepeat::Weekly { weekdays });
                                    },
                                    "{weekday.zh()}"
                                }
                            }
                        }
                    }
                }
                div { class: "row2", style: "display:flex;gap:10px",
                    if matches!(current, CountdownRepeat::Monthly { .. }) {
                        div { class: "field", style: "flex:1",
                            label { "每月几号（0 = 最后一天）" }
                            input {
                                r#type: "number", min: "0", max: "31",
                                initial_value: "",
                                oninput: move |evt| day.set(evt.value()),
                            }
                        }
                    }
                    div { class: "field", style: "flex:1",
                        label { "时间" }
                        input { r#type: "time", initial_value: "", oninput: move |evt| time.set(evt.value()) }
                    }
                }
                div { style: "display:flex;justify-content:flex-end",
                    button { class: "btn primary", onclick: move |_| add(app, name, mode, day, time), "添加" }
                }
            }
        }
    }
}

/// Whether two repeat settings are the same kind (ignoring the chosen weekdays or day).
fn same_kind(a: CountdownRepeat, b: CountdownRepeat) -> bool {
    matches!(
        (a, b),
        (CountdownRepeat::Daily, CountdownRepeat::Daily)
            | (
                CountdownRepeat::Weekly { .. },
                CountdownRepeat::Weekly { .. }
            )
            | (
                CountdownRepeat::Monthly { .. },
                CountdownRepeat::Monthly { .. }
            )
    )
}

/// Add a countdown from the form. Does nothing while the name is empty or the time invalid.
fn add(
    app: App,
    mut name: Signal<String>,
    mode: Signal<CountdownRepeat>,
    day: Signal<String>,
    time: Signal<String>,
) {
    let title = name.read().trim().to_string();
    let Ok(time_of_day) = NaiveTime::parse_from_str(&time.read(), "%H:%M") else {
        return;
    };
    if title.is_empty() {
        return;
    }
    let repeat = match *mode.read() {
        CountdownRepeat::Monthly { .. } => CountdownRepeat::Monthly {
            day: day.read().parse().unwrap_or(1),
        },
        other => other,
    };
    app.edit(|store| {
        store.add_countdown(&title, repeat, time_of_day, chrono::Utc::now());
    });
    name.set(String::new());
}
