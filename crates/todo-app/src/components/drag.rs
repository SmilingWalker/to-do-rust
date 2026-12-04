//! Moving a frameless window by dragging a part of its page.
//!
//! Starting the system drag on the mouse-down swallows the click that
//! follows, so a title that should also react to clicks and double-clicks
//! needs the drag to begin only once the pointer has really moved. The same
//! goes for resizing from a grip, which also uses a system loop: a quick
//! click on it must not start one that then waits for a release that already
//! happened.

use std::{cell::Cell, rc::Rc};

use dioxus::desktop::DesktopContext;
use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;

/// How far the pointer must move (CSS pixels) before it counts as a drag.
const SLACK: f64 = 4.0;

/// Hand these to the element's `onmousedown`, `onmousemove` and `onmouseup`.
type Handler = Callback<Event<MouseData>>;

#[derive(Clone, Copy)]
pub struct DragHandlers {
    pub down: Handler,
    pub r#move: Handler,
    pub up: Handler,
}

/// Dragging the element moves the window.
pub fn drag_handlers(desktop: DesktopContext) -> DragHandlers {
    press_handlers(
        desktop,
        Callback::new(|window: DesktopContext| window.drag()),
    )
}

/// Pressing the element and moving the pointer calls `begin` with the window,
/// once. A press without a movement, or another button, does nothing.
pub fn press_handlers(desktop: DesktopContext, begin: Callback<DesktopContext>) -> DragHandlers {
    // Where the left button went down, while it is still just a press.
    let press: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
    let (pressed, moved, released) = (press.clone(), press.clone(), press);
    DragHandlers {
        down: Callback::new(move |evt: Event<MouseData>| {
            if evt.data().trigger_button() == Some(MouseButton::Primary) {
                let point = evt.data().client_coordinates();
                pressed.set(Some((point.x, point.y)));
            }
        }),
        r#move: Callback::new(move |evt: Event<MouseData>| {
            let Some((x, y)) = moved.get() else {
                return;
            };
            let point = evt.data().client_coordinates();
            if (point.x - x).abs() + (point.y - y).abs() > SLACK {
                moved.set(None);
                begin.call(desktop.clone());
            }
        }),
        up: Callback::new(move |_: Event<MouseData>| released.set(None)),
    }
}
