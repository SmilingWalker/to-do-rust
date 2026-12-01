//! The review window: what got done in a week, day by day, with a few figures
//! that say how the week went, and an AI report that reads them.

use chrono::Datelike;
use dioxus::prelude::*;
use todo_core::{
    ai,
    review::{self, CompletedItem, Review},
};

use crate::{
    components::{Icon, Tags},
    platform,
    state::App,
    windows::{self, remember_position, use_key_forwarding, Kind},
};

#[component]
pub fn ReviewWindow(app: App) -> Element {
    remember_position(app, "review");
    use_key_forwarding();
    // Any day of the week on show.
    let anchor = use_signal(|| app.today());
    let mut report = use_signal(Report::default);
    // Another week: the report of the one before no longer applies.
    use_effect(move || {
        anchor();
        report.set(Report::default());
    });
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
    let title = week_label(&review);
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
                    button { class: "btn small", onclick: move |_| set_week(anchor, today), "回到本周" }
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
                ReportPanel { app, anchor: anchor(), report }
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

/// "11月30日 – 12月6日".
fn week_label(review: &Review) -> String {
    format!(
        "{}月{}日 – {}月{}日",
        review.from.month(),
        review.from.day(),
        review.until.month(),
        review.until.day()
    )
}

/// Show the week `weeks` away from `from`.
fn shift_week(mut anchor: Signal<todo_core::Date>, from: todo_core::Date, weeks: i64) {
    anchor.set(from + chrono::Duration::weeks(weeks));
}

fn set_week(mut anchor: Signal<todo_core::Date>, day: todo_core::Date) {
    anchor.set(day);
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

// ----- the AI report

/// The AI report of the week on show.
#[derive(Debug, Clone, PartialEq, Default)]
struct Report {
    text: Option<String>,
    error: Option<String>,
    busy: bool,
}

/// Ask the model for a report on the week of `anchor`, in the background.
fn generate(mut report: Signal<Report>, app: App, anchor: todo_core::Date) {
    if report.read().busy {
        return;
    }
    let first_weekday = app.settings.peek().first_weekday;
    let settings = app.settings.peek().ai.clone();
    let key = platform::secrets::unprotect(&settings.api_key);
    let (week, text, upcoming) = app.with_store(|store| {
        let review = review::week_review(store, anchor, first_weekday);
        let after = review.until + chrono::Duration::days(1);
        (
            week_label(&review),
            review::to_markdown(&review),
            review::upcoming_markdown(store, after, after + chrono::Duration::days(6), 20),
        )
    });
    report.set(Report {
        busy: true,
        ..Default::default()
    });
    // Detached from the window, which may close while the model is thinking.
    dioxus::prelude::dioxus_core::spawn_forever(async move {
        let result = tokio::task::spawn_blocking(move || {
            ai::weekly_report(&settings, &key, &week, &text, &upcoming)
        })
        .await
        .unwrap_or_else(|error| Err(ai::AiError::Network(error.to_string())));
        let mut report = report;
        let (text, error) = match result {
            Ok(text) => (Some(text), None),
            Err(error) => (None, Some(error.to_string())),
        };
        report.set(Report {
            text,
            error,
            busy: false,
        });
    });
}

#[component]
fn ReportPanel(app: App, anchor: todo_core::Date, report: Signal<Report>) -> Element {
    let state = report.read().clone();
    let has_key = !platform::secrets::unprotect(&app.settings.peek().ai.api_key)
        .trim()
        .is_empty();
    let report_text = state.text.clone();
    let to_show = report_text.clone();

    rsx! {
        div { class: "report",
            div { class: "report-head",
                span { class: "report-title", "AI 周报" }
                span { class: "status", if state.busy { "正在阅读这一周的记录…" } }
                span { class: "spacer" }
                if let Some(text) = report_text.clone() {
                    button { class: "btn small", onclick: move |_| {
                        platform::set_clipboard_text(&text);
                        app.notify("已复制", "周报已复制到剪贴板".to_string(), false);
                    }, "复制" }
                    button { class: "btn small", onclick: move |_| save_report(report_text.clone(), anchor), "保存" }
                }
                button { class: "btn small primary", disabled: state.busy, onclick: move |_| generate(report, app, anchor),
                    if state.text.is_some() { "重新生成" } else { "生成周报" }
                }
            }
            if state.busy { p { class: "status", "通常需要十几秒。" } }
            if let Some(error) = state.error.clone() {
                div { class: "report-error",
                    "{error}"
                    if !has_key {
                        button { class: "btn small", onclick: move |_| windows::show(&app, Kind::Settings), "打开设置" }
                    }
                }
            }
            if let Some(text) = to_show { ReportText { text } }
            if !state.busy && state.text.is_none() && state.error.is_none() {
                p { class: "status", "让 AI 读一读这一周的记录，写一份小结：概览、亮点、要注意的地方和下周建议。" }
            }
        }
    }
}

/// Save the report as a Markdown file.
fn save_report(text: Option<String>, anchor: todo_core::Date) {
    dioxus::prelude::dioxus_core::spawn_forever(async move {
        let Some(text) = text else { return };
        let picked = rfd::AsyncFileDialog::new()
            .set_file_name(format!("AI周报-{}.md", todo_core::text::iso(anchor)))
            .add_filter("Markdown", &["md"])
            .save_file()
            .await;
        let Some(file) = picked else { return };
        let _ = tokio::fs::write(file.path(), text).await;
    });
}

/// A line of the report: a heading, a list item with its marker, or text.
#[derive(Debug, Clone, PartialEq)]
enum Block {
    Heading(String),
    Item(String, String),
    Text(String),
}

/// Split a Markdown reply into lines the report can show: headings, list
/// items and paragraphs. Models answer with little else.
fn blocks(text: &str) -> Vec<Block> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let heading = line.trim_start_matches('#');
            if heading.len() < line.len() {
                return Block::Heading(heading.trim().to_string());
            }
            for marker in ["- ", "* ", "• "] {
                if let Some(rest) = line.strip_prefix(marker) {
                    return Block::Item("•".into(), rest.trim().to_string());
                }
            }
            let digits = line.chars().take_while(char::is_ascii_digit).count();
            if digits > 0 && line[digits..].starts_with(". ") {
                return Block::Item(
                    line[..digits].to_string() + ".",
                    line[digits + 2..].trim().to_string(),
                );
            }
            Block::Text(line.to_string())
        })
        .collect()
}

