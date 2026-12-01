//! The week strip under the toolbar: pick a day, or drop a todo on a day to move it.

use chrono::Duration;
use dioxus::prelude::*;
use todo_core::{query::DaySummary, Date};

use crate::state::App;

#[component]
pub fn DateStrip(app: App) -> Element {
    let start = app.ui.read().strip_start;
    let selected = app.ui.peek().selected;
    let today = app.today();
    let mut over = use_signal(|| None::<Date>);

    let days: Vec<(Date, DaySummary, Option<&'static str>, bool)> = app.with_store(|store| {
        (0..7)
            .map(|offset| {
                let date = start + Duration::days(offset);
                // Day-off / make-up workday marker of the statutory calendar.
                let marker = match todo_core::holiday::day_info(date).and_then(|info| info.off) {
                    Some(true) => Some("休"),
                    Some(false) => Some("班"),
                    None => None,
                };
                (
                    date,
                    store.day_summary(date),
                    marker,
                    todo_core::holiday::is_statutory_off(date),
                )
            })
            .collect()
    });

    // Keep the selected day in view when the strip is narrower than a week.
    use_effect(move || {
        let _selected = app.ui.read().selected;
        spawn(async move {
            let _ = dioxus::document::eval("document.querySelector('.day.selected')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })").await;
        });
    });

    rsx! {
        div { class: "strip",
            button {
                class: "arrow",
                title: "上一周",
                onclick: move |_| {
                    let start = app.ui.peek().strip_start;
                    app.ui_edit(|ui| ui.strip_start = shift_weeks(start, -7));
                },
                "‹"
            }
            div { class: "days",
                for (date, summary, marker, is_rest) in days {
                    {
                        let is_selected = date == selected;
                        let is_today = date == today;
                        let is_over = *over.read() == Some(date);
                        rsx! {
                            button {
                                key: "{date}",
                                class: if is_selected { "day selected" } else { "day" },
                                class: if is_today { "today" } else { "" },
                                class: if is_rest { "rest" } else { "" },
                                class: if is_over { "drop" } else { "" },
                                onclick: move |_| app.select_day(date),
                                ondragover: move |evt| {
                                    evt.prevent_default();
                                    over.set(Some(date));
                                },
                                ondragleave: move |_| over.set(None),
                                ondrop: move |evt| {
                                    evt.prevent_default();
                                    over.set(None);
                                    let source = app.dragged_todo();
                                    if let Some(source) = source {
                                        if !app.move_todo(source, Some(date)) {
                                            app.notify("无法调整日期", "重复的待办不能改期，请先取消重复。".to_string(), false);
                                        }
                                    }
                                },
                                if summary.total > 0 { span { class: "dot" } }
                                span { class: "weekday", "{todo_core::Weekday::of(date).zh()}" }
                                span { class: "date", "{todo_core::text::month_day(date)}" }
                                if let Some(marker) = marker { span { class: "rest", "{marker}" } }
                            }
                        }
                    }
                }
            }
            button {
                class: "arrow",
                title: "下一周",
                onclick: move |_| {
                    let start = app.ui.peek().strip_start;
                    app.ui_edit(|ui| ui.strip_start = shift_weeks(start, 7));
                },
                "›"
            }
        }
    }
}

/// Shift a date by whole weeks, staying inside the representable range.
pub fn shift_weeks(day: Date, weeks: i64) -> Date {
    day.checked_add_signed(Duration::weeks(weeks))
        .unwrap_or(day)
}

/// Label of a day in the "all open" view, and whether that day is overdue.
pub fn day_label(day: Date, today: Date) -> (String, bool) {
    let distance = todo_core::text::distance(day, today);
    let label = match distance {
        todo_core::text::Distance::Today => "今天".to_string(),
        _ => format!(
            "{} {}（{}）",
            todo_core::text::month_day(day),
            todo_core::Weekday::of(day).zh(),
            distance.label()
        ),
    };
    (label, day < today)
}
