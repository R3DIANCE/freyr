//! Text field with selection, clipboard, IME (via `EntityInputHandler`) and an
//! optional multi-line mode with soft wrapping. Based on GPUI's input example.

use std::ops::Range;

use gpui::{
    actions, div, fill, point, prelude::*, px, relative, rgb, size, App, AvailableSpace, Bounds,
    ClipboardItem, ContentMask, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Style,
    TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::theme;

actions!(
    text_input,
    [
        Backspace, Delete, Left, Right, Up, Down, WordLeft, WordRight, SelectLeft, SelectRight,
        SelectUp, SelectDown, SelectWordLeft, SelectWordRight, SelectAll, Home, End, SelectHome,
        SelectEnd, Paste, Cut, Copy, Newline, DeleteWordLeft, DeleteWordRight, DeleteToLineStart,
        Undo, Redo,
    ]
);

/// Hard cap so a giant paste cannot freeze layout.
const MAX_LEN: usize = 1_000_000;
/// Undo steps kept per field.
const MAX_UNDO: usize = 500;

/// The text and selection before an edit, for undo and redo.
struct Snapshot {
    content: String,
    selection: Range<usize>,
}

pub enum InputEvent {
    Changed,
    Submit,
}

pub struct TextInput {
    focus_handle: FocusHandle,
    content: String,
    placeholder: SharedString,
    multiline: bool,
    /// Password field: shows a bullet per character and refuses copy/cut.
    masked: bool,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    layout: Option<Layout>,
    is_selecting: bool,
    scroll_x: Pixels,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// The last edit was typing, so the next keystroke joins its undo step.
    typing: bool,
}

impl EventEmitter<InputEvent> for TextInput {}

impl TextInput {
    pub fn new(placeholder: impl Into<SharedString>, multiline: bool, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: String::new(),
            placeholder: placeholder.into(),
            multiline,
            masked: false,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            layout: None,
            is_selecting: false,
            scroll_x: px(0.),
            undo: Vec::new(),
            redo: Vec::new(),
            typing: false,
        }
    }

    /// A single-line password field.
    pub fn masked(mut self) -> Self {
        self.masked = true;
        self.multiline = false;
        self
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let mut text: String = text.into();
        if !self.multiline {
            text = text.replace(['\r', '\n'], " ");
        }
        truncate(&mut text, MAX_LEN);
        self.content = text;
        // Text set by the app (a reply's quote, a cleared form) isn't undoable.
        self.undo.clear();
        self.redo.clear();
        self.typing = false;
        self.selected_range = self.content.len()..self.content.len();
        self.marked_range = None;
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    /// Puts the caret at the start (for replies, which start above the quote).
    pub fn move_to_start(&mut self, cx: &mut Context<Self>) {
        self.selected_range = 0..0;
        cx.notify();
    }

    // ------------------------------------------------------------ actions

    fn left(&mut self, _: &Left, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), w, cx);
        } else {
            self.move_to(self.selected_range.start, w, cx)
        }
    }

    fn right(&mut self, _: &Right, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), w, cx);
        } else {
            self.move_to(self.selected_range.end, w, cx)
        }
    }

    fn up(&mut self, _: &Up, w: &mut Window, cx: &mut Context<Self>) {
        if !self.multiline {
            cx.propagate();
            return;
        }
        let target = self.vertical_target(-1.);
        self.move_to(target, w, cx);
    }

    fn down(&mut self, _: &Down, w: &mut Window, cx: &mut Context<Self>) {
        if !self.multiline {
            cx.propagate();
            return;
        }
        let target = self.vertical_target(1.);
        self.move_to(target, w, cx);
    }

    fn select_up(&mut self, _: &SelectUp, w: &mut Window, cx: &mut Context<Self>) {
        let target = if self.multiline { self.vertical_target(-1.) } else { 0 };
        self.select_to(target, w, cx);
    }

    fn select_down(&mut self, _: &SelectDown, w: &mut Window, cx: &mut Context<Self>) {
        let target = if self.multiline { self.vertical_target(1.) } else { self.content.len() };
        self.select_to(target, w, cx);
    }

    fn word_left(&mut self, _: &WordLeft, w: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.previous_word(self.cursor_offset()), w, cx);
    }

    fn word_right(&mut self, _: &WordRight, w: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.next_word(self.cursor_offset()), w, cx);
    }

    fn select_word_left(&mut self, _: &SelectWordLeft, w: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_word(self.cursor_offset()), w, cx);
    }

    fn select_word_right(&mut self, _: &SelectWordRight, w: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_word(self.cursor_offset()), w, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, w: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), w, cx);
    }

    fn select_right(&mut self, _: &SelectRight, w: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), w, cx);
    }

    fn select_all(&mut self, _: &SelectAll, w: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, w, cx);
        self.select_to(self.content.len(), w, cx)
    }

    fn home(&mut self, _: &Home, w: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_start(self.cursor_offset()), w, cx);
    }

    fn end(&mut self, _: &End, w: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_end(self.cursor_offset()), w, cx);
    }

    fn select_home(&mut self, _: &SelectHome, w: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_start(self.cursor_offset()), w, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, w: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_end(self.cursor_offset()), w, cx);
    }

    fn backspace(&mut self, _: &Backspace, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                return;
            }
            self.select_to(prev, w, cx)
        }
        self.replace_text_in_range(None, "", w, cx)
    }

    fn delete(&mut self, _: &Delete, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                return;
            }
            self.select_to(next, w, cx)
        }
        self.replace_text_in_range(None, "", w, cx)
    }

    /// Ctrl+Backspace (Option+Backspace on macOS): deletes back to the start
    /// of the previous word, or the selection if there is one.
    fn delete_word_left(&mut self, _: &DeleteWordLeft, w: &mut Window, cx: &mut Context<Self>) {
        let target = self.previous_word(self.cursor_offset());
        self.delete_to(target, w, cx);
    }

    /// Ctrl+Delete (Option+Delete on macOS): deletes to the end of the next word.
    fn delete_word_right(&mut self, _: &DeleteWordRight, w: &mut Window, cx: &mut Context<Self>) {
        let target = self.next_word(self.cursor_offset());
        self.delete_to(target, w, cx);
    }

    /// Cmd+Backspace on macOS: deletes back to the start of the line.
    fn delete_to_line_start(&mut self, _: &DeleteToLineStart, w: &mut Window, cx: &mut Context<Self>) {
        let target = self.line_start(self.cursor_offset());
        self.delete_to(target, w, cx);
    }

    /// Deletes the selection, or from the caret to `target` when nothing is selected.
    fn delete_to(&mut self, target: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            if target == self.cursor_offset() {
                return;
            }
            self.select_to(target, w, cx);
        }
        self.replace_text_in_range(None, "", w, cx)
    }

    fn undo(&mut self, _: &Undo, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(prev) = self.undo.pop() {
            let current = self.snapshot();
            self.redo.push(current);
            self.restore(prev, w, cx);
        }
    }

    fn redo(&mut self, _: &Redo, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.redo.pop() {
            let current = self.snapshot();
            self.undo.push(current);
            self.restore(next, w, cx);
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { content: self.content.clone(), selection: self.selected_range.clone() }
    }

    fn restore(&mut self, s: Snapshot, w: &mut Window, cx: &mut Context<Self>) {
        self.content = s.content;
        let len = self.content.len();
        self.selected_range = s.selection.start.min(len)..s.selection.end.min(len);
        self.selection_reversed = false;
        self.marked_range = None;
        self.typing = false;
        w.notify_text_input_changed(&self.focus_handle);
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    /// Saves an undo step before an edit. Consecutive typed characters share
    /// one step (a word at a time, as in most editors); anything else starts one.
    fn record_edit(&mut self, range: &Range<usize>, new_text: &str) {
        if range.is_empty() && new_text.is_empty() {
            return;
        }
        let typed = range.is_empty() && new_text.chars().count() == 1 && !new_text.chars().any(char::is_whitespace);
        if !(typed && self.typing) {
            self.undo.push(self.snapshot());
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
        }
        self.typing = typed;
        self.redo.clear();
    }

    fn newline(&mut self, _: &Newline, w: &mut Window, cx: &mut Context<Self>) {
        if self.multiline {
            self.replace_text_in_range(None, "\n", w, cx);
        } else {
            cx.emit(InputEvent::Submit);
        }
    }

    fn paste(&mut self, _: &Paste, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = text.replace("\r\n", "\n");
            let text = if self.multiline { text } else { text.replace('\n', " ") };
            self.replace_text_in_range(None, &text, w, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.masked {
            return;
        }
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, w: &mut Window, cx: &mut Context<Self>) {
        if self.masked {
            return;
        }
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", w, cx)
        }
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        self.is_selecting = true;
        w.focus(&self.focus_handle, cx);
        let ix = self.index_for_mouse_position(event.position);
        if event.modifiers.shift {
            self.select_to(ix, w, cx);
        } else if event.click_count == 2 {
            let (start, end) = self.word_range(ix);
            self.move_to(start, w, cx);
            self.select_to(end, w, cx);
        } else {
            self.move_to(ix, w, cx)
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), w, cx);
        }
    }

    // ------------------------------------------------------------ helpers

    fn move_to(&mut self, offset: usize, w: &Window, cx: &mut Context<Self>) {
        // Moving the caret ends the current typing step.
        self.typing = false;
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        w.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn select_to(&mut self, offset: usize, w: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        w.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        match &self.layout {
            Some(layout) if !self.content.is_empty() => layout.index_for_point(position),
            _ => 0,
        }
    }

    fn vertical_target(&self, direction: f32) -> usize {
        let Some(layout) = &self.layout else { return self.cursor_offset() };
        let pos = layout.position_for_index(self.cursor_offset());
        let target = point(pos.x, pos.y + layout.line_height * (direction + 0.5));
        if target.y < layout.bounds.top() {
            return 0;
        }
        layout.index_for_point(target)
    }

    fn line_start(&self, offset: usize) -> usize {
        if !self.multiline {
            return 0;
        }
        self.content[..offset].rfind('\n').map(|i| i + 1).unwrap_or(0)
    }

    fn line_end(&self, offset: usize) -> usize {
        if !self.multiline {
            return self.content.len();
        }
        self.content[offset..]
            .find('\n')
            .map(|i| offset + i)
            .unwrap_or(self.content.len())
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    fn previous_word(&self, offset: usize) -> usize {
        self.content
            .split_word_bound_indices()
            .rev()
            .find(|(idx, w)| *idx < offset && w.chars().any(|c| c.is_alphanumeric()))
            .map(|(idx, _)| idx)
            .unwrap_or(0)
    }

    fn next_word(&self, offset: usize) -> usize {
        self.content
            .split_word_bound_indices()
            .find(|(idx, w)| idx + w.len() > offset && w.chars().any(|c| c.is_alphanumeric()))
            .map(|(idx, w)| idx + w.len())
            .unwrap_or(self.content.len())
    }

    fn word_range(&self, offset: usize) -> (usize, usize) {
        self.content
            .split_word_bound_indices()
            .find(|(idx, w)| offset >= *idx && offset < idx + w.len())
            .map(|(idx, w)| (idx, idx + w.len()))
            .unwrap_or((offset, offset))
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8 = 0;
        let mut utf16 = 0;
        for ch in self.content.chars() {
            if utf16 >= offset {
                break;
            }
            utf16 += ch.len_utf16();
            utf8 += ch.len_utf8();
        }
        utf8
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16 = 0;
        let mut utf8 = 0;
        for ch in self.content.chars() {
            if utf8 >= offset {
                break;
            }
            utf8 += ch.len_utf8();
            utf16 += ch.len_utf16();
        }
        utf16
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
    }

    fn splice(&mut self, range: Range<usize>, new_text: &str) -> Option<usize> {
        let range = range.start.min(self.content.len())..range.end.min(self.content.len());
        let mut new_text = if self.multiline {
            new_text.to_string()
        } else {
            new_text.replace(['\r', '\n'], " ")
        };
        let room = MAX_LEN.saturating_sub(self.content.len() - range.len());
        truncate(&mut new_text, room);
        self.content.replace_range(range.clone(), &new_text);
        Some(range.start + new_text.len()).filter(|_| true)
    }
}

fn truncate(s: &mut String, max: usize) {
    if s.len() > max {
        let mut end = max;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        if self.masked {
            // Never hand a password to the IME or accessibility layer.
            return self.content.get(range).map(|s| "•".repeat(s.chars().count()));
        }
        self.content.get(range).map(str::to_owned)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(&mut self, range_utf16: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        w.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|r| self.range_to_utf16(r))
    }

    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        w.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        // Committing an IME composition belongs to the step that started it.
        if self.marked_range.is_none() {
            self.record_edit(&range, new_text);
        }
        let end = self.splice(range, new_text).unwrap_or(0);
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.marked_range.take();
        w.notify_text_input_changed(&self.focus_handle);
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let start = range.start.min(self.content.len());
        if self.marked_range.is_none() {
            self.record_edit(&range, new_text);
            self.typing = false;
        }
        let end = self.splice(range, new_text).unwrap_or(start);
        self.marked_range = (end > start).then_some(start..end);
        let start16 = self.offset_to_utf16(start);
        let len16 = self.content[start..end].encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|sel| {
                self.range_from_utf16(&(start16 + sel.start.min(len16)..start16 + sel.end.min(len16)))
            })
            .unwrap_or(end..end);
        self.selection_reversed = false;
        w.notify_text_input_changed(&self.focus_handle);
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let range = self.range_from_utf16(&range_utf16);
        let start = layout.position_for_index(range.start);
        let end = layout.position_for_index(range.end);
        let end_x = if (end.y - start.y).abs() < px(1.) { end.x } else { start.x + px(1.) };
        Some(Bounds::from_corners(start, point(end_x, start.y + layout.line_height)))
    }

    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        Some(self.offset_to_utf16(layout.index_for_point(p)))
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(("text-input", cx.entity_id().as_u64() as usize))
            .key_context("TextInput")
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .w_full()
            .min_w(px(0.))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::delete_to_line_start))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(TextElement { input: cx.entity() })
    }
}

