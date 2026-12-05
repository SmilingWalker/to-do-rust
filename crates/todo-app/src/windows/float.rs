//! The mini floating list: the todos of the day always at hand, on a rounded
//! card over the desktop. Tick things off, add a line at the bottom, open a
//! menu on a row, or fold the whole thing up to its title bar. A right-click
//! on the title bar changes what the card shows and how.

use std::time::Duration;

use chrono::Duration as Days;
use dioxus::desktop::tao::dpi::PhysicalSize;
use dioxus::desktop::{use_window, DesktopContext};
use dioxus::html::input_data::MouseButton;
use dioxus::html::PointerEvent;
use dioxus::prelude::*;
use todo_core::{settings::Layer, Date, Id, Todo};

use crate::{
    components::{
        drag::drag_handlers,
        fields,
        menu::{self, Item, MenuFrame, Separator, Toggle},
        todo_menu::TodoMenu,
        Checkbox, Icon,
    },
    platform,
    state::{App, DragPayload, MenuAt, ViewMode},
    windows::{self, hwnd, remember_float, settings, use_passive, use_stacking, Kind, FRAME},
};

/// Height of the float's title bar, in logical pixels.
pub const HEAD: f64 = 46.0;

/// What has to stay visible below the title bar of an open card: a row and
/// the add field.
const BODY_MIN: f64 = 36.0 + 50.0;

/// Smallest size of the float's window, in logical pixels: wide enough for
/// its title bar, and as high as the folded-up bar, or as an open card with
/// one row, whichever it is now. The window is resized from the corner grip
/// and at its edges, so this is what stops it being dragged too small.
pub fn min_size(collapsed: bool) -> (f64, f64) {
    let height = if collapsed { HEAD } else { HEAD + BODY_MIN };
    (200.0 + 2.0 * FRAME, height + 2.0 * FRAME)
}

/// Put the cursor in the add field.
const FOCUS_ADD: &str = "document.querySelector('.float-add')?.focus()";

/// Room the title bar's menu needs. Matches the stylesheet.
const MENU_WIDTH: i32 = 248;
const MENU_HEIGHT: i32 = 7 * menu::ITEM + menu::SEPARATOR + menu::PADDING;

