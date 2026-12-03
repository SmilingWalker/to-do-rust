//! A tiny "add to today" box opened by the global shortcut or from the float.

use dioxus::desktop::tao::event::{Event, WindowEvent};
use dioxus::desktop::use_wry_event_handler;
use dioxus::prelude::*;
use todo_core::store::TodoInput;

use crate::{
    state::App,
    windows::{self, Kind},
};

/// Select everything in the only input of this window.
const FOCUS_INPUT: &str =
    "const input = document.querySelector('input'); if (input) { input.focus(); input.select(); }";

#[component]
pub fn QuickAddWindow(app: App) -> Element {
    let mut text = use_signal(String::new);
    let day = app.today();
    let placeholder = format!(
        "添加到今天（{} {}）",
        todo_core::text::month_day(day),
        todo_core::Weekday::of(day).zh()
    );

    // Take the keyboard focus again each time the window is brought up.
    use_wry_event_handler(move |event: &Event<_>, _target| {
        if let Event::WindowEvent {
            event: WindowEvent::Focused(true),
            ..
        } = event
        {
            spawn(async move {
                let _ = dioxus::document::eval(FOCUS_INPUT).await;
            });
        }
    });

    rsx! {
        div {
            class: "card",
            style: "padding:12px 12px 10px",
            input {
                r#type: "text",
                class: "note-input",
                style: "margin:0;width:100%",
                placeholder: "{placeholder}",
                initial_value: "",
                oninput: move |evt| text.set(evt.value()),
                onkeydown: move |evt| {
                    if evt.data().is_composing() {
                        return;
                    }
                    match evt.data().key() {
                        Key::Enter => {
                            evt.prevent_default();
                            let title = text.read().trim().to_string();
                            if !title.is_empty() {
                                let to_inbox = evt.data().modifiers().contains(Modifiers::SHIFT);
                                app.add_todo(TodoInput {
                                    title,
                                    date: if to_inbox { None } else { Some(day) },
                                    ..TodoInput::default()
                                });
                            }
                            text.set(String::new());
                            crate::components::fields::set_text("input", "");
                            windows::hide(&app, Kind::QuickAdd);
                        }
                        Key::Escape => windows::hide(&app, Kind::QuickAdd),
                        _ => {}
                    }
                },
                onmounted: move |_| {
                    spawn(async move {
                        let _ = dioxus::document::eval(FOCUS_INPUT).await;
                    });
                },
            }
            div { style: "font-size:11px;color:var(--text-3);margin-top:6px", "回车添加到今天 · Shift+回车放进收集箱 · Esc 关闭" }
        }
    }
}
