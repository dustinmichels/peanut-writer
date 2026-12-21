//! What the document holds beyond its lines: the blocks drawn as widgets, the numbered
//! figures, tables and equations, footnotes, and attribute lists.

use crate::markdown::{self as md, Kind};
use crate::tree::{self, BoxKind, Node, ParaLine, Piece, Tree, masked};
use regex::Regex;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemKind {
    Figure,
    Table,
    Equation,
}

impl ItemKind {
    pub fn name(self) -> &'static str {
        match self {
            ItemKind::Figure => "Figure",
            ItemKind::Table => "Table",
            ItemKind::Equation => "Equation",
        }
    }
}

/// A numbered figure, table or equation.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: ItemKind,
    pub number: u32,
    /// Its reference name (`fig:x`), or "".
    pub label: String,
    pub caption: String,
    /// The block's lines.
    pub lines: Range<usize>,
}

/// A run of lines drawn as one thing.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// A picture alone on its line.
    Picture,
    /// Pictures, one per line, then maybe a `Figure:` caption line (the last line).
    Grid {
        caption: bool,
    },
    /// Table rows, then maybe a blank line and a `Table:` caption (the last line).
    Table {
        caption: bool,
    },
    /// A display equation, `$$…$$`.
    Math,
    Toc,
    PageBreak,
    Code,
    Quote,
    /// A quote opening with `> [!KIND]`: the kind, lowercase.
    Callout(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct BlockSpan {
    pub lines: Range<usize>,
    pub block: Block,
}

/// The blocks drawn as widgets, in order.
pub fn blocks(lines: &[&str], kinds: &[Kind]) -> Vec<BlockSpan> {
    let mut out = Vec::new();
    let n = lines.len();
    let mut l = 0;
    let caption_line = |i: usize, prefix: &str| {
        i < n && kinds[i] == Kind::Para && lines[i].trim_start().starts_with(prefix)
    };
    while l < n {
        let start = l;
        let (block, end) = match kinds[l] {
            Kind::Image => {
                // A caption can follow the last picture on its line.
                let row = |i: usize| md::pictures(lines[i]).unwrap_or_default();
                let mut e = l + 1;
                while e < n && kinds[e] == Kind::Image && row(e - 1).1.is_none() {
                    e += 1;
                }
                if row(e - 1).1.is_some() || caption_line(e, "Figure:") {
                    let end = if row(e - 1).1.is_some() { e } else { e + 1 };
                    (Block::Grid { caption: true }, end)
                } else if e - l > 1 || row(l).0.len() > 1 {
                    (Block::Grid { caption: false }, e)
                } else {
                    (Block::Picture, e)
                }
            }
            Kind::Table => {
                let mut e = l + 1;
                while e < n && kinds[e] == Kind::Table {
                    e += 1;
                }
                let cap = |i: usize| caption_line(i, "Table:") || caption_line(i, ": ");
                if cap(e) {
                    (Block::Table { caption: true }, e + 1)
                } else if e + 1 < n && kinds[e] == Kind::Blank && cap(e + 1) {
                    (Block::Table { caption: true }, e + 2)
                } else {
                    (Block::Table { caption: false }, e)
                }
            }
            Kind::MathFence => {
                let mut e = l + 1;
                while e < n && kinds[e] == Kind::Math {
                    e += 1;
                }
                (Block::Math, (e + 1).min(n))
            }
            Kind::Math => (Block::Math, l + 1),
            Kind::Fence => {
                let mut e = l + 1;
                while e < n && kinds[e] == Kind::Code {
                    e += 1;
                }
                (Block::Code, (e + 1).min(n))
            }
            Kind::Quote => {
                let mut e = l + 1;
                while e < n && kinds[e] == Kind::Quote {
                    e += 1;
                }
                let first = &lines[l][md::quote_prefix(lines[l]).min(lines[l].len())..];
                match callout(first) {
                    Some((kind, _)) => (Block::Callout(kind.to_lowercase()), e),
                    None => (Block::Quote, e),
                }
            }
            Kind::Para if md::is_page_break(lines[l]) => (Block::PageBreak, l + 1),
            Kind::Para if toc(lines[l]).is_some() => (Block::Toc, l + 1),
            _ => {
                l += 1;
                continue;
            }
        };
        out.push(BlockSpan {
            lines: start..end,
            block,
        });
        l = end;
    }
    out
}

/// A callout's opening, from a quote line's text after its `>`: `[!NOTE] Title` → the kind as
/// written and the title.
pub fn callout(s: &str) -> Option<(&str, &str)> {
    let rest = s.trim_start_matches([' ', '\t']).strip_prefix("[!")?;
    let (kind, rest) = rest.split_once(']')?;
    let ok = kind.starts_with(|c: char| c.is_ascii_alphabetic())
        && kind
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-');
    if !ok {
        return None;
    }
    let rest = rest.strip_prefix(['+', '-']).unwrap_or(rest);
    match rest.strip_prefix([' ', '\t']) {
        Some(title) => Some((kind, title)),
        None => rest.is_empty().then_some((kind, "")),
    }
}

/// The table of contents' depth and heading, from `[TOC]{depth=2 title="…"}`.
pub fn toc(line: &str) -> Option<(u8, String)> {
    let t = line.trim();
    let rest = t
        .strip_prefix("[TOC]")
        .or_else(|| t.strip_prefix("[toc]"))?;
    let (mut depth, mut title) = (3, "Contents".to_string());
    if rest.is_empty() {
        return Some((depth, title));
    }
    let inner = rest.strip_prefix('{')?.strip_suffix('}')?.trim();
    let mut s = inner;
    if let Some(r) = s.strip_prefix("depth=") {
        let d = r.bytes().next().filter(|b| (b'1'..=b'6').contains(b))?;
        depth = d - b'0';
        s = r[1..].trim_start();
    }
    if let Some(r) = s.strip_prefix("title=\"") {
        let (t, r) = r.split_once('"')?;
        title = t.to_string();
        s = r.trim();
    }
    s.is_empty().then_some((depth, title))
}

/// The `[TOC]` source for a depth and heading, defaults left out.
pub fn toc_source(depth: u8, title: &str) -> String {
    let attrs: Vec<String> = [
        (depth != 3).then(|| format!("depth={depth}")),
        (title != "Contents").then(|| format!("title=\"{}\"", title.replace('"', ""))),
    ]
    .into_iter()
    .flatten()
    .collect();
    if attrs.is_empty() {
        "[TOC]".into()
    } else {
        format!("[TOC]{{{}}}", attrs.join(" "))
    }
}

/// A line's trailing attribute list `{…}`: its range.
pub fn attrs_range(line: &str) -> Option<Range<usize>> {
    let t = line.trim_end();
    if !t.ends_with('}') {
        return None;
    }
    let open = t.rfind('{')?;
    Some(open..t.len())
}

/// An attribute's value in a line's `{…}` (`#` for the label, without it).
pub fn attr<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let r = attrs_range(line)?;
    line[r.start + 1..r.end - 1]
        .split_whitespace()
        .find_map(|a| {
            if key == "#" {
                a.strip_prefix('#')
            } else {
                a.strip_prefix(key)?.strip_prefix('=')
            }
        })
}

