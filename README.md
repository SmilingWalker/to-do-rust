# 待办清单

用 Rust 写的 Windows 桌面待办应用。功能参照两个产品的组合：

- **[Kite 待办](https://kite.kitlib.cn/)**：按天规划的待办、迷你浮窗、月总览、番茄钟、倒计时、收集箱、WebDAV 同步
- **[小黄条](https://www.yynote.cn/)**：透明桌面小部件（浮窗 / 便签 / 日历 / 天气时钟）、`[标签]` 分类、日期倒数、农历

功能梳理与实现范围见 [docs/FEATURES.md](docs/FEATURES.md)。全部代码是 Rust（界面用 Dioxus RSX + CSS，渲染走系统自带的 WebView2，不含 JS / TS 工程）。

## 运行

```powershell
cargo run --release
```

生成的程序是 `target\release\todo-app.exe`，单文件、绿色便携，可以放到任意目录（包括 U 盘）。
需要 Windows 10 及以上和 WebView2 运行时（Windows 11 自带；缺少时[从微软下载](https://developer.microsoft.com/microsoft-edge/webview2/)）。

## 功能一览

**主窗口（按天规划）**

- 日期栏 + 待办列表；回车连续添加、Tab / Shift+Enter 添加子待办、空内容退格撤回上一条
- 单击标题改标题，右键或悬停「⋯」打开详情：描述、颜色、日期、提醒（精确到分）、重复、自动延期、标签
- 重复：每天 / 每周（选星期）/ 每月 / 每年 / 农历每年，可设间隔和次数；提前生成到日历上；「应用到后续重复」「删除此后全部」
- 视图：当天 / 全部未完成 / 收集箱（不设日期的待办）
- 拖拽排序，把待办拖到日期栏改期
- 自动延期：过了一天还没完成的待办自动移到今天
- 番茄钟（预设或自定义时长）、倒计时（如「下班 18:00」，主窗口显示还剩多久）
- 从剪贴板导入（每行一条，自动去掉序号）、导出 Markdown / CSV / HTML / 文本

**迷你浮窗**：桌面上的小清单，勾选即完成；置顶 / 普通 / 置底、透明度、仅未完成、全部未完成、贴边自动隐藏。

**月总览**：整月网格，节假日和农历；批量选中后完成 / 删除 / 复制 / 粘贴 / 导出；拖待办改期；可固定在桌面。

**便签**：多个便签清单，`[标签]` 自动分类，置顶，完成。

**桌面日历**：当月日历小部件，农历、节日、每天未完成数。

**天气时钟**：桌面上的时钟和天气：时间、日期、农历，所选城市的实时天气（温度、体感、湿度、风力）、恶劣天气提示和 7 天预报。城市用中文或拼音搜索（如「厦门」「xiamen」），数据来自 Met.no 和 wttr.in，不需要注册；每半小时更新一次，上次的结果会缓存，只在小部件显示时联网。

**系统**：托盘、关闭到托盘、全局快捷键、开机自启、窗口位置记忆、提醒弹窗和提示音。

**数据**：保存在程序旁的 `data\` 目录（JSON，可读），每次修改立即写入，每天自动备份；WebDAV 同步（坚果云 / 123 云盘 / 自建），按条目合并，删除也能同步。

## 快捷键

| 快键 | 作用 |
|---|---|
| `Ctrl + N` | 添加待办 |
| `Ctrl + 1 / 2 / 3` | 切到 当天 / 全部未完成 / 收集箱 |
| `Enter` / `Tab` | 保存并添加下一条 |
| `Shift + Enter` | 添加为子待办 |
| `Backspace`（输入框为空） | 撤回上一条，回到输入框继续改 |
| `Esc` | 关闭弹层 / 取消编辑 |

全局快捷键（默认 `Ctrl+Alt+K` 快速添加、`Ctrl+Alt+D` 主窗口、`Ctrl+Alt+F` 浮窗）可在设置里改；被其他程序占用的快捷键会自动跳过，不影响运行。在月总览里 `Ctrl+C` / `Ctrl+V` / `Delete` 作用于选中的日期。

## 代码结构

```
crates/
  todo-core/   领域逻辑，不依赖界面：数据模型、存储、重复规则、延期、农历与节假日、天气、导入导出、WebDAV
  todo-app/    桌面端：主窗口、浮窗、月总览、便签、日历、天气时钟、设置，托盘 / 快捷键 / Win32
```

`todo-core` 可以单独测试：`cargo test -p todo-core`。

## 开发调试

调试界面时可以给 WebView2 开远程调试端口，再用浏览器开发者工具或 Playwright 连上去（所有窗口共用一个端口）：

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9333"
cargo run
# 浏览器打开 http://127.0.0.1:9333 ，或 Playwright: chromium.connectOverCDP("http://127.0.0.1:9333")
```

日志在 `data\logs\`。

## 说明

- 仅支持 Windows。
- 直接 `cargo build` 出来的 exe 已经嵌入了清单（Common Controls 6、Per-Monitor DPI）和图标，构建时调用 Windows SDK 的 `rc.exe`，所以需要安装 Visual Studio 的 C++ 生成工具（含 Windows SDK）。
