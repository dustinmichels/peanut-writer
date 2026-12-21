//! A text field (find bar, command palette, dialogs), after gpui's `examples/input.rs`: one
//! line that scrolls sideways, or several wrapped to its width ([`TextField::multiline`]).

use std::ops::Range;

use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PaintQuad, Pixels, Point, SharedString, Style, TextRun, UTF16Selection,
    UnderlineStyle, Window, WrappedLine, actions, div, fill, point, prelude::*, px, relative, size,
};
use theme::theme;
use unicode_segmentation::UnicodeSegmentation;

actions!(
    text_field,
    [
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        DeleteToStart,
        DeleteToEnd,
        Left,
        Right,
        WordLeft,
        WordRight,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectAll,
        Home,
        End,
        SelectHome,
        SelectEnd,
        Paste,
        Cut,
        Copy,
        Undo,
        Redo,
        Submit,
        ShiftSubmit,
        Cancel,
        Up,
        Down,
        SelectUp,
        SelectDown
    ]
);

pub fn init(cx: &mut App) {
    let c = Some("TextField");
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, c),
        KeyBinding::new("ctrl-h", Backspace, c),
        KeyBinding::new("delete", Delete, c),
        KeyBinding::new("ctrl-d", Delete, c),
        KeyBinding::new("alt-backspace", DeleteWordLeft, c),
        KeyBinding::new("alt-delete", DeleteWordRight, c),
        KeyBinding::new("cmd-backspace", DeleteToStart, c),
        KeyBinding::new("cmd-delete", DeleteToEnd, c),
        KeyBinding::new("ctrl-k", DeleteToEnd, c),
        KeyBinding::new("left", Left, c),
        KeyBinding::new("right", Right, c),
        KeyBinding::new("alt-left", WordLeft, c),
        KeyBinding::new("alt-right", WordRight, c),
        KeyBinding::new("shift-left", SelectLeft, c),
        KeyBinding::new("shift-right", SelectRight, c),
        KeyBinding::new("alt-shift-left", SelectWordLeft, c),
        KeyBinding::new("alt-shift-right", SelectWordRight, c),
        KeyBinding::new("cmd-a", SelectAll, c),
        KeyBinding::new("home", Home, c),
        KeyBinding::new("cmd-left", Home, c),
        KeyBinding::new("ctrl-a", Home, c),
        KeyBinding::new("end", End, c),
        KeyBinding::new("cmd-right", End, c),
        KeyBinding::new("ctrl-e", End, c),
        KeyBinding::new("shift-home", SelectHome, c),
        KeyBinding::new("cmd-shift-left", SelectHome, c),
        KeyBinding::new("shift-end", SelectEnd, c),
        KeyBinding::new("cmd-shift-right", SelectEnd, c),
        KeyBinding::new("cmd-v", Paste, c),
        KeyBinding::new("cmd-x", Cut, c),
        KeyBinding::new("cmd-c", Copy, c),
        KeyBinding::new("cmd-z", Undo, c),
        KeyBinding::new("cmd-shift-z", Redo, c),
        KeyBinding::new("enter", Submit, c),
        KeyBinding::new("shift-enter", ShiftSubmit, c),
        KeyBinding::new("escape", Cancel, c),
        KeyBinding::new("up", Up, c),
        KeyBinding::new("down", Down, c),
        KeyBinding::new("shift-up", SelectUp, c),
        KeyBinding::new("shift-down", SelectDown, c),
    ]);
}

pub enum TextFieldEvent {
    Changed,
    Submit { shift: bool },
    Cancel,
    Up,
    Down,
}

/// A click put the cursor in one of the field's tags ([`TextField::tags`]).
pub struct TagClicked;

/// How many lines a multiline field shows at least.
const MIN_ROWS: f32 = 3.;

pub struct TextField {
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    /// `Some(enter_newline)`: several lines; ⇧↩ starts a new one, and so does ↩ when set.
    multiline: Option<bool>,
    /// The painted lines: each hard line's byte offset, top and (wrapped) layout.
    last_lines: Vec<(usize, Pixels, WrappedLine)>,
    last_bounds: Option<Bounds<Pixels>>,
    line_height: Pixels,
    /// How far a long single line is scrolled left, to keep the cursor in view.
    scroll_x: Pixels,
    is_selecting: bool,
    undo: Vec<(SharedString, Range<usize>)>,
    redo: Vec<(SharedString, Range<usize>)>,
    /// The last edit was typing, which the next one joins in one undo step.
    typing: bool,
    /// Where the text shows tags one can click (citations in a caption).
    tags: Option<Tags>,
}

