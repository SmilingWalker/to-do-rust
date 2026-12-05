//! Colors of the two themes, and the shape (radii, shadows) they share.
//! The icon lives in `icon_shape.rs`.
//!
//! Every window is transparent with a margin of `windows::FRAME` (10 logical
//! pixels) around its card, so the shadows have to fade out within that
//! margin: a bigger one is cut off at the window edge, as a faint dark
//! rectangle around the card.
//!
//! The app's own colors: a neutral gray page, white tiles on it, and teal
//! running into sky blue (`--grad-a`, `--grad-b`) wherever something is
//! done, active or today. `icon_shape.rs` draws the icon with the same two.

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
    --bg:#eceef1; --panel:#ffffff; --panel-2:#ffffff; --panel-3:#e6e9ee; \
    --tile:#ffffff; --tile-2:#f6f8fa; --tile-selected:#eef9f8; --ring-track:#d8dee5; \
    --text:#1c2126; --text-2:#4a5560; --text-3:#8a94a0; \
    --border:#e2e6eb; --border-strong:#cbd3dc; \
    --primary:#0d9488; --primary-2:#0284c7; --primary-soft:#dff3f0; \
    --grad-a:#0f9e8f; --grad-b:#1c8fd0; --grad:linear-gradient(135deg, var(--grad-a), var(--grad-b)); \
    --warn:#d97706; --warn-soft:#fdf3e3; --danger:#dc2626; \
    --hover:#e9ecf0; --ring-color:rgba(13,148,136,.22); \
    --glass:rgba(255,255,255,.88); --glass-border:rgba(15,23,42,.10); \
    --r-xl:20px; --r-lg:16px; --r-md:12px; --r-sm:10px; --r-xs:8px; \
    --shadow:0 2px 6px rgba(15,23,42,.12), 0 6px 14px rgba(15,23,42,.10); \
    --shadow-card:0 1px 2px rgba(15,23,42,.10), 0 4px 10px rgba(15,23,42,.12); \
    --shadow-tile:0 1px 2px rgba(15,23,42,.06); \
    --shadow-grad:0 2px 6px rgba(28,143,208,.32); --wash:rgba(28,143,208,.07); } \
";

const DARK_VARS: &str = " \
    :root { color-scheme: dark; \
    --bg:#14171c; --panel:#1b1f25; --panel-2:#1f242b; --panel-3:#2a303a; \
    --tile:#1c2127; --tile-2:#191d23; --tile-selected:#15282a; --ring-track:#2b313b; \
    --text:#e8eaed; --text-2:#a7b0bb; --text-3:#737d89; \
    --border:#272d36; --border-strong:#3b4452; \
    --primary:#2fd3c1; --primary-2:#4dc3f7; --primary-soft:#113130; \
    --grad-a:#12a898; --grad-b:#1f93d6; --grad:linear-gradient(135deg, var(--grad-a), var(--grad-b)); \
    --warn:#f59e0b; --warn-soft:#332711; --danger:#ef4444; \
    --hover:#222830; --ring-color:rgba(47,211,193,.26); \
    --glass:rgba(21,25,31,.86); --glass-border:rgba(255,255,255,.09); \
    --r-xl:20px; --r-lg:16px; --r-md:12px; --r-sm:10px; --r-xs:8px; \
    --shadow:0 2px 6px rgba(0,0,0,.45), 0 6px 14px rgba(0,0,0,.35); \
    --shadow-card:0 1px 2px rgba(0,0,0,.5), 0 4px 10px rgba(0,0,0,.30); \
    --shadow-tile:0 1px 2px rgba(0,0,0,.35); \
    --shadow-grad:0 2px 6px rgba(0,0,0,.45); --wash:rgba(31,147,214,.10); } \
";
