//! The store: all user data, the invariants kept by every mutation, and persistence.

use std::{fs, io, path::Path};

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{id::Id, model::*, text};

pub type Date = NaiveDate;

pub const SCHEMA_VERSION: u32 = 1;

/// Gap left between sort keys so an item can be inserted between two neighbours.
const ORDER_STEP: f64 = 1024.0;
/// When two neighbours are closer than this the list is renumbered.
const MIN_GAP: f64 = 1.0;
/// How many days back missed repeating occurrences are filled in after downtime.
pub const BACKFILL_DAYS: i64 = 7;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Store {
    #[serde(default = "schema_version")]
    pub version: u32,
    #[serde(default)]
    pub todos: Vec<Todo>,
    #[serde(default)]
    pub note_lists: Vec<NoteList>,
    #[serde(default)]
    pub notes: Vec<Note>,
    #[serde(default)]
    pub countdowns: Vec<Countdown>,
    #[serde(default)]
    pub tags: Vec<TagDef>,
}

fn schema_version() -> u32 {
    SCHEMA_VERSION
}

#[derive(Debug, thiserror::Error, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    #[error("待办不存在")]
    NotFound,
    #[error("重复的待办不能调整日期，请先取消重复")]
    RepeatingCannotMove,
    #[error("重复待办需要先设置日期")]
    NeedsDate,
}

/// Data for a new todo. Tags written as `[标签]` at the front of the title are
/// extracted, so are separate `tags`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TodoInput {
    pub title: String,
    pub description: String,
    pub date: Option<Date>,
    pub color: Option<Color>,
    /// Sub-todo of this todo. Sub-todos always share their parent's date.
    pub parent_id: Option<Id>,
    pub tags: Vec<String>,
    pub remind_at: Option<NaiveTime>,
    pub pinned: bool,
    /// Insert after this todo instead of at the end of the list.
    pub after: Option<Id>,
}

/// What the daily maintenance pass changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PassReport {
    pub repaired: usize,
    pub generated: usize,
    pub carried: usize,
    pub purged: usize,
}

/// Settings of the daily maintenance pass.
#[derive(Debug, Clone, Copy)]
pub struct DailyOptions {
    /// Global auto-carry switch; todos may override it individually.
    pub auto_carry: bool,
    /// How far ahead repeating occurrences are generated.
    pub ahead_days: u16,
    /// How long deleted items are kept (hidden) for sync before being purged.
    pub keep_days: u32,
}

/// What a sync merge took over from the other side.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MergeReport {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
}

/// Something identified by an [`Id`] that sync merges by last write.
trait Entity {
    fn id(&self) -> Id;
    fn updated_at(&self) -> DateTime<Utc>;
    fn deleted_at(&self) -> Option<DateTime<Utc>>;
}

macro_rules! entity {
    ($ty:ty) => {
        impl Entity for $ty {
            fn id(&self) -> Id {
                self.id
            }
            fn updated_at(&self) -> DateTime<Utc> {
                self.updated_at
            }
            fn deleted_at(&self) -> Option<DateTime<Utc>> {
                self.deleted_at
            }
        }
    };
}

entity!(Todo);
entity!(NoteList);
entity!(Note);
entity!(Countdown);

fn merge_entities<T: Entity + Clone>(local: &mut Vec<T>, remote: &[T], report: &mut MergeReport) {
    for r in remote {
        match local.iter_mut().find(|l| l.id() == r.id()) {
            None => {
                local.push(r.clone());
                report.added += 1;
            }
            Some(l) if r.updated_at() > l.updated_at() => {
                if r.deleted_at().is_some() {
                    report.removed += 1;
                } else {
                    report.updated += 1;
                }
                *l = r.clone();
            }
            Some(_) => {}
        }
    }
}

/// Sort order used everywhere a list of todos is displayed: pinned first, then
/// open items before finished ones, then by manual order.
pub(crate) fn by_display(a: &Todo, b: &Todo) -> std::cmp::Ordering {
    (!a.pinned)
        .cmp(&(!b.pinned))
        .then(a.done.cmp(&b.done))
        .then(a.order.total_cmp(&b.order))
        .then(a.created_at.cmp(&b.created_at))
}

impl Default for Store {
    fn default() -> Self {
        Self {
            version: SCHEMA_VERSION,
            todos: Vec::new(),
            note_lists: Vec::new(),
            notes: Vec::new(),
            countdowns: Vec::new(),
            tags: Vec::new(),
        }
    }
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    // ----- lookups

    pub fn get(&self, id: Id) -> Option<&Todo> {
        self.todos.iter().find(|t| t.id == id)
    }

    fn get_mut(&mut self, id: Id) -> Option<&mut Todo> {
        self.todos.iter_mut().find(|t| t.id == id)
    }

    fn live_mut(&mut self, id: Id) -> Result<&mut Todo, StoreError> {
        self.get_mut(id)
            .filter(|t| t.is_alive())
            .ok_or(StoreError::NotFound)
    }

    /// Alive sub-todos of a todo in display order.
    pub fn children(&self, parent: Id) -> Vec<&Todo> {
        let mut v: Vec<&Todo> = self
            .todos
            .iter()
            .filter(|t| t.is_alive() && t.parent_id == Some(parent))
            .collect();
        v.sort_by(|a, b| {
            a.order
                .total_cmp(&b.order)
                .then(a.created_at.cmp(&b.created_at))
        });
        v
    }

    pub fn tag(&self, name: &str) -> Option<&TagDef> {
        self.tags.iter().find(|t| t.name == name)
    }

