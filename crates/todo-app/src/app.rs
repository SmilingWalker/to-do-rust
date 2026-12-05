//! The main window, and what only exists while it does: the tray, global
//! shortcuts and the clock.

use std::{str::FromStr, time::Duration};

use chrono::{Datelike, Local, Timelike};
use dioxus::desktop::tao::{
    event::{Event as WryEvent, WindowEvent},
    window::Theme,
};
use dioxus::desktop::trayicon::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    Icon as TrayIcon, MouseButton as TrayButton, MouseButtonState, TrayIconEvent,
};
use dioxus::desktop::{
    use_tray_icon_event_handler, use_tray_menu_event_handler, use_window, use_wry_event_handler,
    HotKeyState, WindowCloseBehaviour,
};
use dioxus::prelude::dioxus_core;
use dioxus::prelude::*;
use global_hotkey::hotkey::HotKey;

use todo_core::{query, settings::Settings, store::Store, Date, Id, Todo};

use crate::icon_shape;

use crate::{
    components::{
        countdowns::CountdownPanel,
        date_strip::{day_label, DateStrip},
        drag::drag_handlers,
        editor::TodoEditor,
        fields,
        quick_bar::QuickBar,
        todo_menu::TodoMenu,
        todo_row::TodoRow,
        Icon,
    },
    export_dialog::{export_to_file, month_range},
    state::{App, AppEnv, Listing, Panel, ViewMode},
    theme,
    windows::{self, Kind},
};

/// Product name shown in the title bar and native dialogs.
pub const APP_NAME: &str = "待办清单";

/// Root of the main window. It owns the shared state and lives for the whole
/// session: closing it only hides it.
pub fn root() -> Element {
    let store = use_context::<Store>();
    let settings = use_context::<Settings>();
    let desktop = use_window();
    let app = App::create(store, settings, AppEnv::new(crate::paths()));

    use_hook(|| {
        app.env().windows.borrow_mut().main = Some(desktop.clone());
        // Closing the window hides it to the tray; quitting goes through the tray or our own button.
        desktop.set_close_behavior(WindowCloseBehaviour::WindowHides);
        crate::platform::win32::hide_border(windows::hwnd(&desktop));
        app.startup_pass();
        app.backup_daily();
    });
    provide_context(app);
    // Widgets the user keeps on the desktop are there from the start.
    use_hook(|| {
        let widgets = app.settings.peek().widgets.clone();
        if widgets.float.enabled {
            windows::show(&app, windows::Kind::Float);
        }
        if widgets.clock.enabled {
            windows::show(&app, windows::Kind::Clock);
        }
    });

    // Now and then a newer release: look once per run, a little after start-up.
    use_hook(|| app.check_for_updates(false));

    // A new installation has no settings file yet: open the guide.
    use_hook(|| {
        if !app.env().paths.settings().exists() {
            windows::show(&app, windows::Kind::Wizard);
        }
    });

    windows::remember_position(app, "main");
    windows::use_key_forwarding();
    apply_settings(app, desktop.clone());
    tray(app);
    hotkeys(app, desktop.clone());
    start_clock(app);

    // Follow the system theme while the setting is "system".
    use_wry_event_handler(move |event: &WryEvent<_>, _target| {
        if let WryEvent::WindowEvent {
            event: WindowEvent::ThemeChanged(theme),
            ..
        } = event
        {
            let dark = app.settings.peek().theme.is_dark(*theme == Theme::Dark);
            app.runtime_edit(|runtime| runtime.dark = dark);
        }
    });

    let dark = app.runtime.read().dark;
    let confirm_open = app.ui.read().confirm.is_some();
    rsx! {
        style { {include_str!("../assets/style.css")} }
        style { {theme::vars(dark)} }
        MainWindow { app }
        if confirm_open { ConfirmDialog { app } }
    }
}