/// The line with an attribute set (or, None, removed) in its `{…}`, which comes or goes
/// as needed.
pub fn set_attr(line: &str, key: &str, value: Option<&str>) -> String {
    let (body, mut attrs): (&str, Vec<String>) = match attrs_range(line) {
        Some(r) => (
            line[..r.start].trim_end(),
            line[r.start + 1..r.end - 1]
                .split_whitespace()
                .map(String::from)
                .collect(),
        ),
        None => (line.trim_end(), Vec::new()),
    };
    let pre = format!("{key}=");
    let at = attrs.iter().position(|a| a.starts_with(&pre));
    match (at, value) {
        (Some(i), Some(v)) => attrs[i] = format!("{pre}{v}"),
        (Some(i), None) => {
            attrs.remove(i);
        }
        (None, Some(v)) => attrs.push(format!("{pre}{v}")),
        (None, None) => {}
    }
    if attrs.is_empty() {
        body.to_string()
    } else {
        // An image's attributes follow it directly; a caption's after a space.
        let gap = if body.ends_with(')') { "" } else { " " };
        format!("{body}{gap}{{{}}}", attrs.join(" "))
    }
}

/// The block structure of the text after its front matter (the `Meta` lines leading `kinds`).
pub fn read(text: &str, kinds: &[Kind]) -> Tree {
    let meta = kinds.iter().take_while(|&&k| k == Kind::Meta).count();
    let from = text.split('\n').take(meta).map(|l| l.len() + 1).sum();
    tree::read(text, from, meta)
}

/// The figures, tables and labelled equations, numbered in document order as the printed
/// document numbers them: in lists and quotes too, not in footnotes.
pub fn items(text: &str, tree: &Tree) -> Vec<Item> {
    let mut out = Vec::new();
    visit_items(text, tree, &tree.root().children, &mut out);
    let mut count = [0u32; 3];
    for x in &mut out {
        let n = &mut count[x.kind as usize];
        *n += 1;
        x.number = *n;
    }
    out
}

fn visit_items(text: &str, tree: &Tree, children: &[usize], out: &mut Vec<Item>) {
    let pieces = tree.pieces(text, children);
    let mut i = 0;
    while i < pieces.len() {
        match pieces[i] {
            Piece::Text(lines) => {
                if let Some(f) = figure_of(&joined(text, lines)) {
                    out.push(Item {
                        kind: ItemKind::Figure,
                        number: 0,
                        label: f.label,
                        caption: f.caption,
                        lines: lines[0].line..lines[lines.len() - 1].line + 1,
                    });
                }
            }
            Piece::Table(rows) => {
                let mut item = Item {
                    kind: ItemKind::Table,
                    number: 0,
                    label: String::new(),
                    caption: String::new(),
                    lines: rows[0].line..rows[rows.len() - 1].line + 1,
                };
                // The paragraph after it, when it starts `Table:` or `: `.
                if let Some(Piece::Text(next)) = pieces.get(i + 1) {
                    let raw = joined(text, next);
                    if TABLE_CAPTION.is_match(go_trim(&raw)) {
                        let caption = TABLE_CAPTION.replace(tree::trim_end(&raw), "");
                        let (caption, attrs) = trailing_attrs(&caption);
                        item.caption = caption.trim().to_string();
                        item.label = attr_id(attrs);
                        item.lines.end = next[next.len() - 1].line + 1;
                        i += 1;
                    }
                }
                out.push(item);
            }
            Piece::Node(id) => match &tree.nodes[id] {
                Node::Equation(eq) => {
                    let label = attr_id((!eq.attrs.is_empty()).then_some(eq.attrs.as_str()));
                    if eq.closed && label.starts_with("eq:") && tex_reads(go_trim(&eq.tex)) {
                        out.push(Item {
                            kind: ItemKind::Equation,
                            number: 0,
                            label,
                            caption: eq.tex.split_whitespace().collect::<Vec<_>>().join(" "),
                            lines: eq.line..eq.end_line + 1,
                        });
                    }
                }
                Node::Box(c) if c.kind != BoxKind::Note => {
                    visit_items(text, tree, &c.children, out)
                }
                _ => {}
            },
        }
        i += 1;
    }
}

/// A paragraph's lines' text, joined by line breaks.
fn joined<'a>(text: &'a str, lines: &[ParaLine]) -> Cow<'a, str> {
    match lines {
        [one] => Cow::Borrowed(&text[one.from..one.to]),
        _ => Cow::Owned(
            lines
                .iter()
                .map(|l| &text[l.from..l.to])
                .collect::<Vec<_>>()
                .join("\n"),
        ),
    }
}