    /// All tags in use or defined, sorted by name.
    pub fn all_tags(&self) -> Vec<&TagDef> {
        let mut v: Vec<&TagDef> = self.tags.iter().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    // ----- ordering

    /// Alive todos that are displayed together with `id`: same parent, same date.
    fn scope_members(&self, parent_id: Option<Id>, date: Option<Date>) -> Vec<&Todo> {
        let mut v: Vec<&Todo> = self
            .todos
            .iter()
            .filter(|t| t.is_alive() && t.parent_id == parent_id && t.date == date)
            .collect();
        v.sort_by(|a, b| {
            a.order
                .total_cmp(&b.order)
                .then(a.created_at.cmp(&b.created_at))
        });
        v
    }

    fn next_order(&self, parent_id: Option<Id>, date: Option<Date>) -> f64 {
        self.scope_members(parent_id, date)
            .last()
            .map_or(0.0, |t| t.order + ORDER_STEP)
    }

    /// Renumber a list so neighbours are `ORDER_STEP` apart again.
    fn renumber(&mut self, parent_id: Option<Id>, date: Option<Date>) {
        let ids: Vec<Id> = self
            .scope_members(parent_id, date)
            .into_iter()
            .map(|t| t.id)
            .collect();
        for (i, id) in ids.into_iter().enumerate() {
            if let Some(t) = self.get_mut(id) {
                t.order = i as f64 * ORDER_STEP;
            }
        }
    }

    /// Move `id` right after `anchor` in its list; `anchor == None` moves it to the top.
    pub fn reorder_after(&mut self, id: Id, anchor: Option<Id>, now: DateTime<Utc>) {
        let Some(todo) = self.get(id).filter(|t| t.is_alive()) else {
            return;
        };
        let scope = (todo.parent_id, todo.date);
        let mut others: Vec<(Id, f64)> = self
            .scope_members(scope.0, scope.1)
            .into_iter()
            .map(|t| (t.id, t.order))
            .collect();
        others.retain(|(other, _)| *other != id);
        // An anchor from another list (another day or parent) is ignored: the
        // todo stays where it is.
        let position = match anchor {
            Some(anchor) => match others.iter().position(|(other, _)| *other == anchor) {
                Some(index) => index + 1,
                None => return,
            },
            None => 0,
        };

        let gaps = |others: &[(Id, f64)]| {
            let prev = position
                .checked_sub(1)
                .and_then(|p| others.get(p))
                .map(|(_, o)| *o);
            let next = others.get(position).map(|(_, o)| *o);
            (prev, next)
        };
        let roomy = |(prev, next): (Option<f64>, Option<f64>)| match (prev, next) {
            (Some(a), Some(b)) => b - a >= 2.0 * MIN_GAP,
            _ => true,
        };
        if !roomy(gaps(&others)) {
            self.renumber(scope.0, scope.1);
            others = self
                .scope_members(scope.0, scope.1)
                .into_iter()
                .map(|t| (t.id, t.order))
                .collect();
            others.retain(|(other, _)| *other != id);
        }
        let new_order = match gaps(&others) {
            (Some(a), Some(b)) => (a + b) / 2.0,
            (Some(a), None) => a + ORDER_STEP,
            (None, Some(b)) => b - ORDER_STEP,
            (None, None) => 0.0,
        };
        let todo = self.live_mut(id).expect("checked above");
        todo.order = new_order;
        todo.updated_at = now;
    }

    // ----- todos

    fn ensure_tag(&mut self, name: &str, now: DateTime<Utc>) {
        if self.tag(name).is_none() {
            self.tags.push(TagDef {
                name: name.to_string(),
                color: Color::for_tag(name),
                updated_at: now,
            });
        }
    }

    /// Merge tags found in a title with explicitly given ones, without duplicates.
    fn take_tags(
        &mut self,
        parsed: Vec<String>,
        given: Vec<String>,
        now: DateTime<Utc>,
    ) -> Vec<String> {
        let mut tags = given;
        for tag in parsed {
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
        for tag in &tags {
            self.ensure_tag(tag, now);
        }
        tags
    }

    pub fn add_todo(&mut self, input: TodoInput, now: DateTime<Utc>) -> Id {
        let (title, parsed) = text::extract_tags(&input.title);
        let parent_id = input
            .parent_id
            .filter(|p| self.get(*p).is_some_and(|t| t.is_alive()));
        let date = parent_id
            .and_then(|p| self.get(p))
            .and_then(|t| t.date)
            .or(input.date);
        let tags = self.take_tags(parsed, input.tags, now);
        let after = input.after.filter(|a| {
            self.get(*a)
                .is_some_and(|t| t.is_alive() && t.parent_id == parent_id && t.date == date)
        });
        let order = match after {
            Some(_) => self.order_between(after, parent_id, date),
            None => self.next_order(parent_id, date),
        };
        let id = Id::new();
        self.todos.push(Todo {
            id,
            title,
            description: input.description.trim().to_string(),
            date,
            color: input.color,
            done: false,
            done_on: None,
            order,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            parent_id,
            collapsed: false,
            pinned: input.pinned,
            tags,
            repeat: None,
            series: None,
            remind_at: input.remind_at,
            auto_carry: None,
            carried_from: None,
        });
        if let Some(parent) = parent_id.and_then(|p| self.get_mut(p)) {
            parent.collapsed = false;
        }
        id
    }

    /// A sort key that places a new item right after `anchor`.
    fn order_between(&self, anchor: Option<Id>, parent_id: Option<Id>, date: Option<Date>) -> f64 {
        let orders: Vec<f64> = self
            .scope_members(parent_id, date)
            .into_iter()
            .map(|t| t.order)
            .collect();
        let anchor_order = anchor
            .and_then(|a| self.get(a))
            .map_or(f64::NEG_INFINITY, |t| t.order);
        let next = orders
            .into_iter()
            .filter(|o| *o > anchor_order)
            .fold(f64::INFINITY, f64::min);
        if next.is_infinite() {
            if anchor_order.is_infinite() {
                0.0
            } else {
                anchor_order + ORDER_STEP
            }
        } else {
            (anchor_order + next) / 2.0
        }
    }

    /// Change a todo. `edit` may set any field; tags in the title, the date of
    /// sub-todos and the updated timestamp are taken care of afterwards.
    pub fn update_todo(
        &mut self,
        id: Id,
        now: DateTime<Utc>,
        edit: impl FnOnce(&mut Todo),
    ) -> Result<(), StoreError> {
        if self.get(id).is_none_or(|t| !t.is_alive()) {
            return Err(StoreError::NotFound);
        }
        let parent_date = self
            .get(id)
            .and_then(|t| t.parent_id)
            .and_then(|p| self.get(p))
            .filter(|p| p.is_alive())
            .map(|p| p.date);
        let (parsed, date_changed, old_date) = {
            let todo = self.live_mut(id)?;
            let before = todo.date;
            edit(todo);
            let (title, parsed) = text::extract_tags(&todo.title);
            todo.title = title;
            todo.description = todo.description.trim().to_string();
            // Occurrences of a repeating chain keep their day; detach first to move one.
            if todo.series.is_some() {
                todo.date = before;
            }
            // Sub-todos share their parent's day; without a live parent they become top-level.
            match parent_date {
                Some(date) => todo.date = date,
                None => todo.parent_id = None,
            }
            todo.updated_at = now;
            (parsed, todo.date != before, before)
        };
        let mut tags = self.get(id).map(|t| t.tags.clone()).unwrap_or_default();
        for tag in parsed {
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
        for tag in &tags {
            self.ensure_tag(tag, now);
        }
        if let Some(todo) = self.get_mut(id) {
            todo.tags = tags;
        }
        if date_changed {
            self.children_follow(id, old_date);
        }
        Ok(())
    }

    /// Give every alive sub-todo of `parent` that still sits on `old_date` (or
    /// has no date) the parent's current date, all the way down the tree.
    fn children_follow(&mut self, parent: Id, old_date: Option<Date>) {
        let Some(new_date) = self.get(parent).and_then(|t| t.date) else {
            return;
        };
        let moved: Vec<Id> = self
            .todos
            .iter()
            .filter(|t| {
                t.is_alive()
                    && t.parent_id == Some(parent)
                    && (t.date == old_date || t.date.is_none())
            })
            .map(|t| t.id)
            .collect();
        for id in &moved {
            if let Some(t) = self.get_mut(*id) {
                t.date = Some(new_date);
            }
        }
        for id in moved {
            self.children_follow(id, old_date);
        }
    }

    pub fn set_done(
        &mut self,
        id: Id,
        done: bool,
        today: Date,
        now: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let todo = self.live_mut(id)?;
        todo.done = done;
        todo.done_on = done.then_some(today);
        todo.updated_at = now;
        Ok(())
    }

    /// Mark every todo on a day (and its sub-todos) done or not done.
    pub fn set_day_done(
        &mut self,
        day: Date,
        done: bool,
        today: Date,
        now: DateTime<Utc>,
    ) -> usize {
        let ids: Vec<Id> = self
            .todos
            .iter()
            .filter(|t| t.is_alive() && t.date == Some(day))
            .map(|t| t.id)
            .collect();
        let count = ids.len();
        for id in ids {
            if let Ok(todo) = self.live_mut(id) {
                todo.done = done;
                todo.done_on = done.then_some(today);
                todo.updated_at = now;
            }
        }
        count
    }

    fn tombstone(&mut self, id: Id, now: DateTime<Utc>) {
        if let Some(t) = self.get_mut(id) {
            t.deleted_at = Some(now);
            t.updated_at = now;
        }
    }

    /// Delete a todo together with its sub-todos. Returns how many were deleted.
    pub fn delete_todo(&mut self, id: Id, now: DateTime<Utc>) -> usize {
        let ids: Vec<Id> = self
            .descendants(id)
            .into_iter()
            .chain(std::iter::once(id))
            .filter(|i| self.get(*i).is_some_and(|t| t.is_alive()))
            .collect();
        let count = ids.len();
        for id in ids {
            self.tombstone(id, now);
        }
        count
    }

    pub fn delete_todos(&mut self, ids: &[Id], now: DateTime<Utc>) -> usize {
        ids.iter().map(|id| self.delete_todo(*id, now)).sum()
    }

    /// Alive sub-todos at any depth.
    fn descendants(&self, root: Id) -> Vec<Id> {
        let mut out = Vec::new();
        let mut frontier = vec![root];
        while let Some(current) = frontier.pop() {
            for t in self
                .todos
                .iter()
                .filter(|t| t.is_alive() && t.parent_id == Some(current))
            {
                out.push(t.id);
                frontier.push(t.id);
            }
        }
        out
    }

    /// Move a todo to another day, or to the inbox with `None`. Sub-todos follow.
    /// Occurrences of a repeating todo cannot be moved (only detached first).
    pub fn move_todo(
        &mut self,
        id: Id,
        date: Option<Date>,
        now: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let old_date = {
            let todo = self.live_mut(id)?;
            if todo.series.is_some() {
                return Err(StoreError::RepeatingCannotMove);
            }
            let old = todo.date;
            todo.date = date;
            todo.carried_from = None;
            todo.updated_at = now;
            old
        };
        self.children_follow(id, old_date);
        Ok(())
    }

    /// Move several todos; repeating ones are skipped. Returns how many moved.
    pub fn move_todos(&mut self, ids: &[Id], date: Option<Date>, now: DateTime<Utc>) -> usize {
        ids.iter()
            .filter(|id| self.move_todo(**id, date, now).is_ok())
            .count()
    }

    /// Make `id` the first occurrence of a repeating chain. Later occurrences
    /// of the chain it belonged to are removed and regenerated under the new rule.
    /// Setting the rule a todo already has changes nothing.
    pub fn set_repeat(
        &mut self,
        id: Id,
        rule: RepeatRule,
        now: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let rule = rule.normalized();
        let unchanged = self.live_mut(id)?.series.is_some()
            && self.get(id).is_some_and(|t| t.repeat == Some(rule));
        if unchanged {
            return Ok(());
        }
        self.reseed(id, rule, now)
    }

    /// Make every later occurrence of this chain a copy of this one (title,
    /// note and rule): they are deleted and generated again from here.
    /// Call `generate_repeats` afterwards to recreate them.
    /// Returns how many later occurrences were replaced.
    pub fn apply_to_later(&mut self, id: Id, now: DateTime<Utc>) -> Result<usize, StoreError> {
        let rule = self.live_mut(id)?.repeat.ok_or(StoreError::NotFound)?;
        let replaced = self.later_of(id).len();
        self.reseed(id, rule, now)?;
        Ok(replaced)
    }

    /// Alive occurrences that come after `id` in its chain.
    fn later_of(&self, id: Id) -> Vec<Id> {
        let Some((series, date)) = self.get(id).and_then(|t| Some((t.series?, t.date?))) else {
            return Vec::new();
        };
        self.todos
            .iter()
            .filter(|t| {
                t.is_alive()
                    && t.id != id
                    && t.series == Some(series)
                    && t.date.is_some_and(|d| d > date)
            })
            .map(|t| t.id)
            .collect()
    }

    /// Start a new chain at `id` with `rule`. The chain `id` belonged to ends
    /// the day before (earlier occurrences keep the old rule up to there) and
    /// its later occurrences are deleted, so nothing after `id` follows the
    /// old rule any more.
    fn reseed(&mut self, id: Id, rule: RepeatRule, now: DateTime<Utc>) -> Result<(), StoreError> {
        let old = {
            let todo = self.live_mut(id)?;
            if todo.date.is_none() {
                return Err(StoreError::NeedsDate);
            }
            // Repeating todos are always top-level: their occurrences are independent.
            todo.parent_id = None;
            todo.auto_carry = None;
            (todo.series, todo.date)
        };
        if let (Some(series), Some(date)) = old {
            let last_old_day = date.pred_opt();
            for t in self.todos.iter_mut().filter(|t| {
                t.is_alive() && t.series == Some(series) && t.date.is_some_and(|d| d < date)
            }) {
                if let Some(old_rule) = t.repeat {
                    t.repeat = last_old_day.map(|last| RepeatRule {
                        end: End::On(last),
                        ..old_rule
                    });
                }
            }
            for other in self.later_of(id) {
                self.tombstone(other, now);
            }
        }
        let todo = self.live_mut(id)?;
        let start = todo.date.expect("checked above");
        todo.repeat = Some(rule);
        todo.series = Some(SeriesRef {
            series_id: Id::new(),
            start,
        });
        todo.updated_at = now;
        Ok(())
    }

    /// Turn an occurrence into a normal todo; other occurrences are untouched.
    pub fn clear_repeat(&mut self, id: Id, now: DateTime<Utc>) -> Result<(), StoreError> {
        let todo = self.live_mut(id)?;
        todo.repeat = None;
        todo.series = None;
        todo.updated_at = now;
        Ok(())
    }

    /// Delete this occurrence and every later one of its chain.
    /// Returns how many were deleted.
    pub fn delete_series_from(&mut self, id: Id, now: DateTime<Utc>) -> usize {
        let Some(todo) = self.get(id).filter(|t| t.is_alive()) else {
            return 0;
        };
        let ids: Vec<Id> = match (todo.series, todo.date) {
            (Some(series), Some(date)) => self
                .todos
                .iter()
                .filter(|t| {
                    t.is_alive()
                        && t.series.is_some_and(|s| s.series_id == series.series_id)
                        && t.date.is_some_and(|d| d >= date)
                })
                .map(|t| t.id)
                .collect(),
            _ => vec![id],
        };
        self.delete_todos(&ids, now)
    }

    /// A copy of a todo for pasting: no completion, no repetition.
    pub fn duplicate(&self, id: Id) -> Option<TodoInput> {
        let t = self.get(id).filter(|t| t.is_alive())?;
        Some(TodoInput {
            title: t.title.clone(),
            description: t.description.clone(),
            date: t.date,
            color: t.color,
            parent_id: None,
            tags: t.tags.clone(),
            remind_at: t.remind_at,
            pinned: false,
            after: None,
        })
    }

    /// Import pasted lines onto a day (or into the inbox with `None`).
    pub fn add_lines(
        &mut self,
        lines: &[text::ParsedLine],
        date: Option<Date>,
        today: Date,
        now: DateTime<Utc>,
    ) -> Vec<Id> {
        lines
            .iter()
            .map(|line| {
                let id = self.add_todo(
                    TodoInput {
                        title: line.title.clone(),
                        date,
                        tags: line.tags.clone(),
                        ..TodoInput::default()
                    },
                    now,
                );
                if line.done {
                    let _ = self.set_done(id, true, today, now);
                }
                id
            })
            .collect()
    }

    // ----- notes

    pub fn add_note_list(&mut self, name: &str, now: DateTime<Utc>) -> Id {
        let id = Id::new();
        let order = self
            .note_lists
            .iter()
            .filter(|l| l.deleted_at.is_none())
            .map(|l| l.order + ORDER_STEP)
            .fold(0.0, f64::max);
        self.note_lists.push(NoteList {
            id,
            name: name.trim().to_string(),
            order,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        });
        id
    }

    pub fn note_lists(&self) -> Vec<&NoteList> {
        let mut v: Vec<&NoteList> = self
            .note_lists
            .iter()
            .filter(|l| l.deleted_at.is_none())
            .collect();
        v.sort_by(|a, b| {
            a.order
                .total_cmp(&b.order)
                .then(a.created_at.cmp(&b.created_at))
        });
        v
    }

    pub fn delete_note_list(&mut self, id: Id, now: DateTime<Utc>) {
        let notes: Vec<Id> = self
            .notes
            .iter()
            .filter(|n| n.is_alive() && n.list_id == id)
            .map(|n| n.id)
            .collect();
        for note in notes {
            if let Some(n) = self.notes.iter_mut().find(|n| n.id == note) {
                n.deleted_at = Some(now);
                n.updated_at = now;
            }
        }
        if let Some(list) = self.note_lists.iter_mut().find(|l| l.id == id) {
            list.deleted_at = Some(now);
            list.updated_at = now;
        }
    }

    /// Notes of a board, pinned first, open before done, then by manual order.
    pub fn notes_of(&self, list: Id) -> Vec<&Note> {
        let mut v: Vec<&Note> = self
            .notes
            .iter()
            .filter(|n| n.is_alive() && n.list_id == list)
            .collect();
        v.sort_by(|a, b| {
            (!a.pinned)
                .cmp(&(!b.pinned))
                .then(a.done.cmp(&b.done))
                .then(a.order.total_cmp(&b.order))
                .then(a.created_at.cmp(&b.created_at))
        });
        v
    }

    pub fn add_note(&mut self, list: Id, raw: &str, now: DateTime<Utc>) -> Id {
        let (text, parsed) = text::extract_tags(raw);
        let mut tags = Vec::new();
        for tag in parsed {
            if !tags.contains(&tag) {
                tags.push(tag.clone());
                self.ensure_tag(&tag, now);
            }
        }
        let order = self
            .notes
            .iter()
            .filter(|n| n.is_alive() && n.list_id == list)
            .map(|n| n.order + ORDER_STEP)
            .fold(0.0, f64::max);
        let id = Id::new();
        self.notes.push(Note {
            id,
            list_id: list,
            text,
            tags,
            pinned: false,
            done: false,
            done_on: None,
            color: None,
            order,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        });
        id
    }

    pub fn update_note(
        &mut self,
        id: Id,
        now: DateTime<Utc>,
        edit: impl FnOnce(&mut Note),
    ) -> Result<(), StoreError> {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == id && n.is_alive()) else {
            return Err(StoreError::NotFound);
        };
        edit(note);
        note.updated_at = now;
        Ok(())
    }

    pub fn delete_note(&mut self, id: Id, now: DateTime<Utc>) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.deleted_at = Some(now);
            n.updated_at = now;
        }
    }

