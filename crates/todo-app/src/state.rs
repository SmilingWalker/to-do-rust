//! Shared application state: the signals every window reads and the commands
//! that change them.
//!
//! All windows run on one thread, so plain [`Signal`]s are shared between them
//! and a window re-renders automatically when a signal it read changes.
//!
//! Rule for the commands in this file: never keep a `store.read()` or
//! `store.write()` guard alive while calling another command. Read what you
//! need into owned values first, then write.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use chrono::{DateTime, Datelike, Local, Utc};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use todo_core::{
    settings::Settings,
    store::{DailyOptions, TodoInput},
    weather::{self, Place, Weather, WeatherError},
    webdav::{self, WebDavClient},
    Date, Id, RepeatRule, Store, Todo,
};

use crate::windows::Windows;

pub use todo_core::query::ViewMode;

/// Deleted items are kept this long (hidden) so sync can carry the deletion.
const KEEP_DELETED_DAYS: u32 = 30;
/// Seconds a toast stays on screen.
pub const TOAST_SECONDS: i64 = 12;

// ----- paths

/// Where the app keeps its files.
#[derive(Clone, Debug)]
pub struct Paths {
    /// Folder holding `store.json`, `settings.json`, backups and logs.
    pub data: PathBuf,
}

impl Paths {
    /// `<exe dir>/data`, unless a `data-dir.txt` next to the exe points
    /// elsewhere or that folder cannot be created (e.g. under Program Files),
    /// in which case `%APPDATA%\todo-app\data` is used.
    pub fn resolve() -> io::Result<Paths> {
        let exe = std::env::current_exe()?;
        let exe_dir = exe
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        if let Ok(text) = fs::read_to_string(exe_dir.join("data-dir.txt")) {
            let target = PathBuf::from(text.trim());
            let target = if target.is_absolute() {
                target
            } else {
                exe_dir.join(target)
            };
            if fs::create_dir_all(&target).is_ok() {
                return Ok(Paths { data: target });
            }
        }
        let portable = exe_dir.join("data");
        if fs::create_dir_all(&portable).is_ok() && is_writable(&portable) {
            return Ok(Paths { data: portable });
        }
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let roaming = base.join("todo-app").join("data");
        fs::create_dir_all(&roaming)?;
        Ok(Paths { data: roaming })
    }

    pub fn store(&self) -> PathBuf {
        self.data.join("store.json")
    }

    pub fn settings(&self) -> PathBuf {
        self.data.join("settings.json")
    }

    pub fn windows(&self) -> PathBuf {
        self.data.join("windows.json")
    }

    pub fn backups(&self) -> PathBuf {
        self.data.join("backups")
    }

    pub fn logs(&self) -> PathBuf {
        self.data.join("logs")
    }

    /// WebView2 profile. Kept out of the data folder so a synced or removable
    /// data folder stays small.
    pub fn webview(&self) -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.data.clone());
        base.join("todo-app").join("WebView2")
    }
}

fn is_writable(dir: &Path) -> bool {
    let probe = dir.join(".write-test");
    fs::write(&probe, b"").is_ok() && fs::remove_file(&probe).is_ok()
}

// ----- process-wide state

/// State that is not reactive.
pub struct AppEnv {
    pub paths: Paths,
    /// Handles of the secondary windows.
    pub windows: RefCell<Windows>,
    /// Last known position and size of each window, by name.
    pub rects: RefCell<HashMap<String, WindowRect>>,
    /// Pending debounced save of `rects`.
    /// When the window positions were last written; move events arrive in bursts.
    pub rect_saved: Cell<Instant>,
}

/// Position and size of a window, in physical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl AppEnv {
    pub fn new(paths: Paths) -> Rc<AppEnv> {
        let rects = fs::read(paths.windows())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Rc::new(AppEnv {
            paths,
            windows: RefCell::new(Windows::default()),
            rects: RefCell::new(rects),
            rect_saved: Cell::new(Instant::now() - Duration::from_secs(3600)),
        })
    }

    pub fn rect(&self, key: &str) -> Option<WindowRect> {
        self.rects.borrow().get(key).copied()
    }

    pub fn save_rects(&self) {
        match serde_json::to_string_pretty(&*self.rects.borrow()) {
            Ok(json) => {
                let _ = todo_core::store::write_atomic(&self.paths.windows(), json.as_bytes());
            }
            Err(error) => log::error!("cannot save window positions: {error}"),
        }
    }
}

// ----- reactive state

/// Which popover is open in the main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// Todo details of this todo.
    Editor(Id),
    /// Countdown configuration.
    Countdowns,
    /// The main dropdown menu.
    Menu,
    /// Pomodoro duration picker.
    Pomodoro,
    /// Pasted lines waiting to be imported.
    Import,
}

/// A dialog asking the user to confirm something.
#[derive(Debug, Clone, PartialEq)]
pub struct Confirm {
    pub message: String,
    pub action: ConfirmAction,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConfirmAction {
    /// Delete these todos.
    DeleteTodos(Vec<Id>),
    /// Delete every todo on these days.
    DeleteDays(Vec<Date>),
    DeleteNoteList(Id),
    /// Quit the application.
    Quit,
}

/// Where the "add a todo" input is open in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddSlot {
    /// The new todo is a sub-todo of this todo.
    pub parent: Option<Id>,
    /// It is inserted after this todo (after its sub-todos when it has any).
    /// `None` puts it right under `parent`, or at the end of the list.
    pub after: Option<Id>,
}

/// What is being dragged. The desktop renderer hands events to Rust as
/// serialized copies, so the drag event itself cannot carry data; the dragged
/// item is tracked in the UI state instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragPayload {
    Todo(Id),
}

/// The context menu of a todo: which todo, the viewport point (CSS pixels)
/// where it was asked for, and whether that was in the float window (the
/// menu is drawn by the window it belongs to).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuAt {
    pub id: Id,
    pub x: i32,
    pub y: i32,
    pub in_float: bool,
}

/// UI state shared by the windows.
#[derive(Debug, Clone, PartialEq)]
pub struct UiState {
    /// The day the main window shows.
    pub selected: Date,
    pub view: ViewMode,
    /// First day of the week shown in the date strip.
    pub strip_start: Date,
    pub panel: Option<Panel>,
    pub confirm: Option<Confirm>,
    /// The "add a todo" input, when open.
    pub adding: Option<AddSlot>,
    /// The todo added last in the current typing session, so Enter can carry on below it.
    pub last_added: Option<Id>,
    /// What is being dragged right now, if anything.
    pub dragging: Option<DragPayload>,
    /// Rich clipboard for copy / paste inside the app.
    pub clipboard: Vec<TodoInput>,
    /// Month shown in the overview window.
    pub overview_month: (i32, u32),
    /// Days selected in the overview.
    pub overview_selection: Vec<Date>,
    pub overview_batch: bool,
    /// Which board the notes window shows.
    pub notes_list: Option<Id>,
    /// The row the keyboard works on (↑ ↓, Space, Enter, F2, Delete).
    pub cursor: Option<Id>,
    /// The todo whose title is being renamed in place, and whether that is in
    /// the float (the two windows would otherwise both show the input).
    pub renaming: Option<Id>,
    pub renaming_in_float: bool,
    /// The context menu of a todo, while it is open.
    pub menu: Option<MenuAt>,
    /// The menu of the float's title bar, at a point of the float's page.
    pub float_menu: Option<(i32, i32)>,
    /// How many times another window asked for the quick-add field to get the
    /// focus. Only the count changes, so it can be asked for again and again.
    pub quick_add_focus: u32,
}

