//! The week of round day buttons under the date: pick a day, or drop a todo
//! on a day to move it. Today is filled with the app's gradient, the chosen
//! day has a ring around it.

use chrono::{Datelike, Duration};
use dioxus::prelude::*;
use todo_core::{query::DaySummary, Date};

use crate::{components::Icon, state::App};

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
            div { class: "days",
                for (date, summary, marker, is_rest) in days {
                    {
                        let is_selected = date == selected;
                        let is_today = date == today;
                        let is_over = *over.read() == Some(date);
                        let label = format!(
                            "{} {}{}",
                            todo_core::text::iso(date),
                            todo_core::Weekday::of(date).zh(),
                            marker.map(|marker| format!("（{marker}）")).unwrap_or_default()
                        );
                        rsx! {
                            button {
                                key: "{date}",
                                class: "day",
                                class: if is_selected { "selected" } else { "" },
                                class: if is_today { "today" } else { "" },
                                class: if summary.total > 0 { "has" } else { "" },
                                class: if is_over { "drop" } else { "" },
                                title: "{label}",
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
                                span { class: "weekday", "{todo_core::Weekday::of(date).zh_short()}" }
                                span { class: "num", "{date.day()}" }
                                // Under the circle: a day off, or a dot when the day has todos.
                                span { class: "mark",
                                    if let Some(marker) = marker {
                                        span { class: if is_rest { "rest" } else { "work" }, "{marker}" }
                                    } else if summary.total > 0 {
                                        span { class: "pip" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "strip-nav",
                button {
                    class: "icon-btn",
                    title: "上一周",
                    onclick: move |_| {
                        let start = app.ui.peek().strip_start;
                        app.ui_edit(|ui| ui.strip_start = shift_weeks(start, -1));
                    },
                    Icon { name: "back" }
                }
                button {
                    class: "icon-btn flip",
                    title: "下一周",
                    onclick: move |_| {
                        let start = app.ui.peek().strip_start;
                        app.ui_edit(|ui| ui.strip_start = shift_weeks(start, 1));
                    },
                    Icon { name: "back" }
                }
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

#[cfg(test)]
mod tests {
    use chrono::Datelike;

    use todo_core::Date;

    use super::shift_weeks;

    #[test]
    fn a_week_is_seven_days() {
        // The arrows of the strip once passed 7 for "a week", and jumped seven.
        let friday = Date::from_ymd_opt(2026, 12, 4).unwrap();
        let next = shift_weeks(friday, 1);
        assert_eq!((next.year(), next.month(), next.day()), (2026, 12, 11));
        assert_eq!(
            shift_weeks(friday, -1),
            Date::from_ymd_opt(2026, 11, 27).unwrap()
        );
        // Out of range: the date itself, rather than a panic.
        assert_eq!(shift_weeks(Date::MAX, 1), Date::MAX);
    }
}