/// Carry settings that reach outside the UI into effect as soon as they change.
fn apply_settings(app: App, desktop: dioxus::desktop::DesktopContext) {
    use_effect(move || {
        let on_top = app.settings.read().main_always_on_top;
        desktop.set_always_on_top(on_top);
    });
    use_effect(move || {
        let launch = app.settings.read().launch_at_login;
        if let Err(error) = crate::platform::autostart::set(launch) {
            log::warn!("cannot change start at login: {error}");
        }
    });
}

/// The tray icon and its menu.
fn tray(app: App) {
    use_hook(|| {
        let item = |id: &'static str, text: &'static str| MenuItem::with_id(id, text, true, None);
        let menu = Menu::new();
        let show = item("show", "显示主窗口");
        let add = item("add", "快速添加待办");
        let float = item("float", "迷你浮窗");
        let overview = item("overview", "月总览");
        let notes = item("notes", "便签");
        let settings = item("settings", "设置");
        let quit = item("quit", "退出");
        if let Err(error) = menu.append_items(&[
            &show,
            &add,
            &float,
            &overview,
            &notes,
            &PredefinedMenuItem::separator(),
            &settings,
            &PredefinedMenuItem::separator(),
            &quit,
        ]) {
            log::warn!("cannot build the tray menu: {error}");
        }
        let (rgba, width, height) = icon_shape::icon_rgba(64);
        let icon = match TrayIcon::from_rgba(rgba, width, height) {
            Ok(icon) => Some(icon),
            Err(error) => {
                log::warn!("cannot build the tray icon: {error}");
                None
            }
        };
        dioxus::desktop::trayicon::init_tray_icon(menu, icon);
    });
    use_tray_menu_event_handler(move |event| match event.id().0.as_str() {
        "show" => windows::summon_main(&app),
        "add" => windows::show(&app, Kind::QuickAdd),
        "float" => windows::toggle(&app, Kind::Float),
        "overview" => windows::toggle(&app, Kind::Overview),
        "notes" => windows::toggle(&app, Kind::Notes),
        "settings" => windows::show(&app, Kind::Settings),
        "quit" => crate::quit(&app),
        _ => {}
    });
    use_tray_icon_event_handler(move |event| {
        if let TrayIconEvent::Click {
            button: TrayButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            windows::toggle_main(&app);
        }
    });
}

/// Global shortcuts, re-registered whenever the settings change.
fn hotkeys(app: App, desktop: dioxus::desktop::DesktopContext) {
    let keys = use_memo(move || app.settings.read().hotkeys.clone());
    let handles = use_hook(|| {
        std::rc::Rc::new(std::cell::RefCell::new(Vec::<
            dioxus::desktop::ShortcutHandle,
        >::new()))
    });
    let owned = handles.clone();
    use_drop(move || {
        owned
            .borrow_mut()
            .drain(..)
            .for_each(|handle| handle.remove())
    });
    use_effect(move || {
        let keys = keys.read().clone();
        for handle in handles.borrow_mut().drain(..) {
            handle.remove();
        }
        // A shortcut fires from the event loop, outside the runtime. Opening a
        // window starts a task, so the actions step into our runtime first.
        let runtime = dioxus_core::Runtime::current();
        let register = |text: &Option<String>, action: fn(App)| {
            let Some(text) = text else { return };
            let runtime = runtime.clone();
            // A shortcut may be invalid or already taken by another program; that is not fatal.
            match HotKey::from_str(text) {
                Ok(hotkey) => match desktop.create_shortcut(hotkey, move |state| {
                    if state == HotKeyState::Pressed {
                        let _guard = dioxus_core::RuntimeGuard::new(runtime.clone());
                        action(app);
                    }
                }) {
                    Ok(handle) => handles.borrow_mut().push(handle),
                    Err(error) => log::warn!("cannot register the shortcut {text}: {error:?}"),
                },
                Err(error) => log::warn!("invalid shortcut {text:?}: {error}"),
            }
        };
        register(&keys.quick_add, |app| windows::show(&app, Kind::QuickAdd));
        register(&keys.toggle_main, |app| windows::toggle_main(&app));
        register(&keys.toggle_float, |app| windows::toggle(&app, Kind::Float));
    });
}

