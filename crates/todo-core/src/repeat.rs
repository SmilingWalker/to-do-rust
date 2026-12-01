//! Recurrence rules: which dates a repeating chain falls on.
//!
//! A chain starts on the date of the todo the rule was first set on; every
//! later occurrence becomes its own todo carrying a copy of the rule.

use chrono::{Datelike, Days, NaiveDate};

use crate::lunar;
use crate::model::{End, Freq, RepeatRule, Weekday, Weekdays};

/// Upper bound on groups scanned so a broken rule can never spin forever.
const MAX_GROUPS: u64 = 60_000;

/// `date + days`, or `None` when that leaves the representable range.
fn shift(date: NaiveDate, days: i64) -> Option<NaiveDate> {
    match days.cmp(&0) {
        std::cmp::Ordering::Greater => date.checked_add_days(Days::new(days as u64)),
        std::cmp::Ordering::Less => date.checked_sub_days(Days::new(days.unsigned_abs())),
        std::cmp::Ordering::Equal => Some(date),
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("valid month");
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
    .expect("valid month");
    (next - first).num_days() as u32
}

impl RepeatRule {
    /// Dates in `from..=until` on which a chain starting at `start` occurs.
    pub fn occurrences(
        self,
        start: NaiveDate,
        from: NaiveDate,
        until: NaiveDate,
    ) -> Vec<NaiveDate> {
        let mut out = Vec::new();
        if until < start {
            return out;
        }
        let from = from.max(start);
        let last_allowed = match self.end {
            End::On(last) => Some(last),
            _ => None,
        };
        let mut index: u32 = 0;
        for k in 0..MAX_GROUPS {
            let group = self.group(start, k as u32);
            if group.is_empty() {
                break;
            }
            for date in group {
                if date < start {
                    continue;
                }
                if last_allowed.is_some_and(|last| date > last) {
                    return out;
                }
                index += 1;
                if matches!(self.end, End::After(n) if index > n) {
                    return out;
                }
                if date > until {
                    return out;
                }
                if date >= from {
                    out.push(date);
                }
            }
        }
        out
    }

    /// The first occurrence strictly after `after`.
    pub fn next_occurrence(self, start: NaiveDate, after: NaiveDate) -> Option<NaiveDate> {
        let horizon = shift(after, i64::from(self.interval.max(1)) * 400 + 1)?;
        self.occurrences(start, shift(after, 1)?, horizon)
            .first()
            .copied()
    }

    /// The `k`-th group of the rule (day, week, month or year `k`), as dates.
    fn group(self, start: NaiveDate, k: u32) -> Vec<NaiveDate> {
        let interval = u64::from(self.interval.max(1));
        let step = k as u64 * interval;
        match self.freq {
            Freq::Daily => shift(start, step as i64).into_iter().collect(),
            Freq::Weekly => {
                let Some(week_start) = shift(start, -(Weekday::of(start).index() as i64)) else {
                    return Vec::new();
                };
                let Some(base) = shift(week_start, (step * 7) as i64) else {
                    return Vec::new();
                };
                self.weekdays_on(start)
                    .into_iter()
                    .filter_map(|d| shift(base, d.index() as i64))
                    .collect()
            }
            Freq::Monthly => {
                let months =
                    i64::from(start.year()) * 12 + i64::from(start.month()) - 1 + step as i64;
                if months < 0 {
                    return Vec::new();
                }
                let (Ok(year), month) = (i32::try_from(months / 12), (months % 12 + 1) as u32)
                else {
                    return Vec::new();
                };
                let day = start.day().min(days_in_month(year, month));
                NaiveDate::from_ymd_opt(year, month, day)
                    .into_iter()
                    .collect()
            }
            Freq::Yearly if self.lunar => {
                lunar::same_lunar_date_in_year(start, step.min(u64::from(u32::MAX)) as u32)
                    .into_iter()
                    .collect()
            }
            Freq::Yearly => {
                let Ok(year) = i32::try_from(i64::from(start.year()) + step as i64) else {
                    return Vec::new();
                };
                let day = start.day().min(days_in_month(year, start.month()));
                NaiveDate::from_ymd_opt(year, start.month(), day)
                    .into_iter()
                    .collect()
            }
        }
    }

    /// Weekdays a weekly rule falls on; empty means "same as the start".
    fn weekdays_on(self, start: NaiveDate) -> Vec<Weekday> {
        if self.weekdays.is_empty() {
            vec![Weekday::of(start)]
        } else {
            self.weekdays.iter().collect()
        }
    }

    /// A short Chinese description for the editor, e.g. "每 2 周 周一、周三".
    pub fn describe(self, start: NaiveDate) -> String {
        let n = self.interval.max(1);
        let every = |unit: &str| {
            if n == 1 {
                format!("每{unit}")
            } else {
                format!("每 {n} {unit}")
            }
        };
        let mut text = match self.freq {
            Freq::Daily => every("天"),
            Freq::Weekly => match self.weekdays {
                Weekdays::NONE => every("周"),
                Weekdays::ALL => "每天".to_string(),
                Weekdays::WORKDAYS => "工作日".to_string(),
                Weekdays::WEEKEND => "周末".to_string(),
                days => {
                    let names: Vec<&str> = days.iter().map(|d| d.zh()).collect();
                    format!("{} {}", every("周"), names.join("、"))
                }
            },
            Freq::Monthly => {
                let text = if n == 1 {
                    "每月".to_string()
                } else {
                    format!("每 {n} 个月")
                };
                format!("{text} {} 号", start.day())
            }
            Freq::Yearly if self.lunar => {
                let lunar = lunar::lunar_of(start);
                let month = lunar
                    .and_then(|l| lunar::month_name(l.month, l.leap))
                    .unwrap_or("");
                let day = lunar.and_then(|l| lunar::day_name(l.day)).unwrap_or("");
                format!("{}农历{month}{day}", every("年"))
            }
            Freq::Yearly => format!("{} {} 月 {} 日", every("年"), start.month(), start.day()),
        };
        match self.end {
            End::Never => {}
            End::On(last) => text.push_str(&format!("，{} 月 {} 日止", last.month(), last.day())),
            End::After(count) => text.push_str(&format!("，共 {count} 次")),
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn days(list: &[Weekday]) -> Weekdays {
        Weekdays::new(list)
    }

    /// Dates of `rule` for a chain starting at `start`, through the end of 2026.
    fn through_2026(rule: RepeatRule, start: NaiveDate) -> Vec<NaiveDate> {
        rule.normalized().occurrences(start, start, d(2026, 12, 31))
    }

    #[test]
    fn daily() {
        let rule = RepeatRule::new(Freq::Daily);
        assert_eq!(
            rule.occurrences(d(2026, 1, 1), d(2026, 1, 1), d(2026, 1, 5)),
            vec![
                d(2026, 1, 1),
                d(2026, 1, 2),
                d(2026, 1, 3),
                d(2026, 1, 4),
                d(2026, 1, 5)
            ]
        );
        // The window can start later than the chain.
        assert_eq!(
            rule.occurrences(d(2026, 1, 1), d(2026, 1, 10), d(2026, 1, 12)),
            vec![d(2026, 1, 10), d(2026, 1, 11), d(2026, 1, 12)]
        );
    }

    #[test]
    fn every_n_days() {
        let rule = RepeatRule {
            interval: 2,
            ..RepeatRule::new(Freq::Daily)
        };
        assert_eq!(
            rule.occurrences(d(2026, 1, 1), d(2026, 1, 1), d(2026, 1, 7)),
            vec![d(2026, 1, 1), d(2026, 1, 3), d(2026, 1, 5), d(2026, 1, 7)]
        );
    }

    #[test]
    fn weekly_skips_days_before_the_start() {
        // 2026-01-07 is a Wednesday; the Monday of that week is before the chain starts.
        let rule = RepeatRule::weekly(days(&[Weekday::Fri, Weekday::Mon, Weekday::Wed]));
        assert_eq!(
            rule.occurrences(d(2026, 1, 7), d(2026, 1, 7), d(2026, 1, 20)),
            vec![
                d(2026, 1, 7),
                d(2026, 1, 9),
                d(2026, 1, 12),
                d(2026, 1, 14),
                d(2026, 1, 16),
                d(2026, 1, 19)
            ]
        );
    }

    #[test]
    fn weekly_without_weekdays_uses_the_start_weekday() {
        let rule = RepeatRule::new(Freq::Weekly);
        assert_eq!(
            rule.occurrences(d(2026, 1, 7), d(2026, 1, 7), d(2026, 1, 25)),
            vec![d(2026, 1, 7), d(2026, 1, 14), d(2026, 1, 21)]
        );
    }

    #[test]
    fn every_n_weeks() {
        let rule = RepeatRule {
            interval: 2,
            ..RepeatRule::weekly(days(&[Weekday::Mon, Weekday::Fri]))
        };
        assert_eq!(
            rule.occurrences(d(2026, 1, 5), d(2026, 1, 5), d(2026, 1, 26)),
            vec![d(2026, 1, 5), d(2026, 1, 9), d(2026, 1, 19), d(2026, 1, 23)]
        );
    }

    #[test]
    fn monthly_clamps_to_short_months() {
        let rule = RepeatRule::new(Freq::Monthly);
        assert_eq!(
            rule.occurrences(d(2026, 1, 31), d(2026, 1, 31), d(2026, 5, 1)),
            vec![
                d(2026, 1, 31),
                d(2026, 2, 28),
                d(2026, 3, 31),
                d(2026, 4, 30)
            ]
        );
        let every3 = RepeatRule {
            interval: 3,
            ..rule
        };
        assert_eq!(
            every3.occurrences(d(2026, 11, 30), d(2026, 11, 30), d(2027, 6, 1)),
            vec![d(2026, 11, 30), d(2027, 2, 28), d(2027, 5, 30)]
        );
    }

    #[test]
    fn yearly_handles_leap_day() {
        let rule = RepeatRule::new(Freq::Yearly);
        assert_eq!(
            rule.occurrences(d(2024, 2, 29), d(2024, 2, 29), d(2028, 12, 31)),
            vec![
                d(2024, 2, 29),
                d(2025, 2, 28),
                d(2026, 2, 28),
                d(2027, 2, 28),
                d(2028, 2, 29)
            ]
        );
    }

    #[test]
    fn yearly_lunar_follows_the_lunar_date() {
        let rule = RepeatRule {
            lunar: true,
            ..RepeatRule::new(Freq::Yearly)
        };
        assert_eq!(
            rule.occurrences(d(2024, 9, 17), d(2025, 1, 1), d(2027, 12, 31)),
            vec![d(2025, 10, 6), d(2026, 9, 25), d(2027, 9, 15)]
        );
    }

    #[test]
    fn end_conditions() {
        let start = d(2026, 1, 1);
        let after3 = RepeatRule {
            end: End::After(3),
            ..RepeatRule::new(Freq::Daily)
        };
        assert_eq!(
            through_2026(after3, start),
            vec![d(2026, 1, 1), d(2026, 1, 2), d(2026, 1, 3)]
        );
        // The count starts at the chain start, not at the window.
        assert_eq!(
            after3.occurrences(start, d(2026, 1, 2), d(2026, 1, 10)),
            vec![d(2026, 1, 2), d(2026, 1, 3)]
        );

        let until = RepeatRule {
            end: End::On(d(2026, 1, 3)),
            ..RepeatRule::new(Freq::Daily)
        };
        assert_eq!(
            through_2026(until, start),
            vec![d(2026, 1, 1), d(2026, 1, 2), d(2026, 1, 3)]
        );
    }

    #[test]
    fn degenerate_windows() {
        let rule = RepeatRule::new(Freq::Daily);
        assert!(
            rule.occurrences(d(2026, 1, 10), d(2026, 1, 1), d(2026, 1, 5))
                .is_empty(),
            "window before start"
        );
        assert_eq!(
            rule.occurrences(d(2026, 1, 1), d(2026, 1, 1), d(2026, 1, 1)),
            vec![d(2026, 1, 1)]
        );
    }

    #[test]
    fn next_occurrence() {
        let daily = RepeatRule::new(Freq::Daily);
        assert_eq!(
            daily.next_occurrence(d(2026, 1, 1), d(2026, 1, 1)),
            Some(d(2026, 1, 2))
        );
        let weekly = RepeatRule::weekly(days(&[Weekday::Mon]));
        assert_eq!(
            weekly.next_occurrence(d(2026, 1, 5), d(2026, 1, 8)),
            Some(d(2026, 1, 12))
        );
        let ended = RepeatRule {
            end: End::After(1),
            ..daily
        };
        assert_eq!(ended.next_occurrence(d(2026, 1, 1), d(2026, 1, 1)), None);
    }

    #[test]
    fn descriptions() {
        let start = d(2026, 3, 15);
        assert_eq!(RepeatRule::new(Freq::Daily).describe(start), "每天");
        assert_eq!(
            RepeatRule {
                interval: 3,
                ..RepeatRule::new(Freq::Daily)
            }
            .describe(start),
            "每 3 天"
        );
        assert_eq!(
            RepeatRule::weekly(Weekdays::WORKDAYS).describe(start),
            "工作日"
        );
        assert_eq!(RepeatRule::weekly(Weekdays::ALL).describe(start), "每天");
        assert_eq!(
            RepeatRule::weekly(Weekdays::WEEKEND).describe(start),
            "周末"
        );
        assert_eq!(
            RepeatRule::weekly(days(&[Weekday::Wed, Weekday::Mon])).describe(start),
            "每周 周一、周三"
        );
        assert_eq!(RepeatRule::new(Freq::Weekly).describe(start), "每周");
        assert_eq!(RepeatRule::new(Freq::Monthly).describe(start), "每月 15 号");
        assert_eq!(
            RepeatRule::new(Freq::Yearly).describe(start),
            "每年 3 月 15 日"
        );
        assert_eq!(
            RepeatRule {
                lunar: true,
                ..RepeatRule::new(Freq::Yearly)
            }
            .describe(d(2024, 9, 17)),
            "每年农历八月十五"
        );
        let ended = RepeatRule {
            end: End::On(d(2026, 6, 1)),
            ..RepeatRule::new(Freq::Daily)
        };
        assert_eq!(ended.describe(start), "每天，6 月 1 日止");
        assert_eq!(
            RepeatRule {
                end: End::After(5),
                ..RepeatRule::new(Freq::Daily)
            }
            .describe(start),
            "每天，共 5 次"
        );
    }

    #[test]
    fn normalize_repairs_bad_input() {
        let rule = RepeatRule {
            interval: 0,
            weekdays: days(&[Weekday::Fri]),
            lunar: true,
            ..RepeatRule::new(Freq::Weekly)
        };
        let rule = rule.normalized();
        assert_eq!(rule.interval, 1);
        assert_eq!(rule.weekdays, days(&[Weekday::Fri]));
        assert!(!rule.lunar, "lunar only applies to yearly rules");
        let daily = RepeatRule {
            weekdays: days(&[Weekday::Mon]),
            ..RepeatRule::new(Freq::Daily)
        };
        assert_eq!(
            daily.normalized().weekdays,
            Weekdays::NONE,
            "weekdays dropped outside weekly rules"
        );
        assert_eq!(
            RepeatRule {
                interval: 3,
                ..RepeatRule::new(Freq::Monthly)
            }
            .describe(start_of_month()),
            "每 3 个月 15 号"
        );
    }

    fn start_of_month() -> NaiveDate {
        d(2026, 3, 15)
    }

    #[test]
    fn weekdays_round_trip_through_json() {
        let set = days(&[Weekday::Sun, Weekday::Tue, Weekday::Thu]);
        let json = serde_json::to_string(&set).unwrap();
        assert_eq!(json, r#"["tue","thu","sun"]"#, "stored Monday-first");
        assert_eq!(serde_json::from_str::<Weekdays>(&json).unwrap(), set);
        assert_eq!(
            serde_json::from_str::<Weekdays>(r#"["fri","mon"]"#).unwrap(),
            days(&[Weekday::Mon, Weekday::Fri])
        );
        assert!(serde_json::from_str::<Weekdays>(r#"["someday"]"#).is_err());
        assert_eq!(set.len(), 3);
        assert!(set.contains(Weekday::Tue) && !set.contains(Weekday::Mon));
        assert!(Weekdays::NONE.is_empty());
    }
}
