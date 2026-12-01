//! Win32 window helpers for things the web view layer does not expose:
//! stacking a window under everything else, monitor geometry and focus.

use std::{
    collections::HashSet,
    sync::{Mutex, MutexGuard},
};

use std::sync::LazyLock;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromRect, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, GetAsyncKeyState, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VK_LBUTTON, VK_MENU,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetCursorPos, GetForegroundWindow, GetWindowRect, SetForegroundWindow,
    SetWindowPos, HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, WINDOWPOS, WM_WINDOWPOSCHANGING,
};

use todo_core::settings::Layer;

#[cfg(test)]
mod geometry_tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_window_is_pulled_back_into_the_work_area() {
        let area = rect(0, 0, 1920, 1040);
        assert_eq!(
            pulled_into(rect(100, 100, 780, 1000), area),
            (100, 100),
            "already inside"
        );
        assert_eq!(
            pulled_into(rect(1700, 900, 2380, 1800), area),
            (1240, 140),
            "hanging off the bottom-right"
        );
        assert_eq!(
            pulled_into(rect(-300, 40, 380, 940), area),
            (0, 40),
            "hanging off the left"
        );
    }

    #[test]
    fn a_window_taller_than_the_screen_sits_at_the_top() {
        let area = rect(0, 40, 1280, 720);
        assert_eq!(pulled_into(rect(200, 500, 1000, 1500), area), (200, 40));
    }

    #[test]
    fn a_position_on_no_monitor_is_rejected() {
        // Far to the right of every monitor: as if its monitor was unplugged.
        let off = rect(50_000, 50_000, 50_300, 50_200);
        assert_eq!(keep_on_screen(off), None);
    }
}

/// Id of the subclass that keeps a window at the bottom of the stack.
const BOTTOM_SUBCLASS_ID: usize = 0x7D0A;

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn size(&self) -> (i32, i32) {
        (self.right - self.left, self.bottom - self.top)
    }
}

pub fn window_rect(hwnd: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    (unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok()).then_some(Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}

/// The monitor that holds most of the window.
pub fn monitor(hwnd: HWND) -> Option<Rect> {
    unsafe {
        let handle = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..std::mem::zeroed()
        };
        if !GetMonitorInfoW(handle, &mut info).as_bool() {
            return None;
        }
        let work = info.rcWork;
        Some(Rect {
            left: work.left,
            top: work.top,
            right: work.right,
            bottom: work.bottom,
        })
    }
}

/// Where a window last was, nudged so that it is whole on screen: `None` when
/// it is not on any monitor (the monitor was unplugged, or the screen got
/// smaller), so the caller starts from the default position instead.
pub fn keep_on_screen(rect: Rect) -> Option<(i32, i32)> {
    unsafe {
        let native = RECT {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        if MonitorFromRect(&native, MONITOR_DEFAULTTONULL).0.is_null() {
            return None;
        }
        let handle = MonitorFromRect(&native, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..std::mem::zeroed()
        };
        if !GetMonitorInfoW(handle, &mut info).as_bool() {
            return None;
        }
        let work = info.rcWork;
        Some(pulled_into(
            rect,
            Rect {
                left: work.left,
                top: work.top,
                right: work.right,
                bottom: work.bottom,
            },
        ))
    }
}

/// The top-left corner `rect` has to move to lie inside `area`, keeping its
/// size. A window larger than the area sits at the area's top-left corner.
pub fn pulled_into(rect: Rect, area: Rect) -> (i32, i32) {
    let (width, height) = rect.size();
    (
        rect.left
            .clamp(area.left, (area.right - width).max(area.left)),
        rect.top
            .clamp(area.top, (area.bottom - height).max(area.top)),
    )
}

pub fn move_window(hwnd: HWND, x: i32, y: i32, width: i32, height: i32) {
    unsafe {
        let _ = SetWindowPos(hwnd, None, x, y, width, height, SWP_NOACTIVATE);
    }
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    (unsafe { GetCursorPos(&mut point) }.is_ok()).then_some((point.x, point.y))
}

/// Whether the left mouse button is held down right now.
pub fn left_button_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16) & 0x8000 != 0 }
}

pub fn is_foreground(hwnd: HWND) -> bool {
    unsafe { GetForegroundWindow() == hwnd }
}

/// Put a window where `layer` says.
pub fn set_layer(hwnd: HWND, layer: Layer) {
    unsafe {
        match layer {
            Layer::Top => {
                unpin_bottom(hwnd);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            Layer::Normal => {
                unpin_bottom(hwnd);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_NOTOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            Layer::Bottom => {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_NOTOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                pin_bottom(hwnd);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_BOTTOM),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
}

/// Windows currently pinned to the bottom, so the subclass can be removed again.
static PINNED_BOTTOM: LazyLock<Mutex<HashSet<isize>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

fn pinned_bottom() -> MutexGuard<'static, HashSet<isize>> {
    PINNED_BOTTOM
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// From now on, every attempt to raise the window keeps it at the bottom.
pub fn pin_bottom(hwnd: HWND) -> bool {
    let pinned =
        unsafe { SetWindowSubclass(hwnd, Some(bottom_proc), BOTTOM_SUBCLASS_ID, 0).as_bool() };
    if pinned {
        pinned_bottom().insert(hwnd.0 as isize);
    }
    pinned
}

pub fn unpin_bottom(hwnd: HWND) {
    if pinned_bottom().remove(&(hwnd.0 as isize)) {
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(bottom_proc), BOTTOM_SUBCLASS_ID);
        }
    }
}

unsafe extern "system" fn bottom_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if message == WM_WINDOWPOSCHANGING {
        let change = &mut *(lparam.0 as *mut WINDOWPOS);
        change.hwndInsertAfter = HWND_BOTTOM;
    }
    DefSubclassProc(hwnd, message, wparam, lparam)
}

/// Give the window the focus and bring it in front of other normal windows.
pub fn bring_to_front(hwnd: HWND) {
    unsafe {
        if GetForegroundWindow() == hwnd {
            return;
        }
        let _ = BringWindowToTop(hwnd);
        if !SetForegroundWindow(hwnd).as_bool() {
            // Only the foreground process may hand the foreground on. Tapping Alt
            // makes this process foreground-worthy, which is what the tray and
            // hotkey hooks rely on too.
            keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_EXTENDEDKEY, 0);
            let _raised = SetForegroundWindow(hwnd);
            keybd_event(
                VK_MENU.0 as u8,
                0,
                KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                0,
            );
        }
    }
}
