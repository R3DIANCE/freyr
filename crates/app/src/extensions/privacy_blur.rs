//! Privacy Blur extension: mail content stays covered until the user presses and holds
//! on it for a configurable time. It covers itself again whenever the window
//! loses focus or is hidden, and from the sidebar's eye button.
//!
//! GPUI has no blur filter, so the cover is a frosted surface with soft
//! placeholder shapes; nothing of the real content is drawn through it.

use std::time::{Duration, Instant};

use gpui::{div, prelude::*, px, rgb, AnyElement, Context, FontWeight, MouseButton, Task};

use super::Builtin;
use crate::{
    icons::{self, icon},
    theme,
    workspace::Workspace,
};

pub const ID: &str = "privacy-blur";

pub const META: Builtin = Builtin {
    id: ID,
    name: "Privacy Blur",
    tagline: "Hide your mail until you press and hold to reveal it.",
    description: "Covers the message list and reading pane so nobody can read over your shoulder. \
        Press and hold anywhere on the cover to reveal it; the hold time is yours to choose. \
        The cover comes back whenever Freyr loses focus or goes to the tray, or with one click on the eye in the sidebar. \
        Subjects are hidden from the title bar and notifications too.",
    category: "Privacy",
    icon: icons::EYE_OFF,
};

pub const MIN_HOLD_MS: u32 = 250;
pub const MAX_HOLD_MS: u32 = 10_000;
pub const STEP_MS: u32 = 250;

#[derive(Default)]
pub struct Privacy {
    pub revealed: bool,
    /// 0..1 while the user is holding.
    pub progress: f32,
    hold: Option<Task<()>>,
}

impl Privacy {
    pub fn conceal(&mut self) {
        self.revealed = false;
        self.cancel();
    }

    pub fn cancel(&mut self) {
        self.hold = None;
        self.progress = 0.0;
    }
}

impl Workspace {
    /// Whether content is currently covered.
    pub fn privacy_covered(&self, cx: &gpui::App) -> bool {
        self.extension_installed(ID, cx) && !self.privacy.revealed
    }

    fn start_reveal(&mut self, cx: &mut Context<Self>) {
        if self.privacy.hold.is_some() {
            return;
        }
        let hold = self.mail.read(cx).settings().extensions.privacy_blur.hold_ms.clamp(MIN_HOLD_MS, MAX_HOLD_MS);
        let total = Duration::from_millis(hold as u64);
        let start = Instant::now();
        self.privacy.hold = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(16)).await;
            let done = this.update(cx, |this, cx| {
                let p = (start.elapsed().as_secs_f32() / total.as_secs_f32()).min(1.0);
                if p >= 1.0 {
                    this.privacy.revealed = true;
                    this.privacy.cancel();
                } else {
                    this.privacy.progress = p;
                }
                cx.notify();
                p >= 1.0
            });
            if !matches!(done, Ok(false)) {
                break;
            }
        }));
    }

    fn cancel_reveal(&mut self, cx: &mut Context<Self>) {
        if self.privacy.hold.is_some() {
            self.privacy.cancel();
            cx.notify();
        }
    }

    pub fn conceal(&mut self, cx: &mut Context<Self>) {
        self.privacy.conceal();
        cx.notify();
    }

    /// Hold time stepper in the marketplace: +/- one step, clamped.
    pub fn step_privacy_hold(&mut self, up: bool, cx: &mut Context<Self>) {
        self.set_setting(
            |s| {
                let ms = &mut s.extensions.privacy_blur.hold_ms;
                let next = if up { ms.saturating_add(STEP_MS) } else { ms.saturating_sub(STEP_MS) };
                // Snap odd values (from an edited file) onto the grid.
                *ms = (next / STEP_MS * STEP_MS).clamp(MIN_HOLD_MS, MAX_HOLD_MS);
            },
            cx,
        );
    }
}

/// "1.25 s"
pub fn format_hold(ms: u32) -> String {
    let s = format!("{:.2}", ms as f32 / 1000.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s} s")
}

/// A soft placeholder row standing in for a message.
fn ghost_row(ix: usize) -> gpui::Div {
    let w = [72., 55., 64., 48., 80., 60., 68., 52.][ix % 8];
    let bar = |width: f32, h: f32, alpha: u32| {
        div().w(gpui::relative(width / 100.)).h(px(h)).rounded_full().bg(gpui::rgba((theme::muted() << 8) | alpha))
    };
    div()
        .flex()
        .gap_3()
        .px_5()
        .py_3()
        .child(div().size(px(28.)).flex_none().rounded_full().bg(gpui::rgba((theme::muted() << 8) | 0x18)))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(7.))
                .child(bar(w * 0.5, 9., 0x26))
                .child(bar(w, 8., 0x1a))
                .child(bar(w * 0.8, 8., 0x12)),
        )
}

pub fn render(ws: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let hold_ms = ws.mail.read(cx).settings().extensions.privacy_blur.hold_ms;
    let progress = ws.privacy.progress;
    let holding = progress > 0.0;

    let badge = div()
        .size(px(56.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(theme::elevated()))
        .border_2()
        .border_color(rgb(if holding { theme::accent() } else { theme::border_strong() }))
        .shadow_lg()
        .child(icon(if holding { icons::EYE } else { icons::EYE_OFF }, 22., if holding { theme::accent() } else { theme::muted() }));

    let card = div()
        .flex()
        .flex_col()
        .items_center()
        .gap_3()
        .px_8()
        .py_6()
        .rounded_xl()
        .bg(rgb(theme::elevated()))
        .border_1()
        .border_color(rgb(theme::border()))
        .shadow_lg()
        .child(badge)
        .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child("Content hidden"))
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(theme::muted()))
                .child(format!("Press and hold for {} to reveal", format_hold(hold_ms))),
        )
        .child(
            div().w(px(160.)).h(px(4.)).rounded_full().bg(rgb(theme::selected())).child(
                div().h_full().rounded_full().bg(rgb(theme::accent())).w(gpui::relative(progress)),
            ),
        );

    div()
        .id("privacy-cover")
        .absolute()
        .inset_0()
        .bg(rgb(theme::panel()))
        .cursor_pointer()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            this.start_reveal(cx);
        }))
        .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.cancel_reveal(cx)))
        .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.cancel_reveal(cx)))
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            if !hovered {
                this.cancel_reveal(cx);
            }
        }))
        .child(div().flex().flex_col().pt_2().children((0..14).map(ghost_row)))
        .child(div().absolute().inset_0().flex().items_center().justify_center().child(card))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::format_hold;

    #[test]
    fn hold_labels() {
        assert_eq!(format_hold(1250), "1.25 s");
        assert_eq!(format_hold(1000), "1 s");
        assert_eq!(format_hold(500), "0.5 s");
    }
}
