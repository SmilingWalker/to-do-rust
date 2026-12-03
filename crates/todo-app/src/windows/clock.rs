//! The clock widget: the time, the date with its lunar counterpart, and the
//! weather of a chosen city with the week ahead.

use chrono::{Datelike, Local};
use dioxus::desktop::use_window;
use dioxus::prelude::*;
use todo_core::weather::{self, glyph, Place};

use crate::{
    components::{drag::drag_handlers, Icon},
    state::App,
    windows::{self, remember_position, use_key_forwarding, use_passive, use_stacking, Kind},
};

#[component]
pub fn ClockWindow(app: App) -> Element {
    let desktop = use_window();
    let drag = drag_handlers(desktop.clone());
    remember_position(app, "clock");
    use_key_forwarding();
    use_stacking(app, Kind::Clock);
    use_passive(app, Kind::Clock);
    // Weather may have gone stale while the widget was hidden.
    use_hook(|| app.refresh_weather(false));

    let mut picking = use_signal(|| false);
    let (opacity, place) = {
        let settings = app.settings.read();
        (
            settings.widgets.clock.opacity,
            settings.weather.place.clone(),
        )
    };
    let (now, weather, error, fetching) = {
        let runtime = app.runtime.read();
        (
            runtime.now,
            runtime.weather.clone(),
            runtime.weather_error.clone(),
            runtime.weather_fetching,
        )
    };

    let today = now.date_naive();
    let time = now.format("%H:%M").to_string();
    let date_line = format!(
        "{}月{}日 {} · 农历{}",
        today.month(),
        today.day(),
        todo_core::Weekday::of(today).zh(),
        todo_core::lunar::full_text(today).unwrap_or_default()
    );
    let now_line = weather.as_ref().map(|weather| {
        let mut parts = vec![format!("体感 {:.0}°", weather.feels_like_c)];
        if let Some(humidity) = weather.humidity {
            parts.push(format!("湿度 {humidity}%"));
        }
        if let Some(wind) = &weather.wind {
            parts.push(wind.clone());
        }
        parts.join(" · ")
    });
    let temperature = weather
        .as_ref()
        .map(|weather| format!("{:.0}°", weather.temperature_c))
        .unwrap_or_default();
    // Weekday, glyph, condition, temperatures, and rain chance when it matters.
    let rows: Vec<(&'static str, &'static str, String, String, Option<String>)> = weather
        .iter()
        .flat_map(|weather| weather.days.iter())
        .map(|day| {
            let label = match (day.date - today).num_days() {
                0 => "今天",
                1 => "明天",
                _ => todo_core::Weekday::of(day.date).zh(),
            };
            (
                label,
                glyph(&day.condition),
                day.condition.clone(),
                format!("{:.0}° / {:.0}°", day.high_c, day.low_c),
                day.rain_chance
                    .filter(|chance| *chance >= 20)
                    .map(|chance| format!("{chance}%")),
            )
        })
        .collect();
    let updated = weather
        .as_ref()
        .map(|weather| {
            format!(
                "更新于 {}",
                weather.fetched_at.with_timezone(&Local).format("%H:%M")
            )
        })
        .unwrap_or_default();
    let foot = match (&error, weather.is_some()) {
        (Some(error), false) => error.clone(),
        (Some(error), true) => format!("{updated} · 刷新失败：{error}"),
        (None, _) => updated,
    };
    let waiting = fetching && weather.is_none();

    rsx! {
        div {
            class: "card clock",
            class: "key-root",
            style: "opacity:{opacity}",
            onkeydown: move |evt| {
                if evt.data().key() == Key::Escape {
                    windows::hide(&app, Kind::Clock);
                }
            },
            div { class: "widget-head",
                span {
                    class: "title",
                    title: "拖动移动窗口",
                    onmousedown: move |evt| drag.down.call(evt),
                    onmousemove: move |evt| drag.r#move.call(evt),
                    onmouseup: move |evt| drag.up.call(evt),
                    "天气时钟"
                }
                button {
                    class: "icon-btn",
                    class: if picking() { "on" } else { "" },
                    title: "选择城市",
                    onclick: move |_| picking.toggle(),
                    Icon { name: "location" }
                }
                button {
                    class: "icon-btn",
                    title: "刷新天气",
                    disabled: fetching,
                    onclick: move |_| app.refresh_weather(true),
                    Icon { name: "refresh" }
                }
                button { class: "icon-btn", title: "打开主窗口", onclick: move |_| windows::show_main(&app), Icon { name: "open" } }
                button { class: "icon-btn", title: "关闭", onclick: move |_| windows::hide(&app, Kind::Clock), Icon { name: "close" } }
            }
            if picking() {
                div { class: "clock-body",
                    CityPicker { app, onpicked: Callback::new(move |_| picking.set(false)) }
                }
            } else {
                div { class: "clock-body",
                    div { class: "clock-time",
                        span { class: "time", "{time}" }
                        span { class: "now",
                            if let Some(weather) = &weather {
                                span { class: "glyph", "{glyph(&weather.condition)}" }
                                span { "{temperature}" }
                            } else {
                                span { class: "glyph dim", "--" }
                            }
                        }
                    }
                    div { class: "clock-date", "{date_line}" }
                    if let Some(line) = &now_line {
                        div { class: "clock-now", "{line}" }
                    }
                    if let Some(weather) = &weather {
                        for advice in &weather.advisories {
                            div { class: "clock-advice", "⚠ {advice}" }
                        }
                        div { class: "forecast",
                            for (label, icon, condition, temps, rain) in rows {
                                div { class: "fc-day",
                                    span { "{label}" }
                                    span { class: "glyph", "{icon}" }
                                    span { class: "cond", title: "{condition}", "{condition}" }
                                    span { class: "temps",
                                        "{temps}"
                                        if let Some(rain) = rain { span { class: "rain", "☔ {rain}" } }
                                    }
                                }
                            }
                        }
                    } else if waiting {
                        div { class: "empty", style: "padding:22px 0", "正在获取天气…" }
                    } else if place.is_some() && error.is_some() {
                        div { class: "empty", style: "padding:18px 0",
                            p { class: "status", style: "margin:0 0 10px", "{error.clone().unwrap_or_default()}" }
                            button { class: "btn small", onclick: move |_| app.refresh_weather(true), "重试" }
                        }
                    } else if place.is_none() {
                        div { class: "empty", style: "padding:22px 0",
                            "还没有选择城市"
                            button { class: "btn small", style: "display:block;margin:10px auto 0", onclick: move |_| picking.set(true), "选择城市" }
                        }
                    }
                    div { class: "clock-foot",
                        if let Some(place) = &place {
                            span { class: "link", title: "{place.name}", onclick: move |_| picking.set(true), "{short_name(place)}" }
                        }
                        if !foot.is_empty() {
                            span { class: if error.is_some() { "err" } else { "" }, "{foot}" }
                        }
                    }
                }
            }
        }
    }
}

