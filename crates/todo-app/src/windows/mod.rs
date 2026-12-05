//! Secondary windows: creation, showing and hiding, placement, and
//! remembering where the user put them.

pub mod calendar;
pub mod clock;
pub mod float;
pub mod notes;
pub mod overview;
pub mod quick_add;
pub mod review;
pub mod settings;
pub mod toast;
pub mod wizard;

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use dioxus::desktop::tao::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
};
use dioxus::desktop::{
    use_window, use_wry_event_handler, Config, DesktopContext, LogicalSize, WindowBuilder,
    WindowCloseBehaviour,
};
use dioxus::prelude::*;
use windows::Win32::Foundation::HWND;

use crate::{platform, state::App, state::WindowRect, theme};

/// The secondary windows of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Float,
    Overview,
    /// The finished work of a week, with figures.
    Review,
    Settings,
    Notes,
    Calendar,
    /// The clock with the weather forecast.
    Clock,
    QuickAdd,
    Toast,
    /// The first-run guide.
    Wizard,
}

impl Kind {
    pub fn from_key(key: &str) -> Option<Kind> {
        [
            Kind::Float,
            Kind::Overview,
            Kind::Review,
            Kind::Settings,
            Kind::Notes,
            Kind::Calendar,
            Kind::Clock,
            Kind::QuickAdd,
            Kind::Toast,
            Kind::Wizard,
        ]
        .into_iter()
        .find(|kind| kind.key() == key)
    }

    pub fn key(self) -> &'static str {
        match self {
            Kind::Float => "float",
            Kind::Overview => "overview",
            Kind::Review => "review",
            Kind::Settings => "settings",
            Kind::Notes => "notes",
            Kind::Calendar => "calendar",
            Kind::Clock => "clock",
            Kind::QuickAdd => "quick-add",
            Kind::Toast => "toast",
            Kind::Wizard => "wizard",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Kind::Float => "待办浮窗",
            Kind::Overview => "月总览",
            Kind::Review => "周回顾",
            Kind::Settings => "设置",
            Kind::Notes => "便签",
            Kind::Calendar => "桌面日历",
            Kind::Clock => "天气时钟",
            Kind::QuickAdd => "快速添加",
            Kind::Toast => "通知",
            Kind::Wizard => "使用向导",
        }
    }

    /// Transparent, frameless windows that draw a card over the desktop.
    fn is_widget(self) -> bool {
        matches!(
            self,
            Kind::Float | Kind::Notes | Kind::Calendar | Kind::Clock | Kind::QuickAdd | Kind::Toast
        )
    }

    fn is_resizable(self) -> bool {
        matches!(
            self,
            Kind::Float
                | Kind::Notes
                | Kind::Calendar
                | Kind::Clock
                | Kind::Overview
                | Kind::Review
                | Kind::Settings
        )
    }

    /// Opening it should take the keyboard focus.
    fn wants_focus(self) -> bool {
        matches!(
            self,
            Kind::Overview | Kind::Review | Kind::Settings | Kind::QuickAdd | Kind::Wizard
        )
    }

    /// A widget that stays on the desktop and must not pull the keyboard focus
    /// from whatever the user is working in when it is merely clicked.
    fn is_passive(self) -> bool {
        matches!(
            self,
            Kind::Float | Kind::Notes | Kind::Calendar | Kind::Clock | Kind::Toast
        )
    }

    /// Smallest size worth having, in logical pixels.
    fn min_size(self, app: &App) -> (f64, f64) {
        match self {
            // The float folds up to its title bar; open, it keeps a row.
            Kind::Float => float::min_size(app.settings.peek().widgets.float.collapsed),
            Kind::QuickAdd | Kind::Toast => (200.0, 40.0),
            _ => (220.0, 100.0),
        }
    }

    fn default_size(self, app: &App) -> (f64, f64) {
        let widgets = &app.settings.peek().widgets;
        match self {
            Kind::Float => (widgets.float.width, widgets.float.height),
            Kind::Notes => (widgets.notes.width, widgets.notes.height),
            Kind::Calendar => (widgets.calendar.width, widgets.calendar.height),
            Kind::Clock => (widgets.clock.width, widgets.clock.height),
            Kind::Overview => (960.0, 700.0),
            Kind::Review => (780.0, 640.0),
            Kind::Settings => (680.0, 640.0),
            Kind::QuickAdd => (420.0, 96.0),
            Kind::Toast => (340.0, 100.0),
            Kind::Wizard => (620.0, 470.0),
        }
    }
}

