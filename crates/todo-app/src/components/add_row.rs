//! The inline "add a todo" input.

use std::{cell::RefCell, rc::Rc};

use dioxus::prelude::*;
use todo_core::{store::TodoInput, Date, Id};

use crate::{
    components::fields::{self, INLINE_ADD},
    state::{AddSlot, App, ViewMode},
};

/// Todos created by this input, each with the anchor that preceded it, so
/// Backspace on an empty input can take the last one back for re-typing.
type History = Rc<RefCell<Vec<(Id, Option<Id>)>>>;

#[component]
pub fn AddRow(app: App, slot: AddSlot) -> Element {
    let mut text = use_signal(String::new);
    // Moves forward as todos are added, so each new one goes below the last.
    let after = use_signal(|| slot.after);
    let history: History = use_hook(|| Rc::new(RefCell::new(Vec::new())));

    let is_child = slot.parent.is_some();
    let day = {
        let ui = app.ui.read();
        match ui.view {
            ViewMode::Day => Some(ui.selected),
            ViewMode::Inbox => None,
            ViewMode::AllOpen => Some(app.today()),
        }
    };
    let hint = if is_child {
        "添加子待办，回车继续，Esc 结束"
    } else {
        "添加待办，回车继续，Esc 结束"
    };
    let (key_history, blur_history) = (history.clone(), history.clone());

    rsx! {
        div {
            class: if is_child { "inline-add child" } else { "inline-add" },
            ondragover: move |evt| evt.prevent_default(),
            ondrop: move |evt| evt.prevent_default(),
            span { class: "check", style: "visibility:hidden" }
            input {
                // Not bound to the signal: see `components::fields`.
                initial_value: "",
                placeholder: hint,
                oninput: move |evt| text.set(evt.value()),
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
                    let next_as_child = evt.data().modifiers().contains(Modifiers::SHIFT);
                    match evt.data().key() {
                        Key::Enter => {
                            evt.prevent_default();
                            submit(app, text, after, key_history.clone(), slot, day, next_as_child);
                        }
                        Key::Tab => {
                            evt.prevent_default();
                            submit(app, text, after, key_history.clone(), slot, day, true);
                        }
                        Key::Escape => {
                            evt.stop_propagation();
                            app.ui_edit(|ui| ui.adding = None);
                        }
                        Key::Backspace if text.read().is_empty() => {
                            evt.prevent_default();
                            take_back(app, text, after, key_history.clone());
                        }
                        _ => {}
                    }
                },
                onblur: move |_| {
                    submit(app, text, after, blur_history.clone(), slot, day, false);
                    app.ui_edit(|ui| ui.adding = None);
                },
                onmounted: move |evt| {
                    let input = evt.data();
                    spawn(async move {
                        let _ = input.set_focus(true).await;
                    });
                },
            }
            span { class: "hint", "Enter 下一条 · Shift+Enter 子待办" }
        }
    }
}

/// Add what was typed below the last todo added here and clear the input.
/// With `as_child`, further todos become sub-todos of the one just added.
#[allow(clippy::too_many_arguments)]
fn submit(
    app: App,
    mut text: Signal<String>,
    mut after: Signal<Option<Id>>,
    history: History,
    slot: AddSlot,
    day: Option<Date>,
    as_child: bool,
) {
    let title = text.read().trim().to_string();
    if title.is_empty() {
        return;
    }
    let id = app.add_todo(TodoInput {
        title,
        date: day,
        parent_id: slot.parent,
        after: *after.read(),
        ..TodoInput::default()
    });
    history.borrow_mut().push((id, *after.peek()));
    after.set(Some(id));
    text.set(String::new());
    fields::set_text(INLINE_ADD, "");
    app.ui_edit(|ui| ui.last_added = Some(id));
    // Shift+Enter (or Tab) on a top-level todo starts adding its sub-todos.
    if as_child && slot.parent.is_none() {
        app.ui_edit(|ui| {
            ui.adding = Some(AddSlot {
                parent: Some(id),
                after: None,
            })
        });
    }
}

/// Take the todo typed last back into the input.
fn take_back(app: App, mut text: Signal<String>, mut after: Signal<Option<Id>>, history: History) {
    let Some((last, anchor)) = history.borrow_mut().pop() else {
        return;
    };
    let (has_children, title) = app.with_store(|store| {
        (
            !store.children(last).is_empty(),
            store
                .get(last)
                .filter(|t| t.is_alive())
                .map(|t| t.title.clone()),
        )
    });
    match title {
        // A todo that grew sub-todos is left alone.
        Some(title) if !has_children => {
            app.delete_todos(&[last]);
            fields::set_text(INLINE_ADD, &title);
            text.set(title);
            after.set(anchor);
            let previous = history.borrow().last().map(|(id, _)| *id);
            app.ui_edit(|ui| ui.last_added = previous);
        }
        _ => history.borrow_mut().push((last, anchor)),
    }
}