/// Finds a field's tags in its text.
type Tags = fn(&str) -> Vec<Range<usize>>;

impl EventEmitter<TextFieldEvent> for TextField {}
impl EventEmitter<TagClicked> for TextField {}

impl TextField {
    pub fn new(placeholder: &str, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle().tab_stop(true),
            content: "".into(),
            placeholder: placeholder.to_string().into(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            multiline: None,
            last_lines: Vec::new(),
            last_bounds: None,
            line_height: px(0.),
            scroll_x: px(0.),
            is_selecting: false,
            undo: Vec::new(),
            redo: Vec::new(),
            typing: false,
            tags: None,
        }
    }

    /// Shows the ranges `tags` finds in the text as tags; clicking one sends `TagClicked`.
    pub fn tags(mut self, tags: Tags) -> Self {
        self.tags = Some(tags);
        self
    }

    /// Several lines, wrapped to the field's width: ⇧↩ starts a new line, and so does ↩ when
    /// `enter_newline` (else ↩ submits; ⌘↩ is left to the dialog).
    pub fn multiline(mut self, enter_newline: bool) -> Self {
        self.multiline = Some(enter_newline);
        self
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    /// Replaces the text (and its undo history), the cursor at the end.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.content = text.to_string().into();
        self.selected_range = text.len()..text.len();
        self.undo.clear();
        self.redo.clear();
        self.typing = false;
        cx.notify();
    }

    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        let to = if self.selected_range.is_empty() {
            self.previous_boundary(self.cursor_offset())
        } else {
            self.selected_range.start
        };
        self.move_to(to, cx);
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        let to = if self.selected_range.is_empty() {
            self.next_boundary(self.selected_range.end)
        } else {
            self.selected_range.end
        };
        self.move_to(to, cx);
    }

    fn word_left(&mut self, _: &WordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.previous_word(self.cursor_offset()), cx);
    }

    fn word_right(&mut self, _: &WordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.next_word(self.cursor_offset()), cx);
    }

    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), cx);
    }

    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), cx);
    }

    fn select_word_left(&mut self, _: &SelectWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_word(self.cursor_offset()), cx);
    }

    fn select_word_right(&mut self, _: &SelectWordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_word(self.cursor_offset()), cx);
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, cx);
        self.select_to(self.content.len(), cx)
    }

    fn home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_start(self.cursor_offset()), cx);
    }

    fn end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_end(self.cursor_offset()), cx);
    }

    fn select_home(&mut self, _: &SelectHome, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_start(self.cursor_offset()), cx);
    }

    fn select_end(&mut self, _: &SelectEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_end(self.cursor_offset()), cx);
    }

    fn up(&mut self, _: &Up, _: &mut Window, cx: &mut Context<Self>) {
        match self.vertical(-1) {
            Some(to) => self.move_to(to, cx),
            None => cx.emit(TextFieldEvent::Up),
        }
    }

    fn down(&mut self, _: &Down, _: &mut Window, cx: &mut Context<Self>) {
        match self.vertical(1) {
            Some(to) => self.move_to(to, cx),
            None => cx.emit(TextFieldEvent::Down),
        }
    }

    fn select_up(&mut self, _: &SelectUp, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.vertical(-1).unwrap_or(0), cx);
    }

    fn select_down(&mut self, _: &SelectDown, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.vertical(1).unwrap_or(self.content.len()), cx);
    }

    /// Where the cursor goes a line up (`-1`) or down; `None` in a single-line field.
    fn vertical(&self, dir: i32) -> Option<usize> {
        self.multiline?;
        let at = self.position_for(self.cursor_offset());
        let y = at.y + self.line_height * (dir as f32 + 0.5);
        Some(if y < px(0.) {
            0
        } else {
            self.index_for_point(point(at.x, y))
        })
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.previous_boundary(self.cursor_offset()), cx)
        }
        self.edit("", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.next_boundary(self.cursor_offset()), cx)
        }
        self.edit("", window, cx)
    }

    fn delete_word_left(
        &mut self,
        _: &DeleteWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_range.is_empty() {
            self.select_to(self.previous_word(self.cursor_offset()), cx)
        }
        self.edit("", window, cx)
    }

    fn delete_word_right(
        &mut self,
        _: &DeleteWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_range.is_empty() {
            self.select_to(self.next_word(self.cursor_offset()), cx)
        }
        self.edit("", window, cx)
    }

    fn delete_to_start(&mut self, _: &DeleteToStart, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.line_start(self.cursor_offset()), cx)
        }
        self.edit("", window, cx)
    }

    fn delete_to_end(&mut self, _: &DeleteToEnd, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.line_end(self.cursor_offset()), cx)
        }
        self.edit("", window, cx)
    }

    fn submit(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        if self.multiline == Some(true) {
            self.edit("\n", window, cx)
        } else {
            cx.emit(TextFieldEvent::Submit { shift: false });
        }
    }

    fn shift_submit(&mut self, _: &ShiftSubmit, window: &mut Window, cx: &mut Context<Self>) {
        if self.multiline.is_some() {
            self.edit("\n", window, cx)
        } else {
            cx.emit(TextFieldEvent::Submit { shift: true });
        }
    }

    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((text, sel)) = self.undo.pop() {
            self.redo
                .push((self.content.clone(), self.selected_range.clone()));
            self.restore(text, sel, cx);
        }
    }

    fn redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((text, sel)) = self.redo.pop() {
            self.undo
                .push((self.content.clone(), self.selected_range.clone()));
            self.restore(text, sel, cx);
        }
    }

    fn restore(&mut self, text: SharedString, sel: Range<usize>, cx: &mut Context<Self>) {
        self.content = text;
        self.selected_range = sel;
        self.selection_reversed = false;
        self.marked_range = None;
        self.typing = false;
        cx.emit(TextFieldEvent::Changed);
        cx.notify();
    }

    /// Remembers the text for ⌘Z before an edit; typing in a row is one step.
    fn push_undo(&mut self, typing: bool) {
        if typing && self.typing {
            return;
        }
        self.typing = typing;
        self.undo
            .push((self.content.clone(), self.selected_range.clone()));
        self.redo.clear();
    }

    fn edit(&mut self, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        self.insert(text, cx)
    }

    /// Puts `text` in place of the selection, as its own undo step.
    pub fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() && text.is_empty() {
            return;
        }
        self.push_undo(false);
        let range = self
            .marked_range
            .take()
            .unwrap_or(self.selected_range.clone());
        self.splice(range, text, None, cx);
        self.marked_range = None;
    }

    /// Puts `new_text` in place of `range` (bytes), marked; then selects
    /// `new_selected_range_utf16` within it, else puts the cursor after it.
    fn splice(
        &mut self,
        range: Range<usize>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        cx: &mut Context<Self>,
    ) {
        self.content =
            (self.content[..range.start].to_owned() + new_text + &self.content[range.end..]).into();
        self.marked_range =
            (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        let start16 = self.offset_to_utf16(range.start);
        let len16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|s| {
                self.range_from_utf16(&(start16 + s.start.min(len16)..start16 + s.end.min(len16)))
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;
        cx.emit(TextFieldEvent::Changed);
        cx.notify();
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.is_selecting = true;
        let ix = self.index_for_mouse_position(event.position);
        if event.modifiers.shift {
            self.select_to(ix, cx);
        } else if event.click_count >= 3 {
            self.move_to(0, cx);
            self.select_to(self.content.len(), cx);
            self.is_selecting = false;
        } else if event.click_count == 2 {
            let word = self.word_at(ix);
            self.move_to(word.start, cx);
            self.select_to(word.end, cx);
            self.is_selecting = false;
        } else {
            self.move_to(ix, cx);
            if self
                .tags
                .is_some_and(|f| f(&self.content).iter().any(|r| r.start <= ix && ix < r.end))
            {
                self.is_selecting = false;
                cx.emit(TagClicked);
            }
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), cx);
        }
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = text.replace("\r\n", "\n");
            let text = if self.multiline.is_some() {
                text
            } else {
                text.replace('\n', " ")
            };
            self.edit(&text, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.edit("", window, cx)
        }
    }

    /// The selected byte range (empty: the cursor).
    pub fn selection(&self) -> Range<usize> {
        self.selected_range.clone()
    }

    /// Selects `range` (clamped to the text).
    pub fn set_selection(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let len = self.content.len();
        self.selected_range = range.start.min(len)..range.end.min(len);
        self.selection_reversed = false;
        cx.notify();
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.typing = false;
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        let Some(bounds) = self.last_bounds else {
            return 0;
        };
        if self.content.is_empty() || position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        self.index_for_point(position - bounds.origin + point(self.scroll_x, px(0.)))
    }

    /// The text index nearest `p`, relative to the text's top left.
    fn index_for_point(&self, p: Point<Pixels>) -> usize {
        let lh = self.line_height;
        let Some((start, y, line)) = self
            .last_lines
            .iter()
            .rev()
            .find(|(_, y, _)| *y <= p.y)
            .or(self.last_lines.first())
        else {
            return 0;
        };
        let bottom = *y + line.size(lh).height - px(1.);
        let local = point(p.x.max(px(0.)), (p.y - *y).clamp(px(0.), bottom - *y));
        start
            + line
                .closest_index_for_position(local, lh)
                .unwrap_or_else(|ix| ix)
                .min(line.len())
    }

    /// Where index `ix` is drawn, relative to the text's top left (before scrolling).
    fn position_for(&self, ix: usize) -> Point<Pixels> {
        position_in(&self.last_lines, ix, self.line_height)
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.typing = false;
        cx.notify()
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
        self.content[..offset].encode_utf16().count()
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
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

    /// The start of the word before `offset` (⌥←).
    fn previous_word(&self, offset: usize) -> usize {
        self.content
            .split_word_bound_indices()
            .rev()
            .find(|&(i, w)| i < offset && is_word(w))
            .map_or(0, |(i, _)| i)
    }

    /// The end of the word after `offset` (⌥→).
    fn next_word(&self, offset: usize) -> usize {
        self.content
            .split_word_bound_indices()
            .find(|&(i, w)| i + w.len() > offset && is_word(w))
            .map_or(self.content.len(), |(i, w)| i + w.len())
    }

    /// The word (or run of spaces or punctuation) at `offset`, for a double click.
    fn word_at(&self, offset: usize) -> Range<usize> {
        self.content
            .split_word_bound_indices()
            .find(|&(i, w)| offset < i + w.len())
            .or_else(|| self.content.split_word_bound_indices().next_back())
            .map_or(offset..offset, |(i, w)| i..i + w.len())
    }

    /// The start of `offset`'s line (the text's in a single-line field).
    fn line_start(&self, offset: usize) -> usize {
        self.content[..offset].rfind('\n').map_or(0, |i| i + 1)
    }

    fn line_end(&self, offset: usize) -> usize {
        self.content[offset..]
            .find('\n')
            .map_or(self.content.len(), |i| offset + i)
    }
}

