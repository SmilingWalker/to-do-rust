//! Colors of the two themes. The icon lives in `icon_shape.rs`.

/// A `:root { … }` rule with the custom properties of the active theme.
pub fn vars(dark: bool) -> &'static str {
    if dark {
        DARK_VARS
    } else {
        LIGHT_VARS
    }
}

const LIGHT_VARS: &str = " \
    :root { color-scheme: light; \
    --bg:#ffffff; --panel:#f2f3f5; --panel-2:#ffffff; --panel-3:#e8eaee; \
    --text:#1f2329; --text-2:#4e5969; --text-3:#86909c; --border:#e5e6eb; \
    --primary:#16a34a; --primary-soft:#e8f7ee; --warn:#d97706; --warn-soft:#fdf3e3; --danger:#dc2626; \
    --hover:#e8eaee; --shadow:0 6px 24px rgba(0,0,0,.16); --titlebar:#f7f8fa; \
    --glass:rgba(255,255,255,.86); --glass-border:rgba(0,0,0,.08); } \
";

const DARK_VARS: &str = " \
    :root { color-scheme: dark; \
    --bg:#0f1115; --panel:#1b1f27; --panel-2:#22262f; --panel-3:#2b3039; \
    --text:#e6e8eb; --text-2:#a9afb8; --text-3:#6b7280; --border:#262b34; \
    --primary:#22c55e; --primary-soft:#12331f; --warn:#f59e0b; --warn-soft:#332711; --danger:#ef4444; \
    --hover:#262b34; --shadow:0 6px 24px rgba(0,0,0,.55); --titlebar:#15181e; \
    --glass:rgba(20,24,32,.80); --glass-border:rgba(255,255,255,.08); } \
";