/// Call `App::tick` once a minute, once a second while something is timing.
fn start_clock(app: App) {
    use_hook(move || {
        dioxus::prelude::dioxus_core::spawn_forever(async move {
            loop {
                let now = Local::now();
                app.tick(now);
                let timing = {
                    let runtime = app.runtime.read();
                    runtime.pomodoro.is_some() || !runtime.toasts.is_empty()
                };
                let seconds = if timing {
                    1
                } else {
                    60 - u64::from(now.second())
                };
                tokio::time::sleep(Duration::from_secs(seconds.max(1))).await;
            }
        });
    });
}

// ----- main window

/// One row of the list.
struct Entry {
    todo: Todo,
    children: Vec<Todo>,
    /// The todo right above it in the same list, if any.
    anchor: Option<Id>,
    /// Day label in the "all open" view, and whether that day is overdue.
    date_label: Option<(String, bool)>,
}

/// The rows as they are shown: a todo and, unless it is folded, its sub-todos.
/// The keyboard selection walks through them in this order.
fn push_rows(store: &Store, todo: &Todo, show_completed: bool, out: &mut Vec<Id>) {
    out.push(todo.id);
    if !todo.collapsed {
        for child in store.children(todo.id) {
            if show_completed || !child.done {
                push_rows(store, child, show_completed, out);
            }
        }
    }
}

