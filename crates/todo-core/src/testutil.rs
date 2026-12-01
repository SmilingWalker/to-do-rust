//! Shared helpers for the unit tests: fixed dates so tests never depend on the clock.

#![cfg(test)]

use chrono::{DateTime, NaiveDate, Utc};

pub fn d(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

/// A timestamp on 2026-11-30, `minutes` after 08:00 UTC.
pub fn at(minutes: u32) -> DateTime<Utc> {
    "2026-11-30T08:00:00Z".parse::<DateTime<Utc>>().unwrap()
        + chrono::Duration::minutes(i64::from(minutes))
}