/// Handles of the windows that exist right now.
#[derive(Default)]
pub struct Windows {
    pub main: Option<DesktopContext>,
    open: HashMap<Kind, DesktopContext>,
    /// Windows whose creation is in flight.
    opening: HashSet<Kind>,
    /// Windows that are meant to be on screen now.
    shown: HashSet<Kind>,
}

impl Windows {
    /// Whether the window is on screen, or about to be once its page has
    /// loaded; `false` after it was closed into the tray or hidden.
    pub fn is_shown(&self, kind: Kind) -> bool {
        self.shown.contains(&kind)
    }
}

/// The native handle of a Dioxus window.
pub fn hwnd(window: &DesktopContext) -> HWND {
    HWND(window.hwnd() as *mut core::ffi::c_void)
}

/// Pixels around a window's card left transparent, so that the rounded
/// corners and the shadow have room. Must match `body { padding }` in the
/// stylesheet.
pub const FRAME: f64 = 10.0;

/// A window over which the page draws a rounded card, with whatever is
/// behind it showing around the card.
///
/// The webview is composed straight onto the screen, with no redirection
/// surface. With the blur-behind surface that frameless transparent windows
/// usually rely on, whatever is under the webview shows through wherever the
/// page is transparent, and WebView2 runtime 158 paints that white: every
/// window came with an opaque white margin around its card.
pub fn transparent(builder: WindowBuilder) -> WindowBuilder {
    builder
        .with_transparent(true)
        .with_no_redirection_bitmap(true)
}

fn config(app: &App, kind: Kind) -> Config {
    let saved = app.env().rect(kind.key());
    let (width, height) = kind.default_size(app);
    let (min_width, min_height) = kind.min_size(app);
    let mut builder = WindowBuilder::new()
        .with_title(kind.title())
        .with_decorations(false)
        .with_resizable(kind.is_resizable())
        .with_visible(false)
        .with_min_inner_size(LogicalSize::new(min_width, min_height))
        .with_skip_taskbar(!matches!(kind, Kind::Overview | Kind::Settings))
        // Peeked, not read: this also runs from a global shortcut, outside the runtime.
        .with_focusable(!stays_quiet(&app.settings.peek(), kind))
        .with_focused(kind.wants_focus());
    builder = transparent(builder);
    if kind.is_widget() {
        builder = builder.with_always_on_top(true);
    }
    let scale = scale_of(app);
    builder = match saved.and_then(on_screen) {
        // Ignore a remembered size that would be unusable, or a spot that is no
        // longer on any monitor.
        Some(rect) if rect.w >= MIN_WIDTH && rect.h >= MIN_HEIGHT => {
            // A float that was folded up reopens folded, at the height of its bar.
            let height = if kind == Kind::Float && app.settings.peek().widgets.float.collapsed {
                ((float::HEAD + 2.0 * FRAME) * scale) as u32
            } else {
                rect.h
            };
            builder
                .with_position(PhysicalPosition::new(rect.x, rect.y))
                .with_inner_size(PhysicalSize::new(rect.w, height))
        }
        _ => builder.with_inner_size(LogicalSize::new(width + 2.0 * FRAME, height + 2.0 * FRAME)),
    };
    // The same profile as the main window, so every window shares one browser process.
    Config::new()
        .with_window(builder)
        .with_close_behaviour(WindowCloseBehaviour::WindowCloses)
        .with_disable_drag_drop_handler(true)
        .with_tray_icon_show_window_on_click(false)
        .with_data_directory(app.env().paths.webview())
        .with_background_color((0, 0, 0, 0))
}

