//! Small text helpers: `[tag]` markers, pasted list parsing and date labels.

use chrono::{Datelike, NaiveDate};

use crate::model::Weekday;

/// Maximum number of leading `[tag]` markers taken from one title.
const MAX_TAGS: usize = 4;
/// Tags longer than this are left alone (most likely not meant as a tag).
const MAX_TAG_LEN: usize = 24;

/// Split leading `[标签]` / `【标签】` markers off a title.
///
/// Returns the remaining title and the tags in order of appearance. Empty or
/// oversized brackets, check marks and markdown links are left untouched.
pub fn extract_tags(raw: &str) -> (String, Vec<String>) {
    let mut rest = raw.trim_start();
    let mut tags = Vec::new();
    while tags.len() < MAX_TAGS {
        let (open, close) = match rest.chars().next() {
            Some('[') => ('[', ']'),
            Some('【') => ('【', '】'),
            _ => break,
        };
        let Some(end) = rest.find(close) else {
            break;
        };
        let tag = rest[open.len_utf8()..end].trim();
        let followed_by_link = rest[end + close.len_utf8()..].starts_with('(');
        let looks_like_checkbox =
            matches!(tag.to_ascii_lowercase().as_str(), "x" | "✔" | "√" | "✓");
        if tag.is_empty()
            || looks_like_checkbox
            || tag.chars().count() > MAX_TAG_LEN
            || tag.chars().any(char::is_control)
            || followed_by_link
        {
            break;
        }
        tags.push(tag.to_string());
        rest = rest[end + close.len_utf8()..].trim_start();
    }
    (rest.trim().to_string(), tags)
}

const NUMBER_ENDINGS: [char; 5] = ['.', ')', '、', ':', '：'];
/// List numbers have at most this many digits; anything longer is content ("(2026) 回顾").
const MAX_NUMBER_DIGITS: usize = 3;

/// Byte offset just past the leading digits of `line`, if they are short enough to be a list number.
fn number_end(line: &str) -> Option<usize> {
    let digits: Vec<(usize, char)> = line
        .char_indices()
        .take_while(|(_, c)| c.is_ascii_digit())
        .collect();
    (digits.len() <= MAX_NUMBER_DIGITS)
        .then(|| digits.last().map(|(i, c)| i + c.len_utf8()))
        .flatten()
}

/// Remove one leading list marker (bullet or numbering) if there is one.
fn strip_marker(line: &str) -> &str {
    let line = line.trim_start();
    let mut chars = line.chars();
    let Some(first) = chars.next() else {
        return line;
    };
    // Bullets, followed by a space.
    if matches!(first, '-' | '*' | '+' | '•' | '·' | '–' | '—' | '▪' | '◦')
        && chars.as_str().starts_with(' ')
    {
        return chars.as_str();
    }
    // "1.", "12)", "3、", "4:", "5：".
    if let Some(rest) = number_end(line).and_then(|end| line[end..].strip_prefix(NUMBER_ENDINGS)) {
        // "3.14 是圆周率" is a number, not item 3.
        if !rest.starts_with(|c: char| c.is_ascii_digit()) {
            return rest.trim_start();
        }
    }
    // "(6)", "（7）".
    let parenthesized = |closer: char| -> Option<&str> {
        let inner = line.strip_prefix('(').or_else(|| line.strip_prefix('（'))?;
        Some(
            inner[number_end(inner)?..]
                .strip_prefix(closer)?
                .trim_start(),
        )
    };
    if let Some(rest) = parenthesized(')').or_else(|| parenthesized('）')) {
        return rest;
    }
    // "①" … "⑳".
    if ('\u{2460}'..='\u{2473}').contains(&first) {
        return chars.as_str().trim_start();
    }
    line
}

