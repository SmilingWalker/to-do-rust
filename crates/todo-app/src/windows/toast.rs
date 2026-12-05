//! Reminder popups stacked in the bottom-right corner of the screen.

use dioxus::desktop::use_window;
use dioxus::prelude::*;

use crate::{components::Icon, state::App, windows};

#[component]
pub fn ToastWindow(app: App) -> Element {
    let desktop = use_window();
    let toasts = app.runtime.read().toasts.clone();

    // Resize to fit, and go away when the last toast is dismissed or times out.
    use_effect(move || {
        let count = app.runtime.read().toasts.len();
        if count == 0 {
            windows::hide(&app, windows::Kind::Toast);
        } else {
            windows::place_toast(&app, &desktop);
        }
    });

    rsx! {
        div { class: "toasts",
            for toast in toasts {
                div {
                    class: "toast",
                    key: "{toast.id}",
                    onclick: move |_| {
                        windows::show_main(&app);
                        app.dismiss_toast(toast.id);
                    },
                    div { class: "body",
                        div { class: "title", "{toast.title}" }
                        div { class: "text", "{toast.body}" }
                    }
                    button {
                        class: "icon-btn",
                        title: "关闭",
                        onclick: move |evt| {
                            evt.stop_propagation();
                            app.dismiss_toast(toast.id);
                        },
                        Icon { name: "close" }
                    }
                }
            }
        }
    }
}