#[component]
fn MainWindow(app: App) -> Element {
    let today = app.today();
    let (view, selected, panel, adding, dragging, cursor, menu) = {
        let ui = app.ui.read();
        (
            ui.view,
            ui.selected,
            ui.panel,
            ui.adding,
            ui.dragging.is_some(),
            ui.cursor,
            ui.menu,
        )
    };
    let show_completed = app.settings.read().show_completed;

    let mut entries: Vec<Entry> = Vec::new();
    match app.listing(today) {
        Listing::Day(items) | Listing::Inbox(items) => {
            let mut anchor = None;
            for item in items
                .into_iter()
                .filter(|item| show_completed || !item.todo.done)
            {
                let id = item.todo.id;
                entries.push(Entry {
                    todo: item.todo,
                    children: item
                        .children
                        .into_iter()
                        .filter(|child| show_completed || !child.done)
                        .collect(),
                    anchor,
                    date_label: None,
                });
                anchor = Some(id);
            }
        }
        Listing::Open(groups) => {
            let mut anchor = None;
            let mut current: Option<Date> = None;
            for (day, item) in groups
                .into_iter()
                .filter(|(_, item)| show_completed || !item.todo.done)
            {
                // Each day is its own list, so the first row of a day has nothing above it.
                if current != day {
                    anchor = None;
                    current = day;
                }
                let id = item.todo.id;
                entries.push(Entry {
                    todo: item.todo,
                    children: item
                        .children
                        .into_iter()
                        .filter(|child| show_completed || !child.done)
                        .collect(),
                    anchor,
                    date_label: Some(
                        day.map(|day| day_label(day, today))
                            .unwrap_or_else(|| ("收集箱".to_string(), false)),
                    ),
                });
                anchor = Some(id);
            }
        }
    }
    let order = app.with_store(|store| {
        let mut ids = Vec::new();
        for entry in &entries {
            push_rows(store, &entry.todo, show_completed, &mut ids);
        }
        ids
    });
    let total = order.len();
    let done_count = entries
        .iter()
        .map(|entry| {
            usize::from(entry.todo.done) + entry.children.iter().filter(|child| child.done).count()
        })
        .sum::<usize>();
    let count_text = if done_count > 0 {
        format!("共 {total} 项 · 已完成 {done_count}")
    } else {
        format!("共 {total} 项")
    };
    let empty_text = match view {
        ViewMode::Day => "这一天还没有待办\n在上面输入一行，回车就能添加",
        ViewMode::Inbox => "收集箱是空的\n没有日期的待办放在这里",
        ViewMode::AllOpen => "没有未完成的待办",
    };
    let show_back = view == ViewMode::Day && selected != today;
    // The ring shows how far a day has got: the one listed, or today in the
    // other views.
    let ring_day = if view == ViewMode::Day {
        selected
    } else {
        today
    };
    let (day_total, day_done) = app.with_store(|store| {
        let todos = store.todos_on(ring_day);
        let total = todos.len();
        (total, todos.iter().filter(|todo| todo.done).count())
    });
    // Nothing done yet on a day without todos: an empty ring.
    let percent = (day_done * 100).checked_div(day_total).unwrap_or(0);
    let ring_text = if day_total == 0 {
        "–".to_string()
    } else {
        format!("{percent}%")
    };
    let date_text = format!("{}月{}日", ring_day.month(), ring_day.day());
    let weekday = todo_core::Weekday::of(ring_day).zh();
    let distance = todo_core::text::distance(ring_day, today).label();
    // Another window asked for the quick-add field (tray, shortcut, the
    // float): the cursor goes there, unless something is open here. What was
    // handled last is kept behind a pointer: the hook hands out copies.
    let handled_focus = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(0u32)));
    use_effect(move || {
        // Read inside the effect, so that a new request runs it again.
        let asked = app.ui.read().quick_add_focus;
        if asked != handled_focus.get() {
            handled_focus.set(asked);
            if nothing_open(&app) {
                focus_quick_add();
            }
        }
    });

    rsx! {
        div {
            class: "app key-root",
            onkeydown: move |evt| window_keys(&app, &order, &evt),
            TitleBar { app }
            div { class: "day-head",
                div { class: "day-top",
                    div {
                        class: "ring",
                        style: "--p:{percent}%",
                        title: if day_total == 0 { "这一天还没有待办" } else { "这一天已完成 {day_done} / {day_total}" },
                        span { "{ring_text}" }
                    }
                    div { class: "day-text",
                        div { class: "day-line",
                            span { class: "day-date", "{date_text}" }
                            span { class: "day-weekday", "{weekday}" }
                            span { class: "day-tag", "{distance}" }
                            if show_back {
                                button { class: "link", onclick: move |_| app.select_day(today), "回到今天" }
                            }
                        }
                    }
                    div { class: "tools",
                        FocusButton { app }
                        CountdownChip { app }
                        button {
                            class: if panel == Some(Panel::Menu) { "icon-btn on" } else { "icon-btn" },
                            title: "菜单",
                            onclick: move |_| app.toggle_panel(Panel::Menu),
                            Icon { name: "more" }
                        }
                    }
                }
                div { class: "tabs",
                    for (mode, label) in [(ViewMode::Day, "当天"), (ViewMode::AllOpen, "全部未完成"), (ViewMode::Inbox, "收集箱")] {
                        button {
                            key: "{label}",
                            class: if view == mode { "tab on" } else { "tab" },
                            onclick: move |_| app.set_view(mode),
                            "{label}"
                        }
                    }
                    span { class: "count", "{count_text}" }
                }
                if view == ViewMode::Day {
                    DateStrip { app }
                }
            }
            QuickBar { app }
            div { class: "list-panel",
                div {
                    class: if dragging { "list dragging" } else { "list" },
                    if total == 0 && adding.is_none() {
                        div { class: "empty", "{empty_text}" }
                    }
                    for entry in entries {
                        {
                            let selected = cursor == Some(entry.todo.id);
                            rsx! {
                                TodoRow {
                                    key: "{entry.todo.id}",
                                    app,
                                    todo: entry.todo,
                                    sub_todos: entry.children,
                                    anchor: entry.anchor,
                                    date_label: entry.date_label,
                                    selected,
                                }
                            }
                        }
                    }
                }
                // Clicking the empty space below the rows drops the selection
                // and takes the keyboard out of a text field.
                div {
                    class: "list-blank",
                    onclick: move |_| {
                        app.ui_edit(|ui| ui.cursor = None);
                        fields::take_focus();
                    },
                }
            }
        }

        if let Some(at) = menu.filter(|at| !at.in_float) {
            TodoMenu { app, key: "{at.id}", at }
        }
        if let Some(Panel::Editor(id)) = panel {
            TodoEditor { app, id, key: "{id}" }
        }
        if panel == Some(Panel::Countdowns) { CountdownPanel { app } }
        if panel == Some(Panel::Menu) { MainMenu { app } }
        if panel == Some(Panel::Pomodoro) { PomodoroPanel { app } }
        if panel == Some(Panel::Import) { ImportDialog { app } }
    }
}