impl UiState {
    pub fn new(today: Date, first_weekday: todo_core::Weekday) -> Self {
        UiState {
            selected: today,
            view: ViewMode::Day,
            strip_start: todo_core::text::week_start(today, first_weekday),
            panel: None,
            confirm: None,
            adding: None,
            last_added: None,
            dragging: None,
            clipboard: Vec::new(),
            overview_month: (today.year(), today.month()),
            overview_selection: vec![today],
            overview_batch: false,
            notes_list: None,
            cursor: None,
            renaming: None,
            renaming_in_float: false,
            menu: None,
            float_menu: None,
            quick_add_focus: 0,
        }
    }

    /// Select a day, shifting the strip by whole weeks if it is not visible.
    pub fn show_in_strip(&mut self, day: Date, first_weekday: todo_core::Weekday) {
        self.selected = day;
        if day < self.strip_start || day >= self.strip_start + chrono::Duration::days(7) {
            self.strip_start = todo_core::text::week_start(day, first_weekday);
        }
    }

    fn on_new_day(&mut self, previous_today: Date, today: Date, first_weekday: todo_core::Weekday) {
        if self.selected == previous_today {
            self.show_in_strip(today, first_weekday);
        }
        self.overview_month = (today.year(), today.month());
        self.overview_selection = vec![today];
    }
}

/// A running focus timer.
#[derive(Debug, Clone, PartialEq)]
pub struct Pomodoro {
    pub started: DateTime<Local>,
    pub ends: DateTime<Local>,
}

/// A notification shown near the corner of the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub id: u32,
    pub title: String,
    pub body: String,
    /// Unix time the toast was created.
    pub created: i64,
}

/// What the last sync did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SyncState {
    pub running: bool,
    pub message: Option<String>,
    pub error: bool,
}

/// State that changes with the clock.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeState {
    pub today: Date,
    /// Updated every minute, every second while a focus timer runs.
    pub now: DateTime<Local>,
    pub dark: bool,
    pub pomodoro: Option<Pomodoro>,
    pub sync: SyncState,
    pub toasts: Vec<Toast>,
    /// `(todo, day)` reminders already shown.
    pub fired: HashSet<(Id, Date)>,
    /// Countdown moments already announced.
    pub fired_countdowns: HashMap<Id, DateTime<Local>>,
    /// When the last WebDAV sync was started.
    pub last_sync: Option<DateTime<Local>>,
    /// The last weather report. It stays on screen when a refresh fails.
    pub weather: Option<Weather>,
    /// Why the last weather refresh failed.
    pub weather_error: Option<String>,
    pub weather_fetching: bool,
    /// An update check is in flight.
    pub checking_updates: bool,
    next_toast: u32,
}

impl RuntimeState {
    pub fn new(dark: bool) -> Self {
        let now = Local::now();
        RuntimeState {
            today: now.date_naive(),
            now,
            dark,
            pomodoro: None,
            sync: SyncState::default(),
            toasts: Vec::new(),
            fired: HashSet::new(),
            fired_countdowns: HashMap::new(),
            last_sync: None,
            weather: None,
            weather_error: None,
            weather_fetching: false,
            checking_updates: false,
            next_toast: 1,
        }
    }

    pub fn push_toast(&mut self, title: &str, body: String) -> bool {
        let id = self.next_toast;
        self.next_toast += 1;
        self.toasts.push(Toast {
            id,
            title: title.to_string(),
            body,
            created: Utc::now().timestamp(),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        // `true` when the toast window has to be woken up.
        self.toasts.len() == 1
    }
}

/// The handle every component uses to reach shared state. `Copy`, pass it around freely.
#[derive(Clone, Copy)]
pub struct App {
    pub store: Signal<Store>,
    pub settings: Signal<Settings>,
    pub ui: Signal<UiState>,
    pub runtime: Signal<RuntimeState>,
    pub env: Signal<Rc<AppEnv>>,
}

/// Two handles are equal when they point at the same signals.
impl PartialEq for App {
    fn eq(&self, other: &App) -> bool {
        self.store == other.store
            && self.settings == other.settings
            && self.ui == other.ui
            && self.runtime == other.runtime
            && self.env == other.env
    }
}

/// A todo with its sub-todos, cloned out of the store for rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub todo: Todo,
    pub children: Vec<Todo>,
}

fn item_of(store: &Store, todo: &Todo) -> Item {
    Item {
        todo: todo.clone(),
        children: store.children(todo.id).into_iter().cloned().collect(),
    }
}

/// Todos of one day with their sub-todos, in display order.
pub fn day_items(store: &Store, day: Date) -> Vec<Item> {
    store
        .day_view(day)
        .into_iter()
        .map(|g| item_of(store, g.todo))
        .collect()
}

/// Todos of the inbox with their sub-todos.
pub fn inbox_items(store: &Store) -> Vec<Item> {
    store
        .inbox_view()
        .into_iter()
        .map(|g| item_of(store, g.todo))
        .collect()
}

/// Every open todo with its sub-todos, grouped by day: overdue first, inbox last.
pub fn open_items(store: &Store, today: Date) -> Vec<(Option<Date>, Item)> {
    store
        .all_open(today)
        .into_iter()
        .map(|g| (g.date, item_of(store, g.group.todo)))
        .collect()
}

/// What the list of the main window shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Listing {
    Day(Vec<Item>),
    Open(Vec<(Option<Date>, Item)>),
    Inbox(Vec<Item>),
}

impl Listing {
    pub fn is_empty(&self) -> bool {
        match self {
            Listing::Day(items) | Listing::Inbox(items) => items.is_empty(),
            Listing::Open(groups) => groups.is_empty(),
        }
    }
}