/// Physical pixels per logical pixel of the main window; 1 when it is not there yet.
fn scale_of(app: &App) -> f64 {
    app.env()
        .windows
        .borrow()
        .main
        .as_ref()
        .map(|main| main.scale_factor())
        .unwrap_or(1.0)
}

/// A remembered position, pulled back onto the monitor it was on. A window
/// that is not on any monitor gets the default position.
pub fn on_screen(rect: WindowRect) -> Option<WindowRect> {
    let (x, y) = platform::win32::keep_on_screen(platform::win32::Rect {
        left: rect.x,
        top: rect.y,
        right: rect.x + rect.w as i32,
        bottom: rect.y + rect.h as i32,
    })?;
    Some(WindowRect { x, y, ..rect })
}

/// Make sure the window exists and is visible.
pub fn show(app: &App, kind: Kind) {
    let app = *app;
    let env = app.env();
    // Cloned out first: `present` writes to the table, which must not be
    // borrowed by then (a temporary in an `if let` lives through its block).
    let open = env.windows.borrow().open.get(&kind).cloned();
    if let Some(window) = open {
        present(&app, &window, kind);
        return;
    }
    let Some(main) = env.windows.borrow().main.clone() else {
        return;
    };
    if !env.windows.borrow_mut().opening.insert(kind) {
        return;
    }
    let config = config(&app, kind);
    // Detached from the calling component, which may close before the window exists.
    dioxus::prelude::dioxus_core::spawn_forever(async move {
        let dom = VirtualDom::new_with_props(WindowRoot, WindowRootProps { app, kind });
        let opened = main.new_window(dom, config).try_resolve().await;
        match opened {
            Ok(window) => {
                platform::win32::hide_border(hwnd(&window));
                app.env()
                    .windows
                    .borrow_mut()
                    .open
                    .insert(kind, window.clone());
                present(&app, &window, kind);
                // A window that came back on screen must not remember being off it.
                // A folded-up float keeps the size it had when it was open.
                let folded = kind == Kind::Float && app.settings.peek().widgets.float.collapsed;
                if let (false, Some(rect)) = (folded, rect_of(&window)) {
                    remember_rect(&app, kind.key(), rect);
                }
            }
            Err(error) => log::error!("cannot open the {kind:?} window: {error}"),
        }
        app.env().windows.borrow_mut().opening.remove(&kind);
    });
}

// ----- stacking of widgets

/// The settings of a widget window; other windows have none.
pub fn widget_of(
    settings: &todo_core::settings::Settings,
    kind: Kind,
) -> Option<&todo_core::settings::WidgetSettings> {
    let widgets = &settings.widgets;
    match kind {
        Kind::Float => Some(&widgets.float),
        Kind::Notes => Some(&widgets.notes),
        Kind::Calendar => Some(&widgets.calendar),
        Kind::Clock => Some(&widgets.clock),
        _ => None,
    }
}

/// Put a widget window where its settings say: on the desktop (behind every
/// other window, and kept when the desktop is shown), or on top, normal, or at
/// the bottom.
pub fn apply_stacking(app: &App, window: &DesktopContext, kind: Kind) {
    // `read`, not `peek`: the effect that calls this has to run again when the
    // settings change.
    let (embed, layer) = {
        let settings = app.settings.read();
        match widget_of(&settings, kind) {
            Some(widget) => (widget.embed, widget.layer),
            None => return,
        }
    };
    let handle = hwnd(window);
    if embed {
        if !platform::win32::is_on_desktop(handle) {
            platform::win32::put_on_desktop(handle);
        }
    } else {
        platform::win32::take_off_desktop(handle);
        platform::win32::set_layer(handle, layer);
    }
}

