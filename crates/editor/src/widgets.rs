//! Rich widgets: figures, tables, equations, callouts, the table of contents, references,
//! footnotes and citations drawn in place; their buttons, drags, popups and tooltips; and
//! spelling.

use super::*;
use crate::items::{self, Block, BlockSpan, Item, ItemKind, Notes};
use crate::layout::{BlockInput, Picture, Sub, SubStyle};
use gpui::{Bounds, Hsla, Image, PaintQuad, ShapedLine, hsla};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Typesets TeX (display or inline) as a picture; the app supplies it.
/// Text over the page: where, its line height, and the text.
type OverlayText = (Point<Pixels>, f32, ShapedLine);
type OverlayImage = (Bounds<Pixels>, Arc<gpui::RenderImage>);

pub type MathRenderer = Box<dyn Fn(&str, bool) -> Option<Arc<Image>>>;

/// What the document holds beyond its lines, rebuilt with them.
#[derive(Default)]
pub(crate) struct Doc {
    pub blocks: Vec<BlockSpan>,
    /// Each line's block, an index into blocks.
    pub block_of: Vec<Option<usize>>,
    pub items: Vec<Item>,
    pub notes: Notes,
    /// Every equation's TeX, and whether it's display math.
    pub math: Vec<(String, bool)>,
    /// Lines folded away (all but the first of a folded quote).
    pub folded: Vec<bool>,
}

/// What a line draws besides its text.
pub(crate) struct Extras {
    pub block: BlockInput,
    pub subs: Vec<Sub>,
    pub spell: Vec<Range<usize>>,
    pub tint: Option<Hsla>,
}

/// A popup menu: the `/` menu, `@` and `[@` completions, or a choice for a widget.
#[derive(Clone)]
pub(crate) struct Popup {
    pub kind: PopupKind,
    /// Where its trigger character is (completions), or 0.
    pub at: usize,
    pub selected: usize,
    /// Where a choice opens (window coordinates).
    pub anchor: Option<Point<Pixels>>,
}

#[derive(Clone, PartialEq)]
pub(crate) enum PopupKind {
    Slash,
    Ref,
    Cite,
    /// `\` at a line's start: `\pagebreak`.
    Command,
    Choice(Choice, Vec<(String, String)>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Choice {
    CalloutKind(usize),
    TocDepth(usize),
    TocTitle(usize),
    /// The right-click menu, and the misspelled word it was opened on.
    Context(Option<Range<usize>>),
    HeadingLevel(usize),
}

pub(crate) struct MenuItem {
    pub id: String,
    pub label: String,
    pub detail: String,
}

/// A widget button, and what clicking (or dragging) it does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Hot {
    Grip(Range<usize>),
    Align(usize, &'static str),
    Resize(usize),
    Unquote(usize),
    DeleteBlock(Range<usize>),
    Fold(usize),
    TocDepth(usize),
    TocTitle(usize),
    /// A heading's mark: its level menu.
    HeadingLevel(usize),
    /// A citation's hover card button: key, locator, what it does.
    Cite(String, String, CiteAction),
    /// The card itself: takes clicks so they don't reach the text under it.
    Card,
}

impl Hot {
    fn tip(&self) -> &'static str {
        match self {
            Hot::Grip(_) => "Move: drag to put it elsewhere in the document",
            Hot::Align(_, "left") => "Align left",
            Hot::Align(_, "right") => "Align right",
            Hot::Align(..) => "Center",
            Hot::Resize(_) => "Resize: drag to change its width",
            Hot::Unquote(_) => "Make normal text (⌘\\)",
            Hot::DeleteBlock(_) => "Delete (⌘⌫)",
            Hot::Fold(_) => "Fold to the first line, or unfold",
            Hot::TocDepth(_) => "Contents depth: heading levels listed",
            Hot::TocTitle(_) => "Heading: rename or remove it",
            Hot::HeadingLevel(_) => "Change heading level",
            Hot::Cite(_, _, CiteAction::Edit) => "Edit the reference",
            Hot::Cite(_, _, CiteAction::Add) => "Add this source to the document's references",
            Hot::Cite(_, _, CiteAction::Website) => "Open its web page",
            Hot::Cite(_, _, CiteAction::File) => "Open its file, at the cited page",
            Hot::Card => "",
        }
    }
}

/// A drag in progress: a block being moved (and where it'd go), or a picture resized.
#[derive(Clone, Debug)]
pub(crate) enum Drag {
    Move {
        lines: Range<usize>,
        target: Option<usize>,
    },
    Resize {
        line: usize,
        /// The picture's left edge, or (centered) its middle, in window x.
        origin: f32,
        centered: bool,
        avail: f32,
        pct: f32,
    },
}

/// Completion rows shown at once.
const POPUP_ROWS: usize = 8;

const CALLOUTS: [&str; 5] = ["note", "tip", "important", "warning", "caution"];

/// The `[@` completion's one item while there are no references.
const ADD_REFERENCE: &str = "\u{1}add";

fn tint(kind: &str) -> Hsla {
    match kind {
        "note" => hsla(210. / 360., 0.6, 0.5, 1.),
        "tip" => hsla(140. / 360., 0.45, 0.4, 1.),
        "important" => hsla(270. / 360., 0.5, 0.55, 1.),
        "warning" => hsla(35. / 360., 0.8, 0.5, 1.),
        "caution" => hsla(0., 0.65, 0.5, 1.),
        _ => theme::theme().accent,
    }
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Scans the document for its widgets, items, footnotes and math.
pub(crate) fn scan(
    text: &str,
    strs: &[&str],
    kinds: &[Kind],
    lines: &[Line],
    folds: &[usize],
    tree: &crate::tree::Tree,
) -> Doc {
    let blocks = items::blocks(strs, kinds);
    let mut block_of = vec![None; lines.len()];
    let mut folded = vec![false; lines.len()];
    let mut math = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        for l in b.lines.clone() {
            block_of[l] = Some(i);
        }
        match &b.block {
            Block::Math => math.push((items::math_tex(strs, b), true)),
            Block::Quote | Block::Callout(_) if folds.contains(&lines[b.lines.start].start) => {
                for f in &mut folded[b.lines.start + 1..b.lines.end] {
                    *f = true;
                }
            }
            _ => {}
        }
    }
    for (l, s) in strs.iter().enumerate() {
        if !s.contains('$') || !prose(kinds[l]) {
            continue;
        }
        for seg in md::inline(s, 0..s.len()).0 {
            if seg.flags & md::MATH != 0 {
                math.push((s[seg.range].trim_matches('$').to_string(), false));
            }
        }
    }
    Doc {
        items: items::items(text, tree),
        notes: if text.contains("[^") {
            items::footnotes(text, tree)
        } else {
            Notes::default()
        },
        blocks,
        block_of,
        math,
        folded,
    }
}

/// Lines of running text: where inline pieces and spelling count.
pub(super) fn prose(k: Kind) -> bool {
    matches!(
        k,
        Kind::Para | Kind::Heading(_) | Kind::Quote | Kind::Bullet | Kind::Ordered
    )
}

/// Blocks drawn whole as a widget (edited by their dialogs unless the Markdown shows).
pub(super) fn widget(b: &Block) -> bool {
    matches!(
        b,
        Block::Picture | Block::Grid { .. } | Block::Table { .. } | Block::Math | Block::Toc
    )
}

impl Editor {
    /// Typesets equations: the app's renderer, given TeX and whether it's display math.
    pub fn set_math_renderer(&mut self, f: MathRenderer, cx: &mut Context<Self>) {
        self.math_renderer = Some(f);
        self.math_src.clear();
        self.math.clear();
        self.invalidate();
        cx.notify();
    }

    /// How citations read (by their source, `[@a, p. 4]`), and the keys with no reference.
    pub fn set_citation_texts(
        &mut self,
        texts: HashMap<String, String>,
        missing: HashSet<String>,
        cx: &mut Context<Self>,
    ) {
        self.cite_texts = texts;
        self.cite_missing = missing;
        self.invalidate();
        cx.notify();
    }

    /// Each bibliography key's reference, as hovering a citation shows it; `zotero`: the
    /// document syncs with Zotero (a missing source is found there).
    pub fn set_reference_summaries(&mut self, summaries: HashMap<String, CiteInfo>, zotero: bool) {
        self.ref_summaries = summaries;
        self.cite_zotero = zotero;
    }

    /// Whether the document syncs with Zotero (a missing source is found there).
    pub fn set_cites_zotero(&mut self, zotero: bool) {
        self.cite_zotero = zotero;
    }

    /// The bibliography, for `[@` completion: (key, author, year, title).
    pub fn set_bib_entries(&mut self, entries: Vec<(String, String, String, String)>) {
        self.bib = entries;
    }

    /// Checks spelling (on by default, macOS only).
    pub fn set_spell_check(&mut self, on: bool, cx: &mut Context<Self>) {
        self.spell_on = on;
        self.invalidate();
        cx.notify();
    }

    /// Line layouts to redo: what lines draw besides their text has changed.
    pub(crate) fn invalidate(&mut self) {
        self.view.extras = vec![0; self.lines.len()];
    }

    pub(super) fn block_at(&self, l: usize) -> Option<&BlockSpan> {
        self.doc.block_of.get(l)?.map(|b| &self.doc.blocks[b])
    }

    /// The byte range of lines.
    fn bytes_of(&self, lines: &Range<usize>) -> Range<usize> {
        self.lines[lines.start].start..self.lines[lines.end - 1].end
    }

