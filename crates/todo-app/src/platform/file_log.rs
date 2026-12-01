//! Minimal file logger: one `app-YYYY-MM-DD.log` per day in the logs folder.

use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

use chrono::{Local, NaiveDate};

struct FileLogger {
    dir: PathBuf,
    /// The file currently written to, with the date it belongs to.
    current: Mutex<Option<(NaiveDate, File)>>,
}

/// Install the logger. Messages also go to stderr in debug builds.
pub fn init(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let logger = Box::leak(Box::new(FileLogger {
        dir: dir.to_path_buf(),
        current: Mutex::new(None),
    }));
    log::set_max_level(if cfg!(debug_assertions) {
        log::LevelFilter::Debug
    } else {
        log::LevelFilter::Info
    });
    let _ = log::set_logger(logger);
    log::info!("logging to {}", dir.display());
}

impl FileLogger {
    /// The open file for today, opening it if needed. Falls back to yesterday's
    /// file if the new one cannot be created.
    fn file(&self, today: NaiveDate) -> Option<(NaiveDate, File)> {
        let mut current = self
            .current
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((day, file)) = current.as_mut() {
            if *day == today {
                return Some((*day, file.try_clone().ok()?));
            }
        }
        let path = self
            .dir
            .join(format!("app-{}.log", todo_core::text::iso(today)));
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok()?;
        *current = Some((today, file.try_clone().ok()?));
        Some((today, file))
    }
}

impl log::Log for FileLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} [{:<5}] {} {}\n",
            Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
            record.level(),
            record.target(),
            record.args()
        );
        if cfg!(debug_assertions) {
            eprint!("{line}");
        }
        if let Some((_, mut file)) = self.file(Local::now().date_naive()) {
            let _ = file.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {
        let mut current = self
            .current
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((_, file)) = current.as_mut() {
            let _ = file.flush();
        }
    }
}