/// The line kinds corrected by the block structure: indented code and HTML blocks are code;
/// at the top level an underlined paragraph is a heading, a table a table, and a paragraph
/// that's no figure holds no picture (lazy and interrupting lines carry it on).
pub fn refine(text: &str, tree: &Tree, kinds: &mut [Kind]) {
    for &l in &tree.code {
        if !matches!(kinds[l], Kind::Quote | Kind::Meta) {
            kinds[l] = Kind::Code;
        }
    }
    for &id in &tree.root().children {
        let Node::Para(p) = &tree.nodes[id] else {
            continue;
        };
        let (lines, table) = tree::split_paragraph(text, &p.lines, p.underline.is_some());
        if p.heading {
            if let Some((under, level)) = p.underline {
                for pl in lines {
                    kinds[pl.line] = Kind::Heading(level);
                }
                kinds[under] = Kind::Para;
            }
            continue;
        }
        for pl in table.unwrap_or_default() {
            kinds[pl.line] = Kind::Table;
        }
        let stray = |k: Kind| {
            matches!(
                k,
                Kind::Image | Kind::Table | Kind::Blank | Kind::Ordered | Kind::Bullet
            )
        };
        if lines.iter().any(|pl| stray(kinds[pl.line])) && figure_of(&joined(text, lines)).is_none()
        {
            for pl in lines {
                if stray(kinds[pl.line]) {
                    kinds[pl.line] = Kind::Para;
                }
            }
        }
    }
}

// An image as goldmark reads it: alt text with balanced brackets, then a destination, `<…>`
// (spaces allowed) or bare (balanced parentheses, maybe empty), and maybe a title. Groups:
// alt, `<…>` destination, bare one.
const IMAGE: &str = r#"!\[((?:\\.|[^\[\]\\]|\[(?:\\.|[^\[\]\\])*\])*)\]\(\s*(?:<((?:\\.|[^<>\n\\])*)>|((?:\\.|[^\s()\\]|\((?:\\.|[^\s()\\])*\))*))(?:\s+(?:"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\((?:\\.|[^()\\])*\)))?\s*\)"#;
/// What Go's strings.TrimSpace trims, as a class.
const GO_SPACE: &str = r"[\t\n\x0B\x0C\r \x{85}\x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}]";
static IMAGES: LazyLock<Regex> = LazyLock::new(|| Regex::new(IMAGE).unwrap());
static IMAGE_AT: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^{IMAGE}")).unwrap());
// A paragraph holding only an image, and maybe an attribute block (after white space or a
// `\` line break).
static FIGURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^{IMAGE}(?:{GO_SPACE}|\\\n)*(\{{[^{{}}]*\}})?{GO_SPACE}*$"
    ))
    .unwrap()
});
static IMAGE_GAP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^(?:{GO_SPACE}|\\\n)*")).unwrap());
static TRAILING_ATTRS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\t\n\x0C\r ]*(\{[^{}]*\})[\t\n\x0C\r ]*$").unwrap());
static TABLE_CAPTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:table:|:[\t\n\x0C\r ])").unwrap());
static FIGURE_CAPTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^figure:").unwrap());

/// Trims as Go's strings.TrimSpace does.
fn go_trim(s: &str) -> &str {
    s.trim_matches(|c: char| {
        matches!(
            c,
            '\t' | '\n' | '\x0B' | '\x0C' | '\r' | ' ' | '\u{85}' | '\u{A0}' | '\u{1680}'
        ) || ('\u{2000}'..='\u{200A}').contains(&c)
            || matches!(
                c,
                '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
            )
    })
}

/// A caption less its trailing attribute block, and the block.
fn trailing_attrs(s: &str) -> (&str, Option<&str>) {
    match TRAILING_ATTRS.captures(s) {
        Some(m) => (
            &s[..m.get(0).unwrap().start()],
            Some(m.get(1).unwrap().as_str()),
        ),
        None => (s, None),
    }
}

/// The `#id` of an attribute block `{#id key="a b"}`, or "".
fn attr_id(block: Option<&str>) -> String {
    let Some(b) = block else {
        return String::new();
    };
    let inner = b
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(b);
    let (mut id, mut field, mut quote) = ("", 0, None);
    for (i, c) in inner.char_indices().chain([(inner.len(), ' ')]) {
        match quote {
            Some(q) => {
                if c == q || (q == '“' && c == '”') {
                    quote = None;
                }
            }
            None if matches!(c, '"' | '\'' | '“') => quote = Some(c),
            None if matches!(c, ' ' | '\t') => {
                if let Some(x) = inner[field..i].strip_prefix('#') {
                    id = x;
                }
                field = i + 1;
            }
            None => {}
        }
    }
    id.to_string()
}