#[component]
pub fn FloatWindow(app: App) -> Element {
    let desktop = use_window();
    let for_hook = desktop.clone();
    remember_float(app);

    // On top, at the bottom, or in the desktop, as the settings say; and out
    // of the keyboard's way when it is merely clicked.
    use_stacking(app, Kind::Float);
    use_passive(app, Kind::Float);
    use_hook(move || watch_for_edge(app, for_hook));

    let (opacity, hover_opaque, only_open, show_all, tag, collapsed) = {
        let settings = app.settings.read();
        let float = &settings.widgets.float;
        (
            float.opacity,
            float.hover_opaque,
            float.only_open,
            float.show_all_open,
            float.tag.clone(),
            float.collapsed,
        )
    };
    let selected = app.ui.read().selected;
    let today = app.today();
    let (renaming, menu, bar_menu) = {
        let ui = app.ui.read();
        (
            ui.renaming.filter(|_| ui.renaming_in_float),
            ui.menu,
            ui.float_menu,
        )
    };
    let left = {
        let runtime = app.runtime.read();
        runtime
            .pomodoro
            .as_ref()
            .map(|timer| (timer.ends - runtime.now).num_seconds().max(0))
    };

    // Everything that could be listed; finished and tagged items are then
    // hidden as the settings say, so the ring still counts them.
    let base: Vec<Todo> = app.with_store(|store| {
        if show_all {
            store
                .all_open(today)
                .into_iter()
                .flat_map(|group| std::iter::once(group.group.todo).chain(group.group.children))
                .cloned()
                .collect()
        } else {
            store.todos_on(selected).into_iter().cloned().collect()
        }
    });
    let shown_day = if show_all { None } else { Some(selected) };
    let todos: Vec<Todo> = base
        .iter()
        .filter(|todo| {
            (!only_open || !todo.done) && tag.as_ref().is_none_or(|t| todo.tags.contains(t))
        })
        .cloned()
        .collect();
    let total = base.len();
    let done = base.iter().filter(|todo| todo.done).count();
    let open_count = total - done;
    let progress = if total == 0 {
        0.0
    } else {
        done as f32 / total as f32
    };
    let heading = if show_all {
        "全部未完成".to_string()
    } else if selected == today {
        "今天".to_string()
    } else {
        format!(
            "{} {}",
            todo_core::text::month_day(selected),
            todo_core::Weekday::of(selected).zh()
        )
    };
    // The day a new line goes to.
    let add_day = if show_all {
        Some(today)
    } else {
        Some(selected)
    };
    let mut draft = use_signal(String::new);
    // The row opened by a click, showing its actions.
    let opened = use_signal(|| None::<Id>);
    // Anchors for reordering: the row above, when it is in the same list.
    let anchors: Vec<Option<Id>> = {
        let (mut previous, mut last_list) = (None::<Id>, None::<(Option<Id>, Option<Date>)>);
        todos
            .iter()
            .map(|todo| {
                let list = (todo.parent_id, todo.date);
                let anchor = if last_list == Some(list) {
                    previous
                } else {
                    None
                };
                last_list = Some(list);
                previous = Some(todo.id);
                anchor
            })
            .collect()
    };
    // Dragging the bar moves the window; a click or a double-click still works.
    let drag = drag_handlers(desktop.clone());
    // Dragging the corner grip resizes the window, a step at a time.
    let mut resizing: Signal<Option<Resize>> = use_signal(|| None);
    let (on_title, on_chevron, on_add, for_focus, on_fold, on_menu_expand, for_resize) = (
        desktop.clone(),
        desktop.clone(),
        desktop.clone(),
        desktop.clone(),
        desktop.clone(),
        desktop.clone(),
        desktop.clone(),
    );
    let on_field_down = desktop.clone();

    rsx! {
        div {
            class: "card float key-root",
            class: if hover_opaque { "hover-opaque" } else { "" },
            // While the menu of a row is open the pointer is over the menu's
            // scrim, not the card; keep the card clear all the same. (Not for
            // the bar's menu: it has the opacity slider, and the card should
            // show what it sets.)
            class: if hover_opaque && menu.is_some() { "opaque" } else { "" },
            style: "--float-opacity:{opacity}",
            onkeydown: move |evt| {
                if evt.data().is_composing() {
                    return;
                }
                let ctrl = evt.data().modifiers().contains(Modifiers::CONTROL);
                match evt.data().key() {
                    // A menu on top goes first; only then the float itself.
                    Key::Escape if menu.is_some() || bar_menu.is_some() => app.close_menu(),
                    Key::Escape => windows::hide(&app, Kind::Float),
                    Key::Character(letter) if ctrl && (letter == "n" || letter == "N") => {
                        evt.prevent_default();
                        focus_add(&for_focus);
                    }
                    _ => {}
                }
            },
            div { class: "float-head",
                onmousedown: move |evt| drag.down.call(evt),
                onmousemove: move |evt| drag.r#move.call(evt),
                onmouseup: move |evt| drag.up.call(evt),
                // The bar's own menu; a folded bar opens up instead, there is
                // no room for a menu in it.
                oncontextmenu: move |evt| {
                    evt.prevent_default();
                    if collapsed {
                        set_collapsed(&app, &on_menu_expand, false);
                        return;
                    }
                    let point = evt.data().client_coordinates();
                    app.open_float_menu(point.x as i32, point.y as i32);
                },
                div {
                    class: "float-title",
                    title: if collapsed { "点击展开，拖动移动" } else { "拖动移动浮窗，双击打开主窗口，右键更多" },
                    onclick: move |_| {
                        if collapsed {
                            set_collapsed(&app, &on_title, false);
                        }
                    },
                    ondoubleclick: move |_| windows::summon_main(&app),
                    span { class: "float-day", "{heading}" }
                    if collapsed && open_count > 0 { span { class: "badge", "{open_count}" } }
                }
                if total > 0 {
                    div {
                        class: "ring mini",
                        style: "--p:{progress * 100.0:.0}%",
                        title: "已完成 {done} / {total}",
                    }
                }
                if total > 0 && !collapsed {
                    span { class: "float-count", "{done}/{total}" }
                }
                button {
                    class: "icon-btn small",
                    title: if collapsed { "展开" } else { "收起成一条" },
                    onmousedown: move |evt| evt.stop_propagation(),
                    onclick: move |_| set_collapsed(&app, &on_chevron, !collapsed),
                    span { class: if collapsed { "chevron up" } else { "chevron" }, Icon { name: "chevron" } }
                }
                if !collapsed {
                    button {
                        class: "icon-btn small",
                        title: "快速添加",
                        onmousedown: move |evt| evt.stop_propagation(),
                        onclick: move |_| focus_add(&on_add),
                        Icon { name: "plus" }
                    }
                } else {
                    button {
                        class: "icon-btn small",
                        title: "添加到今天",
                        onmousedown: move |evt| evt.stop_propagation(),
                        onclick: move |_| windows::show(&app, Kind::QuickAdd),
                        Icon { name: "plus" }
                    }
                }
                button {
                    class: "icon-btn small",
                    title: "打开主窗口",
                    onmousedown: move |evt| evt.stop_propagation(),
                    onclick: move |_| windows::summon_main(&app),
                    Icon { name: "open" }
                }
                button {
                    class: "icon-btn small",
                    title: "隐藏浮窗（可从托盘或菜单再打开）",
                    onmousedown: move |evt| evt.stop_propagation(),
                    onclick: move |_| windows::hide(&app, Kind::Float),
                    Icon { name: "close" }
                }
            }
            if !collapsed {
                div { class: "widget-body",
                    if todos.is_empty() {
                        div { class: "empty", style: "padding:22px 12px", "这里没有待办" }
                    }
                    for (index, todo) in todos.iter().enumerate() {
                        FloatRow {
                            key: "{todo.id}",
                            app,
                            todo: todo.clone(),
                            shown_day,
                            anchor: anchors[index],
                            renaming: renaming == Some(todo.id),
                            opened: *opened.read() == Some(todo.id),
                            set_opened: opened,
                        }
                    }
                }
                div { class: "float-foot",
                    input {
                        class: "float-add",
                        r#type: "text",
                        placeholder: "添加待办，回车保存",
                        initial_value: "",
                        onmousedown: move |_| windows::activate_input(&on_field_down),
                        oninput: move |evt| draft.set(evt.value()),
                        onkeydown: move |evt| {
                            evt.stop_propagation();
                            if evt.data().is_composing() {
                                return;
                            }
                            match evt.data().key() {
                                Key::Enter => {
                                    evt.prevent_default();
                                    add_line(&app, &mut draft, add_day);
                                }
                                Key::Escape => {
                                    evt.prevent_default();
                                    if draft.read().is_empty() {
                                        windows::hide(&app, Kind::Float);
                                    } else {
                                        draft.set(String::new());
                                        fields::set_text(fields::FLOAT_ADD, "");
                                    }
                                }
                                _ => {}
                            }
                        },
                    }
                    if let Some(left) = left {
                        button {
                            class: "tool running",
                            title: "专注中，点击停止",
                            onclick: move |_| app.stop_pomodoro(),
                            Icon { name: "stop" }
                            span { class: "mono", "{left / 60:02}:{left % 60:02}" }
                        }
                    }
                }
                // The corner to drag to make the card bigger or smaller.
                div {
                    class: "float-grip",
                    title: "拖动调整大小",
                    onpointerdown: move |evt| resize_down(resizing, &for_resize, &evt),
                    onpointermove: move |evt| resize_move(&app, resizing, &evt),
                    onpointerup: move |_| resizing.set(None),
                    onpointercancel: move |_| resizing.set(None),
                    onlostpointercapture: move |_| resizing.set(None),
                }
            }
        }
        if let Some(at) = menu.filter(|at| at.in_float) {
            TodoMenu { app, key: "{at.id}", at }
        }
        if let Some(at) = bar_menu {
            FloatMenu { app, key: "{at.0},{at.1}", at, on_fold: move |_| set_collapsed(&app, &on_fold, true) }
        }
    }
}