    /// Move a note right after `anchor` on its board; `None` moves it to the top.
    pub fn reorder_note_after(&mut self, id: Id, anchor: Option<Id>, now: DateTime<Utc>) {
        let Some(list) = self
            .notes
            .iter()
            .find(|n| n.id == id && n.is_alive())
            .map(|n| n.list_id)
        else {
            return;
        };
        let mut ids: Vec<Id> = self.notes_of(list).into_iter().map(|n| n.id).collect();
        ids.retain(|other| *other != id);
        let position = anchor
            .and_then(|a| ids.iter().position(|other| *other == a))
            .map_or(0, |p| p + 1);
        ids.insert(position, id);
        for (i, note) in ids.into_iter().enumerate() {
            if let Some(n) = self.notes.iter_mut().find(|n| n.id == note) {
                n.order = i as f64 * ORDER_STEP;
                if note == id {
                    n.updated_at = now;
                }
            }
        }
    }

    // ----- countdowns

    pub fn add_countdown(
        &mut self,
        name: &str,
        repeat: CountdownRepeat,
        time: NaiveTime,
        now: DateTime<Utc>,
    ) -> Id {
        let id = Id::new();
        let order = self
            .countdowns
            .iter()
            .filter(|c| c.is_alive())
            .map(|c| c.order + ORDER_STEP)
            .fold(0.0, f64::max);
        self.countdowns.push(Countdown {
            id,
            name: name.trim().to_string(),
            repeat,
            time,
            enabled: true,
            order,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        });
        id
    }

