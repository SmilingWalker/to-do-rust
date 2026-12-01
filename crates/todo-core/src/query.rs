//! Read-only views over the store: what each window lists, the month grid,
//! and reminder / countdown scheduling.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};

use crate::{
    holiday,
    id::Id,
    model::*,
    store::{by_display, Date, Store},
    text, Weekday,
};

/// A top-level todo together with its sub-todos, ready to render.
#[derive(Debug, Clone)]
pub struct TodoGroup<'a> {
    pub todo: &'a Todo,
    pub children: Vec<&'a Todo>,
}

/// A group with the day it belongs to; used by the "all unfinished" view.
#[derive(Debug, Clone)]
pub struct DatedGroup<'a> {
    pub date: Option<Date>,
    pub group: TodoGroup<'a>,
}

/// How many todos a day holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaySummary {
    pub total: usize,
    pub done: usize,
}

impl DaySummary {
    pub fn open(&self) -> usize {
        self.total - self.done
    }
}

/// One cell of the month grid.
#[derive(Debug, Clone, Copy)]
pub struct CalendarCell {
    /// `None` for padding cells outside the month.
    pub date: Option<Date>,
    pub summary: DaySummary,
    /// Holiday or festival on this day.
    pub info: Option<holiday::DayInfo>,
    pub lunar: Option<&'static str>,
}

/// Which list a window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    /// One day.
    #[default]
    Day,
    /// Every open todo, grouped by day.
    AllOpen,
    /// Todos without a date.
    Inbox,
}

fn last_day_of_month(year: i32, month: u32) -> u32 {
    let (y, m) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let next = NaiveDate::from_ymd_opt(y, m, 1).expect("valid month");
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("valid month");
    (next - first).num_days() as u32
}

impl CountdownRepeat {
    /// Whether a countdown fires on this date.
    pub fn matches(&self, date: Date) -> bool {
        match self {
            CountdownRepeat::Daily => true,
            CountdownRepeat::Weekly { weekdays } => {
                weekdays.is_empty() || weekdays.contains(Weekday::of(date))
            }
            CountdownRepeat::Monthly { day } => {
                let last = last_day_of_month(date.year(), date.month());
                if *day == 0 || u32::from(*day) > last {
                    last == date.day()
                } else {
                    date.day() == u32::from(*day)
                }
            }
        }
    }
}

impl Countdown {
    /// The most recent moment at or before `now` at which this countdown fired.
    /// Used to notice "it just rang" without firing twice for the same moment.
    pub fn latest_at_or_before(&self, now: DateTime<Local>) -> Option<DateTime<Local>> {
        let today = now.date_naive();
        (0..=400).find_map(|back| {
            let date = today - Duration::days(back);
            if !self.repeat.matches(date) {
                return None;
            }
            let at = Local
                .from_local_datetime(&date.and_time(self.time))
                .latest()?;
            (at <= now).then_some(at)
        })
    }

    /// The next moment in the future at which this countdown fires.
    pub fn next_occurrence(&self, now: DateTime<Local>) -> Option<DateTime<Local>> {
        let today = now.date_naive();
        (0..=400).find_map(|offset| {
            let date = today + Duration::days(offset);
            if !self.repeat.matches(date) {
                return None;
            }
            let at = Local
                .from_local_datetime(&date.and_time(self.time))
                .earliest()?;
            (at > now).then_some(at)
        })
    }

    /// Short text such as "每日 18:00" or "每周 周一、周五 09:30".
    pub fn describe(&self) -> String {
        let time = self.time.format("%H:%M").to_string();
        match self.repeat {
            CountdownRepeat::Daily => format!("每日 {time}"),
            CountdownRepeat::Weekly { weekdays } => {
                let names: Vec<&str> = weekdays.iter().map(|d| d.zh()).collect();
                format!("每周 {} {time}", names.join("、"))
            }
            CountdownRepeat::Monthly { day: 0 } => format!("每月最后一天 {time}"),
            CountdownRepeat::Monthly { day } => format!("每月 {day} 日 {time}"),
        }
    }
}

/// "19小时23分钟", or "1天19小时" once a day or more is left.
pub fn remaining_label(left: Duration) -> String {
    let minutes = left.num_minutes().max(0);
    let (days, hours, mins) = (minutes / 1440, minutes % 1440 / 60, minutes % 60);
    if days > 0 {
        format!("{days}天{hours}小时")
    } else if hours > 0 {
        format!("{hours}小时{mins}分钟")
    } else {
        format!("{mins}分钟")
    }
}

