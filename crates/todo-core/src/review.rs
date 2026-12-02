//! Looking back on finished work, by the day it was finished.
//!
//! A review covers one week. It counts what was finished each day, lists the
//! todos with their sub-tasks under them, and works out a few figures that say
//! how the week went. The week can also be written out as Markdown, which is
//! what the export and the AI report are made of.

use std::collections::{BTreeMap, HashMap};

use chrono::Local;

use crate::{text, Date, Id, Store, Todo, Weekday};

/// A finished todo in a review. Sub-tasks are listed right under their todo.
#[derive(Debug, Clone, PartialEq)]
pub struct CompletedItem {
    pub todo: Todo,
    /// 0 for a todo, 1 for its sub-task.
    pub depth: usize,
}

/// What got done on one day.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DayReview {
    pub date: Date,
    /// Finished todos, not counting sub-tasks.
    pub count: usize,
    /// Finished todos and sub-tasks, each sub-task following its todo.
    pub items: Vec<CompletedItem>,
}

/// What got done in one week.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Review {
    /// First day of the week.
    pub from: Date,
    /// Last day of the week.
    pub until: Date,
    /// Seven days, first to last.
    pub days: Vec<DayReview>,
    /// Todos added this week, finished or not.
    pub created: usize,
    /// Finished on or before the day it was due.
    pub on_time: usize,
    /// Finished after the day it was due.
    pub late: usize,
    /// Finished sub-tasks.
    pub sub_tasks: usize,
    /// Tags with how many finished todos carry them, the most common first.
    pub tags: Vec<(String, usize)>,
    /// The longest run of days in the week on which something was finished.
    pub longest_streak: usize,
}

impl Review {
    /// Finished todos, not counting sub-tasks.
    pub fn total(&self) -> usize {
        self.days.iter().map(|day| day.count).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0 && self.sub_tasks == 0
    }

    /// The first day with the most finished todos, when anything was finished.
    pub fn busiest(&self) -> Option<&DayReview> {
        let mut best: Option<&DayReview> = None;
        for day in &self.days {
            if day.count > 0 && best.is_none_or(|known| day.count > known.count) {
                best = Some(day);
            }
        }
        best
    }
}

