//! The review window: what got done in a week, day by day, with a few figures
//! that say how the week went.

use chrono::Datelike;
use dioxus::prelude::*;
use todo_core::review::{self, CompletedItem, Review};

use crate::{
    components::{Icon, Tags},
    state::App,
    windows::{self, remember_position, use_key_forwarding, Kind},
};

#[component]
pub fn ReviewWindow(app: App) -> Element {
    remember_position(app, "review");
    use_key_forwarding();
    // Any day of the week on show.
    let mut anchor = use_signal(|| app.today());
    let (today, first_weekday) = {
        let settings = app.settings.read();
        (app.today(), settings.first_weekday)
    };
    let (review, span) = app.with_store(|store| {
        (
            review::week_review(store, anchor(), first_weekday),
            review::completed_span(store),
        )
    });
    let is_current = today >= review.from && today <= review.until;
    let title = format!(
        "{}月{}日 – {}月{}日",
        review.from.month(),
        review.from.day(),
        review.until.month(),
        review.until.day()
    );
    let shown_from = review.from;
    // Weeks before the first thing ever finished hold nothing.
    let has_earlier = span.is_none_or(|(first, _)| first < review.from);

    rsx! {
        div {
            class: "review",
            class: "key-root",
            onkeydown: move |evt| match evt.data().key() {
                Key::Escape => windows::hide(&app, Kind::Review),
                Key::ArrowLeft if has_earlier => shift_week(anchor, shown_from, -1),
                Key::ArrowRight if !is_current => shift_week(anchor, shown_from, 1),
                _ => {}
            },
            div { class: "head",
                button { class: "icon-btn", title: "上一周", disabled: !has_earlier, onclick: move |_| shift_week(anchor, shown_from, -1), Icon { name: "left" } }
                span { class: "month", "{title}" if is_current { " · 本周" } }
                button { class: "icon-btn", title: "下一周", disabled: is_current, onclick: move |_| shift_week(anchor, shown_from, 1), Icon { name: "right" } }
                if !is_current {
                    button { class: "btn small", onclick: move |_| anchor.set(today), "回到本周" }
                }
                span { class: "spacer" }
                button { class: "btn small", title: "把这一周的回顾存成 Markdown", onclick: move |_| export(app, anchor()), Icon { name: "export" } "导出" }
                button { class: "icon-btn", title: "关闭", onclick: move |_| windows::hide(&app, Kind::Review), Icon { name: "close" } }
            }
            div { class: "review-body",
                div { class: "review-stats",
                    Stat { value: "{review.total()}", unit: "项", label: "完成", note: if review.sub_tasks > 0 { format!("另有子待办 {} 项", review.sub_tasks) } else { String::new() } }
                    Stat { value: "{review.created}", unit: "项", label: "新增", note: String::new() }
                    if review.on_time + review.late > 0 {
                        Stat { value: "{review.on_time}", unit: "/ {review.late}", label: "按时 / 延期完成", note: String::new() }
                    } else {
                        Stat { value: "—", unit: "", label: "按时 / 延期完成", note: String::new() }
                    }
                    Stat { value: "{review.longest_streak}", unit: "天", label: "连续有完成", note: String::new() }
                    if let Some(day) = review.busiest() {
                        Stat { value: "{day.count}", unit: "项", label: format!("最忙：{}", todo_core::Weekday::of(day.date).zh()), note: String::new() }
                    } else {
                        Stat { value: "—", unit: "", label: "最忙的一天", note: String::new() }
                    }
                }
                if review.is_empty() {
                    div { class: "empty", "这一周还没有完成的待办" }
                } else {
                    div { class: "review-chart",
                        for day in &review.days {
                            {
                                let height = if day.count == 0 { 3 } else { 8 + 56 * day.count / max_count(&review) };
                                rsx! {
                                    div { class: "chart-col", class: if day.count > 0 { "has" } else { "" }, class: if day.date == today { "today" } else { "" },
                                        title: "{day.count} 项",
                                        span { class: "num", if day.count > 0 { "{day.count}" } }
                                        div { class: "bar", style: "height:{height}px" }
                                        span { class: "weekday", "{todo_core::Weekday::of(day.date).zh()}" }
                                    }
                                }
                            }
                        }
                    }
                    if !review.tags.is_empty() {
                        div { class: "review-tags",
                            span { class: "label", "常做的事" }
                            for (tag, count) in &review.tags {
                                span { class: "chip", "{tag} {count}" }
                            }
                        }
                    }
                    for day in review.days.iter().rev() {
                        if !day.items.is_empty() {
                            div { class: "review-day",
                                h3 {
                                    "{todo_core::Weekday::of(day.date).zh()} {todo_core::text::month_day(day.date)}"
                                    span { class: "count", "{day.count} 项" }
                                    if day.date == today { span { class: "count", "今天" } }
                                }
                                for item in &day.items { ItemRow { app, item: item.clone() } }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Show the week `weeks` away from `from`.
fn shift_week(mut anchor: Signal<todo_core::Date>, from: todo_core::Date, weeks: i64) {
    anchor.set(from + chrono::Duration::weeks(weeks));
}

fn max_count(review: &Review) -> usize {
    review.busiest().map_or(1, |day| day.count)
}

/// One figure of the week.
#[component]
fn Stat(value: String, unit: String, label: String, note: String) -> Element {
    rsx! {
        div { class: "stat",
            div { class: "value", "{value}" small { "{unit}" } }
            div { class: "label", "{label}" if !note.is_empty() { "（{note}）" } }
        }
    }
}

/// A finished todo in the list of a day.
#[component]
fn ItemRow(app: App, item: CompletedItem) -> Element {
    let done_on = item.todo.done_on;
    let late = match (item.todo.date, item.todo.done_on) {
        (Some(due), Some(done_on)) if done_on > due => Some((done_on - due).num_days()),
        _ => None,
    };
    rsx! {
        div {
            class: "review-item",
            class: if item.depth > 0 { "child" } else { "" },
            title: "在主窗口中查看这一天",
            onclick: move |_| {
                if let Some(day) = done_on {
                    app.select_day(day);
                    windows::show_main(&app);
                }
            },
            Icon { name: "check" }
            span { class: "review-title", "{item.todo.title}" }
            if item.depth == 0 { Tags { tags: item.todo.tags.clone(), app } }
            if let Some(days) = late { span { class: "late", "延期 {days} 天" } }
        }
    }
}

/// Save the week as a Markdown file.
fn export(app: App, anchor: todo_core::Date) {
    let first_weekday = app.settings.peek().first_weekday;
    let (text, from) = app.with_store(|store| {
        let review = review::week_review(store, anchor, first_weekday);
        (review::to_markdown(&review), review.from)
    });
    dioxus::prelude::dioxus_core::spawn_forever(async move {
        let picked = rfd::AsyncFileDialog::new()
            .set_file_name(format!("周回顾-{}.md", todo_core::text::iso(from)))
            .add_filter("Markdown", &["md"])
            .save_file()
            .await;
        let Some(file) = picked else { return };
        if let Err(error) = tokio::fs::write(file.path(), text).await {
            app.notify("导出失败", error.to_string(), false);
        }
    });
}