/// The menu of the title bar: what the card shows and how, right where it is.
#[component]
fn FloatMenu(app: App, at: (i32, i32), on_fold: Callback) -> Element {
    let (only_open, show_all, edge_hide, opacity, layer, embed) = {
        let settings = app.settings.read();
        let float = &settings.widgets.float;
        (
            float.only_open,
            float.show_all_open,
            float.edge_hide,
            float.opacity,
            float.layer,
            float.embed,
        )
    };

    rsx! {
        MenuFrame { x: at.0, y: at.1, width: MENU_WIDTH, height: MENU_HEIGHT, onclose: move |_| app.close_menu(),
            Item { icon: "chevron", label: "收起成一条", hint: "", onclick: move |_| { app.close_menu(); on_fold.call(()); } }
            Separator {}
            Toggle { on: only_open, label: "只显示未完成", hint: "", onclick: move |_| settings::change(&app, |settings| settings.widgets.float.only_open = !only_open) }
            Toggle { on: show_all, label: "显示全部未完成", hint: "", onclick: move |_| settings::change(&app, |settings| settings.widgets.float.show_all_open = !show_all) }
            Toggle { on: edge_hide, label: "贴边自动隐藏", hint: "", onclick: move |_| settings::change(&app, |settings| settings.widgets.float.edge_hide = !edge_hide) }
            div { class: "menu-slider",
                span { "透明度" }
                input {
                    r#type: "range", min: "20", max: "100", step: "5",
                    value: "{(opacity * 100.0) as u32}",
                    oninput: move |evt| settings::change(&app, |settings| settings.widgets.float.opacity = evt.value().parse::<f32>().unwrap_or(90.0) / 100.0),
                }
                span { class: "value", "{(opacity * 100.0) as u32}%" }
            }
            div { class: "menu-choice",
                span { "显示方式" }
                div { class: "seg",
                    for (choice, label) in [(Layer::Top, "置顶"), (Layer::Normal, "普通"), (Layer::Bottom, "置底")] {
                        button {
                            key: "{label}",
                            class: if !embed && layer == choice { "on" } else { "" },
                            onclick: move |_| settings::change(&app, |settings| {
                                settings.widgets.float.embed = false;
                                settings.widgets.float.layer = choice;
                            }),
                            "{label}"
                        }
                    }
                    button {
                        class: if embed { "on" } else { "" },
                        title: "嵌入桌面：排在所有窗口后面，Win+D 也不消失",
                        onclick: move |_| settings::change(&app, |settings| settings.widgets.float.embed = true),
                        "桌面"
                    }
                }
            }
            Item { icon: "settings", label: "更多设置…", hint: "", onclick: move |_| { app.close_menu(); windows::show(&app, Kind::Settings); } }
        }
    }
}