/// How long until the next enabled countdown fires, with that countdown.
pub fn next_countdown<'a>(
    countdowns: &[&'a Countdown],
    now: DateTime<Local>,
) -> Option<(&'a Countdown, Duration)> {
    countdowns
        .iter()
        .filter(|c| c.enabled)
        .filter_map(|c| c.next_occurrence(now).map(|at| (*c, at - now)))
        .min_by_key(|(_, left)| *left)
}

impl Store {
    pub fn group_of<'a>(&'a self, todo: &'a Todo) -> TodoGroup<'a> {
        TodoGroup {
            todo,
            children: self.children(todo.id),
        }
    }

    /// Alive top-level todos on a day (`None` = inbox), in display order.
    pub fn top_level_on(&self, date: Option<Date>) -> Vec<&Todo> {
        let mut v: Vec<&Todo> = self
            .todos
            .iter()
            .filter(|t| t.is_alive() && t.parent_id.is_none() && t.date == date)
            .collect();
        v.sort_by(|a, b| by_display(a, b));
        v
    }

    /// The todos of one day with their sub-todos.
    pub fn day_view(&self, day: Date) -> Vec<TodoGroup<'_>> {
        self.top_level_on(Some(day))
            .into_iter()
            .map(|t| self.group_of(t))
            .collect()
    }

    pub fn inbox_view(&self) -> Vec<TodoGroup<'_>> {
        self.top_level_on(None)
            .into_iter()
            .map(|t| self.group_of(t))
            .collect()
    }

    /// Every open top-level todo: overdue days first (oldest first), then
    /// today and future days, then the inbox.
    pub fn all_open(&self, today: Date) -> Vec<DatedGroup<'_>> {
        let mut groups: Vec<DatedGroup<'_>> = self
            .todos
            .iter()
            .filter(|t| t.is_alive() && !t.done && t.parent_id.is_none())
            .map(|t| DatedGroup {
                date: t.date,
                group: self.group_of(t),
            })
            .collect();
        groups.sort_by(|a, b| {
            let rank = |date: Option<Date>| match date {
                Some(d) if d < today => 0,
                Some(_) => 1,
                None => 2,
            };
            rank(a.date)
                .cmp(&rank(b.date))
                .then(a.date.cmp(&b.date))
                .then_with(|| by_display(a.group.todo, b.group.todo))
        });
        groups
    }

    /// Todos on a day, including sub-todos, for the float window and the overview.
    pub fn todos_on(&self, day: Date) -> Vec<&Todo> {
        self.day_view(day)
            .into_iter()
            .flat_map(|g| std::iter::once(g.todo).chain(g.children))
            .collect()
    }

    pub fn day_summary(&self, day: Date) -> DaySummary {
        self.top_level_on(Some(day))
            .into_iter()
            .fold(DaySummary::default(), |mut s, t| {
                s.total += 1;
                s.done += usize::from(t.done);
                s
            })
    }

    /// Days between `from` and `until` (inclusive) that hold todos.
    pub fn days_in_range(&self, from: Date, until: Date) -> Vec<(Date, Vec<TodoGroup<'_>>)> {
        let mut days: Vec<(Date, Vec<TodoGroup<'_>>)> = Vec::new();
        let mut day = from;
        while day <= until {
            let groups = self.day_view(day);
            if !groups.is_empty() {
                days.push((day, groups));
            }
            day += Duration::days(1);
        }
        days
    }

    /// A 6x7 month grid starting on `first_weekday`, including leading and
    /// trailing days of the neighbouring months.
    pub fn month_grid(&self, year: i32, month: u32, first_weekday: Weekday) -> Vec<CalendarCell> {
        let first = NaiveDate::from_ymd_opt(year, month, 1).expect("valid month");
        let start = text::week_start(first, first_weekday);
        (0..42)
            .map(|i| {
                let date = start + Duration::days(i);
                self.calendar_cell(date)
            })
            .collect()
    }

    pub fn calendar_cell(&self, date: Date) -> CalendarCell {
        CalendarCell {
            date: Some(date),
            summary: self.day_summary(date),
            info: holiday::day_info(date),
            lunar: crate::lunar::lunar_text(date),
        }
    }

    /// Open todos whose reminder time has been reached (today, not done).
    pub fn due_todo_reminders(&self, now: DateTime<Local>) -> Vec<(Id, String)> {
        let (today, time) = (now.date_naive(), now.time());
        self.todos
            .iter()
            .filter(|t| {
                t.is_alive()
                    && !t.done
                    && t.date == Some(today)
                    && t.remind_at.is_some_and(|r| r <= time)
            })
            .map(|t| (t.id, t.title.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveTime, Utc};

    use super::*;
    use crate::store::TodoInput;

    fn d(y: i32, m: u32, day: u32) -> Date {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn local(y: i32, m: u32, day: u32, h: u32, min: u32) -> DateTime<Local> {
        Local
            .from_local_datetime(
                &d(y, m, day).and_time(NaiveTime::from_hms_opt(h, min, 0).unwrap()),
            )
            .unwrap()
    }

    fn countdown(repeat: CountdownRepeat, h: u32, min: u32) -> Countdown {
        let now = Utc::now();
        Countdown {
            id: Id::new(),
            name: "下班".into(),
            repeat,
            time: NaiveTime::from_hms_opt(h, min, 0).unwrap(),
            enabled: true,
            order: 0.0,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        }
    }

    #[test]
    fn daily_countdown_today_then_tomorrow() {
        let c = countdown(CountdownRepeat::Daily, 18, 0);
        assert_eq!(
            c.next_occurrence(local(2026, 11, 30, 10, 0)),
            Some(local(2026, 11, 30, 18, 0))
        );
        assert_eq!(
            c.next_occurrence(local(2026, 11, 30, 18, 0)),
            Some(local(2026, 12, 1, 18, 0))
        );
    }

    #[test]
    fn weekly_countdown_skips_other_days() {
        // 2026-11-30 is a Monday.
        let c = countdown(
            CountdownRepeat::Weekly {
                weekdays: Weekdays::new(&[Weekday::Mon, Weekday::Fri]),
            },
            9,
            0,
        );
        assert_eq!(
            c.next_occurrence(local(2026, 12, 1, 10, 0)),
            Some(local(2026, 12, 4, 9, 0)),
            "Tue → Fri"
        );
        assert_eq!(
            c.next_occurrence(local(2026, 11, 30, 10, 0)),
            Some(local(2026, 12, 4, 9, 0)),
            "Mon after time → Fri"
        );
        assert_eq!(
            c.next_occurrence(local(2026, 12, 3, 10, 0)),
            Some(local(2026, 12, 4, 9, 0))
        );
    }

    #[test]
    fn monthly_countdown_clamps_day() {
        let c = countdown(CountdownRepeat::Monthly { day: 31 }, 9, 0);
        assert_eq!(
            c.next_occurrence(local(2026, 1, 5, 10, 0)),
            Some(local(2026, 1, 31, 9, 0))
        );
        assert_eq!(
            c.next_occurrence(local(2026, 2, 5, 10, 0)),
            Some(local(2026, 2, 28, 9, 0))
        );
        let last = countdown(CountdownRepeat::Monthly { day: 0 }, 9, 0);
        assert_eq!(
            last.next_occurrence(local(2024, 2, 1, 10, 0)),
            Some(local(2024, 2, 29, 9, 0))
        );
    }

    #[test]
    fn latest_occurrence_at_or_before_now() {
        let c = countdown(CountdownRepeat::Daily, 18, 0);
        assert_eq!(
            c.latest_at_or_before(local(2026, 11, 30, 19, 0)),
            Some(local(2026, 11, 30, 18, 0)),
            "earlier today"
        );
        assert_eq!(
            c.latest_at_or_before(local(2026, 11, 30, 18, 0)),
            Some(local(2026, 11, 30, 18, 0)),
            "exactly now"
        );
        assert_eq!(
            c.latest_at_or_before(local(2026, 11, 30, 9, 0)),
            Some(local(2026, 11, 29, 18, 0)),
            "still yesterday's"
        );
        let mondays = countdown(
            CountdownRepeat::Weekly {
                weekdays: Weekdays::new(&[Weekday::Mon]),
            },
            9,
            0,
        );
        // 2026-11-30 is a Monday: at 08:00 the latest one is a week old.
        assert_eq!(
            mondays.latest_at_or_before(local(2026, 11, 30, 8, 0)),
            Some(local(2026, 11, 23, 9, 0))
        );
        assert_eq!(
            mondays.latest_at_or_before(local(2026, 11, 30, 9, 0)),
            Some(local(2026, 11, 30, 9, 0))
        );
    }

    #[test]
    fn countdown_descriptions() {
        assert_eq!(
            countdown(CountdownRepeat::Daily, 18, 5).describe(),
            "每日 18:05"
        );
        assert_eq!(
            countdown(
                CountdownRepeat::Weekly {
                    weekdays: Weekdays::new(&[Weekday::Fri, Weekday::Mon])
                },
                9,
                30
            )
            .describe(),
            "每周 周一、周五 09:30"
        );
        assert_eq!(
            countdown(CountdownRepeat::Monthly { day: 15 }, 9, 0).describe(),
            "每月 15 日 09:00"
        );
    }

    #[test]
    fn remaining_labels() {
        let h = Duration::hours;
        assert_eq!(
            remaining_label(h(19) + Duration::minutes(23)),
            "19小时23分钟"
        );
        assert_eq!(remaining_label(h(43)), "1天19小时");
        assert_eq!(remaining_label(Duration::minutes(5)), "5分钟");
        assert_eq!(remaining_label(-Duration::minutes(5)), "0分钟");
    }

    #[test]
    fn next_countdown_picks_the_soonest() {
        let a = countdown(CountdownRepeat::Daily, 18, 0);
        let b = countdown(CountdownRepeat::Daily, 12, 0);
        let mut disabled = countdown(CountdownRepeat::Daily, 11, 0);
        disabled.enabled = false;
        let (c, left) = next_countdown(&[&a, &b, &disabled], local(2026, 11, 30, 10, 0)).unwrap();
        assert_eq!(c.time, b.time);
        assert_eq!(left, Duration::hours(2));
    }

    #[test]
    fn views_split_by_day_and_list_open_todos() {
        let mut s = Store::new();
        let now = Utc::now();
        let today = d(2026, 11, 30);
        let done = s.add_todo(
            TodoInput {
                title: "已完成".into(),
                date: Some(today),
                ..Default::default()
            },
            now,
        );
        s.set_done(done, true, today, now).unwrap();
        let open = s.add_todo(
            TodoInput {
                title: "未完成".into(),
                date: Some(today),
                ..Default::default()
            },
            now,
        );
        let child = s.add_todo(
            TodoInput {
                title: "子待办".into(),
                parent_id: Some(open),
                ..Default::default()
            },
            now,
        );
        let inbox = s.add_todo(
            TodoInput {
                title: "收集箱".into(),
                ..Default::default()
            },
            now,
        );
        let old = s.add_todo(
            TodoInput {
                title: "过期".into(),
                date: Some(d(2026, 11, 20)),
                ..Default::default()
            },
            now,
        );

        let day = s.day_view(today);
        assert_eq!(
            day.iter()
                .map(|g| g.todo.title.as_str())
                .collect::<Vec<_>>(),
            ["未完成", "已完成"],
            "open before done"
        );
        assert_eq!(day[0].children.len(), 1);
        assert_eq!(day[0].children[0].id, child);
        assert_eq!(
            s.get(child).unwrap().date,
            Some(today),
            "children share the parent's day"
        );

        assert_eq!(s.day_summary(today), DaySummary { total: 2, done: 1 });
        assert_eq!(s.top_level_on(None).len(), 1);
        assert_eq!(s.get(inbox).unwrap().date, None);

        let all: Vec<_> = s
            .all_open(today)
            .iter()
            .map(|g| (g.date, g.group.todo.id))
            .collect();
        assert_eq!(
            all,
            vec![
                (Some(d(2026, 11, 20)), old),
                (Some(today), open),
                (None, inbox)
            ],
            "overdue, today, inbox"
        );
    }

    #[test]
    fn month_grid_is_six_weeks_with_context_days() {
        let s = Store::new();
        let cells = s.month_grid(2026, 11, Weekday::Mon);
        assert_eq!(cells.len(), 42);
        assert_eq!(
            cells[0].date,
            Some(d(2026, 10, 26)),
            "Nov 1 2026 is a Sunday, so the grid starts the Monday before"
        );
        assert_eq!(cells[35].date, Some(d(2026, 11, 30)));
        // Day info travels with the cell: 2027-01-01 is New Year's Day, a Friday, inside the grid of January.
        let jan = s.month_grid(2027, 1, Weekday::Mon);
        let new_year = jan.iter().find(|c| c.date == Some(d(2027, 1, 1))).unwrap();
        assert_eq!(new_year.info.map(|i| i.off), Some(Some(true)));
    }

    #[test]
    fn reminders_fire_once_time_is_reached() {
        let mut s = Store::new();
        let now = Utc::now();
        let id = s.add_todo(
            TodoInput {
                title: "开会".into(),
                date: Some(d(2026, 11, 30)),
                remind_at: Some(NaiveTime::from_hms_opt(9, 0, 0).unwrap()),
                ..Default::default()
            },
            now,
        );
        s.add_todo(
            TodoInput {
                title: "稍后".into(),
                date: Some(d(2026, 11, 30)),
                remind_at: Some(NaiveTime::from_hms_opt(15, 0, 0).unwrap()),
                ..Default::default()
            },
            now,
        );
        assert!(s.due_todo_reminders(local(2026, 11, 30, 8, 59)).is_empty());
        let due = s.due_todo_reminders(local(2026, 11, 30, 9, 0));
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].0, id);
        assert_eq!(
            s.due_todo_reminders(local(2026, 12, 1, 9, 0)).len(),
            0,
            "not on other days"
        );
    }
}
