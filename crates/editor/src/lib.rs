//! The Markdown editor: Peanut Writer's writing pane. Marks are hidden except on the cursor's lines.

mod commands;
mod element;
mod history;
mod insert;
mod items;
mod layout;
mod markdown;
mod spell;
use blocks as tree;
mod widgets;

pub use commands::Marks;
pub use insert::{LOREM, SLASH_ITEMS, paste_table_from};
pub use widgets::MathRenderer;
use widgets::{Doc, Drag, Hot, Popup};

use element::EditorElement;
use gpui::{
    App, ClipboardEntry, ClipboardItem, Context, CursorStyle, EventEmitter, ExternalPaths,
    FocusHandle, Focusable, ImgResourceLoader, KeyBinding, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, Resource, ScrollEvent, Subscription,
    Window, actions, div, prelude::*,
};
use history::{Change, EditKind, History};
use layout::{Picture, Shaped};
use markdown::{self as md, Kind};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::path::{Path, PathBuf};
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
        PreviousBlock,
        NextBlock,
        SelectPreviousBlock,
        SelectNextBlock,
        PreviousHeading,
        NextHeading,
        SelectPreviousHeading,
        SelectNextHeading,
        MoveLineUp,
        MoveLineDown,
        CopyLineUp,
        CopyLineDown,
        ClearFormatting,
        InsertPageBreak,
        IncreaseHeadingLevels,
        DecreaseHeadingLevels,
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
        Heading4,
        Paragraph,
        ShowCharacterPalette,
        Cancel,
        MoveDocStart,
        MoveDocEnd,
        SelectDocStart,
        SelectDocEnd,
        TransposeChars,
        SplitLine,
        SelectNextOccurrence,
        UndoSelection,
        RedoSelection,
        MatchingBracket,
        StartCompletion,
    ]
);

#[derive(Clone, Debug, PartialEq)]
pub enum EditorEvent {
    Changed,
    SelectionChanged,
    Scrolled,
    /// Focus on Section started, moved to another section, or ended.
    SectionFocused,
    /// A `/` menu item the app does (picture, pictureGrid, pasteTable, link, citation, crossref);
    /// ⌘K sends `link`; `[@` with no references sends `newReference` or `citeZotero`.
    SlashCommand(&'static str),
    /// The front matter's card was clicked: open Document Properties.
    EditProperties,
    /// A block is to be deleted (⌘⌫ or its ×): `delete_range(range)` once confirmed. `broken`:
    /// labels other text refers to; `name`: what the dialog calls it ("Figure 2", "this quote").
    ConfirmDeleteBlock {
        range: Range<usize>,
        broken: Vec<String>,
        name: String,
    },
    /// Pictures can't be stored: the document has no folder yet.
    NeedsFolder,
    /// Documents (`.peanut`, `.md`, `.markdown`, `.txt`) were dropped on the editor: open them.
    OpenDocuments(Vec<PathBuf>),
    /// A rendered link was clicked: its source range, text and URL.
    LinkClicked {
        range: Range<usize>,
        text: String,
        url: String,
    },
    /// A figure (or picture grid) was clicked: its lines' byte range.
    EditFigure(Range<usize>),
    /// A table was clicked: its lines' byte range (with its caption).
    EditTable(Range<usize>),
    /// An equation was double-clicked: a display equation's lines, or inline math's `$…$`.
    EditEquation(Range<usize>),
    /// A cross-reference pill was clicked: its `@label`.
    EditCrossRef(Range<usize>),
    /// A footnote mark (or a note's head) was clicked: its `[^label]`.
    EditFootnote(Range<usize>),
    /// A citation was clicked: its `[@…]`.
    EditCitation(Range<usize>),
    /// A button on a citation's hover card: for the source of `key`, cited at `locator`.
    CiteAction {
        key: String,
        locator: String,
        action: CiteAction,
    },
}

/// What a citation's hover card does for one of its sources.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CiteAction {
    /// Edit its reference.
    Edit,
    /// Add a reference for a key the references lack (or find it in Zotero).
    Add,
    /// Open the web page it links to.
    Website,
    /// Open the file it links to.
    File,
}

/// A reference as hovering a citation of it shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CiteInfo {
    /// "Smith & Doe 2021. The DNA of Peanuts. Nut Science 7."
    pub text: String,
    /// "From Zotero (My Library)", "Entered by hand".
    pub origin: String,
    pub website: bool,
    pub file: bool,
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
        KeyBinding::new("cmd-left", PreviousBlock, c),
        KeyBinding::new("cmd-right", NextBlock, c),
        KeyBinding::new("cmd-shift-left", SelectPreviousBlock, c),
        KeyBinding::new("cmd-shift-right", SelectNextBlock, c),
        KeyBinding::new("cmd-up", PreviousHeading, c),
        KeyBinding::new("cmd-down", NextHeading, c),
        KeyBinding::new("cmd-shift-up", SelectPreviousHeading, c),
        KeyBinding::new("cmd-shift-down", SelectNextHeading, c),
        KeyBinding::new("alt-up", MoveLineUp, c),
        KeyBinding::new("alt-down", MoveLineDown, c),
        KeyBinding::new("alt-shift-up", CopyLineUp, c),
        KeyBinding::new("alt-shift-down", CopyLineDown, c),
        KeyBinding::new("cmd-\\", ClearFormatting, c),
        KeyBinding::new("cmd-enter", InsertPageBreak, c),
        KeyBinding::new("home", MoveLineStart, c),
        KeyBinding::new("end", MoveLineEnd, c),
        KeyBinding::new("ctrl-a", MoveLineStart, c),
        KeyBinding::new("ctrl-e", MoveLineEnd, c),
        KeyBinding::new("shift-home", SelectLineStart, c),
        KeyBinding::new("shift-end", SelectLineEnd, c),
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
        KeyBinding::new("alt-cmd-4", Heading4, c),
        KeyBinding::new("alt-cmd-0", Paragraph, c),
        KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, c),
        KeyBinding::new("escape", Cancel, c),
        // Emacs-style keys, as CodeMirror's default keymap on macOS.
        KeyBinding::new("ctrl-b", MoveLeft, c),
        KeyBinding::new("ctrl-f", MoveRight, c),
        KeyBinding::new("ctrl-p", MoveUp, c),
        KeyBinding::new("ctrl-n", MoveDown, c),
        KeyBinding::new("ctrl-shift-b", SelectLeft, c),
        KeyBinding::new("ctrl-shift-f", SelectRight, c),
        KeyBinding::new("ctrl-shift-p", SelectUp, c),
        KeyBinding::new("ctrl-shift-n", SelectDown, c),
        KeyBinding::new("ctrl-shift-a", SelectLineStart, c),
        KeyBinding::new("ctrl-shift-e", SelectLineEnd, c),
        KeyBinding::new("ctrl-d", Delete, c),
        KeyBinding::new("ctrl-h", Backspace, c),
        KeyBinding::new("ctrl-alt-h", DeleteWordLeft, c),
        KeyBinding::new("ctrl-t", TransposeChars, c),
        KeyBinding::new("ctrl-o", SplitLine, c),
        KeyBinding::new("ctrl-v", PageDown, c),
        KeyBinding::new("alt-v", PageUp, c),
        KeyBinding::new("cmd-home", MoveDocStart, c),
        KeyBinding::new("cmd-end", MoveDocEnd, c),
        KeyBinding::new("ctrl-home", MoveDocStart, c),
        KeyBinding::new("ctrl-end", MoveDocEnd, c),
        KeyBinding::new("cmd-shift-home", SelectDocStart, c),
        KeyBinding::new("cmd-shift-end", SelectDocEnd, c),
        KeyBinding::new("ctrl-shift-home", SelectDocStart, c),
        KeyBinding::new("ctrl-shift-end", SelectDocEnd, c),
        KeyBinding::new("cmd-d", SelectNextOccurrence, c),
        // CodeMirror's defaults the old editor had. (⌥⌘\, indent selection, changed nothing in
        // Markdown there, so it isn't bound.)
        KeyBinding::new("cmd-u", UndoSelection, c),
        KeyBinding::new("cmd-shift-u", RedoSelection, c),
        KeyBinding::new("cmd-shift-\\", MatchingBracket, c),
        KeyBinding::new("ctrl-space", StartCompletion, c),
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
    /// The `/` menu's box, row height and first row shown, as last drawn.
    menu: Option<(gpui::Bounds<Pixels>, f32, usize)>,
    /// Widget buttons, as last drawn.
    hot: Vec<(gpui::Bounds<Pixels>, Hot)>,
    /// A citation's hover card as last drawn: its box, and the citation's line and range in it.
    card: Option<(gpui::Bounds<Pixels>, usize, Range<usize>)>,
    /// Each line's extras key (0 to work out again).
    extras: Vec<u64>,
}

/// A clipboard edit, which footnotes follow apart: a cut leaves its marks' notes for the
/// paste; a paste or drop renumbers the marks it brings.
#[derive(Clone, Copy, PartialEq)]
enum Clip {
    None,
    Cut,
    Paste,
}

pub struct Editor {
    focus: FocusHandle,
    text: String,
    lines: Vec<Line>,
    meta: (String, String, String),
    anchor: usize,
    head: usize,
    marked: Option<Range<usize>>,
    /// Find matches to paint (sorted byte ranges), set by the app's find bar.
    search: Vec<Range<usize>>,
    goal_x: Option<f32>,
    history: History,
    show_markdown: bool,
    base_dir: Option<PathBuf>,
    pictures: HashMap<String, Picture>,
    /// The clipboard edit being made, for footnotes.
    clip: Clip,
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
    popup: Option<Popup>,
    doc: Doc,
    math_renderer: Option<MathRenderer>,
    math_src: HashMap<(String, bool), Option<std::sync::Arc<gpui::Image>>>,
    math: HashMap<(String, bool), Picture>,
    cite_texts: HashMap<String, String>,
    cite_missing: HashSet<String>,
    ref_summaries: HashMap<String, CiteInfo>,
    /// The document syncs with Zotero: a missing source is found there, not entered.
    cite_zotero: bool,
    bib: Vec<(String, String, String, String)>,
    /// Misspelled words by line text (its hash).
    spell: HashMap<u64, Vec<Range<usize>>>,
    spell_on: bool,
    /// Folded quotes: where their first lines start.
    folds: Vec<usize>,
    drag: Option<Drag>,
    /// What's under the mouse (line, button, inline piece), to redraw when it changes.
    hover: u64,
    /// A mouse selection's unit (1 character, 2 word, 3 line) and what the click selected.
    select_unit: usize,
    select_origin: Range<usize>,
    /// Selected text dragged with the mouse: its range, and where it'd drop.
    text_drag: Option<(Range<usize>, Option<usize>)>,
    /// Where a plain click went down, until the mouse moves 4px (then it's a drag).
    press: Option<Point<Pixels>>,
    line_numbers: bool,
    /// "Make ## the top-level heading": the heading menu offers ## as Heading 1.
    top_level_h2: bool,
    /// A range highlighted for a moment after a jump, and when it began.
    flash: Option<(Range<usize>, std::time::Instant)>,
    /// Selections to go back (⌘U) and on (⇧⌘U) to; an edit clears them.
    sel_undo: Vec<(usize, usize)>,
    sel_redo: Vec<(usize, usize)>,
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
        let subs = vec![cx.on_blur(&focus, window, |e, _, cx| {
            e.selecting = false;
            cx.notify();
        })];
        let mut e = Editor {
            focus,
            text: String::new(),
            lines: Vec::new(),
            meta: Default::default(),
            anchor: 0,
            head: 0,
            marked: None,
            search: Vec::new(),
            goal_x: None,
            history: History::default(),
            show_markdown: false,
            base_dir: None,
            pictures: HashMap::new(),
            clip: Clip::None,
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
            popup: None,
            doc: Doc::default(),
            math_renderer: None,
            math_src: HashMap::new(),
            math: HashMap::new(),
            cite_texts: HashMap::new(),
            cite_missing: HashSet::new(),
            ref_summaries: HashMap::new(),
            cite_zotero: false,
            bib: Vec::new(),
            spell: HashMap::new(),
            // Not in tests: the system's dictionary would make them depend on the machine.
            spell_on: !cfg!(test),
            folds: Vec::new(),
            drag: None,
            hover: 0,
            select_unit: 1,
            select_origin: 0..0,
            text_drag: None,
            press: None,
            line_numbers: false,
            top_level_h2: false,
            flash: None,
            sel_undo: Vec::new(),
            sel_redo: Vec::new(),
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
        self.folds.clear();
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
        self.popup = None;
        self.folds.clear();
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

    /// The selection as anchor..head (reversed when the head is before the anchor).
    pub fn selection(&self) -> Range<usize> {
        self.anchor..self.head
    }

    /// Selects a byte range (start the anchor, end the head, either order) and scrolls it into view.
    pub fn select_range(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let a = self
            .text
            .floor_char_boundary(range.start.min(self.text.len()));
        let b = self
            .text
            .floor_char_boundary(range.end.min(self.text.len()));
        // Outside the focused section (a find match): focus on the match's section instead.
        if let Some(r) = self.section_bytes()
            && (a.min(b) < r.start || a.max(b) > r.end)
        {
            self.focus_section(Some(self.line_of(a.min(b))), cx);
            if self
                .section_bytes()
                .is_some_and(|r| a.min(b) < r.start || a.max(b) > r.end)
            {
                self.focus_section(None, cx);
            }
        }
        // Inside a folded quote (a find match): unfold it.
        for p in [a, b] {
            if let Some(r) = self.folded_run(self.line_of(p)) {
                self.toggle_fold(r.start.saturating_sub(1), cx);
            }
        }
        self.select(a, b, cx);
    }

    /// Paints these byte ranges (sorted) as find matches; empty clears them.
    pub fn set_search_highlights(&mut self, ranges: Vec<Range<usize>>, cx: &mut Context<Self>) {
        self.search = ranges;
        cx.notify();
    }

    /// Replaces a byte range with text as one undo step; the cursor goes after it.
    pub fn replace_range(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let r = self
            .text
            .floor_char_boundary(range.start.min(self.text.len()))
            ..self
                .text
                .floor_char_boundary(range.end.min(self.text.len()));
        let p = r.start + text.len();
        self.edit(
            vec![(r, text.to_string())],
            Some((p, p)),
            EditKind::Other,
            cx,
        );
    }

    /// Deletes a byte range (as ⌘⌫ would have, once the app confirmed it).
    pub fn delete_range(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let s = range.start;
        self.edit(
            vec![(range, String::new())],
            Some((s, s)),
            EditKind::Other,
            cx,
        );
    }

    /// Inserts a `/` menu item (an id of `SLASH_ITEMS`) at the cursor; for the ones the app
    /// does, emits `SlashCommand` and returns false.
    pub fn insert_item(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(&(id, _)) = SLASH_ITEMS.iter().find(|x| x.0 == id) else {
            return false;
        };
        match id {
            "table" => {
                let cells = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
                let rows = [cells("Column 1", "Column 2"), cells("", ""), cells("", "")];
                self.insert_block(|_| insert::write_table(&rows), None, cx);
            }
            "equation" => self.insert_block(|_| "$$\n\n$$".into(), Some(3), cx),
            "codeBlock" => self.insert_block(|_| "```\n\n```".into(), Some(4), cx),
            "divider" => {
                // `***` where `---` would make front matter of the text above it.
                let opened = self.lines[0].kind != Kind::Meta && self.line_text(0) == "---";
                self.insert_block(
                    |start| if start == 0 || opened { "***" } else { "---" }.into(),
                    None,
                    cx,
                );
            }
            "pageBreak" => self.insert_page_break(cx),
            "toc" => self.insert_block(|_| "[TOC]".into(), None, cx),
            "lorem" => self.insert_lorem(cx),
            "quote" => self.set_block_style(BlockStyle::Quote, cx),
            _ if id.starts_with("callout-") => self.set_callout(&id["callout-".len()..], cx),
            _ => {
                cx.emit(EditorEvent::SlashCommand(id));
                return false;
            }
        }
        true
    }

    /// The sample text (`LOREM`) at the cursor, its pictures stored in the document's folder.
    pub fn insert_lorem(&mut self, cx: &mut Context<Self>) {
        if let Some(dir) = &self.base_dir {
            let images = dir.join("images");
            // shortcut: a failed write leaves a "Picture not found" card, no error shown.
            if std::fs::create_dir_all(&images).is_ok() {
                for (name, svg) in insert::LOREM_PICTURES {
                    let p = images.join(name);
                    if !p.exists() {
                        std::fs::write(p, svg).ok();
                    }
                }
            }
        }
        self.insert_block(|_| LOREM.into(), None, cx);
    }

    /// Stores pictures (file name, bytes) in `<base_dir>/images/` and inserts a figure for
    /// each, as paragraphs of their own; without a folder, emits `NeedsFolder`.
    pub fn insert_pictures(&mut self, pictures: Vec<(String, Vec<u8>)>, cx: &mut Context<Self>) {
        if pictures.is_empty() {
            return;
        }
        let Some(dir) = self.base_dir.clone() else {
            cx.emit(EditorEvent::NeedsFolder);
            return;
        };
        let figures: Vec<String> = pictures
            .iter()
            .filter_map(|(name, bytes)| store_image(&dir, name, bytes).ok())
            .map(|src| format!("![]({src}){{width=70%}}"))
            .collect();
        let Some(last) = figures.last().cloned() else {
            return;
        };
        self.insert_block(|_| figures.join("\n\n"), None, cx);
        // Like the old addFigure: the figure dialog opens for a caption (on the last one).
        let end = (self.head + last.len()).min(self.text.len());
        if let Some(start) = self.text.get(..end).and_then(|t| t.rfind(&last)) {
            cx.emit(EditorEvent::EditFigure(start..start + last.len()));
        }
    }

    /// Pictures from image files on disk (dropped or pasted ones); other files are passed over.
    pub fn insert_picture_files(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let pictures = paths
            .iter()
            .filter(|p| is_image_name(&p.to_string_lossy()))
            .filter_map(|p| {
                let name = p.file_name()?.to_string_lossy().into_owned();
                Some((name, std::fs::read(p).ok()?))
            })
            .collect();
        self.insert_pictures(pictures, cx);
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

    /// Moves every heading `delta` levels (+1: `#` → `##`) outside front matter and code, as one
    /// step; false, and nothing changed, if one would go past `#` or `######`.
    pub fn shift_heading_levels(&mut self, delta: i8, cx: &mut Context<Self>) -> bool {
        let mut headings = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            if matches!(line.kind, Kind::Meta | Kind::Fence | Kind::Code) {
                continue;
            }
            let text = self.line_text(i);
            let ws = text.len() - text.trim_start_matches(' ').len();
            if ws > 3 {
                continue;
            }
            let rest = &text[ws..];
            let n = rest.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&n) && matches!(rest.as_bytes().get(n), Some(b' ' | b'\t')) {
                headings.push((line.start + ws, n as i8));
            }
        }
        if delta == 0
            || headings.is_empty()
            || headings
                .iter()
                .any(|&(_, n)| !(1..=6).contains(&(n + delta)))
        {
            return false;
        }
        let changes = headings
            .into_iter()
            .map(|(p, _)| {
                if delta > 0 {
                    (p..p, "#".repeat(delta as usize))
                } else {
                    (p..p + delta.unsigned_abs() as usize, String::new())
                }
            })
            .collect();
        self.edit(changes, None, EditKind::Other, cx);
        true
    }