    /// What line l draws besides its text.
    pub(crate) fn extras(&self, l: usize) -> Extras {
        let line = &self.lines[l];
        let text = self.line_text(l);
        let mut e = Extras {
            block: BlockInput::None,
            subs: Vec::new(),
            spell: Vec::new(),
            tint: None,
        };
        if let Some(b) = self.block_at(l) {
            let first = l == b.lines.start;
            let number = |kind: ItemKind| {
                self.doc
                    .items
                    .iter()
                    .find(|i| i.kind == kind && i.lines == b.lines)
            };
            let caption = |kind: ItemKind| {
                number(kind).map_or_else(layout::Cell::default, |i| {
                    if i.caption.is_empty() {
                        layout::plain(format!("{} {}", kind.name(), i.number))
                    } else {
                        let prefix = format!("{} {}: ", kind.name(), i.number);
                        let (text, mut runs) = self.caption_text(&i.caption);
                        runs.insert(0, (prefix.len(), 0));
                        (prefix + &text, runs)
                    }
                })
            };
            let last = self.line_text(b.lines.end - 1);
            e.block = match &b.block {
                Block::Picture => BlockInput::Picture {
                    align: match items::attr(text, "align") {
                        Some("left") => 0.,
                        Some("right") => 1.,
                        _ => 0.5,
                    },
                    caption: md::image_line(text)
                        .map(|(cap, ..)| self.caption_text(&text[cap]))
                        .unwrap_or_default(),
                },
                _ if widget(&b.block) && !first => BlockInput::Collapsed,
                Block::Grid { .. } => {
                    // Rows of one picture or several; a caption line holds none.
                    let pictures: Vec<Picture> = b
                        .lines
                        .clone()
                        .flat_map(|i| self.picture_urls(i))
                        .map(|u| self.pictures.get(&*u).cloned().unwrap_or(Picture::Loading))
                        .collect();
                    let columns = items::attr(last, "columns")
                        .and_then(|c| c.parse().ok())
                        .unwrap_or(pictures.len().min(3));
                    BlockInput::Grid {
                        pictures,
                        columns,
                        caption: caption(ItemKind::Figure),
                    }
                }
                Block::Table { caption: has } => {
                    let rows_end = b.lines.end
                        - if *has {
                            1 + usize::from(self.lines[b.lines.end - 2].kind == Kind::Blank)
                        } else {
                            0
                        };
                    let strs: Vec<&str> = (b.lines.start..rows_end)
                        .map(|i| self.line_text(i))
                        .collect();
                    let (rows, aligns) = items::table_rows(&strs);
                    BlockInput::Table {
                        rows: rows
                            .iter()
                            .map(|r| r.iter().map(|c| self.cell(c)).collect())
                            .collect(),
                        aligns,
                        caption: caption(ItemKind::Table),
                    }
                }
                Block::Math => {
                    let strs: Vec<&str> = b.lines.clone().map(|i| self.line_text(i)).collect();
                    let shifted = BlockSpan {
                        lines: 0..strs.len(),
                        block: Block::Math,
                    };
                    match self.math.get(&(items::math_tex(&strs, &shifted), true)) {
                        Some(Picture::Failed) | None => BlockInput::None,
                        Some(p) => {
                            let item = number(ItemKind::Equation);
                            BlockInput::Math {
                                picture: p.clone(),
                                badge: item.map_or("Equation".into(), |i| {
                                    format!("Equation {}", i.number)
                                }),
                                label: item
                                    .map_or("Not numbered".into(), |i| format!("@{}", i.label)),
                                number: item.map(|i| i.number),
                            }
                        }
                    }
                }
                Block::Toc => {
                    let (depth, title) = items::toc(text).unwrap_or((3, String::new()));
                    BlockInput::Toc { title, depth }
                }
                Block::Callout(kind) => {
                    e.tint = Some(tint(kind));
                    BlockInput::None
                }
                _ => BlockInput::None,
            };
            // A callout's `[!KIND]` as a pill to pick the kind.
            if let Block::Callout(kind) = &b.block
                && first
            {
                let q = md::quote_prefix(text);
                let rest = &text[q..];
                let at = q + rest.len() - rest.trim_start().len();
                if let Some(close) = text[at..].find(']') {
                    let mut end = at + close + 1;
                    if text[end..].starts_with(['+', '-']) {
                        end += 1;
                    }
                    e.subs.push(Sub {
                        range: at..end,
                        text: format!("{} ▾", title_case(kind)),
                        style: SubStyle::Pill,
                    });
                }
            }
        }
        if prose(line.kind) {
            // Only references, notes, citations and math can produce substitutions.
            if text.contains(['@', '[', '$']) {
                let segs = md::inline(text, md::prefix_len(text, line.kind)..text.len()).0;
                e.subs.extend(self.subs_of(text, &segs, Some(line.start)));
            }
            if self.spell_on
                && let Some(words) = self.spell.get(&hash(text))
            {
                e.spell = words.clone();
            }
        }
        e
    }

    /// A table cell as it reads: marks hidden, references, notes and citations as in the text.
    pub(crate) fn cell(&self, raw: &str) -> layout::Cell {
        let segs = md::inline(raw, 0..raw.len()).0;
        let mut subs = self.subs_of(raw, &segs, None);
        subs.retain(|s| !matches!(s.style, SubStyle::Math(_)));
        let (mut text, mut runs) = (String::new(), Vec::new());
        let mut push = |s: &str, flags: u16| {
            if !s.is_empty() {
                text.push_str(s);
                runs.push((s.len(), flags));
            }
        };
        let (mut covered, mut next) = (0, subs.iter().peekable());
        for seg in &segs {
            let mut a = seg.range.start.max(covered);
            while a < seg.range.end {
                match next.peek() {
                    Some(sub) if sub.range.start <= a => {
                        let flags = match sub.style {
                            SubStyle::Note => md::FOOTNOTE | md::BOLD,
                            SubStyle::Broken | SubStyle::Cite(true) => md::REF | layout::BROKEN,
                            _ => md::REF,
                        };
                        push(&sub.text, flags);
                        covered = sub.range.end;
                        a = covered;
                        next.next();
                    }
                    Some(sub) if sub.range.start < seg.range.end => {
                        if seg.flags & md::MARK == 0 {
                            push(&raw[a..sub.range.start], seg.flags);
                        }
                        a = sub.range.start;
                    }
                    _ => {
                        if seg.flags & md::MARK == 0 {
                            push(&raw[a..seg.range.end], seg.flags);
                        }
                        a = seg.range.end;
                    }
                }
            }
        }
        (text, runs)
    }

    /// The inline pieces of a line (or cell) drawn as something else: references, footnote
    /// marks, citations and typeset math. `base`: where `text` starts in the document (a
    /// table cell's text is unescaped, so it has none).
    fn subs_of(&self, text: &str, segs: &[md::Seg], base: Option<usize>) -> Vec<Sub> {
        let mut subs = Vec::new();
        for seg in segs {
            let r = seg.range.clone();
            let src = &text[r.clone()];
            if seg.flags & md::REF != 0 {
                let label = &src[1..];
                if label.starts_with("sec:") || label.starts_with("lst:") {
                    continue;
                }
                let (text, style) = match self.doc.items.iter().find(|i| i.label == label) {
                    Some(i) => (format!("{} {}", i.kind.name(), i.number), SubStyle::Pill),
                    None => (src.to_string(), SubStyle::Broken),
                };
                subs.push(Sub {
                    range: r,
                    text,
                    style,
                });
            } else if seg.flags & md::FOOTNOTE != 0 {
                // Marks side by side share a run.
                let mut at = r.start;
                while let Some(p) = text[at..r.end].find("[^") {
                    let s = at + p;
                    let Some(e_) = text[s..r.end].find(']').map(|x| s + x + 1) else {
                        break;
                    };
                    let label = &text[s + 2..e_ - 1];
                    let head = s == 0 && text[e_..].starts_with(':');
                    // Each mark its own number, as printed (a note marked twice prints twice);
                    // a cell's, and one in a note's text, read their label's.
                    let marks = &self.doc.notes.marks;
                    let n = base
                        .and_then(|b| {
                            let i = marks.binary_search_by_key(&(b + s), |m| m.0.start).ok()?;
                            Some(marks[i].2).filter(|&n| n > 0)
                        })
                        .or_else(|| self.doc.notes.numbers.get(label).copied());
                    let (t, style) = match n {
                        Some(n) => (n.to_string(), SubStyle::Note),
                        None if head && self.doc.notes.marks.iter().any(|m| m.1 == label) => {
                            (label.to_string(), SubStyle::Note)
                        }
                        None => ("?".to_string(), SubStyle::Broken),
                    };
                    subs.push(Sub {
                        range: s..e_,
                        text: t,
                        style,
                    });
                    at = e_;
                }
            } else if seg.flags & md::CITE != 0 {
                let broken = items::cite_keys(src)
                    .iter()
                    .any(|k| self.cite_missing.contains(*k));
                let shown = self.cite_texts.get(src).cloned();
                if shown.is_none() && !broken {
                    continue;
                }
                subs.push(Sub {
                    range: r,
                    text: shown.unwrap_or_else(|| src.to_string()),
                    style: SubStyle::Cite(broken),
                });
            } else if seg.flags & md::MATH != 0
                && let Some(p @ Picture::Ready(img)) =
                    self.math.get(&(src.trim_matches('$').to_string(), false))
            {
                // Room for the picture: em spaces as wide as it.
                let (s, _) = layout::base(self.show_markdown);
                let sz = img.size(0);
                let w = sz.width.0 as f32 / 2.;
                let n = (w / s).ceil().max(1.) as usize;
                subs.push(Sub {
                    range: r,
                    text: "\u{2003}".repeat(n),
                    style: SubStyle::Math(p.clone()),
                });
            }
        }
        subs
    }

    /// The part of line l's layout key that its extras make.
    pub(crate) fn extras_key(&mut self, l: usize) -> u64 {
        if let Some(&k) = self.view.extras.get(l)
            && k != 0
        {
            return k;
        }
        let e = self.extras(l);
        let mut h = DefaultHasher::new();
        let pic = |p: &Picture, h: &mut DefaultHasher| p.key().hash(h);
        match &e.block {
            BlockInput::None => 0.hash(&mut h),
            BlockInput::Collapsed => 1.hash(&mut h),
            BlockInput::Picture { align, caption } => (align.to_bits(), caption).hash(&mut h),
            BlockInput::Grid {
                pictures,
                columns,
                caption,
            } => {
                (2, columns, caption).hash(&mut h);
                pictures.iter().for_each(|p| pic(p, &mut h));
            }
            BlockInput::Table {
                rows,
                aligns,
                caption,
            } => (3, rows, aligns, caption).hash(&mut h),
            BlockInput::Math {
                picture,
                badge,
                label,
                number,
            } => {
                (4, badge, label, number).hash(&mut h);
                pic(picture, &mut h)
            }
            BlockInput::Toc { title, depth } => (5, title, depth).hash(&mut h),
        }
        for s in &e.subs {
            (s.range.start, s.range.end, &s.text).hash(&mut h);
            match &s.style {
                SubStyle::Pill => 0.hash(&mut h),
                SubStyle::Broken => 1.hash(&mut h),
                SubStyle::Note => 2.hash(&mut h),
                SubStyle::Cite(b) => (3, b).hash(&mut h),
                SubStyle::Math(p) => pic(p, &mut h),
            }
        }
        for r in &e.spell {
            (r.start, r.end).hash(&mut h);
        }
        e.tint.map(|t| t.h.to_bits()).hash(&mut h);
        let k = h.finish() | 1;
        if let Some(slot) = self.view.extras.get_mut(l) {
            *slot = k;
        }
        k
    }

