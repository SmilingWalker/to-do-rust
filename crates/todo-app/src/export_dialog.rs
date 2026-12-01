//! "Save as" dialog for exporting a range of days; the format follows the
//! extension the user picks.

use todo_core::{export::ExportFormat, Date};

use crate::state::App;

/// Ask where to save `from..=until` and write the file in the chosen format.
pub fn export_to_file(app: App, from: Date, until: Date) {
    // Detached from the calling component, which may close while the dialog is open.
    dioxus::prelude::dioxus_core::spawn_forever(async move {
        let name = if from == until {
            format!("待办-{}", from.format("%Y-%m-%d"))
        } else {
            format!(
                "待办-{}-{}",
                from.format("%Y-%m-%d"),
                until.format("%Y-%m-%d")
            )
        };
        let picked = rfd::AsyncFileDialog::new()
            .set_file_name(name)
            .add_filter("Markdown", &["md"])
            .add_filter("CSV", &["csv"])
            .add_filter("HTML", &["html"])
            .add_filter("文本", &["txt"])
            .save_file()
            .await;
        let Some(file) = picked else { return };
        let format = match file.path().extension().and_then(|ext| ext.to_str()) {
            Some("csv") => ExportFormat::Csv,
            Some("html") => ExportFormat::Html,
            Some("txt") => ExportFormat::Text,
            _ => ExportFormat::Markdown,
        };
        let text = app.with_store(|store| store.export(from, until, format));
        if let Err(error) = tokio::fs::write(file.path(), text).await {
            app.notify("导出失败", error.to_string(), false);
        }
    });
}

/// First and last day of a month.
pub fn month_range(year: i32, month: u32) -> (Date, Date) {
    let first = Date::from_ymd_opt(year, month, 1).unwrap_or_default();
    let next = if month == 12 {
        Date::from_ymd_opt(year + 1, 1, 1)
    } else {
        Date::from_ymd_opt(year, month + 1, 1)
    }
    .unwrap_or_default();
    (first, next - chrono::Duration::days(1))
}