impl App {
    /// Create the shared signals. Call it once, in the root component of the main window.
    pub fn create(store: Store, settings: Settings, env: Rc<AppEnv>) -> App {
        let dark = settings
            .theme
            .is_dark(crate::platform::system_prefers_dark());
        let first_weekday = settings.first_weekday;
        // The last report, so the clock widget has weather before the network answers.
        let weather = settings
            .weather
            .place
            .as_ref()
            .and_then(|place| cached_weather(&env.paths.data, place));
        App {
            store: use_signal(|| store),
            settings: use_signal(|| settings),
            runtime: use_signal(|| {
                let mut runtime = RuntimeState::new(dark);
                runtime.weather = weather;
                runtime
            }),
            ui: use_signal(|| UiState::new(Local::now().date_naive(), first_weekday)),
            env: use_signal(move || env),
        }
    }

    // ----- reading

    pub fn today(&self) -> Date {
        self.runtime.peek().today
    }

    /// Read the store through a short-lived guard.
    pub fn with_store<R>(&self, read: impl FnOnce(&Store) -> R) -> R {
        read(&self.store.read())
    }

    pub fn listing(&self, today: Date) -> Listing {
        let store = self.store.read();
        match self.ui.read().view {
            ViewMode::Day => Listing::Day(day_items(&store, self.ui.peek().selected)),
            ViewMode::Inbox => Listing::Inbox(inbox_items(&store)),
            ViewMode::AllOpen => Listing::Open(open_items(&store, today)),
        }
    }

    // ----- changing

    /// Change a signal's value. Signals only hand out a write guard through a
    /// `mut` handle, so these make do with a copy of the handle.
    pub fn store_edit<R>(&self, change: impl FnOnce(&mut Store) -> R) -> R {
        let mut signal = self.store;
        let mut guard = signal.write();
        change(&mut guard)
    }

    pub fn settings_edit<R>(&self, change: impl FnOnce(&mut Settings) -> R) -> R {
        let mut signal = self.settings;
        let mut guard = signal.write();
        change(&mut guard)
    }

    pub fn ui_edit<R>(&self, change: impl FnOnce(&mut UiState) -> R) -> R {
        let mut signal = self.ui;
        let mut guard = signal.write();
        change(&mut guard)
    }

    pub fn runtime_edit<R>(&self, change: impl FnOnce(&mut RuntimeState) -> R) -> R {
        let mut signal = self.runtime;
        let mut guard = signal.write();
        change(&mut guard)
    }

    /// Change the store and write it to disk right away. The file is small, so
    /// a save per change is cheaper than it sounds and nothing can be lost by a
    /// pending save that never runs.
    pub fn edit(&self, change: impl FnOnce(&mut Store)) {
        {
            let mut signal = self.store;
            let mut store = signal.write();
            change(&mut store);
        }
        self.save_now();
    }

    /// Change the store and return a value computed inside the change.
    pub fn edit_return<R>(&self, change: impl FnOnce(&mut Store) -> R) -> R {
        let result = {
            let mut signal = self.store;
            let mut store = signal.write();
            change(&mut store)
        };
        self.save_now();
        result
    }

    // ----- persistence

    pub fn env(&self) -> Rc<AppEnv> {
        self.env.read().clone()
    }

    /// Write the store to disk.
    pub fn save_now(&self) {
        let env = self.env();
        if let Err(error) = self.store.read().save(&env.paths.store()) {
            log::error!("cannot save the store: {error}");
        }
    }

    pub fn save_settings(&self) {
        let env = self.env();
        let path = env.paths.settings();
        if let Err(error) =
            todo_core::store::write_atomic(&path, self.settings.read().to_json().as_bytes())
        {
            log::error!("cannot save settings: {error}");
        }
    }

