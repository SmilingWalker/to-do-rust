//! Windows integration: window stacking, startup at login, secret storage,
//! sounds, clipboard and logging.

#![cfg(windows)]

pub mod autostart;
pub mod file_log;
pub mod secrets;
pub mod single_instance;
pub mod win32;

use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, REG_ROUTINE_FLAGS};

/// Whether the user picked the dark system theme ("mode" setting of Windows).
pub fn system_prefers_dark() -> bool {
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // RRF_RT_REG_DWORD: fail unless the value is a DWORD.
    const RRF_RT_REG_DWORD: REG_ROUTINE_FLAGS = REG_ROUTINE_FLAGS(2);
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            windows::core::w!("AppsUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    ok.is_ok() && value == 0
}

/// Put text on the system clipboard.
pub fn set_clipboard_text(text: &str) {
    match arboard::Clipboard::new() {
        Ok(mut clipboard) => {
            if let Err(error) = clipboard.set_text(text.to_string()) {
                log::warn!("cannot write the clipboard: {error}");
            }
        }
        Err(error) => log::warn!("cannot open the clipboard: {error}"),
    }
}

/// Read text from the system clipboard.
pub fn clipboard_text() -> Option<String> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    clipboard.get_text().ok()
}

/// Play the system notification sound.
pub fn play_notification_sound() {
    unsafe {
        // SND_NODEFAULT: stay silent if the user turned scheme sounds off, instead of beeping.
        let _ = PlaySoundW(
            windows::core::w!("SystemNotification"),
            None,
            SND_ALIAS | SND_ASYNC | SND_NODEFAULT,
        );
    }
}
