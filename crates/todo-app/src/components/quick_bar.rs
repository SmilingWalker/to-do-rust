//! The quick-add field at the top of the main window's list. It is always
//! there, and what was typed stays in the field until it is added, so that
//! switching days or views, or clicking around, never loses it.

use dioxus::prelude::*;

use crate::{
    components::{fields, Icon},
    state::{App, ViewMode},
};

/// Leave the field.
const BLUR: &str = "document.activeElement instanceof HTMLElement && document.activeElement.blur()";

#[component]
pub fn QuickBar(app: App) -> Element {
    // Mirrors what was typed, for when it is added. The page owns the text
    // itself (see `components::fields`).
    let mut text = use_signal(String::new);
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
                            app.quick_add(&text.read(), day, as_child);
                            text.set(String::new());
                            fields::set_text(fields::QUICK_ADD, "");
                        }
                        Key::Escape => {
                            evt.prevent_default();
                            if text.read().is_empty() {
                                spawn(async move {
                                    let _ = dioxus::document::eval(BLUR).await;
                                });
                            } else {
                                text.set(String::new());
                                fields::set_text(fields::QUICK_ADD, "");
                            }
                        }
                        _ => {}
                    }
                },
            }
            span { class: "hint", "回车添加 · Shift+回车加为子待办" }
        }
    }
}
