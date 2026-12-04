//! Settings: appearance, todos, shortcuts, widgets, data and WebDAV sync.

use std::fs;

use dioxus::prelude::*;
use todo_core::settings::{Layer, Settings, Theme};

use crate::{
    components::{Icon, Switch},
    state::App,
    windows::{self, clock::CityPicker, remember_position, use_key_forwarding, Kind},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const INPUT_STYLE: &str =
    "height:30px;padding:0 10px;border:1px solid var(--border);border-radius:8px;background:var(--panel-2);outline:none;min-width:0";

#[component]
pub fn SettingsWindow(app: App) -> Element {
    remember_position(app, "settings");
    use_key_forwarding();
    let settings = app.settings.read().clone();
    let sync = app.runtime.read().sync.clone();
    let mut status = use_signal(String::new);
    let data_dir = app.env().paths.data.display().to_string();

    rsx! {
        div {
            class: "settings",
            class: "key-root",
            onkeydown: move |evt| {
                if evt.data().key() == Key::Escape {
                    windows::hide(&app, Kind::Settings);
                }
            },
            div { class: "head",
                span { class: "month", "设置" }
                span { class: "spacer" }
                button { class: "icon-btn", title: "关闭", onclick: move |_| windows::hide(&app, Kind::Settings), Icon { name: "close" } }
            }
            div { class: "body",
                section { h2 { "外观" }
                    Row { title: "主题", hint: String::new(),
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
                    Row { title: "每周开始于", hint: String::new(),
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
                    Row { title: "主窗口置顶", hint: "始终显示在其他窗口前面",
                        Switch { on: settings.main_always_on_top, onchange: Callback::new(move |on| change(&app, |settings| settings.main_always_on_top = on)) }
                    }
                }

                section { h2 { "待办" }
                    Row { title: "自动延期", hint: "过了日期还没完成的待办，在新的一天自动移到今天；重复待办除外",
                        Switch { on: settings.auto_carry, onchange: Callback::new(move |on| change(&app, |settings| settings.auto_carry = on)) }
                    }
                    Row { title: "显示已完成的待办", hint: "完成后保留在列表底部，方便回看",
                        Switch { on: settings.show_completed, onchange: Callback::new(move |on| change(&app, |settings| settings.show_completed = on)) }
                    }
                    Row { title: "提前生成重复待办", hint: "提前多少天把重复待办摆到日历上",
                        div { class: "inline",
                            input { r#type: "number", min: "1", max: "365", style: INPUT_STYLE, value: "{settings.generate_ahead_days}",
                                onchange: move |evt| change(&app, |settings| settings.generate_ahead_days = evt.value().parse().unwrap_or(60).clamp(1, 365)),
                            }
                            span { style: "align-self:center", "天" }
                        }
                    }
                    Row { title: "关闭主窗口时收到托盘", hint: "关闭按钮只隐藏窗口；关掉后点关闭就是退出",
                        Switch { on: settings.close_to_tray, onchange: Callback::new(move |on| change(&app, |settings| settings.close_to_tray = on)) }
                    }
                    Row { title: "提醒时播放声音", hint: String::new(),
                        Switch { on: settings.reminder_sound, onchange: Callback::new(move |on| change(&app, |settings| settings.reminder_sound = on)) }
                    }
                    Row { title: "开机自动启动", hint: "登录 Windows 后在托盘里运行",
                        Switch { on: settings.launch_at_login, onchange: Callback::new(move |on| change(&app, |settings| settings.launch_at_login = on)) }
                    }
                    Row { title: "启动后先隐藏", hint: "随系统启动时不弹出主窗口",
                        Switch { on: settings.start_hidden, onchange: Callback::new(move |on| change(&app, |settings| settings.start_hidden = on)) }
                    }
                }

                section { h2 { "全局快捷键" }
                    p { class: "status", "格式如 Ctrl+Alt+K。被其他程序占用或填错的快捷键不会生效，也不会影响程序运行；留空即关闭。" }
                    { hotkey_row(&app,  "快速添加待办",  settings.hotkeys.quick_add.clone(),  |settings, value| settings.hotkeys.quick_add = value) }
                    { hotkey_row(&app,  "显示 / 隐藏主窗口",  settings.hotkeys.toggle_main.clone(),  |settings, value| settings.hotkeys.toggle_main = value) }
                    { hotkey_row(&app,  "显示 / 隐藏浮窗",  settings.hotkeys.toggle_float.clone(),  |settings, value| settings.hotkeys.toggle_float = value) }
                }

                section { h2 { "迷你浮窗" }
                    Row { title: "显示浮窗", hint: "桌面上常驻的小清单，勾选即可完成",
                        Switch {
                            on: settings.widgets.float.enabled,
                            onchange: Callback::new(move |on| {
                                change(&app, |settings| settings.widgets.float.enabled = on);
                                if on { windows::show(&app, Kind::Float); } else { windows::hide(&app, Kind::Float); }
                            }),
                        }
                    }
                    Row { title: "层级", hint: "置底时只在显示桌面时可见，不挡其他窗口",
                        { layer_choice(&app,  settings.widgets.float.layer,  |settings, layer| settings.widgets.float.layer = layer) }
                    }
                    Row { title: "嵌入桌面", hint: "留在桌面上：按 Win+D 显示桌面时不会消失，并且排在所有窗口后面，不挡别的东西",
                        Switch { on: settings.widgets.float.embed, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.float.embed = on)) }
                    }
                    Row { title: "透明度", hint: String::new(),
                        input { r#type: "range", min: "20", max: "100", step: "5",
                            value: "{(settings.widgets.float.opacity * 100.0) as u32}",
                            style: "width:180px",
                            oninput: move |evt| change(&app, |settings| settings.widgets.float.opacity = evt.value().parse::<f32>().unwrap_or(90.0) / 100.0),
                        }
                    }
                    Row { title: "只显示未完成", hint: "勾选完成后从浮窗里消失",
                        Switch { on: settings.widgets.float.only_open, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.float.only_open = on)) }
                    }
                    Row { title: "显示全部未完成", hint: "不限所选日期，列出所有没完成的待办",
                        Switch { on: settings.widgets.float.show_all_open, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.float.show_all_open = on)) }
                    }
                    Row { title: "贴边自动隐藏", hint: "拖到屏幕边缘后收起，鼠标碰到再弹出",
                        Switch { on: settings.widgets.float.edge_hide, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.float.edge_hide = on)) }
                    }
                    Row { title: "点击时不抢焦点", hint: "点浮窗不会打断正在用的程序，只有点进它的输入框时才取走键盘",
                        Switch { on: settings.widgets.float.passive, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.float.passive = on)) }
                    }
                    Row { title: "鼠标放上去时变为不透明", hint: "平时按上面的透明度显示，鼠标移到浮窗上时完全清晰，移开后恢复",
                        Switch { on: settings.widgets.float.hover_opaque, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.float.hover_opaque = on)) }
                    }
                }

                section { h2 { "便签与桌面日历" }
                    Row { title: "便签层级", hint: String::new(),
                        { layer_choice(&app,  settings.widgets.notes.layer,  |settings, layer| settings.widgets.notes.layer = layer) }
                    }
                    Row { title: "便签嵌入桌面", hint: "留在桌面上：按 Win+D 显示桌面时不会消失，并且排在所有窗口后面，不挡别的东西",
                        Switch { on: settings.widgets.notes.embed, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.notes.embed = on)) }
                    }
                    Row { title: "便签透明度", hint: String::new(),
                        input { r#type: "range", min: "20", max: "100", step: "5", style: "width:180px",
                            value: "{(settings.widgets.notes.opacity * 100.0) as u32}",
                            oninput: move |evt| change(&app, |settings| settings.widgets.notes.opacity = evt.value().parse::<f32>().unwrap_or(90.0) / 100.0),
                        }
                    }
                    Row { title: "便签点击时不抢焦点", hint: "点便签不会打断正在用的程序，只有点进它的输入框时才取走键盘",
                        Switch { on: settings.widgets.notes.passive, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.notes.passive = on)) }
                    }
                    Row { title: "日历层级", hint: String::new(),
                        { layer_choice(&app,  settings.widgets.calendar.layer,  |settings, layer| settings.widgets.calendar.layer = layer) }
                    }
                    Row { title: "日历嵌入桌面", hint: "留在桌面上：按 Win+D 显示桌面时不会消失，并且排在所有窗口后面，不挡别的东西",
                        Switch { on: settings.widgets.calendar.embed, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.calendar.embed = on)) }
                    }
                    Row { title: "日历透明度", hint: String::new(),
                        input { r#type: "range", min: "20", max: "100", step: "5", style: "width:180px",
                            value: "{(settings.widgets.calendar.opacity * 100.0) as u32}",
                            oninput: move |evt| change(&app, |settings| settings.widgets.calendar.opacity = evt.value().parse::<f32>().unwrap_or(90.0) / 100.0),
                        }
                    }
                    Row { title: "日历点击时不抢焦点", hint: "点日历不会打断正在用的程序",
                        Switch { on: settings.widgets.calendar.passive, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.calendar.passive = on)) }
                    }
                    Row { title: "小部件自动对齐", hint: "拖到屏幕边缘或另一个窗口旁边时自动贴近、对齐",
                        Switch { on: settings.snap_widgets, onchange: Callback::new(move |on| change(&app, |settings| settings.snap_widgets = on)) }
                    }
                    Row { title: "月总览固定在桌面", hint: "总览窗口排在所有窗口之后，只显示桌面时可见",
                        Switch { on: settings.overview_on_desktop, onchange: Callback::new(move |on| change(&app, |settings| settings.overview_on_desktop = on)) }
                    }
                }

                section { h2 { "天气时钟" }
                    p { class: "status", "桌面上常驻的时钟：日期、农历，和所选城市的实时天气与一周预报。天气来自 Met.no 和 wttr.in，不需要注册；每半小时更新一次，只在这个小部件显示时联网。" }
                    Row { title: "显示天气时钟", hint: String::new(),
                        Switch { on: settings.widgets.clock.enabled, onchange: Callback::new(move |on| app.set_clock_shown(on)) }
                    }
                    Row { title: "层级", hint: String::new(),
                        { layer_choice(&app,  settings.widgets.clock.layer,  |settings, layer| settings.widgets.clock.layer = layer) }
                    }
                    Row { title: "嵌入桌面", hint: "留在桌面上：按 Win+D 显示桌面时不会消失，并且排在所有窗口后面，不挡别的东西",
                        Switch { on: settings.widgets.clock.embed, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.clock.embed = on)) }
                    }
                    Row { title: "透明度", hint: String::new(),
                        input { r#type: "range", min: "20", max: "100", step: "5", style: "width:180px",
                            value: "{(settings.widgets.clock.opacity * 100.0) as u32}",
                            oninput: move |evt| change(&app, |settings| settings.widgets.clock.opacity = evt.value().parse::<f32>().unwrap_or(90.0) / 100.0),
                        }
                    }
                    Row { title: "点击时不抢焦点", hint: "点时钟不会打断正在用的程序",
                        Switch { on: settings.widgets.clock.passive, onchange: Callback::new(move |on| change(&app, |settings| settings.widgets.clock.passive = on)) }
                    }
                    div { class: "field",
                        label { "城市" }
                        CityPicker { app, onpicked: Callback::new(|_| {}) }
                    }
                }

                section { h2 { "数据" }
                    Row { title: "数据目录", hint: data_dir.clone(),
                        div { class: "inline",
                            button { class: "btn small", onclick: move |_| open_folder(&app), "打开目录" }
                            button { class: "btn small", onclick: move |_| move_data(&app, status), "更改…" }
                        }
                    }
                    Row { title: "备份", hint: "每天在数据目录的 backups 里留一份，最多保留 14 份",
                        div { class: "inline",
                            button { class: "btn small", onclick: move |_| { app.save_now(); app.backup_daily(); status.set("已备份".to_string()); }, "立即备份" }
                            button { class: "btn small", onclick: move |_| export_everything(app), "导出全部数据…" }
                        }
                    }
                }

                section { h2 { "WebDAV 同步" }
                    p { class: "status", "坚果云、123 云盘或自建的 WebDAV 都可以。密码用当前 Windows 账户加密保存，只在同步时联网。" }
                    Row { title: "启用同步", hint: String::new(),
                        Switch { on: settings.webdav.enabled, onchange: Callback::new(move |on| change(&app, |settings| settings.webdav.enabled = on)) }
                    }
                    div { class: "field",
                        label { "服务器地址" }
                        input { r#type: "text", style: INPUT_STYLE, placeholder: "https://dav.jianguoyun.com/dav", initial_value: "{settings.webdav.url}",
                            oninput: move |evt| change(&app, |settings| settings.webdav.url = evt.value()),
                        }
                    }
                    div { class: "row2",
                        div { class: "field",
                            label { "账号" }
                            input { r#type: "text", style: INPUT_STYLE, initial_value: "{settings.webdav.username}", autocomplete: "off",
                                oninput: move |evt| change(&app, |settings| settings.webdav.username = evt.value()),
                            }
                        }
                        div { class: "field",
                            label { "密码 / 应用密码" }
                            // Left empty on purpose: the stored value is encrypted and never shown.
                            input { r#type: "password", style: INPUT_STYLE, placeholder: if settings.webdav.password.is_empty() { "" } else { "已保存，输入可更换" }, autocomplete: "new-password",
                                oninput: move |evt| change(&app, |settings| settings.webdav.password = crate::platform::secrets::protect(&evt.value())),
                            }
                        }
                    }
                    div { class: "row2",
                        div { class: "field",
                            label { "同步文件夹（接在地址后面）" }
                            input { r#type: "text", style: INPUT_STYLE, placeholder: "例如 kite", initial_value: "{settings.webdav.remote_dir}",
                                oninput: move |evt| change(&app, |settings| settings.webdav.remote_dir = evt.value()),
                            }
                        }
                        div { class: "field",
                            label { "自动同步（分钟，0 = 只手动同步）" }
                            input { r#type: "number", min: "0", max: "1440", style: INPUT_STYLE, initial_value: "{settings.webdav.auto_sync_minutes}",
                                onchange: move |evt| change(&app, |settings| settings.webdav.auto_sync_minutes = evt.value().parse().unwrap_or(0)),
                            }
                        }
                    }
                    div { class: "inline",
                        button { class: "btn small", disabled: sync.running, onclick: move |_| app.test_connection(), "测试连接" }
                        button { class: "btn small primary", disabled: sync.running, onclick: move |_| app.request_sync(), "立即同步" }
                        span { class: "status", style: "margin:0 0 0 6px;align-self:center",
                            if sync.running { "正在同步…" } else if let Some(message) = sync.message.clone() { "{message}" }
                        }
                    }
                }

                section { h2 { "AI 周报" }
                    p { class: "status", "在「周回顾」里让 AI 读一读这一周完成的事，写一份小结。任何 OpenAI 兼容的接口都可以（OpenAI、DeepSeek、智谱、本地 Ollama 等）。密钥用当前 Windows 账户加密保存，只在生成周报时连同这一周的待办记录一起发送。" }
                    div { class: "field",
                        label { "接口地址" }
                        input { r#type: "text", style: INPUT_STYLE, placeholder: "https://api.openai.com/v1", initial_value: "{settings.ai.base_url}",
                            oninput: move |evt| change(&app, |settings| settings.ai.base_url = evt.value()),
                        }
                    }
                    div { class: "row2",
                        div { class: "field",
                            label { "模型" }
                            input { r#type: "text", style: INPUT_STYLE, placeholder: "gpt-4o-mini", initial_value: "{settings.ai.model}", autocomplete: "off",
                                oninput: move |evt| change(&app, |settings| settings.ai.model = evt.value()),
                            }
                        }
                        div { class: "field",
                            label { "API Key" }
                            // Left empty on purpose: the stored value is encrypted and never shown.
                            input { r#type: "password", style: INPUT_STYLE, placeholder: if settings.ai.api_key.is_empty() { "sk-…" } else { "已保存，输入可更换" }, autocomplete: "new-password",
                                oninput: move |evt| change(&app, |settings| settings.ai.api_key = crate::platform::secrets::protect(&evt.value())),
                            }
                        }
                    }
                }

                section { h2 { "更新" }
                    p { class: "status", "发布新版本时，在下载地址旁放一个 latest.json（内容是版本号和下载地址，格式见 README）。填上它的地址，程序启动时就会检查有没有新版本；留空则不检查。" }
                    Row { title: "启动时检查更新", hint: String::new(),
                        Switch { on: settings.check_updates, onchange: Callback::new(move |on| change(&app, |settings| settings.check_updates = on)) }
                    }
                    Row { title: "更新信息地址", hint: "例如 https://example.com/todo-app/latest.json",
                        input { r#type: "text", style: "{INPUT_STYLE};width:260px", placeholder: "https://", initial_value: "{settings.update_url}",
                            oninput: move |evt| change(&app, |settings| settings.update_url = evt.value()),
                        }
                    }
                }

                section { h2 { "关于" }
                    p { class: "status", "待办清单 {VERSION} · 按天规划的桌面待办：浮窗、月总览、便签、天气时钟、番茄钟与 WebDAV 同步。数据保存在本机。" }
                }
                if !status.read().is_empty() { p { class: "status", "{status.read().clone()}" } }
            }
        }
    }
}