/// Follow the stacking settings of the current widget window as they change.
/// Call it from the window's root component.
pub fn use_stacking(app: App, kind: Kind) {
    let desktop = use_window();
    use_effect(move || apply_stacking(&app, &desktop, kind));
}

// ----- widgets that do not take the focus

/// Whether a click on this window must leave the focus where it was: widgets
/// whose settings say so (and windows with no widget settings of their own).
fn stays_quiet(settings: &todo_core::settings::Settings, kind: Kind) -> bool {
    kind.is_passive() && widget_of(settings, kind).is_none_or(|widget| widget.passive)
}

/// Make the window take the focus on a click or not, as its settings say.
fn apply_passive(app: &App, window: &DesktopContext, kind: Kind) {
    let quiet = stays_quiet(&app.settings.read(), kind);
    window.set_focusable(!quiet);
}

/// Keep this widget window from taking the keyboard focus when it is clicked,
/// as its settings say. A text field calls [`activate_input`] to take the
/// focus for as long as it needs it; when the window loses the focus, it goes
/// back to staying out of the way. Call it from the window's root component.
pub fn use_passive(app: App, kind: Kind) {
    let desktop = use_window();
    let watched = desktop.clone();
    use_effect(move || apply_passive(&app, &desktop, kind));
    use_wry_event_handler(move |event: &Event<_>, _target| {
        if let Event::WindowEvent {
            window_id,
            event: WindowEvent::Focused(false),
            ..
        } = event
        {
            if *window_id == watched.id() {
                // Back where the settings want the window, and quiet again.
                apply_stacking(&app, &watched, kind);
                apply_passive(&app, &watched, kind);
            }
        }
    });
}

/// A text field of a widget window was clicked: let the window take the
/// keyboard focus and give it the focus now. Call it from the field's
/// `onmousedown`, so that only a click (not a focus the page gives the field
/// on its own) takes it.
pub fn activate_input(window: &DesktopContext) {
    window.set_focusable(true);
    platform::win32::activate(hwnd(window));
}

/// Get a window ready to be on screen, and show it.
fn present(app: &App, window: &DesktopContext, kind: Kind) {
    app.env().windows.borrow_mut().shown.insert(kind);
    if kind == Kind::Toast {
        place_toast(app, window);
    }
    // Focusable or not before it shows: a window that does not activate is
    // shown without taking the focus.
    apply_passive(app, window, kind);
    apply_stacking(app, window, kind);
    reveal(window, kind);
}

/// Put a window on screen, with the focus if it is a window that takes it.
fn reveal(window: &DesktopContext, kind: Kind) {
    window.set_visible(true);
    if kind.wants_focus() {
        window.set_focus();
    }
}

pub fn hide(app: &App, kind: Kind) {
    let window = app.env().windows.borrow().open.get(&kind).cloned();
    app.env().windows.borrow_mut().shown.remove(&kind);
    if let Some(window) = window {
        window.set_visible(false);
    }
}

pub fn toggle(app: &App, kind: Kind) {
    if app.env().windows.borrow().is_shown(kind) {
        hide(app, kind);
    } else {
        show(app, kind);
    }
}

/// Forget a window the user closed (Alt+F4), so it can be opened again.
pub fn forget(app: &App, kind: Kind) {
    app.env().windows.borrow_mut().open.remove(&kind);
    app.env().windows.borrow_mut().shown.remove(&kind);
}

// ----- main window

/// Keep the float from being made smaller than its title bar and, when it is
/// open, a row and the add field.
pub fn set_float_min_size(app: &App, window: &DesktopContext) {
    let (width, height) = float::min_size(app.settings.peek().widgets.float.collapsed);
    window.set_min_inner_size(Some(LogicalSize::new(width, height)));
}