    /// Keep one copy of the store per day in `backups/`, at most 14.
    pub fn backup_daily(&self) {
        let paths = self.env().paths.clone();
        let source = paths.store();
        if !source.exists() {
            return;
        }
        let name = format!("store-{}.json", todo_core::text::iso(self.today()));
        let target = paths.backups().join(name);
        if target.exists() {
            return;
        }
        if fs::copy(&source, &target).is_err() {
            if let Ok(bytes) = fs::read(&source) {
                let _ = todo_core::store::write_atomic(&target, &bytes);
            }
        }
        let mut backups: Vec<PathBuf> = fs::read_dir(paths.backups())
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|e| e == "json"))
                    .collect()
            })
            .unwrap_or_default();
        backups.sort();
        for oldest in backups.iter().take(backups.len().saturating_sub(14)) {
            let _ = fs::remove_file(oldest);
        }
    }

    // ----- todos

    pub fn add_todo(&self, input: TodoInput) -> Id {
        self.edit_return(|store| store.add_todo(input, Utc::now()))
    }

    pub fn toggle_done(&self, id: Id) {
        let done = self.with_store(|s| s.get(id).is_some_and(|t| !t.done));
        self.set_done(id, done);
    }

    pub fn set_done(&self, id: Id, done: bool) {
        let today = self.today();
        self.edit(|store| {
            let _ = store.set_done(id, done, today, Utc::now());
        });
    }

    pub fn delete_todos(&self, ids: &[Id]) {
        if ids.is_empty() {
            return;
        }
        self.close_panel();
        self.edit(|store| {
            store.delete_todos(ids, Utc::now());
        });
    }

    /// Ask before deleting several todos at once; a single one goes right away.
    pub fn delete_with_confirm(&self, ids: Vec<Id>) {
        if ids.len() > 1 {
            self.ask_confirm(
                format!("确定删除这 {} 项待办吗？", ids.len()),
                ConfirmAction::DeleteTodos(ids),
            );
        } else {
            self.delete_todos(&ids);
        }
    }

    /// Move a todo to another day (or to the inbox with `None`).
    /// Occurrences of a repeating todo cannot be moved; `false` is returned then.
    pub fn move_todo(&self, id: Id, date: Option<Date>) -> bool {
        self.edit_return(|store| store.move_todo(id, date, Utc::now()).is_ok())
    }

    pub fn move_todos(&self, ids: &[Id], date: Option<Date>) -> usize {
        self.edit_return(|store| store.move_todos(ids, date, Utc::now()))
    }

    pub fn reorder_after(&self, id: Id, anchor: Option<Id>) {
        self.edit(|store| store.reorder_after(id, anchor, Utc::now()));
    }

    pub fn update_todo(&self, id: Id, edit: impl FnOnce(&mut Todo)) {
        self.edit(|store| {
            if let Err(error) = store.update_todo(id, Utc::now(), edit) {
                log::warn!("update {id}: {error}");
            }
        });
    }

    pub fn set_repeat(&self, id: Id, rule: RepeatRule) {
        let ahead = self.settings.peek().generate_ahead_days;
        let today = self.today();
        self.edit(|store| {
            if let Err(error) = store.set_repeat(id, rule, Utc::now()) {
                log::warn!("set repeat on {id}: {error}");
            }
            store.generate_repeats(today, ahead, Utc::now());
        });
    }

    pub fn clear_repeat(&self, id: Id) {
        self.edit(|store| {
            let _ = store.clear_repeat(id, Utc::now());
        });
    }

    /// Push this occurrence's title, note and rule on to the later ones.
    pub fn apply_to_later(&self, id: Id) {
        let ahead = self.settings.peek().generate_ahead_days;
        let today = self.today();
        self.edit(|store| {
            let _ = store.apply_to_later(id, Utc::now());
            store.generate_repeats(today, ahead, Utc::now());
        });
    }

    /// Delete this occurrence and every later one of its chain.
    pub fn delete_series_from(&self, id: Id) {
        self.close_panel();
        self.edit(|store| {
            store.delete_series_from(id, Utc::now());
        });
    }

    pub fn set_day_done(&self, day: Date, done: bool) {
        let today = self.today();
        self.edit(|store| {
            store.set_day_done(day, done, today, Utc::now());
        });
    }

    /// Copy todos to the in-app clipboard and to the system clipboard as text.
    pub fn copy_todos(&self, ids: &[Id]) {
        let inputs: Vec<TodoInput> =
            self.with_store(|s| ids.iter().filter_map(|id| s.duplicate(*id)).collect());
        let text = self.with_store(|s| {
            ids.iter()
                .filter_map(|id| s.get(*id))
                .map(|t| todo_core::text::with_tag_prefix(&t.title, &t.tags))
                .collect::<Vec<_>>()
                .join("\n")
        });
        crate::platform::set_clipboard_text(&text);
        self.ui_edit(|v| v.clipboard = inputs);
    }

    /// Paste what was copied. Falls back to the text on the system clipboard.
    pub fn paste(&self, dates: &[Date]) {
        let mut clipboard = self.ui_edit(|ui| std::mem::take(&mut ui.clipboard));
        if clipboard.is_empty() {
            let lines = crate::platform::clipboard_text()
                .map(|text| todo_core::text::parse_todo_lines(&text))
                .unwrap_or_default();
            if lines.is_empty() {
                return;
            }
            clipboard = lines
                .into_iter()
                .map(|line| TodoInput {
                    title: line.title,
                    tags: line.tags,
                    ..TodoInput::default()
                })
                .collect();
        }
        self.edit(|store| {
            for date in dates {
                for input in &clipboard {
                    store.add_todo(
                        TodoInput {
                            date: Some(*date),
                            ..input.clone()
                        },
                        Utc::now(),
                    );
                }
            }
        });
    }

    /// Import pasted lines onto a day (or into the inbox with `None`).
    pub fn import_lines(
        &self,
        lines: Vec<todo_core::text::ParsedLine>,
        date: Option<Date>,
    ) -> usize {
        let today = self.today();
        self.edit_return(|store| store.add_lines(&lines, date, today, Utc::now()).len())
    }

    // ----- notes

    pub fn add_note_list(&self, name: &str) -> Id {
        let id = self.edit_return(|store| store.add_note_list(name, Utc::now()));
        self.ui_edit(|v| v.notes_list = Some(id));
        id
    }

    pub fn delete_note_list(&self, id: Id) {
        let remaining = self.with_store(|s| s.note_lists().len());
        if remaining <= 1 {
            return;
        }
        self.ask_confirm(
            "确定删除这个便签清单吗？其中的便签也会被删除。".to_string(),
            ConfirmAction::DeleteNoteList(id),
        );
    }

    // ----- navigation

    /// Select a day in the main window and switch to the day view.
    pub fn select_day(&self, day: Date) {
        let first = self.settings.peek().first_weekday;
        let mut signal = self.ui;
        let mut ui = signal.write();
        ui.view = ViewMode::Day;
        ui.show_in_strip(day, first);
    }

    pub fn set_view(&self, view: ViewMode) {
        self.ui_edit(|v| v.view = view);
    }

    pub fn toggle_panel(&self, panel: Panel) {
        let mut signal = self.ui;
        let mut ui = signal.write();
        ui.panel = if ui.panel == Some(panel) {
            None
        } else {
            Some(panel)
        };
    }

    pub fn close_panel(&self) {
        self.ui_edit(|v| {
            v.panel = None;
            v.menu = None;
            v.float_menu = None;
            v.renaming = None;
        });
    }

    /// Open the details of a todo.
    pub fn open_editor(&self, id: Id) {
        self.ui_edit(|v| {
            v.panel = Some(Panel::Editor(id));
            v.menu = None;
            v.renaming = None;
            v.cursor = Some(id);
        });
    }

    // ----- rows: selection, renaming, context menu

    /// Make a row the one the keyboard works on.
    pub fn select_todo(&self, id: Id) {
        self.ui_edit(|ui| ui.cursor = Some(id));
    }

    /// Clear the selection, unless another row was selected in the meantime.
    pub fn deselect_todo(&self, id: Id) {
        self.ui_edit(|ui| {
            if ui.cursor == Some(id) {
                ui.cursor = None;
            }
        });
    }

    /// Move the keyboard selection `step` rows through the rows in `order`.
    pub fn move_cursor(&self, order: &[Id], step: i32) {
        let current = self.ui.peek().cursor;
        let next = move_cursor(order, current, step);
        self.ui_edit(|ui| ui.cursor = next);
    }

    /// Rename the title of a todo in place.
    pub fn start_rename(&self, id: Id) {
        self.rename_in(id, false);
    }

    /// Rename the title of a todo in place, in the float window.
    pub fn start_rename_in_float(&self, id: Id) {
        self.rename_in(id, true);
    }

    fn rename_in(&self, id: Id, in_float: bool) {
        self.ui_edit(|ui| {
            ui.renaming = Some(id);
            ui.renaming_in_float = in_float;
            ui.menu = None;
        });
    }

    pub fn stop_rename(&self) {
        self.ui_edit(|ui| ui.renaming = None);
    }

    /// Rename the selected row, if any.
    pub fn rename_selected(&self) {
        // Copied out first: the selection is borrowed only for this line.
        let selected = self.ui.peek().cursor;
        if let Some(id) = selected {
            self.start_rename(id);
        }
    }

    /// Show the context menu of a todo at a point of the main window.
    pub fn open_menu(&self, at: MenuAt) {
        self.ui_edit(|ui| {
            ui.menu = Some(at);
            ui.float_menu = None;
            ui.cursor = Some(at.id);
        });
    }

    /// Show the context menu of the selected row, right below its title.
    pub fn menu_selected(&self, x: i32, y: i32) {
        let selected = self.ui.peek().cursor;
        if let Some(id) = selected {
            self.open_menu(MenuAt {
                id,
                x,
                y,
                in_float: false,
            });
        }
    }

    /// Close the context menu, wherever it is open.
    pub fn close_menu(&self) {
        self.ui_edit(|ui| {
            ui.menu = None;
            ui.float_menu = None;
        });
    }

    /// Show the menu of the float's title bar at a point of the float's page.
    pub fn open_float_menu(&self, x: i32, y: i32) {
        self.ui_edit(|ui| {
            ui.float_menu = Some((x, y));
            ui.menu = None;
        });
    }

    /// Put the todo first in its list, or back among the others.
    pub fn toggle_pin(&self, id: Id) {
        self.update_todo(id, |todo| todo.pinned = !todo.pinned);
    }

    /// Another window brought the main window up for the user: put the cursor
    /// in the quick-add field there.
    pub fn ask_for_quick_add_focus(&self) {
        self.ui_edit(|ui| ui.quick_add_focus += 1);
    }

    /// Delete a todo that was only just added, without closing whatever the
    /// main window has open (unlike [`Self::delete_todos`]).
    pub fn take_back(&self, id: Id) {
        self.edit(|store| {
            store.delete_todos(&[id], Utc::now());
        });
        self.ui_edit(|ui| {
            if ui.cursor == Some(id) {
                ui.cursor = None;
            }
        });
    }

    /// Of the top-level todos the quick-add field added (`history`, oldest
    /// first), the last one added to `day`, if it can still be taken back into
    /// the field: it exists and has no sub-todos. Returns where it is in the
    /// history, its id and its title with the `[tag]` prefix put back.
    pub fn last_quick_add(
        &self,
        history: &[(Id, Option<Date>)],
        day: Option<Date>,
    ) -> Option<(usize, Id, String)> {
        let index = history
            .iter()
            .rposition(|(_, added_day)| *added_day == day)?;
        let id = history[index].0;
        let title = self.with_store(|store| {
            let todo = store.get(id).filter(|t| t.is_alive())?;
            // A todo that grew sub-todos is left alone.
            if !store.children(id).is_empty() {
                return None;
            }
            Some(todo_core::text::with_tag_prefix(&todo.title, &todo.tags))
        })?;
        Some((index, id, title))
    }

    /// The row under the keyboard selection.
    pub fn cursor(&self) -> Option<Id> {
        self.ui.peek().cursor
    }

    // ----- quick add

    /// Add a line typed in the quick-add field to `day` (the inbox with
    /// `None`). With `as_child`, the todo goes under the last top-level todo
    /// added from that field, so several sub-todos can be typed in a row.
    pub fn quick_add(&self, text: &str, day: Option<Date>, as_child: bool) -> Option<Id> {
        let title = text.trim();
        if title.is_empty() {
            return None;
        }
        let parent = as_child.then(|| self.ui.peek().last_added).flatten();
        // Below the sub-todos the parent already has.
        let after = parent.and_then(|parent| {
            self.with_store(|store| store.children(parent).last().map(|todo| todo.id))
        });
        let id = self.add_todo(TodoInput {
            title: title.to_string(),
            date: day,
            parent_id: parent,
            after,
            ..TodoInput::default()
        });
        self.ui_edit(|ui| {
            if parent.is_none() {
                ui.last_added = Some(id);
            }
        });
        Some(id)
    }

    pub fn start_drag(&self, payload: DragPayload) {
        self.ui_edit(|ui| ui.dragging = Some(payload));
    }

    pub fn end_drag(&self) {
        self.ui_edit(|ui| ui.dragging = None);
    }

    /// The todo being dragged, if any.
    pub fn dragged_todo(&self) -> Option<Id> {
        self.ui.peek().dragging.map(|payload| match payload {
            DragPayload::Todo(id) => id,
        })
    }

    /// Ask the user to confirm something. The question is shown in the main
    /// window, which is brought up if it is hidden.
    pub fn ask_confirm(&self, message: String, action: ConfirmAction) {
        self.ui_edit(|ui| ui.confirm = Some(Confirm { message, action }));
        crate::windows::show_main(self);
    }

    pub fn confirm(&self, yes: bool) {
        let pending = self.ui_edit(|v| v.confirm.take());
        if !yes {
            return;
        }
        match pending.map(|c| c.action) {
            Some(ConfirmAction::DeleteTodos(ids)) => self.delete_todos(&ids),
            Some(ConfirmAction::DeleteDays(days)) => {
                let ids = self.with_store(|s| {
                    days.iter()
                        .flat_map(|day| s.todos_on(*day))
                        .map(|t| t.id)
                        .collect::<Vec<_>>()
                });
                self.delete_todos(&ids);
            }
            Some(ConfirmAction::DeleteNoteList(id)) => {
                self.edit(|store| store.delete_note_list(id, Utc::now()))
            }
            Some(ConfirmAction::Quit) => crate::quit(self),
            None => {}
        }
    }

    pub fn ask_to_quit(&self) {
        self.ask_confirm("确定退出吗？".to_string(), ConfirmAction::Quit);
    }

    // ----- clock

    /// Called every minute, and every second while a focus timer runs.
    pub fn tick(&self, now: DateTime<Local>) {
        let today = now.date_naive();
        let day_changed = {
            let mut signal = self.runtime;
            let mut runtime = signal.write();
            runtime.now = now;
            std::mem::replace(&mut runtime.today, today) != today
        };
        if day_changed {
            self.on_new_day(today);
        }

        // Todo reminders, once each.
        let due: Vec<(Id, String)> = self.with_store(|s| s.due_todo_reminders(now));
        for (id, title) in due {
            let fresh = self.runtime_edit(|v| v.fired.insert((id, today)));
            if fresh {
                self.notify("待办提醒", title, true);
            }
        }

        // Countdowns: announce each moment once.
        let moments: Vec<(Id, String, DateTime<Local>)> = self.with_store(|s| {
            s.countdown_list()
                .into_iter()
                .filter(|c| c.enabled)
                .filter_map(|c| Some((c.id, c.name.clone(), c.latest_at_or_before(now)?)))
                .filter(|(_, _, at)| *at <= now && now - *at < chrono::Duration::seconds(90))
                .collect()
        });
        for (id, name, at) in moments {
            let fresh = {
                let mut signal = self.runtime;
                let mut runtime = signal.write();
                if runtime.fired_countdowns.get(&id) == Some(&at) {
                    false
                } else {
                    runtime.fired_countdowns.insert(id, at);
                    true
                }
            };
            if fresh {
                self.notify("时间到了", name, true);
            }
        }

        // Periodic WebDAV sync.
        let (enabled, interval, running) = {
            let settings = self.settings.peek();
            (
                settings.webdav.enabled,
                settings.webdav.auto_sync_minutes,
                self.runtime.peek().sync.running,
            )
        };
        let due =
            self.runtime.peek().last_sync.is_none_or(|last| {
                now - last >= chrono::Duration::minutes(i64::from(interval.max(1)))
            });
        if enabled && interval > 0 && !running && due {
            self.runtime_edit(|runtime| runtime.last_sync = Some(now));
            self.request_sync();
        }

        // Weather, at most twice an hour.
        self.refresh_weather(false);

        // Focus timer.
        let finished = self
            .runtime
            .read()
            .pomodoro
            .as_ref()
            .is_some_and(|p| now >= p.ends);
        if finished {
            self.runtime_edit(|v| v.pomodoro = None);
            self.notify("专注结束", "休息一下吧，起来走动一下。".to_string(), true);
        }

        // Old toasts go away on their own.
        let now_unix = Utc::now().timestamp();
        self.runtime_edit(|v| v.toasts.retain(|t| now_unix - t.created < TOAST_SECONDS));
    }

    fn on_new_day(&self, today: Date) {
        let previous = self.runtime.read().today;
        let options = self.daily_options();
        let report = {
            let mut signal = self.store;
            let mut store = signal.write();
            store.daily_pass(today, &options, Utc::now())
        };
        log::info!("new day {today}: {report:?}");
        let first = self.settings.peek().first_weekday;
        {
            let mut signal = self.runtime;
            let mut runtime = signal.write();
            runtime.fired.clear();
            runtime.fired_countdowns.clear();
        }
        self.ui_edit(|v| v.on_new_day(previous, today, first));
        self.backup_daily();
        self.save_now();
    }

    pub fn daily_options(&self) -> DailyOptions {
        let settings = self.settings.read();
        DailyOptions {
            auto_carry: settings.auto_carry,
            ahead_days: settings.generate_ahead_days,
            keep_days: KEEP_DELETED_DAYS,
        }
    }

    /// Run the start-up pass: repair data, fill in repeating occurrences, carry over.
    pub fn startup_pass(&self) {
        let today = self.today();
        let options = self.daily_options();
        let report = {
            let mut signal = self.store;
            let mut store = signal.write();
            store.daily_pass(today, &options, Utc::now())
        };
        log::info!("startup pass: {report:?}");
        if report.generated > 0 || report.carried > 0 || report.purged > 0 {
            self.save_now();
        }
    }

    pub fn start_pomodoro(&self, minutes: u32) {
        let now: DateTime<Local> = Local::now();
        self.runtime_edit(|runtime| {
            runtime.pomodoro = Some(Pomodoro {
                started: now,
                ends: now + chrono::Duration::minutes(i64::from(minutes.max(1))),
            })
        });
        self.close_panel();
    }

    pub fn stop_pomodoro(&self) {
        self.runtime_edit(|v| v.pomodoro = None);
    }

    /// Show a toast; plays the reminder sound when `sound` is set and enabled.
    pub fn notify(&self, title: &str, body: impl Into<String>, sound: bool) {
        let wake = self.runtime_edit(|v| v.push_toast(title, body.into()));
        if wake {
            crate::windows::show(self, crate::windows::Kind::Toast);
        }
        if sound && self.settings.peek().reminder_sound {
            crate::platform::play_notification_sound();
        }
    }

    pub fn dismiss_toast(&self, id: u32) {
        let empty = self.runtime_edit(|runtime| {
            runtime.toasts.retain(|toast| toast.id != id);
            runtime.toasts.is_empty()
        });
        if empty {
            crate::windows::hide(self, crate::windows::Kind::Toast);
        }
    }

    /// Start a WebDAV sync in the background. The store is cloned for the
    /// worker thread and replaced by the merged result when it is done.
    pub fn request_sync(&self) {
        if self.runtime.peek().sync.running {
            return;
        }
        let config = self.settings.peek().webdav.clone();
        if config.url.trim().is_empty() || config.username.trim().is_empty() {
            self.set_sync(
                false,
                Some("请先填写 WebDAV 服务器地址和账号".to_string()),
                true,
            );
            return;
        }
        let password = crate::platform::secrets::unprotect(&config.password);
        let local = self.store.read().clone();
        self.set_sync(true, None, false);
        let app = *self;
        // Detached from the calling component: it may close while the request is in flight.
        dioxus::prelude::dioxus_core::spawn_forever(async move {
            let outcome = tokio::task::spawn_blocking(move || {
                let client = WebDavClient::new(
                    &config.url,
                    &config.username,
                    &password,
                    &config.remote_dir,
                )?;
                let mut local = local;
                let report = webdav::sync(&mut local, &client)?;
                Ok::<_, webdav::SyncError>((local, report))
            })
            .await
            .unwrap_or_else(|error| Err(webdav::SyncError::Network(error.to_string())));
            match outcome {
                Ok((merged, report)) => {
                    app.store_edit(|store| *store = merged);
                    app.save_now();
                    let summary = format!(
                        "同步成功：新增 {}，更新 {}，删除 {}",
                        report.merged.added, report.merged.updated, report.merged.removed
                    );
                    log::info!("{summary}");
                    app.set_sync(false, Some(summary), false);
                }
                Err(error) => {
                    log::warn!("sync failed: {error}");
                    app.set_sync(false, Some(error.to_string()), true);
                }
            }
        });
    }

    /// Check the WebDAV address and account without transferring data.
    pub fn test_connection(&self) {
        if self.runtime.peek().sync.running {
            return;
        }
        let config = self.settings.peek().webdav.clone();
        let password = crate::platform::secrets::unprotect(&config.password);
        self.set_sync(true, None, false);
        let app = *self;
        // Detached from the calling component: it may close while the request is in flight.
        dioxus::prelude::dioxus_core::spawn_forever(async move {
            let result = tokio::task::spawn_blocking(move || {
                WebDavClient::new(&config.url, &config.username, &password, &config.remote_dir)?
                    .test_connection()
            })
            .await
            .unwrap_or_else(|error| Err(webdav::SyncError::Network(error.to_string())));
            let message = match &result {
                Ok(()) => "连接成功".to_string(),
                Err(error) => error.to_string(),
            };
            app.set_sync(false, Some(message), result.is_err());
        });
    }

    fn set_sync(&self, running: bool, message: Option<String>, error: bool) {
        self.runtime_edit(|runtime| {
            runtime.sync = SyncState {
                running,
                message,
                error,
            }
        });
    }
}

