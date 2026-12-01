//! Statutory holidays of mainland China with make-up workdays (调休),
//! plus the traditional and Gregorian festivals shown on the calendar.

mod data;

use chrono::{Datelike, NaiveDate};

use crate::lunar;
use crate::model::Weekday;

/// First and last year covered by the bundled statutory table.
pub const FIRST_YEAR: i32 = 2024;
pub const LAST_YEAR: i32 = 2027;

/// A day named by the statutory table.
struct Holiday {
    month: u8,
    day: u8,
    name: &'static str,
    is_off: bool,
}

/// What the calendar shows for a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayInfo {
    /// Festival or holiday name, e.g. "春节", "元旦", "母亲节".
    pub name: &'static str,
    /// `Some(true)` day off, `Some(false)` make-up workday, `None` ordinary day.
    pub off: Option<bool>,
}

/// Look up a date in the bundled statutory table.
fn statutory(date: NaiveDate) -> Option<&'static Holiday> {
    let year = date.year();
    if !(FIRST_YEAR..=LAST_YEAR).contains(&year) {
        return None;
    }
    let month = date.month() as u8;
    let day = date.day() as u8;
    data::TABLE
        .get((year - FIRST_YEAR) as usize)?
        .iter()
        .find(|h| h.month == month && h.day == day)
}

/// Festival / holiday information for a date, if there is anything to show.
pub fn day_info(date: NaiveDate) -> Option<DayInfo> {
    if let Some(h) = statutory(date) {
        return Some(DayInfo {
            name: h.name,
            off: Some(h.is_off),
        });
    }
    if let Some(name) = lunar::festival(date) {
        return Some(DayInfo { name, off: None });
    }
    if let Some(name) = gregorian_festival(date) {
        return Some(DayInfo { name, off: None });
    }
    None
}

/// The day's holiday name without the off/work flag.
pub fn holiday_name(date: NaiveDate) -> Option<&'static str> {
    day_info(date).map(|d| d.name)
}

/// Statutory day off (as opposed to an ordinary weekend).
pub fn is_statutory_off(date: NaiveDate) -> bool {
    statutory(date).is_some_and(|h| h.is_off)
}

/// A weekend or statutory day that was swapped into a working day.
pub fn is_forced_workday(date: NaiveDate) -> bool {
    statutory(date).is_some_and(|h| !h.is_off)
}

/// Whether people rest on this date: weekends and statutory days off, minus
/// make-up workdays.
pub fn is_day_off(date: NaiveDate) -> bool {
    if is_forced_workday(date) {
        return false;
    }
    matches!(Weekday::of(date), Weekday::Sat | Weekday::Sun) || is_statutory_off(date)
}

/// Fixed-date Gregorian festivals.
const GREGORIAN: [(u8, u8, &str); 12] = [
    (1, 1, "元旦"),
    (2, 14, "情人节"),
    (3, 8, "妇女节"),
    (4, 1, "愚人节"),
    (5, 1, "劳动节"),
    (5, 4, "青年节"),
    (6, 1, "儿童节"),
    (7, 1, "建党节"),
    (8, 1, "建军节"),
    (9, 10, "教师节"),
    (10, 1, "国庆节"),
    (12, 25, "圣诞节"),
];

/// Festivals tied to a fixed date or an nth weekday of a month.
pub fn gregorian_festival(date: NaiveDate) -> Option<&'static str> {
    let (month, day) = (date.month() as u8, date.day() as u8);
    if let Some((_, _, name)) = GREGORIAN.iter().find(|(m, d, _)| *m == month && *d == day) {
        return Some(name);
    }
    let weekday = Weekday::of(date);
    let nth = (date.day() - 1) / 7 + 1;
    let is = |m: u8, w: Weekday, n: u32| month == m && weekday == w && nth == n;
    if is(5, Weekday::Sun, 2) {
        Some("母亲节")
    } else if is(6, Weekday::Sun, 3) {
        Some("父亲节")
    } else if is(11, Weekday::Thu, 4) {
        Some("感恩节")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn d(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn statutory_days_match_the_notices() {
        // 2026: Spring Festival is Feb 15–23 (9 days), Feb 14 and Feb 28 are make-up workdays.
        assert!(is_statutory_off(d(2026, 2, 15)));
        assert!(is_statutory_off(d(2026, 2, 23)));
        assert_eq!(holiday_name(d(2026, 2, 23)), Some("春节"));
        assert_eq!(day_info(d(2026, 2, 24)), None);
        assert!(is_forced_workday(d(2026, 2, 14)));
        assert!(is_forced_workday(d(2026, 2, 28)));
        assert!(!is_day_off(d(2026, 2, 14)), "Saturday swapped for work");

        // 2025: National Day merged with Mid-Autumn, Oct 1–8.
        assert!(is_statutory_off(d(2025, 10, 8)));
        assert_eq!(day_info(d(2025, 10, 9)), None);
        assert!(is_forced_workday(d(2025, 9, 28)));

        // 2027: Spring Festival starts Feb 5.
        assert!(is_statutory_off(d(2027, 2, 5)));
        assert!(!is_statutory_off(d(2027, 2, 4)));
    }

    #[test]
    fn weekends_are_off_unless_swapped() {
        // 2026-10-03 is a Saturday inside the National Day break; 2026-10-10 is a make-up Saturday.
        assert!(is_day_off(d(2026, 10, 3)));
        assert!(!is_day_off(d(2026, 10, 10)));
        assert!(is_day_off(d(2026, 11, 1)), "ordinary Sunday");
        assert!(!is_day_off(d(2026, 11, 2)), "ordinary Monday");
    }

    #[test]
    fn out_of_table_years_fall_back_to_weekends() {
        assert_eq!(day_info(d(2028, 2, 5)), None);
        assert!(is_day_off(d(2028, 1, 1)), "2028-01-01 is a Saturday");
    }

    #[test]
    fn movable_festivals() {
        assert_eq!(
            holiday_name(d(2026, 5, 10)),
            Some("母亲节"),
            "second Sunday of May 2026"
        );
        assert_eq!(
            holiday_name(d(2025, 6, 15)),
            Some("父亲节"),
            "third Sunday of June 2025"
        );
        // In 2026 Father's Day coincides with the Dragon Boat Festival, which takes precedence.
        assert_eq!(holiday_name(d(2026, 6, 21)), Some("端午节"));
        assert_eq!(holiday_name(d(2025, 11, 27)), Some("感恩节"));
        assert_eq!(holiday_name(d(2026, 12, 25)), Some("圣诞节"));
    }
}