    /// ⌥↑/⌥↓: moves the lines the selection touches past the line above or below.
    pub fn move_lines(&mut self, down: bool, cx: &mut Context<Self>) {
        let (l0, l1) = self.sel_lines();
        let (a, b) = (self.lines[l0].start, self.lines[l1].end);
        let block = &self.text[a..b];
        let (r, new, shift) = if down {
            let Some(next) = self.lines.get(l1 + 1) else {
                return;
            };
            let other = &self.text[next.start..next.end];
            (
                a..next.end,
                format!("{other}\n{block}"),
                other.len() as isize + 1,
            )
        } else {
            if l0 == 0 {
                return;
            }
            let other = self.line_text(l0 - 1);
            let start = self.lines[l0 - 1].start;
            (
                start..b,
                format!("{block}\n{other}"),
                -(other.len() as isize + 1),
            )
        };
        let m = |p: usize| (p as isize + shift) as usize;
        let sel = (m(self.anchor), m(self.head));
        self.edit(vec![(r, new)], Some(sel), EditKind::Other, cx);
    }

    /// ⇧⌥↑/⇧⌥↓: copies the lines the selection touches above or below them; the selection
    /// goes with the copy.
    pub fn copy_lines(&mut self, down: bool, cx: &mut Context<Self>) {
        let (l0, l1) = self.sel_lines();
        let (a, b) = (self.lines[l0].start, self.lines[l1].end);
        let block = &self.text[a..b];
        let (change, shift) = if down {
            ((b..b, format!("\n{block}")), block.len() + 1)
        } else {
            ((a..a, format!("{block}\n")), 0)
        };
        let sel = (self.anchor + shift, self.head + shift);
        self.edit(vec![change], Some(sel), EditKind::Other, cx);
    }

    /// ⌘↩: `\pagebreak` in a paragraph of its own at the cursor.
    pub fn insert_page_break(&mut self, cx: &mut Context<Self>) {
        self.insert_block(|_| "\\pagebreak".into(), None, cx);
    }

    /// Puts text (given where it starts) in a paragraph of its own at the cursor, blank lines
    /// around it; not into front matter, a code block, an equation or a table (after it).
    /// The cursor goes `cursor` bytes into it, else after it.
    fn insert_block(
        &mut self,
        text: impl FnOnce(usize) -> String,
        cursor: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let mut l = self.line_of(self.head);
        let mut pos = self.head;
        if self.lines[l].kind == Kind::Meta {
            while l + 1 < self.lines.len() && self.lines[l + 1].kind == Kind::Meta {
                l += 1;
            }
            pos = self.lines[l].end;
        } else if let Some(b) = self.block_at(l)
            && matches!(
                b.block,
                items::Block::Code | items::Block::Math | items::Block::Table { .. }
            )
        {
            l = b.lines.end - 1;
            pos = self.lines[l].end;
        }
        let line = &self.lines[l];
        let (from, to) = if self.line_text(l).trim().is_empty() {
            (line.start, line.end)
        } else {
            (pos, pos)
        };
        let before = &self.text[..from];
        let after = &self.text[to..];
        let lead = if from == 0 || before.ends_with("\n\n") {
            ""
        } else if before.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        let trail = if to >= self.text.len() {
            "\n"
        } else if after.starts_with("\n\n") {
            ""
        } else if after.starts_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        let start = from + lead.len();
        let text = text(start);
        let p = start + cursor.unwrap_or(text.len());
        let insert = format!("{lead}{text}{trail}");
        self.edit(vec![(from..to, insert)], Some((p, p)), EditKind::Other, cx);
    }

    /// ⌘←/⌘→: to the start of the block (paragraph, heading, quote, list item, code block…)
    /// before the cursor, or the end of the one after it; `extend` grows the selection.
    pub fn jump_block(&mut self, forward: bool, extend: bool, cx: &mut Context<Self>) {
        let mut l = self.line_of(self.head);
        let to = loop {
            if !matches!(self.lines[l].kind, Kind::Blank | Kind::Meta) {
                if let Some(b) = self.block_at(l) {
                    l = if forward {
                        b.lines.end - 1
                    } else {
                        b.lines.start
                    };
                } else if forward {
                    if matches!(
                        self.lines[l].kind,
                        Kind::Para | Kind::Bullet | Kind::Ordered
                    ) {
                        while l + 1 < self.lines.len()
                            && self.lines[l + 1].kind == Kind::Para
                            && self.doc.block_of[l + 1].is_none()
                        {
                            l += 1;
                        }
                    }
                } else {
                    while l > 0
                        && self.lines[l].kind == Kind::Para
                        && matches!(
                            self.lines[l - 1].kind,
                            Kind::Para | Kind::Bullet | Kind::Ordered
                        )
                        && self.doc.block_of[l - 1].is_none()
                    {
                        l -= 1;
                    }
                }
                if forward {
                    let end = if !self.show_markdown
                        && self.lines[l].kind == Kind::Fence
                        && l > 0
                        && self.lines[l - 1].kind == Kind::Code
                    {
                        self.lines[l - 1].end
                    } else {
                        self.lines[l].end
                    };
                    if end > self.head {
                        break end;
                    }
                } else {
                    let start = self.settled(l);
                    if start < self.head {
                        break start;
                    }
                }
            }
            if forward {
                l += 1;
                if l == self.lines.len() {
                    break self.text.len();
                }
            } else if l == 0 {
                break self.settled(self.body_line());
            } else {
                l -= 1;
            }
        };
        self.move_to(to, extend, cx);
    }

    /// ⌘↑/⌘↓: to the start of the heading before or after the cursor, or the document's
    /// start or end; `extend` grows the selection.
    pub fn jump_heading(&mut self, forward: bool, extend: bool, cx: &mut Context<Self>) {
        let line = self.line_of(self.head);
        let heading = |l: usize| matches!(self.lines[l].kind, Kind::Heading(_));
        let to = if forward {
            (line..self.lines.len())
                .find(|&l| heading(l) && self.settled(l) > self.head)
                .map_or(self.text.len(), |l| self.settled(l))
        } else {
            (0..=line)
                .rev()
                .find(|&l| heading(l) && self.settled(l) < self.head)
                .map_or_else(|| self.settled(self.body_line()), |l| self.settled(l))
        };
        self.move_to(to, extend, cx);
    }

    /// ⌘Home/⌘End: to the start of the text (past the front matter) or the end.
    fn doc_edge(&mut self, end: bool, extend: bool, cx: &mut Context<Self>) {
        let to = if end {
            self.text.len()
        } else {
            self.settled(self.body_line())
        };
        self.move_to(to, extend, cx);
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

    /// Replaces the selection with text; next to a figure, table, equation, page break or
    /// table of contents, in a paragraph of its own.
    pub fn insert_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.replace("\r\n", "\n");
        let sel = self.guard(self.sel());
        if let Some((r, text, p)) = self.beside_widget(&sel, &text) {
            return self.edit(vec![(r, text)], Some((p, p)), EditKind::Other, cx);
        }
        self.replace_tidy(sel, text, EditKind::Other, cx);
    }

    /// Replaces r with text, as `tidy` has it; where the cursor ends up, if anything changed.
    fn replace_tidy(
        &mut self,
        r: Range<usize>,
        text: String,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        let mut ranges = self.tidy(r, text.is_empty()).into_iter();
        // None for a selection all inside lines drawn whole: they change by their dialogs.
        let first = ranges.next()?;
        let p = first.start + text.len();
        let changes = std::iter::once((first, text))
            .chain(ranges.map(|r| (r, String::new())))
            .collect();
        self.edit(changes, Some((p, p)), kind, cx);
        Some(p)
    }

    /// The lines drawn whole as something else that line l is in (the front matter's card, a
    /// widget, a rule or page break), while the Markdown's hidden: the cursor goes past them.
    fn whole(&self, l: usize) -> Option<Range<usize>> {
        // A folded quote's hidden lines have no height: a cursor there can't be seen.
        if let Some(r) = self.folded_run(l) {
            return Some(r);
        }
        if self.show_markdown {
            return None;
        }
        match self.lines[l].kind {
            Kind::Meta => Some(0..self.body_line()),
            Kind::Rule => Some(l..l + 1),
            _ => self
                .block_at(l)
                .filter(|b| widgets::widget(&b.block) || b.block == items::Block::PageBreak)
                .map(|b| b.lines.clone()),
        }
    }

    /// The run of folded lines (a folded quote's, past its first line) that line l is in.
    fn folded_run(&self, l: usize) -> Option<Range<usize>> {
        let f = &self.doc.folded;
        if !f.get(l).copied().unwrap_or(false) {
            return None;
        }
        let start = (0..l).rev().find(|&i| !f[i]).map_or(0, |i| i + 1);
        let end = (l..f.len()).find(|&i| !f[i]).unwrap_or(f.len());
        Some(start..end)
    }

    /// p, or if it's in lines drawn whole, past them the way it went (at the document's
    /// edge, the block's edge, where typing goes beside it; never into the front matter).
    fn past_whole(&self, p: usize, forward: bool) -> usize {
        let Some(ls) = self.whole(self.line_of(p)) else {
            return p;
        };
        if forward || (ls.start == 0 && self.lines[0].kind == Kind::Meta) {
            match self.lines.get(ls.end) {
                Some(next) => self.past_whole(next.start, true),
                None => self.lines[ls.end - 1].end,
            }
        } else if ls.start > 0 {
            self.past_whole(self.lines[ls.start - 1].end, false)
        } else {
            0
        }
    }

