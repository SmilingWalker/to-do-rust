//! One todo in a list: tick box, title, badges and a "more" button.
//!
//! A click selects the row (the keyboard then works on it), a double-click
//! renames it in place, a right-click opens its menu.

use chrono::NaiveTime;
use dioxus::prelude::*;
use todo_core::{Id, Todo};

use crate::{
    components::{add_row::AddRow, fields, Checkbox, Icon, Tags},
    state::{AddSlot, App, DragPayload, MenuAt},
};

#[component]
pub fn TodoRow(
    app: App,
    todo: Todo,
    sub_todos: Vec<Todo>,
    /// This row is a sub-todo.
    #[props(default)]
    child: bool,
    /// The todo shown right before this one in its list, if any.
    #[props(default)]
    anchor: Option<Id>,
    /// Day label in the "all open" view, and whether that day is overdue.
    #[props(default)]
    date_label: Option<(String, bool)>,
    /// The keyboard works on this row.
    #[props(default)]
    selected: bool,
) -> Element {
    // Typed so far, `None` until the user changes the title.
    let mut draft = use_signal(|| None::<String>);
    // 0 = not a drop target, 1 = drop before, 2 = drop after.
    let mut over = use_signal(|| 0u8);
    let id = todo.id;
    let (original, on_blur) = (todo.title.clone(), todo.title.clone());

    let renaming = {
        let ui = app.ui.read();
        ui.renaming == Some(id) && !ui.renaming_in_float
    };
    let drop_class = match *over.read() {
        1 => "drop-before",
        2 => "drop-after",
        _ => "",
    };
    let repeat_text = todo
        .repeat
        .map(|rule| rule.describe(todo.series.map_or(app.today(), |s| s.start)));
    let remind_text = todo.remind_at.map(time_label);
    let carried_text = todo
        .carried_from
        .map(|day| format!("延期自 {}", todo_core::text::month_day(day)));
    let adding = app.ui.read().adding;
    // "Add a sub-todo" on this row: the input goes below its existing sub-todos.
    let add_child_here = adding
        == Some(AddSlot {
            parent: Some(id),
            after: None,
        });
    let adding_after = adding.is_some_and(|slot| slot.after == Some(id) && !add_child_here);
    let child_anchor = sub_todos.last().map(|sub| sub.id);

    // Sub-todos with their own children, each paired with the todo before it.
    let mut previous = None;
    let sub_rows: Vec<(Todo, Vec<Todo>, Option<Id>)> = sub_todos
        .iter()
        .map(|sub| {
            let row = (
                sub.clone(),
                app.with_store(|store| store.children(sub.id).into_iter().cloned().collect()),
                previous,
            );
            previous = Some(sub.id);
            row
        })
        .collect();

    rsx! {
        div {
            class: if child { "row child" } else { "row" },
            class: if selected { "selected" } else { "" },
            class: "{drop_class}",
            draggable: if renaming { "false" } else { "true" },
            // The keyboard goes to the row: a click on a draggable element
            // does not take the focus away from a text field by itself.
            onclick: move |_| {
                app.select_todo(id);
                fields::take_focus();
            },
            oncontextmenu: move |evt| {
                evt.prevent_default();
                let point = evt.data().client_coordinates();
                app.open_menu(MenuAt { id, x: point.x as i32, y: point.y as i32, in_float: false });
            },
            ondragstart: move |_| app.start_drag(DragPayload::Todo(id)),
            ondragend: move |_| app.end_drag(),
            ondragover: move |evt| {
                evt.prevent_default();
                over.set(if evt.data().element_coordinates().y < 20.0 { 1 } else { 2 });
            },
            ondragleave: move |_| over.set(0),
            ondrop: move |evt| {
                evt.prevent_default();
                evt.stop_propagation();
                over.set(0);
                if let Some(source) = app.dragged_todo().filter(|source| *source != id) {
                    let before = evt.data().element_coordinates().y < 20.0;
                    app.reorder_after(source, if before { anchor } else { Some(id) });
                }
                app.end_drag();
            },

            if let Some(color) = todo.color {
                span { class: "bar", style: "background:{color.hex()}" }
            }
            button {
                class: if sub_todos.is_empty() { "toggle leaf" } else { "toggle" },
                title: if todo.collapsed { "展开子待办" } else { "收起子待办" },
                onclick: move |_| app.update_todo(id, |t| t.collapsed = !t.collapsed),
                if todo.collapsed { "▸" } else { "▾" }
            }
            Checkbox {
                checked: todo.done,
                ontoggle: Callback::new(move |_| app.toggle_done(id)),
            }

            if renaming {
                input {
                    class: "title-input",
                    // Starts with the current title; see `components::fields`.
                    initial_value: "{original}",
                    oninput: move |evt| draft.set(Some(evt.value())),
                    onkeydown: move |evt| {
                        // Keys typed here must not reach the list shortcuts;
                        // the Ctrl ones (new todo, switch view) still do.
                        if evt.data().modifiers().contains(Modifiers::CONTROL) {
                            return;
                        }
                        evt.stop_propagation();
                        if evt.data().is_composing() {
                            return;
                        }
                        match evt.data().key() {
                            Key::Enter => {
                                evt.prevent_default();
                                commit_edit(app, id, draft, &original);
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
                        commit_edit(app, id, draft, &on_blur);
                        app.stop_rename();
                    },
                    onmounted: move |_| fields::focus_text(fields::TITLE, true),
                }
            } else {
                span {
                    class: if todo.done { "title done" } else { "title" },
                    title: "单击选中，双击重命名，右键更多",
                    ondoubleclick: move |_| app.start_rename(id),
                    "{todo.title}"
                }
                span {
                    class: "meta",
                    if todo.pinned {
                        span { class: "badge pin", title: "已置顶", Icon { name: "pin" } }
                    }
                    if let Some((label, overdue)) = date_label.clone() {
                        span { class: if overdue { "badge late" } else { "badge" }, "{label}" }
                    }
                    if let Some(text) = remind_text.clone() {
                        span { class: "badge", Icon { name: "bell" }, "{text}" }
                    }
                    if let Some(text) = repeat_text.clone() {
                        span { class: "badge repeat", Icon { name: "repeat" }, "{text}" }
                    }
                    if let Some(text) = carried_text.clone() {
                        span { class: "badge warn", "{text}" }
                    }
                    Tags { tags: todo.tags.clone(), app }
                }
                span {
                    class: "actions",
                    button {
                        class: "icon-btn",
                        title: "更多",
                        onclick: move |evt| {
                            let point = evt.data().client_coordinates();
                            app.open_menu(MenuAt {
                                id,
                                x: point.x as i32 - 200,
                                y: point.y as i32 + 14,
                                in_float: false,
                            });
                        },
                        Icon { name: "more" }
                    }
                }
            }
        }

        if !todo.collapsed {
            for (sub, grandchildren, anchor) in sub_rows {
                {
                    let selected = app.ui.read().cursor == Some(sub.id);
                    rsx! {
                        TodoRow {
                            key: "{sub.id}",
                            app,
                            todo: sub,
                            sub_todos: grandchildren,
                            child: true,
                            anchor,
                            selected,
                        }
                    }
                }
            }
        }
        if add_child_here {
            AddRow { app, slot: AddSlot { parent: Some(id), after: child_anchor } }
        }
        if adding_after {
            AddRow { app, slot: adding.unwrap() }
        }
    }
}

/// Store the edited title unless it is empty or unchanged.
fn commit_edit(app: App, id: Id, draft: Signal<Option<String>>, original: &str) {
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

fn time_label(time: NaiveTime) -> String {
    time.format("%H:%M").to_string()
}