// ----- updates

/// Open an address in the default browser.
pub fn open_url(url: &str) {
    let _ = std::process::Command::new("rundll32")
        .arg("url.dll,FileProtocolHandler")
        .arg(url)
        .spawn();
}

/// Ask whether to download a new release, and open the download page if so.
fn announce(release: todo_core::update::Release, current: &str) {
    let current = current.to_string();
    dioxus::prelude::dioxus_core::spawn_forever(async move {
        let mut text = format!("有新版本 {}（当前 {}）。", release.version, current);
        if !release.notes.trim().is_empty() {
            text.push_str(&format!(
                "

{}",
                release.notes.trim()
            ));
        }
        text.push_str(
            "

现在去下载吗？",
        );
        let answer = rfd::AsyncMessageDialog::new()
            .set_title("发现新版本")
            .set_description(text)
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            .await;
        if answer == rfd::MessageDialogResult::Yes {
            open_url(&release.url);
        }
    });
}

impl App {
    /// Look for a newer release in the background. The automatic check at
    /// start-up only speaks up when there is one; a manual check also says so
    /// when this is the latest version, and why it could not tell.
    pub fn check_for_updates(&self, manual: bool) {
        let (enabled, url) = {
            let settings = self.settings.peek();
            (settings.check_updates, settings.update_url.clone())
        };
        if url.trim().is_empty() || (!manual && !enabled) || self.runtime.peek().checking_updates {
            return;
        }
        self.runtime_edit(|runtime| runtime.checking_updates = true);
        let app = *self;
        dioxus::prelude::dioxus_core::spawn_forever(async move {
            // Not in the way of starting up.
            if !manual {
                tokio::time::sleep(Duration::from_secs(8)).await;
            }
            let result = tokio::task::spawn_blocking(move || {
                todo_core::update::check(&url, env!("CARGO_PKG_VERSION"))
            })
            .await
            .unwrap_or_else(|error| {
                Err(todo_core::update::UpdateError::Network(error.to_string()))
            });
            app.runtime_edit(|runtime| runtime.checking_updates = false);
            match result {
                Ok(Some(release)) => announce(release, env!("CARGO_PKG_VERSION")),
                Ok(None) if manual => app.notify("检查更新", "已是最新版本。".to_string(), false),
                Err(error) if manual => app.notify("检查更新失败", error.to_string(), true),
                Err(error) => log::info!("update check failed: {error}"),
                Ok(None) => {}
            }
        });
    }
}

