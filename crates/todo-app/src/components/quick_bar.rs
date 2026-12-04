//! The quick-add field at the top of the main window's list. It is always
//! there, and what was typed stays in the field until it is added, so that
//! switching days or views, or clicking around, never loses it.
//!
//! Backspace on the empty field takes the todo added last back into it.

use std::{cell::RefCell, rc::Rc};

use dioxus::prelude::*;
use todo_core::{Date, Id};

use crate::{
    components::{fields, Icon},
    state::{App, ViewMode},
};

/// The top-level todos added from the field, oldest first, each with the day
/// it went to, so Backspace on the empty field can take the last one back.
type History = Rc<RefCell<Vec<(Id, Option<Date>)>>>;

#[component]
pub fn QuickBar(app: App) -> Element {
    // Mirrors what was typed, for when it is added. The page owns the text
    // itself (see `components::fields`).
    let mut text = use_signal(String::new);
    let history: History = use_hook(|| Rc::new(RefCell::new(Vec::new())));
    let (view, selected) = {
        let ui = app.ui.read();
        (ui.view, ui.selected)
    };
    let today = app.today();
    let (day, placeholder) = match view {
        ViewMode::Day if selected == today => (
            Some(today),
            format!("添加待办到今天（{}）", todo_core::Weekday::of(today).zh()),
        ),
        ViewMode::Day => (
            Some(selected),
            format!(
                "添加待办到 {} {}",
                todo_core::text::month_day(selected),
                todo_core::Weekday::of(selected).zh()
            ),
        ),
        ViewMode::Inbox => (None, "添加待办到收集箱".to_string()),
        ViewMode::AllOpen => (Some(today), "添加待办到今天".to_string()),
    };

    rsx! {
        div {
            class: "quick-add",
            // A click anywhere on the field puts the cursor in it.
            onmousedown: move |_| {
                spawn(async move {
                    fields::focus_text(fields::QUICK_ADD, false);
                });
            },
            span { class: "glyph", Icon { name: "plus" } }
            input {
                r#type: "text",
                initial_value: "",
                placeholder: "{placeholder}",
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
                    let as_child = evt.data().modifiers().contains(Modifiers::SHIFT);
                    match evt.data().key() {
                        Key::Enter => {
                            evt.prevent_default();
                            if let Some(id) = app.quick_add(&text.read(), day, as_child) {
                                remember(&history, &app, id, day);
                            }
                            text.set(String::new());
                            fields::set_text(fields::QUICK_ADD, "");
                        }
                        Key::Backspace if text.read().is_empty() => {
                            evt.prevent_default();
                            take_back(&app, text, history.clone(), day);
                        }
                        Key::Escape => {
                            evt.prevent_default();
                            if text.read().is_empty() {
                                fields::take_focus();
                            } else {
                                text.set(String::new());
                                fields::set_text(fields::QUICK_ADD, "");
                            }
                        }
                        _ => {}
                    }
                },
            }
            span { class: "hint", "回车添加 · Shift+回车加为子待办 · 退格撤回上一条" }
        }
    }
}

/// Note a todo the field added, if it went in as a top-level one.
fn remember(history: &History, app: &App, id: Id, day: Option<Date>) {
    let top_level =
        app.with_store(|store| store.get(id).is_some_and(|todo| todo.parent_id.is_none()));
    if !top_level {
        return;
    }
    let mut history = history.borrow_mut();
    // A long session must not keep them all.
    if history.len() == 64 {
        history.remove(0);
    }
    history.push((id, day));
}

/// Put the todo the field added last on `day` back into it: the todo is
/// deleted and its title is in the field again, ready to be changed.
fn take_back(app: &App, mut text: Signal<String>, history: History, day: Option<Date>) {
    let title = {
        let mut history = history.borrow_mut();
        let Some((index, id, title)) = app.last_quick_add(&history, day) else {
            return;
        };
        history.remove(index);
        app.take_back(id);
        // Sub-todos typed from now on go under the one added before it.
        let previous = history.last().map(|(id, _)| *id);
        app.ui_edit(|ui| ui.last_added = previous);
        title
    };
    fields::set_text(fields::QUICK_ADD, &title);
    text.set(title);
}