/// Make the float this big (logical pixels), but no smaller than its
/// smallest size. The corner grip calls this as it is dragged.
pub fn set_float_size(app: &App, width: f64, height: f64) {
    let (min_width, min_height) = float::min_size(app.settings.peek().widgets.float.collapsed);
    let Some(window) = app.env().windows.borrow().open.get(&Kind::Float).cloned() else {
        return;
    };
    window.set_inner_size(LogicalSize::new(
        width.max(min_width),
        height.max(min_height),
    ));
}

pub fn show_main(app: &App) {
    let main = app.env().windows.borrow().main.clone();
    if let Some(main) = main {
        main.set_visible(true);
        platform::win32::bring_to_front(hwnd(&main));
        main.set_focus();
    }
}

/// Bring the main window up because the user asked for it (tray, shortcut,
/// a button in a widget): the cursor goes to the quick-add field, so the
/// next thing typed is a todo.
pub fn summon_main(app: &App) {
    show_main(app);
    app.ask_for_quick_add_focus();
}

pub fn hide_main(app: &App) {
    let main = app.env().windows.borrow().main.clone();
    if let Some(main) = main {
        main.set_visible(false);
    }
}

/// Hide the main window when it is in front; otherwise bring it up with the
/// cursor in the quick-add field.
pub fn toggle_main(app: &App) {
    let main = app.env().windows.borrow().main.clone();
    match main {
        Some(main) if main.is_visible() && platform::win32::is_foreground(hwnd(&main)) => {
            main.set_visible(false)
        }
        _ => summon_main(app),
    }
}

/// Close every window, which ends the app.
pub fn close_all(app: &App) {
    let env = app.env();
    let (others, main) = {
        let windows = env.windows.borrow();
        (
            windows.open.values().cloned().collect::<Vec<_>>(),
            windows.main.clone(),
        )
    };
    for window in others.into_iter().chain(main) {
        window.set_close_behavior(WindowCloseBehaviour::WindowCloses);
        window.close();
    }
}

// ----- window positions

/// Minimum time between two writes of the window position file.
const RECT_SAVE_INTERVAL: Duration = Duration::from_millis(400);

/// Remember where a window is, and save it after the user stops moving it.
/// Remember where a window is. Move events arrive in bursts while a window is
/// dragged, so the file is rewritten at most every [`RECT_SAVE_INTERVAL`].
pub fn remember_rect(app: &App, key: &'static str, rect: WindowRect) {
    let env = app.env();
    {
        let mut rects = env.rects.borrow_mut();
        if rects.get(key) == Some(&rect) {
            return;
        }
        rects.insert(key.to_string(), rect);
    }
    if env.rect_saved.get().elapsed() >= RECT_SAVE_INTERVAL {
        env.rect_saved.set(Instant::now());
        env.save_rects();
    }
}

/// Position and size of a window, or `None` when it is minimized or hidden
/// (its size is then 0x0, which must not be remembered).
fn rect_of(window: &DesktopContext) -> Option<WindowRect> {
    let position = window.outer_position().ok()?;
    let size = window.inner_size();
    if size.width < MIN_WIDTH || size.height < MIN_HEIGHT {
        return None;
    }
    Some(WindowRect {
        x: position.x,
        y: position.y,
        w: size.width,
        h: size.height,
    })
}

/// Smallest window size worth remembering (physical pixels).
const MIN_WIDTH: u32 = 200;
const MIN_HEIGHT: u32 = 200;

/// Track the position and size of the current window under `key`.
pub fn remember_position(app: App, key: &'static str) {
    let desktop = use_window();
    let id = desktop.id();
    if let Some(kind @ (Kind::Float | Kind::Notes | Kind::Calendar | Kind::Clock)) =
        Kind::from_key(key)
    {
        use_hook(|| watch_snap(app, desktop.clone(), kind));
    }
    use_wry_event_handler(move |event: &Event<_>, _target| match event {
        Event::WindowEvent {
            window_id,
            event: WindowEvent::Moved(_) | WindowEvent::Resized(_),
            ..
        } if *window_id == id => {
            if let Some(rect) = rect_of(&desktop) {
                remember_rect(&app, key, rect);
            }
        }
        // The window is going away for good: write its last position now and
        // let it be opened again later.
        Event::WindowEvent {
            window_id,
            event: WindowEvent::Destroyed { .. },
            ..
        } if *window_id == id => {
            if let Some(rect) = rect_of(&desktop) {
                remember_rect(&app, key, rect);
            }
            app.env().save_rects();
            if let Some(kind) = Kind::from_key(key) {
                forget(&app, kind);
            }
        }
        _ => {}
    });
}