/// Whether nothing is open in the main window that would rather keep the
/// focus: a panel, a confirmation, a rename, an inline add.
fn nothing_open(app: &App) -> bool {
    // Peeking is enough: closing what is open must not count as a new request.
    let ui = app.ui.peek();
    ui.panel.is_none() && ui.confirm.is_none() && ui.renaming.is_none() && ui.adding.is_none()
}

/// Keys that work anywhere in the main window. Text fields keep their keys to
/// themselves, so these only arrive when nothing is being typed.
fn window_keys(app: &App, order: &[Id], evt: &Event<KeyboardData>) {
    if evt.data().is_composing() {
        return;
    }
    let ctrl = evt.data().modifiers().contains(Modifiers::CONTROL);
    if ctrl {
        if let Key::Character(letter) = evt.data().key() {
            match letter.as_str() {
                "n" | "N" => {
                    evt.prevent_default();
                    focus_quick_add();
                }
                "1" => app.set_view(ViewMode::Day),
                "2" => app.set_view(ViewMode::AllOpen),
                "3" => app.set_view(ViewMode::Inbox),
                _ => {}
            }
        }
        return;
    }
    let selected = app.cursor();
    match evt.data().key() {
        Key::Escape => {
            // Copied out first: the state is borrowed only for this line.
            let (confirm, menu, renaming, adding) = {
                let ui = app.ui.peek();
                (
                    ui.confirm.is_some(),
                    ui.menu.is_some(),
                    ui.renaming.is_some(),
                    ui.adding.is_some(),
                )
            };
            if confirm {
                app.confirm(false);
            } else if menu {
                app.close_menu();
            } else if renaming {
                app.stop_rename();
            } else if adding {
                app.ui_edit(|ui| ui.adding = None);
            } else {
                app.close_panel();
            }
        }
        Key::ArrowDown | Key::ArrowUp => {
            evt.prevent_default();
            app.close_menu();
            let step = i32::from(evt.data().key() == Key::ArrowDown) * 2 - 1;
            app.move_cursor(order, step);
        }
        Key::Character(space) if space == " " => {
            if let Some(id) = selected {
                evt.prevent_default();
                app.toggle_done(id);
            }
        }
        Key::Enter => {
            if let Some(id) = selected {
                evt.prevent_default();
                app.open_editor(id);
            }
        }
        Key::F2 => app.rename_selected(),
        Key::Delete | Key::Backspace => {
            if let Some(id) = selected {
                let title = app
                    .with_store(|store| store.get(id).map(|t| t.title.clone()))
                    .unwrap_or_default();
                app.ask_confirm(
                    format!("确定删除「{title}」吗？"),
                    crate::state::ConfirmAction::DeleteTodos(vec![id]),
                );
            }
        }
        Key::ContextMenu => {
            // Our own menu, not the browser's.
            evt.prevent_default();
            app.menu_selected(96, 240);
        }
        _ => {}
    }
}

fn focus_quick_add() {
    spawn(async move {
        fields::focus_text(fields::QUICK_ADD, false);
    });
}