/// One todo on the card.
#[component]
fn FloatRow(
    app: App,
    todo: Todo,
    /// The day the card lists, to tell whether the todo is from another day.
    shown_day: Option<Date>,
    /// The row above in the same list, to drop the row after.
    #[props(default)]
    anchor: Option<Id>,
    renaming: bool,
    opened: bool,
    set_opened: Signal<Option<Id>>,
) -> Element {
    let desktop = use_window();
    let on_down = desktop.clone();
    let mut draft = use_signal(|| None::<String>);
    // 0 = not a drop target, 1 = drop before, 2 = drop after.
    let mut over = use_signal(|| 0u8);
    let id = todo.id;
    let today = app.today();
    let (original, on_blur) = (todo.title.clone(), todo.title.clone());
    let drop_class = match *over.read() {
        1 => "drop-before",
        2 => "drop-after",
        _ => "",
    };
    let from_other_day = shown_day.is_some_and(|day| todo.date != Some(day)) || todo.done;
    let (date_text, overdue) = match todo.date {
        Some(day) => day_label(day, today),
        None => ("收集箱".to_string(), false),
    };
    let remind_text = todo.remind_at.map(|time| time.format("%H:%M").to_string());
    let repeat_text = todo
        .repeat
        .map(|rule| rule.describe(todo.series.map_or(today, |series| series.start)));
    let locked = todo.is_repeating();

    rsx! {
        div {
            class: "float-row",
            class: if opened { "opened" } else { "" },
            class: "{drop_class}",
            draggable: if renaming { "false" } else { "true" },
            ondragstart: move |_| app.start_drag(DragPayload::Todo(id)),
            ondragend: move |_| app.end_drag(),
            ondragover: move |evt| {
                evt.prevent_default();
                over.set(if evt.data().element_coordinates().y < 18.0 { 1 } else { 2 });
            },
            ondragleave: move |_| over.set(0),
            ondrop: move |evt| {
                evt.prevent_default();
                over.set(0);
                if let Some(source) = app.dragged_todo().filter(|source| *source != id) {
                    let before = evt.data().element_coordinates().y < 18.0;
                    app.reorder_after(source, if before { anchor } else { Some(id) });
                }
                app.end_drag();
            },
            oncontextmenu: move |evt| {
                evt.prevent_default();
                app.close_menu();
                let point = evt.data().client_coordinates();
                app.open_menu(MenuAt { id, x: point.x as i32, y: point.y as i32, in_float: true });
            },

            if let Some(color) = todo.color {
                span { class: "bar", style: "background:{color.hex()}" }
            }
            Checkbox {
                checked: todo.done,
                ontoggle: Callback::new(move |_| app.toggle_done(id)),
            }
            if renaming {
                input {
                    class: "title-input",
                    initial_value: "{original}",
                    onmousedown: move |_| windows::activate_input(&on_down),
                    oninput: move |evt| draft.set(Some(evt.value())),
                    onkeydown: move |evt| {
                        evt.stop_propagation();
                        if evt.data().is_composing() {
                            return;
                        }
                        match evt.data().key() {
                            Key::Enter => {
                                evt.prevent_default();
                                commit(&app, id, draft, &original);
                                app.stop_rename();
                            }
                            Key::Escape => {
                                evt.prevent_default();
                                app.stop_rename();
                            }
                            _ => {}
                        }
                    },
                    onblur: move |_| {
                        commit(&app, id, draft, &on_blur);
                        app.stop_rename();
                    },
                    onmounted: move |_| fields::focus_text(".float .title-input", true),
                }
            } else {
                div {
                    class: "float-text",
                    onclick: move |_| {
                        set_opened.set(if opened { None } else { Some(id) });
                    },
                    ondoubleclick: move |_| open_in_main(&app, todo.date, id),
                    span { class: if todo.done { "title done" } else { "title" }, "{todo.title}" }
                    if !opened {
                        span { class: "float-meta",
                            if todo.pinned {
                                span { class: "badge pin", title: "已置顶", Icon { name: "pin" } }
                            }
                            if from_other_day {
                                span { class: if overdue { "badge late" } else { "badge" }, "{date_text}" }
                            }
                            if let Some(text) = remind_text.clone() {
                                span { class: "badge", Icon { name: "bell" }, "{text}" }
                            }
                            if let Some(text) = repeat_text.clone() {
                                span { class: "badge repeat", Icon { name: "repeat" }, "{text}" }
                            }
                        }
                    }
                }
                if !opened {
                    button {
                        class: "icon-btn small more",
                        title: "更多",
                        onclick: move |evt| {
                            let point = evt.data().client_coordinates();
                            app.open_menu(MenuAt {
                                id,
                                x: point.x as i32 - 208,
                                y: point.y as i32 + 14,
                                in_float: true,
                            });
                        },
                        Icon { name: "more" }
                    }
                }
            }
        }
        if opened {
            div { class: "float-actions",
                if !todo.description.is_empty() {
                    p { class: "float-note", "{todo.description}" }
                }
                div { class: "chips",
                    button {
                        class: "chip",
                        onclick: move |_| app.toggle_done(id),
                        if todo.done { "标记未完成" } else { "完成" }
                    }
                    MoveChip { app, id, label: "今天", date: Some(today), current: todo.date, locked }
                    MoveChip { app, id, label: "明天", date: Some(today + Days::days(1)), current: todo.date, locked }
                    if todo.date.is_some() {
                        MoveChip { app, id, label: "收集箱", date: None, current: todo.date, locked }
                    }
                    button {
                        class: "chip",
                        onclick: move |_| open_in_main(&app, todo.date, id),
                        "详情"
                    }
                    button {
                        class: "chip danger",
                        onclick: move |_| app.delete_with_confirm(vec![id]),
                        "删除"
                    }
                }
            }
        }
    }
}