/// The week containing `any_day`, which starts on `first_weekday`.
pub fn week_review(store: &Store, any_day: Date, first_weekday: Weekday) -> Review {
    let from = text::week_start(any_day, first_weekday);
    let until = from + chrono::Duration::days(6);
    let mut review = Review {
        from,
        until,
        days: (0..7)
            .map(|offset| DayReview {
                date: from + chrono::Duration::days(offset),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let mut tags: BTreeMap<String, usize> = BTreeMap::new();
    for todo in store.todos.iter().filter(|todo| todo.is_alive()) {
        let created = todo.created_at.with_timezone(&Local).date_naive();
        // A repeating todo counts once, on the day its chain starts, not once
        // per generated occurrence.
        let first_of_series = todo
            .series
            .is_none_or(|series| todo.date == Some(series.start));
        if first_of_series && created >= from && created <= until {
            review.created += 1;
        }
        let Some(done_on) = todo.done_on.filter(|_| todo.done) else {
            continue;
        };
        if done_on < from || done_on > until {
            continue;
        }
        review.days[(done_on - from).num_days() as usize]
            .items
            .push(CompletedItem {
                todo: todo.clone(),
                depth: usize::from(todo.parent_id.is_some()),
            });
        if todo.parent_id.is_some() {
            review.sub_tasks += 1;
            continue;
        }
        let day = &mut review.days[(done_on - from).num_days() as usize];
        day.count += 1;
        if let Some(due) = todo.date {
            if done_on > due {
                review.late += 1;
            } else {
                review.on_time += 1;
            }
        }
        for tag in &todo.tags {
            *tags.entry(tag.clone()).or_default() += 1;
        }
    }
    for day in &mut review.days {
        day.items = grouped(std::mem::take(&mut day.items));
    }
    let mut run = 0;
    for day in &review.days {
        run = if day.items.is_empty() { 0 } else { run + 1 };
        review.longest_streak = review.longest_streak.max(run);
    }
    let mut tags: Vec<(String, usize)> = tags.into_iter().collect();
    tags.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    review.tags = tags;
    review
}

/// Todos by when they were finished, each followed by its sub-tasks. A
/// sub-task whose todo is not in the list comes at the end.
fn grouped(items: Vec<CompletedItem>) -> Vec<CompletedItem> {
    let (mut todos, children): (Vec<_>, Vec<_>) =
        items.into_iter().partition(|item| item.depth == 0);
    let mut under: HashMap<Id, Vec<CompletedItem>> = HashMap::new();
    let mut loose = Vec::new();
    for child in children {
        match child
            .todo
            .parent_id
            .filter(|parent| todos.iter().any(|todo| todo.todo.id == *parent))
        {
            Some(parent) => under.entry(parent).or_default().push(child),
            None => loose.push(child),
        }
    }
    todos.sort_by_key(|item| item.todo.updated_at);
    let mut out = Vec::new();
    for todo in todos {
        let mut children = under.remove(&todo.todo.id).unwrap_or_default();
        children.sort_by_key(|item| item.todo.updated_at);
        out.push(todo);
        out.extend(children);
    }
    out.extend(loose);
    out
}

/// First and last day anything was finished on, which bounds the weeks worth
/// paging back through.
pub fn completed_span(store: &Store) -> Option<(Date, Date)> {
    store
        .todos
        .iter()
        .filter(|todo| todo.is_alive() && todo.done)
        .filter_map(|todo| todo.done_on)
        .fold(None::<(Date, Date)>, |span, day| {
            Some(match span {
                None => (day, day),
                Some((first, last)) => (first.min(day), last.max(day)),
            })
        })
}

/// Open todos due between `from` and `until`, as a Markdown list for the AI
/// report. Todos without a date (the inbox) come last. At most `limit` lines.
pub fn upcoming_markdown(store: &Store, from: Date, until: Date, limit: usize) -> String {
    let mut open: Vec<&Todo> = store
        .todos
        .iter()
        .filter(|todo| todo.is_alive() && !todo.done && todo.parent_id.is_none())
        .filter(|todo| todo.date.is_none_or(|due| due >= from && due <= until))
        .collect();
    open.sort_by_key(|todo| (todo.date.is_none(), todo.date));
    open.into_iter()
        .take(limit)
        .map(|todo| match todo.date {
            Some(due) => format!(
                "- {}（{} {}）",
                todo.title,
                text::month_day(due),
                Weekday::of(due).zh()
            ),
            None => format!("- {}（收集箱）", todo.title),
        })
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}

/// The week as a Markdown document: the figures, then what was finished each day.
pub fn to_markdown(review: &Review) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "# 周回顾：{} – {}\n\n",
        text::month_day(review.from),
        text::month_day(review.until)
    ));
    out.push_str(&format!(
        "完成 {} 项（子待办 {}），新增 {} 项，按时完成 {}，延期完成 {}\n\n",
        review.total(),
        review.sub_tasks,
        review.created,
        review.on_time,
        review.late
    ));
    if !review.tags.is_empty() {
        let tags: Vec<String> = review
            .tags
            .iter()
            .map(|(tag, count)| format!("[{tag}] {count}"))
            .collect();
        out.push_str(&format!("标签：{}\n\n", tags.join("，")));
    }
    if review.longest_streak > 1 {
        out.push_str(&format!("连续 {} 天都有完成\n\n", review.longest_streak));
    }
    for day in review.days.iter().rev() {
        if day.items.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "## {} {}\n\n",
            Weekday::of(day.date).zh(),
            text::month_day(day.date)
        ));
        for item in &day.items {
            let indent = if item.depth == 0 { "" } else { "  " };
            let mut line = item.todo.title.clone();
            for tag in &item.todo.tags {
                // A tag typed in the title ("写周报 [工作]") is already there.
                if !line.contains(&format!("[{tag}]")) {
                    line.push_str(&format!(" [{tag}]"));
                }
            }
            if let (Some(due), Some(done_on)) = (item.todo.date, item.todo.done_on) {
                if done_on > due {
                    line.push_str(&format!("（延期 {} 天）", (done_on - due).num_days()));
                }
            }
            out.push_str(&format!("{indent}- {line}\n"));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};

    use super::*;
    use crate::{store::TodoInput, testutil};

    /// November 2026: the 23rd is a Monday.
    fn day(day: u32) -> Date {
        testutil::d(2026, 11, day)
    }

    /// A store with todos added at a fixed moment.
    fn store() -> Store {
        Store::default()
    }

    fn add(store: &mut Store, title: &str, date: Date) -> Id {
        store.add_todo(
            TodoInput {
                title: title.into(),
                date: Some(date),
                ..Default::default()
            },
            testutil::at(0),
        )
    }

    fn child(store: &mut Store, parent: Id, title: &str) -> Id {
        store.add_todo(
            TodoInput {
                title: title.into(),
                parent_id: Some(parent),
                ..Default::default()
            },
            testutil::at(1),
        )
    }

    fn finish(store: &mut Store, id: Id, on: Date) {
        store.set_done(id, true, on, testutil::at(2)).unwrap();
    }

    // 2026-11-23 is a Monday.
    fn week(store: &Store) -> Review {
        week_review(store, day(24), Weekday::Mon)
    }

    #[test]
    fn the_week_starts_on_the_configured_day() {
        let mut store = store();
        let id = add(&mut store, "周一的事", day(23));
        finish(&mut store, id, day(23));
        let monday = week_review(&store, day(25), Weekday::Mon);
        assert_eq!((monday.from, monday.until), (day(23), day(29)));
        assert_eq!(monday.days[0].date, day(23));
        assert_eq!(monday.total(), 1);
        // Weeks start on Sunday: Monday is the second day.
        let sunday = week_review(&store, day(25), Weekday::Sun);
        assert_eq!((sunday.from, sunday.until), (day(22), day(28)));
        assert_eq!(sunday.days[1].count, 1);
    }

    #[test]
    fn finished_todos_are_counted_on_the_day_they_were_finished() {
        let mut store = store();
        let due_monday = add(&mut store, "周一到期", day(23));
        let due_last_week = add(&mut store, "上周就该做完的", day(18));
        let inbox = store.add_todo(
            TodoInput {
                title: "收集箱里的事".into(),
                ..Default::default()
            },
            testutil::at(0),
        );
        let unfinished = add(&mut store, "还没做完", day(24));
        finish(&mut store, due_monday, day(23));
        finish(&mut store, due_last_week, day(24));
        finish(&mut store, inbox, day(25));

        let review = week(&store);
        assert_eq!(
            review.days.iter().map(|day| day.count).collect::<Vec<_>>(),
            [1, 1, 1, 0, 0, 0, 0]
        );
        assert_eq!(review.total(), 3);
        // Due Monday, finished Monday; due the week before, finished late; the
        // inbox todo has no due day, so it is neither.
        assert_eq!((review.on_time, review.late), (1, 1));
        assert_eq!(review.busiest().map(|day| day.date), Some(day(23)));
        assert_eq!(review.longest_streak, 3);
        assert!(!store.get(unfinished).unwrap().done);
    }

    #[test]
    fn sub_tasks_follow_their_todo_and_count_separately() {
        let mut store = store();
        let parent = add(&mut store, "[工作] 写周报", day(24));
        let sub = child(&mut store, parent, "收集数据");
        let loose_parent = add(&mut store, "整理桌面", day(24));
        let loose = child(&mut store, loose_parent, "子任务");
        finish(&mut store, sub, day(24));
        finish(&mut store, parent, day(24));
        // The other todo is unfinished: its finished sub-task stands alone.
        finish(&mut store, loose, day(24));
        finish(&mut store, loose_parent, day(25));

        let review = week(&store);
        let titles: Vec<(&str, usize)> = review.days[1]
            .items
            .iter()
            .map(|item| (item.todo.title.as_str(), item.depth))
            .collect();
        assert_eq!(
            titles,
            [("写周报", 0), ("收集数据", 1), ("子任务", 1)],
            "sub-tasks come right after their todo, loose ones at the end"
        );
        // "写周报" on Tuesday and "整理桌面" on Wednesday.
        assert_eq!((review.total(), review.sub_tasks), (2, 2));
        assert_eq!(review.days[2].items[0].todo.title, "整理桌面");
        assert_eq!(review.tags, [("工作".to_string(), 1)]);
    }

    #[test]
    fn nothing_finished_makes_an_empty_week() {
        let mut store = store();
        let id = add(&mut store, "别的周做的", day(10));
        finish(&mut store, id, day(10));
        let review = week(&store);
        assert!(review.is_empty());
        assert_eq!(review.total(), 0);
        assert!(review.busiest().is_none());
        assert_eq!(review.longest_streak, 0);
        assert_eq!(completed_span(&store), Some((day(10), day(10))));
        assert_eq!(completed_span(&Store::default()), None);
    }

    #[test]
    fn todos_are_counted_as_added_in_the_week_they_were_created() {
        let mut store = store();
        // Added on the Sunday that ends the week, still open.
        let in_week = store.add_todo(
            TodoInput {
                title: "这周加的".into(),
                date: Some(day(29)),
                ..Default::default()
            },
            "2026-11-29T14:00:00+08:00".parse().unwrap(),
        );
        // Added a week later: not this week, even though it is due in it.
        store.add_todo(
            TodoInput {
                title: "下周才加的".into(),
                date: Some(day(24)),
                ..Default::default()
            },
            "2026-12-01T09:00:00+08:00".parse().unwrap(),
        );
        assert!(!store.get(in_week).unwrap().done);
        let review = week(&store);
        assert_eq!(review.created, 1);
        assert!(review.is_empty(), "added is not the same as finished");
    }

    #[test]
    fn a_repeating_todo_counts_once_however_many_occurrences() {
        let mut store = store();
        // Added in the week, then made daily: the other occurrences are
        // generated, not added.
        let now: DateTime<Utc> = "2026-11-24T01:00:00Z".parse().unwrap();
        let seed = store.add_todo(
            TodoInput {
                title: "每日站会".into(),
                date: Some(day(24)),
                ..Default::default()
            },
            now,
        );
        store
            .set_repeat(seed, crate::RepeatRule::new(crate::Freq::Daily), now)
            .unwrap();
        let generated = store.generate_repeats(day(24), 3, now);
        assert!(generated >= 3, "occurrences were generated: {generated}");
        assert_eq!(week(&store).created, 1);
    }

    #[test]
    fn upcoming_lists_open_todos_in_date_order_then_the_inbox() {
        let mut store = store();
        let later = add(&mut store, "下下周的", testutil::d(2026, 12, 8));
        let inbox = store.add_todo(
            TodoInput {
                title: "收集箱的事".into(),
                ..Default::default()
            },
            testutil::at(0),
        );
        let first = add(&mut store, "周一要交的", day(30));
        add(&mut store, "周三的事", testutil::d(2026, 12, 2));
        let done = add(&mut store, "已经做完的", day(30));
        let child = child(&mut store, first, "子任务");
        finish(&mut store, done, day(30));

        // Open todos due in the range, by date, then the inbox.
        let list = upcoming_markdown(&store, day(30), testutil::d(2026, 12, 6), 10);
        assert_eq!(
            list,
            "- 周一要交的（11-30 周一）
- 周三的事（12-02 周三）
- 收集箱的事（收集箱）"
        );
        assert_eq!(
            upcoming_markdown(&store, day(30), testutil::d(2026, 12, 6), 2),
            "- 周一要交的（11-30 周一）
- 周三的事（12-02 周三）"
        );
        assert_eq!(
            upcoming_markdown(
                &store,
                testutil::d(2026, 12, 7),
                testutil::d(2026, 12, 13),
                10
            ),
            "- 下下周的（12-08 周二）
- 收集箱的事（收集箱）",
            "the inbox counts for any week"
        );
        assert_ne!(later, first);
        assert!(!store.get(inbox).unwrap().done);
        assert!(!store.get(child).unwrap().done);
    }

    #[test]
    fn markdown_lists_each_day_with_its_todos() {
        let mut store = store();
        let late = add(&mut store, "延期的事", day(23));
        let parent = add(&mut store, "[工作] 写周报", day(24));
        let sub = child(&mut store, parent, "收集数据");
        finish(&mut store, late, day(25));
        finish(&mut store, parent, day(24));
        finish(&mut store, sub, day(24));
        let text = to_markdown(&week(&store));
        assert!(text.starts_with("# 周回顾：11-23 – 11-29\n\n"));
        assert!(text.contains("## 周二 11-24\n\n- 写周报 [工作]\n  - 收集数据\n"));
        assert!(text.contains("- 延期的事（延期 2 天）"));
        // The latest day comes first.
        let tuesday = text.find("## 周二").unwrap();
        let wednesday = text.find("## 周三").unwrap();
        assert!(wednesday < tuesday);
        assert_eq!(completed_span(&store), Some((day(24), day(25))));
    }
}