    /// Typesets the document's equations not seen yet, and loads their pictures.
    pub(crate) fn load_math(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(render) = &self.math_renderer else {
            return;
        };
        let mut changed = false;
        for key in &self.doc.math {
            if matches!(
                self.math.get(key),
                Some(Picture::Ready(_) | Picture::Failed)
            ) {
                continue;
            }
            let src = self
                .math_src
                .entry(key.clone())
                .or_insert_with(|| render(&key.0, key.1))
                .clone();
            let p = match src {
                None => Picture::Failed,
                Some(img) => match img.use_render_image(window, cx) {
                    Some(r) => Picture::Ready(r),
                    None => Picture::Loading,
                },
            };
            let old = self.math.insert(key.clone(), p.clone());
            changed |= old.is_none_or(|o| o.key() != p.key());
        }
        if changed {
            self.invalidate();
        }
    }

    /// Checks the spelling of some visible lines not checked yet; true if more are left.
    pub(crate) fn check_spelling(&mut self, lines: Range<usize>) -> bool {
        if !self.spell_on {
            return false;
        }
        let mut budget = 12;
        for l in lines {
            if !prose(self.lines[l].kind) {
                continue;
            }
            let text = self.line_text(l);
            let key = hash(text);
            if self.spell.contains_key(&key) {
                continue;
            }
            if budget == 0 {
                return true;
            }
            budget -= 1;
            let pre = md::prefix_len(text, self.lines[l].kind);
            let skip = md::CODE | md::MATH | md::URL | md::REF | md::FOOTNOTE | md::CITE | md::MARK;
            let prose_ranges: Vec<Range<usize>> = md::inline(text, pre..text.len())
                .0
                .into_iter()
                .filter(|s| s.flags & skip == 0)
                .map(|s| s.range)
                .collect();
            let words = spell::misspelled(text, &prose_ranges);
            self.spell.insert(key, words);
            if let Some(slot) = self.view.extras.get_mut(l) {
                *slot = 0;
            }
        }
        false
    }

    // Popups.

    /// The open popup's items.
    pub(crate) fn popup_items(&self) -> Option<Vec<MenuItem>> {
        let p = self.popup.as_ref()?;
        let item = |id: &str, label: &str, detail: String| MenuItem {
            id: id.to_string(),
            label: label.to_string(),
            detail,
        };
        let query = || self.text.get(p.at + 1..self.head);
        let items: Vec<MenuItem> = match &p.kind {
            PopupKind::Slash => insert::slash_matches(query()?)
                .into_iter()
                .map(|(id, label)| item(id, label, String::new()))
                .collect(),
            PopupKind::Ref => {
                let q = query()?.to_lowercase();
                self.doc
                    .items
                    .iter()
                    .filter(|i| items::referable(&i.label) && i.label.to_lowercase().contains(&q))
                    .map(|i| {
                        let detail = format!("{} {} · {}", i.kind.name(), i.number, i.caption);
                        item(&i.label, &format!("@{}", i.label), detail)
                    })
                    .collect()
            }
            // Nothing to cite yet: the way to add a reference, whatever is typed.
            PopupKind::Cite if self.bib.is_empty() => {
                query()?;
                let label = if self.cite_zotero {
                    "Cite from Zotero…"
                } else {
                    "New reference…"
                };
                vec![item(ADD_REFERENCE, label, String::new())]
            }
            PopupKind::Command => {
                let q = query()?;
                ["pagebreak"]
                    .into_iter()
                    .filter(|c| c.starts_with(q))
                    .map(|c| item(c, &format!("\\{c}"), "Start a new page".into()))
                    .collect()
            }
            PopupKind::Cite => {
                let q = query()?.to_lowercase();
                self.bib
                    .iter()
                    .filter(|(k, a, y, t)| {
                        [k, a, y, t].iter().any(|s| s.to_lowercase().contains(&q))
                    })
                    .map(|(k, a, y, t)| item(k, k, format!("{a} {y} — {t}")))
                    .collect()
            }
            PopupKind::Choice(_, items) => items
                .iter()
                .map(|(id, label)| item(id, label, String::new()))
                .collect(),
        };
        (!items.is_empty()).then_some(items)
    }

    /// Whether an offset is in code, math or front matter.
    fn in_code(&self, at: usize) -> bool {
        let l = self.line_of(at);
        let line = &self.lines[l];
        if matches!(
            line.kind,
            Kind::Meta | Kind::Code | Kind::Fence | Kind::Math | Kind::MathFence
        ) {
            return true;
        }
        let text = self.line_text(l);
        let col = at - line.start;
        let pre = md::prefix_len(text, line.kind).min(col);
        let (_, spans) = md::inline(text, pre..text.len());
        spans
            .iter()
            .any(|sp| sp.flags & md::CODE != 0 && sp.outer.start < col && col < sp.outer.end)
    }

    /// Opens a completion after typing `c` (now at `at`), where one applies.
    pub(crate) fn open_completion(&mut self, c: &str, at: usize, cx: &mut Context<Self>) {
        if self.in_code(at) {
            return;
        }
        let before = &self.text[self.lines[self.line_of(at)].start..at];
        let prev = before.chars().next_back();
        let kind = match c {
            "/" if prev.is_none_or(char::is_whitespace) => PopupKind::Slash,
            "@" if before.ends_with('[') || before.ends_with("[-") || before.ends_with("; ") => {
                PopupKind::Cite
            }
            "@" if !prev.is_some_and(|c| c.is_alphanumeric() || c == '_') => PopupKind::Ref,
            "\\" if before.is_empty() => PopupKind::Command,
            _ => return,
        };
        self.popup = Some(Popup {
            kind,
            at,
            selected: 0,
            anchor: None,
        });
        self.check_popup(false);
        cx.notify();
    }

    /// After typing in an `@word`, `/word` or `\word` with no popup open (closed with Esc,
    /// or the cursor came back into it), opens its completion again.
    pub(crate) fn reopen_completion(&mut self, cx: &mut Context<Self>) {
        let start = self.lines[self.line_of(self.head)].start;
        let before: Vec<(usize, char)> = self.text[start..self.head].char_indices().collect();
        for (i, c) in before.into_iter().rev() {
            if matches!(c, '@' | '/' | '\\') {
                self.open_completion(c.encode_utf8(&mut [0; 4]), start + i, cx);
                // A `/` can be in a citation key: look on for its `@`.
                if self.popup.is_some() || c != '/' {
                    return;
                }
            } else if !(c.is_alphanumeric() || matches!(c, '_' | ':' | '-' | '.')) {
                return;
            }
        }
    }

    /// Opens a choice for a widget at a window point.
    fn open_choice(
        &mut self,
        choice: Choice,
        items: Vec<(String, String)>,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.popup = Some(Popup {
            kind: PopupKind::Choice(choice, items),
            at: 0,
            selected: 0,
            anchor: Some(at),
        });
        cx.notify();
    }

    /// Closes a completion when the cursor has left its word (and a choice on any change);
    /// `typed` starts over at the top.
    pub(crate) fn check_popup(&mut self, typed: bool) {
        let Some(p) = self.popup.as_mut() else {
            return;
        };
        if typed {
            p.selected = 0;
        }
        let p = p.clone();
        let (trigger, ok_char): (u8, fn(char) -> bool) = match p.kind {
            PopupKind::Slash => (b'/', |c| c.is_alphanumeric() || c == '_'),
            PopupKind::Command => (b'\\', |c| c.is_alphanumeric() || c == '_'),
            PopupKind::Ref => (b'@', |c| {
                c.is_alphanumeric() || matches!(c, '_' | ':' | '-')
            }),
            PopupKind::Cite => (b'@', |c| {
                c.is_alphanumeric() || matches!(c, '_' | ':' | '-' | '.' | '/')
            }),
            PopupKind::Choice(..) => {
                self.popup = None;
                return;
            }
        };
        let ok = self.anchor == self.head
            && self.head > p.at
            && self.text.as_bytes().get(p.at) == Some(&trigger)
            && self.text[p.at + 1..self.head].chars().all(ok_char);
        if !ok || self.popup_items().is_none() {
            self.popup = None;
        }
    }

    /// ↑/↓ in the open popup; false if there's none.
    pub(crate) fn popup_move(&mut self, by: isize, cx: &mut Context<Self>) -> bool {
        let (Some(items), Some(p)) = (self.popup_items(), self.popup.as_mut()) else {
            return false;
        };
        p.selected = (p.selected as isize + by).rem_euclid(items.len() as isize) as usize;
        cx.notify();
        true
    }

    /// PageUp/PageDown in the open popup: a page of rows, stopping at the ends; false if
    /// there's none.
    pub(crate) fn popup_page(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        let (Some(items), Some(p)) = (self.popup_items(), self.popup.as_mut()) else {
            return false;
        };
        p.selected = if down {
            (p.selected + POPUP_ROWS - 1).min(items.len() - 1)
        } else {
            p.selected.saturating_sub(POPUP_ROWS - 1)
        };
        cx.notify();
        true
    }