/// A "move to this day" chip, dimmed when the todo is already there or
/// cannot be moved.
#[component]
fn MoveChip(
    app: App,
    id: Id,
    label: &'static str,
    date: Option<Date>,
    current: Option<Date>,
    locked: bool,
) -> Element {
    let here = current == date;
    rsx! {
        button {
            class: if here { "chip on" } else { "chip" },
            disabled: locked,
            title: if locked { "重复待办不能改期" } else { "" },
            onclick: move |_| {
                if !app.move_todo(id, date) {
                    app.notify("无法调整日期", "重复的待办不能改期，请先取消重复。".to_string(), false);
                }
            },
            "{label}"
        }
    }
}

fn commit(app: &App, id: Id, draft: Signal<Option<String>>, original: &str) {
    let typed = draft.with(|draft| {
        draft
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty() && *text != original)
            .map(str::to_string)
    });
    if let Some(text) = typed {
        app.update_todo(id, |t| t.title = text);
    }
}

/// Day label of a todo from another day.
fn day_label(day: Date, today: Date) -> (String, bool) {
    let label = if day == today {
        "今天".to_string()
    } else {
        format!(
            "{} {}",
            todo_core::text::month_day(day),
            todo_core::Weekday::of(day).zh()
        )
    };
    (label, day < today)
}

