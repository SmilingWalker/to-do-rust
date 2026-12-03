//! Sticky notes: short free-form notes on boards, sorted by hand.

use chrono::Datelike;
use dioxus::desktop::use_window;
use dioxus::prelude::*;
use todo_core::{Color, Date, Id};

use crate::{
    components::{drag::drag_handlers, fields, Icon},
    state::App,
    windows::{self, remember_position, use_key_forwarding, use_passive, use_stacking, Kind},
};

#[derive(Debug, Clone, PartialEq)]
struct NoteView {
    id: Id,
    text: String,
    tags: Vec<(String, Color)>,
    created: Date,
    pinned: bool,
    done: bool,
}

#[component]
pub fn NotesWindow(app: App) -> Element {
    let desktop = use_window();
    let drag = drag_handlers(desktop.clone());
    let on_down = desktop.clone();
    remember_position(app, "notes");
    use_key_forwarding();
    use_stacking(app, Kind::Notes);
    use_passive(app, Kind::Notes);
    // Make sure there is a board to write on.
    use_effect(move || {
        app.current_note_list();
    });
    let mut show_done = use_signal(|| false);
    let mut draft = use_signal(String::new);

    let opacity = app.settings.read().widgets.notes.opacity;
    let list = app.ui.peek().notes_list;
    let lists: Vec<(Id, String)> = app.with_store(|store| {
        store
            .note_lists()
            .into_iter()
            .map(|list| (list.id, list.name.clone()))
            .collect()
    });
    let list = list.or_else(|| lists.first().map(|(id, _)| *id));
    let notes: Vec<NoteView> = list
        .map(|list| {
            app.with_store(|store| {
                store
                    .notes_of(list)
                    .into_iter()
                    .filter(|note| *show_done.read() || !note.done)
                    .map(|note| NoteView {
                        id: note.id,
                        tags: note
                            .tags
                            .iter()
                            .map(|name| {
                                (
                                    name.clone(),
                                    store
                                        .tag(name)
                                        .map(|tag| tag.color)
                                        .unwrap_or_else(|| Color::for_tag(name)),
                                )
                            })
                            .collect(),
                        created: note.created_at.with_timezone(&chrono::Local).date_naive(),
                        text: note.text.clone(),
                        pinned: note.pinned,
                        done: note.done,
                    })
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default();
    let list_name = lists
        .iter()
        .find(|(id, _)| Some(*id) == list)
        .map(|(_, name)| name.clone())
        .unwrap_or_default();

    rsx! {
        div {
            class: "card",
            class: "key-root",
            onkeydown: move |evt| {
                if evt.data().key() == Key::Escape {
                    windows::hide(&app, Kind::Notes);
                }
            },
            style: "opacity:{opacity}",
            div { class: "widget-head",
                span {
                    class: "grip",
                    title: "拖动移动窗口",
                    onmousedown: move |evt| drag.down.call(evt),
                    onmousemove: move |evt| drag.r#move.call(evt),
                    onmouseup: move |evt| drag.up.call(evt),
                    "⋮⋮"
                }
                div { class: "tabs",
                    for (id, name) in lists {
                        button {
                            key: "{id}",
                            class: if Some(id) == list { "tab on" } else { "tab" },
                            title: "切换到这个便签清单",
                            onclick: move |_| app.select_note_list(id),
                            "{name}"
                        }
                    }
                    button { class: "tab", title: "新建便签清单", onclick: move |_| { app.add_note_list(&format!("便签 {}", n_lists(&app) + 1)); }, "+" }
                }
                if let Some(current) = list {
                    if n_lists(&app) > 1 {
                        button { class: "icon-btn", title: "删除当前清单", onclick: move |_| app.delete_note_list(current), Icon { name: "trash" } }
                    }
                }
                button {
                    class: "icon-btn",
                    title: if *show_done.peek() { "隐藏已完成的便签" } else { "显示已完成的便签" },
                    onclick: move |_| {
                        let next = !*show_done.read();
                        show_done.set(next);
                    },
                    Icon { name: "check" }
                }
                button { class: "icon-btn", title: "打开主窗口", onclick: move |_| windows::show_main(&app), Icon { name: "open" } }
                button { class: "icon-btn", title: "关闭", onclick: move |_| windows::hide(&app, Kind::Notes), Icon { name: "close" } }
            }
            div { class: "widget-body",
                if notes.is_empty() {
                    div { class: "empty", style: "padding:28px 12px", "「{list_name}」还没有便签" }
                }
                for note in notes {
                    div {
                        class: if note.done { "note done" } else { "note" },
                        key: "{note.id}",
                        ondoubleclick: move |_| app.set_note_done(note.id, !note.done),
                        div { class: "text", "{note.text}" }
                        div { class: "foot",
                            for (name, color) in note.tags {
                                span { class: "tag", style: "background:{color.hex()}", "{name}" }
                            }
                            if note.pinned { span { class: "badge", "置顶" } }
                            span { class: "badge", "{note.created.month()}/{note.created.day()}" }
                        }
                        div { class: "tools",
                            button { class: "icon-btn", title: if note.pinned { "取消置顶" } else { "置顶" }, onclick: move |_| app.toggle_note_pin(note.id), Icon { name: "pin" } }
                            button { class: "icon-btn", title: if note.done { "标记为未完成" } else { "标记为完成" }, onclick: move |_| app.set_note_done(note.id, !note.done), Icon { name: "check" } }
                            button { class: "icon-btn", title: "删除", onclick: move |_| app.delete_note(note.id), Icon { name: "trash" } }
                        }
                    }
                }
            }
            div { style: "display:flex",
                input {
                    class: "note-input",
                    onmousedown: move |_| windows::activate_input(&on_down),
                    placeholder: "写一条便签，回车保存；开头写 [标签] 可以分类",
                    initial_value: "",
                    oninput: move |evt| draft.set(evt.value()),
                    onkeydown: move |evt| {
                        if evt.data().is_composing() { return; }
                        match evt.data().key() {
                            Key::Enter => {
                                evt.prevent_default();
                                if let Some(list) = list {
                                    app.add_note(list, &draft.read());
                                }
                                draft.set(String::new());
                                fields::set_text(fields::NOTE, "");
                            }
                            Key::Escape => windows::hide(&app, Kind::Notes),
                            _ => {}
                        }
                    },
                }
            }
        }
    }
}

fn n_lists(app: &App) -> usize {
    app.with_store(|store| store.note_lists().len())
}
