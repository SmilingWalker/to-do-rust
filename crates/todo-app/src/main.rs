//! Entry point: find the data folder, load the store, make sure we are the only
//! instance, then start the main window.

mod app;
mod components;
mod export_dialog;
mod icon_shape;
mod platform;
mod snap;
mod state;
mod theme;
mod windows;

use std::{collections::HashMap, fs, sync::OnceLock};

use dioxus::desktop::tao::dpi::{PhysicalPosition, PhysicalSize};
use dioxus::desktop::{Config, LogicalSize, WindowBuilder, WindowCloseBehaviour};
use state::{Paths, WindowRect};
use todo_core::{settings::Settings, Store};

/// The data folder chosen at start-up.
static PATHS: OnceLock<Paths> = OnceLock::new();

/// The data folder chosen at start-up.
pub fn paths() -> Paths {
    PATHS.get().cloned().unwrap_or_else(|| Paths {
        data: std::env::temp_dir().join("todo-app"),
    })
}

/// Save everything and close every window, which ends the app.
pub fn quit(app: &state::App) {
    log::info!("quitting");
    app.save_now();
    app.env().save_rects();
    windows::close_all(app);
}

fn main() {
    let autostart = std::env::args().skip(1).any(|arg| arg == "--autostart");

    let paths = match Paths::resolve() {
        Ok(paths) => paths,
        Err(error) => abort("无法创建数据目录", &error.to_string()),
    };
    let _ = PATHS.set(paths.clone());
    platform::file_log::init(&paths.logs());
    log::info!(
        "{} {} starting (autostart = {autostart})",
        app::APP_NAME,
        env!("CARGO_PKG_VERSION")
    );
    std::panic::set_hook(Box::new(panic_hook));

    let Some(_instance) = platform::single_instance::acquire() else {
        abort(
            "程序已在运行",
            "待办清单已经开着了，请从系统托盘打开它的窗口。",
        );
    };

    let store = load_store(&paths);
    let settings = fs::read(paths.settings())
        .ok()
        .and_then(|bytes| Settings::parse(&bytes).ok())
        .unwrap_or_default();
    let config = main_config(&paths, &settings, autostart);

    dioxus::LaunchBuilder::new()
        .with_context(store)
        .with_context(settings)
        .with_cfg(config)
        .launch(app::root);
}

fn main_config(paths: &Paths, settings: &Settings, autostart: bool) -> Config {
    let remembered: Option<WindowRect> = fs::read(paths.windows())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<HashMap<String, WindowRect>>(&bytes).ok())
        .and_then(|rects| rects.get("main").copied());
    let mut window = WindowBuilder::new()
        .with_title(app::APP_NAME)
        .with_decorations(false)
        .with_resizable(true)
        // The page draws a rounded card with a transparent margin around it.
        .with_transparent(true)
        .with_min_inner_size(LogicalSize::new(
            400.0 + 2.0 * windows::FRAME,
            480.0 + 2.0 * windows::FRAME,
        ))
        .with_inner_size(LogicalSize::new(
            680.0 + 2.0 * windows::FRAME,
            900.0 + 2.0 * windows::FRAME,
        ));
    let (rgba, width, height) = icon_shape::icon_rgba(32);
    if let Ok(icon) = dioxus::desktop::tao::window::Icon::from_rgba(rgba, width, height) {
        window = window.with_window_icon(Some(icon));
    }
    // A remembered size from a minimized window is useless; start with the default then.
    if let Some(rect) = remembered
        .filter(|rect| rect.w >= 200 && rect.h >= 200)
        .and_then(windows::on_screen)
    {
        window = window
            .with_position(PhysicalPosition::new(rect.x, rect.y))
            .with_inner_size(PhysicalSize::new(rect.w.max(400), rect.h.max(480)));
    }
    // Started at login: stay in the tray until the user opens the window.
    if autostart && settings.start_hidden {
        window = window.with_visible(false);
    }
    Config::new()
        .with_window(window)
        .with_background_color((0, 0, 0, 0))
        .with_close_behaviour(WindowCloseBehaviour::WindowHides)
        .with_exits_when_last_window_closes(false)
        .with_tray_icon_show_window_on_click(false)
        .with_disable_drag_drop_handler(true)
        .with_data_directory(paths.webview())
}

/// Load the store. A damaged file is put aside and the newest backup is used;
/// failing that the app starts empty.
fn load_store(paths: &Paths) -> Store {
    match Store::load(&paths.store()) {
        Ok(store) => store,
        Err(error) => {
            log::error!("{error}");
            let kept = paths.data.join(format!(
                "store.corrupt-{}.json",
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            ));
            let _ = fs::rename(paths.store(), &kept);
            let backup = newest_backup(paths)
                .and_then(|path| fs::read(path).ok())
                .and_then(|bytes| Store::parse(&bytes).ok());
            let what_happened = if backup.is_some() {
                "已从最近的备份恢复"
            } else {
                "已重新开始"
            };
            let _ = rfd::MessageDialog::new()
                .set_title("数据文件损坏")
                .set_description(format!(
                    "{error}\n\n{what_happened}。原文件保留为：\n{}",
                    kept.display()
                ))
                .set_level(rfd::MessageLevel::Warning)
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
            backup.unwrap_or_default()
        }
    }
}

fn newest_backup(paths: &Paths) -> Option<std::path::PathBuf> {
    let mut backups: Vec<_> = fs::read_dir(paths.backups())
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    backups.sort();
    backups.pop()
}

fn abort(title: &str, detail: &str) -> ! {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(detail)
        .set_level(rfd::MessageLevel::Error)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
    std::process::exit(1)
}

/// Log every panic. A panic on the main thread leaves the app in an unknown
/// state, so it ends with a message instead of hanging.
fn panic_hook(info: &std::panic::PanicHookInfo<'_>) {
    let message = info.to_string();
    let thread = std::thread::current();
    log::error!(
        "panic on {:?}: {message}
{}",
        thread.name(),
        std::backtrace::Backtrace::force_capture()
    );
    if thread.name() == Some("main") {
        let _ = rfd::MessageDialog::new()
            .set_title("程序出错了")
            .set_description(format!(
                "{} 遇到错误，需要重新打开：\n\n{message}",
                app::APP_NAME
            ))
            .set_level(rfd::MessageLevel::Error)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        std::process::exit(101);
    }
}