    /// Takes the popup's highlighted item; false if there's none.
    pub(crate) fn popup_accept(&mut self, cx: &mut Context<Self>) -> bool {
        let (Some(items), Some(p)) = (self.popup_items(), self.popup.clone()) else {
            return false;
        };
        let id = items[p.selected.min(items.len() - 1)].id.clone();
        self.popup = None;
        let r = p.at..self.head;
        match p.kind {
            PopupKind::Slash => self.transact(cx, |e, cx| {
                e.edit(
                    vec![(r.clone(), String::new())],
                    Some((r.start, r.start)),
                    EditKind::Other,
                    cx,
                );
                e.insert_item(&id, cx);
            }),
            PopupKind::Command => self.transact(cx, |e, cx| {
                e.edit(
                    vec![(r.clone(), String::new())],
                    Some((r.start, r.start)),
                    EditKind::Other,
                    cx,
                );
                e.insert_page_break(cx);
            }),
            PopupKind::Ref => self.replace_range(r, &format!("@{id}"), cx),
            PopupKind::Cite if id == ADD_REFERENCE => {
                cx.emit(EditorEvent::SlashCommand(if self.cite_zotero {
                    "citeZotero"
                } else {
                    "newReference"
                }))
            }
            PopupKind::Cite => {
                let line_end = self.lines[self.line_of(r.end)].end;
                let closed = self.text[r.end..line_end].contains(']');
                let text = format!("@{id}{}", if closed { "" } else { "]" });
                let p = r.start + 1 + id.len();
                self.edit(vec![(r, text)], Some((p, p)), EditKind::Other, cx);
            }
            PopupKind::Choice(choice, _) => self.choose(choice, &id, cx),
        }
        true
    }

    /// Applies a widget choice.
    fn choose(&mut self, choice: Choice, id: &str, cx: &mut Context<Self>) {
        let line_range = |e: &Self, l: usize| e.lines[l].start..e.lines[l].end;
        match choice {
            Choice::CalloutKind(l) => {
                let text = self.line_text(l);
                let q = md::quote_prefix(text);
                let (Some(open), Some(close)) = (text[q..].find("[!"), text[q..].find(']')) else {
                    return;
                };
                let s = self.lines[l].start + q;
                let r = s + open + 2..s + close;
                self.edit(vec![(r, id.to_uppercase())], None, EditKind::Other, cx);
            }
            Choice::TocDepth(l) => {
                let Some((_, title)) = items::toc(self.line_text(l)) else {
                    return;
                };
                let depth = id.parse().unwrap_or(3);
                self.edit(
                    vec![(line_range(self, l), items::toc_source(depth, &title))],
                    None,
                    EditKind::Other,
                    cx,
                );
            }
            Choice::TocTitle(l) => {
                let Some((depth, title)) = items::toc(self.line_text(l)) else {
                    return;
                };
                let start = self.lines[l].start;
                match id {
                    "rename" => {
                        // Its heading written out, and selected to type over.
                        let name = if title.is_empty() { "Contents" } else { &title };
                        let src = format!(
                            "[TOC]{{{}title=\"{name}\"}}",
                            if depth != 3 {
                                format!("depth={depth} ")
                            } else {
                                String::new()
                            }
                        );
                        let at = start + src.len() - 2 - name.len();
                        self.edit(
                            vec![(line_range(self, l), src.clone())],
                            Some((at, at + name.len())),
                            EditKind::Other,
                            cx,
                        );
                    }
                    "remove" | "restore" => {
                        let t = if id == "remove" { "" } else { "Contents" };
                        self.edit(
                            vec![(line_range(self, l), items::toc_source(depth, t))],
                            None,
                            EditKind::Other,
                            cx,
                        );
                    }
                    _ => {}
                }
            }
            Choice::HeadingLevel(l) => {
                // The cursor in the heading, so the style goes on just its line.
                let p = self.lines[l].end;
                self.select(p, p, cx);
                let style = match id.parse() {
                    Ok(n @ 1..=6) => BlockStyle::Heading(n),
                    _ => BlockStyle::Normal,
                };
                self.set_block_style(style, cx);
            }
            Choice::Context(r) => match (id, r) {
                ("\u{1}cut", _) => self.cut(cx),
                ("\u{1}copy", _) => self.copy(cx),
                ("\u{1}paste", _) => self.paste(cx),
                ("\u{1}all", _) => {
                    self.select(0, self.text.len(), cx);
                    self.autoscroll = false;
                }
                ("\u{1}lookup", _) => {
                    if let Some(w) = self.lookup_word() {
                        let q: String = w
                            .bytes()
                            .map(|b| {
                                if b.is_ascii_alphanumeric() {
                                    (b as char).to_string()
                                } else {
                                    format!("%{b:02X}")
                                }
                            })
                            .collect();
                        cx.open_url(&format!("dict://{q}"));
                    }
                }
                ("\u{1}spell", _) => self.set_spell_check(!self.spell_on, cx),
                ("\u{1}learn" | "\u{1}ignore", Some(r)) => {
                    let word = &self.text[r];
                    if id == "\u{1}learn" {
                        spell::learn(word);
                    } else {
                        spell::ignore(word);
                    }
                    self.spell.clear();
                    self.invalidate();
                    cx.notify();
                }
                (guess, Some(r)) if !guess.starts_with('\u{1}') => {
                    let p = r.start + guess.len();
                    self.edit(
                        vec![(r, guess.to_string())],
                        Some((p, p)),
                        EditKind::Other,
                        cx,
                    );
                }
                _ => {}
            },
        }
    }

    // Blocks: moving, figures, quotes, folding.

    /// Moves lines (a block) to before line `target` (or, the line count, to the end), as a
    /// paragraph of its own.
    pub(crate) fn move_block(
        &mut self,
        lines: Range<usize>,
        target: usize,
        cx: &mut Context<Self>,
    ) {
        let n = self.lines.len();
        let (a, b) = (self.lines[lines.start].start, self.lines[lines.end - 1].end);
        let trail = self.text[b..].bytes().take_while(|&c| c == b'\n').count();
        let (ra, rb) = if b + trail < self.text.len() || a == 0 {
            (a, b + trail)
        } else {
            let lead = self.text[..a]
                .bytes()
                .rev()
                .take_while(|&c| c == b'\n')
                .count();
            (a - lead, b)
        };
        let p = if target >= n {
            self.text.len()
        } else {
            self.lines[target].start
        };
        if p >= ra && p <= rb {
            return;
        }
        let block = self.text[a..b].to_string();
        let (insert, lead) = if target >= n {
            let lead = if self.text.ends_with("\n\n") {
                ""
            } else if self.text.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            (format!("{lead}{block}"), lead.len())
        } else {
            (format!("{block}\n\n"), 0)
        };
        let at = if p < ra {
            p + lead
        } else {
            p - (rb - ra) + lead
        };
        self.edit(
            vec![(ra..rb, String::new()), (p..p, insert)],
            Some((at, at)),
            EditKind::Other,
            cx,
        );
    }

    /// Sets (or removes) an attribute in line l's `{…}`.
    pub(crate) fn set_line_attr(
        &mut self,
        l: usize,
        key: &str,
        value: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let r = self.lines[l].start..self.lines[l].end;
        let new = items::set_attr(self.line_text(l), key, value);
        self.edit(vec![(r, new)], None, EditKind::Other, cx);
    }

    /// The line of a figure that holds its attributes: a grid's caption line, else its first.
    fn figure_attr_line(&self, b: &BlockSpan) -> usize {
        match b.block {
            Block::Grid { caption: true } => b.lines.end - 1,
            _ => b.lines.start,
        }
    }

    /// Folds a quote or callout to its first line, or unfolds it.
    pub(crate) fn toggle_fold(&mut self, first: usize, cx: &mut Context<Self>) {
        let at = self.lines[first].start;
        match self.folds.iter().position(|&f| f == at) {
            Some(i) => {
                self.folds.remove(i);
            }
            None => self.folds.push(at),
        }
        if let Some(b) = self.block_at(first) {
            let end = b.lines.end;
            self.doc.folded[first + 1..end].fill(self.folds.contains(&at));
        }
        if self.doc.folded[self.line_of(self.head)] || self.doc.folded[self.line_of(self.anchor)] {
            let p = self.lines[first].end;
            self.select(p, p, cx);
        }
        self.view.keys = vec![0; self.lines.len()];
        self.view.heights = (0..self.lines.len()).map(|i| self.estimate(i)).collect();
        cx.notify();
    }

    /// What the delete dialog calls a block: "Figure 2", "this code block", "the page break"…
    pub(crate) fn block_delete_name(&self, b: &BlockSpan) -> String {
        // A figure inside a quote is numbered but isn't the quote.
        let item = self.doc.items.iter().find(|i| {
            i.lines == b.lines
                && matches!(
                    (&b.block, i.kind),
                    (Block::Picture | Block::Grid { .. }, ItemKind::Figure)
                        | (Block::Table { .. }, ItemKind::Table)
                        | (Block::Math, ItemKind::Equation)
                )
        });
        if let Some(i) = item {
            return format!("{} {}", i.kind.name(), i.number);
        }
        match b.block {
            Block::Code => "this code block",
            Block::Quote => "this quote",
            Block::Callout(_) => "this callout",
            Block::Picture | Block::Grid { .. } => "this figure",
            Block::Table { .. } => "this table",
            Block::Math => "this equation",
            Block::Toc => "the table of contents",
            Block::PageBreak => "the page break",
        }
        .into()
    }

    /// A quote's or callout's lines and the blank lines after them, as ⌘⌫ would delete them.
    fn quote_bytes(&self, lines: &Range<usize>) -> Range<usize> {
        let r = self.bytes_of(lines);
        let end = r.end
            + self.text[r.end..]
                .bytes()
                .take_while(|&c| c == b'\n')
                .count();
        r.start..end
    }

