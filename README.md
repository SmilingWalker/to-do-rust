<div align="center">

# 待办清单

**按天规划的 Windows 桌面待办**：迷你浮窗、便签、桌面日历、天气时钟、月总览与周回顾

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?logo=windows11&logoColor=white)](https://developer.microsoft.com/microsoft-edge/webview2/)
[![Rust](https://img.shields.io/badge/Rust-Dioxus%200.7%20%C2%B7%20WebView2-DEA584?logo=rust&logoColor=white)](https://dioxuslabs.com/)
[![Version](https://img.shields.io/badge/version-0.4.2-0f9e8f)](../../releases)
[![Portable](https://img.shields.io/badge/%E5%8D%95%E6%96%87%E4%BB%B6-%E7%BB%BF%E8%89%B2%E4%BE%BF%E6%90%BA-1c8fd0)](#下载与运行)
[![License: MIT](https://img.shields.io/badge/License-MIT-0f9e8f.svg)](LICENSE)
[![CI](https://github.com/SmilingWalker/to-do-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/SmilingWalker/to-do-rust/actions/workflows/ci.yml)

<img src="docs/images/hero.png" alt="待办清单：主窗口、迷你浮窗和天气时钟" width="100%">

</div>

一个常驻在托盘里的 Windows 桌面待办：早上把今天要做的事列出来，一条条勾掉。列表之外，桌面上还能放一个**迷你浮窗**（今天还剩几件，抬头就能看见）、便签、日历和带天气的时钟；到了周末，用**周回顾**看看这一周完成了什么。

整个程序用 Rust 写成（界面是 Dioxus RSX + CSS，渲染走系统自带的 WebView2，不含 JS / TS 工程），编译出来是一个单文件 exe，数据保存在本地。

## 下载与运行

- 从 [Releases](../../releases) 下载 `todo-app-<版本>-win-x64.zip`（绿色便携，解压即用，可以放 U 盘）或安装包，也可以[从源码构建](#从源码构建)。
- 需要 64 位的 Windows 10 或更新版本，以及 WebView2 运行时（Windows 11 自带；缺少时[从微软下载](https://developer.microsoft.com/microsoft-edge/webview2/)）。
- 程序旁边会生成一个 `data\` 目录：待办、设置、日志都在里面，都是可读的 JSON。换电脑时把整个目录拷走即可。

第一次启动是一个四步的使用向导（主题、桌面小部件、开机自启与快捷键、上手提示），以后可以从主菜单的「使用向导」再次打开。

## 截图

**主窗口 · 按天规划**（深色 / 浅色主题）

<table>
<tr>
<td><img src="docs/images/main-dark.png" alt="主窗口，深色主题" width="100%"></td>
<td><img src="docs/images/main-light.png" alt="主窗口，浅色主题" width="100%"></td>
</tr>
</table>

顶部是这一天的日期和一个进度圆环；一周是一排圆形的日期按钮；每条待办是一张圆角小卡片，上面有常驻的输入框，回车就能添加。

**桌面小部件**：浮窗、便签、桌面日历、天气时钟。都是透明的圆角卡片，可以置顶、调透明度、嵌入桌面；点它们不会打断正在用的程序。

<table>
<tr>
<td align="center"><img src="docs/images/float.png" alt="迷你浮窗" width="172"></td>
<td align="center"><img src="docs/images/notes.png" alt="便签" width="158"></td>
<td align="center"><img src="docs/images/calendar.png" alt="桌面日历" width="190"></td>
<td align="center"><img src="docs/images/clock.png" alt="天气时钟" width="150"></td>
</tr>
<tr>
<td align="center">迷你浮窗</td>
<td align="center">便签</td>
<td align="center">桌面日历</td>
<td align="center">天气时钟</td>
</tr>
</table>

**月总览 · 周回顾**

<table>
<tr>
<td><img src="docs/images/overview-dark.png" alt="月总览" width="100%"></td>
<td><img src="docs/images/review-dark.png" alt="周回顾" width="100%"></td>
</tr>
</table>

<details>
<summary><strong>更多截图</strong>：设置、向导、菜单与详情、专注模式，以及浅色主题的月总览和周回顾</summary>
<br>

<table>
<tr>
<td><img src="docs/images/settings-dark.png" alt="设置" width="100%"></td>
<td><img src="docs/images/wizard.png" alt="使用向导" width="100%"></td>
</tr>
<tr>
<td align="center">设置</td>
<td align="center">使用向导</td>
</tr>
</table>

<table>
<tr>
<td><img src="docs/images/main-menu.png" alt="待办的菜单" width="100%"></td>
<td><img src="docs/images/main-editor.png" alt="待办详情" width="100%"></td>
<td><img src="docs/images/main-focus.png" alt="专注模式" width="100%"></td>
</tr>
<tr>
<td align="center">右键菜单</td>
<td align="center">详情：描述、日期、提醒、重复</td>
<td align="center">专注（番茄钟）</td>
</tr>
</table>

<table>
<tr>
<td><img src="docs/images/overview-light.png" alt="月总览，浅色主题" width="100%"></td>
<td><img src="docs/images/review-light.png" alt="周回顾，浅色主题" width="100%"></td>
</tr>
<tr>
<td align="center">月总览（浅色）</td>
<td align="center">周回顾（浅色）</td>
</tr>
</table>

<img src="docs/images/settings-light.png" alt="设置，浅色主题" width="360">

</details>

## 功能

**主窗口（按天规划）**

- 顶部是「今天」而不是一排工具按钮：左边一个圆环显示这一天完成了多少，中间是大字的日期和星期（不是今天就有一个「回到今天」），下面一排带下划线的页签切换 当天 / 全部未完成 / 收集箱；专注和倒计时是日期右边的两个按钮
- 一周是一排圆形的日期按钮：今天用渐变填满，选中的那天有一圈描边，有待办的日期下面有一个小点，休 / 班照常标出；`«` `»` 前后翻一周
- 每条待办是一张圆角小卡片（子待办是缩进去的浅色小卡片）
- 列表上方有一个常驻的输入框：回车添加到当前日期（或收集箱），`Shift + Enter` 添加为子待办；输入到一半切换日期、切换视图、点别处都不会丢；输入框是空的时候按 `Backspace`，把刚添加的那一条收回来改
- 从托盘、全局快捷键或浮窗把主窗口叫出来时，光标就在输入框里，直接打字即可
- 单击一行是选中，不会进入编辑，键盘也随之交给这一行：`↑` `↓` 上下移动选择，`空格` 完成 / 取消完成，`Enter` 打开详情，`F2` 或双击重命名，`Delete` 删除（会再确认一次）
- 右键一行，或点行尾的「⋯」，打开菜单：重命名、标记完成、置顶、打开详情、添加子待办、在下方插入、移到今天 / 明天 / 收集箱、复制、删除
- 详情：描述、颜色、日期、提醒（精确到分）、重复（每天 / 每周选星期 / 每月 / 每年 / 农历每年，可设间隔和次数）、自动延期、标签
- 拖拽排序；把待办拖到某个圆形日期上改期；过了一天还没完成的待办可以自动移到今天
- 番茄钟（预设或自定义时长）、倒计时（如「下班 18:00」，主窗口显示还剩多久）
- 从剪贴板导入（每行一条，自动去掉序号）；导出 Markdown / CSV / HTML / 文本

**迷你浮窗**：桌面上的圆角小清单，是整个应用的重点。

- 标题栏可以拖动，也可以收起成一条：只留「今天」和还剩几件，点一下展开；收起状态和位置都会记住
- 标题栏上有一个小圆环和「已完成 / 总数」（和主窗口的圆环是同一个），底部一行输入框回车即添加；正在计时的番茄钟显示在这里，点一下停止
- 点一行展开快捷操作：完成、今天、明天、收集箱、详情、删除；右键或点「⋯」是菜单；双击一行在主窗口打开它的详情；拖动排序
- 在标题栏上右键是浮窗自己的菜单：收起成一条、只显示未完成、显示全部未完成、贴边自动隐藏、透明度滑杆、显示方式（置顶 / 普通 / 置底 / 桌面）和「更多设置…」
- 拖右下角可以改大小，改过的尺寸会记住；展开时最小也留得下一行和输入框
- 设了透明度时，鼠标放上去会变清晰，移开后恢复（可以关掉）
- 可按「仅未完成」「全部未完成」「标签」筛选；双击标题栏打开主窗口

**其它窗口**

- **月总览**：整月网格，节假日和农历；批量选中后完成 / 删除 / 复制 / 粘贴 / 导出；拖待办改期；可固定在桌面
- **便签**：多个便签清单，`[标签]` 自动分类，置顶，完成
- **周回顾**：按完成日期回看任意一周——完成多少、新增多少、按时还是延期、连续几天有完成、每天完成几项、常用标签，以及每天完成了哪些事；可导出 Markdown
- **AI 周报**：在周回顾里点「生成周报」，把这一周的记录和下周待办发给 AI，得到一份小结（概览、亮点、要注意的地方、下周建议）。任何 OpenAI 兼容接口都可以（OpenAI、DeepSeek、智谱、本地 Ollama 等）
- **天气时钟**：时间、日期、农历，所选城市的实时天气、恶劣天气提示和 7 天预报。城市用中文或拼音搜索（如「北京」「beijing」），数据来自 Met.no 和 wttr.in，不需要注册
- **桌面日历**：当月日历，农历、节日、每天未完成数

**桌面与系统**

- **点小部件不抢焦点**：点浮窗、便签、日历、时钟不会打断正在用的程序，键盘照常输入；只有点进它的输入框时才取走键盘，点到别处后自动恢复。每个小部件都可以在设置里关掉这个行为
- **贴边对齐**：小部件拖到屏幕边缘或另一个窗口旁边时自动贴近、对齐
- **嵌入桌面**：小部件可以设为「嵌入桌面」：排在所有窗口之后，按 `Win + D` 显示桌面时也不会消失
- **置顶 / 普通 / 置底**、透明度、贴边自动隐藏、悬停变清晰
- 托盘、关闭到托盘、全局快捷键、开机自启（可以启动后先收在托盘里）、窗口位置记忆（显示器被拔掉或屏幕变小时自动回到屏幕内）、提醒弹窗和提示音

**外观**：每个窗口都是一张带阴影的圆角卡片；中性灰的底色上放白色卡片，主色是青绿到天蓝的渐变（今天、已完成、选中的页签、程序图标都是它）；深、浅两套主题，也可以跟随系统。

**数据**：保存在程序旁的 `data\` 目录（JSON，可读），每次修改立即写入，每天自动备份；WebDAV 同步（坚果云 / 123 云盘 / 自建），按条目合并，删除也能同步。

## 快捷键

| 快捷键 | 作用 |
|---|---|
| `Ctrl + N` | 光标进输入框 |
| `Ctrl + 1 / 2 / 3` | 切到 当天 / 全部未完成 / 收集箱 |
| `回车` / `Shift + 回车` | 添加到当前日期 / 添加为子待办 |
| `Backspace`（输入框为空） | 把刚添加的那一条收回来改 |
| `↑` / `↓` | 选中上一行 / 下一行 |
| `空格` | 完成选中的待办 / 取消完成 |
| `Enter` / `F2` | 打开选中待办的详情 / 重命名 |
| `Delete` | 删除选中的待办（会再确认一次） |
| `菜单键` | 在选中行打开右键菜单 |
| `Esc` | 关闭弹层 / 取消编辑 / 清空输入框 |

全局快捷键（默认 `Ctrl+Alt+K` 快速添加、`Ctrl+Alt+D` 主窗口、`Ctrl+Alt+F` 浮窗）可以在设置里改；被其他程序占用的快捷键会自动跳过，不影响运行。在月总览里 `Ctrl+C` / `Ctrl+V` / `Delete` 作用于选中的日期。

## 从源码构建

需要 [Rust](https://rustup.rs/)（stable，MSVC 工具链）和 Visual Studio 的 C++ 生成工具（含 Windows SDK）——构建时会调用 Windows SDK 的 `rc.exe`，把清单（Common Controls 6、Per-Monitor DPI）和图标嵌进 exe。

```powershell
cargo build --release      # target\release\todo-app.exe
cargo test --workspace     # todo-core 和 todo-app 的单元测试
```

**打包**：

```powershell
powershell -File scripts\package.ps1
```

会先做 release 构建，然后在 `dist\` 里生成 `todo-app-<版本>-win-x64.zip`（exe + README + LICENSE，绿色便携）、`latest.json`（更新信息文件）和 `SHA256SUMS.txt`（校验和）。装了 Inno Setup（6.3 或更新）的话再生成一个安装包 `todo-app-<版本>-setup.exe`（开始菜单快捷方式、可选开机自启）。

**在 GitHub 上打包**：不用在本机装这些。往 `main` 推送代码，GitHub Actions 就会构建并打包一次，产物留在 Actions 页面里；推一个 `v<版本号>` 的标签（要和 `Cargo.toml` 里的版本号一致，比如 `v0.4.2`），则会把 zip、安装包、`latest.json` 和校验和发布成一个新的 Release，说明文字取自 `.github/release-notes/<标签>.md`（工作流是 `.github/workflows/release.yml`）。

**更新检查**：把 zip 和 `latest.json` 放到任意能下载的地方（对象存储、网盘直链、自己的服务器都行），把 `latest.json` 里的 `url` 改成 zip 的地址；在程序的设置 →「更新」里填上 `latest.json` 的地址即可。启动时（以及主菜单的「检查更新」）会读取它，版本更新就提示去下载。用本项目的 Release 时填 `https://github.com/SmilingWalker/to-do-rust/releases/latest/download/latest.json`，它总指向最新的那个 Release。格式：

```json
{ "version": "0.4.2", "url": "https://example.com/todo-app-0.4.2-win-x64.zip", "notes": "这次更新了什么" }
```

## 代码结构

```
crates/
  todo-core/   领域逻辑，不依赖界面：数据模型、存储、重复规则、延期、农历与节假日、天气、导入导出、WebDAV
  todo-app/    桌面端：主窗口、浮窗、月总览、周回顾、便签、日历、天气时钟、设置、向导，托盘 / 快捷键 / Win32
scripts/      打包脚本（package.ps1）与 Inno Setup 安装脚本
.github/      GitHub Actions 工作流（CI、云端打包）、议题模板、Release 说明
docs/         功能梳理（FEATURES.md）与截图（images/）
```

界面用 [Dioxus](https://dioxuslabs.com/) 0.7 的 desktop 版（RSX + CSS，窗口层是 tao，页面由 wry 托管的 WebView2 渲染）；Win32 调用用 `windows` crate。`todo-core` 不依赖界面，可以单独测试：`cargo test -p todo-core`。

## 数据与隐私

- 没有账号，不上传任何数据。待办和设置以 JSON 保存在本机的 `data\` 目录，每次修改立即写入，每天自动备份。
- WebDAV 同步、AI 周报、更新检查都是可选功能：只有在设置里填了地址并使用时才联网。
- 天气只在小部件显示时获取（Met.no 和 wttr.in），请求里只有城市坐标，不需要注册。
- AI 的 Key 用当前 Windows 账户加密保存，只在生成周报时使用。

## 开发调试

调试界面时可以给 WebView2 开远程调试端口，再用浏览器开发者工具或 Playwright 连上去（所有窗口共用一个端口）：

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9333"
cargo run
# 浏览器打开 http://127.0.0.1:9333 ，或 Playwright: chromium.connectOverCDP("http://127.0.0.1:9333")
```

日志在 `data\logs\`。带 `--autostart` 启动时主窗口不弹出、直接收在托盘里，适合在后台做回归。

## 说明

- 仅支持 Windows。
- 直接 `cargo build` 出来的 exe 已经带上了清单和图标，不需要额外的后处理步骤。

## 许可证

[MIT](LICENSE)：可以自由使用、修改、分发（包括商用），只需在分发时保留版权声明和许可声明；软件按「原样」提供，不附带任何担保。

## 参考与致谢

功能规划参考了 [Kite 待办](https://kite.kitlib.cn/) 和[小黄条](https://www.yynote.cn/) 两款产品，界面和代码是自己写的。天气数据来自 [Met.no](https://api.met.no/) 和 [wttr.in](https://wttr.in/)；界面基于 [Dioxus](https://dioxuslabs.com/)。