fn is_word(s: &str) -> bool {
    s.chars().any(char::is_alphanumeric)
}

fn position_in(lines: &[(usize, Pixels, WrappedLine)], ix: usize, lh: Pixels) -> Point<Pixels> {
    lines
        .iter()
        .rev()
        .find(|(start, _, _)| *start <= ix)
        .and_then(|(start, y, line)| {
            line.position_for_index((ix - start).min(line.len()), lh)
                .map(|p| point(p.x, p.y + *y))
        })
        .unwrap_or_default()
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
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

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|r| self.range_to_utf16(r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_and_mark_text_in_range(range_utf16, new_text, None, window, cx);
        self.marked_range = None;
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        // Typing (and composing) joins the step before; a space ends a word's step.
        let typing = (range.is_empty() || self.marked_range.is_some())
            && !new_text.contains(char::is_whitespace);
        self.push_undo(typing);
        self.splice(range, new_text, new_selected_range_utf16, cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let origin = bounds.origin - point(self.scroll_x, px(0.));
        let (a, b) = (self.position_for(range.start), self.position_for(range.end));
        Some(Bounds::from_corners(
            origin + a,
            origin + point(b.x, b.y + self.line_height),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let bounds = self.last_bounds?;
        bounds.localize(&point)?;
        let ix = self.index_for_mouse_position(point);
        Some(self.offset_to_utf16(ix))
    }
}

struct TextElement {
    input: Entity<TextField>,
}

struct PrepaintState {
    lines: Vec<(usize, Pixels, WrappedLine)>,
    scroll_x: Pixels,
    cursor: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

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
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let lh = window.line_height();
        let input = self.input.read(cx);
        if input.multiline.is_none() {
            style.size.height = lh.into();
            return (window.request_layout(style, [], cx), ());
        }
        // As tall as the text wrapped to the field's width.
        let text = input.content.clone();
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let run = TextRun {
            len: text.len(),
            font: text_style.font(),
            color: text_style.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let id = window.request_measured_layout(style, move |known, available, window, _| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(w) => Some(w),
                _ => None,
            });
            let rows: usize = window
                .text_system()
                .shape_text(
                    text.clone(),
                    font_size,
                    std::slice::from_ref(&run),
                    width,
                    None,
                )
                .map_or(1, |lines| {
                    lines.iter().map(|l| l.wrap_boundaries.len() + 1).sum()
                });
            size(width.unwrap_or_default(), lh * (rows as f32).max(MIN_ROWS))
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
    ) -> PrepaintState {
        let input = self.input.read(cx);
        let style = window.text_style();
        let lh = window.line_height();
        let (text, color) = if input.content.is_empty() {
            (input.placeholder.clone(), theme().muted)
        } else {
            (input.content.clone(), style.color)
        };
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = match input.marked_range.as_ref() {
            Some(m) => [
                TextRun {
                    len: m.start,
                    ..run.clone()
                },
                TextRun {
                    len: m.end - m.start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: text.len() - m.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|r| r.len > 0)
            .collect(),
            None => match input.tags {
                Some(tags) if !input.content.is_empty() => {
                    let t = theme();
                    let (mut runs, mut at) = (Vec::new(), 0);
                    for r in tags(&text) {
                        if r.start > at {
                            runs.push(TextRun {
                                len: r.start - at,
                                ..run.clone()
                            });
                        }
                        runs.push(TextRun {
                            len: r.len(),
                            color: t.accent_ink,
                            background_color: Some(t.hover),
                            ..run.clone()
                        });
                        at = r.end;
                    }
                    if text.len() > at {
                        runs.push(TextRun {
                            len: text.len() - at,
                            ..run
                        });
                    }
                    runs
                }
                _ => vec![run],
            },
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let wrap = input.multiline.map(|_| bounds.size.width);
        let shaped = window
            .text_system()
            .shape_text(text, font_size, &runs, wrap, None)
            .unwrap_or_default();
        let mut lines = Vec::with_capacity(shaped.len());
        let (mut start, mut y) = (0, px(0.));
        for line in shaped {
            let (len, height) = (line.len(), line.size(lh).height);
            lines.push((start, y, line));
            start += len + 1;
            y += height;
        }
        let empty = input.content.is_empty();
        let at = |ix: usize| {
            if empty {
                Point::default()
            } else {
                position_in(&lines, ix, lh)
            }
        };
        let caret = at(input.cursor_offset());
        // A long single line scrolls to keep the cursor in view.
        let scroll_x = if input.multiline.is_some() {
            px(0.)
        } else {
            let width = bounds.size.width - px(2.);
            let line_width = lines.first().map_or(px(0.), |(_, _, l)| l.width());
            let mut s = input.scroll_x;
            if caret.x < s {
                s = caret.x;
            } else if caret.x > s + width {
                s = caret.x - width;
            }
            s.min((line_width - width).max(px(0.))).max(px(0.))
        };
        let origin = bounds.origin - point(scroll_x, px(0.));
        let sel = input.selected_range.clone();
        let (selection, cursor) = if sel.is_empty() {
            (
                Vec::new(),
                Some(fill(
                    Bounds::new(origin + caret, size(px(1.5), lh)),
                    theme().accent,
                )),
            )
        } else {
            let (a, b) = (at(sel.start), at(sel.end));
            let right = bounds.size.width.max(a.x);
            let rect = |x0: Pixels, y0: Pixels, x1: Pixels, y1: Pixels| {
                fill(
                    Bounds::from_corners(origin + point(x0, y0), origin + point(x1, y1)),
                    theme().selection,
                )
            };
            let quads = if a.y == b.y {
                vec![rect(a.x, a.y, b.x, a.y + lh)]
            } else {
                vec![
                    rect(a.x, a.y, right, a.y + lh),
                    rect(px(0.), a.y + lh, right, b.y),
                    rect(px(0.), b.y, b.x, b.y + lh),
                ]
            };
            (quads, None)
        };
        self.input.update(cx, |input, _| input.scroll_x = scroll_x);
        PrepaintState {
            lines,
            scroll_x,
            cursor,
            selection,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let lh = window.line_height();
        let origin = bounds.origin - point(prepaint.scroll_x, px(0.));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for selection in prepaint.selection.drain(..) {
                window.paint_quad(selection)
            }
            for (_, y, line) in &prepaint.lines {
                line.paint(
                    origin + point(px(0.), *y),
                    lh,
                    gpui::TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            }
            if focus_handle.is_focused(window)
                && let Some(cursor) = prepaint.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });
        let lines = std::mem::take(&mut prepaint.lines);
        self.input.update(cx, |input, _| {
            input.last_lines = lines;
            input.last_bounds = Some(bounds);
            input.line_height = lh;
        });
    }
}

impl Render for TextField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .w_full()
            .key_context("TextField")
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::delete_to_start))
            .on_action(cx.listener(Self::delete_to_end))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::shift_submit))
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(TextFieldEvent::Cancel)))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(TextElement { input: cx.entity() })
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(
        multiline: Option<bool>,
        cx: &mut gpui::TestAppContext,
    ) -> (Entity<TextField>, &mut gpui::VisualTestContext) {
        cx.update(init);
        let (f, cx) = cx.add_window_view(|_, cx| {
            let f = TextField::new("", cx);
            match multiline {
                Some(e) => f.multiline(e),
                None => f,
            }
        });
        f.update_in(cx, |f, window, cx| f.focus_handle.focus(window, cx));
        (f, cx)
    }

    fn state(f: &Entity<TextField>, cx: &mut gpui::VisualTestContext) -> (String, Range<usize>) {
        f.read_with(cx, |f, _| (f.content.to_string(), f.selected_range.clone()))
    }

    #[gpui::test]
    fn word_keys_and_undo(cx: &mut gpui::TestAppContext) {
        let (f, cx) = field(None, cx);
        cx.simulate_input("one two three");
        cx.simulate_keystrokes("alt-left");
        assert_eq!(state(&f, cx).1, 8..8);
        cx.simulate_keystrokes("alt-shift-left");
        assert_eq!(state(&f, cx).1, 4..8);
        cx.simulate_keystrokes("alt-right alt-backspace");
        assert_eq!(state(&f, cx).0, "one  three");
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(state(&f, cx).0, "one two three");
        cx.simulate_keystrokes("cmd-shift-z");
        assert_eq!(state(&f, cx).0, "one  three");
        cx.simulate_keystrokes("ctrl-a ctrl-k");
        assert_eq!(state(&f, cx).0, "");
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(state(&f, cx).0, "one  three");
    }

    #[gpui::test]
    fn enter_in_multiline_fields(cx: &mut gpui::TestAppContext) {
        let (f, cx) = field(Some(true), cx);
        cx.simulate_input("a");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("b");
        cx.simulate_keystrokes("shift-enter");
        assert_eq!(state(&f, cx).0, "a\nb\n");
        cx.simulate_keystrokes("cmd-left backspace up");
        assert_eq!(state(&f, cx), ("a\nb".into(), 1..1));
    }

    #[gpui::test]
    fn enter_submits_in_footnote_style_fields(cx: &mut gpui::TestAppContext) {
        let (f, cx) = field(Some(false), cx);
        cx.simulate_input("x");
        cx.simulate_keystrokes("enter shift-enter");
        assert_eq!(state(&f, cx).0, "x\n");
    }
}
