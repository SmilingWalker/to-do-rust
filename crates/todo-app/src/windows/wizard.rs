//! The first-run guide: a few choices that get a new installation going.

use dioxus::prelude::*;
use todo_core::settings::{Settings, Theme};

use crate::{
    components::{Icon, Switch},
    state::App,
    windows::{self, remember_position, use_key_forwarding, Kind},
};

const STEPS: usize = 4;

#[component]
pub fn WizardWindow(app: App) -> Element {
    remember_position(app, "wizard");
    use_key_forwarding();
    let mut step = use_signal(|| 0usize);
    let settings = app.settings.read().clone();
    let data_dir = app.env().paths.data.display().to_string();

    rsx! {
        div {
            class: "wizard",
            class: "key-root",
            onkeydown: move |evt| {
                if evt.data().key() == Key::Escape {
                    finish(&app);
                }
            },
            div { class: "wizard-body",
                div { class: "wizard-dots",
                    for index in 0..STEPS {
                        span { class: if index == step() { "dot on" } else { "dot" } }
                    }
                }
                match step() {
                    0 => rsx! {
                        h1 { "欢迎使用待办清单" }
                        p { "按天规划的待办：日期栏、子待办、重复和提醒。桌面上可以放浮窗、日历和天气时钟，每周有一份周回顾。所有数据都保存在本机。" }
                        div { class: "field",
                            label { "主题" }
                            div { class: "seg",
                                for (choice, label) in [(Theme::System, "跟随系统"), (Theme::Light, "浅色"), (Theme::Dark, "深色")] {
                                    button {
                                        key: "{label}",
                                        class: if settings.theme == choice { "on" } else { "" },
                                        onclick: move |_| {
                                            change(&app, |settings| settings.theme = choice);
                                            app.apply_theme();
                                        },
                                        "{label}"
                                    }
                                }
                            }
                        }
                        div { class: "field",
                            label { "每周开始于" }
                            div { class: "seg",
                                for (choice, label) in [(todo_core::Weekday::Mon, "周一"), (todo_core::Weekday::Sun, "周日")] {
                                    button {
                                        key: "{label}",
                                        class: if settings.first_weekday == choice { "on" } else { "" },
                                        onclick: move |_| change(&app, |settings| settings.first_weekday = choice),
                                        "{label}"
                                    }
                                }
                            }
                        }
                    },
                    1 => rsx! {
                        h1 { "在桌面上放点什么？" }
                        p { "随时可以在设置里开关、调位置和透明度。" }
                        WidgetRow { app, title: "迷你浮窗", hint: "桌面上的小清单，勾选即完成", on: settings.widgets.float.enabled, kind: Kind::Float }
                        WidgetRow { app, title: "桌面日历", hint: "当月日历，农历和节假日", on: settings.widgets.calendar.enabled, kind: Kind::Calendar }
                        WidgetRow { app, title: "天气时钟", hint: "时间、农历和所选城市的天气", on: settings.widgets.clock.enabled, kind: Kind::Clock }
                    },
                    2 => rsx! {
                        h1 { "几个省事的设置" }
                        div { class: "setting-row",
                            div { class: "label", span { "开机自动启动" } span { "登录 Windows 后在托盘里运行" } }
                            Switch { on: settings.launch_at_login, onchange: Callback::new(move |on| change(&app, |settings| settings.launch_at_login = on)) }
                        }
                        div { class: "setting",
                            div { class: "label", span { "快速添加待办的全局快捷键" } span { "在任何程序里按一下就能记一条" } }
                            input {
                                r#type: "text",
                                initial_value: "{settings.hotkeys.quick_add.clone().unwrap_or_default()}",
                                placeholder: "例如 Ctrl+Alt+K",
                                onchange: move |evt| change(&app, |settings| settings.hotkeys.quick_add = Some(evt.value())),
                            }
                        }
                        p { class: "status", "数据保存在 {data_dir}，每次修改立即写入，每天自动备份。可以在设置里改到 U 盘，或用 WebDAV 在几台电脑之间同步。" }
                    },
                    _ => rsx! {
                        h1 { "可以开始了" }
                        ul { class: "tips",
                            li { "回车连续添加待办，Tab 或 Shift+Enter 添加子待办" }
                            li { "把待办拖到日期栏上就能改期；右键或点「⋯」设置颜色、提醒和重复" }
                            li { "右上角的 🙂 菜单里有月总览、周回顾、便签、导入导出和设置" }
                            li { "关掉主窗口只是收到托盘，退出请用托盘菜单" }
                        }
                    },
                }
            }
            div { class: "wizard-foot",
                button { class: "btn small", onclick: move |_| finish(&app), "跳过" }
                span { class: "spacer" }
                button { class: "btn small", disabled: step() == 0, onclick: move |_| step.set(step() - 1), Icon { name: "left" } "上一步" }
                if step() == STEPS - 1 {
                    button { class: "btn primary", onclick: move |_| finish(&app), "开始使用" }
                } else {
                    button { class: "btn primary", onclick: move |_| step.set(step() + 1), "下一步" Icon { name: "right" } }
                }
            }
        }
    }
}

/// Change a setting and save it right away.
fn change(app: &App, change: impl FnOnce(&mut Settings)) {
    app.settings_edit(change);
    app.save_settings();
}

/// Done, or skipped for now: the guide will not open by itself again.
fn finish(app: &App) {
    app.settings_edit(|settings| settings.onboarded = true);
    app.save_settings();
    windows::hide(app, Kind::Wizard);
    windows::show_main(app);
}

/// One of the desktop widgets, switched on or off right away.
#[component]
fn WidgetRow(app: App, title: String, hint: String, on: bool, kind: Kind) -> Element {
    rsx! {
        div { class: "setting-row",
            div { class: "label", span { "{title}" } span { "{hint}" } }
            Switch { on, onchange: Callback::new(move |on| set_widget(&app, kind, on)) }
        }
    }
}

fn set_widget(app: &App, kind: Kind, on: bool) {
    if kind == Kind::Clock {
        app.set_clock_shown(on);
        return;
    }
    app.settings_edit(|settings| match kind {
        Kind::Float => settings.widgets.float.enabled = on,
        Kind::Calendar => settings.widgets.calendar.enabled = on,
        _ => {}
    });
    app.save_settings();
    if on {
        windows::show(app, kind);
    } else {
        windows::hide(app, kind);
    }
}