    pub fn update_countdown(
        &mut self,
        id: Id,
        now: DateTime<Utc>,
        edit: impl FnOnce(&mut Countdown),
    ) -> Result<(), StoreError> {
        let Some(c) = self
            .countdowns
            .iter_mut()
            .find(|c| c.id == id && c.is_alive())
        else {
            return Err(StoreError::NotFound);
        };
        edit(c);
        c.name = c.name.trim().to_string();
        c.updated_at = now;
        Ok(())
    }

    pub fn delete_countdown(&mut self, id: Id, now: DateTime<Utc>) {
        if let Some(c) = self.countdowns.iter_mut().find(|c| c.id == id) {
            c.deleted_at = Some(now);
            c.updated_at = now;
        }
    }

    /// Alive countdowns by manual order.
    pub fn countdown_list(&self) -> Vec<&Countdown> {
        let mut v: Vec<&Countdown> = self.countdowns.iter().filter(|c| c.is_alive()).collect();
        v.sort_by(|a, b| {
            a.order
                .total_cmp(&b.order)
                .then(a.created_at.cmp(&b.created_at))
        });
        v
    }

    // ----- maintenance

    /// Create the repeating occurrences that should exist between a week ago
    /// and `ahead_days` from today. Returns how many were created.
    ///
    /// Each new occurrence copies its content from the nearest earlier
    /// occurrence of the same chain, so edits made to one only travel forward
    /// to occurrences that do not exist yet. Deleted occurrences stay deleted.
    pub fn generate_repeats(&mut self, today: Date, ahead_days: u16, now: DateTime<Utc>) -> usize {
        let horizon = today + chrono::Duration::days(i64::from(ahead_days));
        let earliest = today - chrono::Duration::days(BACKFILL_DAYS);

        // One entry per chain: (rule, series, members by date).
        let mut chains: Vec<(RepeatRule, SeriesRef, Vec<Todo>)> = Vec::new();
        let mut all: Vec<Todo> = Vec::new();
        for t in self.todos.iter().filter(|t| t.series.is_some()) {
            all.push(t.clone());
            if t.is_alive() {
                if let (Some(rule), Some(series)) = (t.repeat, t.series) {
                    match chains.iter_mut().find(|(_, s, _)| *s == series) {
                        Some((_, _, members)) => members.push(t.clone()),
                        None => chains.push((rule, series, vec![t.clone()])),
                    }
                }
            }
        }

        let mut created = 0;
        for (rule, series, mut members) in chains {
            members.sort_by_key(|t| t.date);
            for occ in rule.occurrences(series.start, earliest, horizon) {
                if all
                    .iter()
                    .any(|t| t.series == Some(series) && t.date == Some(occ))
                {
                    continue;
                }
                // Nearest earlier occurrence, else the earliest later one.
                let source = members
                    .iter()
                    .rfind(|t| t.date.is_some_and(|d| d < occ))
                    .or_else(|| members.iter().find(|t| t.date.is_some_and(|d| d > occ)));
                let Some(source) = source else {
                    break;
                };
                let todo = Todo {
                    id: Id::new(),
                    date: Some(occ),
                    done: false,
                    done_on: None,
                    order: self.next_order(None, Some(occ)),
                    created_at: now,
                    updated_at: now,
                    deleted_at: None,
                    parent_id: None,
                    collapsed: false,
                    carried_from: None,
                    auto_carry: None,
                    ..source.clone()
                };
                members.push(todo.clone());
                all.push(todo.clone());
                self.todos.push(todo);
                created += 1;
            }
        }
        created
    }

    /// Move unfinished todos from earlier days to today.
    ///
    /// Repeating todos never carry over (their next occurrence already exists).
    /// A todo opts out with `auto_carry == Some(false)` when the global switch
    /// is on, or in with `Some(true)` when it is off. Returns the moved ids with
    /// their previous date.
    pub fn carry_over(
        &mut self,
        today: Date,
        global_on: bool,
        now: DateTime<Utc>,
    ) -> Vec<(Id, Date)> {
        let overdue: Vec<(Id, Date)> = self
            .todos
            .iter()
            .filter(|t| {
                t.is_alive()
                    && !t.done
                    && t.series.is_none()
                    && t.parent_id.is_none()
                    && t.date.is_some_and(|d| d < today)
                    && t.auto_carry.unwrap_or(global_on)
            })
            .map(|t| (t.id, t.date.unwrap_or(today)))
            .collect();
        for &(id, old) in &overdue {
            {
                let todo = self.live_mut(id).expect("collected above");
                todo.date = Some(today);
                todo.carried_from = Some(todo.carried_from.unwrap_or(old));
                todo.updated_at = now;
            }
            self.children_follow(id, Some(old));
        }
        overdue
    }

    /// Fix inconsistencies that can come from hand-edited or synced data.
    pub fn repair(&mut self, now: DateTime<Utc>) -> usize {
        let before = self.todos.len();
        // Duplicate ids: keep the most recently updated copy.
        self.todos
            .sort_by_key(|t| (t.id, std::cmp::Reverse(t.updated_at)));
        self.todos.dedup_by(|a, b| a.id == b.id);
        let mut fixed = before - self.todos.len();

        let parents: Vec<(Id, Option<Date>)> = self
            .todos
            .iter()
            .filter(|t| t.is_alive())
            .map(|t| (t.id, t.date))
            .collect();
        for t in self.todos.iter_mut().filter(|t| t.is_alive()) {
            let mut changed = false;
            // A repeating todo needs both halves, and never sits under a parent.
            if t.repeat.is_none() || t.series.is_none() {
                changed |= t.repeat.is_some() || t.series.is_some();
                t.repeat = None;
                t.series = None;
            } else if t.parent_id.is_some() {
                t.parent_id = None;
                changed = true;
            }
            match t
                .parent_id
                .and_then(|p| parents.iter().find(|(id, _)| *id == p))
            {
                Some((_, parent_date)) => {
                    if t.date != *parent_date {
                        t.date = *parent_date;
                        changed = true;
                    }
                }
                None => {
                    if t.parent_id.is_some() {
                        t.parent_id = None;
                        changed = true;
                    }
                }
            }
            if !t.order.is_finite() {
                t.order = f64::MAX;
                changed = true;
            }
            if changed {
                t.updated_at = now;
                fixed += 1;
            }
        }
        fixed
    }