/// Mirrors the document's check of an equation's TeX: one with a `}` that closes nothing
/// isn't drawn, so it isn't numbered.
fn tex_reads(tex: &str) -> bool {
    let mut depth = 0i32;
    let mut it = tex.bytes();
    while let Some(c) = it.next() {
        match c {
            b'\\' => {
                it.next();
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// A figure's paragraph: its caption (as written), label and pictures.
struct Figure {
    caption: String,
    label: String,
    pictures: usize,
}

/// A paragraph holding only an image and maybe an attribute block, or a grid: two or more
/// images apart only by white space, then a `Figure:` caption (on the last picture's line
/// too, as formatters that join lines leave it).
fn figure_of(text: &str) -> Option<Figure> {
    if !text.starts_with("![") {
        return None;
    }
    let hidden = masked(text);
    if let Some(m) = FIGURE.captures(&hidden) {
        return Some(Figure {
            caption: text[m.get(1).unwrap().range()].to_string(),
            label: attr_id(m.get(4).map(|g| &text[g.range()])),
            pictures: 1,
        });
    }
    let (mut pictures, mut pos) = (0, 0);
    while let Some(m) = IMAGE_AT.find(&hidden[pos..]) {
        pictures += 1;
        pos += m.end();
        pos += IMAGE_GAP.find(&text[pos..]).map_or(0, |g| g.end());
    }
    let rest = &text[pos..];
    if pictures < 2 || !FIGURE_CAPTION.is_match(rest) {
        return None;
    }
    let (caption, attrs) = trailing_attrs(&rest["figure:".len()..]);
    Some(Figure {
        caption: caption.trim().to_string(),
        label: attr_id(attrs),
        pictures,
    })
}

/// The alt texts in a paragraph's text the printed document leaves out: those of every
/// picture in it (all, with `every`, as in a heading or table cell), but a figure's (its
/// caption) and a grid's pictures' (their descriptions).
fn hidden_alts(text: &str, every: bool) -> Vec<Range<usize>> {
    if !text.contains("![") {
        return Vec::new();
    }
    let alts: Vec<Range<usize>> = IMAGES
        .captures_iter(&masked(text))
        .map(|m| m.get(1).unwrap().range())
        .collect();
    match (!every).then(|| figure_of(text)).flatten() {
        Some(f) => alts[if f.pictures > 1 {
            f.pictures.min(alts.len())
        } else {
            alts.len()
        }..]
            .to_vec(),
        None => alts,
    }
}

/// A display equation's TeX, from its lines.
pub fn math_tex(lines: &[&str], b: &BlockSpan) -> String {
    let all = lines[b.lines.clone()].join("\n");
    let t = all.trim();
    let t = t.strip_prefix("$$").unwrap_or(t);
    let t = match attrs_range(t) {
        Some(r) if t[..r.start].trim_end().ends_with("$$") => t[..r.start].trim_end(),
        _ => t,
    };
    t.strip_suffix("$$").unwrap_or(t).trim().to_string()
}

/// The footnotes: marks and notes, as the printed document reads them.
#[derive(Default, Debug)]
pub struct Notes {
    /// Each mark `[^x]` (none in code, math, HTML or a left-out alt text): its byte range,
    /// label and number. Marks with a note, outside notes, count 1, 2, 3… in order, each its
    /// own footnote (a note marked twice prints twice); the rest are 0.
    pub marks: Vec<(Range<usize>, String, u32)>,
    /// The notes at the top level, which the editor keeps at the end.
    pub notes: Vec<Note>,
    /// Each label's first mark's number.
    pub numbers: HashMap<String, u32>,
}

#[derive(Debug)]
pub struct Note {
    pub label: String,
    /// Its line's start through the end of its last line with text.
    pub range: Range<usize>,
    pub label_from: usize,
    /// Its text, on one line.
    pub text: String,
}

impl Notes {
    pub fn note(&self, label: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.label == label)
    }
}

// Raw HTML and autolinks in text, which hold no marks.
static RAW_HTML: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"<!--->|<!-->|<!--[\s\S]*?-->|<\?[\s\S]*?\?>|<![A-Za-z][^>]*>|<!\[CDATA\[[\s\S]*?\]\]>|<[A-Za-z][A-Za-z0-9-]*{}*\s*/?>|</[A-Za-z][A-Za-z0-9-]*\s*>|<[A-Za-z][A-Za-z0-9+.-]{{1,31}}:[^\s<>]*>",
        tree::HTML_ATTR
    ))
    .unwrap()
});

/// The footnotes of a document: marks in paragraphs, headings and table cells, in lists,
/// quotes and notes, but not in code, math, HTML or the alt text of a picture that isn't a
/// figure; and the notes.
pub fn footnotes(text: &str, tree: &Tree) -> Notes {
    let mut scan = NoteScan {
        text,
        tree,
        marks: Vec::new(),
        notes: Vec::new(),
        nested: Vec::new(),
    };
    scan.visit(&tree.root().children, false, true);
    let noted: HashSet<&str> = scan
        .notes
        .iter()
        .map(|n| n.label.as_str())
        .chain(scan.nested.iter().copied())
        .collect();
    let mut out = Notes::default();
    let mut n = 0;
    for (range, label, in_note) in scan.marks {
        let number = if !in_note && noted.contains(label) {
            n += 1;
            out.numbers.entry(label.to_string()).or_insert(n);
            n
        } else {
            0
        };
        out.marks.push((range, label.to_string(), number));
    }
    out.notes = scan.notes;
    out
}

struct NoteScan<'a> {
    text: &'a str,
    tree: &'a Tree,
    /// Each mark's range and label, and whether it's in a note's own text.
    marks: Vec<(Range<usize>, &'a str, bool)>,
    notes: Vec<Note>,
    /// The labels of notes inside lists, quotes and other notes.
    nested: Vec<&'a str>,
}

impl<'a> NoteScan<'a> {
    fn visit(&mut self, children: &[usize], in_note: bool, top: bool) {
        let (text, tree) = (self.text, self.tree);
        for &id in children {
            match &tree.nodes[id] {
                Node::Para(p) => {
                    let (lines, table) =
                        tree::split_paragraph(text, &p.lines, p.underline.is_some());
                    // An underlined paragraph is a heading after its table.
                    if !p.heading {
                        self.marks_in(lines, in_note, false);
                    }
                    if let Some(rows) = table {
                        self.table_marks(rows, in_note);
                    }
                    if p.heading {
                        self.marks_in(lines, in_note, true);
                    }
                }
                Node::Heading(line) => self.marks_in(std::slice::from_ref(line), in_note, true),
                Node::Box(c) => match &c.note {
                    Some(n) => {
                        if top {
                            let body = text.get(n.text_from..n.to).unwrap_or("");
                            self.notes.push(Note {
                                label: n.label.clone(),
                                range: n.from..n.to,
                                label_from: n.label_from,
                                text: body.split_whitespace().collect::<Vec<_>>().join(" "),
                            });
                        } else {
                            self.nested
                                .push(&text[n.label_from..n.label_from + n.label.len()]);
                        }
                        self.visit(&c.children, true, false);
                    }
                    None => self.visit(&c.children, in_note, false),
                },
                _ => {}
            }
        }
    }

