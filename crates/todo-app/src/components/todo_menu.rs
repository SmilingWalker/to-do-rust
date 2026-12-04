//! The context menu of a todo: complete, pin, rename, details, sub-todos,
//! moving to another day, copying and deleting. The main window and the float
//! both show it, each in its own window. In the float, which is small, the
//! "move to" lines are left out: the row has buttons for them.

use chrono::Duration;
use dioxus::prelude::*;
use todo_core::{Date, Id};

use crate::{
    components::{
        menu::{self, Item, MenuFrame, Separator},
        Icon,
    },
    state::{AddSlot, App, MenuAt},
    windows,
};

/// Room the menu needs, so that it does not hang off the edge of the window it
/// opens in. Matches the stylesheet.
const WIDTH: i32 = 224;

#[component]
pub fn TodoMenu(app: App, at: MenuAt) -> Element {
    let Some(todo) = app.with_store(|store| store.get(at.id).filter(|t| t.is_alive()).cloned())
    else {
        return rsx! {};
    };
    let id = todo.id;
    let today = app.today();
    let locked = todo.is_repeating();
    let here = todo.date;
    let (rows, separators) = if at.in_float {
        (5 + 2, 1)
    } else {
        (6 + 3 + 2, 2)
    };
    let height = rows * menu::ITEM + separators * menu::SEPARATOR + menu::PADDING;
    let toggle_label = if todo.done {
        "标记为未完成"
    } else {
        "标记为完成"
    };
    let pin_label = if todo.pinned {
        "取消置顶"
    } else {
        "置顶"
    };

    rsx! {
        MenuFrame { x: at.x, y: at.y, width: WIDTH, height, onclose: move |_| app.close_menu(),
            Item {
                icon: "pencil",
                label: "重命名",
                hint: "F2",
                onclick: move |_| {
                    if at.in_float {
                        app.start_rename_in_float(id);
                    } else {
                        app.start_rename(id);
                    }
                },
            }
            Item {
                icon: "check",
                label: toggle_label,
                hint: "空格",
                onclick: move |_| app.toggle_done(id),
            }
            Item {
                icon: "pin",
                label: pin_label,
                hint: "",
                onclick: move |_| app.toggle_pin(id),
            }
            Item {
                icon: "open",
                label: "打开详情",
                hint: "回车",
                onclick: move |_| {
                    if at.in_float {
                        jump_to(&app, here);
                    }
                    app.open_editor(id);
                },
            }
            Item {
                icon: "plus",
                label: "添加子待办",
                hint: "",
                onclick: move |_| {
                    if at.in_float {
                        jump_to(&app, here);
                    }
                    app.ui_edit(|ui| {
                        ui.adding = Some(AddSlot {
                            parent: Some(id),
                            after: None,
                        })
                    });
                    app.close_menu();
                },
            }
            if !at.in_float {
                Item {
                    icon: "plus",
                    label: "在下方插入待办",
                    hint: "",
                    onclick: move |_| {
                        app.ui_edit(|ui| {
                            ui.adding = Some(AddSlot {
                                parent: todo.parent_id,
                                after: Some(id),
                            })
                        });
                        app.close_menu();
                    },
                }
                Separator {}
                MoveTo { app, id, label: "移到今天", date: Some(today), current: here, locked }
                MoveTo { app, id, label: "移到明天", date: Some(today + Duration::days(1)), current: here, locked }
                // A dated todo can go to the inbox; one that is there can only
                // go to a day.
                if here.is_some() {
                    MoveTo { app, id, label: "移到收集箱", date: None, current: here, locked }
                } else {
                    MoveTo { app, id, label: "移到所选日期", date: Some(app.ui.peek().selected), current: here, locked }
                }
            }
            Separator {}
            Item { icon: "copy", label: "复制", hint: "", onclick: move |_| { app.copy_todos(&[id]); app.close_menu(); } }
            Item {
                icon: "trash",
                label: "删除",
                hint: "Del",
                danger: true,
                onclick: move |_| { app.close_menu(); app.delete_with_confirm(vec![id]); },
            }
        }
    }
}

/// A "move to this day" line, marked when the todo is already there.
#[component]
fn MoveTo(
    app: App,
    id: Id,
    label: &'static str,
    date: Option<Date>,
    current: Option<Date>,
    locked: bool,
) -> Element {
    let here = current == date;
    rsx! {
        button {
            class: if here { "menu-item on" } else { "menu-item" },
            disabled: locked || here,
            title: if locked { "重复待办不能改期，请先取消重复" } else { "" },
            onclick: move |_| {
                if !app.move_todo(id, date) {
                    app.notify("无法调整日期", "重复的待办不能改期，请先取消重复。".to_string(), false);
                }
                app.close_menu();
            },
            span { class: "mi-icon", if here { Icon { name: "check" } } }
            span { class: "mi-label", "{label}" }
            if locked { span { class: "hint", "重复" } }
        }
    }
}

/// Bring the main window up where a todo that was acted on in the float is
/// listed: on its day, or in the inbox.
fn jump_to(app: &App, day: Option<Date>) {
    match day {
        Some(day) => app.select_day(day),
        None => app.set_view(crate::state::ViewMode::Inbox),
    }
    windows::show_main(app);
}
