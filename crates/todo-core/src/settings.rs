//! Device-local preferences, stored apart from the synced data.

use serde::{Deserialize, Serialize};

use crate::model::Weekday;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    /// Whether to show the dark palette, given the system preference.
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Theme::System => system_dark,
            Theme::Light => false,
            Theme::Dark => true,
        }
    }
}

/// Where a window sits in the window stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    /// Above every other window.
    #[default]
    Top,
    /// A normal window.
    Normal,
    /// Behind every other window, so it is only seen on the desktop.
    Bottom,
}

impl Layer {
    pub fn zh(self) -> &'static str {
        match self {
            Layer::Top => "置顶",
            Layer::Normal => "普通",
            Layer::Bottom => "置底（贴桌面）",
        }
    }
}

/// Settings shared by the float window and the desktop widgets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetSettings {
    pub enabled: bool,
    pub layer: Layer,
    /// 0.2 – 1.0
    pub opacity: f32,
    /// Live in the desktop, behind the icons: Win+D does not hide it, and it
    /// never covers another window.
    pub embed: bool,
    pub width: f64,
    pub height: f64,
    /// Slide out of view when dropped against a screen edge.
    pub edge_hide: bool,
    /// Hide finished todos.
    pub only_open: bool,
    /// Show every open todo instead of just the selected day.
    pub show_all_open: bool,
    /// Only items with this tag.
    pub tag: Option<String>,
    /// The float is folded up to its title bar; click the bar to open it.
    pub collapsed: bool,
    /// Never take the keyboard focus when clicked: the window you were working
    /// in keeps it. A text field in the widget still takes it when you type.
    pub passive: bool,
    /// Go fully opaque while the pointer is over a translucent widget.
    pub hover_opaque: bool,
}

impl Default for WidgetSettings {
    fn default() -> Self {
        WidgetSettings {
            enabled: false,
            layer: Layer::Top,
            opacity: 0.9,
            embed: false,
            width: 320.0,
            height: 260.0,
            edge_hide: false,
            only_open: false,
            show_all_open: false,
            tag: None,
            collapsed: false,
            passive: true,
            hover_opaque: true,
        }
    }
}

/// Where each desktop widget is placed; also used for the month overview.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetsSettings {
    pub float: WidgetSettings,
    pub notes: WidgetSettings,
    pub calendar: WidgetSettings,
    pub clock: WidgetSettings,
}

impl Default for WidgetsSettings {
    fn default() -> Self {
        WidgetsSettings {
            float: WidgetSettings::default(),
            notes: WidgetSettings {
                width: 300.0,
                height: 340.0,
                ..WidgetSettings::default()
            },
            calendar: WidgetSettings {
                width: 420.0,
                height: 380.0,
                ..WidgetSettings::default()
            },
            clock: WidgetSettings {
                width: 300.0,
                height: 360.0,
                ..WidgetSettings::default()
            },
        }
    }
}

/// Global shortcuts as `global-hotkey` strings, e.g. "Ctrl+Alt+K". `None` disables one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub quick_add: Option<String>,
    pub toggle_main: Option<String>,
    pub toggle_float: Option<String>,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Hotkeys {
            quick_add: Some("Ctrl+Alt+K".to_string()),
            toggle_main: Some("Ctrl+Alt+D".to_string()),
            toggle_float: Some("Ctrl+Alt+F".to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebDavSettings {
    pub enabled: bool,
    pub url: String,
    pub username: String,
    /// Stored protected (DPAPI on Windows) with a `v1:` prefix; see the app crate.
    pub password: String,
    pub remote_dir: String,
    /// 0 = manual only.
    pub auto_sync_minutes: u32,
}

impl Default for WebDavSettings {
    fn default() -> Self {
        WebDavSettings {
            enabled: false,
            url: String::new(),
            username: String::new(),
            password: String::new(),
            remote_dir: String::new(),
            auto_sync_minutes: 30,
        }
    }
}

/// Which place the clock widget reports the weather for. Whether the widget is
/// shown is `widgets.clock.enabled`, like the other widgets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherSettings {
    /// `None` until the user picks a city.
    pub place: Option<crate::weather::Place>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub first_weekday: Weekday,
    /// Move unfinished todos to today when the day changes.
    pub auto_carry: bool,
    /// How far ahead repeating occurrences are generated.
    pub generate_ahead_days: u16,
    /// Keep finished todos in the list (moved to the bottom).
    pub show_completed: bool,
    /// Closing the main window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    pub launch_at_login: bool,
    /// Start hidden in the tray (used with launch at login).
    pub start_hidden: bool,
    pub reminder_sound: bool,
    pub pomodoro_minutes: u32,
    pub hotkeys: Hotkeys,
    pub main_always_on_top: bool,
    pub widgets: WidgetsSettings,
    /// Keep the overview behind other windows, on the desktop.
    pub overview_on_desktop: bool,
    /// Move a widget the last few pixels onto a screen edge or next to another
    /// window when it is dropped close to it.
    pub snap_widgets: bool,
    pub weather: WeatherSettings,
    pub webdav: WebDavSettings,
    /// The model the weekly report is asked for.
    pub ai: crate::ai::AiSettings,
    /// The first-run guide was finished or skipped.
    pub onboarded: bool,
    /// Where the release manifest is published (see `update.rs`); empty means no checking.
    pub update_url: String,
    /// Look for a newer version when the app starts.
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: Theme::System,
            first_weekday: Weekday::Mon,
            auto_carry: true,
            generate_ahead_days: 60,
            show_completed: true,
            close_to_tray: true,
            launch_at_login: false,
            start_hidden: true,
            reminder_sound: true,
            pomodoro_minutes: 25,
            hotkeys: Hotkeys::default(),
            main_always_on_top: false,
            widgets: WidgetsSettings::default(),
            overview_on_desktop: false,
            snap_widgets: true,
            weather: WeatherSettings::default(),
            webdav: WebDavSettings::default(),
            ai: crate::ai::AiSettings::default(),
            onboarded: false,
            update_url: String::new(),
            check_updates: true,
        }
    }
}

impl Settings {
    /// Parse settings, filling in anything missing with defaults so older files keep loading.
    pub fn parse(bytes: &[u8]) -> Result<Settings, serde_json::Error> {
        serde_json::from_slice(bytes)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_settings_file_fills_defaults() {
        let s = Settings::parse(br#"{"theme":"dark","auto_carry":false}"#).unwrap();
        assert_eq!(s.theme, Theme::Dark);
        assert!(!s.auto_carry);
        assert_eq!(s.generate_ahead_days, 60);
        assert_eq!(s.hotkeys.quick_add.as_deref(), Some("Ctrl+Alt+K"));
        assert_eq!(s.widgets.float.opacity, 0.9);
    }

    #[test]
    fn theme_resolution() {
        assert!(Theme::System.is_dark(true));
        assert!(!Theme::System.is_dark(false));
        assert!(Theme::Dark.is_dark(false));
        assert!(!Theme::Light.is_dark(true));
    }

    #[test]
    fn an_explicit_null_disables_a_hotkey() {
        let s = Settings::parse(br#"{"hotkeys":{"toggle_float":null}}"#).unwrap();
        assert_eq!(s.hotkeys.toggle_float, None);
        assert_eq!(
            s.hotkeys.quick_add.as_deref(),
            Some("Ctrl+Alt+K"),
            "others untouched"
        );
    }
}