/// The first part of a place name as the city search gives it: "杭州" for "杭州 · 浙江 · 中国".
fn short_name(place: &Place) -> &str {
    place.name.split(" · ").next().unwrap_or(&place.name)
}

/// Search for a city and pick one.
#[component]
pub fn CityPicker(app: App, onpicked: Callback<()>) -> Element {
    let desktop = use_window();
    let on_down = desktop.clone();
    let mut query = use_signal(String::new);
    let mut results = use_signal(Vec::<Place>::new);
    let mut busy = use_signal(|| false);
    let mut error = use_signal(String::new);
    let mut run = move || {
        let text = query.read().trim().to_string();
        if text.is_empty() || busy() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let searched = text.clone();
        // Detached from the picker, which closes as soon as a city is chosen.
        dioxus::prelude::dioxus_core::spawn_forever(async move {
            let found = tokio::task::spawn_blocking(move || weather::search_places(&text))
                .await
                .unwrap_or_else(|e| Err(weather::WeatherError::Network(e.to_string())));
            busy.set(false);
            match found {
                Ok(list) if !list.is_empty() => results.set(list),
                Ok(_) => error.set(format!("没有找到“{searched}”")),
                Err(e) => error.set(e.to_string()),
            }
        });
    };
    let list: Vec<Place> = results.read().clone();
    let message = error.read().clone();

    rsx! {
        div { class: "city-picker",
            div { class: "city-search",
                input {
                    r#type: "text",
                    placeholder: "输入城市名，如 杭州、厦门",
                    initial_value: "",
                    onmousedown: move |_| windows::activate_input(&on_down),
                    oninput: move |evt| query.set(evt.value()),
                    onkeydown: move |evt| {
                        if evt.data().key() == Key::Enter {
                            run();
                        }
                    },
                }
                button { class: "btn small", disabled: busy, onclick: move |_| run(), if busy() { "搜索中…" } else { "搜索" } }
            }
            if !message.is_empty() { p { class: "status", style: "margin:0", "{message}" } }
            div { class: "city-results",
                for place in list {
                    button {
                        class: "city-result",
                        key: "{place.name}",
                        onclick: move |_| {
                            app.set_weather_place(place.clone());
                            onpicked.call(());
                        },
                        "{place.name}"
                    }
                }
            }
        }
    }
}
