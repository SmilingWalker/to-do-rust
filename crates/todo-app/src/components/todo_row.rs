//! One todo in a list: tick box, title, badges and hover actions.

use chrono::NaiveTime;
use dioxus::prelude::*;
use todo_core::{Id, Todo};

use crate::{
    components::{add_row::AddRow, Checkbox, Icon, Tags},
    state::{AddSlot, App, DragPayload},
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
) -> Element {
    let mut editing = use_signal(|| false);
    let mut draft = use_signal(String::new);
    // 0 = not a drop target, 1 = drop before, 2 = drop after.
    let mut over = use_signal(|| 0u8);
    let id = todo.id;
    let title = todo.title.clone();
    let parent_id = todo.parent_id;

    let is_editing = *editing.read();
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
            class: "{drop_class}",
            draggable: if is_editing { "false" } else { "true" },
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

            if is_editing {
                input {
                    class: "title-input",
                    value: "{draft.read().clone()}",
                    oninput: move |evt| draft.set(evt.value()),
                    onkeydown: move |evt| {
                        if evt.data().is_composing() {
                            return;
                        }
                        match evt.data().key() {
                            Key::Enter => {
                                evt.prevent_default();
                                commit_edit(app, id, draft, editing);
                                // Keep adding below the todo that was just being typed.
                                if app.ui.read().last_added == Some(id) {
                                    app.ui_edit(|ui| ui.adding = Some(AddSlot { parent: parent_id, after: Some(id) }));
                                }
                            }
                            Key::Escape => {
                                evt.stop_propagation();
                                editing.set(false);
                            }
                            _ => {}
                        }
                    },
                    onblur: move |_| commit_edit(app, id, draft, editing),
                    onmounted: move |evt| {
                        let input = evt.data();
                        spawn(async move {
                            let _ = input.set_focus(true).await;
                        });
                    },
                }
            } else {
                span {
                    class: if todo.done { "title done" } else { "title" },
                    title: "单击编辑标题，右键查看详情",
                    onclick: move |_| {
                        draft.set(title.clone());
                        editing.set(true);
                    },
                    oncontextmenu: move |evt| {
                        evt.prevent_default();
                        app.open_editor(id);
                    },
                    "{todo.title}"
                }
                span {
                    class: "meta",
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
                        title: "详情（颜色、提醒、重复）",
                        onclick: move |_| app.open_editor(id),
                        Icon { name: "more" }
                    }
                    button {
                        class: "icon-btn",
                        title: "添加子待办",
                        onclick: move |_| app.ui_edit(|ui| ui.adding = Some(AddSlot { parent: Some(id), after: None })),
                        Icon { name: "plus" }
                    }
                    button {
                        class: "icon-btn",
                        title: "删除",
                        onclick: move |_| app.delete_with_confirm(vec![id]),
                        Icon { name: "trash" }
                    }
                }
            }
        }

        if !todo.collapsed {
            for (sub, grandchildren, anchor) in sub_rows {
                TodoRow {
                    key: "{sub.id}",
                    app,
                    todo: sub,
                    sub_todos: grandchildren,
                    child: true,
                    anchor,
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

/// Store the edited title unless it is empty or unchanged, then close the input.
fn commit_edit(app: App, id: Id, draft: Signal<String>, mut editing: Signal<bool>) {
    let text = draft.read().trim().to_string();
    let unchanged = app.with_store(|store| store.get(id).is_some_and(|t| t.title == text));
    if !text.is_empty() && !unchanged {
        app.update_todo(id, |t| t.title = text.clone());
    }
    editing.set(false);
}

fn time_label(time: NaiveTime) -> String {
    time.format("%H:%M").to_string()
}