    /// The marks in lines read inline as one, joined by line breaks: not in code spans, math
    /// or HTML, nor in the alt texts left out (all of them, with `every_alt`).
    fn marks_in(&mut self, lines: &[ParaLine], in_note: bool, every_alt: bool) {
        let text = self.text;
        let s = joined(text, lines);
        if !s.contains("[^") {
            return;
        }
        let hidden = hidden_alts(&s, every_alt);
        let mut m = masked(&s).into_owned();
        if m.contains('<') {
            let mut b = m.into_bytes();
            for h in RAW_HTML.find_iter(&s) {
                for c in &mut b[h.range()] {
                    if matches!(c, b'[' | b']' | b'\\') {
                        *c = 1;
                    }
                }
            }
            m = String::from_utf8(b).unwrap();
        }
        let (mut k, mut base) = (0, 0); // lines[k] starts at base in s
        let mut i = 0;
        while let Some(p) = m[i..].find("[^") {
            let at = i + p;
            let Some(n) = tree::label_len(&m[at + 2..]) else {
                i = at + 1;
                continue;
            };
            i = at + n + 3;
            let escapes = m[..at].bytes().rev().take_while(|&c| c == b'\\').count();
            if escapes % 2 == 1 || hidden.iter().any(|h| h.contains(&at)) {
                continue;
            }
            while at > base + lines[k].to - lines[k].from {
                base += lines[k].to - lines[k].from + 1;
                k += 1;
            }
            let from = lines[k].from + at - base;
            let label = &text[from + 2..from + 2 + n];
            self.marks.push((from..from + n + 3, label, in_note));
        }
    }

    /// The marks in a table's cells, as goldmark splits its rows (cut to the delimiter row's
    /// columns).
    fn table_marks(&mut self, rows: &[ParaLine], in_note: bool) {
        let text = self.text;
        let cols = tree::delimiter_columns(&text[rows[1].from..rows[1].to], true).unwrap_or(0);
        for (r, row) in rows.iter().enumerate() {
            let s = &text[row.from..row.to];
            if r == 1 || !s.contains("[^") {
                continue;
            }
            let b = s.as_bytes();
            let mut pos = usize::from(b.first() == Some(&b'|'));
            let trimmed = tree::trim_end(s);
            let limit = if trimmed.ends_with('|') {
                trimmed.len() - 1
            } else {
                s.len()
            };
            for _ in 0..cols {
                if pos >= limit {
                    break;
                }
                let mut end = pos;
                while end < limit && !(b[end] == b'|' && (end == 0 || b[end - 1] != b'\\')) {
                    end += 1;
                }
                let cell = ParaLine {
                    from: row.from + pos,
                    to: row.from + end,
                    indent: 0,
                    line: row.line,
                };
                self.marks_in(&[cell], in_note, true);
                pos = end + 1;
            }
        }
    }
}

/// The edits relabelling numbered footnotes 1, 2, 3… in the order their marks come, then
/// notes nothing marks, then marks with no note; named ones (`[^source]`) stay.
pub fn renumber(notes: &Notes) -> Vec<(Range<usize>, String)> {
    let noted: HashSet<&str> = notes.notes.iter().map(|n| n.label.as_str()).collect();
    let mut next: HashMap<&str, String> = HashMap::new();
    let labels = notes
        .marks
        .iter()
        .map(|m| m.1.as_str())
        .filter(|l| noted.contains(l))
        .chain(notes.notes.iter().map(|n| n.label.as_str()))
        .chain(notes.marks.iter().map(|m| m.1.as_str()));
    for l in labels {
        if !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit()) && !next.contains_key(l) {
            let n = (next.len() + 1).to_string();
            next.insert(l, n);
        }
    }
    let mut changes: Vec<(Range<usize>, String)> = notes
        .marks
        .iter()
        .map(|(r, l, _)| (l, r.start + 2))
        .chain(notes.notes.iter().map(|n| (&n.label, n.label_from)))
        .filter_map(|(l, at)| {
            let to = next.get(l.as_str())?;
            (to != l).then(|| (at..at + l.len(), to.clone()))
        })
        .collect();
    changes.sort_by_key(|c| c.0.start);
    changes
}

/// The edits moving the notes to the end of the text, after all else, in the order their
/// marks come (notes nothing marks last). Nothing moves while the cursor is in a note or the
/// blank lines after it, being written, nor if they're all there already.
pub fn gather(text: &str, cursor: Option<usize>, notes: &Notes) -> Vec<(Range<usize>, String)> {
    let all = &notes.notes;
    if all.is_empty() {
        return Vec::new();
    }
    let len = text.len();
    // Each note's span: to the start of the next line with text, or the end.
    let mut ends = Vec::with_capacity(all.len());
    for n in all {
        let next = len - text[n.range.end..].trim_start().len();
        if cursor.is_some_and(|c| c >= n.range.start && c <= next) {
            return Vec::new();
        }
        ends.push(if next == len {
            len
        } else {
            text[..next].rfind('\n').map_or(0, |i| i + 1)
        });
    }
    // The notes already at the end, with only blank lines between them.
    let mut tail = all.len();
    while tail > 0
        && ends[tail - 1]
            == if tail == all.len() {
                len
            } else {
                all[tail].range.start
            }
    {
        tail -= 1;
    }
    let mut first: HashMap<&str, usize> = HashMap::new();
    for (r, l, number) in &notes.marks {
        if *number > 0 {
            first.entry(l.as_str()).or_insert(r.start);
        }
    }
    let mut sorted: Vec<&Note> = all.iter().collect();
    sorted.sort_by_key(|n| first.get(n.label.as_str()).copied().unwrap_or(usize::MAX));
    if tail == 0 && sorted.iter().zip(all).all(|(a, b)| std::ptr::eq(*a, b)) {
        return Vec::new();
    }
    let mut changes = Vec::new();
    for (n, &end) in all[..tail].iter().zip(&ends) {
        // Keep a blank line between the text above and below.
        let from = n.range.start;
        let tight = from > 1 && text.as_bytes()[from - 2] != b'\n' && end < len;
        changes.push((from..end, if tight { "\n" } else { "" }.to_string()));
    }
    let end = if tail < all.len() {
        all[tail].range.start
    } else {
        len
    };
    let end = text[..end].trim_end().len();
    let block: Vec<&str> = sorted.iter().map(|n| &text[n.range.clone()]).collect();
    let gap = if end > 0 { "\n\n" } else { "" };
    changes.push((end..len, format!("{gap}{}\n", block.join("\n\n"))));
    changes
}

