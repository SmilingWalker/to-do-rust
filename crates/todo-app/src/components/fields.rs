//! Text fields that Dioxus does not rewrite while they are being typed.
//!
//! A bound `value` attribute is written back into the page every time its
//! element is rendered again. A keystroke that lands before the render of the
//! previous one has arrived is then overwritten, so fast typing lost
//! characters. The fields that are typed into keep their text in the page
//! (`initial_value`, no `value`), mirror it into a signal that nothing reads
//! while rendering, and are filled or cleared through the page.

use dioxus::prelude::*;

/// A field's selector in the page.
pub const QUICK_ADD: &str = ".quick-add input";
pub const INLINE_ADD: &str = ".inline-add input";
pub const FLOAT_ADD: &str = ".float-add";
pub const NOTE: &str = ".note-input";
pub const TITLE: &str = ".title-input";

/// Replace the text of the field matching `selector`.
pub fn set_text(selector: &str, text: &str) {
    let script = format!(
        "const e = document.querySelector({selector}); if (e) e.value = {text};",
        selector = serde_json::to_string(selector).unwrap_or_default(),
        text = serde_json::to_string(text).unwrap_or_default(),
    );
    // The script has to live as long as the evaluation runs.
    let script: &'static str = script.leak();
    spawn(async move {
        let _ = dioxus::document::eval(script).await;
    });
}

/// Take the focus away from the field that has it, so that the window's own
/// keys work again. A row is draggable, and a click on a draggable element
/// does not move the focus away from a text field by itself.
pub fn take_focus() {
    const BLUR: &str =
        "document.activeElement instanceof HTMLElement && document.activeElement.blur()";
    spawn(async move {
        let _ = dioxus::document::eval(BLUR).await;
    });
}

/// Put the cursor in the field matching `selector`, with its text selected
/// when `select_all` is set.
pub fn focus_text(selector: &str, select_all: bool) {
    let script = format!(
        "const e = document.querySelector({selector}); if (e) {{ e.focus(); {select} }}",
        selector = serde_json::to_string(selector).unwrap_or_default(),
        select = if select_all { "e.select();" } else { "" },
    );
    let script: &'static str = script.leak();
    spawn(async move {
        let _ = dioxus::document::eval(script).await;
    });
}
