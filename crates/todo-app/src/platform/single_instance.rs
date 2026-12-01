//! Make sure only one copy of the app runs for this user session.

use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex};

/// Proof that this process created the mutex. Keep it alive for the whole session.
pub struct Instance(HANDLE);

pub fn acquire() -> Option<Instance> {
    unsafe {
        let Ok(handle) = CreateMutexW(
            None,
            true,
            windows::core::w!("Local\\todo-app-desk-instance"),
        ) else {
            return None;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            None
        } else {
            Some(Instance(handle))
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}
