//! Colors of the two themes, and the shape (radii, shadows) they share.
//! The icon lives in `icon_shape.rs`.
//!
//! Every window is transparent with a margin of `windows::FRAME` (10 logical
//! pixels) around its card, so the shadows have to fade out within that
//! margin: a bigger one is cut off at the window edge, as a faint dark
//! rectangle around the card.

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
    --bg:#f3f4f6; --panel:#ffffff; --panel-2:#ffffff; --panel-3:#e8eaee; \
    --text:#1f2329; --text-2:#4e5969; --text-3:#86909c; --border:#e3e5ea; \
    --primary:#16a34a; --primary-soft:#e6f6ec; --warn:#d97706; --warn-soft:#fdf3e3; --danger:#dc2626; \
    --hover:#eef0f3; --ring-color:rgba(22,163,74,.22); \
    --glass:rgba(255,255,255,.86); --glass-border:rgba(15,23,42,.10); \
    --r-xl:20px; --r-lg:16px; --r-md:12px; --r-sm:10px; --r-xs:8px; \
    --shadow:0 2px 6px rgba(15,23,42,.12), 0 6px 14px rgba(15,23,42,.10); \
    --shadow-card:0 1px 2px rgba(15,23,42,.10), 0 4px 10px rgba(15,23,42,.12); } \
";

const DARK_VARS: &str = " \
    :root { color-scheme: dark; \
    --bg:#1a1d24; --panel:#222630; --panel-2:#262b35; --panel-3:#303641; \
    --text:#e6e8eb; --text-2:#a9afb8; --text-3:#737a86; --border:#2f3540; \
    --primary:#22c55e; --primary-soft:#12331f; --warn:#f59e0b; --warn-soft:#332711; --danger:#ef4444; \
    --hover:#282d37; --ring-color:rgba(34,197,94,.30); \
    --glass:rgba(20,24,32,.82); --glass-border:rgba(255,255,255,.09); \
    --r-xl:20px; --r-lg:16px; --r-md:12px; --r-sm:10px; --r-xs:8px; \
    --shadow:0 2px 6px rgba(0,0,0,.45), 0 6px 14px rgba(0,0,0,.35); \
    --shadow-card:0 1px 2px rgba(0,0,0,.5), 0 4px 10px rgba(0,0,0,.30); } \
";
