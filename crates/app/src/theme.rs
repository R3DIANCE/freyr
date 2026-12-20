//! Delta's app theme, as published on zed.dev. Each token is `(dark, light)`;
//! names follow Zed's theme keys. The choice is persisted in settings.json.

use std::sync::atomic::{AtomicBool, Ordering};

static DARK: AtomicBool = AtomicBool::new(true);

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

pub fn set_dark(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
}

fn pick(dark: u32, light: u32) -> u32 {
    if is_dark() {
        dark
    } else {
        light
    }
}

macro_rules! tokens {
    ($($(#[$m:meta])* $name:ident = $dark:literal, $light:literal;)*) => {
        $( $(#[$m])* pub fn $name() -> u32 { pick($dark, $light) } )*
    };
}

tokens! {
    /// editor.background: reading pane, inputs
    bg = 0x131519, 0xF7F7F4;
    /// panel.background: sidebar
    sidebar = 0x191C20, 0xECEDEA;
    /// background: message list
    panel = 0x171A1E, 0xE7E8E5;
    /// elevated_surface.background: dialogs
    elevated = 0x1A1D21, 0xFCFCF9;
    /// cards, quotes
    card = 0x111216, 0xF2F2EF;
    /// border.variant
    border = 0x25292E, 0xDFE1DC;
    border_strong = 0x30343A, 0xCED1CB;
    border_focused = 0x47679E, 0x7D82E8;
    text = 0xDEE0E2, 0x242529;
    muted = 0xADB1B7, 0x58585A;
    /// text.placeholder
    dim = 0x878D96, 0x7E8086;
    icon_muted = 0x818791, 0x58585A;
    accent = 0x74ADE8, 0x5C78E2;
    accent_hover = 0x85C1FF, 0x4A66D0;
    accent_text = 0x131519, 0xFCFCF9;
    /// translucent accent, for text selection
    selection = 0x2C4A6B, 0xC9D3F5;
    selected = 0x272C32, 0xDDE0DB;
    hover = 0x262A2F, 0xDFE2DD;
    star = 0xDEC184, 0xA48819;
    danger = 0xFF928A, 0xD03A42;
    success = 0x7BD979, 0x168C28;
    comment = 0xB58DE3, 0x8E63C8;
    warning = 0xDEC184, 0x9A6B00;
}

/// players.N.cursor: Delta's collaborator colors, used for avatars.
pub fn players() -> [u32; 7] {
    if is_dark() {
        [0x74ADE8, 0x465EBE, 0xBF956A, 0xB477CF, 0x6EB4BF, 0xD07277, 0xDEC184]
    } else {
        [0x5C78E2, 0x55A54E, 0xAD6E26, 0xA349AB, 0x3A82B7, 0xD36151, 0xA4195A]
    }
}

/// A Gmail label color (`#rrggbb`), or a stable fallback from the palette.
pub fn label_color(name: &str, color: Option<&str>) -> u32 {
    color
        .and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok())
        .unwrap_or_else(|| {
            let p = players();
            p[crate::util::hash(name) as usize % p.len()]
        })
}