/// Like [`remember_position`] for the float, whose folded-up size must not
/// replace the remembered size of the open window.
pub fn remember_float(app: App) {
    let desktop = use_window();
    let id = desktop.id();
    use_hook(|| watch_snap(app, desktop.clone(), Kind::Float));
    use_wry_event_handler(move |event: &Event<_>, _target| {
        let Event::WindowEvent {
            window_id,
            event: WindowEvent::Moved(_) | WindowEvent::Resized(_),
            ..
        } = event
        else {
            return;
        };
        if *window_id != id {
            return;
        }
        let Some(mut rect) = rect_of(&desktop) else {
            return;
        };
        if app.settings.peek().widgets.float.collapsed {
            // Folded up: only the place is remembered, not the small size.
            match app.env().rect("float") {
                Some(open) => rect.h = open.h,
                None => return,
            }
        }
        remember_rect(&app, "float", rect);
    });
    // The window is going away for good: write its last position now and let
    // it be opened again later.
    use_wry_event_handler(move |event: &Event<_>, _target| {
        if let Event::WindowEvent {
            window_id,
            event: WindowEvent::Destroyed { .. },
            ..
        } = event
        {
            if *window_id == id {
                app.env().save_rects();
                forget(&app, Kind::Float);
            }
        }
    });
}

// ----- snapping widgets

/// After a widget is dragged somewhere and let go, line it up with the screen
/// edge or with another window it was dropped close to.
fn watch_snap(app: App, desktop: DesktopContext, kind: Kind) {
    spawn(async move {
        let handle = hwnd(&desktop);
        let mut previous: Option<platform::win32::Rect> = None;
        // The spot the window was last checked at, so it is nudged only once.
        let mut checked: Option<platform::win32::Rect> = None;
        loop {
            tokio::time::sleep(SNAP_POLL).await;
            let Some(rect) = platform::win32::window_rect(handle) else {
                continue;
            };
            if previous != Some(rect) {
                previous = Some(rect);
                checked = None;
                continue;
            }
            // Still for a while: if the button is up, the drag has ended.
            if checked != Some(rect) && !platform::win32::left_button_down() {
                checked = Some(rect);
                try_snap(&app, &desktop, kind, rect);
            }
        }
    });
}

const SNAP_POLL: Duration = Duration::from_millis(90);

fn try_snap(app: &App, desktop: &DesktopContext, kind: Kind, rect: platform::win32::Rect) {
    if !app.settings.peek().snap_widgets || !desktop.is_visible() {
        return;
    }
    // Every other window on screen, the main window included.
    let windows: Vec<DesktopContext> = {
        let env = app.env();
        let open = env.windows.borrow();
        open.open
            .iter()
            .filter(|(other, _)| **other != kind)
            .map(|(_, window)| window.clone())
            .chain(open.main.iter().cloned())
            .collect()
    };
    let handle = hwnd(desktop);
    let Some(area) = platform::win32::monitor(handle) else {
        return;
    };
    let lines: Vec<platform::win32::Rect> = windows
        .iter()
        .filter(|window| window.is_visible())
        .filter_map(|window| platform::win32::window_rect(hwnd(window)))
        .collect();
    let Some((x, y)) = crate::snap::snap(rect, area, &lines, crate::snap::THRESHOLD) else {
        return;
    };
    let (width, height) = rect.size();
    platform::win32::move_window(handle, x, y, width, height);
}