/// A checkbox marker at the start of the line, if any. Returns the rest and
/// whether it was ticked.
fn strip_checkbox(line: &str) -> Option<(&str, bool)> {
    let bracketed = |open: char, close: char| -> Option<(&str, bool)> {
        let inner = line.strip_prefix(open)?;
        let end = inner.find(close)?;
        let done = match inner[..end].trim().to_ascii_lowercase().as_str() {
            "x" | "✔" | "√" | "✓" | "*" => true,
            " " | "" | "-" => false,
            _ => return None,
        };
        Some((inner[end + close.len_utf8()..].trim_start(), done))
    };
    if let Some(found) = bracketed('[', ']').or_else(|| bracketed('【', '】')) {
        return Some(found);
    }
    for (mark, done) in [
        ("☑", true),
        ("✔", true),
        ("✓", true),
        ("√", true),
        ("☐", false),
    ] {
        if let Some(rest) = line.strip_prefix(mark) {
            return Some((rest.trim_start(), done));
        }
    }
    None
}

/// One line of pasted text, already cleaned up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLine {
    pub title: String,
    pub done: bool,
    pub tags: Vec<String>,
}

/// Turn pasted text into todos: one per line, with bullets, numbering and
/// checkbox markers removed and leading `[tag]` extracted.
pub fn parse_todo_lines(text: &str) -> Vec<ParsedLine> {
    text.lines()
        .filter_map(|raw| {
            let mut rest = raw.trim().trim_start_matches('\u{feff}').trim();
            let mut done = false;
            // Markers may nest in any order: "1. [x] 标题", "- 1、标题".
            loop {
                let before = rest;
                if let Some((next, was_done)) = strip_checkbox(rest) {
                    rest = next;
                    done |= was_done;
                }
                rest = strip_marker(rest);
                if rest == before {
                    break;
                }
            }
            let (title, tags) = extract_tags(rest);
            (!title.is_empty()).then_some(ParsedLine { title, done, tags })
        })
        .collect()
}

/// Put the tags back in front of a title, e.g. for the clipboard.
pub fn with_tag_prefix(title: &str, tags: &[String]) -> String {
    let mut out = String::new();
    for tag in tags {
        out.push('[');
        out.push_str(tag);
        out.push_str("] ");
    }
    out.push_str(title);
    out
}

/// `08-19`
pub fn month_day(date: NaiveDate) -> String {
    format!("{:02}-{:02}", date.month(), date.day())
}

/// `2026-08-19`
pub fn iso(date: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

/// `2026年8月19日`
pub fn long_date(date: NaiveDate) -> String {
    format!("{}年{}月{}日", date.year(), date.month(), date.day())
}

/// How far away a date is, for the "还有 N 天 / 已经 N 天" label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distance {
    Today,
    Tomorrow,
    Yesterday,
    DaysAhead(u32),
    DaysAgo(u32),
}

pub fn distance(target: NaiveDate, today: NaiveDate) -> Distance {
    match target.signed_duration_since(today).num_days() {
        0 => Distance::Today,
        1 => Distance::Tomorrow,
        -1 => Distance::Yesterday,
        n if n > 0 => Distance::DaysAhead(n as u32),
        n => Distance::DaysAgo(n.unsigned_abs() as u32),
    }
}

impl Distance {
    pub fn label(self) -> String {
        match self {
            Distance::Today => "今天".to_string(),
            Distance::Tomorrow => "明天".to_string(),
            Distance::Yesterday => "昨天".to_string(),
            Distance::DaysAhead(n) => format!("还有 {n} 天"),
            Distance::DaysAgo(n) => format!("已经 {n} 天"),
        }
    }
}

