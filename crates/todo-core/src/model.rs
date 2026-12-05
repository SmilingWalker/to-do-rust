//! Data model. Everything here is plain data that serializes to JSON.

use chrono::{Datelike, NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};

use crate::id::Id;

/// A calendar day (no time zone). Stored and compared as a plain date.
pub type Date = NaiveDate;

/// Preset colors a todo can be marked with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
    Gray,
}

impl Color {
    pub const ALL: [Color; 7] = [
        Color::Red,
        Color::Orange,
        Color::Yellow,
        Color::Green,
        Color::Blue,
        Color::Purple,
        Color::Gray,
    ];

    /// `#rrggbb` as used by the UI and the HTML export.
    pub fn hex(self) -> &'static str {
        match self {
            Color::Red => "#ef4444",
            Color::Orange => "#f97316",
            Color::Yellow => "#eab308",
            Color::Green => "#22c55e",
            Color::Blue => "#3b82f6",
            Color::Purple => "#a855f7",
            Color::Gray => "#9ca3af",
        }
    }

    /// Index into [`Color::ALL`], used to assign tag colors by name.
    pub fn index(self) -> usize {
        Color::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }

    /// A stable color for a tag name, so the same tag looks the same everywhere
    /// without having to store a choice up front.
    pub fn for_tag(name: &str) -> Color {
        let hash: u32 = name.chars().fold(5381u32, |acc, c| {
            acc.wrapping_mul(33).wrapping_add(c as u32)
        });
        Color::ALL[(hash as usize) % Color::ALL.len()]
    }
}

/// Day of week, Monday first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Weekday {
    pub const ALL: [Weekday; 7] = [
        Weekday::Mon,
        Weekday::Tue,
        Weekday::Wed,
        Weekday::Thu,
        Weekday::Fri,
        Weekday::Sat,
        Weekday::Sun,
    ];

    pub fn of(date: Date) -> Weekday {
        match date.weekday() {
            chrono::Weekday::Mon => Weekday::Mon,
            chrono::Weekday::Tue => Weekday::Tue,
            chrono::Weekday::Wed => Weekday::Wed,
            chrono::Weekday::Thu => Weekday::Thu,
            chrono::Weekday::Fri => Weekday::Fri,
            chrono::Weekday::Sat => Weekday::Sat,
            chrono::Weekday::Sun => Weekday::Sun,
        }
    }

    /// Monday = 0 … Sunday = 6.
    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn zh(self) -> &'static str {
        match self {
            Weekday::Mon => "周一",
            Weekday::Tue => "周二",
            Weekday::Wed => "周三",
            Weekday::Thu => "周四",
            Weekday::Fri => "周五",
            Weekday::Sat => "周六",
            Weekday::Sun => "周日",
        }
    }

    /// The day on its own, as on a calendar: 一 … 日.
    pub fn zh_short(self) -> &'static str {
        match self {
            Weekday::Mon => "一",
            Weekday::Tue => "二",
            Weekday::Wed => "三",
            Weekday::Thu => "四",
            Weekday::Fri => "五",
            Weekday::Sat => "六",
            Weekday::Sun => "日",
        }
    }

    /// Lower-case name as stored in JSON.
    pub const fn name(self) -> &'static str {
        match self {
            Weekday::Mon => "mon",
            Weekday::Tue => "tue",
            Weekday::Wed => "wed",
            Weekday::Thu => "thu",
            Weekday::Fri => "fri",
            Weekday::Sat => "sat",
            Weekday::Sun => "sun",
        }
    }

    pub fn parse(name: &str) -> Option<Weekday> {
        Weekday::ALL.into_iter().find(|d| d.name() == name)
    }
}

/// A set of weekdays stored as a bitmask (Monday = bit 0 … Sunday = bit 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Weekdays(u8);

impl Weekdays {
    pub const NONE: Weekdays = Weekdays(0);
    pub const ALL: Weekdays = Weekdays(0b111_1111);
    pub const WORKDAYS: Weekdays = Weekdays(0b001_1111);
    pub const WEEKEND: Weekdays = Weekdays(0b110_0000);

    pub fn new(days: &[Weekday]) -> Self {
        days.iter().fold(Self::NONE, |set, &day| set.with(day))
    }

    pub const fn with(self, day: Weekday) -> Self {
        Weekdays(self.0 | (1 << day.index() as u8))
    }

    pub const fn without(self, day: Weekday) -> Self {
        Weekdays(self.0 & !(1 << day.index() as u8))
    }

    pub const fn contains(self, day: Weekday) -> bool {
        self.0 & (1 << day.index() as u8) != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    /// Monday through Sunday.
    pub fn iter(self) -> impl Iterator<Item = Weekday> {
        Weekday::ALL
            .into_iter()
            .filter(move |day| self.contains(*day))
    }
}

/// Stored as a list of day names, e.g. `["mon", "wed"]`.
impl Serialize for Weekdays {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter().map(Weekday::name))
    }
}