    /// What a widget button does when clicked.
    pub(crate) fn apply_hot(&mut self, hot: Hot, at: Point<Pixels>, cx: &mut Context<Self>) {
        match hot {
            Hot::Grip(lines) => {
                self.drag = Some(Drag::Move {
                    lines,
                    target: None,
                })
            }
            Hot::Align(l, a) => self.set_line_attr(l, "align", (a != "center").then_some(a), cx),
            Hot::Resize(l) => {
                if let Some((origin, centered, avail)) = self.picture_geometry(l) {
                    self.drag = Some(Drag::Resize {
                        line: l,
                        origin,
                        centered,
                        avail,
                        pct: 100.,
                    });
                }
            }
            Hot::Unquote(l) => {
                let changes = self.unquote_at(l);
                self.edit(changes, None, EditKind::Other, cx);
            }
            Hot::DeleteBlock(lines) => {
                let range = self.quote_bytes(&lines);
                let broken = referenced_labels(
                    &self.text[range.clone()],
                    &[&self.text[..range.start], &self.text[range.end..]],
                );
                let name = self
                    .block_at(lines.start)
                    .map_or("this block".into(), |b| self.block_delete_name(b));
                cx.emit(EditorEvent::ConfirmDeleteBlock {
                    range,
                    broken,
                    name,
                });
            }
            Hot::Fold(l) => self.toggle_fold(l, cx),
            Hot::TocDepth(l) => {
                let items = (1..=6)
                    .map(|d| {
                        let label = if d == 1 {
                            "Level 1 only".to_string()
                        } else {
                            format!("Levels 1–{d}")
                        };
                        (d.to_string(), label)
                    })
                    .collect();
                self.open_choice(Choice::TocDepth(l), items, at, cx);
            }
            Hot::Cite(key, locator, action) => {
                self.view.card = None;
                cx.emit(EditorEvent::CiteAction {
                    key,
                    locator,
                    action,
                });
            }
            Hot::Card => {}
            Hot::HeadingLevel(l) => {
                let level = match self.lines[l].kind {
                    Kind::Heading(n) => n,
                    _ => 0,
                };
                // With "Make ## the top-level heading", ## is Heading 1, ### Heading 2…
                let levels: &[(u8, &str)] = if self.top_level_h2 {
                    &[
                        (2, "Heading 1"),
                        (3, "Heading 2"),
                        (4, "Heading 3"),
                        (0, "Text"),
                    ]
                } else {
                    &[
                        (1, "Heading 1"),
                        (2, "Heading 2"),
                        (3, "Heading 3"),
                        (4, "Heading 4"),
                        (0, "Text"),
                    ]
                };
                let items = levels
                    .iter()
                    .map(|(n, s)| (n.to_string(), s.to_string()))
                    .collect();
                self.open_choice(Choice::HeadingLevel(l), items, at, cx);
                if let Some(p) = self.popup.as_mut() {
                    p.selected = levels.iter().position(|x| x.0 == level).unwrap_or(0);
                }
            }
            Hot::TocTitle(l) => {
                let titled = items::toc(self.line_text(l)).is_some_and(|t| !t.1.is_empty());
                let mut items = vec![("rename".to_string(), "Rename Heading".to_string())];
                items.push(if titled {
                    ("remove".into(), "Remove Heading".into())
                } else {
                    ("restore".into(), "Show Heading".into())
                });
                self.open_choice(Choice::TocTitle(l), items, at, cx);
            }
        }
        cx.notify();
    }

    /// A picture line's left edge (or middle, centered) in window x, whether it's centered,
    /// and the room it has.
    fn picture_geometry(&self, l: usize) -> Option<(f32, bool, f32)> {
        let text = self.line_text(l);
        let avail = self.view.width - 24.;
        let (_, _, frac) = md::image_line(text)?;
        let left = self.view.text_x + 12.;
        Some(match items::attr(text, "align") {
            Some("left") => (left, false, avail),
            Some("right") => (left + avail - avail * frac.unwrap_or(1.), false, avail),
            _ => (left + avail / 2., true, avail),
        })
    }

    // The mouse.

    /// The inline piece (reference, note, citation) under a window point on a line drawn
    /// with its marks hidden.
    pub(crate) fn sub_at(&mut self, p: Point<Pixels>, window: &Window) -> Option<(usize, Sub)> {
        let tops = &self.view.tops;
        let y = p.y.as_f32() - self.view.bounds.top().as_f32() + self.scroll_y();
        if tops.len() < 2 || y < tops[0] || y >= tops[tops.len() - 1] {
            return None;
        }
        let l = line_at(tops, y);
        let top = tops[l];
        if self.show_markdown {
            return None;
        }
        let subs = self.extras(l).subs;
        let s = self.shaped(l, window);
        let x = p.x.as_f32() - self.view.text_x;
        subs.into_iter()
            .find(|sub| {
                let (x0, y0) = s.caret(sub.range.start);
                let (x1, _) = s.caret(sub.range.end);
                x >= x0 && x <= x1 && y >= top + y0 && y < top + y0 + s.lh
            })
            .map(|sub| (l, sub))
    }

    /// What a click on a widget does; true if it took the click.
    pub(crate) fn widget_click(
        &mut self,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some((_, hot)) = self
            .view
            .hot
            .iter()
            .find(|(b, _)| b.contains(&ev.position))
            .cloned()
        {
            self.apply_hot(hot, ev.position, cx);
            return true;
        }
        if ev.modifiers.shift || self.show_markdown {
            return false;
        }
        if let Some((l, sub)) = self.sub_at(ev.position, window) {
            let start = self.lines[l].start;
            let range = start + sub.range.start..start + sub.range.end;
            let src = &self.text[range.clone()];
            let event = if src.starts_with("[!") {
                let items = CALLOUTS
                    .iter()
                    .map(|k| (k.to_string(), title_case(k)))
                    .collect();
                self.open_choice(Choice::CalloutKind(l), items, ev.position, cx);
                return true;
            } else if src.starts_with('@') {
                EditorEvent::EditCrossRef(range)
            } else if let Some(mark) = self.note_head(l, &sub.range) {
                // A note's head goes back to its mark.
                if let Some(p) = mark {
                    self.select(p, p, cx);
                }
                return true;
            } else if src.starts_with("[^") {
                EditorEvent::EditFootnote(range)
            } else if src.starts_with('[') {
                EditorEvent::EditCitation(range)
            } else {
                // Inline math.
                if ev.click_count < 2 {
                    return false;
                }
                EditorEvent::EditEquation(range)
            };
            cx.emit(event);
            return true;
        }
        let y = ev.position.y.as_f32() - self.view.bounds.top().as_f32() + self.scroll_y();
        let tops = &self.view.tops;
        if tops.len() < 2 || y < tops[0] || y >= tops[tops.len() - 1] {
            return false;
        }
        let l = line_at(tops, y);
        if self.lines[l].kind == Kind::Meta {
            cx.emit(EditorEvent::EditProperties);
            return true;
        }
        let Some(b) = self.block_at(l).cloned() else {
            return false;
        };
        if !widget(&b.block) {
            return false;
        }
        // A citation or footnote in its caption opens its own dialog.
        if let Some(r) = self.caption_piece_at(b.lines.start, &b, ev.position, window) {
            cx.emit(if self.text[r.clone()].starts_with("[^") {
                EditorEvent::EditFootnote(r)
            } else {
                EditorEvent::EditCitation(r)
            });
            return true;
        }
        let range = self.bytes_of(&b.lines);
        let event = match b.block {
            Block::Picture | Block::Grid { .. } => EditorEvent::EditFigure(range),
            Block::Table { .. } => EditorEvent::EditTable(range),
            Block::Math if ev.click_count >= 2 => EditorEvent::EditEquation(range),
            Block::Math => return true,
            _ => return false,
        };
        cx.emit(event);
        true
    }

    /// A footnote's head (`[^x]:` at line l's start, its piece at `r`): where its mark ends
    /// (one outside notes first), or None for a note nothing marks; None if it's no head.
    fn note_head(&self, l: usize, r: &Range<usize>) -> Option<Option<usize>> {
        let text = self.line_text(l);
        let label = text[r.clone()].strip_prefix("[^")?.strip_suffix(']')?;
        if r.start != 0 || !text[r.end..].starts_with(':') {
            return None;
        }
        let notes = &self.doc.notes.notes;
        let mut marks = self.doc.notes.marks.iter().filter(|m| m.1 == label);
        let first = marks.clone().next();
        let mark = marks
            .find(|m| !notes.iter().any(|n| n.range.contains(&m.0.start)))
            .or(first);
        Some(mark.map(|m| m.0.end))
    }

    /// Right-click (or ⌃-click): the context menu. The cursor moves to the point unless it's in
    /// the selection; on a misspelled word, its guesses and Learn/Ignore Spelling come first.
    pub(crate) fn context_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = self.offset_at(at, window);
        let sel = self.sel();
        if sel.is_empty() || p < sel.start || p > sel.end {
            self.select(p, p, cx);
        }
        let l = self.line_of(p);
        let start = self.lines[l].start;
        let word = self
            .spell_on
            .then(|| self.spell.get(&hash(self.line_text(l))))
            .flatten()
            .and_then(|w| {
                w.iter()
                    .find(|r| r.start + start <= p && p <= r.end + start)
            })
            .map(|r| start + r.start..start + r.end);
        let item = |id: &str, label: &str| (id.to_string(), label.to_string());
        let mut items = Vec::new();
        if let Some(r) = &word {
            items.extend(
                spell::guesses(&self.text[r.clone()])
                    .into_iter()
                    .map(|g| (g.clone(), g)),
            );
            if items.is_empty() {
                items.push(item("\u{1}none", "No Guesses Found"));
            }
            items.push(item("\u{1}learn", "Learn Spelling"));
            items.push(item("\u{1}ignore", "Ignore Spelling"));
        }
        if !self.sel().is_empty() {
            items.push(item("\u{1}cut", "Cut"));
            items.push(item("\u{1}copy", "Copy"));
        }
        items.push(item("\u{1}paste", "Paste"));
        items.push(item("\u{1}all", "Select All"));
        if cfg!(target_os = "macos")
            && let Some(w) = self.lookup_word()
        {
            let w: String = w.chars().take(24).collect();
            items.push(item("\u{1}lookup", &format!("Look Up “{w}”")));
        }
        let check = if self.spell_on { "✓ " } else { "    " };
        items.push(item(
            "\u{1}spell",
            &format!("{check}Check Spelling While Typing"),
        ));
        self.open_choice(Choice::Context(word), items, at, cx);
    }

    /// What Look Up looks up: the selection (within a line), or the word at the cursor.
    fn lookup_word(&self) -> Option<String> {
        let sel = self.sel();
        let r = if sel.is_empty() {
            self.word_at(sel.start)
        } else {
            sel
        };
        let s = self.text[r].trim();
        (is_word(s) && !s.contains('\n') && s.len() <= 200).then(|| s.to_string())
    }

    /// Follows the mouse in a drag; true if there's one.
    pub(crate) fn drag_move(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let y = p.y.as_f32() - self.view.bounds.top().as_f32() + self.scroll_y();
        let t = match &self.drag {
            None => return false,
            Some(Drag::Move { lines, .. }) => self.drop_target(y, lines),
            Some(_) => None,
        };
        let Some(drag) = self.drag.as_mut() else {
            return false;
        };
        match drag {
            Drag::Move { target, .. } => *target = t,
            Drag::Resize {
                origin,
                centered,
                avail,
                pct,
                ..
            } => {
                let w = if *centered {
                    2. * (p.x.as_f32() - *origin)
                } else {
                    p.x.as_f32() - *origin
                };
                *pct = (w / *avail * 100.).clamp(10., 100.);
            }
        }
        cx.notify();
        true
    }

