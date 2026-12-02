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
use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use global_hotkey::hotkey::HotKey;

use todo_core::{query, settings::Settings, store::Store, Date, Id, Todo};

use crate::icon_shape;

use crate::{
    components::{
        add_row::AddRow,
        countdowns::CountdownPanel,
        date_strip::{day_label, DateStrip},
        editor::TodoEditor,
        todo_row::TodoRow,
        Icon,
    },
    export_dialog::{export_to_file, month_range},
    state::{AddSlot, App, AppEnv, Listing, Panel, ViewMode},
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
        "show" => windows::show_main(&app),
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
        let register = |text: &Option<String>, action: fn(App)| {
            let Some(text) = text else { return };
            // A shortcut may be invalid or already taken by another program; that is not fatal.
            match HotKey::from_str(text) {
                Ok(hotkey) => match desktop.create_shortcut(hotkey, move |state| {
                    if state == HotKeyState::Pressed {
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

#[component]
fn MainWindow(app: App) -> Element {
    let today = app.today();
    let (view, selected, panel, adding, dragging) = {
        let ui = app.ui.read();
        (
            ui.view,
            ui.selected,
            ui.panel,
            ui.adding,
            ui.dragging.is_some(),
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
    let total = entries.len();
    let done_count = entries.iter().filter(|entry| entry.todo.done).count();
    let count_text = if done_count > 0 {
        format!("{total} 项，已完成 {done_count}")
    } else {
        format!("{total} 项")
    };
    let adding_at_end = adding
        == Some(AddSlot {
            parent: None,
            after: None,
        });
    let empty_text = match view {
        ViewMode::Day => "这一天还没有待办",
        ViewMode::Inbox => "收集箱是空的。没有日期的待办放在这里",
        ViewMode::AllOpen => "没有未完成的待办",
    };

    rsx! {
        div {
            class: "app key-root",
            onkeydown: move |evt| window_keys(&app, evt),
            TitleBar { app }
            div { class: "toolbar",
                FocusButton { app }
                CountdownChip { app }
                button {
                    class: if panel == Some(Panel::Menu) { "tool smiley on" } else { "tool smiley" },
                    title: "菜单",
                    onclick: move |_| app.toggle_panel(Panel::Menu),
                    "🙂"
                }
            }
            div { class: "viewbar",
                div { class: "seg",
                    for (mode, label) in [(ViewMode::Day, "当天"), (ViewMode::AllOpen, "全部未完成"), (ViewMode::Inbox, "收集箱")] {
                        button {
                            key: "{label}",
                            class: if view == mode { "on" } else { "" },
                            onclick: move |_| app.set_view(mode),
                            "{label}"
                        }
                    }
                }
                span { class: "spacer" }
                span { class: "count", "{count_text}" }
                if view == ViewMode::Day && selected != today {
                    button { class: "btn small", onclick: move |_| app.select_day(today), "回到今天" }
                }
            }
            if view == ViewMode::Day { DateStrip { app } }
            div { class: "list-panel",
                div {
                    class: if dragging { "list dragging" } else { "list" },
                    if total == 0 && !adding_at_end { div { class: "empty", "{empty_text}" } }
                    for entry in entries {
                        TodoRow {
                            key: "{entry.todo.id}",
                            app,
                            todo: entry.todo,
                            sub_todos: entry.children,
                            anchor: entry.anchor,
                            date_label: entry.date_label,
                        }
                    }
                    if adding_at_end { AddRow { app, slot: AddSlot { parent: None, after: None } } }
                }
                div { class: "add-bar",
                    button {
                        title: "添加待办 (Ctrl+N)",
                        onclick: move |_| app.ui_edit(|ui| ui.adding = Some(AddSlot { parent: None, after: None })),
                        "+"
                    }
                }
            }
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

/// Keys that work anywhere in the main window.
fn window_keys(app: &App, evt: Event<KeyboardData>) {
    if evt.data().is_composing() {
        return;
    }
    let ctrl = evt.data().modifiers().contains(Modifiers::CONTROL);
    match evt.data().key() {
        Key::Escape => {
            if app.ui.peek().confirm.is_some() {
                app.confirm(false);
            } else {
                app.close_panel();
            }
        }
        Key::Character(letter) if ctrl => match letter.as_str() {
            "n" | "N" => {
                evt.prevent_default();
                app.ui_edit(|ui| {
                    ui.adding = Some(AddSlot {
                        parent: None,
                        after: None,
                    })
                });
            }
            "1" => app.set_view(ViewMode::Day),
            "2" => app.set_view(ViewMode::AllOpen),
            "3" => app.set_view(ViewMode::Inbox),
            _ => {}
        },
        _ => {}
    }
}

/// Frameless title bar: drag, pin on top, minimize, close.
#[component]
fn TitleBar(app: App) -> Element {
    let desktop = use_window();
    let pinned = app.settings.read().main_always_on_top;
    let close_to_tray = app.settings.read().close_to_tray;
    let drag = desktop.clone();
    let minimize = desktop.clone();
    rsx! {
        div { class: "titlebar",
            onmousedown: move |evt| {
                if evt.data().trigger_button() == Some(MouseButton::Primary) {
                    drag.drag();
                }
            },
            span { class: "title", "{APP_NAME}" }
            button {
                class: if pinned { "icon-btn on" } else { "icon-btn" },
                title: "窗口置顶",
                onmousedown: move |evt| evt.stop_propagation(),
                onclick: move |_| {
                    app.settings_edit(|settings| settings.main_always_on_top = !pinned);
                    app.save_settings();
                },
                Icon { name: "pin" }
            }
            button {
                class: "icon-btn",
                title: "最小化",
                onmousedown: move |evt| evt.stop_propagation(),
                onclick: move |_| minimize.set_minimized(true),
                Icon { name: "minimize" }
            }
            button {
                class: "icon-btn",
                title: if close_to_tray { "关闭（隐藏到托盘）" } else { "关闭（退出）" },
                onmousedown: move |evt| evt.stop_propagation(),
                onclick: move |_| if close_to_tray { windows::hide_main(&app) } else { app.ask_to_quit() },
                Icon { name: "close" }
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
                    span { style: "font-variant-numeric:tabular-nums", "{left / 60:02}:{left % 60:02}" }
                }
            }
        }
        None => rsx! {
            button {
                class: if open { "tool on" } else { "tool" },
                onclick: move |_| app.toggle_panel(Panel::Pomodoro),
                "开始专注"
            }
        },
    }
}

/// Preset focus lengths in minutes.
const FOCUS_PRESETS: [u32; 8] = [5, 10, 15, 20, 25, 30, 40, 60];

#[component]
fn PomodoroPanel(app: App) -> Element {
    let mut custom = use_signal(|| app.settings.peek().pomodoro_minutes.to_string());
    rsx! {
        div { class: "scrim", onclick: move |_| app.close_panel() }
        div {
            class: "popover",
            style: "top:64px; left:16px; width:240px",
            onclick: move |evt| evt.stop_propagation(),
            div { style: "font-size:12px;color:var(--text-3);padding:2px 10px 6px", "专注时长（分钟），到点提醒" }
            div { style: "display:grid;grid-template-columns:1fr 1fr;gap:6px;padding:0 4px 4px",
                for minutes in FOCUS_PRESETS {
                    button {
                        class: "btn",
                        onclick: move |_| app.start_pomodoro(minutes),
                        "{minutes}"
                    }
                }
                input {
                    r#type: "number", min: "1", max: "180",
                    value: "{custom.read().clone()}",
                    oninput: move |evt| custom.set(evt.value()),
                    title: "自定义分钟数",
                    style: "height:30px;padding:0 10px;border:1px solid var(--border);border-radius:8px;background:var(--panel-2);outline:none",
                }
                button {
                    class: "btn primary",
                    onclick: move |_| {
                        let minutes = custom.read().parse().unwrap_or(25);
                        app.settings_edit(|settings| settings.pomodoro_minutes = minutes.clamp(1, 180));
                        app.save_settings();
                        app.start_pomodoro(minutes);
                    },
                    "开始"
                }
            }
        }
    }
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
    let (caption, value) = match next {
        Some((name, left)) => (format!("距离{name}还剩"), left),
        None => ("倒计时".to_string(), "未设置".to_string()),
    };
    rsx! {
        button {
            class: if open { "tool tool-stack countdown on" } else { "tool tool-stack countdown" },
            title: "设置倒计时（如下班时间）",
            onclick: move |_| app.toggle_panel(Panel::Countdowns),
            span { class: "sub", style: "overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:100%", "{caption}" }
            span { class: "sub", style: "color:var(--text);font-weight:600;font-size:14px", "{value}" }
        }
    }
}

/// The dropdown behind the smiley button.
#[component]
fn MainMenu(app: App) -> Element {
    let sync_running = app.runtime.read().sync.running;
    rsx! {
        div { class: "scrim", onclick: move |_| app.close_panel() }
        div {
            class: "popover",
            style: "top:64px; right:16px; min-width:210px",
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
            div { class: "dialog", style: "width:460px", onclick: move |evt| evt.stop_propagation(),
                h3 { "从剪贴板导入" }
                p { style: "font-size:13px", "{summary}" }
                textarea {
                    style: "width:100%;height:220px;padding:8px 10px;border:1px solid var(--border);border-radius:8px;background:var(--panel-2);color:inherit;resize:vertical;outline:none",
                    value: "{text.read().clone()}",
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
