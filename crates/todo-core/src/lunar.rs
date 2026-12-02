//! Chinese lunar calendar helpers, on top of `chinese-lunisolar-calendar`.

use chinese_lunisolar_calendar::{ChineseVariant, LunarDay, LunarMonth, LunisolarDate};
use chrono::{Duration, NaiveDate};

/// A lunar month/day, independent of the year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LunarDate {
    /// 1–12.
    pub month: u8,
    pub leap: bool,
    /// 1–30.
    pub day: u8,
}

pub fn lunar_of(date: NaiveDate) -> Option<LunarDate> {
    let full = LunisolarDate::from_date(date).ok()?;
    let month = full.to_lunar_month();
    Some(LunarDate {
        month: month.to_u8(),
        leap: month.is_leap_month(),
        day: full.to_lunar_day().to_u8(),
    })
}

pub fn month_name(month: u8, leap: bool) -> Option<&'static str> {
    LunarMonth::from_u8_with_leap(month, leap)
        .ok()
        .map(|m| m.to_str(ChineseVariant::Simple))
}

pub fn day_name(day: u8) -> Option<&'static str> {
    LunarDay::from_u8(day).ok().map(|d| d.to_str())
}

/// The text a calendar shows under a date: the month name on the first day of
/// a lunar month ("九月"), otherwise the day name ("十八").
pub fn lunar_text(date: NaiveDate) -> Option<&'static str> {
    let lunar = lunar_of(date)?;
    if lunar.day == 1 {
        month_name(lunar.month, lunar.leap)
    } else {
        day_name(lunar.day)
    }
}

/// Month and day of the lunar calendar, e.g. "正月初一".
pub fn full_text(date: NaiveDate) -> Option<String> {
    let lunar = lunar_of(date)?;
    Some(format!(
        "{}{}",
        month_name(lunar.month, lunar.leap)?,
        day_name(lunar.day)?
    ))
}

/// "二〇二四乙巳、蛇年" style zodiac name for the lunar year the date belongs to.
pub fn zodiac(date: NaiveDate) -> Option<&'static str> {
    LunisolarDate::from_date(date)
        .ok()
        .map(|d| d.to_lunar_year().to_zodiac().to_str(ChineseVariant::Simple))
}

/// Traditional festival on this lunar date, if any.
pub fn festival(date: NaiveDate) -> Option<&'static str> {
    let lunar = lunar_of(date)?;
    if lunar.leap {
        return None;
    }
    let name = match (lunar.month, lunar.day) {
        (1, 1) => "春节",
        (1, 15) => "元宵节",
        (2, 2) => "龙抬头",
        (5, 5) => "端午节",
        (7, 7) => "七夕节",
        (7, 15) => "中元节",
        (8, 15) => "中秋节",
        (9, 9) => "重阳节",
        (12, 8) => "腊八节",
        (12, 23) => "小年",
        (12, _)
            if lunar_of(date + Duration::days(1)).is_some_and(|n| n.month == 1 && n.day == 1) =>
        {
            "除夕"
        }
        _ => return None,
    };
    Some(name)
}