/// Frameless title bar: drag, pin on top, minimize, close.
#[component]
fn TitleBar(app: App) -> Element {
    let desktop = use_window();
    let pinned = app.settings.read().main_always_on_top;
    let close_to_tray = app.settings.read().close_to_tray;
    let drag = drag_handlers(desktop.clone());
    let minimize = desktop.clone();
    rsx! {
        div { class: "titlebar",
            onmousedown: move |evt| drag.down.call(evt),
            onmousemove: move |evt| drag.r#move.call(evt),
            onmouseup: move |evt| drag.up.call(evt),
            span { class: "brand",
                span { class: "brand-mark", Icon { name: "check" } }
                span { class: "app-title", "{APP_NAME}" }
            }
            span { class: "titlebar-tools",
                button {
                    class: if pinned { "icon-btn win on" } else { "icon-btn win" },
                    title: "窗口置顶",
                    onmousedown: move |evt| evt.stop_propagation(),
                    onclick: move |_| {
                        app.settings_edit(|settings| settings.main_always_on_top = !pinned);
                        app.save_settings();
                    },
                    Icon { name: "pin" }
                }
                button {
                    class: "icon-btn win",
                    title: "最小化",
                    onmousedown: move |evt| evt.stop_propagation(),
                    onclick: move |_| minimize.set_minimized(true),
                    Icon { name: "minimize" }
                }
                button {
                    class: "icon-btn win close",
                    title: if close_to_tray { "关闭（隐藏到托盘）" } else { "关闭（退出）" },
                    onmousedown: move |evt| evt.stop_propagation(),
                    onclick: move |_| if close_to_tray { windows::hide_main(&app) } else { app.ask_to_quit() },
                    Icon { name: "close" }
                }
            }
        }
    }
}

/// Start a focus timer, or show the time left while one runs.
#[component]
fn FocusButton(app: App) -> Element {
    let now = app.runtime.read().now;
    let running = app.runtime.read().pomodoro.clone();
    let open = app.ui.read().panel == Some(Panel::Pomodoro);
    match running {
        Some(timer) => {
            let left = (timer.ends - now).num_seconds().max(0);
            rsx! {
                button {
                    class: "tool running",
                    title: "专注中，点击停止",
                    onclick: move |_| app.stop_pomodoro(),
                    Icon { name: "stop" }
                    span { class: "mono", "{left / 60:02}:{left % 60:02}" }
                }
            }
        }
        None => rsx! {
            button {
                class: if open { "tool focus on" } else { "tool focus" },
                title: "开始一个专注计时",
                onclick: move |_| app.toggle_panel(Panel::Pomodoro),
                Icon { name: "play" }
                span { class: "label", "专注" }
            }
        },
    }
}

/// Preset focus lengths in minutes.
const FOCUS_PRESETS: [u32; 8] = [5, 10, 15, 20, 25, 30, 40, 60];

#[component]
fn PomodoroPanel(app: App) -> Element {
    let minutes_now = app.settings.peek().pomodoro_minutes.to_string();
    let mut custom = use_signal(|| minutes_now.clone());
    rsx! {
        div { class: "scrim", onclick: move |_| app.close_panel() }
        div {
            class: "popover",
            style: "top:104px; right:90px; width:260px",
            onclick: move |evt| evt.stop_propagation(),
            onkeydown: move |evt| {
                evt.stop_propagation();
                if evt.data().key() == Key::Escape && !evt.data().is_composing() {
                    app.close_panel();
                }
            },
            div { class: "popover-title", "专注时长（分钟），到点提醒" }
            div { class: "preset-grid",
                for minutes in FOCUS_PRESETS {
                    button {
                        class: "btn",
                        onclick: move |_| app.start_pomodoro(minutes),
                        "{minutes}"
                    }
                }
                input {
                    r#type: "number", min: "1", max: "180",
                    initial_value: "{minutes_now}",
                    oninput: move |evt| custom.set(evt.value()),
                    onkeydown: move |evt| {
                        if evt.data().key() == Key::Enter && !evt.data().is_composing() {
                            start_custom(&app, custom);
                        }
                    },
                    title: "自定义分钟数",
                    class: "field-input",
                }
                button {
                    class: "btn primary",
                    onclick: move |_| start_custom(&app, custom),
                    "开始"
                }
            }
        }
    }
}

fn start_custom(app: &App, custom: Signal<String>) {
    let minutes = custom.read().parse().unwrap_or(25);
    app.settings_edit(|settings| settings.pomodoro_minutes = minutes.clamp(1, 180));
    app.save_settings();
    app.start_pomodoro(minutes);
}

