//! The Markdown editor: Peanut Writer's writing pane. Marks are hidden except on the cursor's lines.

mod element;
mod history;
mod layout;
mod markdown;

use element::EditorElement;
use gpui::{
    App, ClipboardItem, Context, CursorStyle, EventEmitter, FocusHandle, Focusable,
    ImgResourceLoader, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Render, Resource, ScrollEvent, Subscription, Window, actions, div, prelude::*,
};
use history::{Change, EditKind, History};
use layout::{Picture, Shaped};
use markdown::{self as md, Kind};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use unicode_segmentation::UnicodeSegmentation;

actions!(
    editor,
    [
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        MoveWordLeft,
        MoveWordRight,
        SelectWordLeft,
        SelectWordRight,
        MoveLineStart,
        MoveLineEnd,
        SelectLineStart,
        SelectLineEnd,
        MoveDocStart,
        MoveDocEnd,
        SelectDocStart,
        SelectDocEnd,
        PageUp,
        PageDown,
        SelectPageUp,
        SelectPageDown,
        SelectAll,
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        DeleteBlock,
        DeleteLineEnd,
        SelectLine,
        DeleteLine,
        Newline,
        Indent,
        Outdent,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
        Bold,
        Italic,
        Strikethrough,
        InlineCode,
        Link,
        Heading1,
        Heading2,
        Heading3,
        Paragraph,
        ShowCharacterPalette,
    ]
);

#[derive(Clone, Debug, PartialEq)]
pub enum EditorEvent {
    Changed,
    SelectionChanged,
    Scrolled,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockStyle {
    Normal,
    Heading(u8),
    Quote,
    BulletList,
    NumberedList,
    CodeBlock,
}

/// Registers the editor's key bindings (context "Editor").
pub fn init(cx: &mut App) {
    let c = Some("Editor");
    cx.bind_keys([
        KeyBinding::new("left", MoveLeft, c),
        KeyBinding::new("right", MoveRight, c),
        KeyBinding::new("up", MoveUp, c),
        KeyBinding::new("down", MoveDown, c),
        KeyBinding::new("shift-left", SelectLeft, c),
        KeyBinding::new("shift-right", SelectRight, c),
        KeyBinding::new("shift-up", SelectUp, c),
        KeyBinding::new("shift-down", SelectDown, c),
        KeyBinding::new("alt-left", MoveWordLeft, c),
        KeyBinding::new("alt-right", MoveWordRight, c),
        KeyBinding::new("alt-shift-left", SelectWordLeft, c),
        KeyBinding::new("alt-shift-right", SelectWordRight, c),
        KeyBinding::new("cmd-left", MoveLineStart, c),
        KeyBinding::new("cmd-right", MoveLineEnd, c),
        KeyBinding::new("home", MoveLineStart, c),
        KeyBinding::new("end", MoveLineEnd, c),
        KeyBinding::new("ctrl-a", MoveLineStart, c),
        KeyBinding::new("ctrl-e", MoveLineEnd, c),
        KeyBinding::new("cmd-shift-left", SelectLineStart, c),
        KeyBinding::new("cmd-shift-right", SelectLineEnd, c),
        KeyBinding::new("shift-home", SelectLineStart, c),
        KeyBinding::new("shift-end", SelectLineEnd, c),
        KeyBinding::new("cmd-up", MoveDocStart, c),
        KeyBinding::new("cmd-down", MoveDocEnd, c),
        KeyBinding::new("cmd-shift-up", SelectDocStart, c),
        KeyBinding::new("cmd-shift-down", SelectDocEnd, c),
        KeyBinding::new("pageup", PageUp, c),
        KeyBinding::new("pagedown", PageDown, c),
        KeyBinding::new("shift-pageup", SelectPageUp, c),
        KeyBinding::new("shift-pagedown", SelectPageDown, c),
        KeyBinding::new("cmd-a", SelectAll, c),
        KeyBinding::new("backspace", Backspace, c),
        KeyBinding::new("shift-backspace", Backspace, c),
        KeyBinding::new("delete", Delete, c),
        KeyBinding::new("alt-backspace", DeleteWordLeft, c),
        KeyBinding::new("alt-delete", DeleteWordRight, c),
        KeyBinding::new("cmd-backspace", DeleteBlock, c),
        KeyBinding::new("cmd-l", SelectLine, c),
        KeyBinding::new("cmd-shift-k", DeleteLine, c),
        KeyBinding::new("cmd-delete", DeleteLineEnd, c),
        KeyBinding::new("ctrl-k", DeleteLineEnd, c),
        KeyBinding::new("enter", Newline, c),
        KeyBinding::new("shift-enter", Newline, c),
        KeyBinding::new("tab", Indent, c),
        KeyBinding::new("shift-tab", Outdent, c),
        KeyBinding::new("cmd-]", Indent, c),
        KeyBinding::new("cmd-[", Outdent, c),
        KeyBinding::new("cmd-c", Copy, c),
        KeyBinding::new("cmd-x", Cut, c),
        KeyBinding::new("cmd-v", Paste, c),
        KeyBinding::new("cmd-z", Undo, c),
        KeyBinding::new("cmd-shift-z", Redo, c),
        KeyBinding::new("cmd-b", Bold, c),
        KeyBinding::new("cmd-i", Italic, c),
        KeyBinding::new("cmd-shift-x", Strikethrough, c),
        KeyBinding::new("cmd-`", InlineCode, c),
        KeyBinding::new("cmd-k", Link, c),
        KeyBinding::new("alt-cmd-1", Heading1, c),
        KeyBinding::new("alt-cmd-2", Heading2, c),
        KeyBinding::new("alt-cmd-3", Heading3, c),
        KeyBinding::new("alt-cmd-0", Paragraph, c),
        KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, c),
    ]);
}

/// The content column: at most this wide, centered, with this much padding.
const MAX_WIDTH: f32 = 760.;
const SIDE_PAD: f32 = 48.;
const TOP_PAD: f32 = 36.;
/// Room below the last line, as a share of the viewport (so the end can scroll up).
const BOTTOM_PAD: f32 = 0.4;
/// Lines shaped per frame beyond the visible ones, to firm up off-screen heights.
const BACKGROUND_SHAPES: usize = 200;

struct Line {
    start: usize,
    end: usize,
    kind: Kind,
    /// Of the text and kind (and, in front matter, the whole front matter).
    hash: u64,
    /// UTF-16 offset of the start, for the platform's text input.
    u16: usize,
}

/// What the last frame laid out, and the scroll position.
#[derive(Default)]
struct View {
    bounds: gpui::Bounds<Pixels>,
    /// The text column's left edge (window coordinates) and width.
    text_x: f32,
    width: f32,
    /// Scrolled to `off` pixels into line `line` (negative in the top padding).
    line: usize,
    off: f32,
    heights: Vec<f32>,
    /// The layout key each height is for; a mismatch marks an estimate.
    keys: Vec<u64>,
    /// Where each line starts, from the top of the content; one more than the lines.
    tops: Vec<f32>,
    cache: HashMap<u64, Rc<Shaped>>,
    background: usize,
}