    /// Drop deleted items that have been kept long enough for sync to see them.
    /// Returns how many were removed.
    pub fn purge_deleted(&mut self, today: Date, now: DateTime<Utc>, keep_days: u32) -> usize {
        let cutoff = now - chrono::Duration::days(i64::from(keep_days));
        let oldest_date = today - chrono::Duration::days(i64::from(keep_days));
        let before =
            self.todos.len() + self.notes.len() + self.note_lists.len() + self.countdowns.len();
        // Repeating occurrences are removed only once their day is well past, so a
        // deleted future occurrence is not regenerated.
        self.todos.retain(|t| {
            t.deleted_at
                .is_none_or(|d| d > cutoff || t.date.is_some_and(|date| date >= oldest_date))
        });
        self.notes
            .retain(|n| n.deleted_at.is_none_or(|d| d > cutoff));
        self.note_lists
            .retain(|l| l.deleted_at.is_none_or(|d| d > cutoff));
        self.countdowns
            .retain(|c| c.deleted_at.is_none_or(|d| d > cutoff));
        self.tags.retain(|tag| {
            self.todos
                .iter()
                .any(|t| t.is_alive() && t.tags.contains(&tag.name))
                || self
                    .notes
                    .iter()
                    .any(|n| n.is_alive() && n.tags.contains(&tag.name))
        });
        before
            - (self.todos.len() + self.notes.len() + self.note_lists.len() + self.countdowns.len())
    }

    /// Run once at start-up and again whenever the date changes.
    pub fn daily_pass(
        &mut self,
        today: Date,
        options: &DailyOptions,
        now: DateTime<Utc>,
    ) -> PassReport {
        let repaired = self.repair(now);
        let generated = self.generate_repeats(today, options.ahead_days, now);
        let carried = self.carry_over(today, options.auto_carry, now).len();
        let purged = self.purge_deleted(today, now, options.keep_days);
        PassReport {
            repaired,
            generated,
            carried,
            purged,
        }
    }

    // ----- sync

    /// Merge another copy of the store (downloaded from WebDAV) into this one.
    /// For every item the most recently updated version wins; deletions count
    /// as updates because deleted items are kept as tombstones.
    pub fn merge(&mut self, remote: &Store) -> MergeReport {
        let mut report = MergeReport::default();
        merge_entities(&mut self.todos, &remote.todos, &mut report);
        merge_entities(&mut self.note_lists, &remote.note_lists, &mut report);
        merge_entities(&mut self.notes, &remote.notes, &mut report);
        merge_entities(&mut self.countdowns, &remote.countdowns, &mut report);
        for tag in &remote.tags {
            if self.tag(&tag.name).is_none() {
                self.tags.push(tag.clone());
            }
        }
        report
    }

    // ----- persistence

    pub fn parse(bytes: &[u8]) -> Result<Store, serde_json::Error> {
        serde_json::from_slice(bytes)
    }

    /// Human-readable JSON; the same text is written locally and uploaded to WebDAV.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Load the store from `path`; a missing file is an empty store.
    pub fn load(path: &Path) -> Result<Store, LoadError> {
        match fs::read(path) {
            Ok(bytes) => Self::parse(&bytes).map_err(|e| LoadError::Parse(e.to_string())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Store::new()),
            Err(e) => Err(e.into()),
        }
    }

    /// Write the store to `path` atomically (write to a temp file, then rename over).
    pub fn save(&self, path: &Path) -> io::Result<()> {
        write_atomic(path, self.to_json().as_bytes())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("无法读取数据文件：{0}")]
    Io(#[from] io::Error),
    #[error("数据文件已损坏：{0}")]
    Parse(String),
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        query::DaySummary,
        testutil::{at, d},
        text,
    };

    const DAY: Date = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
    const OPTIONS: DailyOptions = DailyOptions {
        auto_carry: true,
        ahead_days: 60,
        keep_days: 30,
    };

    fn titles(store: &Store, day: Date) -> Vec<String> {
        store
            .top_level_on(Some(day))
            .into_iter()
            .map(|t| t.title.clone())
            .collect()
    }

    fn add(store: &mut Store, title: &str, date: Date) -> Id {
        store.add_todo(
            TodoInput {
                title: title.into(),
                date: Some(date),
                ..Default::default()
            },
            at(0),
        )
    }

    fn daily_chain(store: &mut Store) -> Id {
        let seed = add(store, "每日站会", DAY);
        store
            .set_repeat(seed, RepeatRule::new(Freq::Daily), at(1))
            .unwrap();
        store.generate_repeats(DAY, 3, at(1));
        seed
    }

    #[test]
    fn new_todos_go_to_the_end_of_their_day() {
        let mut s = Store::new();
        let a = add(&mut s, "A", DAY);
        let b = add(&mut s, "B", DAY);
        add(&mut s, "别的日子", d(2026, 11, 29));
        let c = s.add_todo(
            TodoInput {
                title: "C".into(),
                date: Some(DAY),
                after: Some(a),
                ..Default::default()
            },
            at(1),
        );
        assert_eq!(
            titles(&s, DAY),
            ["A", "C", "B"],
            "inserted after its anchor"
        );
        assert!(s.get(a).unwrap().order < s.get(c).unwrap().order);
        assert!(s.get(c).unwrap().order < s.get(b).unwrap().order);
    }

    #[test]
    fn titles_carry_tags_and_tag_colors_are_stable() {
        let mut s = Store::new();
        let id = s.add_todo(
            TodoInput {
                title: "[工作][急] 写周报".into(),
                date: Some(DAY),
                ..Default::default()
            },
            at(0),
        );
        let t = s.get(id).unwrap();
        assert_eq!(t.title, "写周报");
        assert_eq!(t.tags, ["工作", "急"]);
        assert_eq!(s.all_tags().len(), 2);
        assert_eq!(s.tag("工作").unwrap().color, Color::for_tag("工作"));

        s.update_todo(id, at(1), |t| t.title = "[工作] 写周报 v2".into())
            .unwrap();
        assert_eq!(
            s.get(id).unwrap().tags,
            ["工作", "急"],
            "existing tags are kept and not duplicated"
        );
        assert_eq!(s.get(id).unwrap().title, "写周报 v2");
    }

    #[test]
    fn sub_todos_share_the_parents_day_and_live_and_die_with_it() {
        let mut s = Store::new();
        let parent = add(&mut s, "父", DAY);
        let child = s.add_todo(
            TodoInput {
                title: "子".into(),
                date: Some(d(2026, 12, 5)),
                parent_id: Some(parent),
                ..Default::default()
            },
            at(1),
        );
        let grandchild = s.add_todo(
            TodoInput {
                title: "孙".into(),
                parent_id: Some(child),
                ..Default::default()
            },
            at(2),
        );
        assert_eq!(
            s.get(child).unwrap().date,
            Some(DAY),
            "ignores its own date"
        );
        assert_eq!(s.get(grandchild).unwrap().date, Some(DAY));

        s.move_todo(parent, Some(d(2026, 12, 2)), at(3)).unwrap();
        assert_eq!(s.get(child).unwrap().date, Some(d(2026, 12, 2)));
        assert_eq!(s.get(grandchild).unwrap().date, Some(d(2026, 12, 2)));
        assert_eq!(titles(&s, d(2026, 12, 2)), ["父"]);

        assert_eq!(s.delete_todo(parent, at(4)), 3, "cascades to sub-todos");
        assert!(!s.get(grandchild).unwrap().is_alive());
        assert!(
            s.get(grandchild).unwrap().deleted_at.is_some(),
            "kept as a tombstone for sync"
        );
    }

    #[test]
    fn completing_records_the_day() {
        let mut s = Store::new();
        let id = add(&mut s, "任务", DAY);
        s.set_done(id, true, d(2026, 12, 1), at(1)).unwrap();
        assert_eq!(
            (s.get(id).unwrap().done, s.get(id).unwrap().done_on),
            (true, Some(d(2026, 12, 1)))
        );
        s.set_done(id, false, d(2026, 12, 1), at(2)).unwrap();
        assert_eq!(
            (s.get(id).unwrap().done, s.get(id).unwrap().done_on),
            (false, None)
        );
        assert_eq!(
            s.set_done(Id::new(), true, DAY, at(2)),
            Err(StoreError::NotFound)
        );
    }

    #[test]
    fn set_day_done_touches_every_todo_of_that_day() {
        let mut s = Store::new();
        let a = add(&mut s, "A", DAY);
        let b = add(&mut s, "B", DAY);
        let other = add(&mut s, "别的日子", d(2026, 12, 1));
        assert_eq!(s.set_day_done(DAY, true, DAY, at(1)), 2);
        assert!(s.get(a).unwrap().done && s.get(b).unwrap().done);
        assert!(!s.get(other).unwrap().done);
        assert_eq!(s.day_summary(DAY), DaySummary { total: 2, done: 2 });
    }