/// Time left until the next countdown ("下班 18:00").
#[component]
fn CountdownChip(app: App) -> Element {
    let now = app.runtime.read().now;
    let next = app.with_store(|store| {
        query::next_countdown(&store.countdown_list(), now)
            .map(|(countdown, left)| (countdown.name.clone(), query::remaining_label(left)))
    });
    let open = app.ui.read().panel == Some(Panel::Countdowns);
    let empty = next.is_none();
    let (caption, value) = match next {
        Some((name, left)) => (format!("距离{name}"), left),
        None => ("倒计时".to_string(), "未设置".to_string()),
    };
    rsx! {
        button {
            class: if open { "tool countdown on" } else { "tool countdown" },
            class: if empty { "empty" } else { "" },
            title: "设置倒计时（如下班时间）",
            onclick: move |_| app.toggle_panel(Panel::Countdowns),
            Icon { name: "timer" }
            span { class: "sub", "{caption}" }
            span { class: "value mono", "{value}" }
        }
    }
}

/// The dropdown under the "⋯" button of the main window.
#[component]
fn MainMenu(app: App) -> Element {
    let sync_running = app.runtime.read().sync.running;
    rsx! {
        div { class: "scrim", onclick: move |_| app.close_panel() }
        div {
            class: "popover",
            style: "top:104px; right:31px; min-width:210px",
            onclick: move |evt| evt.stop_propagation(),
            MenuEntry { icon: "calendar", label: "月总览", hint: "", onclick: move |_| { app.close_panel(); windows::toggle(&app, Kind::Overview); } }
            MenuEntry { icon: "check", label: "周回顾", hint: "看这周完成了什么", onclick: move |_| { app.close_panel(); windows::show(&app, Kind::Review); } }
            MenuEntry { icon: "note", label: "便签", hint: "", onclick: move |_| { app.close_panel(); windows::toggle(&app, Kind::Notes); } }
            MenuEntry { icon: "float", label: "迷你浮窗", hint: "", onclick: move |_| { app.close_panel(); windows::toggle(&app, Kind::Float); } }
            MenuEntry { icon: "calendar", label: "桌面日历", hint: "", onclick: move |_| { app.close_panel(); windows::toggle(&app, Kind::Calendar); } }
            MenuEntry { icon: "clock", label: "天气时钟", hint: "", onclick: move |_| { app.close_panel(); app.toggle_clock(); } }
            div { class: "menu-sep" }
            MenuEntry { icon: "import", label: "从剪贴板导入", hint: "每行一条", onclick: move |_| { app.close_panel(); app.ui.write().panel = Some(Panel::Import); } }
            MenuEntry { icon: "export", label: "导出本月…", hint: "", onclick: move |_| {
                        app.close_panel();
                        let (from, until) = month_range_of(app);
                        export_to_file(app, from, until);
                    } }
            MenuEntry {
                icon: "sync",
                label: if sync_running { "正在同步…" } else { "WebDAV 同步" },
                hint: "",
                onclick: move |_| { app.close_panel(); app.request_sync(); },
            }
            div { class: "menu-sep" }
            MenuEntry { icon: "settings", label: "设置", hint: "", onclick: move |_| { app.close_panel(); windows::show(&app, Kind::Settings); } }
            MenuEntry { icon: "sync", label: "检查更新", hint: "", onclick: move |_| { app.close_panel(); app.check_for_updates(true); } }
            MenuEntry { icon: "more", label: "使用向导", hint: "", onclick: move |_| { app.close_panel(); windows::show(&app, Kind::Wizard); } }
            MenuEntry { icon: "more", label: "关于", hint: "", onclick: move |_| {
                app.close_panel();
                dioxus::prelude::dioxus_core::spawn_forever(about());
            } }
        }
    }
}