    /// Line l's pieces while its Markdown's hidden (line-relative): the marks it hides
    /// (`**`, a link's `](url)`), its styled spans, and the pieces drawn as other text.
    fn pieces(&self, l: usize) -> (Vec<Range<usize>>, Vec<md::Span>, Vec<Range<usize>>) {
        let kind = self.lines[l].kind;
        if self.show_markdown || !widgets::prose(kind) {
            return Default::default();
        }
        // As layout::shape hides them.
        let text = self.line_text(l);
        let pre = md::prefix_len(text, kind);
        let end = match kind {
            Kind::Heading(_) => md::heading_end(text).max(pre),
            _ => text.len(),
        };
        let (segs, spans) = md::inline(text, pre..end);
        let mut marks: Vec<_> = segs
            .into_iter()
            .filter(|s| s.flags & md::MARK != 0)
            .map(|s| s.range)
            .collect();
        if pre > 0 && kind != Kind::Ordered {
            marks.insert(0, 0..pre);
        }
        if end < text.len() {
            marks.push(end..text.len());
        }
        let subs = self.extras(l).subs.into_iter().map(|s| s.range).collect();
        (marks, spans, subs)
    }

    /// What deleting (or typing over) r takes while the Markdown's hidden: styled text whole
    /// with its marks (when deleting), a piece drawn as other text whole, but never one mark
    /// of a pair or part of the lines drawn whole. In order; none if nothing's left.
    fn tidy(&self, mut r: Range<usize>, deleting: bool) -> Vec<Range<usize>> {
        if self.show_markdown || r.is_empty() {
            return vec![r];
        }
        for l in [self.line_of(r.start), self.line_of(r.end)] {
            if let Some(ls) = self.whole(l) {
                let b = self.lines[ls.start].start..self.lines[ls.end - 1].end;
                if b.start < r.end && r.start < b.end && !(r.start <= b.start && b.end <= r.end) {
                    if r.start >= b.start {
                        r.start = b.end.min(r.end);
                    } else {
                        r.end = b.start;
                    }
                }
            }
        }
        if r.is_empty() {
            return Vec::new();
        }
        // Lines between the ends are taken whole, spans and all.
        let (first, last) = (self.line_of(r.start), self.line_of(r.end));
        let mut spans = Vec::new();
        for l in if first == last {
            vec![first]
        } else {
            vec![first, last]
        } {
            let at = self.lines[l].start;
            let (_, sp, subs) = self.pieces(l);
            for s in subs {
                if at + s.start < r.end && r.start < at + s.end {
                    r = r.start.min(at + s.start)..r.end.max(at + s.end);
                }
            }
            spans.extend(sp.into_iter().map(|s| {
                let o = at + s.outer.start..at + s.outer.end;
                (o.start + s.open..o.end - s.close, o)
            }));
        }
        let within = |a: &Range<usize>, r: &Range<usize>| r.start <= a.start && a.end <= r.end;
        // Deleting a span's whole text takes its marks (and so on out, for nested spans).
        while deleting
            && let Some((_, o)) = spans.iter().find(|(i, o)| {
                within(i, &r) && !within(o, &r) && o.start < r.end && r.start < o.end
            })
        {
            r = r.start.min(o.start)..r.end.max(o.end);
        }
        // Marks of spans only partly in r stay.
        let mut keep: Vec<Range<usize>> = spans
            .iter()
            .filter(|(_, o)| !within(o, &r))
            .flat_map(|(i, o)| [o.start..i.start, i.end..o.end])
            .map(|m| m.start.max(r.start)..m.end.min(r.end))
            .filter(|m| m.start < m.end)
            .collect();
        keep.sort_by_key(|m| m.start);
        let mut out = Vec::new();
        let mut at = r.start;
        for m in keep {
            if m.start > at {
                out.push(at..m.start);
            }
            at = at.max(m.end);
        }
        if at < r.end {
            out.push(at..r.end);
        }
        out
    }

    /// Keep a blank line between newly inserted prose and each neighboring widget.
    fn beside_widget(&self, r: &Range<usize>, text: &str) -> Option<(Range<usize>, String, usize)> {
        if !r.is_empty() || text.is_empty() || self.show_markdown {
            return None;
        }
        let l = self.line_of(r.start);
        let line = &self.lines[l];
        let widget = |i| {
            self.block_at(i)
                .filter(|b| widgets::widget(&b.block) || b.block == items::Block::PageBreak)
        };
        if line.kind == Kind::Blank && self.doc.block_of[l].is_none() {
            let above = l > 0 && widget(l - 1).is_some();
            let below = widget(l + 1).is_some();
            if !above && !below {
                return None;
            }
            let lead = if above { "\n" } else { "" };
            let trail = if below { "\n" } else { "" };
            let p = line.start + lead.len() + text.len();
            return Some((line.start..line.end, format!("{lead}{text}{trail}"), p));
        }
        let b = widget(l)?;
        if line.kind == Kind::Table && text.contains('|') {
            return None;
        }
        if l + 1 == b.lines.end && r.start == line.end {
            Some((r.clone(), format!("\n\n{text}"), r.start + 2 + text.len()))
        } else if l == b.lines.start && r.start == line.start {
            Some((r.clone(), format!("{text}\n\n"), r.start + text.len()))
        } else {
            None
        }
    }

