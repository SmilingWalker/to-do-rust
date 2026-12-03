//! Todo details: title, note, color, day, reminder and repetition.

use chrono::NaiveTime;
use dioxus::prelude::*;
use todo_core::{Color, Date, End, Freq, Id, RepeatRule, Weekday, Weekdays};

use crate::{
    components::{fields, Icon, Switch},
    state::App,
};

/// The repetition being edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RepeatDraft {
    enabled: bool,
    freq: Freq,
    weekdays: Weekdays,
    interval: u16,
    lunar: bool,
    /// 0 = never ends.
    count: u32,
}

impl RepeatDraft {
    fn of(rule: Option<RepeatRule>) -> Self {
        match rule {
            Some(rule) => RepeatDraft {
                enabled: true,
                freq: rule.freq,
                weekdays: rule.weekdays,
                interval: rule.interval,
                lunar: rule.lunar,
                count: match rule.end {
                    End::After(count) => count,
                    _ => 0,
                },
            },
            None => RepeatDraft {
                enabled: false,
                freq: Freq::Daily,
                weekdays: Weekdays::WORKDAYS,
                interval: 1,
                lunar: false,
                count: 0,
            },
        }
    }

    fn rule(self) -> Option<RepeatRule> {
        self.enabled.then(|| {
            RepeatRule {
                freq: self.freq,
                interval: self.interval.max(1),
                weekdays: if self.freq == Freq::Weekly {
                    self.weekdays
                } else {
                    Weekdays::NONE
                },
                end: if self.count > 0 {
                    End::After(self.count)
                } else {
                    End::Never
                },
                lunar: self.lunar,
            }
            .normalized()
        })
    }
}

/// The buttons of the repetition control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Off,
    Daily,
    Weekly,
    Monthly,
    Yearly,
    Lunar,
}

const CHOICES: [(&str, Choice); 6] = [
    ("不重复", Choice::Off),
    ("每天", Choice::Daily),
    ("每周", Choice::Weekly),
    ("每月", Choice::Monthly),
    ("每年", Choice::Yearly),
    ("农历每年", Choice::Lunar),
];

impl Choice {
    fn of(draft: RepeatDraft) -> Choice {
        if !draft.enabled {
            return Choice::Off;
        }
        match (draft.freq, draft.lunar) {
            (Freq::Daily, _) => Choice::Daily,
            (Freq::Weekly, _) => Choice::Weekly,
            (Freq::Monthly, _) => Choice::Monthly,
            (Freq::Yearly, true) => Choice::Lunar,
            (Freq::Yearly, false) => Choice::Yearly,
        }
    }

    fn apply(self, draft: RepeatDraft) -> RepeatDraft {
        match self {
            Choice::Off => RepeatDraft {
                enabled: false,
                ..draft
            },
            Choice::Daily => RepeatDraft {
                enabled: true,
                freq: Freq::Daily,
                lunar: false,
                ..draft
            },
            Choice::Weekly => RepeatDraft {
                enabled: true,
                freq: Freq::Weekly,
                lunar: false,
                ..draft
            },
            Choice::Monthly => RepeatDraft {
                enabled: true,
                freq: Freq::Monthly,
                lunar: false,
                ..draft
            },
            Choice::Yearly => RepeatDraft {
                enabled: true,
                freq: Freq::Yearly,
                lunar: false,
                ..draft
            },
            Choice::Lunar => RepeatDraft {
                enabled: true,
                freq: Freq::Yearly,
                lunar: true,
                ..draft
            },
        }
    }
}

fn unit(freq: Freq) -> &'static str {
    match freq {
        Freq::Daily => "天",
        Freq::Weekly => "周",
        Freq::Monthly => "个月",
        Freq::Yearly => "年",
    }
}

/// `HH:MM` text to a time; empty or invalid text clears the reminder.
fn parse_time(text: &str) -> Option<NaiveTime> {
    let (hour, minute) = text.split_once(':')?;
    NaiveTime::from_hms_opt(hour.parse().ok()?, minute.parse().ok()?, 0)
}

