//! The message body in the reading pane: selectable text (drag, double-click a
//! word, triple-click a paragraph, Shift+click, Ctrl/Cmd+A, Ctrl/Cmd+C), links
//! that open in the browser, right-to-left paragraphs, and images.
//!
//! Images carried inside the message are shown directly. Remote images are
//! listed but never fetched until the user asks, since loading them tells the
//! sender the message was opened.

use std::{cell::Cell, ops::Range, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    actions, canvas, div, img, point, prelude::*, px, rgb, AnyElement, App, ClickEvent, ClipboardItem, Context,
    CursorStyle, FocusHandle, Focusable, HighlightStyle, Image, ImageFormat, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, Point, SharedString, StyledText, Task, TextLayout,
    UnderlineStyle, Window,
};
use mail_core::MessageBody;

use crate::{
    components::{
        rich_text::{self, Link},
        ui::{button, icon_button},
    },
    icons::{self, icon},
    theme,
};

actions!(reader, [CopySelection, SelectAllText]);

/// Long messages are cut to keep layout fast.
const MAX_RENDERED: usize = 120_000;
const MAX_REMOTE_BYTES: u64 = 10 * 1024 * 1024;
/// A press that moves less than this is a click (opens links), not a drag.
const CLICK_SLOP: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Pos {
    block: usize,
    offset: usize,
}

struct Block {
    text: SharedString,
    quoted: bool,
    rtl: bool,
    links: Vec<Link>,
}

enum Remote {
    Hidden,
    Loading,
    Loaded { images: Vec<Arc<Image>>, failed: usize },
}

pub struct ReaderBody {
    focus: FocusHandle,
    source: Option<Arc<MessageBody>>,
    blocks: Vec<Block>,
    images: Vec<(SharedString, Arc<Image>)>,
    attachments: Vec<String>,
    truncated: bool,
    remote_urls: Vec<String>,
    remote: Remote,
    /// Text layouts from the last render, for hit-testing; valid once painted.
    layouts: Vec<TextLayout>,
    generation: u64,
    painted: Rc<Cell<u64>>,
    anchor: Option<Pos>,
    head: Option<Pos>,
    dragging: bool,
    press: Option<Point<Pixels>>,
    hovered_link: Option<(usize, usize)>,
    _remote_task: Option<Task<()>>,
    /// Demo hook: a selection to apply once the body has loaded.
    #[cfg(feature = "demo")]
    demo_select: Option<(usize, Range<usize>)>,
}

impl Focusable for ReaderBody {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Splits text into paragraphs and quote blocks (lines starting with `>`).
fn blocks(text: &str) -> Vec<Block> {
    let mut raw: Vec<(bool, String)> = Vec::new();
    let mut blank = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let quoted = trimmed.starts_with('>');
        if !quoted && line.trim().is_empty() {
            blank = true;
            continue;
        }
        let content = if quoted { trimmed.trim_start_matches('>').trim_start() } else { line };
        match raw.last_mut() {
            Some((q, s)) if *q == quoted && (quoted || !blank) => {
                s.push('\n');
                s.push_str(content);
            }
            _ => raw.push((quoted, content.to_string())),
        }
        blank = false;
    }
    raw.into_iter()
        .filter(|(_, s)| !s.trim().is_empty())
        .map(|(quoted, s)| {
            let s = s.trim_matches('\n').to_string();
            Block { rtl: rich_text::is_rtl(&s), links: rich_text::find_links(&s), text: s.into(), quoted }
        })
        .collect()
}

fn image_format(name: &str) -> Option<ImageFormat> {
    Some(match name {
        "png" => ImageFormat::Png,
        "jpeg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        "webp" => ImageFormat::Webp,
        "bmp" => ImageFormat::Bmp,
        _ => return None,
    })
}

/// Sniffs an image format from its first bytes (never trust a server's type).
fn sniff(bytes: &[u8]) -> Option<ImageFormat> {
    Some(match bytes {
        [0x89, b'P', b'N', b'G', ..] => ImageFormat::Png,
        [0xFF, 0xD8, 0xFF, ..] => ImageFormat::Jpeg,
        [b'G', b'I', b'F', b'8', ..] => ImageFormat::Gif,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ImageFormat::Webp,
        [b'B', b'M', ..] => ImageFormat::Bmp,
        _ => return None,
    })
}