// ----- weather

/// A report older than this is fetched again.
const WEATHER_STALE_MINUTES: i64 = 30;

/// The file the last weather report is kept in between runs.
const WEATHER_FILE: &str = "weather.json";

/// The report an earlier run saved, when it is for `place`.
fn cached_weather(data: &Path, place: &Place) -> Option<Weather> {
    let bytes = fs::read(data.join(WEATHER_FILE)).ok()?;
    let weather: Weather = serde_json::from_slice(&bytes).ok()?;
    (weather.place == *place).then_some(weather)
}

impl App {
    /// Fetch the weather in the background, when the report is older than half
    /// an hour or when `force` is set. Does nothing while the clock widget is off.
    pub fn refresh_weather(&self, force: bool) {
        let (shown, place) = {
            let settings = self.settings.peek();
            (
                settings.widgets.clock.enabled,
                settings.weather.place.clone(),
            )
        };
        let Some(place) = place.filter(|_| shown) else {
            return;
        };
        let (fetching, fresh) = {
            let runtime = self.runtime.peek();
            let fresh = runtime.weather.as_ref().is_some_and(|report| {
                report.place == place
                    && Utc::now() - report.fetched_at
                        < chrono::Duration::minutes(WEATHER_STALE_MINUTES)
            });
            (runtime.weather_fetching, fresh)
        };
        if fetching || (!force && fresh) {
            return;
        }
        self.runtime_edit(|runtime| runtime.weather_fetching = true);
        let app = *self;
        // Detached from the calling component, which may close while the request is in flight.
        dioxus::prelude::dioxus_core::spawn_forever(async move {
            let result = tokio::task::spawn_blocking(move || weather::fetch(&place))
                .await
                .unwrap_or_else(|error| Err(WeatherError::Network(error.to_string())));
            app.weather_arrived(result);
        });
    }

