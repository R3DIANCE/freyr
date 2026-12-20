//! Lucide icons (ISC license) fetched from Iconify (api.iconify.design/lucide/*.svg),
//! stroke thinned to 1.6 to match Delta's line icons. They are embedded in the binary and
//! served to GPUI through an `AssetSource`; `svg()` draws them as a mask tinted by `text_color`.

use std::borrow::Cow;

use gpui::{px, rgb, svg, AssetSource, SharedString, Styled, Svg};

macro_rules! icons {
    ($($name:ident = $file:literal;)*) => {
        $( pub const $name: &str = concat!("icons/", $file); )*

        const ALL: &[(&str, &[u8])] = &[
            $( (concat!("icons/", $file), include_bytes!(concat!("../assets/icons/", $file))), )*
        ];
    };
}

icons! {
    INBOX = "inbox.svg";
    STAR = "star.svg";
    STAR_FILLED = "star-filled.svg";
    SEND = "send.svg";
    DRAFTS = "file-pen.svg";
    ARCHIVE = "archive.svg";
    UNARCHIVE = "archive-restore.svg";
    TRASH = "trash-2.svg";
    SEARCH = "search.svg";
    COMPOSE = "square-pen.svg";
    SUN = "sun.svg";
    MOON = "moon.svg";
    REPLY = "reply.svg";
    MAIL = "mail.svg";
    MAIL_OPEN = "mail-open.svg";
    CLOSE = "x.svg";
    TAG = "tag.svg";
    CHECK = "circle-check.svg";
    PANEL_LEFT = "panel-left.svg";
    SWITCH = "arrow-left-right.svg";
    REFRESH = "refresh-cw.svg";
    FORWARD = "forward.svg";
    WIN_MIN = "win-minus.svg";
    WIN_MAX = "win-square.svg";
    WIN_RESTORE = "win-copy.svg";
    WIN_CLOSE = "win-x.svg";
    SERVER = "server.svg";
    KEY = "key-round.svg";
    BACK = "arrow-left.svg";
    GLOBE = "globe.svg";
    SPARKLES = "sparkles.svg";
    DOWNLOAD = "download.svg";
    SETTINGS = "settings.svg";
    BELL = "bell.svg";
    VOLUME = "volume-2.svg";
    EYE = "eye.svg";
    HEART = "heart.svg";
    TRENDING_UP = "trending-up.svg";
    CLOCK = "clock.svg";
    SORT_AZ = "arrow-down-a-z.svg";
    MESSAGE = "message-circle.svg";
    FUNNEL = "funnel.svg";
    EYE_OFF = "eye-off.svg";
    BLOCKS = "blocks.svg";
    MINUS = "minus.svg";
    PLUS = "plus.svg";
}

/// Bundled fonts, shared by the text system and the SVG renderer.
pub const PLEX_REGULAR: &[u8] = include_bytes!("../assets/fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf");

/// Setup guide illustrations (full-color SVGs, drawn with `img()`).
pub const GUIDE: [&str; 5] = [
    "guide/step1.svg",
    "guide/step2.svg",
    "guide/step3.svg",
    "guide/step4.svg",
    "guide/step5.svg",
];

/// Provider logos (full-color, drawn with `img()`): SVG Logos and Simple Icons (CC0),
/// theSVG (MIT), selfh.st/icons (CC BY 4.0, Fastmail). Trademarks of their owners,
/// used only to identify each service.
macro_rules! providers {
    ($($id:literal => $file:literal,)*) => {
        pub fn provider_logo(id: &str) -> Option<&'static str> {
            match id {
                $($id => Some(concat!("providers/", $file)),)*
                _ => None,
            }
        }
        const PROVIDERS: &[(&str, &[u8])] = &[
            $((concat!("providers/", $file), include_bytes!(concat!("../assets/providers/", $file))),)*
        ];
    };
}

providers! {
    "google" => "gmail.svg",
    "gmail" => "gmail.svg",
    "microsoft" => "microsoft.svg",
    "icloud" => "icloud.svg",
    "yahoo" => "yahoo.svg",
    "aol" => "aol.svg",
    "fastmail" => "fastmail.svg",
    "zoho" => "zoho.svg",
    "gmx-com" => "gmx.svg",
    "gmx-net" => "gmx.svg",
    "mailcom" => "mailcom.svg",
    "yandex" => "yandex.svg",
    "proton-bridge" => "proton.svg",
}

const EXTRA: &[(&str, &[u8])] = &[
    ("guide/step1.svg", include_bytes!("../assets/guide/step1.svg")),
    ("guide/step2.svg", include_bytes!("../assets/guide/step2.svg")),
    ("guide/step3.svg", include_bytes!("../assets/guide/step3.svg")),
    ("guide/step4.svg", include_bytes!("../assets/guide/step4.svg")),
    ("guide/step5.svg", include_bytes!("../assets/guide/step5.svg")),
    ("fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf", PLEX_REGULAR),
];

/// A square icon. GPUI does not inherit text color into `svg()`, so the
/// color (a theme token) is always explicit, like Zed's `Icon` component.
pub fn icon(path: &'static str, size: f32, color: u32) -> Svg {
    svg().path(path).size(px(size)).flex_none().text_color(rgb(color))
}

/// Serves the embedded icons to GPUI.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(ALL
            .iter()
            .chain(EXTRA)
            .chain(PROVIDERS)
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(ALL
            .iter()
            .chain(EXTRA)
            .chain(PROVIDERS)
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}