fn fetch_image(url: &str) -> Option<Arc<Image>> {
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .http_status_as_error(true)
        .max_redirects(5)
        .timeout_global(Some(Duration::from_secs(20)))
        // A generic agent: nothing that identifies Freyr or the user.
        .user_agent("Mozilla/5.0")
        .build();
    let bytes = ureq::Agent::new_with_config(config)
        .get(url)
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(MAX_REMOTE_BYTES)
        .read_to_vec()
        .ok()?;
    let format = sniff(&bytes)?;
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

/// Horizontal offset of the visual row at `y` in a right-aligned layout, so
/// hit-testing (which assumes left alignment) lands on the right glyph.
fn right_align_shift(layout: &TextLayout, p: Point<Pixels>) -> Pixels {
    let bounds = layout.bounds();
    let line_height = layout.line_height();
    let mut top = bounds.top();
    let lines = layout.line_layouts();
    for (i, line) in lines.iter().enumerate() {
        let rows = line.wrap_boundaries().len() + 1;
        let height = line_height * rows as f32;
        if p.y < top + height || i + 1 == lines.len() {
            let row = (((p.y - top) / line_height).floor().max(0.0) as usize).min(rows - 1);
            let x_at = |ix: usize| {
                let b = &line.wrap_boundaries()[ix];
                line.unwrapped_layout.runs.get(b.run_ix).and_then(|r| r.glyphs.get(b.glyph_ix)).map_or(px(0.), |g| g.position.x)
            };
            let start = if row == 0 { px(0.) } else { x_at(row - 1) };
            let end = if row + 1 < rows { x_at(row) } else { line.unwrapped_layout.width };
            return (bounds.size.width - (end - start).abs()).max(px(0.));
        }
        top += height;
    }
    px(0.)
}

impl ReaderBody {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            source: None,
            blocks: Vec::new(),
            images: Vec::new(),
            attachments: Vec::new(),
            truncated: false,
            remote_urls: Vec::new(),
            remote: Remote::Hidden,
            layouts: Vec::new(),
            generation: 0,
            painted: Rc::new(Cell::new(u64::MAX)),
            anchor: None,
            head: None,
            dragging: false,
            press: None,
            hovered_link: None,
            _remote_task: None,
            #[cfg(feature = "demo")]
            demo_select: None,
        }
    }

    /// Shows `body` (no-op if it's already shown).
    pub fn sync(&mut self, body: Option<Arc<MessageBody>>, cx: &mut Context<Self>) {
        let same = match (&self.source, &body) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        let Some(b) = body.as_ref() else {
            #[cfg(feature = "demo")]
            let demo_select = self.demo_select.take();
            *self = Self { focus: self.focus.clone(), painted: self.painted.clone(), ..Self::new(cx) };
            #[cfg(feature = "demo")]
            {
                self.demo_select = demo_select;
            }
            cx.notify();
            return;
        };
        let truncated = b.text.len() > MAX_RENDERED;
        let mut end = b.text.len().min(MAX_RENDERED);
        while !b.text.is_char_boundary(end) {
            end -= 1;
        }
        self.blocks = blocks(&b.text[..end]);
        self.truncated = truncated;
        self.attachments = b.attachments.clone();
        self.images = b
            .images
            .iter()
            .filter_map(|i| Some((i.name.clone().into(), Arc::new(Image::from_bytes(image_format(&i.format)?, i.data.to_vec())))))
            .collect();
        self.remote_urls = b.remote_images.clone();
        self.remote = Remote::Hidden;
        self._remote_task = None;
        self.anchor = None;
        self.head = None;
        self.dragging = false;
        self.hovered_link = None;
        self.source = body;
        #[cfg(feature = "demo")]
        if let Some((block, range)) = self.demo_select.take() {
            self.select_for_demo(block, range, cx);
        }
        cx.notify();
    }

    #[cfg(feature = "demo")]
    pub fn select_for_demo(&mut self, block: usize, range: Range<usize>, cx: &mut Context<Self>) {
        if block >= self.blocks.len() {
            // Not loaded yet: `sync` applies it when the body arrives.
            self.demo_select = Some((block, range));
        } else {
            self.anchor = Some(Pos { block, offset: range.start });
            self.head = Some(Pos { block, offset: range.end.min(self.blocks[block].text.len()) });
            cx.notify();
        }
    }

    fn selection(&self) -> Option<(Pos, Pos)> {
        let (a, h) = (self.anchor?, self.head?);
        (a != h).then(|| if a < h { (a, h) } else { (h, a) })
    }

    fn selected_range(&self, block: usize) -> Option<Range<usize>> {
        let (start, end) = self.selection()?;
        if block < start.block || block > end.block {
            return None;
        }
        let len = self.blocks[block].text.len();
        let s = if block == start.block { start.offset } else { 0 };
        let e = if block == end.block { end.offset } else { len };
        (s < e).then_some(s..e)
    }

    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection()?;
        let parts: Vec<&str> = (start.block..=end.block)
            .filter_map(|b| self.selected_range(b).map(|r| &self.blocks[b].text[r]))
            .collect();
        Some(parts.join("\n\n"))
    }

    /// The text position under `p`, if the last frame has been painted.
    fn hit(&self, p: Point<Pixels>) -> Option<Pos> {
        if self.painted.get() != self.generation || self.layouts.len() != self.blocks.len() || self.blocks.is_empty() {
            return None;
        }
        for (i, layout) in self.layouts.iter().enumerate() {
            let b = layout.bounds();
            if p.y < b.top() {
                return Some(Pos { block: i, offset: 0 });
            }
            if p.y <= b.bottom() {
                let p = if self.blocks[i].rtl { point(p.x - right_align_shift(layout, p), p.y) } else { p };
                let ix = match layout.index_for_position(p) {
                    Ok(ix) | Err(ix) => ix,
                };
                let text = &self.blocks[i].text;
                let mut ix = ix.min(text.len());
                while !text.is_char_boundary(ix) {
                    ix -= 1;
                }
                return Some(Pos { block: i, offset: ix });
            }
        }
        let last = self.blocks.len() - 1;
        Some(Pos { block: last, offset: self.blocks[last].text.len() })
    }

    fn link_at(&self, pos: Pos) -> Option<(usize, usize)> {
        let block = self.blocks.get(pos.block)?;
        block
            .links
            .iter()
            .position(|l| l.range.contains(&pos.offset))
            .map(|ix| (pos.block, ix))
    }

    fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some(pos) = self.hit(ev.position) else { return };
        let text = &self.blocks[pos.block].text;
        match ev.click_count {
            2 => {
                let r = rich_text::word_at(text, pos.offset);
                self.anchor = Some(Pos { block: pos.block, offset: r.start });
                self.head = Some(Pos { block: pos.block, offset: r.end });
            }
            n if n >= 3 => {
                self.anchor = Some(Pos { block: pos.block, offset: 0 });
                self.head = Some(Pos { block: pos.block, offset: text.len() });
            }
            _ if ev.modifiers.shift && self.anchor.is_some() => self.head = Some(pos),
            _ => {
                self.anchor = Some(pos);
                self.head = Some(pos);
                self.press = Some(ev.position);
            }
        }
        self.dragging = ev.click_count <= 1;
        cx.notify();
    }

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.dragging && ev.pressed_button == Some(MouseButton::Left) {
            if let Some(pos) = self.hit(ev.position) {
                if self.head != Some(pos) {
                    self.head = Some(pos);
                    cx.notify();
                }
            }
            return;
        }
        let hovered = self.hit(ev.position).and_then(|p| self.link_at(p));
        if hovered != self.hovered_link {
            self.hovered_link = hovered;
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, ev: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let was_click = self.press.take().is_some_and(|p| {
            let d = ev.position - p;
            f32::from(d.x).abs() < CLICK_SLOP && f32::from(d.y).abs() < CLICK_SLOP
        });
        self.dragging = false;
        if was_click && self.selection().is_none() {
            if let Some((b, l)) = self.hit(ev.position).and_then(|p| self.link_at(p)) {
                let url = self.blocks[b].links[l].url.clone();
                if rich_text::safe_to_open(&url) {
                    cx.open_url(&url);
                }
            }
        }
        cx.notify();
    }

    fn copy(&mut self, _: &CopySelection, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn select_all(&mut self, _: &SelectAllText, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(last) = self.blocks.len().checked_sub(1) {
            self.anchor = Some(Pos { block: 0, offset: 0 });
            self.head = Some(Pos { block: last, offset: self.blocks[last].text.len() });
            cx.notify();
        }
    }

    fn load_remote(&mut self, cx: &mut Context<Self>) {
        let urls = self.remote_urls.clone();
        self.remote = Remote::Loading;
        cx.notify();
        self._remote_task = Some(cx.spawn(async move |this, cx| {
            let total = urls.len();
            let images: Vec<Arc<Image>> = cx
                .background_executor()
                .spawn(async move { urls.iter().filter_map(|u| fetch_image(u)).collect() })
                .await;
            this.update(cx, |this, cx| {
                let failed = total - images.len();
                this.remote = Remote::Loaded { images, failed };
                cx.notify();
            })
            .ok();
        }));
    }

    fn highlights(&self, ix: usize) -> Vec<(Range<usize>, HighlightStyle)> {
        let block = &self.blocks[ix];
        let accent = gpui::Hsla::from(rgb(theme::accent()));
        let selection = self.selected_range(ix);
        // Cut the text at every link and selection edge, then style each piece.
        let mut cuts: Vec<usize> = vec![0, block.text.len()];
        for l in &block.links {
            cuts.extend([l.range.start, l.range.end]);
        }
        if let Some(s) = &selection {
            cuts.extend([s.start, s.end]);
        }
        cuts.sort_unstable();
        cuts.dedup();
        let mut out = Vec::new();
        for w in cuts.windows(2) {
            let (a, b) = (w[0], w[1]);
            let mut style = HighlightStyle::default();
            if let Some((li, link)) = block.links.iter().enumerate().find(|(_, l)| l.range.start <= a && b <= l.range.end) {
                let hovered = self.hovered_link == Some((ix, li));
                let _ = link;
                style.color = Some(accent);
                style.underline = Some(UnderlineStyle { thickness: px(if hovered { 1.5 } else { 1. }), color: Some(accent), wavy: false });
            }
            if selection.as_ref().is_some_and(|s| s.start <= a && b <= s.end) {
                style.background_color = Some(gpui::Hsla::from(rgb(theme::selection())));
            }
            if style != HighlightStyle::default() {
                out.push((a..b, style));
            }
        }
        out
    }
}