/// Text with `**bold**` parts.
#[component]
fn Inline(text: String) -> Element {
    let parts = inline_parts(&text);
    rsx! {
        for (bold, part) in parts {
            if bold { b { "{part}" } } else { "{part}" }
        }
    }
}

/// Split text into `(bold, text)` parts on `**`.
fn inline_parts(text: &str) -> Vec<(bool, String)> {
    let mut parts = Vec::new();
    let mut rest = text;
    let mut bold = false;
    while let Some(at) = rest.find("**") {
        if at > 0 {
            parts.push((bold, rest[..at].to_string()));
        }
        rest = &rest[at + 2..];
        bold = !bold;
    }
    if !rest.is_empty() {
        parts.push((bold, rest.to_string()));
    }
    parts
}

/// The model's reply, which is Markdown, laid out with headings and lists.
#[component]
fn ReportText(text: String) -> Element {
    rsx! {
        div { class: "report-text",
            for block in blocks(&text) {
                match block {
                    Block::Heading(line) => rsx! { h4 { Inline { text: line } } },
                    Block::Item(marker, line) => rsx! { div { class: "li", span { class: "marker", "{marker}" } Inline { text: line } } },
                    Block::Text(line) => rsx! { p { Inline { text: line } } },
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_split_into_headings_items_and_text() {
        let found = blocks(
            "## 本周概览\n这一周很扎实。\n\n- 完成了周报\n* 开了三次会\n1. 先写日报\n2. 再复盘\n**注意**：别熬夜\n###",
        );
        assert_eq!(
            found,
            [
                Block::Heading("本周概览".into()),
                Block::Text("这一周很扎实。".into()),
                Block::Item("•".into(), "完成了周报".into()),
                Block::Item("•".into(), "开了三次会".into()),
                Block::Item("1.".into(), "先写日报".into()),
                Block::Item("2.".into(), "再复盘".into()),
                Block::Text("**注意**：别熬夜".into()),
                Block::Heading(String::new()),
            ]
        );
        assert!(blocks("").is_empty());
    }

    #[test]
    fn bold_is_found_between_double_stars() {
        assert_eq!(
            inline_parts("a **b** c"),
            [
                (false, "a ".into()),
                (true, "b".into()),
                (false, " c".into())
            ]
        );
        assert_eq!(inline_parts("**只有粗体**"), [(true, "只有粗体".into())]);
        assert_eq!(inline_parts("没有星号"), [(false, "没有星号".into())]);
        // An unclosed marker makes the rest bold rather than vanish.
        assert_eq!(inline_parts("**没关掉"), [(true, "没关掉".into())]);
        assert!(inline_parts("**").is_empty());
    }

    #[test]
    fn the_week_is_labelled_by_its_first_and_last_day() {
        let from = todo_core::Date::from_ymd_opt(2026, 11, 30).unwrap();
        let review = Review {
            from,
            until: from + chrono::Duration::days(6),
            ..Default::default()
        };
        assert_eq!(week_label(&review), "11月30日 – 12月6日");
    }
}
