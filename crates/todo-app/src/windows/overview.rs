//! Month overview: the whole month at a glance, with every day's todos.

use chrono::{Datelike, Duration};
use dioxus::desktop::use_window;
use dioxus::prelude::*;
use todo_core::settings::Layer;
use todo_core::{Color, Date, Id};

use crate::{
    components::Icon,
    export_dialog, platform,
    state::{App, ConfirmAction, DragPayload},
    windows::{self, hwnd, remember_position, use_key_forwarding},
};

/// Todos shown in a cell before it says "还有 N 项".
const SHOWN_PER_CELL: usize = 4;

#[derive(Debug, Clone, PartialEq)]
struct CellTodo {
    id: Id,
    title: String,
    done: bool,
    color: Option<Color>,
    /// A sub-todo; drawn indented and never dragged.
    child: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Cell {
    date: Date,
    out_of_month: bool,
    todos: Vec<CellTodo>,
    /// Holiday or festival name with its day-off / make-up-workday flag.
    name: Option<(&'static str, Option<bool>)>,
    lunar: Option<&'static str>,
    is_rest: bool,
    is_work: bool,
}

impl CellTodo {
    fn of(todo: &todo_core::Todo, child: bool) -> CellTodo {
        CellTodo {
            id: todo.id,
            title: todo.title.clone(),
            done: todo.done,
            color: todo.color,
            child,
        }
    }
}

/// The 42 cells of the month grid.
fn cells(app: &App, year: i32, month: u32) -> Vec<Cell> {
    let first_weekday = app.settings.peek().first_weekday;
    app.with_store(|store| {
        store
            .month_grid(year, month, first_weekday)
            .into_iter()
            .map(|calendar| {
                let date = calendar.date.unwrap_or_default();
                let todos = store
                    .day_view(date)
                    .into_iter()
                    .flat_map(|group| {
                        let children = group.children;
                        std::iter::once(CellTodo::of(group.todo, false))
                            .chain(children.into_iter().map(|child| CellTodo::of(child, true)))
                    })
                    .collect();
                Cell {
                    date,
                    out_of_month: date.month() != month,
                    todos,
                    name: calendar.info.map(|info| (info.name, info.off)),
                    lunar: calendar.lunar,
                    is_rest: todo_core::holiday::is_statutory_off(date),
                    is_work: todo_core::holiday::is_forced_workday(date),
                }
            })
            .collect()
    })
}

const SELECT_STYLE: &str =
    "height:26px;padding:0 6px;border:1px solid var(--border);border-radius:6px;background:var(--panel-2);outline:none";

#[component]
pub fn OverviewWindow(app: App) -> Element {
    let desktop = use_window();
    remember_position(app, "overview");
    use_key_forwarding();
    // "On the desktop" keeps the overview behind every other window.
    use_effect(move || {
        let on_desktop = app.settings.read().overview_on_desktop;
        platform::win32::set_layer(
            hwnd(&desktop),
            if on_desktop {
                Layer::Bottom
            } else {
                Layer::Normal
            },
        );
    });

    let (year, month) = app.ui.read().overview_month;
    let today = app.today();
    let this_year = today.year();
    let this_month = today.month();
    let selected = app.ui.peek().overview_selection.clone();
    let batch = app.ui.peek().overview_batch;
    let mut over = use_signal(|| None::<Date>);
    let cells = cells(&app, year, month);
    let selected_for_paste = selected.clone();

    rsx! {
        div {
            class: "overview key-root",
            onkeydown: move |evt| keys(&app, evt),
            oncontextmenu: move |evt| evt.prevent_default(),

            div { class: "head",
                button { class: "icon-btn", title: "上个月", onclick: move |_| shift(&app, -1), Icon { name: "left" } }
                button {
                    class: "month",
                    title: "回到本月",
                    onclick: move |_| app.show_overview_month(this_year, this_month),
                    "{year}年{month}月"
                }
                button { class: "icon-btn", title: "下个月", onclick: move |_| shift(&app, 1), Icon { name: "right" } }
                select {
                    style: SELECT_STYLE,
                    "aria-label": "年",
                    onchange: move |evt| app.show_overview_month(evt.value().parse().unwrap_or(year), month),
                    for y in (this_year - 1)..=(this_year + 2) {
                        option { selected: y == year, value: "{y}", "{y}年" }
                    }
                }
                select {
                    style: SELECT_STYLE,
                    "aria-label": "月",
                    onchange: move |evt| app.show_overview_month(year, evt.value().parse().unwrap_or(month)),
                    for m in 1..=12u32 {
                        option { selected: m == month, value: "{m}", "{m}月" }
                    }
                }
                span { class: "spacer" }
                button {
                    class: "btn small",
                    title: "把待办拖到这里，移到收集箱（不设日期）",
                    ondragover: move |evt| evt.prevent_default(),
                    ondrop: move |evt| {
                        evt.prevent_default();
                        if let Some(source) = app.dragged_todo() {
                            app.move_todo(source, None);
                        }
                        app.end_drag();
                    },
                    "收集箱"
                }
                button {
                    class: if batch { "btn small on" } else { "btn small" },
                    title: "选中几天后批量完成、删除或导出",
                    onclick: move |_| app.ui_edit(|ui| ui.overview_batch = !ui.overview_batch),
                    "批量操作"
                }
                button { class: "icon-btn", title: "关闭", onclick: move |_| windows::hide(&app, windows::Kind::Overview), Icon { name: "close" } }
            }

            if batch {
                div { class: "batch",
                    span { "{selected.len()} 天已选中（点选，Ctrl 加选，Shift 选一段）" }
                    span { class: "spacer" }
                    if !selected.is_empty() {
                        button { class: "btn small", onclick: move |_| app.overview_set_done(true), "设为完成" }
                        button { class: "btn small", onclick: move |_| app.overview_set_done(false), "设为未完成" }
                        button { class: "btn small", onclick: move |_| app.copy_todos(&app.overview_selected_todos()), "复制" }
                        button { class: "btn small", onclick: move |_| app.paste(&selected_for_paste), "粘贴" }
                        button { class: "btn small danger", onclick: move |_| delete_selected(&app), "删除" }
                        if let Some((from, until)) = app.overview_selected_range() {
                            button { class: "btn small", onclick: move |_| export_dialog::export_to_file(app, from, until), "导出" }
                        }
                    }
                }
            }

            div { class: "weekdays",
                for day in todo_core::Weekday::ALL { div { class: "weekday", "{day.zh()}" } }
            }
            div { class: "grid",
                for cell in cells {
                    {
                        let is_selected = selected.contains(&cell.date);
                        let is_over = *over.read() == Some(cell.date);
                        let hidden = cell.todos.len().saturating_sub(SHOWN_PER_CELL);
                        let shown: Vec<CellTodo> = cell.todos.iter().take(SHOWN_PER_CELL).cloned().collect();
                        rsx! {
                            div {
                                key: "{cell.date}",
                                class: "cell",
                                class: if cell.out_of_month { "out" } else { "" },
                                class: if cell.is_rest { "rest" } else { "" },
                                class: if cell.is_work { "work" } else { "" },
                                class: if is_selected { "selected" } else { "" },
                                class: if is_over { "drop" } else { "" },
                                onclick: move |evt| {
                                    let ctrl = evt.data().modifiers().contains(Modifiers::CONTROL);
                                    let shift = evt.data().modifiers().contains(Modifiers::SHIFT);
                                    app.select_overview_day(cell.date, ctrl, shift);
                                },
                                ondoubleclick: move |_| {
                                    app.select_day(cell.date);
                                    windows::show_main(&app);
                                },
                                ondragover: move |evt| {
                                    evt.prevent_default();
                                    over.set(Some(cell.date));
                                },
                                ondragleave: move |_| over.set(None),
                                ondrop: move |evt| {
                                    evt.prevent_default();
                                    over.set(None);
                                    if let Some(source) = app.dragged_todo() {
                                        if !app.move_todo(source, Some(cell.date)) {
                                            app.notify("无法调整日期", "重复的待办不能改期，请先取消重复。".to_string(), false);
                                        }
                                    }
                                    app.end_drag();
                                },
                                div { class: "top",
                                    span { class: "num", "{cell.date.day()}" }
                                    if let Some((name, flag)) = cell.name {
                                        span {
                                            class: if flag == Some(true) { "sub rest" } else if flag == Some(false) { "sub work" } else { "sub" },
                                            "{name}"
                                        }
                                    } else if let Some(lunar) = cell.lunar {
                                        span { class: "sub", "{lunar}" }
                                    }
                                }
                                div { class: "todos",
                                    for todo in shown {
                                        div {
                                            class: if todo.child { "todo child" } else { "todo" },
                                            key: "{todo.id}",
                                            title: if todo.child { "单击打开详情" } else { "单击打开详情，拖动改期" },
                                            draggable: if todo.child { "false" } else { "true" },
                                            onclick: move |evt| {
                                                evt.stop_propagation();
                                                windows::show_main(&app);
                                                app.open_editor(todo.id);
                                            },
                                            ondragstart: move |_| app.start_drag(DragPayload::Todo(todo.id)),
                                            ondragend: move |_| app.end_drag(),
                                            if let Some(color) = todo.color { span { class: "bar", style: "background:{color.hex()}" } }
                                            button {
                                                class: if todo.done { "tick done" } else { "tick" },
                                                title: if todo.done { "标记为未完成" } else { "标记为完成" },
                                                onclick: move |evt| {
                                                    evt.stop_propagation();
                                                    app.set_done(todo.id, !todo.done);
                                                },
                                            }
                                            span { "{todo.title}" }
                                        }
                                    }
                                    if hidden > 0 { span { class: "more", "还有 {hidden} 项" } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Show a neighbouring month.
fn shift(app: &App, step: i64) {
    let (year, month) = app.ui.peek().overview_month;
    let first = Date::from_ymd_opt(year, month, 1).unwrap_or_default() + Duration::days(31 * step);
    let first = Date::from_ymd_opt(first.year(), first.month(), 1).unwrap_or_default();
    app.show_overview_month(first.year(), first.month());
}

fn delete_selected(app: &App) {
    let days = app.ui.peek().overview_selection.clone();
    if days.is_empty() {
        return;
    }
    app.ask_confirm(
        format!("确定删除这 {} 天的全部待办吗？", days.len()),
        ConfirmAction::DeleteDays(days),
    );
}

/// Copy, paste and delete for the selected days; Escape closes the window.
fn keys(app: &App, evt: Event<KeyboardData>) {
    if evt.data().is_composing() {
        return;
    }
    let ctrl = evt.data().modifiers().contains(Modifiers::CONTROL);
    match evt.data().key() {
        Key::Escape => windows::hide(app, windows::Kind::Overview),
        Key::Character(letter) if ctrl && letter == "c" => {
            app.copy_todos(&app.overview_selected_todos())
        }
        Key::Character(letter) if ctrl && letter == "v" => {
            app.paste(&app.ui.peek().overview_selection.clone())
        }
        Key::Delete => delete_selected(app),
        _ => {}
    }
}