    #[test]
    fn reorder_moves_to_top_and_after_a_neighbour() {
        let mut s = Store::new();
        let a = add(&mut s, "A", DAY);
        let b = add(&mut s, "B", DAY);
        let c = add(&mut s, "C", DAY);
        s.reorder_after(c, None, at(1));
        assert_eq!(titles(&s, DAY), ["C", "A", "B"]);
        s.reorder_after(a, Some(b), at(2));
        assert_eq!(titles(&s, DAY), ["C", "B", "A"]);

        // Squeeze until the gaps run out; the list is renumbered but keeps its order.
        let mut prev = b;
        for i in 0..40 {
            let id = add(&mut s, &format!("插入 {i}"), DAY);
            s.reorder_after(id, Some(prev), at(3));
            prev = id;
        }
        let now = titles(&s, DAY);
        assert_eq!(&now[..3], ["C", "B", "插入 0"]);
        assert_eq!(&now[41..], ["插入 39", "A"]);
        assert_eq!(now.len(), 43);
        let expected: Vec<String> = std::iter::once("C".to_string())
            .chain(std::iter::once("B".to_string()))
            .chain((0..40).map(|i| format!("插入 {i}")))
            .chain(std::iter::once("A".to_string()))
            .collect();
        assert_eq!(now, expected);
        let orders: Vec<f64> = s
            .top_level_on(Some(DAY))
            .into_iter()
            .map(|t| t.order)
            .collect();
        assert!(
            orders.windows(2).all(|w| w[0] <= w[1]),
            "sort keys stay monotonic"
        );
        assert!(orders.iter().all(|o| o.is_finite()));
    }

    #[test]
    fn finished_todos_sort_after_open_ones_but_keep_their_place() {
        let mut s = Store::new();
        let a = add(&mut s, "A", DAY);
        let b = add(&mut s, "B", DAY);
        let c = add(&mut s, "C", DAY);
        s.set_done(b, true, DAY, at(1)).unwrap();
        assert_eq!(titles(&s, DAY), ["A", "C", "B"]);
        s.set_done(b, false, DAY, at(2)).unwrap();
        assert_eq!(titles(&s, DAY), ["A", "B", "C"]);
        s.update_todo(c, at(3), |t| t.pinned = true).unwrap();
        assert_eq!(titles(&s, DAY), ["C", "A", "B"], "pinned first");
        let _ = a;
    }

    #[test]
    fn repeating_todo_generates_one_todo_per_occurrence() {
        let mut s = Store::new();
        let seed = add(&mut s, "每日站会", DAY);
        s.update_todo(seed, at(1), |t| {
            t.color = Some(Color::Blue);
            t.remind_at = Some(NaiveTime::from_hms_opt(9, 30, 0).unwrap());
            t.tags = vec!["工作".into()];
        })
        .unwrap();
        s.set_repeat(seed, RepeatRule::new(Freq::Daily), at(2))
            .unwrap();
        assert_eq!(s.generate_repeats(DAY, 3, at(2)), 3, "Dec 1..3");

        let first = s.top_level_on(Some(d(2026, 12, 1)))[0];
        assert_eq!(first.title, "每日站会");
        assert_eq!(first.color, Some(Color::Blue));
        assert_eq!(first.remind_at, s.get(seed).unwrap().remind_at);
        assert_eq!(first.tags, ["工作"]);
        assert_eq!(
            first.series.unwrap().series_id,
            s.get(seed).unwrap().series.unwrap().series_id
        );
        assert_ne!(first.id, seed);
        assert!(!first.done);

        assert_eq!(s.generate_repeats(DAY, 3, at(3)), 0, "idempotent");
        assert_eq!(s.generate_repeats(DAY, 6, at(3)), 3, "extends the horizon");
        assert_eq!(titles(&s, d(2026, 12, 6)), ["每日站会"]);
    }

    #[test]
    fn edits_stay_local_until_applied_to_later_occurrences() {
        let mut s = Store::new();
        let seed = daily_chain(&mut s);
        s.update_todo(seed, at(2), |t| t.title = "站会（新）".into())
            .unwrap();
        assert_eq!(
            titles(&s, d(2026, 12, 1)),
            ["每日站会"],
            "other days untouched"
        );

        assert_eq!(
            s.apply_to_later(seed, at(3)).unwrap(),
            3,
            "Dec 1..3 replaced"
        );
        assert_eq!(s.generate_repeats(DAY, 3, at(3)), 3);
        assert_eq!(titles(&s, d(2026, 12, 1)), ["站会（新）"]);
        assert_eq!(titles(&s, d(2026, 12, 3)), ["站会（新）"]);
        assert_eq!(
            s.day_summary(d(2026, 12, 1)),
            DaySummary { total: 1, done: 0 },
            "old ones are gone, not duplicated"
        );
    }

    #[test]
    fn applying_a_middle_occurrence_ends_the_old_chain_there() {
        let mut s = Store::new();
        let seed = daily_chain(&mut s);
        let dec_2 = s.top_level_on(Some(d(2026, 12, 2)))[0].id;
        s.update_todo(dec_2, at(2), |t| t.title = "新模板".into())
            .unwrap();
        assert_eq!(s.apply_to_later(dec_2, at(3)).unwrap(), 1, "Dec 3 replaced");
        s.generate_repeats(DAY, 5, at(3));
        assert_eq!(
            s.get(seed).unwrap().repeat.unwrap().end,
            End::On(d(2026, 12, 1)),
            "old chain stops before Dec 2"
        );
        assert_eq!(
            titles(&s, d(2026, 12, 1)),
            ["每日站会"],
            "earlier days untouched"
        );
        assert_eq!(titles(&s, d(2026, 12, 2)), ["新模板"]);
        assert_eq!(titles(&s, d(2026, 12, 3)), ["新模板"]);
        assert_eq!(
            titles(&s, d(2026, 12, 5)),
            ["新模板"],
            "regenerated from Dec 2"
        );
    }

    #[test]
    fn a_deleted_occurrence_is_not_regenerated() {
        let mut s = Store::new();
        daily_chain(&mut s);
        let dec_1 = s.top_level_on(Some(d(2026, 12, 1)))[0].id;
        s.delete_todo(dec_1, at(2));
        assert_eq!(
            s.generate_repeats(d(2026, 12, 3), 3, at(3)),
            3,
            "backfills Nov 26.. and adds Dec 4..6"
        );
        assert!(titles(&s, d(2026, 12, 1)).is_empty(), "stays deleted");
        assert_eq!(titles(&s, d(2026, 12, 2)), ["每日站会"]);
        assert_eq!(titles(&s, d(2026, 12, 6)), ["每日站会"]);
        assert_eq!(
            s.day_summary(d(2026, 12, 3)),
            DaySummary { total: 1, done: 0 }
        );
    }

    #[test]
    fn deleting_the_whole_chain_except_the_seed_keeps_it_alive() {
        let mut s = Store::new();
        let seed = daily_chain(&mut s);
        for day in [1, 2, 3] {
            let id = s.top_level_on(Some(d(2026, 12, day)))[0].id;
            s.delete_todo(id, at(2));
        }
        assert_eq!(s.generate_repeats(DAY, 3, at(3)), 0, "nothing comes back");
        assert!(s.get(seed).unwrap().is_alive());
    }

    #[test]
    fn changing_the_rule_reseeds_from_that_occurrence() {
        let mut s = Store::new();
        let seed = daily_chain(&mut s);
        let dec_1 = s.top_level_on(Some(d(2026, 12, 1)))[0].id;
        s.set_repeat(
            dec_1,
            RepeatRule::weekly(Weekdays::new(&[Weekday::Mon, Weekday::Wed])),
            at(2),
        )
        .unwrap();
        assert_eq!(
            s.generate_repeats(DAY, 10, at(2)),
            3,
            "Dec 2, Dec 7 and Dec 9 are created"
        );

        assert!(
            s.get(seed).unwrap().is_alive(),
            "earlier occurrence untouched"
        );
        assert_eq!(
            s.get(seed).unwrap().repeat.unwrap().end,
            End::On(DAY),
            "the old chain ends the day before"
        );
        assert_eq!(titles(&s, d(2026, 12, 1)), ["每日站会"]);
        assert_eq!(
            titles(&s, d(2026, 12, 2)),
            ["每日站会"],
            "regenerated on a Wednesday"
        );
        assert!(
            titles(&s, d(2026, 12, 3)).is_empty(),
            "the old daily occurrence is gone"
        );
        assert!(
            titles(&s, d(2026, 12, 4)).is_empty(),
            "and no daily occurrences after it"
        );
        assert_eq!(titles(&s, d(2026, 12, 7)), ["每日站会"], "Monday");
        assert!(titles(&s, d(2026, 12, 8)).is_empty());
        assert_eq!(titles(&s, d(2026, 12, 9)), ["每日站会"], "Wednesday");

        // Re-saving the same rule is a no-op, so later edits to other days survive.
        s.update_todo(s.top_level_on(Some(d(2026, 12, 9)))[0].id, at(3), |t| {
            t.title = "改过的".into()
        })
        .unwrap();
        s.set_repeat(
            dec_1,
            RepeatRule::weekly(Weekdays::new(&[Weekday::Mon, Weekday::Wed])),
            at(4),
        )
        .unwrap();
        assert_eq!(titles(&s, d(2026, 12, 9)), ["改过的"]);
    }