    /// The paragraph start nearest content height y to drop lines at (the line count for
    /// the end); none within the lines themselves.
    fn drop_target(&self, y: f32, lines: &Range<usize>) -> Option<usize> {
        let tops = &self.view.tops;
        let n = self.lines.len();
        let body = self.body_line();
        (body..=n)
            .filter(|&t| {
                (t == n
                    || (self.lines[t].kind != Kind::Blank
                        && (t == 0 || self.lines[t - 1].kind == Kind::Blank)))
                    && !(lines.start..=lines.end).contains(&t)
                    && !(t > lines.end && (lines.end..t).all(|i| self.lines[i].kind == Kind::Blank))
            })
            .min_by(|&a, &b| {
                let d = |t: usize| (tops.get(t).copied().unwrap_or(0.) - y).abs();
                d(a).total_cmp(&d(b))
            })
    }

    /// While a block or text is dragged within 48px of the top or bottom, scrolls that way,
    /// the drop mark following.
    pub(crate) fn drag_autoscroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let moving = matches!(self.drag, Some(Drag::Move { .. }));
        if !moving && !matches!(self.text_drag, Some((_, Some(_)))) {
            return;
        }
        const EDGE: f32 = 48.;
        let b = self.view.bounds;
        let (y, top, bottom) = (
            self.mouse.y.as_f32(),
            b.top().as_f32() + EDGE,
            b.bottom().as_f32() - EDGE,
        );
        let dy = if y < top {
            y - top
        } else if y > bottom {
            y - bottom
        } else {
            return;
        };
        self.scroll_by((dy / 2.).clamp(-24., 24.), cx);
        if moving {
            self.drag_move(self.mouse, cx);
        } else {
            let p = self.offset_at(self.mouse, window);
            let p = self.clamp(p);
            if let Some((_, drop)) = self.text_drag.as_mut() {
                *drop = Some(p);
            }
        }
        window.request_animation_frame();
    }

    /// Esc during a drag: the block or text stays where it was; true if there was one.
    pub(crate) fn cancel_drag(&mut self, cx: &mut Context<Self>) -> bool {
        if self.drag.take().is_none() && self.text_drag.take().is_none() {
            return false;
        }
        cx.notify();
        true
    }

    /// Ends a drag: the move or resize goes in; true if there was one.
    pub(crate) fn drag_end(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        match drag {
            Drag::Move {
                lines,
                target: Some(t),
            } => self.move_block(lines, t, cx),
            Drag::Resize { line, pct, .. } => {
                let w = format!("{}%", pct.round() as u32);
                self.set_line_attr(line, "width", Some(&w), cx);
            }
            _ => {}
        }
        cx.notify();
        true
    }

    // Drawing.

    /// Widget buttons for the block under the mouse, the drag's mark, and a tooltip; records
    /// the buttons for clicks.
    pub(crate) fn overlay(
        &mut self,
        window: &Window,
    ) -> (Vec<PaintQuad>, Vec<OverlayText>, Vec<OverlayImage>) {
        let t = theme::theme();
        let mut quads = Vec::new();
        let mut texts = Vec::new();
        let mut images = Vec::new();
        let mut hot = Vec::new();
        let b = self.view.bounds;
        let (tx, width) = (self.view.text_x, self.view.width);
        let top_of = |e: &Self, l: usize| b.top().as_f32() - e.scroll_y() + e.view.tops[l];
        let label = |s: &str, size: f32, color: Hsla| {
            layout::shape_line(
                window.text_system(),
                s.to_string(),
                size,
                theme::UI_FONT,
                color,
            )
        };
        let mut button =
            |x: f32, y: f32, glyph: &str, h: Hot, hot: &mut Vec<(Bounds<Pixels>, Hot)>| {
                let r = bounds(x, y, 22., 22.);
                quads.push(gpui::quad(
                    r,
                    gpui::Corners::all(gpui::px(5.)),
                    t.surface,
                    gpui::Edges::all(gpui::px(1.)),
                    t.border,
                    gpui::BorderStyle::Solid,
                ));
                let g = label(glyph, 13., t.ink);
                let gw = g.width().as_f32();
                texts.push((
                    gpui::point(gpui::px(x + (22. - gw) / 2.), gpui::px(y + 1.)),
                    20.,
                    g,
                ));
                hot.push((r, h));
            };

        // The block under the mouse.
        let m = self.mouse;
        let my = m.y.as_f32() - b.top().as_f32() + self.scroll_y();
        let tops_ok = self.view.tops.len() >= 2;
        let in_column = m.x.as_f32() > tx - 48. && m.x.as_f32() < tx + width + 48.;
        let hover_line = (tops_ok && in_column && b.contains(&m) && self.drag.is_none())
            .then(|| line_at(&self.view.tops, my.max(0.)));
        let hovered = hover_line.and_then(|l| self.block_at(l).cloned());
        // What hovering the line says without a button: a bad equation, the properties card.
        let mut line_tip = None;
        if let Some(l) = hover_line
            && !self.hidden(l)
        {
            match self.lines[l].kind {
                Kind::Heading(_) if self.block_at(l).is_none() => {
                    let s = self.shaped(l, window);
                    let y = top_of(self, l) + s.pad_top + (s.lh - 22.) / 2.;
                    button(tx - 34., y, "#", Hot::HeadingLevel(l), &mut hot);
                }
                Kind::Meta if !self.show_markdown => {
                    line_tip = Some("Document properties: edit title, author and more")
                }
                _ => {}
            }
        }
        if let Some(blk) = hovered
            && !self.hidden(blk.lines.start)
        {
            let first = blk.lines.start;
            let y = top_of(self, first);
            let shown = !self.show_markdown;
            button(
                tx - 34.,
                y + 4.,
                "⠿",
                Hot::Grip(blk.lines.clone()),
                &mut hot,
            );
            match &blk.block {
                Block::Picture | Block::Grid { .. } if shown => {
                    button(
                        tx + width + 6.,
                        y + 2.,
                        "×",
                        Hot::DeleteBlock(blk.lines.clone()),
                        &mut hot,
                    );
                    let al_line = self.figure_attr_line(&blk);
                    let x = tx + width - 3. * 26.;
                    for (i, (a, g)) in [("left", "⇤"), ("center", "↔"), ("right", "⇥")]
                        .into_iter()
                        .enumerate()
                    {
                        button(
                            x + i as f32 * 26.,
                            y + 10.,
                            g,
                            Hot::Align(al_line, a),
                            &mut hot,
                        );
                    }
                    if blk.block == Block::Picture {
                        let s = self.shaped(first, window);
                        if let layout::Widget::Picture {
                            top,
                            width: w,
                            height: h,
                            align,
                            ..
                        } = &s.widget
                        {
                            let px = tx + 12. + (width - 24. - w) * align + w;
                            let r = bounds(px - 7., y + top + h - 7., 12., 12.);
                            quads.push(gpui::quad(
                                r,
                                gpui::Corners::all(gpui::px(2.)),
                                t.accent,
                                gpui::Edges::all(gpui::px(1.)),
                                t.surface,
                                gpui::BorderStyle::Solid,
                            ));
                            hot.push((r, Hot::Resize(first)));
                        }
                    }
                }
                Block::Toc if shown => {
                    button(
                        tx + width + 6.,
                        y + 2.,
                        "×",
                        Hot::DeleteBlock(blk.lines.clone()),
                        &mut hot,
                    );
                    let h = self.view.heights[first];
                    hot.push((
                        bounds(tx + width - 140., y + 4., 140., h - 8.),
                        Hot::TocDepth(first),
                    ));
                    hot.push((
                        bounds(tx, y + 4., width - 150., h - 8.),
                        Hot::TocTitle(first),
                    ));
                }
                Block::Math if shown => {
                    let strs: Vec<&str> = blk.lines.clone().map(|i| self.line_text(i)).collect();
                    let shifted = BlockSpan {
                        lines: 0..strs.len(),
                        block: Block::Math,
                    };
                    let key = (items::math_tex(&strs, &shifted), true);
                    if matches!(self.math.get(&key), Some(Picture::Failed)) {
                        line_tip = Some("Invalid TeX: this equation can't be read");
                    }
                    button(
                        tx + width + 6.,
                        y + 2.,
                        "×",
                        Hot::DeleteBlock(blk.lines.clone()),
                        &mut hot,
                    );
                }
                // Right of the column, as the code block's.
                Block::Table { .. } | Block::PageBreak if shown => button(
                    tx + width + 6.,
                    y + 2.,
                    "×",
                    Hot::DeleteBlock(blk.lines.clone()),
                    &mut hot,
                ),
                // Just right of the code's band: its language shows at the band's right end.
                Block::Code => button(
                    tx + width + 6.,
                    y + 2.,
                    "×",
                    Hot::DeleteBlock(blk.lines.clone()),
                    &mut hot,
                ),
                Block::Quote | Block::Callout(_) => {
                    let x = tx + width - 3. * 26.;
                    let folded = self.folds.contains(&self.lines[first].start);
                    button(x, y + 2., "¶", Hot::Unquote(first), &mut hot);
                    button(
                        x + 26.,
                        y + 2.,
                        "×",
                        Hot::DeleteBlock(blk.lines.clone()),
                        &mut hot,
                    );
                    button(
                        x + 52.,
                        y + 2.,
                        if folded { "▸" } else { "▾" },
                        Hot::Fold(first),
                        &mut hot,
                    );
                }
                _ => {}
            }
        }

        // A drag's mark: where the block would go, or the picture's new size.
        match &self.drag {
            Some(Drag::Move {
                target: Some(t_), ..
            }) => {
                let y = b.top().as_f32() - self.scroll_y()
                    + self.view.tops.get(*t_).copied().unwrap_or(0.)
                    - 2.;
                quads.push(gpui::fill(bounds(tx - 8., y, width + 16., 3.), t.accent));
            }
            Some(Drag::Resize {
                line,
                origin,
                centered,
                avail,
                pct,
            }) => {
                let w = avail * pct / 100.;
                let x = if *centered { origin - w / 2. } else { *origin };
                let y = top_of(self, *line) + 18.;
                quads.push(gpui::outline(
                    bounds(x, y, w, self.view.heights[*line] - 60.),
                    t.accent,
                    gpui::BorderStyle::Dashed,
                ));
                let g = label(&format!("{}%", pct.round()), 12., t.accent_ink);
                texts.push((gpui::point(gpui::px(x + 6.), gpui::px(y + 4.)), 18., g));
            }
            _ => {}
        }

        // A citation's hover card: the citation under the mouse's, or the one the mouse is on.
        let on_card = self
            .view
            .card
            .as_ref()
            .filter(|(r, ..)| r.dilate(gpui::px(6.)).contains(&m))
            .map(|(_, l, r)| (*l, r.clone()));
        let cite = (self.drag.is_none() && b.contains(&m))
            .then(|| self.sub_at(m, window))
            .flatten()
            .filter(|(l, s)| {
                let src = &self.line_text(*l)[s.range.clone()];
                src.starts_with('[') && !src.starts_with("[^") && !src.starts_with("[!")
            })
            .map(|(l, s)| (l, s.range));
        self.view.card = None;
        if let Some((l, range)) = on_card.or(cite)
            && l < self.lines.len()
            && range.end <= self.line_text(l).len()
        {
            let card = self.cite_card(l, range, window, &mut quads, &mut texts);
            hot.splice(0..0, card);
        }

        // A tooltip: the button's, or the inline piece's.
        let in_card = self
            .view
            .card
            .as_ref()
            .is_some_and(|(r, ..)| r.contains(&m));
        let tip = hot
            .iter()
            .find(|(r, _)| r.contains(&m))
            .map(|(_, h)| h.tip().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                if self.drag.is_some() || !b.contains(&m) || in_card {
                    return None;
                }
                let Some((l, sub)) = self.sub_at(m, window) else {
                    return self
                        .link_under(m, window)
                        .map(|(_, url)| format!("{url}\nClick to edit the link"))
                        .or(line_tip.map(str::to_string));
                };
                let text = self.line_text(l);
                let src = &text[sub.range.clone()];
                if self
                    .note_head(l, &sub.range)
                    .is_some_and(|mark| mark.is_some())
                {
                    return Some("Footnote: click to go back to its mark in the text".into());
                }
                self.sub_tip(src)
            });
        // A reference to a figure shows its pictures under the tooltip.
        let on_button = hot.iter().any(|(r, _)| r.contains(&m));
        let preview = if tip.is_some() && !on_button && !in_card && self.drag.is_none() {
            self.figure_preview(m, window)
        } else {
            Vec::new()
        };
        if let Some(tip) = tip {
            let lines: Vec<ShapedLine> = tip.lines().map(|s| label(s, 12., t.surface)).collect();
            let w = lines.iter().map(|g| g.width().as_f32()).fold(0., f32::max) + 16.;
            let x = (m.x.as_f32() + 12.).min(b.right().as_f32() - w - 4.);
            let y = m.y.as_f32() + 18.;
            if !preview.is_empty() {
                const H: f32 = 160.;
                const MAX_W: f32 = 380.;
                const PAD: f32 = 6.;
                const GAP: f32 = 6.;
                // Each picture at height H, side by side, shrunk together to fit MAX_W.
                let widths: Vec<f32> = preview
                    .iter()
                    .map(|img| {
                        let s = img.size(0);
                        H * s.width.0 as f32 / (s.height.0 as f32).max(1.)
                    })
                    .collect();
                let gaps = GAP * (widths.len() - 1) as f32;
                let scale = ((MAX_W - gaps) / widths.iter().sum::<f32>()).min(1.);
                let (cw, ch) = (
                    widths.iter().sum::<f32>() * scale + gaps + 2. * PAD,
                    H * scale + 2. * PAD,
                );
                let cx = (m.x.as_f32() + 12.)
                    .min(b.right().as_f32() - cw - 4.)
                    .max(b.left().as_f32() + 4.);
                let below = y + 2. + 20. * lines.len() as f32 + 4.;
                // Above the pointer when it doesn't fit below.
                let cy = if below + ch <= b.bottom().as_f32() {
                    below
                } else {
                    (m.y.as_f32() - 8. - ch).max(b.top().as_f32())
                };
                quads.push(gpui::quad(
                    bounds(cx, cy, cw, ch),
                    gpui::Corners::all(gpui::px(8.)),
                    t.surface,
                    gpui::Edges::all(gpui::px(1.)),
                    t.border_strong,
                    gpui::BorderStyle::Solid,
                ));
                let mut ix = cx + PAD;
                for (img, w) in preview.into_iter().zip(widths) {
                    let w = w * scale;
                    images.push((bounds(ix, cy + PAD, w, H * scale), img));
                    ix += w + GAP;
                }
            }
            quads.push(gpui::quad(
                bounds(x, y, w, 2. + 20. * lines.len() as f32),
                gpui::Corners::all(gpui::px(5.)),
                t.ink,
                gpui::Edges::default(),
                t.ink,
                gpui::BorderStyle::Solid,
            ));
            for (i, g) in lines.into_iter().enumerate() {
                let gy = y + 1. + 20. * i as f32;
                texts.push((gpui::point(gpui::px(x + 8.), gpui::px(gy)), 20., g));
            }
        }
        self.view.hot = hot;
        (quads, texts, images)
    }

    /// The loaded pictures of the figure a reference under `m` points to.
    fn figure_preview(&mut self, m: Point<Pixels>, window: &Window) -> Vec<Arc<gpui::RenderImage>> {
        let Some((l, sub)) = self.sub_at(m, window) else {
            return Vec::new();
        };
        let Some(label) = self.line_text(l)[sub.range].strip_prefix('@') else {
            return Vec::new();
        };
        let Some(item) = self
            .doc
            .items
            .iter()
            .find(|i| i.kind == ItemKind::Figure && i.label == label)
        else {
            return Vec::new();
        };
        item.lines
            .clone()
            .flat_map(|l| self.picture_urls(l))
            .filter_map(|u| match self.pictures.get(&*u) {
                Some(Picture::Ready(img)) => Some(img.clone()),
                _ => None,
            })
            .collect()
    }

    /// The link under a window point on a line drawn with its marks hidden: its range and URL.
    pub(crate) fn link_under(
        &mut self,
        m: Point<Pixels>,
        window: &Window,
    ) -> Option<(Range<usize>, String)> {
        if self.show_markdown || !self.view.bounds.contains(&m) {
            return None;
        }
        let p = self.offset_at(m, window);
        let (range, _, url) = self.link_at(p)?;
        Some((range, url))
    }

    /// A caption as it reads: citations as who and when, footnote marks as their numbers,
    /// styled as in table cells.
    fn caption_text(&self, raw: &str) -> layout::Cell {
        let (text, pieces) = self.caption_pieces(raw);
        let (mut runs, mut at) = (Vec::new(), 0);
        for (shown, _, flags) in pieces {
            if shown.start > at {
                runs.push((shown.start - at, 0));
            }
            runs.push((shown.len(), flags));
            at = shown.end;
        }
        if text.len() > at {
            runs.push((text.len() - at, 0));
        }
        (text, runs)
    }

    /// A caption as it reads, and where each citation and footnote mark is in it: (where it
    /// shows, where it is in `raw`, its `md` flags or `BROKEN`).
    fn caption_pieces(&self, raw: &str) -> (String, Vec<CaptionPiece>) {
        let mut out = String::new();
        let mut pieces = Vec::new();
        let mut at = 0;
        while let Some(p) = raw[at..].find(['[', '@']).map(|p| at + p) {
            let end = if raw[p..].starts_with('@') {
                let word = raw[..p]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '/');
                (!word)
                    .then(|| md::narrative_len(&raw[p..]))
                    .flatten()
                    .map(|n| p + n)
            } else {
                raw[p..].find(']').map(|e| p + e + 1)
            };
            let Some(end) = end else {
                out.push_str(&raw[at..=p]);
                at = p + 1;
                continue;
            };
            let src = &raw[p..end];
            let shown = match src.strip_prefix("[^").and_then(|s| s.strip_suffix(']')) {
                Some(label) => Some(match self.doc.notes.numbers.get(label) {
                    Some(n) => (n.to_string(), md::FOOTNOTE | md::BOLD),
                    None => ("?".into(), md::REF | layout::BROKEN),
                }),
                None if src.starts_with('@') || md::is_citation(src) => {
                    let broken = items::cite_keys(src)
                        .iter()
                        .any(|k| self.cite_missing.contains(*k));
                    match self.cite_texts.get(src) {
                        Some(t) if !broken => Some((t.clone(), md::REF)),
                        t if broken => Some((
                            t.cloned().unwrap_or_else(|| src.to_string()),
                            md::REF | layout::BROKEN,
                        )),
                        _ => None,
                    }
                }
                None => None,
            };
            let Some((shown, flags)) = shown else {
                out.push_str(&raw[at..=p]);
                at = p + 1;
                continue;
            };
            out.push_str(&raw[at..p]);
            pieces.push((out.len()..out.len() + shown.len(), p..end, flags));
            out.push_str(&shown);
            at = end;
        }
        out.push_str(&raw[at..]);
        (out, pieces)
    }

    /// The citation or footnote mark under a window point in the caption of the figure or
    /// table drawn by line `l`: its range in the text.
    fn caption_piece_at(
        &mut self,
        l: usize,
        b: &BlockSpan,
        p: Point<Pixels>,
        window: &Window,
    ) -> Option<Range<usize>> {
        // The caption's source, where it is in the text, and what shows before it.
        let (raw, at, prefix) = match b.block {
            Block::Picture => {
                let text = self.line_text(l);
                let (cap, ..) = md::image_line(text)?;
                (
                    text[cap.clone()].to_string(),
                    self.lines[l].start + cap.start,
                    String::new(),
                )
            }
            Block::Grid { .. } | Block::Table { .. } => {
                let i = self
                    .doc
                    .items
                    .iter()
                    .find(|i| i.lines == b.lines && !i.caption.is_empty())?;
                let bytes = self.bytes_of(&b.lines);
                let at = bytes.start + self.text[bytes].rfind(&i.caption)?;
                (
                    i.caption.clone(),
                    at,
                    format!("{} {}: ", i.kind.name(), i.number),
                )
            }
            _ => return None,
        };
        let s = self.shaped(l, window);
        let y = self.view.bounds.top().as_f32() - self.scroll_y() + self.view.tops[l];
        let (caption, top) = match &s.widget {
            layout::Widget::Picture {
                top,
                height,
                caption,
                ..
            } => (caption, y + top + height + 8.),
            layout::Widget::Grid {
                caption, caption_y, ..
            } => (caption, y + caption_y),
            layout::Widget::Table {
                row_h,
                rows,
                caption,
                ..
            } => (caption, y + 10. + row_h * *rows as f32 + 8.),
            _ => return None,
        };
        // The wrapped row under the pointer, centered as `element::paint` draws it.
        let ul = &caption.unwrapped_layout;
        let mut starts = vec![0];
        starts.extend(
            caption
                .wrap_boundaries()
                .iter()
                .map(|b| ul.runs[b.run_ix].glyphs[b.glyph_ix].index),
        );
        let dy = p.y.as_f32() - top;
        if dy < 0. {
            return None;
        }
        let row = (dy / layout::CAPTION_LH) as usize;
        let start = *starts.get(row)?;
        let (a, b) = (
            ul.x_for_index(start).as_f32(),
            starts
                .get(row + 1)
                .map_or(ul.width, |&e| ul.x_for_index(e))
                .as_f32(),
        );
        let x0 = self.view.text_x + 12. + (self.view.width - 24. - (b - a)) / 2.;
        let i = ul
            .index_for_x(gpui::px(a + p.x.as_f32() - x0))?
            .checked_sub(prefix.len())?;
        let (_, pieces) = self.caption_pieces(&raw);
        let (_, r, _) = pieces.into_iter().find(|(shown, ..)| shown.contains(&i))?;
        Some(at + r.start..at + r.end)
    }

    /// What hovering an inline piece reads.
    fn sub_tip(&self, src: &str) -> Option<String> {
        if let Some(label) = src.strip_prefix('@') {
            return Some(match self.doc.items.iter().find(|i| i.label == label) {
                Some(i) if i.caption.is_empty() => format!("{} {}", i.kind.name(), i.number),
                Some(i) => format!("{} {}: {}", i.kind.name(), i.number, i.caption),
                None => format!("Broken reference: nothing is labelled {label}"),
            });
        }
        if let Some(label) = src.strip_prefix("[^").and_then(|s| s.strip_suffix(']')) {
            return Some(match self.doc.notes.note(label) {
                Some(n) if self.doc.notes.numbers.contains_key(label) => n.text.clone(),
                Some(_) => format!("Unused note: nothing in the text marks {label}"),
                None => format!("Missing footnote: no note is labelled {label}"),
            });
        }
        if src.starts_with("[!") {
            return Some("Callout kind".into());
        }
        // A citation shows its card instead.
        if src.starts_with('[') {
            return None;
        }
        Some("Double-click to edit the equation".into())
    }

    /// Draws a citation's hover card above it (below when there's no room): each source it
    /// cites, described, with buttons (Edit, Website, Open file; Add reference… or Find in
    /// Zotero… for one the references lack). Returns the buttons and the card.
    fn cite_card(
        &mut self,
        l: usize,
        range: Range<usize>,
        window: &Window,
        quads: &mut Vec<PaintQuad>,
        texts: &mut Vec<OverlayText>,
    ) -> Vec<(Bounds<Pixels>, Hot)> {
        const MAX_W: f32 = 380.;
        const PAD: f32 = 10.;
        const LINE_H: f32 = 19.;
        const BTN_H: f32 = 22.;
        let t = theme::theme();
        let src = &self.line_text(l)[range.clone()];
        // Each source: its key and locator (`@a, p. 4`).
        let cited: Vec<(String, String)> = src
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(';')
            .filter_map(|item| {
                let item = item.trim().trim_start_matches('-').strip_prefix('@')?;
                let end = item
                    .find(|c: char| c == ',' || c.is_whitespace())
                    .unwrap_or(item.len());
                let loc = item[end..].trim_start().trim_start_matches(',').trim();
                Some((item[..end].to_string(), loc.to_string()))
            })
            .collect();
        let shape = |s: &str, size: f32, color: Hsla| {
            layout::shape_line(
                window.text_system(),
                s.to_string(),
                size,
                theme::UI_FONT,
                color,
            )
        };
        let fit = |s: &str, size: f32, color: Hsla| {
            let g = shape(s, size, color);
            let w = g.width().as_f32();
            if w <= MAX_W - 2. * PAD {
                return g;
            }
            let keep = (s.chars().count() as f32 * (MAX_W - 2. * PAD) / w) as usize;
            let cut: String = s.chars().take(keep.saturating_sub(2)).collect();
            shape(&format!("{}…", cut.trim_end()), size, color)
        };
        let mut rows = Vec::new();
        for (key, loc) in cited {
            let (lines, acts) = match self.ref_summaries.get(&key) {
                Some(info) => {
                    let mut acts = vec![("Edit", CiteAction::Edit)];
                    if info.website {
                        acts.push(("Website", CiteAction::Website));
                    }
                    if info.file {
                        acts.push(("Open file", CiteAction::File));
                    }
                    (
                        vec![fit(&info.text, 13., t.ink), fit(&info.origin, 12., t.muted)],
                        acts,
                    )
                }
                None if self.cite_missing.contains(&key) => (
                    vec![fit(
                        &format!("@{key}: not in this document's references"),
                        13.,
                        t.muted,
                    )],
                    vec![(
                        if self.cite_zotero {
                            "Find in Zotero…"
                        } else {
                            "Add reference…"
                        },
                        CiteAction::Add,
                    )],
                ),
                None => continue,
            };
            let buttons: Vec<_> = acts
                .into_iter()
                .map(|(name, a)| {
                    (
                        shape(name, 13., t.accent_ink),
                        Hot::Cite(key.clone(), loc.clone(), a),
                    )
                })
                .collect();
            rows.push((lines, buttons));
        }
        if rows.is_empty() {
            return Vec::new();
        }
        let w = rows
            .iter()
            .flat_map(|(ls, _)| ls.iter().map(|g| g.width().as_f32()))
            .fold(200f32, f32::max)
            .min(MAX_W - 2. * PAD)
            + 2. * PAD;
        let h = rows
            .iter()
            .map(|(ls, _)| ls.len() as f32 * LINE_H + BTN_H)
            .sum::<f32>()
            + 2. * PAD
            + (rows.len() - 1) as f32 * 8.;
        // Over the citation, touching it, so the mouse can move onto it.
        let s = self.shaped(l, window);
        let (x0, y0) = s.caret(range.start);
        let b = self.view.bounds;
        let top = b.top().as_f32() - self.scroll_y() + self.view.tops[l] + y0;
        let x = (self.view.text_x + x0)
            .min(b.right().as_f32() - w - 8.)
            .max(b.left().as_f32() + 4.);
        let y = if top - h >= b.top().as_f32() {
            top - h
        } else {
            top + s.lh
        };
        let card = bounds(x, y, w, h);
        quads.push(gpui::quad(
            card,
            gpui::Corners::all(gpui::px(10.)),
            t.surface,
            gpui::Edges::all(gpui::px(1.)),
            t.border_strong,
            gpui::BorderStyle::Solid,
        ));
        let mut hot = Vec::new();
        let mut cy = y + PAD;
        for (lines, buttons) in rows {
            for g in lines {
                texts.push((gpui::point(gpui::px(x + PAD), gpui::px(cy)), LINE_H, g));
                cy += LINE_H;
            }
            let mut bx = x + PAD;
            for (g, h) in buttons {
                let bw = g.width().as_f32();
                texts.push((gpui::point(gpui::px(bx), gpui::px(cy + 1.)), 20., g));
                hot.push((bounds(bx - 3., cy, bw + 6., BTN_H), h));
                bx += bw + 16.;
            }
            cy += BTN_H + 8.;
        }
        hot.push((card, Hot::Card));
        self.view.card = Some((card, l, range));
        hot
    }

    /// The popup as drawn: below the cursor (above, near the bottom) or at its anchor.
    pub(crate) fn popup_menu(&mut self, window: &Window) -> Option<(element::Menu, usize)> {
        let items = self.popup_items()?;
        let p = self.popup.clone()?;
        // A choice (the right-click menu) shows whole; completions scroll.
        let shown = match p.kind {
            PopupKind::Choice(..) => items.len(),
            _ => POPUP_ROWS,
        };
        let selected = p.selected.min(items.len() - 1);
        let first = (selected + 1).saturating_sub(shown);
        let t = theme::theme();
        let wide = items.iter().any(|i| !i.detail.is_empty());
        let w = if wide { 380. } else { 220. };
        let rows: Vec<_> = items[first..(first + shown).min(items.len())]
            .iter()
            .map(|i| {
                let text = if i.detail.is_empty() {
                    i.label.clone()
                } else {
                    let d: String = i.detail.chars().take(48).collect();
                    format!("{}   {d}", i.label)
                };
                layout::shape_line(window.text_system(), text, 13., theme::UI_FONT, t.ink)
            })
            .collect();
        let w = rows
            .iter()
            .map(|r| r.width().as_f32() + 24.)
            .fold(w, f32::max);
        let row_h = 26.;
        let h = rows.len() as f32 * row_h + 8.;
        let b = self.view.bounds;
        let (left, top) = match p.anchor {
            Some(a) if a.y.as_f32() + 4. + h > b.bottom().as_f32() => {
                (a.x.as_f32(), (a.y.as_f32() - h - 4.).max(b.top().as_f32()))
            }
            Some(a) => (a.x.as_f32(), a.y.as_f32() + 4.),
            None => {
                let (x, y, lh) = self.caret_at(self.head, window);
                let top = b.top().as_f32() + y - self.scroll_y();
                let top = if top + lh + h + 4. > b.bottom().as_f32() {
                    top - h - 4.
                } else {
                    top + lh + 4.
                };
                (self.view.text_x + x - 12., top)
            }
        };
        let left = left.min(b.right().as_f32() - w - 12.);
        Some((
            element::Menu {
                bounds: bounds(left, top, w, h),
                rows,
                row_h,
                selected: selected - first,
            },
            first,
        ))
    }
}

/// A citation or footnote mark in a caption: (where it shows, where it is in the source, its
/// `md` flags or `BROKEN`).
type CaptionPiece = (Range<usize>, Range<usize>, u16);