/// Change a setting and save it right away.
pub(crate) fn change(app: &App, change: impl FnOnce(&mut Settings)) {
    app.settings_edit(change);
    app.save_settings();
}

/// A titled row with an explanation and its control on the right.
#[component]
fn Row(title: String, hint: String, children: Element) -> Element {
    rsx! {
        div { class: "setting-row",
            div { class: "label",
                span { "{title}" }
                if !hint.is_empty() { span { style: "max-width:420px", "{hint}" } }
            }
            div { style: "flex:none", {children} }
        }
    }
}

/// The three stacking choices of a widget.
fn layer_choice(app: &App, current: Layer, set: fn(&mut Settings, Layer)) -> Element {
    let app = *app;
    rsx! {
        div { class: "seg",
            for (choice, label) in [(Layer::Top, "置顶"), (Layer::Normal, "普通"), (Layer::Bottom, "置底")] {
                button {
                    key: "{label}",
                    class: if current == choice { "on" } else { "" },
                    onclick: move |_| change(&app, |settings| set(settings, choice)),
                    "{label}"
                }
            }
        }
    }
}

/// One global shortcut: its action and the keys that trigger it.
fn hotkey_row(
    app: &App,
    label: &'static str,
    current: Option<String>,
    set: fn(&mut Settings, Option<String>),
) -> Element {
    let app = *app;
    let value = current.unwrap_or_default();
    rsx! {
        Row { title: label, hint: String::new(),
            input {
                r#type: "text",
                style: INPUT_STYLE,
                placeholder: "例如 Ctrl+Alt+K",
                initial_value: "{value}",
                oninput: move |evt| change(&app, |settings| set(settings, Some(evt.value()))),
                onchange: move |evt| change(&app, |settings| set(settings, if evt.value().trim().is_empty() { None } else { Some(evt.value()) })),
            }
        }
    }
}