/// Whether a label can be referred to: `fig:`, `tbl:` or `eq:` and a name.
pub fn referable(label: &str) -> bool {
    let Some((kind, name)) = label.split_once(':') else {
        return false;
    };
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    matches!(kind, "fig" | "tbl" | "eq")
        && name.ends_with(word)
        && name.chars().all(|c| word(c) || c == '-')
}

/// A citation's keys: `[@a; @b, p. 4]` → a, b.
pub fn cite_keys(s: &str) -> Vec<&str> {
    s.match_indices('@')
        .map(|(i, _)| {
            let rest = &s[i + 1..];
            let mut n = 0;
            for c in rest.chars() {
                // `:` and `.` only inside a key, before more of it.
                let inner = matches!(c, ':' | '.')
                    && rest[n + 1..].starts_with(|d: char| d.is_alphanumeric());
                if !(c.is_alphanumeric() || "_-+?<>~/#$%&".contains(c) || inner) {
                    break;
                }
                n += c.len_utf8();
            }
            &rest[..n]
        })
        .filter(|k| !k.is_empty())
        .collect()
}

/// Rows of a Markdown table (cells trimmed, `\|` kept as `|`), less its delimiter row, and
/// each column's alignment (-1 left, 0 none/center?, 1 right; 2 center).
pub fn table_rows(lines: &[&str]) -> (Vec<Vec<String>>, Vec<i8>) {
    let cells = |l: &str| -> Vec<String> {
        let t = l.trim();
        let t = t.strip_prefix('|').unwrap_or(t);
        let t = t
            .strip_suffix('|')
            .filter(|x| !x.ends_with('\\'))
            .unwrap_or(t);
        let mut out = vec![String::new()];
        let mut esc = false;
        for c in t.chars() {
            match c {
                '|' if !esc => out.push(String::new()),
                _ => {
                    if esc && c != '|' {
                        out.last_mut().unwrap().push('\\');
                    }
                    if c != '\\' || esc {
                        out.last_mut().unwrap().push(c);
                    }
                }
            }
            esc = c == '\\' && !esc;
        }
        out.into_iter().map(|c| c.trim().to_string()).collect()
    };
    let is_delim = |l: &str| {
        let t = l.trim();
        t.contains('-') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
    };
    let mut rows = Vec::new();
    let mut aligns = Vec::new();
    for l in lines {
        if is_delim(l) {
            aligns = cells(l)
                .iter()
                .map(|c| match (c.starts_with(':'), c.ends_with(':')) {
                    (true, true) => 2,
                    (false, true) => 1,
                    (true, false) => -1,
                    _ => 0,
                })
                .collect();
        } else {
            rows.push(cells(l));
        }
    }
    (rows, aligns)
}

/// The edits pointing references at labels an edit renamed: `before` is the items' (kind,
/// label) before it, `after` the items after, `text` the text after. Items pair up by kind
/// and order; a label still in use after, or one in use before, is left alone, so moving
/// items or reusing a label doesn't steal references (render's `follow_labels`).
pub fn follow_labels(
    before: &[(ItemKind, String)],
    after: &[Item],
    text: &str,
) -> Vec<(Range<usize>, String)> {
    let had: Vec<&str> = before.iter().map(|x| x.1.as_str()).collect();
    let has: Vec<&str> = after.iter().map(|x| x.label.as_str()).collect();
    let mut edits = Vec::new();
    for kind in [ItemKind::Figure, ItemKind::Table, ItemKind::Equation] {
        let a = before.iter().filter(|x| x.0 == kind).map(|x| x.1.as_str());
        let b: Vec<&str> = after
            .iter()
            .filter(|x| x.kind == kind)
            .map(|x| x.label.as_str())
            .collect();
        if a.clone().count() != b.len() {
            continue;
        }
        for (from, &to) in a.zip(&b) {
            if !from.is_empty()
                && !to.is_empty()
                && from != to
                && !has.contains(&from)
                && !had.contains(&to)
            {
                edits.extend(relabel(text, from, to));
            }
        }
    }
    edits
}