// ---------------------------------------------------------------- layout

/// Shaped text of the last frame, used for hit testing and caret placement.
struct Layout {
    /// (byte offset of the line start, y offset from the top, shaped line)
    lines: Vec<(usize, Pixels, WrappedLine)>,
    line_height: Pixels,
    /// Where the text was painted (already shifted by horizontal scroll).
    origin: Point<Pixels>,
    bounds: Bounds<Pixels>,
    /// For masked fields: the real text, to map its byte offsets to the bullets.
    masked: Option<String>,
}

const BULLET: char = '•';

impl Layout {
    fn position_for_index(&self, index: usize) -> Point<Pixels> {
        let index = match &self.masked {
            Some(text) => text[..index.min(text.len())].chars().count() * BULLET.len_utf8(),
            None => index,
        };
        for (start, y, line) in self.lines.iter().rev() {
            if index >= *start {
                let local = (index - start).min(line.len());
                let p = line
                    .position_for_index(local, self.line_height)
                    .unwrap_or(point(px(0.), px(0.)));
                return point(self.origin.x + p.x, self.origin.y + *y + p.y);
            }
        }
        self.origin
    }

    fn index_for_point(&self, p: Point<Pixels>) -> usize {
        let local_y = p.y - self.origin.y;
        let mut chosen = None;
        for (ix, (_, y, line)) in self.lines.iter().enumerate() {
            let h = line.size(self.line_height).height;
            if local_y < *y + h || ix + 1 == self.lines.len() {
                chosen = Some(ix);
                break;
            }
        }
        let Some(ix) = chosen else { return 0 };
        let (start, y, line) = &self.lines[ix];
        let rel = point(p.x - self.origin.x, (local_y - *y).max(px(0.)));
        let rel = point(rel.x, rel.y.min(line.size(self.line_height).height - px(1.)).max(px(0.)));
        let i = match line.closest_index_for_position(rel, self.line_height) {
            Ok(i) | Err(i) => i,
        };
        let ix = start + i.min(line.len());
        match &self.masked {
            Some(text) => text
                .char_indices()
                .nth(ix / BULLET.len_utf8())
                .map(|(b, _)| b)
                .unwrap_or(text.len()),
            None => ix,
        }
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

struct Prepaint {
    layout: Option<Layout>,
    cursor: Option<Bounds<Pixels>>,
    selections: Vec<Bounds<Pixels>>,
}

fn display_runs(input: &TextInput, window: &Window) -> (SharedString, Vec<TextRun>, Pixels) {
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let (text, color): (SharedString, _) = if input.content.is_empty() {
        (input.placeholder.clone(), rgb(theme::dim()).into())
    } else if input.masked {
        (BULLET.to_string().repeat(input.content.chars().count()).into(), style.color)
    } else {
        (input.content.clone().into(), style.color)
    };
    let run = TextRun {
        len: text.len(),
        font: style.font(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let runs = match input.marked_range.as_ref().filter(|_| !input.content.is_empty() && !input.masked) {
        Some(m) => vec![
            TextRun { len: m.start, ..run.clone() },
            TextRun {
                len: m.end - m.start,
                underline: Some(UnderlineStyle {
                    color: Some(run.color),
                    thickness: px(1.0),
                    wavy: false,
                }),
                ..run.clone()
            },
            TextRun { len: text.len() - m.end, ..run },
        ]
        .into_iter()
        .filter(|r| r.len > 0)
        .collect(),
        None => vec![run],
    };
    (text, runs, font_size)
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let input = self.input.read(cx);
        let line_height = window.line_height();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        if !input.multiline {
            style.size.height = line_height.into();
            return (window.request_layout(style, [], cx), ());
        }
        let (text, runs, font_size) = display_runs(input, window);
        let id = window.request_measured_layout(style, move |known, available, window, _cx| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(w) => Some(w),
                _ => None,
            });
            let height: Pixels = window
                .text_system()
                .shape_text(text.clone(), font_size, &runs, width, None)
                .map(|lines| lines.iter().map(|l| l.size(line_height).height).sum())
                .unwrap_or(line_height);
            size(width.unwrap_or(px(0.)), height.max(line_height))
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepaint {
        let input = self.input.read(cx);
        let line_height = window.line_height();
        let (text, runs, font_size) = display_runs(input, window);
        let wrap = input.multiline.then_some(bounds.size.width);
        let shaped = window
            .text_system()
            .shape_text(text.clone(), font_size, &runs, wrap, None)
            .unwrap_or_default();

        let mut lines = Vec::with_capacity(shaped.len());
        let mut start = 0;
        let mut y = px(0.);
        for line in shaped {
            let h = line.size(line_height).height;
            let len = line.len();
            lines.push((start, y, line));
            start += len + 1;
            y += h;
        }

        let mut layout = Layout {
            lines,
            line_height,
            origin: bounds.origin,
            bounds,
            masked: (input.masked && !input.content.is_empty()).then(|| input.content.clone()),
        };

        let (sel, cursor_ix) = if input.content.is_empty() {
            (0..0, 0)
        } else {
            (input.selected_range.clone(), input.cursor_offset())
        };

        // Keep the caret visible in single-line fields by scrolling horizontally.
        let mut scroll_x = input.scroll_x;
        if !input.multiline {
            let caret_x = layout.position_for_index(cursor_ix).x - bounds.left();
            let width = bounds.size.width - px(2.);
            if caret_x - scroll_x > width {
                scroll_x = caret_x - width;
            } else if caret_x < scroll_x {
                scroll_x = caret_x;
            }
            if input.content.is_empty() {
                scroll_x = px(0.);
            }
            layout.origin.x -= scroll_x;
        }

        let caret = layout.position_for_index(cursor_ix);
        let cursor = sel
            .is_empty()
            .then(|| Bounds::new(caret, size(px(1.5), line_height)));

        let mut selections = Vec::new();
        if !sel.is_empty() {
            let a = layout.position_for_index(sel.start);
            let b = layout.position_for_index(sel.end);
            let left = layout.origin.x;
            let right = bounds.right();
            if (b.y - a.y).abs() < px(1.) {
                selections.push(Bounds::from_corners(a, point(b.x, a.y + line_height)));
            } else {
                selections.push(Bounds::from_corners(a, point(right, a.y + line_height)));
                if b.y - a.y > line_height + px(1.) {
                    selections.push(Bounds::from_corners(
                        point(left, a.y + line_height),
                        point(right, b.y),
                    ));
                }
                selections.push(Bounds::from_corners(point(left, b.y), point(b.x, b.y + line_height)));
            }
        }

        if scroll_x != input.scroll_x {
            self.input.update(cx, |input, _| input.scroll_x = scroll_x);
        }

        Prepaint {
            layout: Some(layout),
            cursor,
            selections,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut Prepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        let focused = focus_handle.is_focused(window);
        window.handle_input(&focus_handle, ElementInputHandler::new(bounds, self.input.clone()), cx);
        let Some(layout) = prepaint.layout.take() else { return };

        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if focused {
                for sel in prepaint.selections.drain(..) {
                    window.paint_quad(fill(sel, rgb(theme::selection())));
                }
            }
            for (_, y, line) in &layout.lines {
                let origin = point(layout.origin.x, layout.origin.y + *y);
                let _ = line.paint(origin, layout.line_height, TextAlign::Left, None, window, cx);
            }
            if focused {
                if let Some(cursor) = prepaint.cursor.take() {
                    window.paint_quad(fill(cursor, rgb(theme::accent())));
                }
            }
        });

        self.input.update(cx, |input, _| input.layout = Some(layout));
    }
}