    /// Runs `f`'s edits as one undo step.
    fn transact(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Self, &mut Context<Self>)) {
        let n = self.history.undo_len();
        let old = self.text.clone();
        let before = (self.anchor, self.head);
        f(self, cx);
        // shortcut: past History's step limit the steps stay apart.
        if self.history.undo_len() <= n + 1 {
            return;
        }
        let new = &self.text;
        let mut p = old
            .bytes()
            .zip(new.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        while !old.is_char_boundary(p) {
            p -= 1;
        }
        let max = old.len().min(new.len()) - p;
        let mut s = old
            .bytes()
            .rev()
            .zip(new.bytes().rev())
            .take(max)
            .take_while(|(a, b)| a == b)
            .count();
        while !old.is_char_boundary(old.len() - s) {
            s -= 1;
        }
        let change = Change {
            start: p,
            old: old[p..old.len() - s].to_string(),
            new: new[p..new.len() - s].to_string(),
        };
        self.history
            .squash(n, change, before, (self.anchor, self.head));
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
        self.edit(
            vec![(a..b, String::new())],
            Some((p, p)),
            EditKind::Other,
            cx,
        );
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
        cx.emit(EditorEvent::SectionFocused);
        cx.notify();
    }

    pub fn section_focused(&self) -> bool {
        self.section.is_some()
    }

    /// The focused section's lines (0-based), while focused on one.
    pub fn focused_lines(&self) -> Option<Range<usize>> {
        self.section.clone()
    }

    /// View → Markdown: all marks shown, in mono.
    pub fn set_show_markdown(&mut self, show: bool, cx: &mut Context<Self>) {
        if show != self.show_markdown {
            self.show_markdown = show;
            self.autoscroll = true;
            cx.notify();
        }
    }

    /// Shows or hides line numbers in the gutter.
    pub fn set_line_numbers(&mut self, on: bool, cx: &mut Context<Self>) {
        self.line_numbers = on;
        cx.notify();
    }

    pub fn line_numbers(&self) -> bool {
        self.line_numbers
    }

    /// The Auto Format setting "Make ## the top-level heading", for the heading level menu.
    pub fn set_top_level_h2(&mut self, on: bool) {
        self.top_level_h2 = on;
    }

    /// Highlights 0-based line `line` for a moment (after a jump to it).
    pub fn flash_line(&mut self, line: usize, cx: &mut Context<Self>) {
        if let Some(l) = self.lines.get(line) {
            self.flash = Some((l.start..l.end, std::time::Instant::now()));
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

    /// The lines the selection touches (not the last if it only reaches that line's start).
    fn sel_lines(&self) -> (usize, usize) {
        let sel = self.sel();
        let l0 = self.line_of(sel.start);
        let l1 = self.line_of(sel.end);
        if l1 > l0 && sel.end == self.lines[l1].start {
            (l0, l1 - 1)
        } else {
            (l0, l1)
        }
    }

    /// The first line after the front matter.
    fn body_line(&self) -> usize {
        self.lines
            .iter()
            .position(|l| l.kind != Kind::Meta)
            .unwrap_or(self.lines.len() - 1)
    }

    /// Where a cursor put at line l's start settles: past its hidden marks (and off a code
    /// fence), unless the Markdown shows.
    fn settled(&self, l: usize) -> usize {
        let line = &self.lines[l];
        if self.show_markdown {
            line.start
        } else if line.kind == Kind::Fence && l + 1 < self.lines.len() {
            self.lines[l + 1].start
        } else {
            line.start + md::prefix_len(self.line_text(l), line.kind)
        }
    }

    fn is_page_break(&self, l: usize) -> bool {
        self.lines[l].kind == Kind::Para && md::is_page_break(self.line_text(l))
    }

    /// A line deleted whole by ⌫ after it or ⌦ before it: a page break or table of contents.
    fn is_atomic(&self, l: usize) -> bool {
        self.is_page_break(l)
            || (self.lines[l].kind == Kind::Para && items::toc(self.line_text(l)).is_some())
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

    /// Out of sight: outside the focused section, or folded away.
    fn hidden(&self, l: usize) -> bool {
        self.section.as_ref().is_some_and(|s| !s.contains(&l))
            || self.doc.folded.get(l).copied().unwrap_or(false)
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

    /// A typed or deleted range cut back out of the front matter while it shows as its card
    /// (the Properties dialog is the way to change it).
    fn guard(&self, r: Range<usize>) -> Range<usize> {
        let body = self.body_line();
        if self.show_markdown
            || self.lines[0].kind != Kind::Meta
            || self.lines[body].kind == Kind::Meta
            || self.lines[self.line_of(self.head)].kind == Kind::Meta
        {
            return r;
        }
        let end = self.lines[body].start;
        r.start.max(end)..r.end.max(end)
    }

    fn rebuild(&mut self) {
        let strs: Vec<&str> = self.text.split('\n').collect();
        let mut kinds = md::kinds(&strs);
        let tree = items::read(&self.text, &kinds);
        items::refine(&self.text, &tree, &mut kinds);
        let meta_len = kinds.iter().take_while(|&&k| k == Kind::Meta).count();
        let meta_hash = hash(&strs[..meta_len]);
        self.meta = md::meta_fields(&strs[..meta_len]);
        let (mut start, mut u16) = (0, 0);
        let lines = strs
            .iter()
            .zip(kinds.iter().copied())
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
        self.doc = widgets::scan(&self.text, &strs, &kinds, &self.lines, &self.folds, &tree);
        // Folds stay only on quotes' first lines.
        let doc = &self.doc;
        let lines = &self.lines;
        self.folds.retain(|&f| {
            let l = lines.partition_point(|x| x.start <= f).saturating_sub(1);
            lines[l].start == f && l + 1 < lines.len() && doc.folded[l + 1]
        });
        self.invalidate();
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
        let mut applied = Vec::with_capacity(changes.len());
        let mut delta = 0isize;
        for (r, s) in changes {
            applied.push(Change {
                start: (r.start as isize + delta) as usize,
                old: self.text[r.clone()].to_string(),
                new: s.clone(),
            });
            delta += s.len() as isize - r.len() as isize;
        }
        if let [(r, s)] = changes {
            self.text.replace_range(r.clone(), s);
        } else {
            let mut out = String::with_capacity(self.text.len().saturating_add_signed(delta));
            let mut prev = 0;
            for (r, s) in changes {
                out.push_str(&self.text[prev..r.start]);
                out.push_str(s);
                prev = r.end;
            }
            out.push_str(&self.text[prev..]);
            self.text = out;
        }
        if let Some(at) = self.focus_at {
            self.focus_at = Some(Self::map_offset(at, changes));
        }
        for f in &mut self.folds {
            *f = Self::map_offset(*f, changes);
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
    /// Typing in a figure's, table's or equation's label takes the references to it along, in
    /// the same step (the app's dialogs do so themselves).
    fn edit(
        &mut self,
        changes: Vec<(Range<usize>, String)>,
        sel: Option<(usize, usize)>,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        let touches_item = |e: &Self| {
            e.doc.items.iter().any(|i| {
                let r = e.lines[i.lines.start].start..e.lines[i.lines.end - 1].end;
                changes
                    .iter()
                    .any(|(c, _)| c.start <= r.end && r.start <= c.end)
            })
        };
        if kind == EditKind::Other || !touches_item(self) {
            return self.edit_notes(changes, sel, kind, cx);
        }
        let before: Vec<_> = self
            .doc
            .items
            .iter()
            .map(|i| (i.kind, i.label.clone()))
            .collect();
        self.transact(cx, |e, cx| {
            e.edit_notes(changes, sel, kind, cx);
            let follow = items::follow_labels(&before, &e.doc.items, &e.text);
            e.edit_raw(follow, None, EditKind::Other, cx);
        });
    }

    /// `edit`, keeping numbered footnotes numbered 1, 2, 3… in order and the notes together
    /// at the end, in the same step: deleting a mark whole deletes its note too, unless
    /// another mark shares it, and pasting or dropping text with marks renumbers them.
    /// Cutting leaves the note, for the mark to be pasted back. A note written elsewhere
    /// moves to the end at the next typing, deleting or pasting outside it.
    fn edit_notes(
        &mut self,
        changes: Vec<(Range<usize>, String)>,
        sel: Option<(usize, usize)>,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        let paste = self.clip == Clip::Paste;
        let follow = paste
            || matches!(
                kind,
                EditKind::Typing | EditKind::DeleteBack | EditKind::DeleteForward
            );
        let mut gone: HashSet<String> = if self.clip == Clip::Cut {
            HashSet::new()
        } else {
            self.doc
                .notes
                .marks
                .iter()
                .filter(|(m, _, _)| {
                    changes
                        .iter()
                        .any(|(r, _)| r.start <= m.start && m.end <= r.end && !r.is_empty())
                })
                .map(|(_, l, _)| l.clone())
                .collect()
        };
        let notes_after =
            !self.doc.notes.notes.is_empty() || changes.iter().any(|(_, s)| s.contains("[^"));
        if gone.is_empty() && !(follow && notes_after) {
            return self.edit_raw(changes, sel, kind, cx);
        }
        self.transact(cx, |e, cx| {
            e.edit_raw(changes, sel, kind, cx);
            for (_, label, _) in &e.doc.notes.marks {
                gone.remove(label);
            }
            if paste || !gone.is_empty() {
                // Each note going takes the blank lines after it (or, at the end, before it).
                let text = &e.text;
                let mut cuts: Vec<(Range<usize>, String)> = Vec::new();
                for n in e.doc.notes.notes.iter().filter(|n| gone.contains(&n.label)) {
                    let mut r = n.range.clone();
                    r.end = text.len() - text[r.end..].trim_start().len();
                    match cuts.last_mut() {
                        Some(last) if r.start <= last.0.end => last.0.end = last.0.end.max(r.end),
                        _ => cuts.push((r, String::new())),
                    }
                }
                if let Some(last) = cuts.last_mut()
                    && last.0.end == text.len()
                {
                    last.0.start = text[..last.0.start].trim_end().len();
                }
                e.edit_raw(cuts, None, EditKind::Other, cx);
                let renumber = items::renumber(&e.doc.notes);
                e.edit_raw(renumber, None, EditKind::Other, cx);
            }
            if follow {
                let gather = items::gather(&e.text, Some(e.head), &e.doc.notes);
                e.edit_raw(gather, None, EditKind::Other, cx);
            }
        });
    }

    /// Runs `f` as a cut or paste, for footnotes.
    fn with_clip(&mut self, clip: Clip, f: impl FnOnce(&mut Self)) {
        self.clip = clip;
        f(self);
        self.clip = Clip::None;
    }

    fn edit_raw(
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
        self.flash = None;
        self.anchor = self.clamp(anchor.min(self.text.len()));
        self.head = self.clamp(head.min(self.text.len()));
        self.goal_x = None;
        self.autoscroll = true;
        self.check_popup(true);
        self.sel_undo.clear();
        self.sel_redo.clear();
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
            // A mouse drag is one step, from where it started.
            if !self.selecting {
                self.sel_undo.push((self.anchor, self.head));
                self.sel_redo.clear();
            }
            self.anchor = anchor;
            self.head = head;
            self.check_popup(false);
            cx.emit(EditorEvent::SelectionChanged);
        }
        self.reset_blink(cx);
        cx.notify();
    }

    fn move_to(&mut self, offset: usize, extend: bool, cx: &mut Context<Self>) {
        let offset = if extend {
            offset
        } else {
            self.past_whole(offset, offset >= self.head)
        };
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

    /// The offset a character before p: past the hidden marks before it, and a piece drawn
    /// as other text whole.
    fn prev_boundary(&self, p: usize) -> usize {
        let l = self.line_of(p);
        let start = self.lines[l].start;
        let (marks, _, subs) = self.pieces(l);
        let mut c = p - start;
        while let Some(m) = marks.iter().find(|m| m.end == c && !m.is_empty()) {
            c = m.start;
        }
        if c == 0 {
            return start.saturating_sub(1);
        }
        let b = self.text[start..start + c]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i);
        start
            + subs
                .iter()
                .find(|s| s.start < c && c <= s.end)
                .map_or(b, |s| s.start)
    }

    /// The offset a character after p: past the hidden marks after it, and a piece drawn as
    /// other text whole.
    fn next_boundary(&self, p: usize) -> usize {
        let l = self.line_of(p);
        let line = &self.lines[l];
        let (marks, _, subs) = self.pieces(l);
        let mut c = p - line.start;
        while let Some(m) = marks.iter().find(|m| m.start == c && !m.is_empty()) {
            c = m.end;
        }
        let p = line.start + c;
        if p >= line.end {
            return (p + 1).min(self.text.len());
        }
        let n = self.text[p..line.end]
            .graphemes(true)
            .next()
            .map_or(1, str::len);
        line.start
            + subs
                .iter()
                .find(|s| s.start <= c && c < s.end)
                .map_or(c + n, |s| s.end)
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
    /// A picture line's file, as the document reads it (escapes and entities undone).
    fn picture_url(&self, l: usize) -> Option<std::borrow::Cow<'_, str>> {
        let text = self.line_text(l);
        md::image_line(text).map(|(_, url, _)| md::image_src(&text[url]))
    }

    /// The files of a line of pictures (a grid's row), as `picture_url`.
    fn picture_urls(&self, l: usize) -> Vec<std::borrow::Cow<'_, str>> {
        let text = self.line_text(l);
        md::pictures(text).map_or(Vec::new(), |(paths, _)| {
            paths.into_iter().map(|p| md::image_src(&text[p])).collect()
        })
    }

    fn key(&mut self, l: usize) -> u64 {
        let extras = self.extras_key(l);
        let line = &self.lines[l];
        let hidden = self.hidden(l);
        let picture = match line.kind {
            Kind::Image if !self.show_markdown => self
                .picture_url(l)
                .and_then(|u| self.pictures.get(&*u))
                .map_or(0, Picture::key),
            _ => 0,
        };
        hash((
            line.hash,
            self.show_markdown,
            self.view.width.to_bits(),
            picture,
            hidden,
            extras,
        ))
    }

    /// Line l's layout, shaped now if the cache doesn't have it.
    fn shaped(&mut self, l: usize, window: &Window) -> Rc<Shaped> {
        let key = self.key(l);
        let shaped = match self.view.cache.get(&key) {
            Some(s) => s.clone(),
            None if self.hidden(l) => {
                let s = Rc::new(layout::hidden());
                self.view.cache.insert(key, s.clone());
                s
            }
            None => {
                let extras = self.extras(l);
                let line = &self.lines[l];
                let input = layout::Input {
                    text: &self.text[line.start..line.end],
                    kind: line.kind,
                    show_markdown: self.show_markdown,
                    width: self.view.width,
                    meta: (l == 0 && line.kind == Kind::Meta).then(|| self.meta.clone()),
                    picture: self
                        .picture_url(l)
                        .and_then(|u| self.pictures.get(&*u))
                        .cloned(),
                    block: extras.block,
                    subs: extras.subs,
                    spell: extras.spell,
                    tint: extras.tint,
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
        // Read focus from the window on every draw rather than tracking focus/blur events: a
        // missed event left a stale flag, and the cursor hidden while typing still worked.
        let focused = self.focus.is_focused(window) && window.is_window_active();
        if focused != self.focused {
            self.focused = focused;
            if focused {
                self.reset_blink(cx);
            } else {
                self.blink_epoch += 1;
            }
        }
        let w = bounds.size.width.as_f32();
        let column = w.min(MAX_WIDTH);
        self.view.bounds = bounds;
        self.view.text_x = bounds.left().as_f32() + (w - column) / 2. + SIDE_PAD;
        self.view.width = (column - 2. * SIDE_PAD).max(80.);
        let vh = self.viewport();

        if !self.show_markdown {
            self.load_pictures(window, cx);
            self.load_math(window, cx);
        }

        // Heights of lines whose layout is cached; the rest keep their estimates.
        let mut stale = Vec::new();
        for l in 0..self.lines.len() {
            let key = self.key(l);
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
                let p = self.offset_at(self.mouse, window);
                (self.anchor, self.head) = self.drag_selection(p);
                window.request_animation_frame();
            }
        }
        self.drag_autoscroll(window, cx);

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

        // Spelling, a few visible lines a frame.
        if !self.show_markdown {
            let y0 = self.scroll_y();
            let first = line_at(&self.view.tops, y0.max(0.));
            let last = line_at(&self.view.tops, y0 + vh) + 1;
            if self.check_spelling(first..last.min(self.lines.len())) {
                window.request_animation_frame();
            }
        }

        // Firm up some off-screen heights each frame.
        stale.retain(|&l| self.view.keys[l] != self.key(l));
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
            let urls: Vec<String> = self
                .picture_urls(l)
                .into_iter()
                .filter(|u| {
                    !matches!(
                        self.pictures.get(&**u),
                        Some(Picture::Ready(_) | Picture::Failed)
                    )
                })
                .map(|u| u.into_owned())
                .collect();
            for url in urls {
                let path = match &self.base_dir {
                    Some(dir) => dir.join(&url),
                    None => PathBuf::from(&url),
                };
                let picture =
                    match window.use_asset::<ImgResourceLoader>(&Resource::Path(path.into()), cx) {
                        None => Picture::Loading,
                        Some(Ok(img)) => Picture::Ready(img),
                        Some(Err(_)) => Picture::Failed,
                    };
                let new_key = picture.key();
                let old = self.pictures.insert(url, picture);
                if old.is_none_or(|o| o.key() != new_key) {
                    // A grid's first line draws its pictures.
                    self.invalidate();
                }
            }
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
        let mut labels = Vec::new();
        // A jump's line: highlighted for 0.54 s, then fading out by 1.8 s.
        let flash = self.flash.as_ref().and_then(|(r, at)| {
            let t = at.elapsed().as_secs_f32();
            (t < 1.8).then(|| (r.clone(), if t < 0.54 { 1. } else { (1.8 - t) / 1.26 }))
        });
        if flash.is_some() {
            window.request_animation_frame();
        } else {
            self.flash = None;
        }
        let (font_size, _) = layout::base(self.show_markdown);
        // The selection's other occurrences in view (as CodeMirror's highlightSelectionMatches):
        // for a selection within a line, up to 200 bytes, at most 100 of them.
        let needle = (!sel.is_empty() && sel.len() <= 200)
            .then(|| &self.text[sel.clone()])
            .filter(|s| !s.contains('\n') && !s.trim().is_empty());
        let mut matches_left = 100;
        for (l, y, s) in &visible {
            let line = &self.lines[*l];
            if let Some(band) = s.band {
                quads.push(gpui::fill(bounds(tx - 2., *y, width + 4., s.height), band));
            }
            if let Some((color, w)) = s.rule {
                quads.push(gpui::fill(bounds(tx - 2., *y, w, s.height), color));
            }
            if let Some((r, alpha)) = &flash
                && r.start <= line.end
                && r.end >= line.start
            {
                let (a, e) = (r.start.max(line.start), r.end.min(line.end));
                for (x0, y0, x1, y1) in s.rects(a - line.start..e - line.start, false, width) {
                    quads.push(gpui::fill(
                        bounds(tx + x0 - 2., y + y0, x1 - x0 + 4., y1 - y0),
                        t.highlight.opacity(t.highlight.a * alpha),
                    ));
                }
            }
            if self.line_numbers {
                let n = layout::shape_line(
                    window.text_system(),
                    (l + 1).to_string(),
                    font_size * 0.75,
                    theme::UI_FONT,
                    t.marks,
                );
                let right = (tx - 40.).max(b.left().as_f32() + 36.);
                let x = right - n.width().as_f32();
                labels.push((gpui::point(gpui::px(x), gpui::px(y + s.pad_top)), s.lh, n));
            }
            if *l == head_line && sel.is_empty() && !matches!(s.widget, layout::Widget::Card { .. })
            {
                quads.push(gpui::fill(
                    bounds(tx - 2., *y, width + 4., s.height),
                    // ≈ the old CodeMirror .cm-activeLine (accent at 7%).
                    t.hover.opacity(0.45),
                ));
            }
            let first = self.search.partition_point(|m| m.end < line.start);
            for m in self.search[first..]
                .iter()
                .take_while(|m| m.start <= line.end)
            {
                let (a, e) = (m.start.max(line.start), m.end.min(line.end));
                for (x0, y0, x1, y1) in s.rects(a - line.start..e - line.start, false, width) {
                    quads.push(gpui::fill(
                        bounds(tx + x0, y + y0, x1 - x0, y1 - y0),
                        t.highlight.opacity(0.6),
                    ));
                }
            }
            if let Some(needle) = needle
                && s.text.is_some()
                && matches!(
                    s.widget,
                    layout::Widget::None | layout::Widget::Bullet { .. }
                )
            {
                let text = &self.text[line.start..line.end];
                for (i, _) in text.match_indices(needle) {
                    if line.start + i == sel.start || matches_left == 0 {
                        continue;
                    }
                    matches_left -= 1;
                    for (x0, y0, x1, y1) in s.rects(i..i + needle.len(), false, width) {
                        quads.push(gpui::fill(
                            bounds(tx + x0, y + y0, x1 - x0, y1 - y0),
                            t.highlight.opacity(0.35),
                        ));
                    }
                }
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

        // "Begin typing…" where the text goes while there's none.
        let body = self.body_line();
        if self.lines[body].kind != Kind::Meta
            && self.text[self.lines[body].start..]
                .chars()
                .all(char::is_whitespace)
        {
            let (x, y, lh) = self.caret_at(self.settled(body), window);
            let hint = layout::shape_line(
                window.text_system(),
                "Begin typing…".into(),
                font_size,
                theme::WRITING_FONT,
                t.muted,
            );
            labels.push((gpui::point(gpui::px(tx + x), gpui::px(top + y)), lh, hint));
        }

        let menu = self.popup_menu(window);
        self.view.menu = menu.as_ref().map(|(m, first)| (m.bounds, m.row_h, *first));
        let (mut overlay, overlay_text, overlay_images) = self.overlay(window);
        // Where dragged text would drop.
        if let Some((_, Some(p))) = self.text_drag {
            let (x, y, lh) = self.caret_at(p, window);
            overlay.push(gpui::fill(bounds(tx + x - 1., top + y, 2., lh), t.accent));
        }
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
            labels,
            scrollbar,
            menu: menu.map(|m| m.0),
            overlay,
            overlay_text,
            overlay_images,
        }
    }
}

/// Picture files Peanut Writer can use.
fn is_image_name(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase());
    matches!(
        ext.as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "svg" | "webp")
    )
}

/// Stores a picture as `<dir>/images/<name>`, under a new name unless the same picture is
/// there already; returns its src, `images/<file>`.
fn store_image(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<String> {
    use std::io::Write;
    if !is_image_name(name) {
        return Err(std::io::Error::other(format!(
            "{name} isn't a picture Peanut Writer can use (PNG, JPEG, GIF, SVG or WebP)"
        )));
    }
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let ext = ext.to_ascii_lowercase();
    let mut base = String::new();
    for c in stem.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            base.push(c);
        } else if !base.ends_with('-') {
            base.push('-');
        }
    }
    let mut base = base.trim_matches('-').to_string();
    if base.is_empty() || base.eq_ignore_ascii_case("image") {
        base = format!("image-{:08x}", hash(bytes) as u32);
    }
    let images = dir.join("images");
    std::fs::create_dir_all(&images)?;
    for i in 1.. {
        let file = if i > 1 {
            format!("{base}-{i}.{ext}")
        } else {
            format!("{base}.{ext}")
        };
        let p = images.join(&file);
        if let Ok(existing) = std::fs::read(&p) {
            if existing == bytes {
                return Ok(format!("images/{file}"));
            }
            continue;
        }
        match std::fs::File::create_new(&p) {
            Ok(mut f) => {
                f.write_all(bytes)?;
                return Ok(format!("images/{file}"));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// Labels (`{#fig:…}`, `{#tbl:…}`, `{#eq:…}`) set in `block` that `rest` refers to with `@label`.
fn referenced_labels(block: &str, rest: &[&str]) -> Vec<String> {
    let is_label = |c: char| c.is_alphanumeric() || matches!(c, '_' | ':' | '-');
    let mut out: Vec<String> = Vec::new();
    for (i, _) in block.match_indices("{#") {
        let label: String = block[i + 2..]
            .chars()
            .take_while(|&c| is_label(c))
            .collect();
        if !["fig:", "tbl:", "eq:"].iter().any(|p| label.starts_with(p)) {
            continue;
        }
        let at = format!("@{label}");
        let used = rest.iter().any(|t| {
            t.match_indices(&at).any(|(j, _)| {
                !t[j + at.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| is_label(c) && c != ':')
            })
        });
        if used && !out.contains(&label) {
            out.push(label);
        }
    }
    out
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
            // Up against lines drawn whole, nothing goes (they go by their ×).
            if self.whole(self.line_of(p)).is_some() {
                return;
            }
            r = self.head.min(p)..self.head.max(p);
        }
        let kind = if forward {
            EditKind::DeleteForward
        } else {
            EditKind::DeleteBack
        };
        self.replace_tidy(self.guard(r), String::new(), kind, cx);
    }

    /// ⌘⌫ in a code block, quote or callout asks to delete it whole (with the blank lines after
    /// it), as its × does; false elsewhere.
    fn delete_block(&mut self, cx: &mut Context<Self>) -> bool {
        if self.anchor != self.head {
            return false;
        }
        let Some(b) = self.block_at(self.line_of(self.head)).cloned() else {
            return false;
        };
        if !matches!(
            b.block,
            items::Block::Quote | items::Block::Callout(_) | items::Block::Code
        ) {
            return false;
        }
        let start = self.lines[b.lines.start].start;
        let end = self.lines[b.lines.end - 1].end;
        let end = end + self.text[end..].bytes().take_while(|&c| c == b'\n').count();
        let broken = referenced_labels(
            &self.text[start..end],
            &[&self.text[..start], &self.text[end..]],
        );
        cx.emit(EditorEvent::ConfirmDeleteBlock {
            range: start..end,
            broken,
            name: self.block_delete_name(&b),
        });
        true
    }

    fn language_field(&self) -> Option<usize> {
        if self.show_markdown || self.anchor != self.head {
            return None;
        }
        let l = self.line_of(self.head);
        if self.lines[l].kind != Kind::Fence || self.block_at(l)?.lines.start != l {
            return None;
        }
        let (_, _, info) = md::fence_of(self.line_text(l))?;
        (self.head >= self.lines[l].end - info.len()).then_some(l)
    }

    fn leave_language(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(l) = self.language_field() else {
            return false;
        };
        let Some(next) = self.lines.get(l + 1) else {
            return false;
        };
        self.select(next.start, next.start, cx);
        true
    }

    fn backspace(&mut self, cx: &mut Context<Self>) {
        if let Some(l) = self.language_field()
            && let Some((_, _, info)) = md::fence_of(self.line_text(l))
            && self.head == self.lines[l].end - info.len()
        {
            let end = self.block_at(l).unwrap().lines.end - 1;
            if info.is_empty()
                && end > l
                && self.lines[end].kind == Kind::Fence
                && self.text[self.head..self.lines[end].start]
                    .trim()
                    .is_empty()
            {
                let at = self.lines[l].start;
                self.edit(
                    vec![(at..self.lines[end].end, String::new())],
                    Some((at, at)),
                    EditKind::Other,
                    cx,
                );
            }
            return;
        }
        // Right after a list, quote or heading mark, the mark goes whole.
        if self.anchor == self.head {
            let l = self.line_of(self.head);
            // Right after a footnote mark, the mark goes whole (its note with it).
            let before = &self.text[self.lines[l].start..self.head];
            if before.ends_with(']')
                && let Some(s) = before.rfind("[^")
                && !before[s + 2..before.len() - 1].contains([']', ' '])
            {
                let r = self.lines[l].start + s..self.head;
                return self.edit(
                    vec![(r.clone(), String::new())],
                    Some((r.start, r.start)),
                    EditKind::Other,
                    cx,
                );
            }
            // Right after a page break (at the next line's start), the break goes whole.
            if l > 0 && self.head == self.lines[l].start && self.is_atomic(l - 1) {
                let r = self.lines[l - 1].start..self.head;
                return self.edit(
                    vec![(r.clone(), String::new())],
                    Some((r.start, r.start)),
                    EditKind::Other,
                    cx,
                );
            }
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

    /// Deletes forward; before a page break (from the end of the line above), the break whole.
    fn delete_forward(&mut self, cx: &mut Context<Self>) {
        if self.anchor == self.head {
            let l = self.line_of(self.head);
            if self.head == self.lines[l].end && l + 1 < self.lines.len() && self.is_atomic(l + 1) {
                let r = self.head..self.lines[l + 1].end;
                return self.edit(
                    vec![(r.clone(), String::new())],
                    Some((r.start, r.start)),
                    EditKind::Other,
                    cx,
                );
            }
        }
        self.delete_to(|e| e.next_boundary(e.head), true, cx);
    }

    /// Copies the selection; with none, the cursor's line (with its line break, as CodeMirror).
    fn copy(&mut self, cx: &mut Context<Self>) {
        let sel = self.sel();
        let text = if sel.is_empty() {
            format!("{}\n", self.line_text(self.line_of(sel.start)))
        } else {
            self.text[sel].to_string()
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    fn cut(&mut self, cx: &mut Context<Self>) {
        self.copy(cx);
        self.with_clip(Clip::Cut, |e| {
            if e.anchor == e.head {
                e.delete_line(cx);
            } else {
                e.insert_text("", cx);
            }
        });
    }

    /// ⌃T: swaps the characters around the cursor (at a line's edge, with the line break).
    fn transpose(&mut self, cx: &mut Context<Self>) {
        let p = self.head;
        if self.anchor != p || p == 0 || p == self.text.len() {
            return;
        }
        let (a, b) = (self.prev_boundary(p), self.next_boundary(p));
        let swapped = format!("{}{}", &self.text[p..b], &self.text[a..p]);
        self.edit(vec![(a..b, swapped)], Some((b, b)), EditKind::Other, cx);
    }

    /// ⌘D: selects the word at the cursor; with a selection, its next occurrence (around
    /// past the end).
    fn select_next_occurrence(&mut self, cx: &mut Context<Self>) {
        let sel = self.sel();
        if sel.is_empty() {
            let mut w = self.word_at(sel.start);
            if !is_word(&self.text[w.clone()]) && sel.start > 0 {
                w = self.word_at(self.prev_boundary(sel.start));
            }
            if is_word(&self.text[w.clone()]) {
                self.select(w.start, w.end, cx);
            }
            return;
        }
        let needle = &self.text[sel.clone()];
        let found = self.text[sel.end..]
            .find(needle)
            .map(|i| sel.end + i)
            .or_else(|| self.text[..sel.start].find(needle));
        if let Some(i) = found {
            let n = needle.len();
            self.select_range(i..i + n, cx);
        }
    }

    /// Pastes pictures (image data, image files, or a picture file's path), a table (cells
    /// from a spreadsheet, an HTML table), or text.
    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let mut pictures = Vec::new();
        let mut files = Vec::new();
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(img) => pictures.push((
                    format!("pasted-image.{}", img.format.extension()),
                    img.bytes.clone(),
                )),
                ClipboardEntry::ExternalPaths(p) => files.extend_from_slice(p.paths()),
                ClipboardEntry::String(_) => {}
            }
        }
        let text = item.text();
        if pictures.is_empty()
            && files.is_empty()
            && let Some(t) = &text
        {
            let path = t.trim();
            let path = Path::new(path.strip_prefix("file://").unwrap_or(path));
            if !t.trim().contains('\n') && is_image_name(t.trim()) && path.is_file() {
                files.push(path.to_path_buf());
            }
        }
        if !files.is_empty() {
            let more = files
                .iter()
                .filter(|p| is_image_name(&p.to_string_lossy()))
                .filter_map(|p| {
                    Some((
                        p.file_name()?.to_string_lossy().into_owned(),
                        std::fs::read(p).ok()?,
                    ))
                });
            pictures.extend(more);
        }
        if !pictures.is_empty() {
            return self.insert_pictures(pictures, cx);
        }
        let Some(text) = text else {
            return;
        };
        match paste_table_from(&text) {
            Some(table) => self.insert_block(|_| table, None, cx),
            None => self.with_clip(Clip::Paste, |e| e.insert_text(&text, cx)),
        }
    }

    /// The link at a source offset on a line drawn with its marks hidden: its range, text
    /// and URL.
    fn link_at(&self, p: usize) -> Option<(Range<usize>, String, String)> {
        let l = self.line_of(p);
        let line = &self.lines[l];
        let text = self.line_text(l);
        let col = p - line.start;
        let pre = md::prefix_len(text, line.kind);
        let (_, spans) = md::inline(text, pre..text.len());
        let sp = spans
            .iter()
            .find(|sp| sp.flags & md::LINK != 0 && sp.outer.start <= col && col < sp.outer.end)?;
        let o = &sp.outer;
        let label = &text[o.start + sp.open..o.end - sp.close];
        let url = &text[o.end - sp.close + 2..o.end - 1];
        Some((
            line.start + o.start..line.start + o.end,
            label.to_string(),
            url.to_string(),
        ))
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
        if let Some((b, row_h, first)) = self.view.menu
            && b.contains(&ev.position)
        {
            let row = ((ev.position.y - b.top()).as_f32() - 4.) / row_h;
            if let Some(s) = self.popup.as_mut()
                && row >= 0.
            {
                s.selected = first + row as usize;
                self.popup_accept(cx);
            }
            return;
        }
        if self.popup.take().is_some() {
            cx.notify();
        }
        if ev.modifiers.control {
            return self.context_menu(ev.position, window, cx);
        }
        // A click unless the mouse moves 4px before it's let go.
        self.press = (ev.click_count == 1 && !ev.modifiers.shift).then_some(ev.position);
        if self.widget_click(ev, window, cx) {
            return;
        }
        let p = self.offset_at(ev.position, window);
        if ev.click_count == 1
            && !ev.modifiers.shift
            && !self.show_markdown
            && let Some((range, text, url)) = self.link_at(p)
        {
            cx.emit(EditorEvent::LinkClicked { range, text, url });
        }
        let sel = self.sel();
        if ev.click_count == 1 && !ev.modifiers.shift && sel.start < p && p < sel.end {
            // Pressed in the selection: dragging moves it (⌥ copies it); a click puts the cursor.
            self.text_drag = Some((sel, None));
            return;
        }
        self.select_unit = ev.click_count.clamp(1, 3);
        match ev.click_count {
            2 => {
                let w = self.word_at(p);
                self.select_origin = w.clone();
                self.select(w.start, w.end, cx);
            }
            n if n >= 3 => {
                let r = self.line_bytes(p);
                self.select_origin = r.clone();
                self.select(r.start, r.end, cx);
            }
            _ => self.move_to(p, ev.modifiers.shift, cx),
        }
        self.autoscroll = false;
        self.selecting = true;
    }

    /// Line `p` is on, with its line break.
    fn line_bytes(&self, p: usize) -> Range<usize> {
        let line = &self.lines[self.line_of(p)];
        line.start..(line.end + 1).min(self.text.len())
    }

    /// The selection a mouse drag to `p` makes: by character, or after a double or triple
    /// click, by whole words or lines from the clicked one.
    fn drag_selection(&self, p: usize) -> (usize, usize) {
        let unit = match self.select_unit {
            2 => self.word_at(p),
            3 => self.line_bytes(p),
            _ => return (self.anchor, self.clamp(p)),
        };
        let o = &self.select_origin;
        let (a, h) = if unit.start < o.start {
            (o.end, unit.start)
        } else {
            (o.start, unit.end.max(o.end))
        };
        (self.clamp(a), self.clamp(h))
    }

    /// Drops dragged text at `to`: moved there, or with ⌥ copied; selected after.
    fn drop_text(&mut self, from: Range<usize>, to: usize, copy: bool, cx: &mut Context<Self>) {
        let to = self.guard(to..to).start;
        if (from.start..=from.end).contains(&to) {
            return self.select(to, to, cx);
        }
        let text = self.text[from.clone()].to_string();
        let n = text.len();
        // Beside a widget, in a paragraph of its own.
        let (r, insert, end) = self
            .beside_widget(&(to..to), &text)
            .unwrap_or_else(|| (to..to, text, to + n));
        let start = end - n;
        let (changes, at) = if copy {
            (vec![(r, insert)], start)
        } else if r.end <= from.start {
            (vec![(r, insert), (from, String::new())], start)
        } else {
            (vec![(from, String::new()), (r, insert)], start - n)
        };
        self.with_clip(Clip::Paste, |e| {
            e.edit(changes, Some((at, at + n)), EditKind::Other, cx)
        });
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.mouse = ev.position;
        if self.thumb_grab.is_some() {
            return self.drag_thumb(ev.position.y.as_f32(), cx);
        }
        if self.drag_move(ev.position, cx) {
            return;
        }
        if !self.selecting && self.view.tops.len() >= 2 {
            // Redraw when what's under the mouse changes: buttons and tooltips follow it.
            let y = ev.position.y.as_f32() - self.view.bounds.top().as_f32() + self.scroll_y();
            let line = line_at(&self.view.tops, y.max(0.));
            let button = self
                .view
                .hot
                .iter()
                .position(|(b, _)| b.contains(&ev.position));
            let sub = self
                .sub_at(ev.position, window)
                .map(|(l, s)| (l, s.range.start));
            let on_card = self
                .view
                .card
                .as_ref()
                .is_some_and(|(r, ..)| r.dilate(gpui::px(6.)).contains(&ev.position));
            let link = self.link_under(ev.position, window).map(|(r, _)| r.start);
            let sig = hash((line, button, sub, on_card, link));
            if sig != self.hover {
                self.hover = sig;
                cx.notify();
            }
        }
        if let Some(at) = self.press
            && ev.dragging()
        {
            let (dx, dy) = (
                (ev.position.x - at.x).as_f32(),
                (ev.position.y - at.y).as_f32(),
            );
            if dx.hypot(dy) < 4. {
                return;
            }
            self.press = None;
        }
        if self.text_drag.is_some() && ev.dragging() {
            let p = self.offset_at(ev.position, window);
            let p = self.clamp(p);
            if let Some((_, drop)) = self.text_drag.as_mut() {
                *drop = Some(p);
            }
            cx.notify();
            return;
        }
        if self.selecting && ev.dragging() {
            let p = self.offset_at(ev.position, window);
            let (a, h) = self.drag_selection(p);
            if (a, h) != (self.anchor, self.head) {
                self.anchor = a;
                self.head = h;
                self.goal_x = None;
                self.reset_blink(cx);
                cx.emit(EditorEvent::SelectionChanged);
            }
            cx.notify();
        }
    }

    fn mouse_up(&mut self, ev: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.press = None;
        if let Some((from, drop)) = self.text_drag.take() {
            match drop {
                Some(to) => self.drop_text(from, to, ev.modifiers.alt, cx),
                None => {
                    let p = self.offset_at(ev.position, window);
                    self.move_to(p, false, cx);
                }
            }
        }
        self.drag_end(cx);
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
        let r = self.guard(r);
        // Typed smart quotes go in straight: the Markdown keeps plain quotes.
        let straight;
        let text = if self.marked.is_none() && text.chars().count() == 1 {
            straight = text.replace(['“', '”'], "\"").replace(['‘', '’'], "'");
            straight.as_str()
        } else {
            text
        };
        let p = r.start + text.len();
        let kind = if r.is_empty() && text.chars().count() == 1 {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        // Complete a new fence, but never a closing fence or raw Markdown.
        let l = self.line_of(r.start);
        let line = &self.lines[l];
        if !self.show_markdown
            && r.is_empty()
            && r.start == line.end
            && matches!((text, self.line_text(l)), ("`", "``") | ("~", "~~"))
            && !matches!(line.kind, Kind::Code | Kind::Meta | Kind::Math)
        {
            let at = line.start + 3;
            let trail = if line.end == self.text.len() {
                "\n"
            } else {
                ""
            };
            let fence = text.repeat(3);
            return self.edit(
                vec![(r, format!("{text}\n\n{fence}{trail}"))],
                Some((at, at)),
                EditKind::Other,
                cx,
            );
        }
        if text.contains('`')
            && self.language_field().is_some()
            && self.line_text(l).trim_start().starts_with('`')
        {
            let clean = text.replace('`', "");
            if !clean.is_empty() {
                let at = r.start + clean.len();
                self.edit(vec![(r, clean)], Some((at, at)), kind, cx);
            }
            return;
        }
        let p = if self.marked.is_none()
            && let Some((range, insert, at)) = self.beside_widget(&r, text)
        {
            self.edit(vec![(range, insert)], Some((at, at)), EditKind::Other, cx);
            at
        } else if self.marked.is_none() {
            match self.replace_tidy(r, text.to_string(), kind, cx) {
                Some(p) => p,
                None => return,
            }
        } else {
            self.edit(vec![(r, text.to_string())], Some((p, p)), kind, cx);
            p
        };
        if matches!(text, "/" | "@" | "\\") {
            self.open_completion(text, p - 1, cx);
        } else if kind == EditKind::Typing && self.popup.is_none() {
            self.reopen_completion(cx);
        }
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
            .on_action(cx.listener(|e, _: &MoveUp, w, cx| {
                if !e.popup_move(-1, cx) {
                    e.vertical(false, false, w, cx)
                }
            }))
            .on_action(cx.listener(|e, _: &MoveDown, w, cx| {
                if !e.popup_move(1, cx) {
                    e.vertical(true, false, w, cx)
                }
            }))
            .on_action(cx.listener(|e, _: &Cancel, _, cx| {
                if e.cancel_drag(cx) {
                } else if e.popup.take().is_some() {
                    cx.notify();
                } else if e.leave_language(cx) {
                } else if e.anchor != e.head {
                    e.select(e.head, e.head, cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|e, _: &MoveDocStart, _, cx| e.doc_edge(false, false, cx)))
            .on_action(cx.listener(|e, _: &MoveDocEnd, _, cx| e.doc_edge(true, false, cx)))
            .on_action(cx.listener(|e, _: &SelectDocStart, _, cx| e.doc_edge(false, true, cx)))
            .on_action(cx.listener(|e, _: &SelectDocEnd, _, cx| e.doc_edge(true, true, cx)))
            .on_action(cx.listener(|e, _: &TransposeChars, _, cx| e.transpose(cx)))
            .on_action(cx.listener(|e, _: &SplitLine, _, cx| {
                let r = e.guard(e.sel());
                let s = r.start;
                e.edit(vec![(r, "\n".into())], Some((s, s)), EditKind::Other, cx)
            }))
            .on_action(
                cx.listener(|e, _: &SelectNextOccurrence, _, cx| e.select_next_occurrence(cx)),
            )
            .on_action(cx.listener(|e, _: &UndoSelection, _, cx| e.undo_selection(false, cx)))
            .on_action(cx.listener(|e, _: &RedoSelection, _, cx| e.undo_selection(true, cx)))
            .on_action(cx.listener(|e, _: &MatchingBracket, _, cx| e.matching_bracket(cx)))
            .on_action(cx.listener(|e, _: &StartCompletion, _, cx| e.reopen_completion(cx)))
            .on_drop(cx.listener(|e, paths: &ExternalPaths, w, cx| {
                if e.view.bounds.contains(&e.mouse) {
                    let p = e.offset_at(e.mouse, w);
                    e.move_to(p, false, cx);
                }
                // Documents open (old EditorPane drop); pictures go in.
                let (docs, pics): (Vec<PathBuf>, Vec<PathBuf>) =
                    paths.paths().iter().cloned().partition(|p| {
                        p.extension().is_some_and(|x| {
                            ["peanut", "md", "markdown", "txt"]
                                .iter()
                                .any(|d| x.eq_ignore_ascii_case(d))
                        })
                    });
                if !docs.is_empty() {
                    cx.emit(EditorEvent::OpenDocuments(docs));
                }
                e.insert_picture_files(&pics, cx);
            }))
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
            .on_action(cx.listener(|e, _: &PreviousBlock, _, cx| e.jump_block(false, false, cx)))
            .on_action(cx.listener(|e, _: &NextBlock, _, cx| e.jump_block(true, false, cx)))
            .on_action(
                cx.listener(|e, _: &SelectPreviousBlock, _, cx| e.jump_block(false, true, cx)),
            )
            .on_action(cx.listener(|e, _: &SelectNextBlock, _, cx| e.jump_block(true, true, cx)))
            .on_action(
                cx.listener(|e, _: &PreviousHeading, _, cx| e.jump_heading(false, false, cx)),
            )
            .on_action(cx.listener(|e, _: &NextHeading, _, cx| e.jump_heading(true, false, cx)))
            .on_action(
                cx.listener(|e, _: &SelectPreviousHeading, _, cx| e.jump_heading(false, true, cx)),
            )
            .on_action(
                cx.listener(|e, _: &SelectNextHeading, _, cx| e.jump_heading(true, true, cx)),
            )
            .on_action(cx.listener(|e, _: &MoveLineUp, _, cx| e.move_lines(false, cx)))
            .on_action(cx.listener(|e, _: &MoveLineDown, _, cx| e.move_lines(true, cx)))
            .on_action(cx.listener(|e, _: &CopyLineUp, _, cx| e.copy_lines(false, cx)))
            .on_action(cx.listener(|e, _: &CopyLineDown, _, cx| e.copy_lines(true, cx)))
            .on_action(cx.listener(|e, _: &ClearFormatting, _, cx| e.clear_formatting(cx)))
            .on_action(cx.listener(|e, _: &InsertPageBreak, _, cx| e.insert_page_break(cx)))
            .on_action(cx.listener(|e, _: &IncreaseHeadingLevels, _, cx| {
                e.shift_heading_levels(1, cx);
            }))
            .on_action(cx.listener(|e, _: &DecreaseHeadingLevels, _, cx| {
                e.shift_heading_levels(-1, cx);
            }))
            .on_action(cx.listener(|e, _: &PageUp, w, cx| {
                if !e.popup_page(false, cx) {
                    e.page(false, false, w, cx)
                }
            }))
            .on_action(cx.listener(|e, _: &PageDown, w, cx| {
                if !e.popup_page(true, cx) {
                    e.page(true, false, w, cx)
                }
            }))
            .on_action(cx.listener(|e, _: &SelectPageUp, w, cx| e.page(false, true, w, cx)))
            .on_action(cx.listener(|e, _: &SelectPageDown, w, cx| e.page(true, true, w, cx)))
            .on_action(cx.listener(|e, _: &SelectAll, _, cx| {
                e.select(0, e.text.len(), cx);
                e.autoscroll = false
            }))
            .on_action(cx.listener(|e, _: &Backspace, _, cx| e.backspace(cx)))
            .on_action(cx.listener(|e, _: &Delete, _, cx| e.delete_forward(cx)))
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
            .on_action(cx.listener(|e, _: &Newline, _, cx| {
                if !e.popup_accept(cx) && !e.leave_language(cx) {
                    e.newline(cx)
                }
            }))
            .on_action(cx.listener(|e, _: &Indent, _, cx| {
                if !e.popup_accept(cx) && !e.leave_language(cx) {
                    e.indent(cx)
                }
            }))
            .on_action(cx.listener(|e, _: &Outdent, _, cx| e.outdent(cx)))
            .on_action(cx.listener(|e, _: &Copy, _, cx| e.copy(cx)))
            .on_action(cx.listener(|e, _: &Cut, _, cx| e.cut(cx)))
            .on_action(cx.listener(|e, _: &Paste, _, cx| e.paste(cx)))
            .on_action(cx.listener(|e, _: &Undo, _, cx| e.undo(cx)))
            .on_action(cx.listener(|e, _: &Redo, _, cx| e.redo(cx)))
            .on_action(cx.listener(|e, _: &Bold, _, cx| e.toggle_inline("**", cx)))
            .on_action(cx.listener(|e, _: &Italic, _, cx| e.toggle_inline("*", cx)))
            .on_action(cx.listener(|e, _: &Strikethrough, _, cx| e.toggle_inline("~~", cx)))
            .on_action(cx.listener(|e, _: &InlineCode, _, cx| e.toggle_inline("`", cx)))
            // ⌘K: the app's Link dialog adds or edits it.
            .on_action(cx.listener(|_, _: &Link, _, cx| cx.emit(EditorEvent::SlashCommand("link"))))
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
                cx.listener(|e, _: &Heading4, _, cx| e.set_block_style(BlockStyle::Heading(4), cx)),
            )
            .on_action(
                cx.listener(|e, _: &Paragraph, _, cx| e.set_block_style(BlockStyle::Normal, cx)),
            )
            .on_action(cx.listener(|_, _: &ShowCharacterPalette, w, _| w.show_character_palette()))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|e, ev: &MouseDownEvent, w, cx| {
                    w.focus(&e.focus, cx);
                    e.context_menu(ev.position, w, cx);
                }),
            )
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
    fn hidden_marks_stay_whole(cx: &mut gpui::TestAppContext) {
        cx.update(init);
        let (editor, cx) =
            cx.add_window_view(|window, cx| Editor::new("a **bo** [x](u)\n\n---\n\nz", window, cx));
        cx.update(|window, cx| window.focus(&editor.focus_handle(cx), cx));
        let text =
            |cx: &mut gpui::VisualTestContext| editor.read_with(cx, |e, _| e.text().to_string());
        let head = |cx: &mut gpui::VisualTestContext| editor.read_with(cx, |e, _| e.head);
        // Right steps over the hidden `**`: one press past "a ", one past "b".
        editor.update(cx, |e, cx| e.select_range(2..2, cx));
        cx.simulate_keystrokes("right");
        assert_eq!(head(cx), 5);
        // Backspace after "bo" (past the closing `**`) takes the "o" only.
        editor.update(cx, |e, cx| e.select_range(8..8, cx));
        cx.simulate_keystrokes("backspace");
        assert_eq!(text(cx), "a **b** [x](u)\n\n---\n\nz");
        // The last letter goes with its marks.
        cx.simulate_keystrokes("backspace");
        assert_eq!(text(cx), "a  [x](u)\n\n---\n\nz");
        // A selection from plain text into the link keeps the link's opening `[`.
        editor.update(cx, |e, cx| e.select_range(1..4, cx));
        cx.simulate_input("Q");
        assert_eq!(text(cx), "aQ[x](u)\n\n---\n\nz");
        // Arrows go past the rule; Backspace up against it does nothing.
        editor.update(cx, |e, cx| e.select_range(9..9, cx));
        cx.simulate_keystrokes("right");
        assert_eq!(head(cx), 14);
        cx.simulate_keystrokes("backspace");
        assert_eq!(text(cx), "aQ[x](u)\n\n---\n\nz");
        // View → Markdown edits the source as is.
        editor.update(cx, |e, cx| {
            e.set_show_markdown(true, cx);
            e.select_range(8..8, cx)
        });
        cx.simulate_keystrokes("backspace");
        assert_eq!(text(cx), "aQ[x](u\n\n---\n\nz");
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
        // ⌘⌫ in a quote asks to delete it whole, and the blank line after it.
        let log = events(&editor, cx);
        let asked = |log: &Rc<std::cell::RefCell<Vec<EditorEvent>>>| match log.borrow().last() {
            Some(EditorEvent::ConfirmDeleteBlock { range, .. }) => range.clone(),
            e => panic!("{e:?}"),
        };
        editor.update(cx, |e, cx| e.select_range(8..8, cx));
        cx.simulate_keystrokes("cmd-backspace");
        assert_eq!(text(cx), "a\n\n> q\n>\n> r\n\n```\nx\n```\nb\nc");
        assert_eq!(asked(&log), 3..14);
        editor.update(cx, |e, cx| e.delete_range(3..14, cx));
        // In a code block, the fences go too.
        editor.update(cx, |e, cx| e.select_range(7..7, cx));
        cx.simulate_keystrokes("cmd-backspace");
        assert_eq!(asked(&log), 3..13);
        editor.update(cx, |e, cx| e.delete_range(3..13, cx));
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
        editor.update(cx, |e, cx| e.select(0, 0, cx));
        cx.simulate_keystrokes("backspace");
        assert_eq!(text(cx), doc);
        editor.update(cx, |e, cx| e.select(doc.len(), doc.len(), cx));
        cx.simulate_keystrokes("delete");
        assert_eq!(text(cx), doc);
        // Typing inside moves what follows; the section stays on its heading.
        cx.simulate_input("!");
        assert_eq!(text(cx), "Intro\n# One\none\n## Sub\nsub!\n# Two\ntwo");
        editor.update(cx, |e, cx| e.focus_section(Some(0), cx));
        editor.read_with(cx, |e, _| assert_eq!(e.section, Some(1..5)));
        editor.update(cx, |e, cx| e.focus_section(None, cx));
        editor.read_with(cx, |e, _| assert!(!e.section_focused()));
    }

    type Tcx = gpui::VisualTestContext;

    fn open<'a>(
        cx: &'a mut gpui::TestAppContext,
        doc: &str,
    ) -> (gpui::Entity<Editor>, &'a mut Tcx) {
        cx.update(init);
        let doc = doc.to_string();
        let (editor, cx) = cx.add_window_view(move |window, cx| Editor::new(&doc, window, cx));
        cx.update(|window, cx| window.focus(&editor.focus_handle(cx), cx));
        (editor, cx)
    }

    fn state(editor: &gpui::Entity<Editor>, cx: &mut Tcx) -> (String, usize, usize) {
        editor.read_with(cx, |e, _| (e.text.clone(), e.anchor, e.head))
    }

    #[gpui::test]
    fn move_and_copy_lines(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "a\nbb\ncc\nd");
        // Lines bb and cc (the selection ends inside cc).
        editor.update(cx, |e, cx| e.select_range(3..6, cx));
        cx.simulate_keystrokes("alt-up");
        assert_eq!(state(&editor, cx), ("bb\ncc\na\nd".into(), 1, 4));
        cx.simulate_keystrokes("alt-up");
        assert_eq!(state(&editor, cx).0, "bb\ncc\na\nd");
        cx.simulate_keystrokes("alt-down alt-down");
        assert_eq!(state(&editor, cx), ("a\nd\nbb\ncc".into(), 5, 8));
        cx.simulate_keystrokes("alt-down");
        assert_eq!(state(&editor, cx).0, "a\nd\nbb\ncc");
        // One undo step each.
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(state(&editor, cx).0, "a\nbb\ncc\nd");
        editor.update(cx, |e, cx| e.select_range(3..3, cx));
        cx.simulate_keystrokes("alt-shift-down");
        assert_eq!(state(&editor, cx), ("a\nbb\nbb\ncc\nd".into(), 6, 6));
        cx.simulate_keystrokes("alt-shift-up");
        assert_eq!(state(&editor, cx), ("a\nbb\nbb\nbb\ncc\nd".into(), 6, 6));
        // A selection ending at a line's start leaves that line be.
        editor.update(cx, |e, cx| e.select_range(0..2, cx));
        cx.simulate_keystrokes("alt-down");
        assert_eq!(state(&editor, cx), ("bb\na\nbb\nbb\ncc\nd".into(), 3, 5));
    }

    #[gpui::test]
    fn cursor_skips_folded_lines(cx: &mut gpui::TestAppContext) {
        let doc = "a\n> q\n> r\n> s\nb";
        let (editor, cx) = open(cx, doc);
        let at = |s: &str| doc.find(s).unwrap();
        let head = |cx: &mut Tcx| editor.read_with(cx, |e, _| e.head);
        editor.update(cx, |e, cx| e.toggle_fold(1, cx));
        editor.update(cx, |e, cx| e.select_range(at("\n> r")..at("\n> r"), cx));
        cx.simulate_keystrokes("right");
        assert_eq!(head(cx), at("b"));
        cx.simulate_keystrokes("left");
        assert_eq!(head(cx), at("\n> r"));
        // ⌦ at the fold's edge takes nothing hidden.
        cx.simulate_keystrokes("delete");
        assert_eq!(state(&editor, cx).0, doc);
        // A find match inside the fold opens it.
        editor.update(cx, |e, cx| e.select_range(at("r")..at("r") + 1, cx));
        editor.read_with(cx, |e, _| assert!(e.doc.folded.iter().all(|f| !f)));
    }

    #[gpui::test]
    fn block_and_heading_jumps(cx: &mut gpui::TestAppContext) {
        let doc = "---\ntitle: x\n---\n# H\npara\nmore\n\n- one\n- two\n\n> q\n> r\n\n## Sub\ntail";
        let (editor, cx) = open(cx, doc);
        let at = |s: &str| doc.find(s).unwrap();
        let head = |cx: &mut Tcx| editor.read_with(cx, |e, _| e.head);
        editor.update(cx, |e, cx| e.select_range(at("ore")..at("ore"), cx));
        cx.simulate_keystrokes("cmd-left");
        assert_eq!(head(cx), at("para"));
        cx.simulate_keystrokes("cmd-left");
        assert_eq!(head(cx), at("H\n")); // past the heading's #
        cx.simulate_keystrokes("cmd-left");
        assert_eq!(head(cx), at("H\n")); // the first block: stays
        cx.simulate_keystrokes("cmd-right");
        assert_eq!(head(cx), at("\npara"));
        cx.simulate_keystrokes("cmd-right");
        assert_eq!(head(cx), at("\n\n- one"));
        cx.simulate_keystrokes("cmd-right");
        assert_eq!(head(cx), at("\n- two"));
        cx.simulate_keystrokes("cmd-right cmd-right");
        assert_eq!(head(cx), at("\n\n## Sub"));
        cx.simulate_keystrokes("cmd-shift-left");
        editor.read_with(cx, |e, _| {
            assert_eq!((e.anchor, e.head), (at("\n\n## Sub"), at("q\n")))
        });
        // Headings.
        cx.simulate_keystrokes("cmd-down");
        assert_eq!(head(cx), at("Sub"));
        cx.simulate_keystrokes("cmd-down");
        assert_eq!(head(cx), doc.len());
        cx.simulate_keystrokes("cmd-up cmd-up");
        assert_eq!(head(cx), at("H\n"));
        cx.simulate_keystrokes("cmd-shift-down");
        editor.read_with(cx, |e, _| {
            assert_eq!((e.anchor, e.head), (at("H\n"), at("Sub")))
        });
    }

    #[gpui::test]
    fn jump_over_adjacent_blocks_and_final_fence(cx: &mut gpui::TestAppContext) {
        let doc = "one\n[TOC]\ntwo\n\n```\nlast\n```";
        let (editor, cx) = open(cx, doc);
        cx.simulate_keystrokes("cmd-right cmd-right");
        // Past the table of contents: the cursor never rests on it.
        assert_eq!(state(&editor, cx).2, doc.find("two").unwrap());
        cx.simulate_keystrokes("cmd-right cmd-shift-right");
        editor.read_with(cx, |e, _| assert_eq!(&e.text[e.sel()], "\n\n```\nlast"));
        cx.simulate_keystrokes("cmd-left");
        assert_eq!(state(&editor, cx).2, doc.find("last").unwrap());
    }

    #[gpui::test]
    fn clear_formatting_unquotes(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "a\n\n> **b**\n> c\n\nd");
        // Marks first (those selected), then the quote.
        editor.update(cx, |e, cx| e.select_range(5..10, cx));
        cx.simulate_keystrokes("cmd-\\");
        assert_eq!(state(&editor, cx).0, "a\n\n> b\n> c\n\nd");
        cx.simulate_keystrokes("cmd-\\");
        assert_eq!(state(&editor, cx).0, "a\n\nb\nc\n\nd");
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(state(&editor, cx).0, "a\n\n> b\n> c\n\nd");
    }

    #[gpui::test]
    fn clear_formatting_callout_with_title(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "> [!NOTE] Title\n> body");
        editor.update(cx, |e, cx| e.select_range(20..20, cx));
        cx.simulate_keystrokes("cmd-\\");
        assert_eq!(state(&editor, cx).0, "Title\n\nbody");
    }

    #[gpui::test]
    fn clear_formatting_callout_without_title(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "> [!tip]\n> body\n\nx");
        editor.update(cx, |e, cx| e.select_range(12..12, cx));
        cx.simulate_keystrokes("cmd-\\");
        assert_eq!(state(&editor, cx).0, "body\n\nx");
    }

    #[gpui::test]
    fn heading_levels(cx: &mut gpui::TestAppContext) {
        let doc = "---\ntitle: x\n---\n\n## Part\n\n```\n## fenced\n```\n\n  ### Detail ##\n";
        let down = "---\ntitle: x\n---\n\n# Part\n\n```\n## fenced\n```\n\n  ## Detail ##\n";
        let (editor, cx) = open(cx, doc);
        let shift = |d: i8, cx: &mut Tcx| editor.update(cx, |e, cx| e.shift_heading_levels(d, cx));
        assert!(shift(-1, cx));
        assert_eq!(state(&editor, cx).0, down);
        assert!(!shift(-1, cx));
        assert_eq!(state(&editor, cx).0, down);
        assert!(shift(1, cx));
        assert_eq!(state(&editor, cx).0, doc);
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(state(&editor, cx).0, down);
        editor.update(cx, |e, cx| e.set_text("## Part\n\n###### Deepest\n", cx));
        assert!(!shift(1, cx));
        // Heading 4 sets like the others.
        editor.update(cx, |e, cx| e.select_range(3..3, cx));
        cx.simulate_keystrokes("alt-cmd-4");
        assert_eq!(state(&editor, cx).0, "#### Part\n\n###### Deepest\n");
        editor.read_with(cx, |e, _| {
            assert_eq!(e.block_style(), BlockStyle::Heading(4))
        });
    }

    fn events(
        editor: &gpui::Entity<Editor>,
        cx: &mut Tcx,
    ) -> Rc<std::cell::RefCell<Vec<EditorEvent>>> {
        let log = Rc::new(std::cell::RefCell::new(Vec::new()));
        let l = log.clone();
        cx.update(|_, cx| {
            cx.subscribe(editor, move |_, e: &EditorEvent, _| {
                if !matches!(e, EditorEvent::Changed | EditorEvent::SelectionChanged) {
                    l.borrow_mut().push(e.clone())
                }
            })
            .detach()
        });
        log
    }

    #[gpui::test]
    fn cite_completion(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "As shown ");
        editor.update(cx, |e, cx| {
            e.set_bib_entries(vec![
                (
                    "smith2021".into(),
                    "Smith & Doe".into(),
                    "2021".into(),
                    "Peanuts".into(),
                ),
                (
                    "lee2019".into(),
                    "Lee".into(),
                    "2019".into(),
                    "Shells".into(),
                ),
            ]);
            e.select_range(9..9, cx);
        });
        // Matched by author, year or title too; Enter closes the brackets.
        cx.simulate_input("[@shel");
        let first = editor.read_with(cx, |e, _| e.popup_items().map(|i| i[0].id.clone()));
        assert_eq!(first.as_deref(), Some("lee2019"));
        cx.simulate_keystrokes("enter");
        assert_eq!(state(&editor, cx), ("As shown [@lee2019]".into(), 18, 18));
    }

    #[gpui::test]
    fn deleting_a_mark_deletes_its_note(cx: &mut gpui::TestAppContext) {
        let doc = "a[^1] b\n\n[^1]: x";
        let (editor, cx) = open(cx, doc);
        editor.update(cx, |e, cx| e.select_range(5..5, cx));
        cx.simulate_keystrokes("backspace");
        assert_eq!(state(&editor, cx).0, "a b");
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(state(&editor, cx).0, doc);
    }

    #[gpui::test]
    fn footnotes_follow_cut_paste_and_typing(cx: &mut gpui::TestAppContext) {
        // A cut mark leaves its note for the paste, which renumbers and gathers in one step.
        let doc = "a[^1] b[^2]\n\n[^1]: x\n\n[^2]: y";
        let (editor, cx) = open(cx, doc);
        editor.update(cx, |e, cx| e.select_range(1..5, cx));
        cx.simulate_keystrokes("cmd-x");
        let cut = "a b[^2]\n\n[^1]: x\n\n[^2]: y";
        assert_eq!(state(&editor, cx).0, cut);
        editor.update(cx, |e, cx| e.select_range(7..7, cx));
        cx.simulate_keystrokes("cmd-v");
        assert_eq!(state(&editor, cx).0, "a b[^1][^2]\n\n[^1]: y\n\n[^2]: x\n");
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(state(&editor, cx).0, cut);
        // A note written mid-text moves to the end at the next typing outside it.
        let doc = "A[^1].\n\n[^1]: one\n\nB.";
        editor.update(cx, |e, cx| {
            e.set_text(doc, cx);
            e.select_range(doc.len()..doc.len(), cx)
        });
        cx.simulate_input("x");
        assert_eq!(state(&editor, cx).0, "A[^1].\n\nB.x\n\n[^1]: one\n");
    }

    #[gpui::test]
    fn deleting_repeated_and_adjacent_notes_is_one_edit(cx: &mut gpui::TestAppContext) {
        let doc = "a[^1][^2][^1]\n\n[^1]: x\n[^2]: y";
        let (editor, cx) = open(cx, doc);
        editor.update(cx, |e, cx| e.select_range(1..doc.find('\n').unwrap(), cx));
        cx.simulate_keystrokes("backspace");
        assert_eq!(state(&editor, cx).0, "a");
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(state(&editor, cx).0, doc);
    }

    #[gpui::test]
    fn slash_menu(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "Text ");
        let log = events(&editor, cx);
        let open =
            |cx: &mut Tcx| editor.read_with(cx, |e, _| e.popup_items().map(|i| i[0].id.clone()));
        editor.update(cx, |e, cx| e.select_range(5..5, cx));
        cx.simulate_input("/pag");
        assert_eq!(open(cx).as_deref(), Some("pageBreak"));
        cx.simulate_keystrokes("enter");
        assert_eq!(state(&editor, cx).0, "Text \n\n\\pagebreak\n");
        assert_eq!(open(cx), None);
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(state(&editor, cx).0, "Text /pag");
        // ↓ moves; Tab takes it; the app's items come back as events.
        editor.update(cx, |e, cx| e.set_text("", cx));
        cx.simulate_input("/pic");
        cx.simulate_keystrokes("down tab");
        assert_eq!(state(&editor, cx).0, "");
        assert_eq!(
            log.borrow().last(),
            Some(&EditorEvent::SlashCommand("pictureGrid"))
        );
        // Esc closes it, keeping the /; not inside words or code.
        cx.simulate_input("/");
        assert!(open(cx).is_some());
        cx.simulate_keystrokes("escape");
        assert_eq!((open(cx), state(&editor, cx).0), (None, "/".into()));
        for (doc, p) in [("and", 3), ("```\n", 4), ("`a  `", 3)] {
            editor.update(cx, |e, cx| {
                e.set_text(doc, cx);
                e.select_range(p..p, cx)
            });
            cx.simulate_input("/");
            assert_eq!(open(cx), None, "{doc}");
        }
        // A callout; a footnote is the app's (its dialog asks for the note).
        editor.update(cx, |e, cx| e.set_text("Hi", cx));
        editor.update(cx, |e, cx| e.select_range(2..2, cx));
        editor.update(cx, |e, cx| e.insert_item("callout-tip", cx));
        assert_eq!(state(&editor, cx).0, "> [!TIP]\n> Hi");
        assert!(!editor.update(cx, |e, cx| e.insert_item("footnote", cx)));
    }

    #[gpui::test]
    fn typing_beside_blocks(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "a\n``");
        editor.update(cx, |e, cx| e.select_range(4..4, cx));
        cx.simulate_input("`");
        cx.simulate_input("rust");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("fn main() {}");
        assert_eq!(state(&editor, cx).0, "a\n```rust\nfn main() {}\n```\n");
        editor.update(cx, |e, cx| {
            e.set_text("~~\ntail", cx);
            e.select_range(2..2, cx);
        });
        cx.simulate_input("~");
        cx.simulate_keystrokes("backspace");
        assert_eq!(state(&editor, cx).0, "\ntail");
        editor.update(cx, |e, cx| {
            e.set_show_markdown(true, cx);
            e.set_text("``", cx);
            e.select_range(2..2, cx);
        });
        cx.simulate_input("`");
        assert_eq!(state(&editor, cx).0, "```");
        editor.update(cx, |e, cx| e.set_show_markdown(false, cx));
        editor.update(cx, |e, cx| {
            e.set_text("\\pagebreak\n![](x.png)", cx);
            e.select_range(10..10, cx)
        });
        cx.simulate_input("x");
        assert_eq!(
            state(&editor, cx),
            ("\\pagebreak\n\nx\n![](x.png)".into(), 13, 13)
        );
        // Right after text the picture carries on its paragraph: no figure to keep apart.
        editor.update(cx, |e, cx| e.select_range(14..14, cx));
        editor.update(cx, |e, cx| e.insert_text("pasted", cx));
        assert_eq!(state(&editor, cx).0, "\\pagebreak\n\nx\npasted![](x.png)");
    }

    #[gpui::test]
    fn typing_between_widgets_and_replacing_a_selection(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "[TOC]{depth=2}\n  \n$$x$$");
        editor.update(cx, |e, cx| e.select_range(16..16, cx));
        cx.simulate_input("a");
        assert_eq!(state(&editor, cx).0, "[TOC]{depth=2}\n\na\n\n$$x$$");
        editor.update(cx, |e, cx| {
            let p = e.text.find("\na\n").unwrap() + 1;
            e.select_range(p..p + 1, cx);
            e.insert_text("é\r\nx", cx);
        });
        cx.simulate_input("!");
        assert_eq!(state(&editor, cx).0, "[TOC]{depth=2}\n\né\nx!\n\n$$x$$");
    }

    #[gpui::test]
    fn adjacent_code_blocks_are_edited_independently(cx: &mut gpui::TestAppContext) {
        let doc = "```\na\n```\n```\nb\n```";
        let (editor, cx) = open(cx, doc);
        let log = events(&editor, cx);
        editor.update(cx, |e, cx| e.select_range(6..6, cx));
        cx.simulate_keystrokes("cmd-backspace");
        let Some(EditorEvent::ConfirmDeleteBlock { range, .. }) = log.borrow().last().cloned()
        else {
            panic!("no confirm")
        };
        editor.update(cx, |e, cx| e.delete_range(range, cx));
        assert_eq!(state(&editor, cx).0, "```\nb\n```");
        cx.simulate_keystrokes("cmd-z");
        editor.update(cx, |e, cx| e.set_block_style(BlockStyle::CodeBlock, cx));
        assert_eq!(state(&editor, cx).0, "a\n```\nb\n```");
    }

    #[gpui::test]
    fn delete_block_with_referenced_labels(cx: &mut gpui::TestAppContext) {
        let doc = "> ![a](b.png){#fig:a}\n\nSee @fig:a.";
        let (editor, cx) = open(cx, doc);
        let log = events(&editor, cx);
        editor.update(cx, |e, cx| e.select_range(3..3, cx));
        cx.simulate_keystrokes("cmd-backspace");
        assert_eq!(state(&editor, cx).0, doc);
        let ev = EditorEvent::ConfirmDeleteBlock {
            range: 0..23,
            broken: vec!["fig:a".into()],
            name: "this quote".into(),
        };
        assert_eq!(log.borrow().last(), Some(&ev));
        editor.update(cx, |e, cx| e.delete_range(0..23, cx));
        assert_eq!(state(&editor, cx).0, "See @fig:a.");
        assert_eq!(
            referenced_labels("{#tbl:x}", &["@tbl:xy"]),
            Vec::<String>::new()
        );
    }

    #[gpui::test]
    fn links_and_replace_range(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "A [site](https://x.org) b");
        editor.read_with(cx, |e, _| {
            assert_eq!(
                e.link_at(5),
                Some((2..23, "site".to_string(), "https://x.org".to_string()))
            );
            assert_eq!(e.link_at(0), None);
        });
        editor.update(cx, |e, cx| e.replace_range(2..23, "[home](/)", cx));
        assert_eq!(state(&editor, cx), ("A [home](/) b".into(), 11, 11));
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(state(&editor, cx).0, "A [site](https://x.org) b");
    }

    #[gpui::test]
    fn find_switches_focused_section(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "# One\none\n# Two\ntwo");
        editor.update(cx, |e, cx| e.focus_section(Some(0), cx));
        editor.update(cx, |e, cx| e.select_range(16..19, cx));
        editor.read_with(cx, |e, _| {
            assert_eq!(e.section, Some(2..4));
            assert_eq!(e.selection(), 16..19);
        });
    }

    #[test]
    fn stores_pictures() {
        let dir = std::env::temp_dir().join(format!("pw-editor-test-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(
            store_image(&dir, "My Pic.PNG", b"1").unwrap(),
            "images/My-Pic.png"
        );
        assert_eq!(
            store_image(&dir, "My Pic.png", b"1").unwrap(),
            "images/My-Pic.png"
        );
        assert_eq!(
            store_image(&dir, "My Pic.png", b"2").unwrap(),
            "images/My-Pic-2.png"
        );
        assert!(store_image(&dir, "notes.txt", b"1").is_err());
        assert!(
            store_image(&dir, "image.png", b"1")
                .unwrap()
                .starts_with("images/image-")
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[gpui::test]
    fn emacs_and_document_keys(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "---\ntitle: x\n---\nab cd\nef");
        let body = 17;
        editor.update(cx, |e, cx| e.select_range(body + 1..body + 1, cx));
        cx.simulate_keystrokes("ctrl-f ctrl-b ctrl-b");
        assert_eq!(state(&editor, cx).2, body);
        cx.simulate_keystrokes("ctrl-n");
        assert_eq!(state(&editor, cx).2, body + 6);
        cx.simulate_keystrokes("ctrl-p ctrl-d");
        assert_eq!(state(&editor, cx).0, "---\ntitle: x\n---\nb cd\nef");
        // Backspace at the text's start leaves the front matter be.
        cx.simulate_keystrokes("ctrl-h");
        assert_eq!(state(&editor, cx).0, "---\ntitle: x\n---\nb cd\nef");
        cx.simulate_keystrokes("ctrl-f ctrl-t");
        assert_eq!(
            state(&editor, cx),
            ("---\ntitle: x\n---\n bcd\nef".into(), 19, 19)
        );
        cx.simulate_keystrokes("ctrl-o");
        assert_eq!(
            state(&editor, cx),
            ("---\ntitle: x\n---\n b\ncd\nef".into(), 19, 19)
        );
        cx.simulate_keystrokes("cmd-shift-end");
        assert_eq!(state(&editor, cx).1..state(&editor, cx).2, 19..25);
        cx.simulate_keystrokes("escape");
        assert_eq!(state(&editor, cx).1, 25);
        cx.simulate_keystrokes("cmd-home");
        assert_eq!(state(&editor, cx).2, body);
        // Typed over a selection reaching into the front matter: only the text goes.
        editor.update(cx, |e, cx| e.select(0, 20, cx));
        cx.simulate_input("“");
        assert_eq!(
            state(&editor, cx),
            ("---\ntitle: x\n---\n\"cd\nef".into(), 18, 18)
        );
    }

    #[gpui::test]
    fn select_occurrences_and_line_cut(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "cat dog\ncat");
        editor.update(cx, |e, cx| e.select_range(3..3, cx));
        cx.simulate_keystrokes("cmd-d");
        assert_eq!(editor.read_with(cx, |e, _| e.sel()), 0..3);
        cx.simulate_keystrokes("cmd-d");
        assert_eq!(editor.read_with(cx, |e, _| e.sel()), 8..11);
        cx.simulate_keystrokes("cmd-d");
        assert_eq!(editor.read_with(cx, |e, _| e.sel()), 0..3);
        // Cut with nothing selected takes the line.
        editor.update(cx, |e, cx| e.select_range(5..5, cx));
        cx.simulate_keystrokes("cmd-x");
        assert_eq!(state(&editor, cx).0, "cat");
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("cat dog\n")
        );
    }

    #[gpui::test]
    fn quote_toggles_off(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "> q");
        editor.update(cx, |e, cx| e.set_block_style(BlockStyle::Quote, cx));
        assert_eq!(state(&editor, cx).0, "q");
        editor.update(cx, |e, cx| e.set_block_style(BlockStyle::Quote, cx));
        assert_eq!(state(&editor, cx).0, "> q");
    }

    #[gpui::test]
    fn word_and_line_drag(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "one two three\nfour");
        editor.update(cx, |e, _| {
            e.select_unit = 2;
            e.select_origin = 4..7;
            assert_eq!(e.drag_selection(9), (4, 13));
            assert_eq!(e.drag_selection(1), (7, 0));
            e.select_unit = 3;
            e.select_origin = 0..14;
            assert_eq!(e.drag_selection(16), (0, 18));
        });
        // Dropped text moves; it lands selected.
        editor.update(cx, |e, cx| e.drop_text(0..4, 13, false, cx));
        assert_eq!(state(&editor, cx), ("two threeone \nfour".into(), 9, 13));
    }

    #[gpui::test]
    fn command_and_reference_completions(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "a\n");
        let log = events(&editor, cx);
        let open =
            |cx: &mut Tcx| editor.read_with(cx, |e, _| e.popup_items().map(|i| i[0].label.clone()));
        editor.update(cx, |e, cx| e.select_range(2..2, cx));
        cx.simulate_input("\\pa");
        assert_eq!(open(cx).as_deref(), Some("\\pagebreak"));
        cx.simulate_keystrokes("enter");
        assert_eq!(state(&editor, cx).0, "a\n\n\\pagebreak\n");
        // With no references, `[@` offers to add one.
        editor.update(cx, |e, cx| e.set_text("See ", cx));
        editor.update(cx, |e, cx| e.select_range(4..4, cx));
        cx.simulate_input("[@sm");
        assert_eq!(open(cx).as_deref(), Some("New reference…"));
        cx.simulate_keystrokes("enter");
        assert_eq!(
            log.borrow().last(),
            Some(&EditorEvent::SlashCommand("newReference"))
        );
        // Typing in a `/word` after Esc opens its menu again.
        editor.update(cx, |e, cx| e.set_text("", cx));
        cx.simulate_input("/pa");
        cx.simulate_keystrokes("escape");
        assert_eq!(open(cx), None);
        cx.simulate_input("g");
        assert_eq!(open(cx).as_deref(), Some("Page Break"));
    }

    #[gpui::test]
    fn page_breaks(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "ab");
        editor.update(cx, |e, cx| e.select_range(1..1, cx));
        cx.simulate_keystrokes("cmd-enter");
        assert_eq!(state(&editor, cx), ("a\n\n\\pagebreak\n\nb".into(), 13, 13));
        // Backspace right after it (the next line's start) takes it whole.
        editor.update(cx, |e, cx| e.select_range(14..14, cx));
        cx.simulate_keystrokes("backspace");
        assert_eq!(state(&editor, cx), ("a\n\n\nb".into(), 3, 3));
        cx.simulate_keystrokes("cmd-z");
        editor.update(cx, |e, cx| e.select_range(2..2, cx));
        cx.simulate_keystrokes("delete");
        assert_eq!(state(&editor, cx), ("a\n\n\nb".into(), 2, 2));
        editor.update(cx, |e, cx| {
            e.set_text("東西", cx);
            e.select_range(3..3, cx);
        });
        cx.simulate_keystrokes("cmd-enter");
        assert_eq!(state(&editor, cx).0, "東\n\n\\pagebreak\n\n西");
    }

    #[gpui::test]
    fn table_cells_read_as_text(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "![Cap](a.png){#fig:a}\n\nSee[^n].\n\n[^n]: A note.");
        editor.read_with(cx, |e, _| {
            assert_eq!(
                e.cell("**b** c"),
                ("b c".into(), vec![(1, md::BOLD), (2, 0)])
            );
            assert_eq!(e.cell("@fig:a"), ("Figure 1".into(), vec![(8, md::REF)]));
            assert_eq!(
                e.cell("@fig:zz"),
                ("@fig:zz".into(), vec![(7, md::REF | layout::BROKEN)])
            );
            assert_eq!(
                e.cell("x [^n]"),
                ("x 1".into(), vec![(2, 0), (1, md::FOOTNOTE | md::BOLD)])
            );
        });
    }

    #[gpui::test]
    fn dropping_text_beside_a_block(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "\\pagebreak\n\nhello");
        editor.update(cx, |e, cx| e.drop_text(12..17, 11, false, cx));
        assert_eq!(
            state(&editor, cx),
            ("\\pagebreak\n\nhello\n".into(), 12, 17)
        );
        editor.update(cx, |e, cx| {
            e.set_text("\\pagebreak\n\nhello", cx);
            e.drop_text(12..17, 11, true, cx)
        });
        assert_eq!(
            state(&editor, cx),
            ("\\pagebreak\n\nhello\nhello".into(), 12, 17)
        );
    }

    #[gpui::test]
    fn slash_menu_pages(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = open(cx, "");
        cx.simulate_input("/");
        let selected =
            |cx: &mut Tcx| editor.read_with(cx, |e, _| e.popup.as_ref().map(|p| p.selected));
        let n = editor.read_with(cx, |e, _| e.popup_items().map_or(0, |i| i.len()));
        assert!(n > 8);
        cx.simulate_keystrokes("pagedown");
        assert_eq!(selected(cx), Some(7));
        cx.simulate_keystrokes("pagedown pagedown pagedown pagedown");
        assert_eq!(selected(cx), Some(n - 1));
        cx.simulate_keystrokes("pageup");
        assert_eq!(selected(cx), Some(n - 8));
        assert_eq!(state(&editor, cx).0, "/");
    }
}
