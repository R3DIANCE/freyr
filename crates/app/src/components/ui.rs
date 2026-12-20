//! Stateless building blocks styled after Delta (buttons, rows, chips, avatars).

use gpui::{
    div, prelude::*, px, rgb, rgba, Animation, AnimationExt, AnyElement, AnyView, App, Context, Div, ElementId,
    FontWeight, SharedString, Stateful, Window, WindowControlArea,
};

use crate::{icons, icons::icon, theme, util};

pub const UI_FONT: &str = "IBM Plex Sans";
pub const UI_FONT_SIZE: f32 = 13.;
pub const TITLEBAR_H: f32 = 32.;
pub const STATUSBAR_H: f32 = 36.;
pub const SIDEBAR_W: f32 = 264.;
/// Icon size for toolbar, sidebar and rail buttons, and their square hit area.
pub const ICON: f32 = 18.;
pub const ICON_HIT: f32 = 28.;
/// Spacing scale. Every column's content starts `PAD` from its left edge:
/// sidebar rows, section titles, rail icons, list items, status bar, title bar.
pub const PAD: f32 = 14.;
/// Between an icon and its label.
pub const GAP: f32 = 8.;
/// Between adjacent icon buttons.
pub const TOOL_GAP: f32 = 2.;
/// Edge padding for a row of icon buttons, so their icons (not their hover
/// boxes) line up on `PAD`.
pub const TOOL_PAD: f32 = PAD - (ICON_HIT - ICON) / 2.;
/// Left/right margin of the reading pane; the title bar's subject aligns to it.
pub const READER_PAD: f32 = 32.;
/// Width of the collapsed, icon-only sidebar: icons centred on the `PAD` column.
pub const RAIL_W: f32 = 2. * PAD + ICON;
pub const LIST_W: f32 = 360.;
/// Drag limits for the resizable panes; the reader always keeps `READER_MIN`.
pub const SIDEBAR_RANGE: (f32, f32) = (256., 440.);
pub const LIST_RANGE: (f32, f32) = (280., 640.);
pub const READER_MIN: f32 = 360.;

/// Clamps a pane width to `range`, never past `room` (but never below the minimum).
pub fn pane_width(w: f32, range: (f32, f32), room: f32) -> f32 {
    w.min(range.1.min(room)).max(range.0)
}

/// Primary = accent fill; secondary = Delta's outlined ghost element.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, primary: bool) -> Stateful<Div> {
    button_base(id, primary).child(label.into())
}

pub fn button_base(id: impl Into<ElementId>, primary: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(5.))
        .px(px(10.))
        .h(px(26.))
        .rounded_sm()
        .cursor_pointer()
        .text_size(px(12.))
        .border_1()
        .when(primary, |d| {
            d.bg(rgb(theme::accent()))
                .border_color(rgb(theme::accent()))
                .text_color(rgb(theme::accent_text()))
                .font_weight(FontWeight::SEMIBOLD)
                .hover(|s| s.bg(rgb(theme::accent_hover())))
        })
        .when(!primary, |d| {
            d.border_color(rgb(theme::border_strong()))
                .text_color(rgb(theme::text()))
                .hover(|s| s.bg(rgb(theme::hover())))
        })
}

pub fn icon_button(
    id: impl Into<ElementId>,
    path: &'static str,
    label: impl Into<SharedString>,
    primary: bool,
) -> Stateful<Div> {
    button_base(id, primary)
        .child(icon(path, 13., if primary { theme::accent_text() } else { theme::muted() }))
        .child(label.into())
}

/// The app version, shown in the sidebar footer.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A floating label with an optional shortcut, shown on hover: elevated card,
/// soft shadow, keys as small chips; fades and slides in.
pub struct Tooltip {
    text: SharedString,
    keys: Option<&'static str>,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let keys = self.keys.map(|k| {
            // "Ctrl+Shift+X" -> three chips; single glyph strings stay one chip.
            let parts: Vec<&'static str> = if k.contains('+') { k.split('+').collect() } else { vec![k] };
            div().flex().items_center().gap(px(3.)).children(parts.into_iter().map(|p| {
                div()
                    .min_w(px(18.))
                    .h(px(18.))
                    .px(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .bg(rgb(theme::hover()))
                    .border_1()
                    .border_color(rgb(theme::border_strong()))
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::muted()))
                    .child(p)
            }))
        });
        // Offset so the bubble doesn't sit under the cursor.
        div().pl(px(10.)).pt(px(12.)).child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .pl(px(10.))
                .pr(px(if keys.is_some() { 6. } else { 10. }))
                .h(px(28.))
                .rounded(px(7.))
                .bg(rgb(theme::elevated()))
                .border_1()
                .border_color(rgb(theme::border_strong()))
                .shadow_lg()
                .font_family(UI_FONT)
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(theme::text()))
                .child(self.text.clone())
                .children(keys)
                .with_animation(
                    "tooltip-in",
                    Animation::new(std::time::Duration::from_millis(140)).with_easing(gpui::ease_out_quint()),
                    |d, t| d.opacity(t).mt(px(4. * (1. - t))),
                ),
        )
    }
}

/// Builder for `.tooltip(...)`: `tooltip("Compose", Some("C"))`.
pub fn tooltip(text: impl Into<SharedString>, keys: Option<&'static str>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tooltip { text: text.clone(), keys }).into()
}