    #[test]
    fn rule_end_conditions_limit_generation() {
        let mut s = Store::new();
        let seed = add(&mut s, "三次", DAY);
        s.set_repeat(
            seed,
            RepeatRule {
                end: End::After(3),
                ..RepeatRule::new(Freq::Daily)
            },
            at(1),
        )
        .unwrap();
        assert_eq!(
            s.generate_repeats(DAY, 10, at(1)),
            2,
            "the seed counts as the first"
        );
        assert_eq!(titles(&s, d(2026, 12, 2)), ["三次"]);
        assert!(titles(&s, d(2026, 12, 3)).is_empty());
    }

    #[test]
    fn weekday_chain_skips_weekends() {
        let mut s = Store::new();
        let seed = add(&mut s, "工作日", DAY);
        s.set_repeat(seed, RepeatRule::weekly(Weekdays::WORKDAYS), at(1))
            .unwrap();
        assert_eq!(s.generate_repeats(DAY, 7, at(1)), 5, "Dec 1-4 and Dec 7");
        assert!(titles(&s, d(2026, 12, 5)).is_empty(), "Saturday");
        assert_eq!(titles(&s, d(2026, 12, 7)), ["工作日"]);
    }

    #[test]
    fn lunar_birthday_repeats_yearly() {
        let mut s = Store::new();
        let mid_autumn_2024 = d(2024, 9, 17);
        let seed = add(&mut s, "妈妈生日", mid_autumn_2024);
        s.set_repeat(
            seed,
            RepeatRule {
                lunar: true,
                ..RepeatRule::new(Freq::Yearly)
            },
            at(1),
        )
        .unwrap();
        assert_eq!(s.generate_repeats(d(2025, 1, 1), 365, at(1)), 1);
        assert_eq!(titles(&s, d(2025, 10, 6)), ["妈妈生日"]);
    }

    #[test]
    fn occurrences_cannot_move_until_detached() {
        let mut s = Store::new();
        let seed = daily_chain(&mut s);
        let dec_1 = s.top_level_on(Some(d(2026, 12, 1)))[0].id;
        assert_eq!(
            s.move_todo(dec_1, Some(d(2026, 12, 5)), at(2)),
            Err(StoreError::RepeatingCannotMove)
        );
        assert_eq!(titles(&s, d(2026, 12, 1)), ["每日站会"], "unmoved");
        assert_eq!(s.move_todos(&[dec_1, seed], Some(d(2026, 12, 5)), at(2)), 0);
        s.update_todo(dec_1, at(2), |t| t.date = Some(d(2026, 12, 5)))
            .unwrap();
        assert_eq!(
            s.get(dec_1).unwrap().date,
            Some(d(2026, 12, 1)),
            "generic edits cannot move it either"
        );

        s.clear_repeat(dec_1, at(3)).unwrap();
        assert!(!s.get(dec_1).unwrap().is_repeating());
        s.move_todo(dec_1, Some(d(2026, 12, 5)), at(3)).unwrap();
        assert_eq!(titles(&s, d(2026, 12, 5)), ["每日站会"]);
        assert_eq!(
            titles(&s, d(2026, 12, 2)),
            ["每日站会"],
            "the chain goes on"
        );
    }

    #[test]
    fn repeating_needs_a_date_and_leaves_the_parent() {
        let mut s = Store::new();
        let inbox = s.add_todo(
            TodoInput {
                title: "收集箱".into(),
                ..Default::default()
            },
            at(0),
        );
        assert_eq!(
            s.set_repeat(inbox, RepeatRule::new(Freq::Daily), at(1)),
            Err(StoreError::NeedsDate)
        );

        let parent = add(&mut s, "父", DAY);
        let child = s.add_todo(
            TodoInput {
                title: "子".into(),
                parent_id: Some(parent),
                ..Default::default()
            },
            at(1),
        );
        s.set_repeat(child, RepeatRule::new(Freq::Daily), at(2))
            .unwrap();
        assert_eq!(s.get(child).unwrap().parent_id, None, "becomes top-level");
    }

    #[test]
    fn delete_series_from_removes_the_rest_of_the_chain() {
        let mut s = Store::new();
        let seed = daily_chain(&mut s);
        let dec_1 = s.top_level_on(Some(d(2026, 12, 1)))[0].id;
        assert_eq!(s.delete_series_from(dec_1, at(2)), 3);
        assert!(s.get(seed).unwrap().is_alive());
        for day in [1, 2, 3] {
            assert!(titles(&s, d(2026, 12, day)).is_empty());
        }
        assert_eq!(s.generate_repeats(DAY, 3, at(3)), 0, "not regenerated");
    }

    #[test]
    fn moving_to_inbox_and_back() {
        let mut s = Store::new();
        let id = add(&mut s, "任务", DAY);
        s.move_todo(id, None, at(1)).unwrap();
        assert_eq!(s.top_level_on(None).len(), 1);
        assert!(titles(&s, DAY).is_empty());
        s.move_todo(id, Some(d(2026, 12, 3)), at(2)).unwrap();
        assert_eq!(titles(&s, d(2026, 12, 3)), ["任务"]);
    }

    #[test]
    fn carry_over_moves_open_todos_respecting_opt_out() {
        let mut s = Store::new();
        let today = d(2026, 12, 1);
        let moved = add(&mut s, "过期待办", d(2026, 11, 28));
        let done = add(&mut s, "已完成", d(2026, 11, 28));
        s.set_done(done, true, d(2026, 11, 28), at(1)).unwrap();
        let opted_out = add(&mut s, "不延期", d(2026, 11, 29));
        s.update_todo(opted_out, at(1), |t| t.auto_carry = Some(false))
            .unwrap();
        let repeating = add(&mut s, "重复", d(2026, 11, 29));
        s.set_repeat(repeating, RepeatRule::new(Freq::Daily), at(1))
            .unwrap();
        let future = add(&mut s, "将来", d(2026, 12, 5));
        let with_child = add(&mut s, "带子待办", d(2026, 11, 28));
        let child = s.add_todo(
            TodoInput {
                title: "子".into(),
                parent_id: Some(with_child),
                ..Default::default()
            },
            at(1),
        );
        let once_before = add(&mut s, "之前延期过", d(2026, 11, 28));
        s.update_todo(once_before, at(1), |t| {
            t.carried_from = Some(d(2026, 11, 20))
        })
        .unwrap();

        let carried = s.carry_over(today, true, at(2));
        assert_eq!(carried.len(), 3);
        assert_eq!(s.get(moved).unwrap().date, Some(today));
        assert_eq!(s.get(moved).unwrap().carried_from, Some(d(2026, 11, 28)));
        assert_eq!(
            s.get(once_before).unwrap().carried_from,
            Some(d(2026, 11, 20)),
            "keeps the original date"
        );
        assert_eq!(
            s.get(child).unwrap().date,
            Some(today),
            "children come along"
        );
        assert_eq!(
            s.get(done).unwrap().date,
            Some(d(2026, 11, 28)),
            "finished todos stay in history"
        );
        assert_eq!(s.get(opted_out).unwrap().date, Some(d(2026, 11, 29)));
        assert_eq!(
            s.get(repeating).unwrap().date,
            Some(d(2026, 11, 29)),
            "repeating todos never carry"
        );
        assert_eq!(s.get(future).unwrap().date, Some(d(2026, 12, 5)));
        assert_eq!(
            titles(&s, today),
            ["过期待办", "带子待办", "之前延期过"],
            "keep their relative order"
        );
    }