pub struct Editor {
    focus: FocusHandle,
    text: String,
    lines: Vec<Line>,
    meta: (String, String, String),
    anchor: usize,
    head: usize,
    marked: Option<Range<usize>>,
    goal_x: Option<f32>,
    history: History,
    show_markdown: bool,
    base_dir: Option<PathBuf>,
    pictures: HashMap<String, Picture>,
    /// Focus on a section: where its heading line starts (mapped through edits), and its lines.
    focus_at: Option<usize>,
    section: Option<Range<usize>>,
    view: View,
    selecting: bool,
    /// Where the scrollbar thumb was grabbed, from its top.
    thumb_grab: Option<f32>,
    mouse: Point<Pixels>,
    autoscroll: bool,
    cursor_on: bool,
    blink_epoch: usize,
    focused: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<EditorEvent> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn hash<T: Hash>(t: T) -> u64 {
    let mut h = DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

fn is_word(s: &str) -> bool {
    s.chars().any(|c| c.is_alphanumeric() || c == '_')
}

impl Editor {
    pub fn new(text: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let subs = vec![
            cx.on_focus(&focus, window, |e, _, cx| {
                e.focused = true;
                e.reset_blink(cx);
            }),
            cx.on_blur(&focus, window, |e, _, cx| {
                e.focused = false;
                e.blink_epoch += 1;
                e.selecting = false;
                cx.notify();
            }),
        ];
        let mut e = Editor {
            focus,
            text: String::new(),
            lines: Vec::new(),
            meta: Default::default(),
            anchor: 0,
            head: 0,
            marked: None,
            goal_x: None,
            history: History::default(),
            show_markdown: false,
            base_dir: None,
            pictures: HashMap::new(),
            focus_at: None,
            section: None,
            view: View::default(),
            selecting: false,
            thumb_grab: None,
            mouse: Point::default(),
            autoscroll: false,
            cursor_on: true,
            blink_epoch: 0,
            focused: false,
            _subscriptions: subs,
        };
        e.set_text(text, cx);
        e
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Replaces the document: undo history reset, cursor at the start, scrolled to the top.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text = text.replace("\r\n", "\n");
        self.focus_at = None;
        self.rebuild();
        self.history = History::default();
        // As the original: the cursor starts in the body, so the front matter shows as its card.
        let body = self
            .lines
            .iter()
            .find(|l| l.kind != Kind::Meta)
            .map_or(0, |l| l.start);
        self.anchor = body;
        self.head = body;
        self.marked = None;
        self.goal_x = None;
        self.view.line = 0;
        self.view.off = -TOP_PAD;
        self.view.keys = vec![0; self.lines.len()];
        self.view.heights = (0..self.lines.len()).map(|i| self.estimate(i)).collect();
        cx.notify();
    }

    pub fn set_base_dir(&mut self, dir: Option<PathBuf>) {
        if dir != self.base_dir {
            self.base_dir = dir;
            self.pictures.clear();
        }
    }

    /// The fractional 0-based source line at the top of the viewport.
    pub fn top_line(&self) -> f32 {
        let v = &self.view;
        let h = v.heights.get(v.line).copied().unwrap_or(0.);
        v.line as f32
            + if h > 0. {
                (v.off / h).clamp(0., 1.)
            } else {
                0.
            }
    }

    /// Scrolls line (fractional, 0-based) to the top, without emitting Scrolled.
    pub fn scroll_to_line(&mut self, line: f32, cx: &mut Context<Self>) {
        let l = (line.max(0.) as usize).min(self.lines.len() - 1);
        self.view.line = l;
        self.view.off = (line - l as f32).clamp(0., 1.) * self.view.heights[l];
        if self.view.off == 0. && l == 0 {
            self.view.off = -TOP_PAD;
        }
        cx.notify();
    }

    pub fn cursor_line(&self) -> usize {
        self.line_of(self.head)
    }

    /// Selects a byte range and scrolls it into view.
    pub fn select_range(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let a = self
            .text
            .floor_char_boundary(range.start.min(self.text.len()));
        let b = self
            .text
            .floor_char_boundary(range.end.min(self.text.len()));
        self.select(a, b, cx);
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some(step) = self.history.pop_undo() {
            let inverse: Vec<_> = step
                .changes
                .iter()
                .rev()
                .map(Change::inverse)
                .rev()
                .collect();
            let applied = self.splice(&inverse);
            let (a, h) = step.before;
            self.history.undone(step, applied);
            self.after_edit(a, h, cx);
        }
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        if let Some(step) = self.history.pop_redo() {
            let inverse: Vec<_> = step.changes.iter().map(Change::inverse).collect();
            let applied = self.splice(&inverse);
            let (a, h) = step.after;
            self.history.redone(step, applied);
            self.after_edit(a, h, cx);
        }
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Bold, italic, strikethrough, code or highlight on the selection, or off if it has it.
    pub fn toggle_inline(&mut self, marker: &str, cx: &mut Context<Self>) {
        let flag = match marker {
            "**" | "__" => md::BOLD,
            "*" | "_" => md::ITALIC,
            "~~" => md::STRIKE,
            "`" => md::CODE,
            "==" => md::HIGHLIGHT,
            _ => 0,
        };
        let sel = self.sel();
        let (l0, l1) = (self.line_of(sel.start), self.line_of(sel.end));
        let m = marker.to_string();
        if l0 != l1 {
            // Each line's selected text, apart.
            let mut changes = Vec::new();
            for l in l0..=l1 {
                let line = &self.lines[l];
                let text = &self.text[line.start..line.end];
                let from = sel.start.max(line.start + md::prefix_len(text, line.kind));
                let to = sel.end.min(line.end);
                if from >= to {
                    continue;
                }
                let s = &self.text[from..to];
                let (a, b) = (
                    from + s.len() - s.trim_start().len(),
                    to - (s.len() - s.trim_end().len()),
                );
                if a < b {
                    changes.push((a..a, m.clone()));
                    changes.push((b..b, m.clone()));
                }
            }
            let (a, h) = (self.anchor, self.head);
            return self.edit(changes, Some((a, h)), EditKind::Other, cx);
        }
        let line = &self.lines[l0];
        let ls = line.start;
        let text = &self.text[ls..line.end];
        let rel = sel.start - ls..sel.end - ls;
        let (_, spans) = md::inline(text, md::prefix_len(text, line.kind)..text.len());
        if let Some(sp) = spans
            .iter()
            .filter(|s| s.flags & flag != 0 && s.outer.start <= rel.start && rel.end <= s.outer.end)
            .min_by_key(|s| s.outer.len())
        {
            let (o, c) = if sp.flags == md::BOLD | md::ITALIC {
                let n = if flag == md::ITALIC { 1 } else { 2 };
                (n, n)
            } else {
                (sp.open, sp.close)
            };
            let (a, b) = (ls + sp.outer.start, ls + sp.outer.end);
            return self.edit(
                vec![(a..a + o, String::new()), (b - c..b, String::new())],
                None,
                EditKind::Other,
                cx,
            );
        }
        if rel.is_empty()
            && text[..rel.start].ends_with(marker)
            && text[rel.start..].starts_with(marker)
        {
            let p = sel.start;
            return self.edit(
                vec![(p - m.len()..p + m.len(), String::new())],
                None,
                EditKind::Other,
                cx,
            );
        }
        let n = m.len();
        let (a, b) = (sel.start, sel.end);
        let sel_after = if self.head >= self.anchor {
            (a + n, b + n)
        } else {
            (b + n, a + n)
        };
        self.edit(
            vec![(a..a, m.clone()), (b..b, m)],
            Some(sel_after),
            EditKind::Other,
            cx,
        );
    }

    /// Makes the selection a link, `[text](url)`, with the part to fill in selected.
    pub fn insert_link(&mut self, cx: &mut Context<Self>) {
        let sel = self.sel();
        let s = sel.start;
        if sel.is_empty() {
            self.edit(
                vec![(sel, "[link](url)".into())],
                Some((s + 1, s + 5)),
                EditKind::Other,
                cx,
            );
        } else {
            let url = sel.end + 3;
            self.edit(
                vec![(s..s, "[".into()), (sel.end..sel.end, "](url)".into())],
                Some((url, url + 3)),
                EditKind::Other,
                cx,
            );
        }
    }

    /// Takes the inline marks off the selection, or off the cursor's line.
    pub fn clear_formatting(&mut self, cx: &mut Context<Self>) {
        let mut sel = self.sel();
        if sel.is_empty() {
            let l = &self.lines[self.line_of(sel.start)];
            sel = l.start..l.end;
        }
        let mut changes = Vec::new();
        for l in self.line_of(sel.start)..=self.line_of(sel.end) {
            let line = &self.lines[l];
            let text = &self.text[line.start..line.end];
            let (_, spans) = md::inline(text, md::prefix_len(text, line.kind)..text.len());
            for sp in spans {
                let (a, b) = (line.start + sp.outer.start, line.start + sp.outer.end);
                if a < sel.end && b > sel.start {
                    changes.push((a..a + sp.open, String::new()));
                    changes.push((b - sp.close..b, String::new()));
                }
            }
        }
        changes.sort_by_key(|c| c.0.start);
        self.edit(changes, None, EditKind::Other, cx);
    }

    /// Makes the selected lines a heading, quote, list, code block or plain text.
    pub fn set_block_style(&mut self, style: BlockStyle, cx: &mut Context<Self>) {
        let sel = self.sel();
        let l0 = self.line_of(sel.start);
        let mut l1 = self.line_of(sel.end);
        if l1 > l0 && sel.end == self.lines[l1].start {
            l1 -= 1;
        }
        let lines: Vec<usize> = (l0..=l1)
            .filter(|&l| {
                self.lines[l].kind != Kind::Meta && !(l1 > l0 && self.lines[l].kind == Kind::Blank)
            })
            .collect();
        let mut changes = Vec::new();
        if style == BlockStyle::CodeBlock {
            if matches!(self.lines[l0].kind, Kind::Code | Kind::Fence) {
                // Unwrap: drop the fences around the cursor.
                let open = (0..=l0).rev().find(|&l| {
                    self.lines[l].kind == Kind::Fence
                        && (l < l0
                            || self.lines.get(l + 1).is_some_and(|n| n.kind == Kind::Code)
                            || l0 == l)
                });
                let Some(open) = open else { return };
                let close =
                    (open + 1..self.lines.len()).find(|&l| self.lines[l].kind == Kind::Fence);
                for f in [Some(open), close].into_iter().flatten() {
                    let line = &self.lines[f];
                    let end = (line.end + 1).min(self.text.len());
                    changes.push((line.start..end, String::new()));
                }
            } else {
                let (a, b) = (self.lines[l0].start, self.lines[l1].end);
                changes.push((a..a, "```\n".into()));
                changes.push((b..b, "\n```".into()));
            }
            return self.edit(changes, None, EditKind::Other, cx);
        }
        let all = |k: Kind| lines.iter().all(|&l| self.lines[l].kind == k);
        let toggled_off = match style {
            BlockStyle::BulletList => all(Kind::Bullet),
            BlockStyle::NumberedList => all(Kind::Ordered),
            _ => false,
        };
        for (n, &l) in lines.iter().enumerate() {
            let line = &self.lines[l];
            let text = &self.text[line.start..line.end];
            let item =
                md::list_item(text).filter(|_| matches!(line.kind, Kind::Bullet | Kind::Ordered));
            let list =
                matches!(style, BlockStyle::BulletList | BlockStyle::NumberedList) && !toggled_off;
            let old = match line.kind {
                Kind::Bullet | Kind::Ordered if list => {
                    item.as_ref().map_or(0..0, |i| i.indent..i.content)
                }
                Kind::Heading(_) | Kind::Quote | Kind::Bullet | Kind::Ordered => {
                    0..md::prefix_len(text, line.kind)
                }
                _ => 0..0,
            };
            let new = match style {
                _ if toggled_off => String::new(),
                BlockStyle::Heading(h) => format!("{} ", "#".repeat(h.clamp(1, 6) as usize)),
                BlockStyle::Quote => "> ".into(),
                BlockStyle::BulletList => "- ".into(),
                BlockStyle::NumberedList => format!("{}. ", n + 1),
                BlockStyle::Normal | BlockStyle::CodeBlock => String::new(),
            };
            if text[old.clone()] != new {
                changes.push((line.start + old.start..line.start + old.end, new));
            }
        }
        self.edit(changes, None, EditKind::Other, cx);
    }

    /// The block style at the cursor.
    pub fn block_style(&self) -> BlockStyle {
        match self.lines[self.line_of(self.head)].kind {
            Kind::Heading(n) => BlockStyle::Heading(n),
            Kind::Quote => BlockStyle::Quote,
            Kind::Bullet => BlockStyle::BulletList,
            Kind::Ordered => BlockStyle::NumberedList,
            Kind::Code | Kind::Fence => BlockStyle::CodeBlock,
            _ => BlockStyle::Normal,
        }
    }

    pub fn indent(&mut self, cx: &mut Context<Self>) {
        self.shift_lines(true, cx);
    }

    pub fn outdent(&mut self, cx: &mut Context<Self>) {
        self.shift_lines(false, cx);
    }

    /// Replaces the selection with text.
    pub fn insert_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.replace("\r\n", "\n");
        let kind = if text.chars().count() == 1 {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        self.edit(vec![(self.sel(), text)], None, kind, cx);
    }

    /// Selects the whole lines the selection touches; again, the next line too.
    pub fn select_line(&mut self, cx: &mut Context<Self>) {
        let sel = self.sel();
        let a = self.lines[self.line_of(sel.start)].start;
        let b = (self.lines[self.line_of(sel.end)].end + 1).min(self.text.len());
        self.select(a, b, cx);
    }

    /// Deletes the lines the selection touches.
    pub fn delete_line(&mut self, cx: &mut Context<Self>) {
        let sel = self.sel();
        let l0 = self.line_of(sel.start);
        let mut l1 = self.line_of(sel.end);
        if l1 > l0 && sel.end == self.lines[l1].start {
            l1 -= 1;
        }
        let (mut a, mut b) = (self.lines[l0].start, self.lines[l1].end);
        let mut p = a;
        if b < self.text.len() {
            b += 1;
        } else if a > 0 {
            // The last line: take the break before it, and land on the line above.
            a -= 1;
            p = self.lines[l0 - 1].start;
        }
        self.edit(vec![(a..b, String::new())], Some((p, p)), EditKind::Other, cx);
    }

    /// Shows only the section of the top-level heading at or above `line` (0-based; the
    /// first heading if none is above), or (None) the whole document again.
    pub fn focus_section(&mut self, line: Option<usize>, cx: &mut Context<Self>) {
        let heading = line.and_then(|line| {
            let headings: Vec<(usize, u8)> = (0..self.lines.len())
                .filter_map(|i| match self.lines[i].kind {
                    Kind::Heading(n) => Some((i, n)),
                    _ => None,
                })
                .collect();
            let top = headings.iter().map(|h| h.1).min()?;
            let above = &headings[..headings.partition_point(|h| h.0 <= line)];
            above
                .iter()
                .rev()
                .find(|h| h.1 == top)
                .or(above.last())
                .or(headings.first())
                .map(|h| h.0)
        });
        if line.is_some() && heading.is_none() {
            return;
        }
        self.focus_at = heading.map(|h| self.lines[h].start);
        self.section = heading.map(|h| self.section_of(h));
        self.view.keys = vec![0; self.lines.len()];
        self.view.heights = (0..self.lines.len()).map(|i| self.estimate(i)).collect();
        match heading {
            Some(h) => {
                let p = self.lines[h].start;
                self.select(p, p, cx);
                self.autoscroll = false;
                self.view.line = h;
                self.view.off = -TOP_PAD;
                cx.emit(EditorEvent::Scrolled);
            }
            None => self.autoscroll = true,
        }
        cx.notify();
    }

    pub fn section_focused(&self) -> bool {
        self.section.is_some()
    }

    /// View → Markdown: all marks shown, in mono.
    pub fn set_show_markdown(&mut self, show: bool, cx: &mut Context<Self>) {
        if show != self.show_markdown {
            self.show_markdown = show;
            self.autoscroll = true;
            cx.notify();
        }
    }
}

// Text, lines and edits.
impl Editor {
    fn sel(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    fn line_of(&self, offset: usize) -> usize {
        self.lines
            .partition_point(|l| l.start <= offset)
            .saturating_sub(1)
    }

    fn line_text(&self, l: usize) -> &str {
        &self.text[self.lines[l].start..self.lines[l].end]
    }

    /// A heading's section: it and what follows, up to the next heading of its level or
    /// above (any heading, if the line is no longer one).
    fn section_of(&self, l: usize) -> Range<usize> {
        let level = match self.lines[l].kind {
            Kind::Heading(n) => n,
            _ => 6,
        };
        let end = (l + 1..self.lines.len())
            .find(|&i| matches!(self.lines[i].kind, Kind::Heading(n) if n <= level))
            .unwrap_or(self.lines.len());
        l..end
    }

    /// Out of sight: outside the focused section.
    fn hidden(&self, l: usize) -> bool {
        self.section.as_ref().is_some_and(|s| !s.contains(&l))
    }

    /// The focused section's source range, start of its first line to end of its last.
    fn section_bytes(&self) -> Option<Range<usize>> {
        let s = self.section.as_ref()?;
        Some(self.lines[s.start].start..self.lines[s.end - 1].end)
    }

    /// An offset kept inside the focused section.
    fn clamp(&self, p: usize) -> usize {
        self.section_bytes().map_or(p, |r| p.clamp(r.start, r.end))
    }

    fn rebuild(&mut self) {
        let strs: Vec<&str> = self.text.split('\n').collect();
        let kinds = md::kinds(&strs);
        let meta_len = kinds.iter().take_while(|&&k| k == Kind::Meta).count();
        let meta_hash = hash(&strs[..meta_len]);
        self.meta = md::meta_fields(&strs[..meta_len]);
        let (mut start, mut u16) = (0, 0);
        let lines = strs
            .iter()
            .zip(kinds)
            .enumerate()
            .map(|(i, (s, kind))| {
                let line = Line {
                    start,
                    end: start + s.len(),
                    kind,
                    // Front matter lines differ by place: the first draws the card for all.
                    hash: if kind == Kind::Meta {
                        hash((s, meta_hash, i))
                    } else {
                        hash((s, kind))
                    },
                    u16,
                };
                start += s.len() + 1;
                u16 += s.encode_utf16().count() + 1;
                line
            })
            .collect();
        self.lines = lines;
        self.section = self.focus_at.map(|at| self.section_of(self.line_of(at)));
    }

    fn estimate(&self, l: usize) -> f32 {
        if self.hidden(l) {
            return 0.;
        }
        let line = &self.lines[l];
        let width = if self.view.width > 0. {
            self.view.width
        } else {
            664.
        };
        layout::estimate(self.line_text(l), line.kind, self.show_markdown, width)
    }

    /// Applies sorted, non-overlapping replacements; returns them as Changes (for undo).
    fn splice(&mut self, changes: &[(Range<usize>, String)]) -> Vec<Change> {
        let first = self.line_of(changes[0].0.start);
        let last = self.line_of(changes[changes.len() - 1].0.end);
        let old_count = self.lines.len();
        let mut out = String::with_capacity(self.text.len() + 16);
        let (mut prev, mut delta) = (0usize, 0isize);
        let mut applied = Vec::with_capacity(changes.len());
        for (r, s) in changes {
            out.push_str(&self.text[prev..r.start]);
            applied.push(Change {
                start: (r.start as isize + delta) as usize,
                old: self.text[r.clone()].to_string(),
                new: s.clone(),
            });
            out.push_str(s);
            prev = r.end;
            delta += s.len() as isize - r.len() as isize;
        }
        out.push_str(&self.text[prev..]);
        self.text = out;
        if let Some(at) = self.focus_at {
            self.focus_at = Some(Self::map_offset(at, changes));
        }
        self.rebuild();

        // Keep the measured heights of the lines the edit didn't touch.
        let added = self.lines.len() as isize - old_count as isize;
        let new_last = (last as isize + added) as usize;
        let estimates: Vec<f32> = (first..=new_last).map(|l| self.estimate(l)).collect();
        let v = &mut self.view;
        v.heights.splice(first..=last, estimates);
        v.keys
            .splice(first..=last, std::iter::repeat_n(0, new_last + 1 - first));
        if v.line > last {
            v.line = (v.line as isize + added) as usize;
        } else if v.line > new_last {
            v.line = new_last;
        }
        applied
    }

    /// Where an offset goes through sorted replacements (in pre-edit coordinates).
    fn map_offset(p: usize, changes: &[(Range<usize>, String)]) -> usize {
        let mut delta = 0isize;
        for (r, s) in changes {
            if p < r.start || (p == r.start && !r.is_empty()) {
                break;
            }
            if p < r.end {
                return (r.start as isize + delta) as usize + s.len();
            }
            delta += s.len() as isize - r.len() as isize;
        }
        (p as isize + delta) as usize
    }

    /// Edits the text; `sel` (anchor, head) is the selection after, else the old one mapped.
    fn edit(
        &mut self,
        mut changes: Vec<(Range<usize>, String)>,
        sel: Option<(usize, usize)>,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        changes.retain(|(r, s)| !r.is_empty() || !s.is_empty());
        if changes.is_empty() {
            return;
        }
        changes.sort_by_key(|c| c.0.start);
        // Focused on a section, typing and deleting can't reach past it.
        if kind != EditKind::Other
            && let Some(r) = self.section_bytes()
            && changes
                .iter()
                .any(|(c, _)| c.start < r.start || c.end > r.end)
        {
            return;
        }
        let before = (self.anchor, self.head);
        let (a, h) = sel.unwrap_or_else(|| {
            (
                Self::map_offset(self.anchor, &changes),
                Self::map_offset(self.head, &changes),
            )
        });
        let applied = self.splice(&changes);
        self.history.push(applied, before, (a, h), kind);
        self.after_edit(a, h, cx);
    }

    fn after_edit(&mut self, anchor: usize, head: usize, cx: &mut Context<Self>) {
        self.marked = None;
        self.anchor = self.clamp(anchor.min(self.text.len()));
        self.head = self.clamp(head.min(self.text.len()));
        self.goal_x = None;
        self.autoscroll = true;
        self.reset_blink(cx);
        cx.emit(EditorEvent::Changed);
        cx.emit(EditorEvent::SelectionChanged);
        cx.notify();
    }

    fn select(&mut self, anchor: usize, head: usize, cx: &mut Context<Self>) {
        let (anchor, head) = (self.clamp(anchor), self.clamp(head));
        self.goal_x = None;
        self.autoscroll = true;
        if (anchor, head) != (self.anchor, self.head) {
            self.anchor = anchor;
            self.head = head;
            cx.emit(EditorEvent::SelectionChanged);
        }
        self.reset_blink(cx);
        cx.notify();
    }

    fn move_to(&mut self, offset: usize, extend: bool, cx: &mut Context<Self>) {
        let anchor = if extend { self.anchor } else { offset };
        self.select(anchor, offset, cx);
    }

    fn reset_blink(&mut self, cx: &mut Context<Self>) {
        self.cursor_on = true;
        self.blink_epoch += 1;
        if !self.focused {
            return;
        }
        let epoch = self.blink_epoch;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(530))
                    .await;
                let go = this.update(cx, |e, cx| {
                    if e.blink_epoch != epoch {
                        return false;
                    }
                    e.cursor_on = !e.cursor_on;
                    cx.notify();
                    true
                });
                if !matches!(go, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn prev_boundary(&self, p: usize) -> usize {
        let l = self.line_of(p);
        let start = self.lines[l].start;
        if p == start {
            return p.saturating_sub(1);
        }
        let text = &self.text[start..p];
        start
            + text
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i)
    }

    fn next_boundary(&self, p: usize) -> usize {
        let line = &self.lines[self.line_of(p)];
        if p >= line.end {
            return (p + 1).min(self.text.len());
        }
        p + self.text[p..line.end]
            .graphemes(true)
            .next()
            .map_or(1, str::len)
    }

    fn word_left(&self, p: usize) -> usize {
        let start = self.lines[self.line_of(p)].start;
        if p == start {
            return p.saturating_sub(1);
        }
        let mut words = self.text[start..p]
            .split_word_bound_indices()
            .filter(|(_, w)| is_word(w));
        words.next_back().map_or(start, |(i, _)| start + i)
    }

    fn word_right(&self, p: usize) -> usize {
        let end = self.lines[self.line_of(p)].end;
        if p >= end {
            return (p + 1).min(self.text.len());
        }
        let mut words = self.text[p..end]
            .split_word_bound_indices()
            .filter(|(_, w)| is_word(w));
        words.next().map_or(end, |(i, w)| p + i + w.len())
    }

    /// The word (or run of other characters) around an offset.
    fn word_at(&self, p: usize) -> Range<usize> {
        let line = &self.lines[self.line_of(p)];
        let col = p - line.start;
        self.text[line.start..line.end]
            .split_word_bound_indices()
            .find(|(i, w)| col >= *i && col < i + w.len())
            .map_or(p..p, |(i, w)| line.start + i..line.start + i + w.len())
    }

    fn shift_lines(&mut self, more: bool, cx: &mut Context<Self>) {
        let sel = self.sel();
        let l0 = self.line_of(sel.start);
        let mut l1 = self.line_of(sel.end);
        if l1 > l0 && sel.end == self.lines[l1].start {
            l1 -= 1;
        }
        let mut changes = Vec::new();
        for l in l0..=l1 {
            let text = self.line_text(l);
            let unit = md::indent_unit(text.trim_start());
            let start = self.lines[l].start;
            if more {
                changes.push((start..start, " ".repeat(unit)));
            } else {
                let n = text.bytes().take_while(|&b| b == b' ').count().min(unit);
                changes.push((start..start + n, String::new()));
            }
        }
        self.edit(changes, None, EditKind::Other, cx);
    }

    fn utf16_of(&self, offset: usize) -> usize {
        let line = &self.lines[self.line_of(offset)];
        line.u16
            + self.text[line.start..offset.min(self.text.len())]
                .encode_utf16()
                .count()
    }

    fn offset_of_utf16(&self, u: usize) -> usize {
        let line = &self.lines[self.lines.partition_point(|l| l.u16 <= u).saturating_sub(1)];
        let mut n = line.u16;
        for (i, c) in self.text[line.start..line.end].char_indices() {
            if n >= u {
                return line.start + i;
            }
            n += c.len_utf16();
        }
        line.end
    }

    fn range_of_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.offset_of_utf16(r.start)..self.offset_of_utf16(r.end)
    }
}

// Layout.
impl Editor {
    fn revealed(&self, l: usize, head_line: usize, anchor_line: usize) -> bool {
        self.show_markdown
            || l == head_line
            || l == anchor_line
            || (self.lines[l].kind == Kind::Meta && self.lines[head_line].kind == Kind::Meta)
    }

    fn picture_url(&self, l: usize) -> Option<&str> {
        let text = self.line_text(l);
        md::image_line(text).map(|(_, url, _)| &text[url])
    }

    fn key(&self, l: usize, head_line: usize, anchor_line: usize) -> u64 {
        let line = &self.lines[l];
        let revealed = self.revealed(l, head_line, anchor_line);
        let hidden = self.hidden(l);
        let picture = match line.kind {
            Kind::Image if !revealed => self
                .picture_url(l)
                .and_then(|u| self.pictures.get(u))
                .map_or(0, Picture::key),
            _ => 0,
        };
        hash((
            line.hash,
            revealed,
            self.show_markdown,
            self.view.width.to_bits(),
            picture,
            hidden,
        ))
    }

    /// Line l's layout, shaped now if the cache doesn't have it.
    fn shaped(&mut self, l: usize, window: &Window) -> Rc<Shaped> {
        let (hl, al) = (self.line_of(self.head), self.line_of(self.anchor));
        let key = self.key(l, hl, al);
        let shaped = match self.view.cache.get(&key) {
            Some(s) => s.clone(),
            None if self.hidden(l) => {
                let s = Rc::new(layout::hidden());
                self.view.cache.insert(key, s.clone());
                s
            }
            None => {
                let line = &self.lines[l];
                let input = layout::Input {
                    text: &self.text[line.start..line.end],
                    kind: line.kind,
                    revealed: self.revealed(l, hl, al),
                    show_markdown: self.show_markdown,
                    width: self.view.width,
                    meta: (l == 0 && line.kind == Kind::Meta).then(|| self.meta.clone()),
                    picture: self
                        .picture_url(l)
                        .and_then(|u| self.pictures.get(u))
                        .cloned(),
                };
                let s = Rc::new(layout::shape(&input, window.text_system()));
                self.view.cache.insert(key, s.clone());
                s
            }
        };
        self.view.heights[l] = shaped.height;
        self.view.keys[l] = key;
        shaped
    }

    fn compute_tops(&mut self) {
        let v = &mut self.view;
        v.tops.clear();
        v.tops.reserve(v.heights.len() + 1);
        let mut y = TOP_PAD;
        v.tops.push(y);
        for h in &v.heights {
            y += h;
            v.tops.push(y);
        }
    }

    fn viewport(&self) -> f32 {
        self.view.bounds.size.height.as_f32()
    }

    fn max_scroll(&self) -> f32 {
        (self.view.tops.last().copied().unwrap_or(0.) - (1. - BOTTOM_PAD) * self.viewport()).max(0.)
    }

    fn scroll_y(&self) -> f32 {
        self.view
            .tops
            .get(self.view.line)
            .map_or(0., |t| t + self.view.off)
    }

    fn set_scroll_y(&mut self, y: f32) {
        let y = y.clamp(0., self.max_scroll());
        let v = &mut self.view;
        v.line = if y <= v.tops[0] {
            0
        } else {
            line_at(&v.tops, y)
        };
        v.off = y - v.tops[v.line];
    }

    /// Scrolls by dy pixels, as the user does; emits Scrolled when it moves.
    fn scroll_by(&mut self, dy: f32, cx: &mut Context<Self>) {
        let before = self.scroll_y();
        self.set_scroll_y(before + dy);
        if self.scroll_y() != before {
            cx.emit(EditorEvent::Scrolled);
            cx.notify();
        }
    }

    /// The source offset at a point in content coordinates (x from the text column, y from the content top).
    fn offset_at_content(&mut self, x: f32, y: f32, window: &Window) -> usize {
        let tops = &self.view.tops;
        if y < tops[0] {
            return 0;
        }
        if y >= tops[tops.len() - 1] {
            return self.text.len();
        }
        let l = line_at(tops, y);
        let top = tops[l];
        let s = self.shaped(l, window);
        self.lines[l].start + s.index_at(x, y - top)
    }

    fn offset_at(&mut self, p: Point<Pixels>, window: &Window) -> usize {
        let x = p.x.as_f32() - self.view.text_x;
        let y = p.y.as_f32() - self.view.bounds.top().as_f32() + self.scroll_y();
        self.offset_at_content(x, y, window)
    }

    /// The caret's position in content coordinates, and its line's row height.
    fn caret_at(&mut self, offset: usize, window: &Window) -> (f32, f32, f32) {
        let l = self.line_of(offset);
        let s = self.shaped(l, window);
        let (x, y) = s.caret(offset - self.lines[l].start);
        (x, self.view.tops.get(l).copied().unwrap_or(0.) + y, s.lh)
    }

    fn prepaint(
        &mut self,
        bounds: gpui::Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> element::Frame {
        let w = bounds.size.width.as_f32();
        let column = w.min(MAX_WIDTH);
        self.view.bounds = bounds;
        self.view.text_x = bounds.left().as_f32() + (w - column) / 2. + SIDE_PAD;
        self.view.width = (column - 2. * SIDE_PAD).max(80.);
        let vh = self.viewport();

        if !self.show_markdown {
            self.load_pictures(window, cx);
        }

        // Heights of lines whose layout is cached; the rest keep their estimates.
        let (hl, al) = (self.line_of(self.head), self.line_of(self.anchor));
        let mut stale = Vec::new();
        for l in 0..self.lines.len() {
            let key = self.key(l, hl, al);
            if self.view.keys[l] != key {
                match self.view.cache.get(&key) {
                    Some(s) => {
                        self.view.heights[l] = s.height;
                        self.view.keys[l] = key;
                    }
                    None => stale.push(l),
                }
            }
        }
        self.compute_tops();

        // While dragging a selection past an edge, scroll toward it.
        if self.selecting {
            let (top, bottom) = (bounds.top().as_f32(), bounds.bottom().as_f32());
            let my = self.mouse.y.as_f32();
            let dy = if my < top {
                my - top
            } else if my > bottom {
                my - bottom
            } else {
                0.
            };
            if dy != 0. {
                self.scroll_by((dy * 0.3).clamp(-40., 40.), cx);
                let head = self.offset_at(self.mouse, window);
                self.head = self.clamp(head);
                window.request_animation_frame();
            }
        }

        for _ in 0..3 {
            if !self.shape_visible(window) {
                break;
            }
        }
        if std::mem::take(&mut self.autoscroll) {
            // Shaping the head's line can change its height: measure again with the tops redone.
            self.caret_at(self.head, window);
            self.compute_tops();
            let (_, y, lh) = self.caret_at(self.head, window);
            let top = self.scroll_y();
            let margin = (lh * 1.5).min(vh / 4.);
            let target = if y < top + margin {
                y - margin
            } else if y + lh > top + vh - margin {
                y + lh + margin - vh
            } else {
                top
            };
            if target != top {
                self.scroll_by(target - top, cx);
                for _ in 0..3 {
                    if !self.shape_visible(window) {
                        break;
                    }
                }
            }
        }

        // Firm up some off-screen heights each frame.
        stale.retain(|&l| self.view.keys[l] != self.key(l, hl, al));
        if !stale.is_empty() {
            let start = stale.partition_point(|&l| l < self.view.background);
            for &l in stale[start..]
                .iter()
                .chain(&stale[..start])
                .take(BACKGROUND_SHAPES)
            {
                self.shaped(l, window);
                self.view.background = l + 1;
            }
            if stale.len() > BACKGROUND_SHAPES {
                window.request_animation_frame();
            }
            // Measured heights above the top shouldn't move what's shown.
            self.compute_tops();
        }
        if self.view.cache.len() > 4 * self.lines.len() + 2000 {
            let keep: std::collections::HashSet<u64> = self.view.keys.iter().copied().collect();
            self.view.cache.retain(|k, _| keep.contains(k));
        }
        self.frame(window)
    }

    /// Shapes the lines in view; true if any height changed.
    fn shape_visible(&mut self, window: &Window) -> bool {
        let y0 = self.scroll_y();
        if y0 != y0.clamp(0., self.max_scroll()) {
            self.set_scroll_y(y0);
        }
        let y0 = self.scroll_y();
        let y1 = y0 + self.viewport();
        let first = line_at(&self.view.tops, y0);
        let mut changed = false;
        let mut l = first.min(self.lines.len() - 1);
        while l < self.lines.len() && self.view.tops[l] < y1 {
            let old = self.view.heights[l];
            let s = self.shaped(l, window);
            changed |= s.height != old;
            l += 1;
        }
        if changed {
            self.compute_tops();
        }
        changed
    }

    fn load_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for l in 0..self.lines.len() {
            if self.lines[l].kind != Kind::Image {
                continue;
            }
            let Some(url) = self.picture_url(l) else {
                continue;
            };
            if matches!(
                self.pictures.get(url),
                Some(Picture::Ready(_) | Picture::Failed)
            ) {
                continue;
            }
            let path = match &self.base_dir {
                Some(dir) => dir.join(url),
                None => PathBuf::from(url),
            };
            let picture =
                match window.use_asset::<ImgResourceLoader>(&Resource::Path(path.into()), cx) {
                    None => Picture::Loading,
                    Some(Ok(img)) => Picture::Ready(img),
                    Some(Err(_)) => Picture::Failed,
                };
            self.pictures.insert(url.to_string(), picture);
        }
    }

    fn frame(&mut self, window: &Window) -> element::Frame {
        let t = theme::theme();
        let b = self.view.bounds;
        let y0 = self.scroll_y();
        let vh = self.viewport();
        let top = b.top().as_f32() - y0;
        let first = line_at(&self.view.tops, y0);
        let mut visible = Vec::new();
        let mut l = first;
        while l < self.lines.len() && self.view.tops[l] < y0 + vh {
            let s = self.shaped(l, window);
            if s.height > 0. {
                visible.push((l, top + self.view.tops[l], s));
            }
            l += 1;
        }
        let (tx, width) = (self.view.text_x, self.view.width);
        let mut quads = Vec::new();
        let sel = self.sel();
        let head_line = self.line_of(self.head);
        let focused = self.focused;
        let mut cursor = None;
        let mut underlines = Vec::new();
        for (l, y, s) in &visible {
            let line = &self.lines[*l];
            if let Some(band) = s.band {
                quads.push(gpui::fill(bounds(tx - 2., *y, width + 4., s.height), band));
            }
            if let Some((color, w)) = s.rule {
                quads.push(gpui::fill(bounds(tx - 2., *y, w, s.height), color));
            }
            if *l == head_line && sel.is_empty() && !matches!(s.widget, layout::Widget::Card { .. })
            {
                quads.push(gpui::fill(
                    bounds(tx - 2., *y, width + 4., s.height),
                    t.hover.opacity(0.25),
                ));
            }
            if sel.start <= line.end && sel.end >= line.start && !sel.is_empty() {
                let a = sel.start.max(line.start) - line.start;
                let e = sel.end.min(line.end) - line.start;
                if !(sel.end == line.start && *l > 0) {
                    for (x0, y0, x1, y1) in s.rects(a..e, sel.end > line.end, width) {
                        quads.push(gpui::fill(
                            bounds(tx + x0, y + y0, x1 - x0, y1 - y0),
                            t.selection,
                        ));
                    }
                }
            }
            if let Some(m) = &self.marked
                && m.start >= line.start
                && m.end <= line.end
            {
                for (x0, _, x1, y1) in
                    s.rects(m.start - line.start..m.end - line.start, false, width)
                {
                    underlines.push(gpui::fill(bounds(tx + x0, y + y1 - 4., x1 - x0, 1.), t.ink));
                }
            }
            if *l == head_line && focused && self.cursor_on {
                let (x, cy) = s.caret(self.head - line.start);
                let h = (s.font_size * 1.3).min(s.lh);
                cursor = Some(bounds(tx + x - 1., y + cy + (s.lh - h) / 2., 2., h));
            }
        }
        quads.extend(underlines);

        let content = self.view.tops.last().copied().unwrap_or(0.) + BOTTOM_PAD * vh;
        let scrollbar = (content > vh + 1.).then(|| {
            let h = (vh * vh / content).max(24.);
            let y = b.top().as_f32() + (vh - h) * (y0 / self.max_scroll().max(1.));
            bounds(b.right().as_f32() - 10., y, 6., h)
        });
        element::Frame {
            text_x: tx,
            width,
            lines: visible.into_iter().map(|(_, y, s)| (y, s)).collect(),
            quads,
            cursor,
            scrollbar,
        }
    }
}

/// The line at content height y: the first ending below it (so zero-height lines are passed over).
fn line_at(tops: &[f32], y: f32) -> usize {
    tops[1..].partition_point(|&t| t <= y).min(tops.len() - 2)
}

fn bounds(x: f32, y: f32, w: f32, h: f32) -> gpui::Bounds<Pixels> {
    gpui::Bounds::new(
        gpui::point(gpui::px(x), gpui::px(y)),
        gpui::size(gpui::px(w.max(0.)), gpui::px(h.max(0.))),
    )
}

// Commands bound to keys.
impl Editor {
    fn horizontal(&mut self, forward: bool, extend: bool, cx: &mut Context<Self>) {
        let sel = self.sel();
        let p = if !extend && !sel.is_empty() {
            if forward { sel.end } else { sel.start }
        } else if forward {
            self.next_boundary(self.head)
        } else {
            self.prev_boundary(self.head)
        };
        self.move_to(p, extend, cx);
    }

    fn word(&mut self, forward: bool, extend: bool, cx: &mut Context<Self>) {
        let p = if forward {
            self.word_right(self.head)
        } else {
            self.word_left(self.head)
        };
        self.move_to(p, extend, cx);
    }

    /// The offset a row up or down from the head, keeping the goal column.
    fn vertical_target(&mut self, down: bool, window: &Window) -> usize {
        let l = self.line_of(self.head);
        let s = self.shaped(l, window);
        let col = self.head - self.lines[l].start;
        let goal = *self.goal_x.get_or_insert(s.caret(col).0);
        let row = s.caret_row(col);
        let mut tl = l;
        let trow = if down && row + 1 < s.row_count() {
            row + 1
        } else if !down && row > 0 {
            row - 1
        } else {
            // On to the next line with any height (the front matter's lines share one card).
            loop {
                if down && tl + 1 < self.lines.len() {
                    tl += 1;
                } else if !down && tl > 0 {
                    tl -= 1;
                } else {
                    return if down { self.text.len() } else { 0 };
                }
                if self.shaped(tl, window).height > 0. {
                    break;
                }
            }
            if down {
                0
            } else {
                self.shaped(tl, window).row_count() - 1
            }
        };
        let t = self.shaped(tl, window);
        self.lines[tl].start + t.index_at_row(trow, goal)
    }

    fn vertical(&mut self, down: bool, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let sel = self.sel();
        if !extend && !sel.is_empty() {
            return self.move_to(if down { sel.end } else { sel.start }, false, cx);
        }
        let p = self.vertical_target(down, window);
        let goal = self.goal_x;
        self.move_to(p, extend, cx);
        self.goal_x = goal;
    }

    fn page(&mut self, down: bool, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let vh = self.viewport() * 0.9;
        let (x, y, _) = self.caret_at(self.head, window);
        let dy = if down { vh } else { -vh };
        let p = self.offset_at_content(self.goal_x.unwrap_or(x), y + dy, window);
        self.scroll_by(dy, cx);
        self.move_to(p, extend, cx);
    }

    /// The start or end of the head's wrapped row.
    fn row_edge(&mut self, end: bool, window: &Window) -> usize {
        let l = self.line_of(self.head);
        let s = self.shaped(l, window);
        let row = s.caret_row(self.head - self.lines[l].start);
        self.lines[l].start + s.index_at_row(row, if end { f32::MAX } else { f32::MIN })
    }

    fn delete_to(
        &mut self,
        target: impl FnOnce(&mut Self) -> usize,
        forward: bool,
        cx: &mut Context<Self>,
    ) {
        let mut r = self.sel();
        if r.is_empty() {
            let p = target(self);
            r = self.head.min(p)..self.head.max(p);
        }
        let kind = if forward {
            EditKind::DeleteForward
        } else {
            EditKind::DeleteBack
        };
        self.edit(
            vec![(r.clone(), String::new())],
            Some((r.start, r.start)),
            kind,
            cx,
        );
    }

    /// ⌘⌫ in a code block or quote deletes it whole, with the blank lines after it;
    /// false elsewhere.
    fn delete_block(&mut self, cx: &mut Context<Self>) -> bool {
        if self.anchor != self.head {
            return false;
        }
        let family = |k: Kind| match k {
            Kind::Quote => 1,
            Kind::Fence | Kind::Code => 2,
            _ => 0,
        };
        let l = self.line_of(self.head);
        let f = family(self.lines[l].kind);
        if f == 0 {
            return false;
        }
        let (mut a, mut b) = (l, l);
        while a > 0 && family(self.lines[a - 1].kind) == f {
            a -= 1;
        }
        while b + 1 < self.lines.len() && family(self.lines[b + 1].kind) == f {
            b += 1;
        }
        let start = self.lines[a].start;
        let end = self.lines[b].end;
        let end = end + self.text[end..].bytes().take_while(|&c| c == b'\n').count();
        self.edit(
            vec![(start..end, String::new())],
            Some((start, start)),
            EditKind::Other,
            cx,
        );
        true
    }

    fn backspace(&mut self, cx: &mut Context<Self>) {
        // Right after a list, quote or heading mark, the mark goes whole.
        if self.anchor == self.head {
            let l = self.line_of(self.head);
            let line = &self.lines[l];
            let text = self.line_text(l);
            let col = self.head - line.start;
            let pre = md::prefix_len(text, line.kind);
            if pre > 0 && col == pre {
                let from = match line.kind {
                    Kind::Bullet | Kind::Ordered => md::list_item(text).map_or(0, |i| i.indent),
                    _ => 0,
                };
                let r = line.start + from..self.head;
                return self.edit(
                    vec![(r.clone(), String::new())],
                    Some((r.start, r.start)),
                    EditKind::Other,
                    cx,
                );
            }
        }
        self.delete_to(|e| e.prev_boundary(e.head), false, cx);
    }

    fn newline(&mut self, cx: &mut Context<Self>) {
        let sel = self.sel();
        let l = self.line_of(sel.start);
        let line = &self.lines[l];
        let (r, insert) = md::newline(self.line_text(l), line.kind, sel.start - line.start);
        if r.is_empty() {
            let p = sel.start + insert.len();
            self.edit(vec![(sel, insert)], Some((p, p)), EditKind::Other, cx);
        } else {
            let r = line.start + r.start..line.start + r.end;
            self.edit(
                vec![(r.clone(), insert)],
                Some((r.start, r.start)),
                EditKind::Other,
                cx,
            );
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let sel = self.sel();
        if !sel.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.text[sel].to_string()));
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
            self.insert_text(&text, cx);
        }
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.mouse = ev.position;
        if let Some(thumb) = self.thumb_bounds()
            && ev.position.x.as_f32() >= thumb.left().as_f32() - 4.
        {
            let y = ev.position.y.as_f32();
            let grab = if thumb.contains(&ev.position) {
                y - thumb.top().as_f32()
            } else {
                thumb.size.height.as_f32() / 2.
            };
            self.thumb_grab = Some(grab);
            self.drag_thumb(y, cx);
            return;
        }
        let p = self.offset_at(ev.position, window);
        match ev.click_count {
            2 => {
                let w = self.word_at(p);
                self.select(w.start, w.end, cx);
            }
            n if n >= 3 => {
                let line = &self.lines[self.line_of(p)];
                let end = (line.end + 1).min(self.text.len());
                self.select(line.start, end, cx);
            }
            _ => self.move_to(p, ev.modifiers.shift, cx),
        }
        self.autoscroll = false;
        self.selecting = true;
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.mouse = ev.position;
        if self.thumb_grab.is_some() {
            return self.drag_thumb(ev.position.y.as_f32(), cx);
        }
        if self.selecting && ev.dragging() {
            let p = self.offset_at(ev.position, window);
            let p = self.clamp(p);
            if p != self.head {
                self.head = p;
                self.goal_x = None;
                self.reset_blink(cx);
                cx.emit(EditorEvent::SelectionChanged);
            }
            cx.notify();
        }
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.selecting = false;
        self.thumb_grab = None;
        cx.notify();
    }

    fn thumb_bounds(&self) -> Option<gpui::Bounds<Pixels>> {
        let vh = self.viewport();
        let content = self.view.tops.last().copied()? + BOTTOM_PAD * vh;
        (content > vh + 1.).then(|| {
            let b = self.view.bounds;
            let h = (vh * vh / content).max(24.);
            let y = b.top().as_f32() + (vh - h) * (self.scroll_y() / self.max_scroll().max(1.));
            bounds(b.right().as_f32() - 10., y, 6., h)
        })
    }

    fn drag_thumb(&mut self, y: f32, cx: &mut Context<Self>) {
        let (Some(grab), Some(thumb)) = (self.thumb_grab, self.thumb_bounds()) else {
            return;
        };
        let track = self.viewport() - thumb.size.height.as_f32();
        let frac = ((y - grab - self.view.bounds.top().as_f32()) / track.max(1.)).clamp(0., 1.);
        let target = frac * self.max_scroll();
        self.scroll_by(target - self.scroll_y(), cx);
    }

    fn scroll(&mut self, ev: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (s, f) = layout::base(self.show_markdown);
        let d = ev.delta.pixel_delta(gpui::px(s * f));
        self.scroll_by(-d.y.as_f32(), cx);
    }
}

impl gpui::EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let r = self.range_of_utf16(&range);
        actual.replace(self.utf16_of(r.start)..self.utf16_of(r.end));
        Some(self.text[r].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<gpui::UTF16Selection> {
        let sel = self.sel();
        Some(gpui::UTF16Selection {
            range: self.utf16_of(sel.start)..self.utf16_of(sel.end),
            reversed: self.head < self.anchor,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked
            .as_ref()
            .map(|m| self.utf16_of(m.start)..self.utf16_of(m.end))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let r = range
            .map(|r| self.range_of_utf16(&r))
            .or(self.marked.clone())
            .unwrap_or(self.sel());
        let p = r.start + text.len();
        let kind = if r.is_empty() && text.chars().count() == 1 {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        self.edit(vec![(r, text.to_string())], Some((p, p)), kind, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let r = range
            .map(|r| self.range_of_utf16(&r))
            .or(self.marked.clone())
            .unwrap_or(self.sel());
        let start = r.start;
        let end = start + text.len();
        let (a, h) = match selected {
            Some(s) => {
                let at = |u: usize| {
                    start
                        + text
                            .char_indices()
                            .scan(0, |n, (i, c)| {
                                let here = *n;
                                *n += c.len_utf16();
                                Some((i, here))
                            })
                            .find(|&(_, n)| n >= u)
                            .map_or(text.len(), |(i, _)| i)
                };
                (at(s.start), at(s.end))
            }
            None => (end, end),
        };
        self.edit(
            vec![(r, text.to_string())],
            Some((a, h)),
            EditKind::Other,
            cx,
        );
        self.marked = (!text.is_empty()).then_some(start..end);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: gpui::Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<gpui::Bounds<Pixels>> {
        let p = self.offset_of_utf16(range.start);
        let (x, y, lh) = self.caret_at(p, window);
        Some(bounds(
            self.view.text_x + x,
            self.view.bounds.top().as_f32() + y - self.scroll_y(),
            2.,
            lh,
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let p = self.offset_at(point, window);
        Some(self.utf16_of(p))
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("editor")
            .key_context("Editor")
            .track_focus(&self.focus)
            .size_full()
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(|e, _: &MoveLeft, _, cx| e.horizontal(false, false, cx)))
            .on_action(cx.listener(|e, _: &MoveRight, _, cx| e.horizontal(true, false, cx)))
            .on_action(cx.listener(|e, _: &SelectLeft, _, cx| e.horizontal(false, true, cx)))
            .on_action(cx.listener(|e, _: &SelectRight, _, cx| e.horizontal(true, true, cx)))
            .on_action(cx.listener(|e, _: &MoveUp, w, cx| e.vertical(false, false, w, cx)))
            .on_action(cx.listener(|e, _: &MoveDown, w, cx| e.vertical(true, false, w, cx)))
            .on_action(cx.listener(|e, _: &SelectUp, w, cx| e.vertical(false, true, w, cx)))
            .on_action(cx.listener(|e, _: &SelectDown, w, cx| e.vertical(true, true, w, cx)))
            .on_action(cx.listener(|e, _: &MoveWordLeft, _, cx| e.word(false, false, cx)))
            .on_action(cx.listener(|e, _: &MoveWordRight, _, cx| e.word(true, false, cx)))
            .on_action(cx.listener(|e, _: &SelectWordLeft, _, cx| e.word(false, true, cx)))
            .on_action(cx.listener(|e, _: &SelectWordRight, _, cx| e.word(true, true, cx)))
            .on_action(cx.listener(|e, _: &MoveLineStart, w, cx| {
                let p = e.row_edge(false, w);
                e.move_to(p, false, cx)
            }))
            .on_action(cx.listener(|e, _: &MoveLineEnd, w, cx| {
                let p = e.row_edge(true, w);
                e.move_to(p, false, cx)
            }))
            .on_action(cx.listener(|e, _: &SelectLineStart, w, cx| {
                let p = e.row_edge(false, w);
                e.move_to(p, true, cx)
            }))
            .on_action(cx.listener(|e, _: &SelectLineEnd, w, cx| {
                let p = e.row_edge(true, w);
                e.move_to(p, true, cx)
            }))
            .on_action(cx.listener(|e, _: &MoveDocStart, _, cx| e.move_to(0, false, cx)))
            .on_action(cx.listener(|e, _: &MoveDocEnd, _, cx| e.move_to(e.text.len(), false, cx)))
            .on_action(cx.listener(|e, _: &SelectDocStart, _, cx| e.move_to(0, true, cx)))
            .on_action(cx.listener(|e, _: &SelectDocEnd, _, cx| e.move_to(e.text.len(), true, cx)))
            .on_action(cx.listener(|e, _: &PageUp, w, cx| e.page(false, false, w, cx)))
            .on_action(cx.listener(|e, _: &PageDown, w, cx| e.page(true, false, w, cx)))
            .on_action(cx.listener(|e, _: &SelectPageUp, w, cx| e.page(false, true, w, cx)))
            .on_action(cx.listener(|e, _: &SelectPageDown, w, cx| e.page(true, true, w, cx)))
            .on_action(cx.listener(|e, _: &SelectAll, _, cx| {
                e.select(0, e.text.len(), cx);
                e.autoscroll = false
            }))
            .on_action(cx.listener(|e, _: &Backspace, _, cx| e.backspace(cx)))
            .on_action(cx.listener(|e, _: &Delete, _, cx| {
                e.delete_to(|e| e.next_boundary(e.head), true, cx)
            }))
            .on_action(cx.listener(|e, _: &DeleteWordLeft, _, cx| {
                e.delete_to(|e| e.word_left(e.head), false, cx)
            }))
            .on_action(cx.listener(|e, _: &DeleteWordRight, _, cx| {
                e.delete_to(|e| e.word_right(e.head), true, cx)
            }))
            .on_action(cx.listener(|e, _: &DeleteBlock, w, cx| {
                if !e.delete_block(cx) {
                    let p = e.row_edge(false, w);
                    e.delete_to(|_| p, false, cx)
                }
            }))
            .on_action(cx.listener(|e, _: &SelectLine, _, cx| e.select_line(cx)))
            .on_action(cx.listener(|e, _: &DeleteLine, _, cx| e.delete_line(cx)))
            .on_action(cx.listener(|e, _: &DeleteLineEnd, w, cx| {
                let p = e.row_edge(true, w);
                e.delete_to(|_| p, true, cx)
            }))
            .on_action(cx.listener(|e, _: &Newline, _, cx| e.newline(cx)))
            .on_action(cx.listener(|e, _: &Indent, _, cx| e.indent(cx)))
            .on_action(cx.listener(|e, _: &Outdent, _, cx| e.outdent(cx)))
            .on_action(cx.listener(|e, _: &Copy, _, cx| e.copy(cx)))
            .on_action(cx.listener(|e, _: &Cut, _, cx| {
                e.copy(cx);
                e.insert_text("", cx)
            }))
            .on_action(cx.listener(|e, _: &Paste, _, cx| e.paste(cx)))
            .on_action(cx.listener(|e, _: &Undo, _, cx| e.undo(cx)))
            .on_action(cx.listener(|e, _: &Redo, _, cx| e.redo(cx)))
            .on_action(cx.listener(|e, _: &Bold, _, cx| e.toggle_inline("**", cx)))
            .on_action(cx.listener(|e, _: &Italic, _, cx| e.toggle_inline("_", cx)))
            .on_action(cx.listener(|e, _: &Strikethrough, _, cx| e.toggle_inline("~~", cx)))
            .on_action(cx.listener(|e, _: &InlineCode, _, cx| e.toggle_inline("`", cx)))
            .on_action(cx.listener(|e, _: &Link, _, cx| e.insert_link(cx)))
            .on_action(
                cx.listener(|e, _: &Heading1, _, cx| e.set_block_style(BlockStyle::Heading(1), cx)),
            )
            .on_action(
                cx.listener(|e, _: &Heading2, _, cx| e.set_block_style(BlockStyle::Heading(2), cx)),
            )
            .on_action(
                cx.listener(|e, _: &Heading3, _, cx| e.set_block_style(BlockStyle::Heading(3), cx)),
            )
            .on_action(
                cx.listener(|e, _: &Paragraph, _, cx| e.set_block_style(BlockStyle::Normal, cx)),
            )
            .on_action(cx.listener(|_, _: &ShowCharacterPalette, w, _| w.show_character_palette()))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll))
            .child(EditorElement {
                editor: cx.entity(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_offsets_through_edits() {
        let changes = vec![(0..0, "  ".to_string()), (5..8, "x".to_string())];
        assert_eq!(Editor::map_offset(0, &changes), 2); // an insertion at the offset pushes it on
        assert_eq!(Editor::map_offset(3, &changes), 5);
        assert_eq!(Editor::map_offset(6, &changes), 8); // inside a replacement: after it
        assert_eq!(Editor::map_offset(10, &changes), 10);
    }

    #[gpui::test]
    fn typing_lists_styles_and_undo(cx: &mut gpui::TestAppContext) {
        cx.update(init);
        let (editor, cx) = cx.add_window_view(|window, cx| Editor::new("- one", window, cx));
        cx.update(|window, cx| window.focus(&editor.focus_handle(cx), cx));
        let text =
            |cx: &mut gpui::VisualTestContext| editor.read_with(cx, |e, _| e.text().to_string());
        editor.update(cx, |e, cx| e.select_range(5..5, cx));
        cx.simulate_keystrokes("enter");
        cx.simulate_input("two 🙂");
        cx.simulate_keystrokes("enter");
        assert_eq!(text(cx), "- one\n- two 🙂\n- ");
        // Enter on an empty item ends the list.
        cx.simulate_keystrokes("enter");
        assert_eq!(text(cx), "- one\n- two 🙂\n");
        // Backspace steps over the emoji whole.
        cx.simulate_keystrokes("left backspace");
        assert_eq!(text(cx), "- one\n- two \n");
        cx.simulate_keystrokes("cmd-z cmd-z cmd-z");
        assert_eq!(text(cx), "- one\n- two 🙂");
        // The typed words undo as one step.
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(text(cx), "- one\n- ");
        cx.simulate_keystrokes("cmd-z cmd-shift-z");
        assert_eq!(text(cx), "- one\n- ");
        editor.update(cx, |e, cx| e.select_range(2..5, cx));
        cx.simulate_keystrokes("cmd-b");
        assert_eq!(text(cx), "- **one**\n- ");
        cx.simulate_keystrokes("cmd-b");
        assert_eq!(text(cx), "- one\n- ");
        cx.simulate_keystrokes("alt-cmd-2");
        assert_eq!(text(cx), "## one\n- ");
        editor.read_with(cx, |e, _| {
            assert_eq!(e.block_style(), BlockStyle::Heading(2))
        });
    }

    #[gpui::test]
    fn line_commands(cx: &mut gpui::TestAppContext) {
        cx.update(init);
        let (editor, cx) = cx.add_window_view(|window, cx| {
            Editor::new("a\n\n> q\n>\n> r\n\n```\nx\n```\nb\nc", window, cx)
        });
        cx.update(|window, cx| window.focus(&editor.focus_handle(cx), cx));
        let text =
            |cx: &mut gpui::VisualTestContext| editor.read_with(cx, |e, _| e.text().to_string());
        let sel = |cx: &mut gpui::VisualTestContext| editor.read_with(cx, |e, _| e.sel());
        // ⌘L takes the line, then the next one too.
        editor.update(cx, |e, cx| e.select_range(1..1, cx));
        cx.simulate_keystrokes("cmd-l");
        assert_eq!(sel(cx), 0..2);
        cx.simulate_keystrokes("cmd-l");
        assert_eq!(sel(cx), 0..3);
        // ⌘⌫ in a quote deletes it whole, and the blank line after it.
        editor.update(cx, |e, cx| e.select_range(8..8, cx));
        cx.simulate_keystrokes("cmd-backspace");
        assert_eq!(text(cx), "a\n\n```\nx\n```\nb\nc");
        // In a code block, the fences go too.
        editor.update(cx, |e, cx| e.select_range(7..7, cx));
        cx.simulate_keystrokes("cmd-backspace");
        assert_eq!(text(cx), "a\n\nb\nc");
        // Elsewhere it deletes to the line start.
        editor.update(cx, |e, cx| e.select_range(4..4, cx));
        cx.simulate_keystrokes("cmd-backspace");
        assert_eq!(text(cx), "a\n\n\nc");
        // ⇧⌘K deletes the line; on the last line, the break before it.
        editor.update(cx, |e, cx| e.select_range(0..0, cx));
        cx.simulate_keystrokes("cmd-shift-k");
        assert_eq!(text(cx), "\n\nc");
        editor.update(cx, |e, cx| e.select_range(3..3, cx));
        cx.simulate_keystrokes("cmd-shift-k");
        assert_eq!(text(cx), "\n");
    }

    #[gpui::test]
    fn focus_on_section(cx: &mut gpui::TestAppContext) {
        cx.update(init);
        let doc = "Intro\n# One\none\n## Sub\nsub\n# Two\ntwo";
        let (editor, cx) = cx.add_window_view(|window, cx| Editor::new(doc, window, cx));
        cx.update(|window, cx| window.focus(&editor.focus_handle(cx), cx));
        let text =
            |cx: &mut gpui::VisualTestContext| editor.read_with(cx, |e, _| e.text().to_string());
        // From inside "Sub", the top-level section around it: "# One" to "# Two".
        editor.update(cx, |e, cx| e.focus_section(Some(4), cx));
        editor.read_with(cx, |e, _| {
            assert_eq!(e.section, Some(1..5));
            assert_eq!(e.sel(), 6..6);
        });
        // Select All takes the section; the cursor can't leave it.
        cx.simulate_keystrokes("cmd-a");
        editor.read_with(cx, |e, _| assert_eq!(e.sel(), 6..26));
        cx.simulate_keystrokes("cmd-up backspace");
        assert_eq!(text(cx), doc);
        cx.simulate_keystrokes("cmd-down delete");
        assert_eq!(text(cx), doc);
        // Typing inside moves what follows; the section stays on its heading.
        cx.simulate_input("!");
        assert_eq!(text(cx), "Intro\n# One\none\n## Sub\nsub!\n# Two\ntwo");
        editor.update(cx, |e, cx| e.focus_section(Some(0), cx));
        editor.read_with(cx, |e, _| assert_eq!(e.section, Some(1..5)));
        editor.update(cx, |e, cx| e.focus_section(None, cx));
        editor.read_with(cx, |e, _| assert!(!e.section_focused()));
    }
}