impl Render for ReaderBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let painted = self.painted.clone();
        let mut layouts = Vec::with_capacity(self.blocks.len());
        let blocks: Vec<AnyElement> = (0..self.blocks.len())
            .map(|ix| {
                let block = &self.blocks[ix];
                // GPUI lays paragraphs out with an LTR base direction, which pushes a
                // trailing "." or "!" of a Hebrew/Arabic paragraph to the wrong end.
                // A closing RIGHT-TO-LEFT MARK (zero width, after every real offset)
                // makes those neutrals resolve RTL. Copy uses `block.text`, without it.
                let shown: SharedString =
                    if block.rtl { format!("{}\u{200F}", block.text).into() } else { block.text.clone() };
                let text = StyledText::new(shown).with_highlights(self.highlights(ix));
                layouts.push(text.layout().clone());
                div()
                    .relative()
                    .when(block.rtl, |d| d.text_right())
                    .when(block.quoted, |d| {
                        d.px_3()
                            .py_2()
                            .rounded_sm()
                            .bg(rgb(theme::card()))
                            .border_1()
                            .border_color(rgb(theme::border()))
                            .text_color(rgb(theme::muted()))
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .when(block.rtl, |d| d.right_0())
                                    .when(!block.rtl, |d| d.left_0())
                                    .w(px(1.))
                                    .bg(rgb(theme::comment())),
                            )
                    })
                    .child(text)
                    .into_any_element()
            })
            .collect();
        self.layouts = layouts;

        let remote_count = self.remote_urls.len();
        let remote_bar: Option<AnyElement> = match &self.remote {
            Remote::Hidden if remote_count > 0 => Some(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(theme::card()))
                    .border_1()
                    .border_color(rgb(theme::border()))
                    .child(icon(icons::EYE_OFF, 14., theme::icon_muted()))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .text_color(rgb(theme::muted()))
                            .child(format!(
                                "{remote_count} remote image{} blocked. Loading them tells the sender you opened this message.",
                                if remote_count == 1 { "" } else { "s" }
                            )),
                    )
                    .child(button("remote-load", "Show images", false).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.load_remote(cx)),
                    ))
                    .into_any_element(),
            ),
            Remote::Loading => Some(
                div().text_size(px(12.)).text_color(rgb(theme::dim())).child("Loading remote images…").into_any_element(),
            ),
            _ => None,
        };
        let loaded: Vec<Arc<Image>> = match &self.remote {
            Remote::Loaded { images, .. } => images.clone(),
            _ => Vec::new(),
        };
        let failed = match &self.remote {
            Remote::Loaded { failed, .. } => *failed,
            _ => 0,
        };
        let pictures: Vec<(Option<SharedString>, Arc<Image>)> = self
            .images
            .iter()
            .map(|(n, i)| (Some(n.clone()), i.clone()))
            .chain(loaded.into_iter().map(|i| (None, i)))
            .collect();

        let cursor = if self.hovered_link.is_some() && !self.dragging { CursorStyle::PointingHand } else { CursorStyle::IBeam };

        div()
            .id("reader-body")
            .key_context("ReaderBody")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::select_all))
            .flex()
            .flex_col()
            .gap_3()
            .text_color(rgb(theme::text()))
            .line_height(px(22.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .cursor(cursor)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                    .on_mouse_move(cx.listener(Self::on_mouse_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .children(blocks)
                    // Marks this frame's layouts as safe to hit-test.
                    .child(canvas(|_, _, _| (), move |_, _, _, _| painted.set(generation)).w_full().h(px(0.))),
            )
            .when(self.truncated, |d| {
                d.child(div().text_size(px(12.)).text_color(rgb(theme::dim())).child("This message is long; the rest is available in the web client."))
            })
            .children(remote_bar)
            .when(failed > 0, |d| {
                d.child(div().text_size(px(12.)).text_color(rgb(theme::dim())).child(format!(
                    "{failed} image{} couldn't be loaded (not HTTPS, too large, or not an image).",
                    if failed == 1 { "" } else { "s" }
                )))
            })
            .when(!pictures.is_empty(), |d| {
                d.child(div().flex().flex_col().gap_3().pt_1().children(pictures.into_iter().enumerate().map(|(ix, (name, image))| {
                    div()
                        .id(("reader-image", ix))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            img(image)
                                .max_w_full()
                                .max_h(px(520.))
                                .object_fit(ObjectFit::Contain)
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(theme::border())),
                        )
                        .when_some(name, |d, n| d.child(div().text_size(px(11.)).text_color(rgb(theme::dim())).child(n)))
                })))
            })
            .when(!self.attachments.is_empty(), |d| {
                d.child(div().flex().flex_wrap().gap_2().pt_2().children(self.attachments.iter().map(|name| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .px_2()
                        .h(px(26.))
                        .rounded_sm()
                        .border_1()
                        .border_color(rgb(theme::border_strong()))
                        .text_size(px(12.))
                        .child(icon(icons::DRAFTS, 12., theme::icon_muted()))
                        .child(name.clone())
                })))
            })
            .when(!self.attachments.is_empty(), |d| {
                d.child(
                    icon_button("attachments-web", icons::GLOBE, "Open attachments in the web client", false)
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::workspace::OpenInGmail), cx)),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_paragraphs_and_quotes() {
        let b = blocks("Hi there\nsecond line\n\n> quoted\n> more\n\nשלום עולם\n\nbye https://x.example");
        let summary: Vec<(String, bool, bool, usize)> =
            b.iter().map(|b| (b.text.to_string(), b.quoted, b.rtl, b.links.len())).collect();
        assert_eq!(
            summary,
            [
                ("Hi there\nsecond line".to_string(), false, false, 0),
                ("quoted\nmore".to_string(), true, false, 0),
                ("שלום עולם".to_string(), false, true, 0),
                ("bye https://x.example".to_string(), false, false, 1),
            ]
        );
    }

    #[test]
    fn sniffs_formats() {
        assert_eq!(sniff(b"\x89PNG\r\n"), Some(ImageFormat::Png));
        assert_eq!(sniff(b"\xFF\xD8\xFF\xE0"), Some(ImageFormat::Jpeg));
        assert_eq!(sniff(b"RIFF1234WEBPVP8"), Some(ImageFormat::Webp));
        assert_eq!(sniff(b"<html>"), None);
    }
}