/// The replacements pointing every `@from` in `text` at `to`.
fn relabel(text: &str, from: &str, to: &str) -> Vec<(Range<usize>, String)> {
    let needle = format!("@{from}");
    let word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(&needle)
        .filter(|&(i, _)| !text[..i].chars().next_back().is_some_and(word))
        .filter(|&(i, _)| {
            // Not a longer label: `@fig:a-b` isn't `@fig:a`.
            let rest = text[i + needle.len()..]
                .chars()
                .take_while(|&c| word(c) || c == ':' || c == '-');
            !rest.into_iter().any(word)
        })
        .map(|(i, _)| (i + 1..i + needle.len(), to.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::kinds;

    #[test]
    fn references_follow_a_renamed_label() {
        let before = "![A](a.png){#fig:cat}\n\nSee @fig:cat and @fig:cats.";
        let after = "![A](a.png){#fig:dog}\n\nSee @fig:cat and @fig:cats.";
        let (_, a) = scan(before);
        let (_, b) = scan(after);
        let was: Vec<_> = a.iter().map(|x| (x.kind, x.label.clone())).collect();
        assert_eq!(
            follow_labels(&was, &b, after),
            [(28..35, "fig:dog".to_string())]
        );
        // A label another figure already had isn't taken over.
        let two = "![A](a.png){#fig:cat}\n\n![B](b.png){#fig:dog}\n\n@fig:cat";
        let (_, a) = scan(two);
        let (_, b) = scan(&two.replacen("fig:cat}", "fig:dog}", 1));
        let was: Vec<_> = a.iter().map(|x| (x.kind, x.label.clone())).collect();
        assert!(follow_labels(&was, &b, two).is_empty());
    }

    fn scan(doc: &str) -> (Vec<BlockSpan>, Vec<Item>) {
        let lines: Vec<&str> = doc.split('\n').collect();
        let mut k = kinds(&lines);
        let tree = read(doc, &k);
        refine(doc, &tree, &mut k);
        let b = blocks(&lines, &k);
        let i = items(doc, &tree);
        (b, i)
    }

    fn notes(doc: &str) -> Notes {
        let lines: Vec<&str> = doc.split('\n').collect();
        footnotes(doc, &read(doc, &kinds(&lines)))
    }

    /// Each sample's `.want` is what the printed document numbers (render's doc tests, the
    /// original's internal/doc): kind, number and label here.
    #[test]
    fn numbering_samples() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../render/testdata/numbering");
        for name in [
            "basics",
            "captions",
            "code",
            "images",
            "lists-and-quotes",
            "white-space",
        ] {
            let md = std::fs::read_to_string(format!("{dir}/{name}.md")).unwrap();
            let want = std::fs::read_to_string(format!("{dir}/{name}.want")).unwrap();
            let want: Vec<String> = want
                .lines()
                .map(|l| {
                    let f: Vec<&str> = l.split(' ').take(3).collect();
                    let n = if f.get(2).is_some_and(|x| x.contains('=') || *x == "wrap") {
                        2
                    } else {
                        f.len()
                    };
                    f[..n].join(" ")
                })
                .collect();
            let got: Vec<String> = scan(&md)
                .1
                .iter()
                .map(|x| {
                    let kind = x.kind.name().to_lowercase();
                    [kind.as_str(), &x.number.to_string(), &x.label]
                        .join(" ")
                        .trim_end()
                        .to_string()
                })
                .collect();
            assert_eq!(got, want, "{name}");
        }
    }

    // The old app's "footnote marks" cases, each count checked against the printed document.
    #[test]
    fn footnote_marks() {
        let cases = [
            ("See [^my note].\n\n[^my note]: Spaces are allowed.", 1),
            ("See [^a\\]b].\n\n[^a\\]b]: An escaped bracket.", 1),
            ("[^a]:\nSee [^a]: an empty note takes no lazy lines.", 1),
            (
                "Inline ![a picture [^a]](a.png) drops its alt text.\n\n[^a]: n",
                0,
            ),
            ("![A figure's caption [^a]](a.png)\n\n[^a]: n", 1),
            ("![A heading's [^a]](a.png)\n---\n\n[^a]: n", 0),
            ("    Code [^a]\n\n<div>\nHTML [^a]\n</div>\n\n[^a]: n", 0),
            ("- Item\n\n    More of it [^a]\n\n[^a]: n", 1),
            ("[^a]: Note\n</div>\nHTML after a note [^a]", 0),
            ("Code `[^a]` and \\[^a] and $[^a]$\n\n[^a]: n", 0),
        ];
        for (text, n) in cases {
            let got = notes(text).marks.iter().filter(|m| m.2 > 0).count();
            assert_eq!(got, n, "{text:?}");
        }
        // A note's second paragraph is part of it.
        let doc = "A[^1].\n\n[^1]: one\n\n    two\n\nB.";
        assert_eq!(notes(doc).notes[0].text, "one two");
    }

    fn apply(text: &str, changes: &[(Range<usize>, String)]) -> String {
        let mut out = text.to_string();
        for (r, s) in changes.iter().rev() {
            out.replace_range(r.clone(), s);
        }
        out
    }

    // The old app's "gatherFootnotes" cases: notes kept together at the end in the order of
    // their marks; a note being written (the cursor at |) stays put.
    #[test]
    fn gathers_footnotes() {
        let cases = [
            ("A[^1].\n\n[^1]: one\n\nB.\n", "A[^1].\n\nB.\n\n[^1]: one\n"),
            ("A[^1].\n[^1]: one\n\nB.", "A[^1].\n\nB.\n\n[^1]: one\n"),
            (
                "A[^b] B[^a].\n\n[^a]: a\n\n[^b]: b\n",
                "A[^b] B[^a].\n\n[^b]: b\n\n[^a]: a\n",
            ),
            (
                "A[^1].\n\n[^1]: one\n    more\n\nB.",
                "A[^1].\n\nB.\n\n[^1]: one\n    more\n",
            ),
            (
                "A[^1].\n\n[^1]: one\n\n\n[^x]: lone\n",
                "A[^1].\n\n[^1]: one\n\n\n[^x]: lone\n",
            ),
            ("A[^1].\n\n[^1]: on|e\n\nB.", "A[^1].\n\n[^1]: one\n\nB."),
            ("A[^1].\n\n[^1]: one\n\n|", "A[^1].\n\n[^1]: one\n\n"),
        ];
        for (input, want) in cases {
            let cursor = input.find('|');
            let text = input.replace('|', "");
            let got = apply(&text, &gather(&text, cursor, &notes(&text)));
            assert_eq!(got, want, "{input:?}");
        }
    }

    #[test]
    fn renumbers_footnotes() {
        let text = "B[^2] A[^1] x[^src].\n\n[^1]: one\n\n[^2]: two\n\n[^src]: s\n";
        let got = apply(text, &renumber(&notes(text)));
        assert_eq!(
            got,
            "B[^1] A[^2] x[^src].\n\n[^2]: one\n\n[^1]: two\n\n[^src]: s\n"
        );
    }

    #[test]
    fn line_kinds_follow_blocks() {
        use Kind::*;
        let doc = "Title\n===\n\n    ![code](a.png)\n\n<div>\n![html](b.png)\n</div>\n\nText\n    ![lazy](c.png)\n2. ![not a list](d.png)";
        let lines: Vec<&str> = doc.split('\n').collect();
        let mut k = kinds(&lines);
        refine(doc, &read(doc, &k), &mut k);
        assert_eq!(
            k,
            [
                Heading(1),
                Para,
                Blank,
                Code,
                Blank,
                Code,
                Code,
                Code,
                Blank,
                Para,
                Para,
                Para
            ]
        );
    }

    #[test]
    fn pictures_on_one_line_make_a_grid() {
        let (b, i) = scan("![](a.png) ![](b.png)\nFigure: Two {#fig:t}");
        assert_eq!(b[0].block, Block::Grid { caption: true });
        assert_eq!((b[0].lines.clone(), i[0].lines.clone()), (0..2, 0..2));
        let (b, i) = scan("![](a.png)![](b.png) Figure: Same line {#fig:s}");
        assert_eq!(
            (b[0].block.clone(), b[0].lines.clone()),
            (Block::Grid { caption: true }, 0..1)
        );
        assert_eq!(i[0].label, "fig:s");
        // Without a caption it's a paragraph, not a figure.
        assert!(scan("![](a.png) ![](b.png)").0.is_empty());
    }

    #[test]
    fn referable_labels() {
        assert!(referable("fig:a-b_2"));
        assert!(!referable("fig:a-"));
        assert!(!referable("notlabelled"));
        assert!(!referable("sec:intro"));
    }

    #[test]
    fn numbers_figures_tables_and_equations() {
        let doc = "![A](a.png){#fig:a}\n\n![](b.png)\n![](c.png)\nFigure: Grid {#fig:g}\n\n\
                   | x | y |\n| - | -: |\n| 1 | 2 |\n\nTable: Nums {#tbl:n}\n\n\
                   $$\nx\n$$\n\n$$\ny\n$$ {#eq:y}\n\n[TOC]{depth=2}\n\n> [!TIP] Hi\n> body";
        let (b, items) = scan(doc);
        let got: Vec<_> = items
            .iter()
            .map(|i| {
                (
                    i.kind.name(),
                    i.number,
                    i.label.as_str(),
                    i.caption.as_str(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("Figure", 1, "fig:a", "A"),
                ("Figure", 2, "fig:g", "Grid"),
                ("Table", 1, "tbl:n", "Nums"),
                ("Equation", 1, "eq:y", "y"),
            ]
        );
        let kinds: Vec<_> = b
            .iter()
            .map(|b| (b.block.clone(), b.lines.clone()))
            .collect();
        assert_eq!(kinds[2], (Block::Table { caption: true }, 6..11));
        assert_eq!(kinds[5], (Block::Toc, 20..21));
        assert_eq!(kinds[6], (Block::Callout("tip".into()), 22..24));
    }

    #[test]
    fn toc_and_attrs() {
        assert_eq!(toc("[TOC]"), Some((3, "Contents".into())));
        assert_eq!(toc("[TOC]{depth=2 title=\"\"}"), Some((2, String::new())));
        assert_eq!(toc("[TOC] x"), None);
        assert_eq!(toc_source(2, "Contents"), "[TOC]{depth=2}");
        assert_eq!(toc_source(3, "Outline"), "[TOC]{title=\"Outline\"}");
        assert_eq!(
            set_attr("![a](b.png)", "width", Some("50%")),
            "![a](b.png){width=50%}"
        );
        assert_eq!(
            set_attr("![a](b.png){#fig:a align=left}", "align", None),
            "![a](b.png){#fig:a}"
        );
        assert_eq!(
            set_attr("![a](b.png){align=left}", "align", None),
            "![a](b.png)"
        );
        assert_eq!(
            set_attr("Figure: x {#fig:g}", "align", Some("right")),
            "Figure: x {#fig:g align=right}"
        );
        assert_eq!(attr("![a](b){#fig:a width=5%}", "width"), Some("5%"));
    }

    #[test]
    fn footnotes_number_by_first_mark() {
        let doc = "a[^x] b[^y] c[^z] d[^x]\n\n[^y]: Why\n    more\n[^x]: Ex\n[^w]: Unused";
        let n = notes(doc);
        let numbers: Vec<u32> = n.marks.iter().map(|m| m.2).collect();
        assert_eq!(numbers, [1, 2, 0, 3]);
        assert_eq!(n.numbers.get("x"), Some(&1));
        assert_eq!(n.numbers.get("y"), Some(&2));
        assert_eq!(n.numbers.get("z"), None);
        assert_eq!(n.note("y").unwrap().text, "Why more");
        assert_eq!(
            &doc[n.note("y").unwrap().range.clone()],
            "[^y]: Why\n    more"
        );
    }

    #[test]
    fn citation_keys_and_tables() {
        assert_eq!(cite_keys("[@a; @b.c, p. 4]"), ["a", "b.c"]);
        assert_eq!(cite_keys("[-@smith2020]"), ["smith2020"]);
        let (rows, al) = table_rows(&["| a | b\\|c |", "| :- | --: |", "| 1 | 2 |"]);
        assert_eq!(rows, [vec!["a", "b|c"], vec!["1", "2"]]);
        assert_eq!(al, [-1, 1]);
    }
}