/// One line of a dropdown menu.
#[component]
fn MenuEntry(
    icon: &'static str,
    label: String,
    hint: &'static str,
    onclick: Callback<()>,
) -> Element {
    rsx! {
        button { class: "menu-item", onclick: move |_| onclick.call(()),
            span { style: "display:inline-flex;width:16px", Icon { name: icon } }
            "{label}"
            if !hint.is_empty() { span { class: "hint", "{hint}" } }
        }
    }
}

/// The month of the day the main window shows.
fn month_range_of(app: App) -> (Date, Date) {
    let selected = app.ui.peek().selected;
    month_range(selected.year(), selected.month())
}

/// Short description of the app in a native dialog.
async fn about() {
    rfd::AsyncMessageDialog::new()
        .set_title(APP_NAME)
        .set_description(format!("{APP_NAME} {}\n\n按天规划的桌面待办：浮窗、月总览、便签、番茄钟与 WebDAV 同步。数据保存在本地。", env!("CARGO_PKG_VERSION")))
        .set_buttons(rfd::MessageButtons::Ok)
        .show()
        .await;
}

/// "Are you sure?" for destructive actions.
#[component]
fn ConfirmDialog(app: App) -> Element {
    let Some(confirm) = app.ui.read().confirm.clone() else {
        return rsx! {};
    };
    let quit = matches!(confirm.action, crate::state::ConfirmAction::Quit);
    rsx! {
        div { class: "dialog-backdrop", onclick: move |_| app.confirm(false),
            div { class: "dialog", onclick: move |evt| evt.stop_propagation(),
                h3 { if quit { "退出" } else { "请确认" } }
                p { "{confirm.message}" }
                div { class: "actions",
                    button { class: "btn", onclick: move |_| app.confirm(false), "取消" }
                    button {
                        class: if quit { "btn primary" } else { "btn danger" },
                        onclick: move |_| app.confirm(true),
                        if quit { "退出" } else { "删除" }
                    }
                }
            }
        }
    }
}

/// Preview and edit pasted lines before they become todos.
#[component]
fn ImportDialog(app: App) -> Element {
    let target = {
        let ui = app.ui.read();
        match ui.view {
            ViewMode::Inbox => None,
            ViewMode::Day => Some(ui.selected),
            ViewMode::AllOpen => Some(app.today()),
        }
    };
    let mut text = use_signal(|| crate::platform::clipboard_text().unwrap_or_default());
    let pasted = text.peek().clone();
    let lines = todo_core::text::parse_todo_lines(&text.read());
    let where_to = match target {
        Some(day) => format!(
            "{}（{}）",
            todo_core::text::long_date(day),
            todo_core::Weekday::of(day).zh()
        ),
        None => "收集箱".to_string(),
    };
    let summary = format!(
        "每行一条待办，序号和符号会自动去掉。识别到 {} 条，将导入到{}。",
        lines.len(),
        where_to
    );
    rsx! {
        div { class: "dialog-backdrop", onclick: move |_| app.close_panel(),
            div {
                class: "dialog",
                style: "width:460px",
                onclick: move |evt| evt.stop_propagation(),
                onkeydown: move |evt| {
                    evt.stop_propagation();
                    if evt.data().key() == Key::Escape && !evt.data().is_composing() {
                        app.close_panel();
                    }
                },
                h3 { "从剪贴板导入" }
                p { style: "font-size:13px", "{summary}" }
                textarea {
                    style: "width:100%;height:220px;padding:8px 10px;border:1px solid var(--border);border-radius:8px;background:var(--panel-2);color:inherit;resize:vertical;outline:none",
                    initial_value: "{pasted}",
                    oninput: move |evt| text.set(evt.value()),
                }
                div { class: "actions",
                    button { class: "btn", onclick: move |_| app.close_panel(), "取消" }
                    button {
                        class: "btn primary",
                        disabled: lines.is_empty(),
                        onclick: move |_| {
                            let lines = todo_core::text::parse_todo_lines(&text.read());
                            app.import_lines(lines, target);
                            app.close_panel();
                        },
                        "导入"
                    }
                }
            }
        }
    }
}