// ----- toast placement

/// Put the toast window in the bottom-right corner of the main window's monitor.
pub(super) fn place_toast(app: &App, window: &DesktopContext) {
    let count = app.runtime.read().toasts.len().max(1);
    let scale = window.scale_factor();
    let (width, height) = (
        (340.0 * scale) as u32,
        ((count * 78 + 24) as f64 * scale) as u32,
    );
    let main = app.env().windows.borrow().main.clone();
    let area = main
        .as_ref()
        .and_then(|main| platform::win32::monitor(hwnd(main)));
    let (x, y) = match area {
        Some(area) => (
            area.right - width as i32 - (12.0 * scale) as i32,
            area.bottom - height as i32 - (12.0 * scale) as i32,
        ),
        None => (0, 0),
    };
    window.set_inner_size(PhysicalSize::new(width, height));
    window.set_outer_position(PhysicalPosition::new(x, y));
}

// ----- keyboard

/// Forwards key presses that reach the page itself to the window's root
/// element. When nothing inside the page has the focus (the user clicked on
/// empty space), that is where key events end up, and element handlers never
/// see them, so window-wide shortcuts would stop working.
const KEY_FORWARDING: &str = r#"
    (() => {
        if (window.__forwardsKeys) return;
        window.__forwardsKeys = true;
        document.addEventListener('keydown', event => {
            const own = document.querySelector('.key-root');
            if (!own || (event.target !== document.body && event.target !== document.documentElement)) return;
            own.dispatchEvent(new KeyboardEvent('keydown', {
                key: event.key, code: event.code, ctrlKey: event.ctrlKey, shiftKey: event.shiftKey,
                altKey: event.altKey, metaKey: event.metaKey, isComposing: event.isComposing,
                bubbles: true, cancelable: true,
            }));
        });
    })();
"#;

/// Install [`KEY_FORWARDING`] in the current window. Call it from the window's root component.
pub fn use_key_forwarding() {
    use_hook(|| {
        spawn(async move {
            let _ = dioxus::document::eval(KEY_FORWARDING).await;
        });
    });
}

// ----- the root of every secondary window

/// Show a window once its page has loaded, or keep it hidden if it was
/// closed in the meantime.
///
/// The webview layer sets the visibility of every window whose page has just
/// loaded, going by whether the main window was visible when it was created.
/// After a start at login that stays in the tray, the main window was created
/// hidden, so that would hide each widget (and do it again whenever its page
/// reloads). This runs after that and undoes it: a window that is meant to be
/// on screen is shown, and one that was closed on purpose stays hidden.
fn use_shown_again(app: App, kind: Kind) {
    let desktop = use_window();
    use_effect(move || {
        if app.env().windows.borrow().is_shown(kind) {
            reveal(&desktop, kind);
        } else {
            desktop.set_visible(false);
        }
    });
}

#[component]
pub fn WindowRoot(app: App, kind: Kind) -> Element {
    let dark = app.runtime.read().dark;
    use_shown_again(app, kind);
    rsx! {
        style { {include_str!("../../assets/style.css")} }
        style { {theme::vars(dark)} }
        match kind {
            Kind::Float => rsx! { float::FloatWindow { app } },
            Kind::Overview => rsx! { overview::OverviewWindow { app } },
            Kind::Review => rsx! { review::ReviewWindow { app } },
            Kind::Settings => rsx! { settings::SettingsWindow { app } },
            Kind::Notes => rsx! { notes::NotesWindow { app } },
            Kind::Calendar => rsx! { calendar::CalendarWindow { app } },
            Kind::Clock => rsx! { clock::ClockWindow { app } },
            Kind::QuickAdd => rsx! { quick_add::QuickAddWindow { app } },
            Kind::Toast => rsx! { toast::ToastWindow { app } },
            Kind::Wizard => rsx! { wizard::WizardWindow { app } },
        }
    }
}