#[component]
pub fn TodoEditor(app: App, id: Id) -> Element {
    let Some(todo) = app.with_store(|store| store.get(id).filter(|t| t.is_alive()).cloned()) else {
        return rsx! {};
    };
    let was_repeating = todo.is_repeating();
    let original_date = todo.date;
    let today = app.today();
    let today_text = todo_core::text::iso(today);
    // The chain starts on the day the rule was first set; for new rules that is the todo's own day.
    let start = todo
        .series
        .map_or(original_date.unwrap_or(today), |series| series.start);

    let first_title = todo.title.clone();
    let first_note = todo.description.clone();
    let first_tags = todo.tags.clone();
    let first_date = original_date.map(todo_core::text::iso).unwrap_or_default();
    let first_remind = todo
        .remind_at
        .map(|time| time.format("%H:%M").to_string())
        .unwrap_or_default();
    let first_carry = todo.auto_carry.unwrap_or(true);
    let first_repeat = todo.repeat;

    // Shown once when the fields mount; after that the page owns the text
    // (see `components::fields`).
    let (init_date, init_remind) = (first_date.clone(), first_remind.clone());
    let mut title = use_signal(move || first_title.clone());
    let mut description = use_signal(move || first_note.clone());
    let mut color = use_signal(|| todo.color);
    let mut date = use_signal(move || first_date.clone());
    let mut remind = use_signal(move || first_remind.clone());
    let mut carry = use_signal(move || first_carry);
    let mut repeat = use_signal(move || RepeatDraft::of(first_repeat));
    let mut tags = use_signal(move || first_tags.clone());
    let mut tag_input = use_signal(String::new);

    let save = move || {
        let new_title = title.read().trim().to_string();
        let note = description.read().trim().to_string();
        let new_color = *color.read();
        // An empty date field means the inbox.
        let new_date = Date::parse_from_str(&date.read(), "%Y-%m-%d").ok();
        let new_remind = parse_time(&remind.read());
        let new_tags = tags.read().clone();
        let new_carry = *carry.read();
        let rule = repeat.read().rule();
        app.update_todo(id, |t| {
            if !new_title.is_empty() {
                t.title = new_title.clone();
            }
            t.description = note.clone();
            t.color = new_color;
            t.remind_at = new_remind;
            t.tags = new_tags.clone();
            if !was_repeating {
                t.auto_carry = Some(new_carry);
            }
        });
        if !was_repeating && new_date != original_date {
            app.move_todo(id, new_date);
        }
        match rule {
            Some(rule) => app.set_repeat(id, rule),
            None if was_repeating => app.clear_repeat(id),
            None => {}
        }
        app.close_panel();
    };

    let draft = *repeat.read();
    let locked = draft.enabled || was_repeating;
    let choice = Choice::of(draft);
    let tag_names: Vec<String> = tags.read().clone();
    let tag_colors = app.with_store(|store| {
        tag_names
            .iter()
            .map(|name| {
                store
                    .tag(name)
                    .map(|t| t.color)
                    .unwrap_or_else(|| Color::for_tag(name))
            })
            .collect::<Vec<Color>>()
    });

    rsx! {
        div { class: "scrim", onclick: move |_| app.close_panel() }
        div {
            class: "popover editor",
            style: "left:50%; bottom:16px; transform:translateX(-50%)",
            onclick: move |evt| evt.stop_propagation(),
            // Keys typed here must not reach the list shortcuts, except Escape,
            // which closes the editor.
            onkeydown: move |evt| {
                evt.stop_propagation();
                if evt.data().key() == Key::Escape && !evt.data().is_composing() {
                    app.close_panel();
                }
            },

            div { class: "field",
                label { r#for: "editor-title", "标题" }
                input {
                    id: "editor-title",
                    r#type: "text",
                    initial_value: "{todo.title}",
                    oninput: move |evt| title.set(evt.value()),
                    onkeydown: move |evt| {
                        if evt.data().key() == Key::Enter && !evt.data().is_composing() {
                            evt.prevent_default();
                            save();
                        }
                    },
                }
            }
            div { class: "field",
                label { r#for: "editor-note", "描述" }
                textarea {
                    id: "editor-note",
                    initial_value: "{todo.description}",
                    placeholder: "补充说明（可选）",
                    oninput: move |evt| description.set(evt.value()),
                }
            }
            div { class: "field",
                label { "颜色" }
                div { class: "swatches",
                    button {
                        class: if color.read().is_none() { "swatch none on" } else { "swatch none" },
                        title: "无颜色",
                        onclick: move |_| color.set(None),
                    }
                    for c in Color::ALL {
                        button {
                            key: "{c.index()}",
                            class: if *color.read() == Some(c) { "swatch on" } else { "swatch" },
                            style: "background:{c.hex()}",
                            onclick: move |_| color.set(Some(c)),
                        }
                    }
                }
            }
            div { class: "row2",
                div { class: "field",
                    label { "日期" }
                    div { class: "inline",
                        input {
                            id: "editor-date",
                            r#type: "date",
                            initial_value: "{init_date}",
                            disabled: locked,
                            title: if locked { "重复待办不能改期" } else { "" },
                            oninput: move |evt| date.set(evt.value()),
                        }
                        button {
                            class: "btn small",
                            disabled: locked,
                            onclick: move |_| {
                                date.set(today_text.clone());
                                fields::set_text("#editor-date", &today_text);
                            },
                            "今天"
                        }
                        button {
                            class: "btn small",
                            disabled: locked,
                            title: "移到收集箱（不设日期）",
                            onclick: move |_| {
                                date.set(String::new());
                                fields::set_text("#editor-date", "");
                            },
                            "收集箱"
                        }
                    }
                }
                div { class: "field",
                    label { "提醒" }
                    input {
                        id: "editor-time",
                        r#type: "time",
                        initial_value: "{init_remind}",
                        oninput: move |evt| remind.set(evt.value()),
                    }
                }
            }

            div { class: "field",
                label { "重复" }
                div { class: "seg",
                    for (label, pick) in CHOICES {
                        button {
                            key: "{label}",
                            class: if pick == choice { "on" } else { "" },
                            onclick: move |_| repeat.set(pick.apply(draft)),
                            "{label}"
                        }
                    }
                }
                if draft.enabled {
                    div { class: "chips", style: "margin-top:8px;align-items:center",
                        if draft.freq == Freq::Weekly {
                            for day in Weekday::ALL {
                                button {
                                    key: "{day.index()}",
                                    class: if draft.weekdays.contains(day) { "chip on" } else { "chip" },
                                    onclick: move |_| {
                                        let weekdays = if draft.weekdays.contains(day) { draft.weekdays.without(day) } else { draft.weekdays.with(day) };
                                        repeat.write().weekdays = weekdays;
                                    },
                                    "{day.zh()}"
                                }
                            }
                            span { style: "width:8px" }
                        }
                        span { "每" }
                        select {
                            value: "{draft.interval}",
                            onchange: move |evt| repeat.write().interval = evt.value().parse().unwrap_or(1),
                            option { value: "1", "1" }
                            option { value: "2", "2" }
                            option { value: "3", "3" }
                            option { value: "4", "4" }
                        }
                        span { "{unit(draft.freq)}，" }
                        select {
                            value: "{draft.count}",
                            onchange: move |evt| repeat.write().count = evt.value().parse().unwrap_or(0),
                            option { value: "0", "一直重复" }
                            option { value: "5", "共 5 次" }
                            option { value: "10", "共 10 次" }
                            option { value: "20", "共 20 次" }
                            option { value: "50", "共 50 次" }
                        }
                    }
                    p { class: "status", "{draft.rule().map(|rule| rule.describe(start)).unwrap_or_default()}" }
                }
            }

            if !locked {
                div { class: "setting-row",
                    div { class: "label",
                        span { "未完成时自动延期" }
                        span { "过了日期还没完成时，自动移到今天" }
                    }
                    Switch { on: *carry.read(), onchange: Callback::new(move |on| carry.set(on)) }
                }
            }

            div { class: "field",
                label { "标签" }
                div { class: "chips",
                    for (name, tint) in tag_names.into_iter().zip(tag_colors) {
                        button {
                            key: "{name}",
                            class: "tag",
                            style: "background:{tint.hex()}",
                            title: "点击移除标签",
                            onclick: move |_| tags.write().retain(|tag| *tag != name),
                            "{name} ×"
                        }
                    }
                    input {
                        r#type: "text",
                        style: "width:110px;height:26px;padding:0 8px;border:1px solid var(--border);border-radius:6px;background:var(--panel-2);outline:none",
                        class: "tag-input",
                        placeholder: "加标签，回车",
                        initial_value: "",
                        oninput: move |evt| tag_input.set(evt.value()),
                        onkeydown: move |evt| {
                            if evt.data().key() == Key::Enter && !evt.data().is_composing() {
                                evt.prevent_default();
                                let tag = tag_input.read().trim().to_string();
                                if !tag.is_empty() && !tags.read().contains(&tag) {
                                    tags.write().push(tag);
                                }
                                tag_input.set(String::new());
                                fields::set_text(".tag-input", "");
                            }
                        },
                    }
                }
            }

            div { class: "footer",
                button {
                    class: "btn danger",
                    onclick: move |_| app.delete_with_confirm(vec![id]),
                    Icon { name: "trash" }
                    "删除"
                }
                if was_repeating {
                    button {
                        class: "btn",
                        title: "把这次的标题、描述和规则同步到此后的重复待办",
                        onclick: move |_| {
                            save();
                            app.apply_to_later(id);
                        },
                        "应用到后续重复"
                    }
                    button {
                        class: "btn",
                        onclick: move |_| app.delete_series_from(id),
                        "删除此后全部"
                    }
                }
                span { class: "spacer" }
                button { class: "btn", onclick: move |_| app.close_panel(), "取消" }
                button { class: "btn primary", onclick: move |_| save(), "确定" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_round_trips_rules() {
        let weekly = RepeatRule::weekly(Weekdays::new(&[Weekday::Mon, Weekday::Wed]));
        let draft = RepeatDraft::of(Some(weekly));
        assert_eq!(draft.rule(), Some(weekly));
        assert_eq!(Choice::of(draft), Choice::Weekly);
        assert_eq!(RepeatDraft::of(None).rule(), None);
        assert_eq!(Choice::of(RepeatDraft::of(None)), Choice::Off);
        assert_eq!(
            RepeatDraft { count: 5, ..draft }.rule().unwrap().end,
            End::After(5)
        );
        assert_eq!(
            RepeatDraft {
                freq: Freq::Monthly,
                ..draft
            }
            .rule()
            .unwrap()
            .weekdays,
            Weekdays::NONE
        );
        assert!(Choice::Lunar.apply(draft).rule().unwrap().lunar);
        assert!(Choice::Off.apply(draft).rule().is_none());
    }

    #[test]
    fn time_parsing() {
        assert_eq!(
            parse_time("09:05"),
            Some(NaiveTime::from_hms_opt(9, 5, 0).unwrap())
        );
        assert_eq!(parse_time(""), None);
        assert_eq!(parse_time("25:00"), None);
    }
}
