//! Start the app when the user logs in (the `Run` key of the current user).

use std::io;

use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
};

const RUN_KEY: windows::core::PCWSTR =
    windows::core::w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE_NAME: windows::core::PCWSTR = windows::core::w!("todo-app");

pub fn set(enabled: bool) -> io::Result<()> {
    if enabled {
        let exe = std::env::current_exe()?;
        // Start quietly in the tray.
        let command: Vec<u16> = format!("\"{}\" --autostart", exe.display())
            .encode_utf16()
            .chain(Some(0))
            .collect();
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                VALUE_NAME,
                REG_SZ.0,
                Some(command.as_ptr() as *const _),
                (command.len() * 2) as u32,
            )
        }
        .ok()
        .map_err(io::Error::other)
    } else {
        // Removing a value that is not there is fine.
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE_NAME) };
        Ok(())
    }
}