    fn weather_arrived(&self, result: Result<Weather, WeatherError>) {
        match result {
            Ok(report) => {
                let path = self.env().paths.data.join(WEATHER_FILE);
                match serde_json::to_string_pretty(&report)
                    .map_err(std::io::Error::other)
                    .and_then(|json| todo_core::store::write_atomic(&path, json.as_bytes()))
                {
                    Ok(()) => {}
                    Err(error) => log::warn!("cannot keep the weather report: {error}"),
                }
                log::info!("weather: {} {}°C", report.place.name, report.temperature_c);
                self.runtime_edit(|runtime| {
                    runtime.weather = Some(report);
                    runtime.weather_error = None;
                    runtime.weather_fetching = false;
                });
            }
            Err(error) => {
                log::warn!("weather refresh failed: {error}");
                self.runtime_edit(|runtime| {
                    runtime.weather_error = Some(error.to_string());
                    runtime.weather_fetching = false;
                });
            }
        }
    }

    /// Show the weather of another city.
    pub fn set_weather_place(&self, place: Place) {
        let cached = cached_weather(&self.env().paths.data, &place);
        self.settings_edit(|settings| settings.weather.place = Some(place));
        self.save_settings();
        // Whatever was shown was for the old city.
        self.runtime_edit(|runtime| {
            runtime.weather = cached;
            runtime.weather_error = None;
        });
        self.refresh_weather(true);
    }

    /// Show or hide the clock widget for good; showing it fetches the weather.
    pub fn set_clock_shown(&self, on: bool) {
        self.settings_edit(|settings| settings.widgets.clock.enabled = on);
        self.save_settings();
        if on {
            crate::windows::show(self, crate::windows::Kind::Clock);
            self.refresh_weather(true);
        } else {
            crate::windows::hide(self, crate::windows::Kind::Clock);
        }
    }

    /// Hide the clock widget when it is on screen, otherwise show it and turn it on.
    pub fn toggle_clock(&self) {
        if self
            .env()
            .windows
            .borrow()
            .is_shown(crate::windows::Kind::Clock)
        {
            crate::windows::hide(self, crate::windows::Kind::Clock);
        } else {
            self.set_clock_shown(true);
        }
    }
}

// ----- notes, countdowns and the overview window

impl App {
    /// The board the notes window shows, creating "便签" when there is none yet.
    pub fn current_note_list(&self) -> Id {
        if let Some(id) = self.ui.peek().notes_list {
            let alive =
                self.with_store(|store| store.note_lists().iter().any(|list| list.id == id));
            if alive {
                return id;
            }
        }
        let existing = self.with_store(|store| store.note_lists().first().map(|list| list.id));
        let id = existing
            .unwrap_or_else(|| self.edit_return(|store| store.add_note_list("便签", Utc::now())));
        self.ui_edit(|ui| ui.notes_list = Some(id));
        id
    }

    pub fn select_note_list(&self, id: Id) {
        self.ui_edit(|ui| ui.notes_list = Some(id));
    }

