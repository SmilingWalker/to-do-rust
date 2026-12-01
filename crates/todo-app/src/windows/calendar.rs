//! Desktop calendar widget: the month at a glance, with holidays, lunar dates
//! and how many todos each day still has open.

use chrono::{Datelike, Local};
use dioxus::desktop::use_window;
use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use todo_core::Date;

use crate::{
    components::Icon,
    platform,
    state::App,
    windows::{self, hwnd, remember_position, use_key_forwarding, Kind},
};

#[derive(Debug, Clone, PartialEq)]
struct Day {
    date: Date,
    out_of_month: bool,
    /// Festival or holiday name, with its day-off / make-up-workday flag.
    name: Option<(&'static str, Option<bool>)>,
    lunar: Option<&'static str>,
    open: usize,
    is_rest: bool,
    is_work: bool,
}

#[component]
pub fn CalendarWindow(app: App) -> Element {
    let desktop = use_window();
    let drag = desktop.clone();
    remember_position(app, "calendar");
    use_key_forwarding();
    use_effect(move || {
        let layer = app.settings.read().widgets.calendar.layer;
        platform::win32::set_layer(hwnd(&desktop), layer);
    });

    let mut month = use_signal(|| {
        let today = Local::now().date_naive();
        (today.year(), today.month())
    });
    let (year, shown) = *month.read();
    let today = app.today();
    let selected = app.ui.read().selected;
    let opacity = app.settings.read().widgets.calendar.opacity;
    let first_weekday = app.settings.peek().first_weekday;

    let days: Vec<Day> = app.with_store(|store| {
        store
            .month_grid(year, shown, first_weekday)
            .into_iter()
            .map(|calendar| {
                let date = calendar.date.unwrap_or_default();
                Day {
                    date,
                    out_of_month: date.month() != shown,
                    name: calendar.info.map(|info| (info.name, info.off)),
                    lunar: calendar.lunar,
                    open: calendar.summary.open(),
                    is_rest: todo_core::holiday::is_statutory_off(date),
                    is_work: todo_core::holiday::is_forced_workday(date),
                }
            })
            .collect()
    });

    rsx! {
        div {
            class: "card cal",
            class: "key-root",
            onkeydown: move |evt| {
                if evt.data().key() == Key::Escape {
                    windows::hide(&app, Kind::Calendar);
                }
            },
            style: "opacity:{opacity}",
            div { class: "widget-head",
                button { class: "icon-btn", title: "上个月", onclick: move |_| shift_month(month, year, shown, -1), Icon { name: "left" } }
                span {
                    class: "title",
                    style: "text-align:center",
                    title: "拖动移动窗口，点击回到本月",
                    onmousedown: move |evt| {
                        if evt.data().trigger_button() == Some(MouseButton::Primary) {
                            drag.drag();
                        }
                    },
                    ondoubleclick: move |_| {
                        let now = Local::now().date_naive();
                        month.set((now.year(), now.month()));
                    },
                    "{year}年{shown}月"
                }
                button { class: "icon-btn", title: "下个月", onclick: move |_| shift_month(month, year, shown, 1), Icon { name: "right" } }
                button { class: "icon-btn", title: "快速添加到今天", onclick: move |_| windows::show(&app, Kind::QuickAdd), Icon { name: "plus" } }
                button { class: "icon-btn", title: "打开主窗口", onclick: move |_| windows::show_main(&app), Icon { name: "open" } }
                button { class: "icon-btn", title: "关闭", onclick: move |_| windows::hide(&app, Kind::Calendar), Icon { name: "close" } }
            }
            div { class: "cal-weekdays",
                for day in todo_core::Weekday::ALL { div { class: "cal-weekday", "{day.zh()}" } }
            }
            div { class: "cal-grid",
                for day in days {
                    {
                        let is_today = day.date == today;
                        let is_selected = day.date == selected;
                        rsx! {
                            button {
                                key: "{day.date}",
                                class: "cal-cell",
                                class: if day.out_of_month { "out" } else { "" },
                                class: if day.is_rest { "rest" } else { "" },
                                class: if day.is_work { "work" } else { "" },
                                class: if is_today { "today" } else { "" },
                                class: if is_selected { "selected" } else { "" },
                                title: "在主窗口中查看这一天",
                                onclick: move |_| {
                                    app.select_day(day.date);
                                    windows::show_main(&app);
                                },
                                span { class: "cal-num", "{day.date.day()}" }
                                if let Some((name, flag)) = day.name {
                                    span { class: if flag == Some(true) { "cal-sub rest" } else if flag == Some(false) { "cal-sub work" } else { "cal-sub" }, "{name}" }
                                } else if let Some(lunar) = day.lunar {
                                    span { class: "cal-sub", "{lunar}" }
                                }
                                if day.open > 0 { span { class: "cal-open", "{day.open}" } }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Show a neighbouring month in the widget.
fn shift_month(mut signal: Signal<(i32, u32)>, year: i32, month: u32, step: i64) {
    let first =
        Date::from_ymd_opt(year, month, 1).unwrap_or_default() + chrono::Duration::days(31 * step);
    let first = Date::from_ymd_opt(first.year(), first.month(), 1).unwrap_or_default();
    signal.set((first.year(), first.month()));
}
