//! Export of a date range in the formats the overview window offers.

use crate::{
    model::*,
    store::{Date, Store},
    text, Weekday,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Csv,
    Html,
    Text,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 4] = [
        ExportFormat::Markdown,
        ExportFormat::Csv,
        ExportFormat::Html,
        ExportFormat::Text,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ExportFormat::Markdown => "Markdown",
            ExportFormat::Csv => "CSV",
            ExportFormat::Html => "HTML",
            ExportFormat::Text => "文本",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Markdown => "md",
            ExportFormat::Csv => "csv",
            ExportFormat::Html => "html",
            ExportFormat::Text => "txt",
        }
    }
}

const CSV_HEADER: [&str; 8] = [
    "日期", "星期", "标题", "描述", "状态", "颜色", "标签", "重复",
];

/// Quote a CSV field when needed (RFC 4180).
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn color_name(color: Option<Color>) -> &'static str {
    match color {
        Some(Color::Red) => "红",
        Some(Color::Orange) => "橙",
        Some(Color::Yellow) => "黄",
        Some(Color::Green) => "绿",
        Some(Color::Blue) => "蓝",
        Some(Color::Purple) => "紫",
        Some(Color::Gray) => "灰",
        None => "",
    }
}

/// Every todo of a day, parents followed by their sub-todos.
fn flat<'a>(groups: &'a [crate::query::TodoGroup<'a>]) -> Vec<&'a Todo> {
    groups
        .iter()
        .flat_map(|g| std::iter::once(g.todo).chain(g.children.iter().copied()))
        .collect()
}

impl Store {
    /// Every todo between `from` and `until` (inclusive) grouped by day.
    pub fn export(&self, from: Date, until: Date, format: ExportFormat) -> String {
        let days = self.days_in_range(from, until);
        match format {
            ExportFormat::Markdown => {
                let mut out = format!("# 待办清单 {} ~ {}\n", text::iso(from), text::iso(until));
                for (day, groups) in &days {
                    out.push_str(&format!(
                        "\n## {} {}\n",
                        text::long_date(*day),
                        Weekday::of(*day).zh()
                    ));
                    for todo in flat(groups) {
                        let indent = if todo.parent_id.is_some() { "  " } else { "" };
                        out.push_str(&format!(
                            "{indent}- [{}] {}\n",
                            if todo.done { "x" } else { " " },
                            todo.title
                        ));
                    }
                }
                out
            }
            ExportFormat::Text => {
                let mut out = String::new();
                for (day, groups) in &days {
                    out.push_str(&format!("{} {}\n", text::iso(*day), Weekday::of(*day).zh()));
                    for todo in flat(groups) {
                        out.push_str(&format!(
                            "  [{}] {}\n",
                            if todo.done { "x" } else { " " },
                            text::with_tag_prefix(&todo.title, &todo.tags)
                        ));
                    }
                }
                out
            }
            ExportFormat::Csv => {
                // The byte order mark keeps Excel from showing Chinese as mojibake.
                let mut out = String::from("\u{feff}");
                out.push_str(&CSV_HEADER.join(","));
                out.push('\n');
                for (day, groups) in &days {
                    for todo in flat(groups) {
                        let repeat = todo
                            .repeat
                            .map(|r| r.describe(todo.series.map_or(*day, |s| s.start)))
                            .unwrap_or_default();
                        let date = text::iso(*day);
                        let cells = [
                            date.as_str(),
                            Weekday::of(*day).zh(),
                            &todo.title,
                            &todo.description,
                            if todo.done { "已完成" } else { "未完成" },
                            color_name(todo.color),
                            &todo.tags.join(" "),
                            &repeat,
                        ];
                        out.push_str(
                            &cells
                                .iter()
                                .map(|c| csv_field(c))
                                .collect::<Vec<_>>()
                                .join(","),
                        );
                        out.push('\n');
                    }
                }
                out
            }
            ExportFormat::Html => {
                let mut rows = String::new();
                for (day, groups) in &days {
                    for todo in flat(groups) {
                        let tags = todo
                            .tags
                            .iter()
                            .map(|t| html_escape(t))
                            .collect::<Vec<_>>()
                            .join(" ");
                        let indent = if todo.parent_id.is_some() {
                            "padding-left:1.5em;"
                        } else {
                            ""
                        };
                        rows.push_str(&format!(
                            "<tr><td>{}</td><td>{}</td><td style=\"{indent}\">{}</td><td>{}</td><td>{}</td><td style=\"color:{};font-weight:bold\">{}</td><td>{tags}</td></tr>\n",
                            text::iso(*day),
                            Weekday::of(*day).zh(),
                            html_escape(&todo.title),
                            html_escape(&todo.description),
                            if todo.done { "已完成" } else { "未完成" },
                            todo.color.map_or("#000", |c| c.hex()),
                            color_name(todo.color),
                        ));
                    }
                }
                format!(
                    "<!doctype html>\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>待办清单</title>\n<style>body{{font-family:\"Microsoft YaHei UI\",\"Segoe UI\",sans-serif;margin:2em}}table{{border-collapse:collapse}}td,th{{border:1px solid #d0d3d9;padding:6px 10px;text-align:left;vertical-align:top}}th{{background:#f2f3f5}}</style>\n</head><body>\n<h1>待办清单 {} ~ {}</h1>\n<table><thead><tr><th>日期</th><th>星期</th><th>标题</th><th>描述</th><th>状态</th><th>颜色</th><th>标签</th></tr></thead>\n<tbody>\n{rows}</tbody></table>\n</body></html>\n",
                    text::iso(from),
                    text::iso(until)
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveTime, Utc};

    use super::*;
    use crate::store::TodoInput;

    fn d(day: u32) -> Date {
        Date::from_ymd_opt(2026, 11, day).unwrap()
    }

    fn sample() -> Store {
        let mut s = Store::new();
        let now: chrono::DateTime<Utc> = "2026-11-30T08:00:00Z".parse().unwrap();
        let done = s.add_todo(
            TodoInput {
                title: "写周报".into(),
                date: Some(d(28)),
                remind_at: Some(NaiveTime::from_hms_opt(9, 0, 0).unwrap()),
                ..Default::default()
            },
            now,
        );
        s.set_done(done, true, d(28), now).unwrap();
        let parent = s.add_todo(
            TodoInput {
                title: "开会, 讨论\"方案\"".into(),
                description: "第一行\n第二行".into(),
                date: Some(d(30)),
                color: Some(Color::Blue),
                ..Default::default()
            },
            now,
        );
        s.add_todo(
            TodoInput {
                title: "[工作] 准备材料".into(),
                parent_id: Some(parent),
                ..Default::default()
            },
            now,
        );
        s
    }

    #[test]
    fn markdown_groups_by_day() {
        let md = sample().export(d(28), d(30), ExportFormat::Markdown);
        assert_eq!(
            md,
            "# 待办清单 2026-11-28 ~ 2026-11-30\n\n## 2026年11月28日 周六\n- [x] 写周报\n\n## 2026年11月30日 周一\n- [ ] 开会, 讨论\"方案\"\n  - [ ] 准备材料\n"
        );
    }

    #[test]
    fn csv_has_bom_and_quotes_fields() {
        let csv = sample().export(d(28), d(30), ExportFormat::Csv);
        assert!(csv.starts_with('\u{feff}'), "byte order mark for Excel");
        // Excel keeps an embedded newline inside the quotes, so split rows on the header instead.
        assert!(csv.contains("日期,星期,标题,描述,状态,颜色,标签,重复\n"));
        assert!(csv.contains("2026-11-28,周六,写周报,,已完成,,,\n"));
        assert!(csv.contains("\"开会, 讨论\"\"方案\"\"\""), "quotes doubled");
        assert!(
            csv.contains("\"第一行\n第二行\""),
            "embedded newline kept inside quotes"
        );
        assert!(
            csv.ends_with("准备材料,,未完成,,工作,\n"),
            "tag extracted into its own column"
        );
    }

    #[test]
    fn text_and_html() {
        let text_out = sample().export(d(30), d(30), ExportFormat::Text);
        assert_eq!(
            text_out,
            "2026-11-30 周一\n  [ ] 开会, 讨论\"方案\"\n  [ ] [工作] 准备材料\n"
        );
        let html = sample().export(d(30), d(30), ExportFormat::Html);
        assert!(html.contains("&quot;方案&quot;"), "html escaped");
        assert!(!html.contains("\"方案\""), "raw quotes escaped");
        assert!(html.contains("#3b82f6"));
    }

    #[test]
    fn empty_range() {
        let s = Store::new();
        assert_eq!(
            s.export(d(1), d(2), ExportFormat::Markdown),
            "# 待办清单 2026-11-01 ~ 2026-11-02\n"
        );
        assert_eq!(
            s.export(d(1), d(2), ExportFormat::Csv),
            "\u{feff}日期,星期,标题,描述,状态,颜色,标签,重复\n"
        );
    }

    #[test]
    fn names_and_extensions() {
        assert_eq!(ExportFormat::Markdown.name(), "Markdown");
        assert_eq!(ExportFormat::Html.extension(), "html");
    }
}