fn open_folder(app: &App) {
    let folder = app.env().paths.data.clone();
    let _ = std::process::Command::new("explorer").arg(&folder).spawn();
}

/// Point the app at another data folder (a USB stick or a synced folder) and
/// copy the current files there. Takes effect after a restart.
fn move_data(app: &App, status: Signal<String>) {
    let source = app.env().paths.clone();
    dioxus::prelude::dioxus_core::spawn_forever(async move {
        let mut report = status;
        let picked = rfd::AsyncFileDialog::new()
            .set_title("选择数据目录")
            .pick_folder()
            .await;
        let Some(folder) = picked else { return };
        let target = folder.path().to_path_buf();
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf));
        let Some(exe_dir) = exe_dir else {
            report.set("找不到程序所在目录".to_string());
            return;
        };
        let outcome = (|| -> std::io::Result<()> {
            fs::create_dir_all(&target)?;
            for name in ["store.json", "settings.json"] {
                let from = source.data.join(name);
                let to = target.join(name);
                if from.exists() && !to.exists() {
                    fs::copy(&from, &to)?;
                }
            }
            fs::write(exe_dir.join("data-dir.txt"), target.display().to_string())
        })();
        report.set(match outcome {
            Ok(()) => format!("已切换到 {}，重启程序后生效", target.display()),
            Err(error) => format!("切换失败：{error}"),
        });
    });
}

/// Save the whole store as one JSON file.
fn export_everything(app: App) {
    dioxus::prelude::dioxus_core::spawn_forever(async move {
        let picked = rfd::AsyncFileDialog::new()
            .set_file_name(format!(
                "待办-全部数据-{}.json",
                chrono::Local::now().format("%Y%m%d")
            ))
            .add_filter("JSON", &["json"])
            .save_file()
            .await;
        let Some(file) = picked else { return };
        let text = app.with_store(|store| store.to_json());
        if let Err(error) = tokio::fs::write(file.path(), text).await {
            app.notify("导出失败", error.to_string(), false);
        }
    });
}