    #[test]
    fn a_todo_can_opt_in_when_carry_over_is_off_globally() {
        let mut s = Store::new();
        let today = d(2026, 12, 1);
        let plain = add(&mut s, "普通", d(2026, 11, 28));
        let eager = add(&mut s, "要延期", d(2026, 11, 28));
        s.update_todo(eager, at(1), |t| t.auto_carry = Some(true))
            .unwrap();
        assert_eq!(s.carry_over(today, false, at(2)).len(), 1);
        assert_eq!(s.get(plain).unwrap().date, Some(d(2026, 11, 28)));
        assert_eq!(s.get(eager).unwrap().date, Some(today));
    }

    #[test]
    fn purge_respects_the_grace_period_and_keeps_future_occurrences() {
        let mut s = Store::new();
        let long_ago: DateTime<Utc> = "2026-11-01T00:00:00Z".parse().unwrap();
        let old = add(&mut s, "很早删除", d(2026, 11, 10));
        s.delete_todo(old, long_ago);
        let recent = add(&mut s, "刚删除", d(2026, 11, 10));
        let now = at(60 * 24 * 10);
        s.delete_todo(recent, now);
        let future = add(&mut s, "将来的重复", d(2026, 12, 20));
        s.delete_todo(future, long_ago);

        let today = d(2026, 12, 20);
        assert_eq!(
            s.purge_deleted(today, now, 30),
            1,
            "only the old past-dated one"
        );
        assert!(!s.todos.iter().any(|t| t.id == old));
        assert!(s.todos.iter().any(|t| t.id == recent));
        assert!(
            s.todos.iter().any(|t| t.id == future),
            "needed so the occurrence is not regenerated"
        );
    }

    #[test]
    fn repair_fixes_inconsistent_data() {
        let mut s = Store::new();
        let parent = add(&mut s, "父", DAY);
        let orphan = add(&mut s, "孤儿", DAY);
        let stray_child = add(&mut s, "日期不对的子待办", d(2026, 12, 9));
        let half_repeating = add(&mut s, "半截重复", DAY);
        let finite = add(&mut s, "顺序坏了", DAY);
        {
            let copy = s.get(parent).unwrap().clone();
            let mut newer = copy.clone();
            newer.title = "较新的副本".into();
            newer.updated_at = at(9);
            s.todos.push(newer);
            s.todos.push(copy);
        }
        s.get_mut(orphan).unwrap().parent_id = Some(Id::new());
        s.get_mut(stray_child).unwrap().parent_id = Some(parent);
        s.get_mut(half_repeating).unwrap().series = Some(SeriesRef {
            series_id: Id::new(),
            start: DAY,
        });
        s.get_mut(finite).unwrap().order = f64::NAN;

        assert_eq!(s.repair(at(10)), 6, "1 duplicate + 5 fixed rows");
        assert_eq!(s.todos.iter().filter(|t| t.id == parent).count(), 1);
        assert_eq!(
            s.get(parent).unwrap().title,
            "较新的副本",
            "keeps the most recent copy"
        );
        assert_eq!(s.get(orphan).unwrap().parent_id, None, "becomes top-level");
        assert_eq!(
            s.get(stray_child).unwrap().date,
            Some(DAY),
            "follows its parent"
        );
        assert!(!s.get(half_repeating).unwrap().is_repeating());
        assert!(s.get(finite).unwrap().order.is_finite());
    }

    #[test]
    fn daily_pass_runs_every_step() {
        let mut s = Store::new();
        let seed = add(&mut s, "每日站会", d(2026, 11, 29));
        s.set_repeat(seed, RepeatRule::new(Freq::Daily), at(0))
            .unwrap();
        add(&mut s, "昨天的", d(2026, 11, 29));
        let now = at(60 * 24);
        let report = s.daily_pass(DAY, &OPTIONS, now);
        assert_eq!(report.generated, 61, "today plus 60 days ahead");
        assert_eq!(report.carried, 1);
        assert_eq!(titles(&s, DAY), ["每日站会", "昨天的"]);
    }

    #[test]
    fn pasted_lines_become_todos() {
        let mut s = Store::new();
        let lines = text::parse_todo_lines("1. 检查邮件\n2. [x] 已完成\n3. [工作] 周报");
        let ids = s.add_lines(&lines, Some(DAY), DAY, at(1));
        assert_eq!(ids.len(), 3);
        assert!(s.get(ids[1]).unwrap().done);
        assert_eq!(s.get(ids[2]).unwrap().tags, ["工作"]);
        assert_eq!(titles(&s, DAY), ["检查邮件", "周报", "已完成"], "done last");
    }

    #[test]
    fn duplicate_strips_completion_and_repetition() {
        let mut s = Store::new();
        let seed = daily_chain(&mut s);
        let copy = s.duplicate(seed).unwrap();
        assert_eq!(copy.title, "每日站会");
        assert_eq!(copy.date, Some(DAY));
        let id = s.add_todo(copy, at(3));
        assert!(!s.get(id).unwrap().is_repeating());
        assert_ne!(id, seed);
    }

    #[test]
    fn notes_boards_and_ordering() {
        let mut s = Store::new();
        let list = s.add_note_list("便签", at(0));
        let second = s.add_note_list("灵感", at(1));
        let a = s.add_note(list, "[灵感] 第一个", at(2));
        let b = s.add_note(list, "第二个", at(3));
        assert_eq!(s.notes.iter().find(|n| n.id == a).unwrap().text, "第一个");
        assert_eq!(
            s.notes_of(list).iter().map(|n| n.id).collect::<Vec<_>>(),
            [a, b]
        );

        s.update_note(b, at(4), |n| n.pinned = true).unwrap();
        assert_eq!(
            s.notes_of(list).iter().map(|n| n.id).collect::<Vec<_>>(),
            [b, a],
            "pinned first"
        );
        s.update_note(b, at(5), |n| n.pinned = false).unwrap();
        s.reorder_note_after(b, None, at(6));
        assert_eq!(
            s.notes_of(list).iter().map(|n| n.id).collect::<Vec<_>>(),
            [b, a],
            "moved to the top"
        );

        assert_eq!(s.note_lists().len(), 2);
        assert!(s.tag("灵感").is_some(), "tag created from the note");
        s.delete_note_list(list, at(7));
        assert_eq!(s.note_lists().len(), 1);
        assert_eq!(s.note_lists()[0].id, second);
        assert!(!s.notes.iter().any(|n| n.is_alive() && n.list_id == list));
    }

    #[test]
    fn countdowns() {
        let mut s = Store::new();
        let time = NaiveTime::from_hms_opt(18, 0, 0).unwrap();
        let a = s.add_countdown("下班", CountdownRepeat::Daily, time, at(0));
        let b = s.add_countdown(
            "晨会",
            CountdownRepeat::Weekly {
                weekdays: Weekdays::new(&[Weekday::Mon]),
            },
            time,
            at(1),
        );
        assert_eq!(
            s.countdown_list().iter().map(|c| c.id).collect::<Vec<_>>(),
            [a, b]
        );
        s.update_countdown(a, at(2), |c| c.enabled = false).unwrap();
        assert!(!s.countdown_list()[0].enabled);
        s.delete_countdown(b, at(3));
        assert_eq!(s.countdown_list().len(), 1);
        assert_eq!(
            s.update_countdown(b, at(4), |_| {}),
            Err(StoreError::NotFound)
        );
    }

    #[test]
    fn save_and_load_round_trip() {
        let mut s = Store::new();
        daily_chain(&mut s);
        let list = s.add_note_list("便签", at(0));
        s.add_note(list, "便签内容", at(1));
        let dir = std::env::temp_dir().join(format!("todo-core-test-{}", Id::new()));
        let path = dir.join("nested").join("store.json");
        assert!(
            Store::load(&path).unwrap().todos.is_empty(),
            "missing file is an empty store"
        );
        s.save(&path).unwrap();
        assert_eq!(Store::load(&path).unwrap(), s);
        assert!(
            !path.with_extension("tmp").exists(),
            "temp file renamed away"
        );

        fs::write(&path, b"{ broken").unwrap();
        assert!(matches!(Store::load(&path), Err(LoadError::Parse(_))));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn older_files_without_new_fields_still_load() {
        let json = r#"{"todos":[{"id":"018f4a6c-0000-7000-8000-000000000001","title":"旧数据","date":"2026-11-30","created_at":"2026-11-30T08:00:00Z","updated_at":"2026-11-30T08:00:00Z"}],"unknown_field":1}"#;
        let s = Store::parse(json.as_bytes()).unwrap();
        assert_eq!(s.todos[0].title, "旧数据");
        assert_eq!(s.todos[0].tags, Vec::<String>::new());
        assert_eq!(s.version, SCHEMA_VERSION);
    }
}