/// Show the todo's details in the main window, on its day.
fn open_in_main(app: &App, day: Option<Date>, id: Id) {
    app.close_menu();
    match day {
        Some(day) => app.select_day(day),
        None => app.set_view(ViewMode::Inbox),
    }
    windows::show_main(app);
    app.open_editor(id);
}

fn add_line(app: &App, draft: &mut Signal<String>, day: Option<Date>) {
    let title = draft.read().trim().to_string();
    if title.is_empty() {
        return;
    }
    app.add_todo(todo_core::store::TodoInput {
        title,
        date: day,
        ..todo_core::store::TodoInput::default()
    });
    draft.set(String::new());
    fields::set_text(fields::FLOAT_ADD, "");
}

/// Bring the float to the keyboard and put the cursor in its add field.
fn focus_add(desktop: &DesktopContext) {
    windows::activate_input(desktop);
    spawn(async move {
        let _ = dioxus::document::eval(FOCUS_ADD).await;
    });
}

/// Fold the float up to its title bar, or open it back to the size it had.
fn set_collapsed(app: &App, desktop: &DesktopContext, collapsed: bool) {
    let width = desktop.inner_size().width;
    // Read before the setting says it is folded: the height to open back to.
    let open_height = app.env().rect("float").map(|rect| rect.h);
    app.settings_edit(|settings| settings.widgets.float.collapsed = collapsed);
    // The smallest size follows: a folded bar is lower than an open card may be.
    windows::set_float_min_size(app, desktop);
    let height = match (collapsed, open_height) {
        (true, _) => ((HEAD + 2.0 * FRAME) * desktop.scale_factor()) as u32,
        (false, Some(height)) => height,
        (false, None) => desktop.inner_size().height,
    };
    desktop.set_inner_size(PhysicalSize::new(width, height));
    app.save_settings();
}

/// A drag of the corner grip that is under way: where on the screen the
/// pointer went down and how big the window was then (both logical pixels),
/// and whether the pointer has moved far enough for it to count as a drag.
#[derive(Clone, Copy, PartialEq)]
struct Resize {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    started: bool,
}

/// How far the pointer must move from the grip before the window follows, so
/// that a click on the grip changes nothing.
const RESIZE_SLACK: f64 = 4.0;

/// Keep the pointer on the grip, so that it still hears the moves that leave
/// the window.
const CAPTURE_GRIP: &str = "document.querySelector('.float-grip')?.setPointerCapture({id})";

