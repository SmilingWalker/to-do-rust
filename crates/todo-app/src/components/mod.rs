//! Small building blocks shared by the windows.

pub mod add_row;
pub mod countdowns;
pub mod date_strip;
pub mod drag;
pub mod editor;
pub mod fields;
pub mod menu;
pub mod quick_bar;
pub mod todo_menu;
pub mod todo_row;

use dioxus::prelude::*;

const ICONS: &[(&str, &str)] = &[
    (
        "check",
        r#"<path d="M3 8.5l3.2 3.2L13 4.5" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "plus",
        r#"<path d="M8 3v10M3 8h10" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"#,
    ),
    (
        "close",
        r#"<path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#,
    ),
    (
        "minimize",
        r#"<path d="M3 8h10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#,
    ),
    (
        "pin",
        r#"<path d="M9.2 1.8l5 5-1.9.5-1.6 1.6.3 2.9-1.3 1.3-2.6-2.6-3.2 3.2-1.6-1.6 3.2-3.2L3.5 6.3l1.3-1.3 2.9.3 1.6-1.6z"/>"#,
    ),
    (
        "bell",
        r#"<path d="M8 2.2a3.8 3.8 0 0 0-3.8 3.8v2.8L3 10.8h10l-1.2-2V6A3.8 3.8 0 0 0 8 2.2zM6.6 12.3a1.5 1.5 0 0 0 2.8 0" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "repeat",
        r#"<path d="M3.2 6h8.6l-2-2M12.8 10H4.2l2 2" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "trash",
        r#"<path d="M3 4.6h10M6.4 4.6V3h3.2v1.6M4.6 4.6l.7 8.9h5.4l.7-8.9" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "more",
        r#"<circle cx="3.5" cy="8" r="1.4"/><circle cx="8" cy="8" r="1.4"/><circle cx="12.5" cy="8" r="1.4"/>"#,
    ),
    (
        "pencil",
        r#"<path d="M10.3 2.9l2.8 2.8-7.6 7.6-3.4.6.6-3.4zM9.2 4l2.8 2.8" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "chevron",
        r#"<path d="M4.5 6.5L8 10l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "back",
        r#"<path d="M11.5 4.5L8 8l3.5 3.5M6.5 4.5L3 8l3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    ("play", r#"<path d="M5 3.2v9.6l7.2-4.8z"/>"#),
    (
        "timer",
        r#"<circle cx="8" cy="8.6" r="5.2" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M8 5.6v3l2 1.3M6.4 1.4h3.2" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
    ),
    (
        "sun",
        r#"<circle cx="8" cy="8" r="3" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M8 1.5v1.6M8 12.9v1.6M1.5 8h1.6M12.9 8h1.6M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M12.6 3.4l-1.1 1.1M4.5 11.5l-1.1 1.1" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
    ),
    (
        "inbox",
        r#"<path d="M2.5 8.5h3l1 1.8h3l1-1.8h3M2.5 8.5l1.4-5h8.2l1.4 5v4.2h-11z" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/>"#,
    ),
    (
        "layers",
        r#"<path d="M8 2.2l6 3.2-6 3.2-6-3.2zM2.6 8.6L8 11.5l5.4-2.9M2.6 11.2L8 14.1l5.4-2.9" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/>"#,
    ),
    (
        "left",
        r#"<path d="M10 3.5L5.5 8 10 12.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "right",
        r#"<path d="M6 3.5L10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "stop",
        r#"<rect x="4" y="4" width="8" height="8" rx="1.6"/>"#,
    ),
    (
        "calendar",
        r#"<rect x="2.5" y="3.5" width="11" height="10" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M2.5 6.8h11M5.5 2v3M10.5 2v3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
    ),
    (
        "note",
        r#"<path d="M3 3h10v7l-3 3H3z M10 13v-3h3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/>"#,
    ),
    (
        "settings",
        r#"<circle cx="8" cy="8" r="2.3" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M8 1.8v2.1M8 12.1v2.1M1.8 8h2.1M12.1 8h2.1M3.6 3.6l1.5 1.5M10.9 10.9l1.5 1.5M12.4 3.6l-1.5 1.5M5.1 10.9l-1.5 1.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
    ),
    (
        "sync",
        r#"<path d="M5 12.2a3.2 3.2 0 0 1-.4-6.4A4.2 4.2 0 0 1 12.8 7 2.7 2.7 0 0 1 12.3 12.2z M8 6v4M6.3 8.4L8 10.1l1.7-1.7" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" stroke-linecap="round"/>"#,
    ),
    (
        "float",
        r#"<rect x="2" y="3" width="12" height="10" rx="2" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M2 6h12" stroke="currentColor" stroke-width="1.4"/>"#,
    ),
    (
        "import",
        r#"<path d="M8 2.5v7.5M5 7.3l3 3 3-3M3 12.8h10" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "export",
        r#"<path d="M8 10V2.5M5 5.2l3-3 3 3M3 12.8h10" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "copy",
        r#"<rect x="5.5" y="5.5" width="8" height="8" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M10.5 5.5v-2a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2" fill="none" stroke="currentColor" stroke-width="1.4"/>"#,
    ),
    (
        "clock",
        r#"<circle cx="8" cy="8" r="6.2" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M8 4.5V8l2.5 1.6" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
    ),
    (
        "open",
        r#"<path d="M7 3H3.5a1 1 0 0 0-1 1v8.5a1 1 0 0 0 1 1H12a1 1 0 0 0 1-1V9M9.5 2.5h4v4M13.2 2.8L7.5 8.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "refresh",
        r#"<path d="M13 8a5 5 0 1 1-1.5-3.6M13 2.5V6h-3.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "location",
        r#"<path d="M8 1.8a4.6 4.6 0 0 0-4.6 4.6c0 3.2 4.6 7.8 4.6 7.8s4.6-4.6 4.6-7.8A4.6 4.6 0 0 0 8 1.8z" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><circle cx="8" cy="6.4" r="1.6"/>"#,
    ),
];

/// A 16x16 icon drawn with `currentColor`.
#[component]
pub fn Icon(name: &'static str) -> Element {
    let drawing = ICONS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, d)| *d)
        .unwrap_or("");
    rsx! {
        svg {
            view_box: "0 0 16 16",
            fill: "currentColor",
            "xmlns": "http://www.w3.org/2000/svg",
            dangerous_inner_html: drawing,
        }
    }
}

/// The tick box of a todo.
#[component]
pub fn Checkbox(checked: bool, ontoggle: Callback<()>) -> Element {
    rsx! {
        button {
            class: if checked { "check done" } else { "check" },
            title: if checked { "标记为未完成" } else { "标记为完成" },
            onclick: move |_| ontoggle.call(()),
            Icon { name: "check" }
        }
    }
}

/// A toggle switch.
#[component]
pub fn Switch(on: bool, onchange: Callback<bool>) -> Element {
    rsx! {
        button {
            class: if on { "switch on" } else { "switch" },
            role: "switch",
            "aria-checked": "{on}",
            onclick: move |_| onchange.call(!on),
        }
    }
}

/// Colored tag labels.
#[component]
pub fn Tags(tags: Vec<String>, app: crate::state::App) -> Element {
    let colors: Vec<(String, todo_core::Color)> = app.with_store(|store| {
        tags.iter()
            .map(|name| {
                let color = store
                    .tag(name)
                    .map(|t| t.color)
                    .unwrap_or_else(|| todo_core::Color::for_tag(name));
                (name.clone(), color)
            })
            .collect()
    });
    rsx! {
        for (name, color) in colors {
            span { class: "tag", style: "background:{color.hex()}", "{name}" }
        }
    }
}
