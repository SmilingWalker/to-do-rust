//! Pieces of the pop-up menus: the frame that keeps a menu on screen and the
//! lines a menu is made of.

use dioxus::prelude::*;

use crate::components::Icon;

/// Room a line of a menu needs, so that a menu does not hang off the edge of
/// the window it opens in. Matches the stylesheet.
pub const ITEM: i32 = 30;
pub const SEPARATOR: i32 = 13;
pub const PADDING: i32 = 16;

/// A menu at a point of the page, pulled back in when it would hang off an
/// edge. `width` and `height` are the room it takes (its lines are laid out
/// inside a `width` wide box), so that it fits in a small window such as the
/// float; when even that is too small, it scrolls. A click anywhere else
/// closes it.
#[component]
pub fn MenuFrame(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    onclose: Callback,
    children: Element,
) -> Element {
    rsx! {
        div {
            class: "scrim",
            onclick: move |_| onclose.call(()),
            // A right click closes the menu. The menu key sends a contextmenu
            // event too, when it is let go, right after the menu opened: that
            // one has no button, and must not close it again.
            oncontextmenu: move |evt| {
                evt.prevent_default();
                if evt.data().trigger_button() == Some(dioxus::html::input_data::MouseButton::Secondary) {
                    onclose.call(());
                }
            },
            // After a click on a line the focus is on it, outside the window's
            // own key handling, so Esc has to be caught here.
            onkeydown: move |evt| {
                if evt.data().key() == Key::Escape && !evt.data().is_composing() {
                    evt.prevent_default();
                    onclose.call(());
                }
            },
            div {
                class: "popover menu",
                style: "width:{width}px; left:max(8px, min({x}px, 100vw - {width + 8}px)); top:max(8px, min({y}px, 100vh - {height + 8}px))",
                onclick: move |evt| evt.stop_propagation(),
                oncontextmenu: move |evt| evt.prevent_default(),
                {children}
            }
        }
    }
}

/// One line of a menu.
#[component]
pub fn Item(
    icon: &'static str,
    label: &'static str,
    hint: &'static str,
    #[props(default)] danger: bool,
    onclick: Callback,
) -> Element {
    rsx! {
        button {
            class: if danger { "menu-item danger" } else { "menu-item" },
            onclick: move |_| onclick.call(()),
            span { class: "mi-icon", Icon { name: icon } }
            span { class: "mi-label", "{label}" }
            if !hint.is_empty() { span { class: "hint", "{hint}" } }
        }
    }
}

/// A line that can be on or off; a tick shows when it is on.
#[component]
pub fn Toggle(
    #[props(default)] on: bool,
    label: &'static str,
    hint: &'static str,
    onclick: Callback,
) -> Element {
    rsx! {
        button {
            class: if on { "menu-item checked" } else { "menu-item" },
            onclick: move |_| onclick.call(()),
            span { class: "mi-icon", if on { Icon { name: "check" } } }
            span { class: "mi-label", "{label}" }
            if !hint.is_empty() { span { class: "hint", "{hint}" } }
        }
    }
}

/// The space between two groups of lines.
#[component]
pub fn Separator() -> Element {
    rsx! { div { class: "menu-sep" } }
}