/// The pointer went down on the corner grip.
///
/// The window is resized from the grip's own pointer events rather than by
/// the system's sizing loop (`drag_resize_window`): while the WebView holds
/// the mouse, that loop starts for a drag of the title bar but never for a
/// drag of the corner.
fn resize_down(mut resizing: Signal<Option<Resize>>, desktop: &DesktopContext, evt: &PointerEvent) {
    if evt.data().trigger_button() != Some(MouseButton::Primary) {
        return;
    }
    // Nothing is selected under the pointer while the window follows it.
    evt.prevent_default();
    let point = evt.data().screen_coordinates();
    let scale = desktop.scale_factor();
    let size = desktop.inner_size();
    resizing.set(Some(Resize {
        x: point.x,
        y: point.y,
        width: size.width as f64 / scale,
        height: size.height as f64 / scale,
        started: false,
    }));
    let id = evt.data().pointer_id();
    spawn(async move {
        let script = CAPTURE_GRIP.replace("{id}", &id.to_string());
        let _ = dioxus::document::eval(&script).await;
    });
}

/// The pointer moved while the grip holds it: the window takes the size it
/// had, grown by as much as the pointer moved.
fn resize_move(app: &App, mut resizing: Signal<Option<Resize>>, evt: &PointerEvent) {
    let start = *resizing.peek();
    let Some(mut start) = start else {
        return;
    };
    let point = evt.data().screen_coordinates();
    let (dx, dy) = (point.x - start.x, point.y - start.y);
    if !start.started {
        if dx.abs() + dy.abs() <= RESIZE_SLACK {
            return;
        }
        start.started = true;
        resizing.set(Some(start));
    }
    windows::set_float_size(app, start.width + dx, start.height + dy);
}

/// How close to a screen edge the window must be to slide out of the way.
const EDGE_DISTANCE: i32 = 12;
/// How many pixels of a hidden window stay visible.
const TAB: i32 = 6;

/// Slide the window out of view when it rests against a screen edge, and back
/// in when the pointer reaches the sliver that was left.
fn watch_for_edge(app: App, desktop: DesktopContext) {
    dioxus::prelude::dioxus_core::spawn_forever(async move {
        // Where the window was before it slid away.
        let mut parked: Option<platform::win32::Rect> = None;
        loop {
            tokio::time::sleep(Duration::from_millis(120)).await;
            if !desktop.is_visible() {
                parked = None;
                continue;
            }
            if !app.settings.peek().widgets.float.edge_hide {
                // The setting was turned off: put a hidden window back.
                if let Some(home) = parked.take() {
                    platform::win32::move_window(
                        hwnd(&desktop),
                        home.left,
                        home.top,
                        home.size().0,
                        home.size().1,
                    );
                }
                continue;
            }
            let handle = hwnd(&desktop);
            let (Some(rect), Some(area)) = (
                platform::win32::window_rect(handle),
                platform::win32::monitor(handle),
            ) else {
                continue;
            };
            match parked {
                // Hidden: come back when the pointer touches the sliver.
                Some(home) => {
                    let touching = platform::win32::cursor_pos().is_some_and(|(x, y)| {
                        x >= rect.left - TAB
                            && x <= rect.right + TAB
                            && y >= rect.top - TAB
                            && y <= rect.bottom + TAB
                    });
                    if touching {
                        platform::win32::move_window(
                            handle,
                            home.left,
                            home.top,
                            home.size().0,
                            home.size().1,
                        );
                        parked = None;
                    }
                }
                None => {
                    if platform::win32::left_button_down() {
                        continue;
                    }
                    let (width, height) = rect.size();
                    let edges = [
                        (rect.left - area.left, (area.left - (width - TAB), rect.top)),
                        (area.right - rect.right, (area.right - TAB, rect.top)),
                        (rect.top - area.top, (rect.left, area.top - (height - TAB))),
                        (area.bottom - rect.bottom, (rect.left, area.bottom - TAB)),
                    ];
                    if let Some((_, (x, y))) = edges
                        .into_iter()
                        .find(|(distance, _)| *distance <= EDGE_DISTANCE)
                    {
                        platform::win32::move_window(handle, x, y, width, height);
                        parked = Some(rect);
                    }
                }
            }
        }
    });
}