impl<'de> Deserialize<'de> for Weekdays {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let names = Vec::<String>::deserialize(deserializer)?;
        let mut set = Weekdays::NONE;
        for name in names {
            let day = Weekday::parse(&name)
                .ok_or_else(|| serde::de::Error::custom(format!("unknown weekday {name}")))?;
            set = set.with(day);
        }
        Ok(set)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Freq {
    #[default]
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

/// How a repeating todo ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum End {
    #[default]
    Never,
    On(Date),
    After(u32),
}

/// A recurrence rule.
///
/// Every occurrence becomes its own todo (see [`SeriesRef`]); the rule is kept
/// on each occurrence so later ones can be generated from any survivor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepeatRule {
    pub freq: Freq,
    /// Every N days / weeks / months / years. Always >= 1.
    #[serde(default = "one")]
    pub interval: u16,
    /// Weekly rules only. Empty means "same weekday as the first occurrence".
    #[serde(default)]
    pub weekdays: Weekdays,
    #[serde(default)]
    pub end: End,
    /// Yearly rules only: repeat by the lunar date (birthdays).
    #[serde(default)]
    pub lunar: bool,
}

fn one() -> u16 {
    1
}

impl RepeatRule {
    pub fn new(freq: Freq) -> Self {
        RepeatRule {
            freq,
            interval: 1,
            weekdays: Weekdays::NONE,
            end: End::Never,
            lunar: false,
        }
    }

    pub fn weekly(weekdays: Weekdays) -> Self {
        RepeatRule {
            freq: Freq::Weekly,
            weekdays,
            ..RepeatRule::new(Freq::Weekly)
        }
    }

    /// The rule in a shape that is safe to compare and iterate.
    pub fn normalized(mut self) -> Self {
        self.interval = self.interval.max(1);
        if self.freq != Freq::Weekly {
            self.weekdays = Weekdays::NONE;
        }
        if self.freq != Freq::Yearly {
            self.lunar = false;
        }
        self
    }
}

/// Links a todo to the repeating chain it was generated from.
///
/// `start` is the date of the chain's first occurrence; it is copied into every
/// occurrence so `End::After` counts stay correct even if early ones are deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeriesRef {
    pub series_id: Id,
    pub start: Date,
}

/// One todo. Sub-todos are todos whose `parent_id` points at another todo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub id: Id,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// Due day. `None` means the todo sits in the inbox.
    #[serde(default)]
    pub date: Option<Date>,
    #[serde(default)]
    pub color: Option<Color>,
    #[serde(default)]
    pub done: bool,
    /// Local calendar day the todo was completed on.
    #[serde(default)]
    pub done_on: Option<Date>,
    /// Sort key inside its list. Higher comes later.
    #[serde(default)]
    pub order: f64,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    /// Tombstone time. Deleted todos are kept (hidden) so sync can propagate the deletion.
    #[serde(default)]
    pub deleted_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub parent_id: Option<Id>,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub repeat: Option<RepeatRule>,
    #[serde(default)]
    pub series: Option<SeriesRef>,
    /// Reminder time on the due day.
    #[serde(default)]
    pub remind_at: Option<NaiveTime>,
    /// Per-todo override of the global auto-carry setting.
    #[serde(default)]
    pub auto_carry: Option<bool>,
    /// Original due date, set when the todo was carried over to today.
    #[serde(default)]
    pub carried_from: Option<Date>,
}

impl Todo {
    pub fn is_alive(&self) -> bool {
        self.deleted_at.is_none()
    }

    pub fn is_repeating(&self) -> bool {
        self.series.is_some()
    }
}

/// A board of sticky notes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteList {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub order: f64,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    #[serde(default)]
    pub deleted_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// One sticky note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: Id,
    pub list_id: Id,
    pub text: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub done_on: Option<Date>,
    #[serde(default)]
    pub color: Option<Color>,
    #[serde(default)]
    pub order: f64,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    #[serde(default)]
    pub deleted_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl Note {
    pub fn is_alive(&self) -> bool {
        self.deleted_at.is_none()
    }
}

/// When a countdown fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CountdownRepeat {
    #[default]
    Daily,
    Weekly {
        #[serde(default)]
        weekdays: Weekdays,
    },
    Monthly {
        #[serde(default)]
        day: u8,
    },
}

/// A named moment such as "下班 18:00"; the main window shows the time left
/// until the next one and fires a reminder when it arrives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Countdown {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub repeat: CountdownRepeat,
    pub time: NaiveTime,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub order: f64,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    #[serde(default)]
    pub deleted_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl Countdown {
    pub fn is_alive(&self) -> bool {
        self.deleted_at.is_none()
    }
}

fn yes() -> bool {
    true
}

/// A named tag. Created on demand the first time a `[tag]` is used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TagDef {
    pub name: String,
    pub color: Color,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[cfg(test)]
mod tests {
    use super::Weekday;

    #[test]
    fn short_weekday_is_the_long_one_without_the_prefix() {
        for day in Weekday::ALL {
            assert_eq!(day.zh().strip_prefix('周'), Some(day.zh_short()));
        }
    }
}