/// Start of the week containing `date`, weeks beginning on `first`.
pub fn week_start(date: NaiveDate, first: Weekday) -> NaiveDate {
    let back = (Weekday::of(date).index() + 7 - first.index()) % 7;
    date - chrono::Duration::days(back as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(title: &str, done: bool, tags: &[&str]) -> ParsedLine {
        ParsedLine {
            title: title.to_string(),
            done,
            tags: tags.iter().map(|t| t.to_string()).collect(),
        }
    }

    #[test]
    fn leading_tags_are_extracted() {
        assert_eq!(
            extract_tags("[工作] 写周报"),
            ("写周报".to_string(), vec!["工作".to_string()])
        );
        assert_eq!(
            extract_tags("  [工作][急] 提交 【周报】"),
            (
                "提交 【周报】".to_string(),
                vec!["工作".to_string(), "急".to_string()]
            )
        );
        assert_eq!(
            extract_tags("没有标签的标题"),
            ("没有标签的标题".to_string(), vec![])
        );
    }

    #[test]
    fn things_that_are_not_tags_are_left_alone() {
        for raw in [
            "[ ] 买菜",
            "[x] 买菜",
            "[未闭合 标题",
            "[文档](http://x) 阅读完毕",
        ] {
            assert_eq!(extract_tags(raw), (raw.to_string(), vec![]), "{raw}");
        }
        let long = format!("[{}] 标题", "长".repeat(MAX_TAG_LEN + 1));
        assert_eq!(
            extract_tags(&long),
            (long.clone(), vec![]),
            "oversized bracket"
        );
    }

    #[test]
    fn tag_round_trip() {
        let (title, tags) = extract_tags("[a][b] 标题");
        assert_eq!(with_tag_prefix(&title, &tags), "[a] [b] 标题");
    }

    #[test]
    fn parse_list_with_markers() {
        let text = "\u{feff}1. 检查邮件和消息\n2、制定今天的工作计划\n（3）开会和同事讨论项目\n- [x] 已完成的事\n* [ ] 未完成的事\n☑ 打勾的事\n  \n4. \n";
        assert_eq!(
            parse_todo_lines(text),
            vec![
                line("检查邮件和消息", false, &[]),
                line("制定今天的工作计划", false, &[]),
                line("开会和同事讨论项目", false, &[]),
                line("已完成的事", true, &[]),
                line("未完成的事", false, &[]),
                line("打勾的事", true, &[]),
            ]
        );
    }

    #[test]
    fn parse_nested_markers_and_tags() {
        assert_eq!(
            parse_todo_lines(
                "1. [x] [工作] 周报\n① 第一项\n【 】 空括号\n[工作] 标签待办\n12)无空格的序号"
            ),
            vec![
                line("周报", true, &["工作"]),
                line("第一项", false, &[]),
                line("空括号", false, &[]),
                line("标签待办", false, &["工作"]),
                line("无空格的序号", false, &[]),
            ]
        );
    }

    #[test]
    fn numbers_that_are_not_numbering() {
        assert_eq!(
            parse_todo_lines("3.14 是圆周率\n2026 年计划\n(2026) 回顾"),
            vec![
                line("3.14 是圆周率", false, &[]),
                line("2026 年计划", false, &[]),
                line("(2026) 回顾", false, &[])
            ]
        );
    }

    #[test]
    fn date_labels() {
        let date = NaiveDate::from_ymd_opt(2026, 8, 19).unwrap();
        assert_eq!(month_day(date), "08-19");
        assert_eq!(iso(date), "2026-08-19");
        assert_eq!(long_date(date), "2026年8月19日");
        assert_eq!(distance(date, date).label(), "今天");
        assert_eq!(
            distance(date + chrono::Duration::days(18), date).label(),
            "还有 18 天"
        );
        assert_eq!(
            distance(date - chrono::Duration::days(23), date).label(),
            "已经 23 天"
        );
        assert_eq!(
            distance(date + chrono::Duration::days(1), date).label(),
            "明天"
        );
    }

    #[test]
    fn week_starts_on_the_configured_day() {
        // 2026-11-30 is a Monday.
        let wed = NaiveDate::from_ymd_opt(2026, 11, 25).unwrap();
        assert_eq!(
            super::week_start(wed, Weekday::Mon),
            NaiveDate::from_ymd_opt(2026, 11, 23).unwrap()
        );
        assert_eq!(
            super::week_start(wed, Weekday::Sun),
            NaiveDate::from_ymd_opt(2026, 11, 22).unwrap()
        );
        let sun = NaiveDate::from_ymd_opt(2026, 11, 29).unwrap();
        assert_eq!(
            super::week_start(sun, Weekday::Mon),
            NaiveDate::from_ymd_opt(2026, 11, 23).unwrap()
        );
        assert_eq!(super::week_start(sun, Weekday::Sun), sun);
    }
}