/// The date `years_later` lunar years on that carries the same lunar month and
/// day as `origin` (birthdays). Leap months map onto the regular month and day
/// 30 falls back to the last day of a short month.
pub fn same_lunar_date_in_year(origin: NaiveDate, years_later: u32) -> Option<NaiveDate> {
    let full = LunisolarDate::from_date(origin).ok()?;
    let lunar_year = full
        .to_solar_year()
        .to_u16()
        .checked_add(years_later as u16)?;
    let month = full.to_lunar_month().to_u8();
    let day = full.to_lunar_day().to_u8();
    let in_year = |d: u8| {
        LunisolarDate::from_ymd(lunar_year, month, false, d)
            .ok()
            .map(|x| x.to_naive_date())
    };
    in_year(day).or_else(|| (day > 1).then(|| in_year(day - 1)).flatten())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lunar(y: i32, m: u32, d: u32) -> LunarDate {
        lunar_of(NaiveDate::from_ymd_opt(y, m, d).unwrap()).unwrap()
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn full_text_names_month_and_day() {
        assert_eq!(full_text(date(2024, 2, 10)).as_deref(), Some("正月初一"));
        assert_eq!(full_text(date(2024, 2, 11)).as_deref(), Some("正月初二"));
    }

    #[test]
    fn known_lunar_new_years() {
        assert_eq!(
            lunar(2024, 2, 10),
            LunarDate {
                month: 1,
                leap: false,
                day: 1
            }
        );
        assert_eq!(
            lunar(2025, 1, 29),
            LunarDate {
                month: 1,
                leap: false,
                day: 1
            }
        );
        assert_eq!(
            lunar(2026, 2, 17),
            LunarDate {
                month: 1,
                leap: false,
                day: 1
            }
        );
        assert_eq!(
            lunar(2027, 2, 6),
            LunarDate {
                month: 1,
                leap: false,
                day: 1
            }
        );
        // The day before is the last of the twelfth month.
        assert_eq!(lunar(2026, 2, 16).month, 12);
    }

    #[test]
    fn known_mid_autumn_and_dragon_boat() {
        assert_eq!(
            lunar(2024, 9, 17),
            LunarDate {
                month: 8,
                leap: false,
                day: 15
            }
        );
        assert_eq!(
            lunar(2025, 10, 6),
            LunarDate {
                month: 8,
                leap: false,
                day: 15
            }
        );
        assert_eq!(
            lunar(2026, 9, 25),
            LunarDate {
                month: 8,
                leap: false,
                day: 15
            }
        );
        assert_eq!(
            lunar(2026, 6, 19),
            LunarDate {
                month: 5,
                leap: false,
                day: 5
            }
        );
        assert_eq!(
            lunar(2025, 5, 31),
            LunarDate {
                month: 5,
                leap: false,
                day: 5
            }
        );
    }

    #[test]
    fn leap_month_is_flagged() {
        // 2023 had a leap second month starting on March 22.
        assert_eq!(
            lunar(2023, 3, 22),
            LunarDate {
                month: 2,
                leap: true,
                day: 1
            }
        );
        assert_eq!(
            lunar(2023, 3, 21),
            LunarDate {
                month: 2,
                leap: false,
                day: 30
            }
        );
    }

    #[test]
    fn text_forms() {
        // 2024-09-17 is the Mid-Autumn Festival (八月十五); the next lunar month starts on Oct 3.
        assert_eq!(lunar_text(date(2024, 9, 17)), Some("十五"));
        assert_eq!(
            lunar_text(date(2024, 10, 3)),
            Some("九月"),
            "first day of a month shows the month name"
        );
        assert_eq!(lunar_text(date(2025, 1, 29)), Some("正月"));
        assert_eq!(lunar_text(date(2025, 2, 12)), Some("十五"), "元宵节");
        assert_eq!(month_name(12, false), Some("腊月"));
        assert_eq!(month_name(2, true), Some("闰二月"));
        assert_eq!(day_name(20), Some("二十"));
        assert_eq!(day_name(30), Some("三十"));
        assert_eq!(day_name(31), None);
    }

    #[test]
    fn festivals() {
        assert_eq!(
            festival(date(2024, 2, 24)),
            Some("元宵节"),
            "正月十五 of 2024"
        );
        assert_eq!(festival(date(2026, 2, 16)), Some("除夕"));
        assert_eq!(festival(date(2024, 9, 17)), Some("中秋节"));
        assert_eq!(festival(date(2026, 6, 19)), Some("端午节"));
        assert_eq!(festival(date(2026, 11, 30)), None);
    }

    #[test]
    fn zodiac_names() {
        assert_eq!(zodiac(date(2024, 6, 1)), Some("龙"));
        assert_eq!(zodiac(date(2025, 6, 1)), Some("蛇"));
        assert_eq!(zodiac(date(2026, 6, 1)), Some("马"));
    }

    #[test]
    fn lunar_birthdays_roll_forward() {
        let new_year_2024 = date(2024, 2, 10);
        assert_eq!(
            same_lunar_date_in_year(new_year_2024, 1),
            Some(date(2025, 1, 29))
        );
        assert_eq!(
            same_lunar_date_in_year(new_year_2024, 2),
            Some(date(2026, 2, 17))
        );
        assert_eq!(
            same_lunar_date_in_year(date(2024, 9, 17), 1),
            Some(date(2025, 10, 6))
        );

        // A leap-month birthday falls on the regular month in later years.
        let next = same_lunar_date_in_year(date(2023, 3, 22), 1).unwrap();
        assert_eq!(
            lunar_of(next),
            Some(LunarDate {
                month: 2,
                leap: false,
                day: 1
            })
        );

        // Day 30 of a month lands on the last day when the month is short.
        let short = same_lunar_date_in_year(date(2023, 3, 21), 1).unwrap();
        let got = lunar_of(short).unwrap();
        assert_eq!(got.month, 2);
        assert!((29..=30).contains(&got.day));
    }

    #[test]
    fn out_of_range_dates_are_none() {
        assert_eq!(lunar_of(date(1800, 1, 1)), None);
        assert_eq!(lunar_of(date(2200, 1, 1)), None);
    }
}