pub fn ghost_icon(id: impl Into<ElementId>, path: &'static str) -> Stateful<Div> {
    ghost_icon_tinted(id, path, theme::icon_muted())
}

pub fn ghost_icon_tinted(id: impl Into<ElementId>, path: &'static str, color: u32) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(ICON_HIT))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(theme::hover())))
        .child(icon(path, ICON, color))
}

pub fn ghost_labeled(id: impl Into<ElementId>, path: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(ICON_HIT))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(6.))
        .rounded_sm()
        .cursor_pointer()
        .text_size(px(UI_FONT_SIZE))
        .text_color(rgb(theme::text()))
        .hover(|s| s.bg(rgb(theme::hover())))
        .child(icon(path, ICON, theme::icon_muted()))
        .child(label)
}

pub fn sidebar_row(
    id: impl Into<ElementId>,
    path: &'static str,
    icon_color: Option<u32>,
    label: impl Into<SharedString>,
    active: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(GAP))
        .pl(px(PAD))
        .pr(px(PAD))
        .h(px(30.))
        .flex_none()
        .cursor_pointer()
        .text_size(px(UI_FONT_SIZE))
        .text_color(rgb(theme::text()))
        .when(active, |d| d.bg(rgb(theme::selected())))
        .when(!active, |d| d.hover(|s| s.bg(rgb(theme::hover()))))
        .child(icon(
            path,
            ICON,
            icon_color.unwrap_or(if active { theme::text() } else { theme::icon_muted() }),
        ))
        .child(div().flex_1().min_w(px(0.)).truncate().child(label.into()))
}

pub fn sidebar_section(title: &'static str) -> Div {
    div()
        .pl(px(PAD))
        .pt(px(10.))
        .pb(px(4.))
        .text_size(px(UI_FONT_SIZE))
        .text_color(rgb(theme::muted()))
        .child(title)
}

pub fn count_badge(count: u64, highlight: bool) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(if highlight { theme::accent() } else { theme::dim() }))
        .child(if count > 999 { "999+".to_string() } else { count.to_string() })
}

/// Empty space that drags the window. Buttons stay outside it so they keep clicks.
pub fn drag_space() -> Div {
    div().flex_1().h_full().window_control_area(WindowControlArea::Drag)
}

pub fn separator() -> Div {
    div().mx(px(6.)).w(px(1.)).h(px(14.)).flex_none().bg(rgb(theme::border_strong()))
}

/// Windows caption buttons drawn by the app (HTMINBUTTON / HTMAXBUTTON / HTCLOSE).
pub fn window_controls(window: &Window) -> Div {
    let caption = |id: &'static str, path: &'static str, area: WindowControlArea, close: bool| {
        div()
            .id(id)
            .w(px(44.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .window_control_area(area)
            .when(close, |d| d.hover(|s| s.bg(rgb(0xC42B1C))))
            .when(!close, |d| d.hover(|s| s.bg(rgb(theme::hover()))))
            .child(icon(path, 14., theme::text()))
    };
    div()
        .h_full()
        .flex()
        .flex_none()
        .child(caption("win-min", icons::WIN_MIN, WindowControlArea::Min, false))
        .child(caption(
            "win-max",
            if window.is_maximized() { icons::WIN_RESTORE } else { icons::WIN_MAX },
            WindowControlArea::Max,
            false,
        ))
        .child(caption("win-close", icons::WIN_CLOSE, WindowControlArea::Close, true))
}

pub fn kbd(keys: &'static str) -> Div {
    div()
        .flex_none()
        .px(px(4.))
        .rounded_sm()
        .border_1()
        .border_color(rgb(theme::border_strong()))
        .text_size(px(10.))
        .text_color(rgb(theme::dim()))
        .child(keys)
}

pub fn label_chip(name: &str, color: Option<&str>) -> Div {
    let c = theme::label_color(name, color);
    div()
        .flex_none()
        .px(px(5.))
        .rounded_sm()
        .text_size(px(10.))
        .bg(rgba((c << 8) | 0x30))
        .text_color(rgb(theme::text()))
        .child(name.to_string())
}

pub fn avatar(name: &str, diameter: f32) -> AnyElement {
    let colors = theme::players();
    div()
        .size(px(diameter))
        .flex_none()
        .rounded_full()
        .bg(rgb(colors[util::hash(name) as usize % colors.len()]))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px((diameter * 0.4).max(9.)))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(0xFCFCF9))
        .child(util::initials(name))
        .into_any_element()
}

/// Centered icon + message, for empty states.
pub fn empty_state(path: &'static str, message: impl Into<SharedString>) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .p_8()
        .text_color(rgb(theme::dim()))
        .child(icon(path, 28., theme::dim()))
        .child(div().text_sm().text_center().child(message.into()))
}

/// An on/off switch (attach `.on_click` to change it).
pub fn toggle(id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(34.))
        .h(px(20.))
        .flex_none()
        .flex()
        .items_center()
        .px(px(2.))
        .rounded_full()
        .cursor_pointer()
        .border_1()
        .when(on, |d| d.bg(rgb(theme::accent())).border_color(rgb(theme::accent())).justify_end())
        .when(!on, |d| d.bg(rgb(theme::card())).border_color(rgb(theme::border_strong())).justify_start())
        .child(
            div()
                .size(px(14.))
                .rounded_full()
                .bg(rgb(if on { theme::accent_text() } else { theme::muted() })),
        )
}