    pub fn add_note(&self, list: Id, text: &str) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.edit(|store| {
            store.add_note(list, &text, Utc::now());
        });
    }

    pub fn set_note_done(&self, id: Id, done: bool) {
        let today = self.today();
        self.edit(|store| {
            let _ = store.update_note(id, Utc::now(), |note| {
                note.done = done;
                note.done_on = done.then_some(today);
            });
        });
    }

    pub fn toggle_note_pin(&self, id: Id) {
        self.edit(|store| {
            let _ = store.update_note(id, Utc::now(), |note| note.pinned = !note.pinned);
        });
    }

    pub fn delete_note(&self, id: Id) {
        self.edit(|store| store.delete_note(id, Utc::now()));
    }

    pub fn add_countdown(
        &self,
        name: &str,
        repeat: todo_core::CountdownRepeat,
        time: chrono::NaiveTime,
    ) {
        self.edit(|store| {
            store.add_countdown(name, repeat, time, Utc::now());
        });
    }

    pub fn set_countdown_enabled(&self, id: Id, enabled: bool) {
        self.edit(|store| {
            let _ = store.update_countdown(id, Utc::now(), |countdown| countdown.enabled = enabled);
        });
    }

    pub fn delete_countdown(&self, id: Id) {
        self.edit(|store| store.delete_countdown(id, Utc::now()));
    }

    /// Show another month in the overview.
    pub fn show_overview_month(&self, year: i32, month: u32) {
        self.ui_edit(|ui| ui.overview_month = (year, month));
    }

    /// Select a day in the overview: plainly, additively with Ctrl, or as a
    /// range from the last selection with Shift.
    pub fn select_overview_day(&self, day: Date, additive: bool, range: bool) {
        self.ui_edit(|ui| {
            if range {
                if let Some(anchor) = ui.overview_selection.last().copied() {
                    let (from, until) = if anchor <= day {
                        (anchor, day)
                    } else {
                        (day, anchor)
                    };
                    ui.overview_selection = date_range(from, until);
                } else {
                    ui.overview_selection = vec![day];
                }
            } else if additive {
                if let Some(index) = ui
                    .overview_selection
                    .iter()
                    .position(|selected| *selected == day)
                {
                    ui.overview_selection.remove(index);
                } else {
                    ui.overview_selection.push(day);
                }
            } else {
                ui.overview_selection = vec![day];
            }
        });
    }

    /// Mark every todo on the selected days done or not done.
    pub fn overview_set_done(&self, done: bool) {
        let days = self.ui.peek().overview_selection.clone();
        for day in days {
            self.set_day_done(day, done);
        }
    }

    /// The todos on the selected days, in list order.
    pub fn overview_selected_todos(&self) -> Vec<Id> {
        let days = self.ui.peek().overview_selection.clone();
        self.with_store(|store| {
            days.iter()
                .filter_map(|day| store.day_view(*day).into_iter().next())
                .flat_map(|group| std::iter::once(group.todo).chain(group.children))
                .map(|todo| todo.id)
                .collect()
        })
    }

    /// First and last selected day, for export and paste.
    pub fn overview_selected_range(&self) -> Option<(Date, Date)> {
        let days = self.ui.peek().overview_selection.clone();
        let first = *days.iter().min()?;
        let last = *days.iter().max()?;
        Some((first, last))
    }

    /// Apply the theme setting right away in every window.
    pub fn apply_theme(&self) {
        let dark = self
            .settings
            .peek()
            .theme
            .is_dark(crate::platform::system_prefers_dark());
        self.runtime_edit(|runtime| runtime.dark = dark);
    }
}

/// Every day from `from` to `until`, inclusive.
pub fn date_range(from: Date, until: Date) -> Vec<Date> {
    let mut days = Vec::new();
    let mut day = from;
    while day <= until {
        days.push(day);
        day += chrono::Duration::days(1);
    }
    days
}

/// The row the keyboard selection moves to: `step` rows down (negative: up)
/// from `current`, stopping at the ends. With no selection, down picks the
/// first row and up the last one.
pub fn move_cursor(order: &[Id], current: Option<Id>, step: i32) -> Option<Id> {
    if order.is_empty() {
        return None;
    }
    let last = order.len() as i32 - 1;
    let position = match current.and_then(|id| order.iter().position(|row| *row == id)) {
        // A selection that is not in this list (another day, a filter) starts over.
        Some(position) => (position as i32 + step).clamp(0, last),
        None if step < 0 => last,
        None => 0,
    };
    order.get(position as usize).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> Place {
        Place {
            name: name.into(),
            latitude: 30.0,
            longitude: 120.0,
        }
    }

    /// An empty scratch folder under the temp directory.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("todo-app-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn weather_cache_is_only_used_for_the_same_place() {
        let dir = scratch("weather");
        let report = Weather {
            place: place("杭州"),
            temperature_c: 12.0,
            condition: "晴".into(),
            feels_like_c: 11.0,
            humidity: Some(50),
            wind: None,
            advisories: Vec::new(),
            days: Vec::new(),
            fetched_at: Utc::now(),
        };
        let json = serde_json::to_string(&report).unwrap();
        todo_core::store::write_atomic(&dir.join(WEATHER_FILE), json.as_bytes()).unwrap();

        assert_eq!(cached_weather(&dir, &place("杭州")), Some(report));
        assert_eq!(cached_weather(&dir, &place("北京")), None);
        assert_eq!(
            cached_weather(&scratch("weather-empty"), &place("杭州")),
            None
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_keyboard_selection_walks_the_rows_and_stops_at_the_ends() {
        let (a, b, c) = (Id::new(), Id::new(), Id::new());
        let order = [a, b, c];
        assert_eq!(move_cursor(&order, None, 1), Some(a));
        assert_eq!(move_cursor(&order, None, -1), Some(c));
        assert_eq!(move_cursor(&order, Some(a), 1), Some(b));
        assert_eq!(move_cursor(&order, Some(c), 1), Some(c));
        assert_eq!(move_cursor(&order, Some(a), -1), Some(a));
        assert_eq!(move_cursor(&order, Some(c), -2), Some(a));
        // A selection that is not among these rows starts over.
        assert_eq!(move_cursor(&order, Some(Id::new()), 1), Some(a));
        assert_eq!(move_cursor(&[], Some(a), 1), None);
    }

    #[test]
    fn switching_days_keeps_the_selection() {
        let day = |month, date| Date::from_ymd_opt(2026, month, date).unwrap();
        let today = day(12, 2);
        let id = Id::new();
        let mut ui = UiState::new(today, todo_core::Weekday::Mon);
        ui.cursor = Some(id);
        ui.renaming = Some(id);

        ui.show_in_strip(day(11, 25), todo_core::Weekday::Mon);
        ui.view = ViewMode::Inbox;

        assert_eq!(ui.selected, day(11, 25));
        assert_eq!(ui.strip_start, day(11, 23));
        assert_eq!(ui.cursor, Some(id));
        assert_eq!(ui.renaming, Some(id));
    }
}
