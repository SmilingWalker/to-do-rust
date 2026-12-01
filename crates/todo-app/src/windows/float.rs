//! The mini floating list: a few todos always at hand.

use std::time::Duration;

use dioxus::desktop::use_window;
use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use todo_core::Todo;

use crate::{
    components::{Checkbox, Icon},
    platform,
    state::App,
    windows::{self, hwnd, remember_position},
};

#[component]
pub fn FloatWindow(app: App) -> Element {
    let desktop = use_window();
    let for_hook = desktop.clone();
    let drag = desktop.clone();
    remember_position(app, "float");

    // Follow the stacking setting (top, normal, or pinned to the desktop).
    let settings = app.settings;
    use_effect(move || {
        let layer = settings.read().widgets.float.layer;
        platform::win32::set_layer(hwnd(&desktop), layer);
    });
    use_hook(move || watch_for_edge(app, for_hook));

    let (opacity, only_open, show_all, tag) = {
        let float = &app.settings.read().widgets.float;
        (
            float.opacity,
            float.only_open,
            float.show_all_open,
            float.tag.clone(),
        )
    };
    let selected = app.ui.read().selected;
    let today = app.today();
    let todos: Vec<Todo> = app.with_store(|store| {
        let mut list: Vec<Todo> = if show_all {
            store
                .all_open(today)
                .into_iter()
                .flat_map(|group| std::iter::once(group.group.todo).chain(group.group.children))
                .cloned()
                .collect()
        } else {
            store.todos_on(selected).into_iter().cloned().collect()
        };
        if only_open {
            list.retain(|todo| !todo.done);
        }
        if let Some(tag) = &tag {
            list.retain(|todo| todo.tags.contains(tag));
        }
        list
    });
    let heading = if show_all {
        format!("全部未完成 · {}", todos.len())
    } else {
        format!(
            "{} {}",
            todo_core::text::month_day(selected),
            todo_core::Weekday::of(selected).zh()
        )
    };
    let open_count = todos.iter().filter(|todo| !todo.done).count();

    rsx! {
        div { class: "card", style: "opacity:{opacity}",
            div { class: "widget-head",
                span {
                    class: "title",
                    title: "拖动移动浮窗，双击打开主窗口",
                    onmousedown: move |evt| {
                        if evt.data().trigger_button() == Some(MouseButton::Primary) {
                            drag.drag();
                        }
                    },
                    ondoubleclick: move |_| windows::show_main(&app),
                    "{heading}"
                }
                if open_count > 0 { span { class: "badge", "{open_count}" } }
                button {
                    class: "icon-btn",
                    title: "快速添加到今天",
                    onclick: move |_| windows::show(&app, windows::Kind::QuickAdd),
                    Icon { name: "plus" }
                }
                button {
                    class: "icon-btn",
                    title: "打开主窗口",
                    onclick: move |_| windows::show_main(&app),
                    Icon { name: "open" }
                }
                button {
                    class: "icon-btn",
                    title: "隐藏浮窗",
                    onclick: move |_| windows::hide(&app, windows::Kind::Float),
                    Icon { name: "close" }
                }
            }
            div { class: "widget-body",
                if todos.is_empty() {
                    div { class: "empty", style: "padding:28px 12px", "这里没有待办" }
                }
                for todo in todos {
                    {
                        let id = todo.id;
                        rsx! {
                            div {
                                class: "float-row",
                                key: "{id}",
                                title: "双击在主窗口中查看详情",
                                ondoubleclick: move |_| {
                                    app.select_day(selected);
                                    windows::show_main(&app);
                                    app.open_editor(id);
                                },
                                if let Some(color) = todo.color {
                                    span { class: "bar", style: "background:{color.hex()}" }
                                }
                                Checkbox { checked: todo.done, ontoggle: Callback::new(move |_| app.toggle_done(id)) }
                                span { class: if todo.done { "title done" } else { "title" }, "{todo.title}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// How close to a screen edge the window must be to slide out of the way.
const EDGE_DISTANCE: i32 = 12;
/// How many pixels of a hidden window stay visible.
const TAB: i32 = 6;

/// Slide the window out of view when it rests against a screen edge, and back
/// in when the pointer reaches the sliver that was left.
fn watch_for_edge(app: App, desktop: dioxus::desktop::DesktopContext) {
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
