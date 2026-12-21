//! Peanut Writer's Markdown dialect → the document model peanut.typ reads as
//! doc.json (a port of the original's internal/doc).
//!
//! CommonMark + GFM tables, strikethrough and footnotes, with front matter,
//! figures and picture grids (`Figure:` captions), table captions
//! (`Table:`), cross-references (`@fig:a`), citations (`[@key]`), LaTeX math
//! and numbered equations (`$$…$$ {#eq:a}`), `==highlight==`, `[TOC]`,
//! `[References]` and `\pagebreak`. Heading levels count from the shallowest
//! used.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag};
use regex::Regex;
use serde::Serialize;

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Serialize, Default, Clone, Debug)]
pub struct Document {
    pub meta: Meta,
    pub blocks: Vec<Block>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Serialize, Default, Clone, Debug, PartialEq)]
pub struct Meta {
    #[serde(skip_serializing_if = "is_default")]
    pub title: String,
    #[serde(skip_serializing_if = "is_default")]
    pub subtitle: String,
    #[serde(skip_serializing_if = "is_default")]
    pub author: String,
    #[serde(skip_serializing_if = "is_default")]
    pub topic: String,
    #[serde(skip_serializing_if = "is_default")]
    pub date: String,
    #[serde(skip_serializing_if = "is_default")]
    pub header: String,
    #[serde(rename = "abstract", skip_serializing_if = "is_default")]
    pub abstract_: String,
    #[serde(skip_serializing_if = "is_default")]
    pub template: String,
    #[serde(skip)]
    pub citation_style: String,
    #[serde(skip_serializing_if = "is_default")]
    pub paragraphs: String,
    #[serde(skip)]
    pub hide: Vec<String>,
}

impl Meta {
    /// The meta as the output shows it: the fields named in `hide:` blank.
    pub fn shown(&self) -> Meta {
        let mut m = self.clone();
        for k in &self.hide {
            match k.as_str() {
                "title" => m.title.clear(),
                "subtitle" => m.subtitle.clear(),
                "author" => m.author.clear(),
                "topic" => m.topic.clear(),
                "date" => m.date.clear(),
                "header" => m.header.clear(),
                "abstract" => m.abstract_.clear(),
                _ => {}
            }
        }
        m.hide.clear();
        m
    }
}

pub const PARAGRAPH: &str = "paragraph";
pub const HEADING: &str = "heading";
pub const LIST: &str = "list";
pub const QUOTE: &str = "quote";
pub const CODE_BLOCK: &str = "codeblock";
pub const FIGURE: &str = "figure";
pub const TABLE: &str = "table";
pub const RULE: &str = "rule";
pub const PAGE_BREAK: &str = "pagebreak";
pub const TOC: &str = "toc";
pub const EQUATION: &str = "equation";
pub const BIBLIOGRAPHY: &str = "bibliography";

#[derive(Serialize, Default, Clone, Debug, PartialEq)]
pub struct Block {
    #[serde(rename = "type")]
    pub ty: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inlines: Vec<Inline>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub caption: Vec<Inline>,
    #[serde(skip_serializing_if = "is_default")]
    pub level: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub callout: String,
    #[serde(skip_serializing_if = "is_default")]
    pub line: u32,
    #[serde(skip_serializing_if = "is_default")]
    pub ordered: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub start: u64,
    #[serde(skip_serializing_if = "is_default")]
    pub tight: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Vec<Block>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Block>,
    #[serde(skip_serializing_if = "is_default")]
    pub lang: String,
    #[serde(skip_serializing_if = "is_default")]
    pub text: String,
    #[serde(skip_serializing_if = "is_default")]
    pub error: String,
    #[serde(skip_serializing_if = "is_default")]
    pub src: String,
    #[serde(skip_serializing_if = "is_default")]
    pub missing: String,
    #[serde(skip_serializing_if = "is_default")]
    pub width: f64,
    #[serde(skip_serializing_if = "is_default")]
    pub position: String,
    #[serde(skip_serializing_if = "is_default")]
    pub wrap: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub border: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<Picture>,
    /// A grid's rows: the pictures each has room for (see `blocks::grid_rows`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub align: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub header: Vec<Vec<Inline>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Vec<Vec<Inline>>>,
    #[serde(skip_serializing_if = "is_default")]
    pub label: String,
    #[serde(skip_serializing_if = "is_default")]
    pub number: u32,
}

#[derive(Serialize, Default, Clone, Debug, PartialEq)]
pub struct Picture {
    #[serde(skip_serializing_if = "is_default")]
    pub src: String,
    #[serde(skip_serializing_if = "is_default")]
    pub missing: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alt: Vec<Inline>,
}

pub const TEXT: &str = "text";
pub const STRONG: &str = "strong";
pub const EMPH: &str = "emph";
pub const STRIKE: &str = "strike";
pub const HIGHLIGHT: &str = "highlight";
pub const CODE: &str = "code";
pub const LINK: &str = "link";
pub const IMAGE: &str = "image";
pub const REF: &str = "ref";
pub const FOOTNOTE: &str = "footnote";
pub const LINE_BREAK: &str = "linebreak";
pub const MATH: &str = "math";
pub const CITE: &str = "cite";

#[derive(Serialize, Default, Clone, Debug, PartialEq)]
pub struct Inline {
    #[serde(rename = "type")]
    pub ty: &'static str,
    #[serde(skip_serializing_if = "is_default")]
    pub text: String,
    #[serde(skip_serializing_if = "is_default")]
    pub display: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub error: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Inline>,
    #[serde(skip_serializing_if = "is_default")]
    pub url: String,
    #[serde(skip_serializing_if = "is_default")]
    pub src: String,
    #[serde(skip_serializing_if = "is_default")]
    pub label: String,
    /// ref: "figure", "table" or "equation"; "" when nothing has the label.
    #[serde(skip_serializing_if = "is_default")]
    pub kind: &'static str,
    #[serde(skip_serializing_if = "is_default")]
    pub number: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cites: Vec<Cite>,
}

impl Inline {
    fn text(s: impl Into<String>) -> Self {
        Inline {
            ty: TEXT,
            text: s.into(),
            ..Default::default()
        }
    }
    fn wrap(ty: &'static str, children: Vec<Inline>) -> Self {
        Inline {
            ty,
            children,
            ..Default::default()
        }
    }
}

#[derive(Serialize, Default, Clone, Debug, PartialEq)]
pub struct Cite {
    pub key: String,
    #[serde(skip_serializing_if = "is_default")]
    pub locator: String,
    #[serde(skip_serializing_if = "is_default")]
    pub missing: bool,
    /// Typst's citation form: "" (normal, "(Lee, 2019)"), "prose" (`@key`, "Lee (2019)") or
    /// "year" (`[-@key]`, "(2019)").
    #[serde(skip_serializing_if = "is_default")]
    pub form: &'static str,
}

pub const KIND_FIGURE: &str = "figure";
pub const KIND_TABLE: &str = "table";
pub const KIND_EQUATION: &str = "equation";

/// A heading with text, in document order (also in lists and quotes).
pub fn outline(blocks: &[Block]) -> Vec<(u8, String, u32)> {
    fn walk(bs: &[Block], out: &mut Vec<(u8, String, u32)>) {
        for b in bs {
            match b.ty {
                HEADING => {
                    let t = plain_text(&b.inlines);
                    let t = t.trim();
                    if !t.is_empty() && b.line > 0 {
                        out.push((b.level, t.to_string(), b.line));
                    }
                }
                LIST => b.items.iter().for_each(|i| walk(i, out)),
                QUOTE => walk(&b.children, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(blocks, &mut out);
    out
}

/// Calls `block` for every block and `inline` for every inline, in document
/// order, at any depth.
pub fn walk(
    bs: &mut [Block],
    block: &mut dyn FnMut(&mut Block),
    inline: &mut dyn FnMut(&mut Inline),
) {
    fn inl(
        xs: &mut [Inline],
        block: &mut dyn FnMut(&mut Block),
        inline: &mut dyn FnMut(&mut Inline),
    ) {
        for x in xs {
            inline(x);
            inl(&mut x.children, block, inline);
            walk(&mut x.blocks, block, inline);
        }
    }
    for b in bs {
        block(b);
        for p in &mut b.pictures {
            inl(&mut p.alt, block, inline);
        }
        inl(&mut b.inlines, block, inline);
        inl(&mut b.caption, block, inline);
        for cell in &mut b.header {
            inl(cell, block, inline);
        }
        for row in &mut b.rows {
            for cell in row {
                inl(cell, block, inline);
            }
        }
        walk(&mut b.children, block, inline);
        for item in &mut b.items {
            walk(item, block, inline);
        }
    }
}

/// The LaTeX of the math not known to be unreadable, each formula once, in
/// document order.
pub fn readable_math(bs: &[Block]) -> Vec<String> {
    let out = std::cell::RefCell::new(Vec::<String>::new());
    let add = |tex: &str, error: &str| {
        let mut out = out.borrow_mut();
        if !tex.is_empty() && error.is_empty() && !out.iter().any(|t| t == tex) {
            out.push(tex.to_string());
        }
    };
    walk(
        &mut bs.to_vec(),
        &mut |b| {
            if b.ty == EQUATION {
                add(&b.text, &b.error)
            }
        },
        &mut |x| {
            if x.ty == MATH {
                add(&x.text, &x.error)
            }
        },
    );
    out.into_inner()
}

/// The math not known to be unreadable as (LaTeX, display), each once, in
/// document order: equation blocks are display math.
pub fn readable_math_display(bs: &[Block]) -> Vec<(String, bool)> {
    let out = std::cell::RefCell::new(Vec::<(String, bool)>::new());
    let add = |tex: &str, display: bool, error: &str| {
        let mut out = out.borrow_mut();
        if !tex.is_empty()
            && error.is_empty()
            && !out.iter().any(|(t, d)| t == tex && *d == display)
        {
            out.push((tex.to_string(), display));
        }
    };
    walk(
        &mut bs.to_vec(),
        &mut |b| {
            if b.ty == EQUATION {
                add(&b.text, true, &b.error)
            }
        },
        &mut |x| {
            if x.ty == MATH {
                add(&x.text, x.display, &x.error)
            }
        },
    );
    out.into_inner()
}

impl Block {
    /// A toc's heading as written out: "Contents" unless renamed, "" for none.
    pub fn toc_title(&self) -> &str {
        self.title.as_deref().unwrap_or("Contents")
    }

    /// A grid's rows: the pictures each has room for, and its pictures.
    pub fn grid_rows(&self) -> impl Iterator<Item = (usize, &[Picture])> {
        let mut rest = &self.pictures[..];
        self.columns.iter().map(move |&room| {
            let (row, more) = rest.split_at(room.min(rest.len()));
            rest = more;
            (room, row)
        })
    }
}

/// The id `#id` links reach each heading outside footnotes by (in lists and
/// quotes too), in that walk's order: its text in lowercase letters, digits
/// and hyphens, with -2, -3… added when it's taken. An id never has a colon,
/// so it can't clash with labels (fig:a) or footnotes (fn:1).
pub fn heading_ids(bs: &[Block]) -> Vec<String> {
    fn go(bs: &[Block], used: &mut HashSet<String>, out: &mut Vec<String>) {
        for b in bs {
            match b.ty {
                HEADING => {
                    let mut base = String::new();
                    let mut dash = false;
                    for c in plain_text(&b.inlines).trim().to_lowercase().chars() {
                        if c.is_alphanumeric() {
                            if dash && !base.is_empty() {
                                base.push('-');
                            }
                            base.push(c);
                            dash = false;
                        } else {
                            dash = true;
                        }
                    }
                    if base.is_empty() {
                        base = "section".into();
                    }
                    let mut id = base.clone();
                    let mut n = 2;
                    while used.contains(&id) {
                        id = format!("{base}-{n}");
                        n += 1;
                    }
                    used.insert(id.clone());
                    out.push(id);
                }
                LIST => b.items.iter().for_each(|i| go(i, used, out)),
                QUOTE => go(&b.children, used, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    go(bs, &mut HashSet::new(), &mut out);
    out
}

/// Citation x as written: `[@a, p. 4; @b]`, for Word and the web page when
/// Typst hasn't written the citation.
pub fn cite_source(x: &Inline) -> String {
    if let [c] = x.cites.as_slice()
        && c.form == "prose"
    {
        return match c.locator.as_str() {
            "" => format!("@{}", c.key),
            loc => format!("@{} [{loc}]", c.key),
        };
    }
    let parts: Vec<String> = x
        .cites
        .iter()
        .map(|c| {
            let dash = if c.form == "year" { "-" } else { "" };
            match c.locator.as_str() {
                "" => format!("{dash}@{}", c.key),
                loc => format!("{dash}@{}, {loc}", c.key),
            }
        })
        .collect();
    format!("[{}]", parts.join("; "))
}

/// The figure borders every template has; a template can add more.
pub const BORDERS: [&str; 3] = ["line", "rounded", "shadow"];

/// A border as Word and the web page draw it: one of [`BORDERS`] ("line" for
/// a template's own), or "" for none.
pub fn word_border(border: &str) -> &str {
    if border.is_empty() || BORDERS.contains(&border) {
        border
    } else {
        "line"
    }
}

/// Inlines' text, without formatting.
pub fn plain_text(xs: &[Inline]) -> String {
    fn go(xs: &[Inline], out: &mut String) {
        for x in xs {
            match x.ty {
                TEXT | CODE | MATH => out.push_str(&x.text),
                LINE_BREAK => out.push(' '),
                _ => {}
            }
            go(&x.children, out);
        }
    }
    let mut s = String::new();
    go(xs, &mut s);
    s
}

// --- Regexes ------------------------------------------------------------------

macro_rules! re {
    ($name:ident, $re:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).unwrap());
    };
}

re!(ATTR_BLOCK, r"^\{([^{}]*)\}$");
re!(TRAILING_ATTRS, r"\s*\{([^{}]*)\}\s*$");
re!(TABLE_CAPTION, r"(?i)^(table:|:\s)");
re!(FIGURE_CAPTION, r"(?i)^figure:");
re!(
    TOC_RE,
    r#"^\[(?:TOC|toc)\](?:\{\s*(?:depth=([1-6]))?\s*(?:title="([^"]*)")?\s*\})?$"#
);
re!(CALLOUT, r"^\[!([A-Za-z][\w-]*)\][+-]?(?:[ \t]+(.*))?$");
re!(REF_RE, r"@((?:fig|tbl|eq):[A-Za-z0-9_\-]*[A-Za-z0-9_])");
re!(DANGLING, r"\[\^([^\]\s]+)\]");
const CITE_KEY: &str = r"[\p{L}\p{N}_](?:[\p{L}\p{N}_]|[:.#$%&\-+?<>~/][\p{L}\p{N}_])*";
static CITE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"\[(-?@{CITE_KEY}[^\[\]@;]*(?:;\s*-?@{CITE_KEY}[^\[\]@;]*)*)\]"
    ))
    .unwrap()
});
static CITE_ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^(-?)@({CITE_KEY})\s*((?s).*)$")).unwrap());
/// A citation in the text, `@key` or `@key [p. 4]`: "Lee (2019, p. 4)".
static NARRATIVE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"@({CITE_KEY})(?: ?\[([^\[\]@]*)\])?")).unwrap());
re!(REF_KEY, r"^(?:fig|tbl|eq):");
re!(
    LINKIFY,
    r#"(?:(?:https?|ftp)://|www\.)[-A-Za-z0-9@:%._+~#=]+\.[A-Za-z]+(?:[/?#][^\s<]*[^\s<?!.,:*_~'"\)])?|[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)*\.[A-Za-z]{2,}"#
);

// --- Front matter ---------------------------------------------------------------

/// Separates a leading `---` block of `key: value` lines from the body.
fn split_front_matter(s: &str) -> (Meta, &str) {
    let mut m = Meta::default();
    let Some(rest) = s.strip_prefix("---\n") else {
        return (m, s);
    };
    let mut end = None;
    let mut i = 0;
    loop {
        let j = rest[i..].find('\n');
        let line = j.map_or(&rest[i..], |j| &rest[i..i + j]);
        let t = line.trim();
        if t == "---" || t == "..." {
            end = Some(i);
            break;
        }
        match j {
            Some(j) => i += j + 1,
            None => break,
        }
    }
    let Some(end) = end else { return (m, s) };
    for line in rest[..end].split('\n') {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = unquote(value.trim());
        match key.trim().to_lowercase().as_str() {
            "title" => m.title = value,
            "subtitle" => m.subtitle = value,
            "author" => m.author = value,
            "topic" => m.topic = value,
            "date" => {
                m.date = if value.eq_ignore_ascii_case("today") {
                    chrono::Local::now().format("%B %-d, %Y").to_string()
                } else {
                    value
                }
            }
            "header" => m.header = value,
            "abstract" => m.abstract_ = value,
            "template" => m.template = value,
            "citation-style" => m.citation_style = value,
            "paragraphs" => m.paragraphs = value.to_lowercase(),
            "hide" => {
                m.hide = value
                    .split(',')
                    .map(|k| k.trim().to_lowercase())
                    .filter(|k| !k.is_empty())
                    .collect()
            }
            _ => {}
        }
    }
    let body = &rest[end..];
    (m, body.find('\n').map_or("", |i| &body[i + 1..]))
}

/// Reads a front matter value: double-quoted ones take YAML's escapes.
fn unquote(v: &str) -> String {
    let b = v.as_bytes();
    if b.len() < 2
        || !(b[0] == b'"' && b[b.len() - 1] == b'"' || b[0] == b'\'' && b[b.len() - 1] == b'\'')
    {
        return v.to_string();
    }
    let inner = &v[1..v.len() - 1];
    if b[0] == b'"'
        && let Some(u) = unescape(inner)
    {
        return u;
    }
    inner.to_string()
}

fn unescape(s: &str) -> Option<String> {
    if !s.contains(['\\', '"']) {
        return Some(s.to_string());
    }
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return None,
            '\\' => {}
            c => {
                out.push(c);
                continue;
            }
        }
        let e = chars.next()?;
        let simple = match e {
            '0' => Some('\0'),
            'a' => Some('\x07'),
            'b' => Some('\x08'),
            't' | '\t' => Some('\t'),
            'n' => Some('\n'),
            'v' => Some('\x0b'),
            'f' => Some('\x0c'),
            'r' => Some('\r'),
            'e' => Some('\x1b'),
            ' ' => Some(' '),
            '"' => Some('"'),
            '/' => Some('/'),
            '\\' => Some('\\'),
            'N' => Some('\u{85}'),
            '_' => Some('\u{a0}'),
            'L' => Some('\u{2028}'),
            'P' => Some('\u{2029}'),
            _ => None,
        };
        if let Some(c) = simple {
            out.push(c);
            continue;
        }
        let n = match e {
            'x' => 2,
            'u' => 4,
            'U' => 8,
            _ => return None,
        };
        fn hex(chars: &mut std::str::Chars, n: usize) -> Option<u32> {
            let h: String = chars.take(n).collect();
            (h.len() == n && h.chars().all(|c| c.is_ascii_hexdigit()))
                .then(|| u32::from_str_radix(&h, 16).ok())?
        }
        let r = hex(&mut chars, n)?;
        if (0xD800..0xDC00).contains(&r) {
            // A UTF-16 pair, as JSON writes it: the low half must follow as `\u`.
            if chars.next() != Some('\\') || chars.next() != Some('u') {
                return None;
            }
            let lo = hex(&mut chars, 4)?;
            if !(0xDC00..0xE000).contains(&lo) {
                return None;
            }
            out.push(char::from_u32(
                0x10000 + ((r - 0xD800) << 10) + (lo - 0xDC00),
            )?);
        } else {
            out.push(char::from_u32(r)?);
        }
    }
    Some(out)
}

// --- Raw tree from pulldown-cmark ----------------------------------------------

#[derive(Clone, Debug)]
struct RInl {
    k: K,
    r: Range<usize>,
}

#[derive(Clone, Debug)]
enum K {
    Text(String),
    Soft,
    Hard,
    Code(String),
    Math(String, bool),
    Html(String),
    Emph(Vec<RInl>),
    Strong(Vec<RInl>),
    Strike(Vec<RInl>),
    Mark(Vec<RInl>),
    Link(String, Vec<RInl>),
    Image(String, Vec<RInl>),
    FnRef(String),
}

#[derive(Clone, Debug)]
enum RBlock {
    Para(Range<usize>, Vec<RInl>),
    Heading(Range<usize>, u8, Vec<RInl>),
    List(Range<usize>, Option<u64>, bool, Vec<Vec<RBlock>>),
    Quote(Range<usize>, Vec<RBlock>),
    Code(Range<usize>, String, String),
    Rule(Range<usize>),
    Table(
        Range<usize>,
        Vec<Alignment>,
        Vec<Vec<RInl>>,
        Vec<Vec<Vec<RInl>>>,
    ),
}

type Events<'a> =
    std::iter::Peekable<pulldown_cmark::OffsetIter<'a, pulldown_cmark::DefaultBrokenLinkCallback>>;

struct Tree {
    notes: HashMap<String, Vec<RBlock>>,
    duplicate_notes: Vec<String>,
}

fn is_inline(e: &Event) -> bool {
    match e {
        Event::Text(_)
        | Event::Code(_)
        | Event::InlineMath(_)
        | Event::DisplayMath(_)
        | Event::InlineHtml(_)
        | Event::FootnoteReference(_)
        | Event::SoftBreak
        | Event::HardBreak => true,
        Event::Start(t) => matches!(
            t,
            Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }
        ),
        _ => false,
    }
}

impl Tree {
    /// Blocks up to the enclosing end tag; true when any were a paragraph
    /// tag (a loose list item's).
    fn blocks(&mut self, it: &mut Events) -> (Vec<RBlock>, bool) {
        let mut out = Vec::new();
        let mut paras = false;
        while let Some((e, r)) = it.peek().cloned() {
            if is_inline(&e) {
                let mut xs = Vec::new();
                while it.peek().is_some_and(|(e, _)| is_inline(e)) {
                    let (e, r) = it.next().unwrap();
                    xs.extend(self.inline(e, r, it));
                }
                let r = xs.first().unwrap().r.start..xs.last().unwrap().r.end;
                out.push(RBlock::Para(r, tidy(xs, false)));
                continue;
            }
            it.next();
            match e {
                Event::End(_) => break,
                Event::Rule => out.push(RBlock::Rule(r)),
                Event::Start(tag) => match tag {
                    Tag::Paragraph => {
                        paras = true;
                        let xs = self.inlines(it);
                        out.push(RBlock::Para(r, xs));
                    }
                    Tag::Heading { level, .. } => {
                        let xs = self.inlines(it);
                        out.push(RBlock::Heading(r, level as u8, xs));
                    }
                    Tag::BlockQuote(_) => {
                        let (ch, _) = self.blocks(it);
                        out.push(RBlock::Quote(r, ch));
                    }
                    Tag::CodeBlock(kind) => {
                        let lang = match kind {
                            CodeBlockKind::Fenced(info) => {
                                info.split_whitespace().next().unwrap_or("").to_string()
                            }
                            CodeBlockKind::Indented => String::new(),
                        };
                        let mut text = String::new();
                        for (e, _) in it.by_ref() {
                            match e {
                                Event::Text(t) => text.push_str(&t),
                                Event::End(_) => break,
                                _ => {}
                            }
                        }
                        if text.ends_with('\n') {
                            text.pop();
                        }
                        out.push(RBlock::Code(r, lang, text));
                    }
                    Tag::List(start) => {
                        let mut items = Vec::new();
                        let mut loose = false;
                        while let Some((e, _)) = it.next() {
                            match e {
                                Event::Start(Tag::Item) => {
                                    let (item, p) = self.blocks(it);
                                    loose |= p;
                                    items.push(item);
                                }
                                Event::End(_) => break,
                                _ => {}
                            }
                        }
                        out.push(RBlock::List(r, start, !loose, items));
                    }
                    Tag::FootnoteDefinition(label) => {
                        let (ch, _) = self.blocks(it);
                        match self.notes.entry(label.to_string()) {
                            std::collections::hash_map::Entry::Occupied(e) => {
                                self.duplicate_notes.push(e.key().clone())
                            }
                            std::collections::hash_map::Entry::Vacant(e) => {
                                e.insert(ch);
                            }
                        }
                    }
                    Tag::Table(align) => {
                        let (mut head, mut rows) = (Vec::new(), Vec::new());
                        while let Some((e, _)) = it.next() {
                            match e {
                                Event::Start(Tag::TableHead) => head = self.cells(it),
                                Event::Start(Tag::TableRow) => rows.push(self.cells(it)),
                                Event::End(_) => break,
                                _ => {}
                            }
                        }
                        out.push(RBlock::Table(r, align, head, rows));
                    }
                    // HTML blocks aren't shown.
                    _ => skip(it),
                },
                _ => {}
            }
        }
        (out, paras)
    }

    fn cells(&mut self, it: &mut Events) -> Vec<Vec<RInl>> {
        let mut cells = Vec::new();
        while let Some((e, _)) = it.next() {
            match e {
                Event::Start(Tag::TableCell) => cells.push(self.inlines(it)),
                Event::End(_) => break,
                _ => {}
            }
        }
        cells
    }

    fn inlines(&mut self, it: &mut Events) -> Vec<RInl> {
        let mut xs = Vec::new();
        while let Some((e, r)) = it.next() {
            if matches!(e, Event::End(_)) {
                break;
            }
            xs.extend(self.inline(e, r, it));
        }
        tidy(xs, false)
    }

    fn inline(&mut self, e: Event, r: Range<usize>, it: &mut Events) -> Option<RInl> {
        let k = match e {
            Event::Text(t) => K::Text(t.into_string()),
            Event::Code(t) => K::Code(t.into_string()),
            Event::InlineMath(t) => K::Math(t.into_string(), false),
            Event::DisplayMath(t) => K::Math(t.into_string(), true),
            Event::InlineHtml(t) | Event::Html(t) => K::Html(t.into_string()),
            Event::FootnoteReference(l) => K::FnRef(l.into_string()),
            Event::SoftBreak => K::Soft,
            Event::HardBreak => K::Hard,
            Event::Start(tag) => match tag {
                Tag::Emphasis => K::Emph(self.inlines(it)),
                Tag::Strong => K::Strong(self.inlines(it)),
                Tag::Strikethrough => K::Strike(self.inlines(it)),
                Tag::Link {
                    link_type,
                    dest_url,
                    ..
                } => {
                    let url = if link_type == LinkType::Email && !dest_url.starts_with("mailto:") {
                        format!("mailto:{dest_url}")
                    } else {
                        dest_url.into_string()
                    };
                    K::Link(url, self.inlines(it))
                }
                Tag::Image { dest_url, .. } => K::Image(dest_url.into_string(), self.inlines(it)),
                _ => {
                    skip(it);
                    return None;
                }
            },
            _ => return None,
        };
        Some(RInl { k, r })
    }
}

fn skip(it: &mut Events) {
    let mut depth = 1;
    for (e, _) in it.by_ref() {
        match e {
            Event::Start(_) => depth += 1,
            Event::End(_) => {
                depth -= 1;
                if depth == 0 {
                    return;
                }
            }
            _ => {}
        }
    }
}

/// Joins neighbouring text runs, then reads `==highlights==` and bare links.
fn tidy(xs: Vec<RInl>, in_link: bool) -> Vec<RInl> {
    let xs = caption_notes(merge_raw(xs));
    let xs = highlights(xs);
    let xs: Vec<RInl> = xs
        .into_iter()
        .map(|mut x| {
            match &mut x.k {
                K::Link(_, ch) | K::Image(_, ch) => *ch = tidy(std::mem::take(ch), true),
                K::Emph(ch) | K::Strong(ch) | K::Strike(ch) | K::Mark(ch) => {
                    *ch = tidy(std::mem::take(ch), in_link)
                }
                _ => {}
            }
            x
        })
        .collect();
    if in_link { xs } else { linkify(xs) }
}

fn merge_raw(xs: Vec<RInl>) -> Vec<RInl> {
    let mut out: Vec<RInl> = Vec::with_capacity(xs.len());
    for x in xs {
        if let (
            K::Text(t),
            Some(RInl {
                k: K::Text(prev),
                r,
            }),
        ) = (&x.k, out.last_mut())
        {
            prev.push_str(t);
            r.end = x.r.end;
            continue;
        }
        out.push(x);
    }
    out
}

/// `==text==`: exactly two `=`, opening before a non-space and closing after
/// one, as strikethrough's `~~` is read.
fn highlights(xs: Vec<RInl>) -> Vec<RInl> {
    if !xs
        .iter()
        .any(|x| matches!(&x.k, K::Text(t) if t.contains("==")))
    {
        return xs;
    }
    // Split text runs at delimiters: None marks a delimiter (open, close).
    let mut parts: Vec<(Option<RInl>, bool, bool, usize)> = Vec::new();
    let n = xs.len();
    for (i, x) in xs.into_iter().enumerate() {
        let K::Text(t) = &x.k else {
            parts.push((Some(x), false, false, 0));
            continue;
        };
        let b = t.as_bytes();
        let mut last = 0;
        let mut j = 0;
        while j + 1 < b.len() {
            if b[j] == b'='
                && b[j + 1] == b'='
                && (j == 0 || b[j - 1] != b'=')
                && b.get(j + 2) != Some(&b'=')
            {
                let next = t[j + 2..].chars().next();
                let prev = t[..j].chars().next_back();
                let open = match next {
                    Some(c) => !c.is_whitespace(),
                    None => i + 1 < n,
                };
                let close = match prev {
                    Some(c) => !c.is_whitespace(),
                    None => i > 0,
                };
                if open || close {
                    if j > last {
                        parts.push((
                            Some(text_at(&t[last..j], x.r.start + last)),
                            false,
                            false,
                            0,
                        ));
                    }
                    parts.push((None, open, close, x.r.start + j));
                    last = j + 2;
                    j += 2;
                    continue;
                }
            }
            j += 1;
        }
        if last < b.len() {
            parts.push((Some(text_at(&t[last..], x.r.start + last)), false, false, 0));
        }
    }
    let mut out: Vec<RInl> = Vec::new();
    let mut opener: Option<(usize, usize)> = None; // (index in out, source offset)
    for (x, open, close, at) in parts {
        match x {
            Some(x) => out.push(x),
            None => {
                if close && let Some((i, start)) = opener.take() {
                    let ch: Vec<RInl> = out.drain(i..).collect();
                    out.push(RInl {
                        k: K::Mark(merge_raw(ch)),
                        r: start..at + 2,
                    });
                } else if open {
                    if let Some((i, start)) = opener.replace((out.len(), at)) {
                        out.insert(i, text_at("==", start));
                        opener = Some((out.len(), at));
                    }
                } else {
                    out.push(text_at("==", at));
                }
            }
        }
    }
    if let Some((i, start)) = opener {
        out.insert(i, text_at("==", start));
    }
    merge_raw(out)
}

fn text_at(s: &str, at: usize) -> RInl {
    RInl {
        k: K::Text(s.to_string()),
        r: at..at + s.len(),
    }
}

/// Bare links (`https://…`, `www.…`, an email address) in text.
fn linkify(xs: Vec<RInl>) -> Vec<RInl> {
    let mut out = Vec::with_capacity(xs.len());
    for x in xs {
        let K::Text(t) = &x.k else {
            out.push(x);
            continue;
        };
        let mut last = 0;
        for m in LINKIFY.find_iter(t) {
            if m.start() > 0
                && !matches!(
                    t.as_bytes()[m.start() - 1],
                    b' ' | b'\t' | b'\n' | b'(' | b'*' | b'_' | b'~'
                )
            {
                continue;
            }
            if m.start() > last {
                out.push(text_at(&t[last..m.start()], x.r.start + last));
            }
            let s = m.as_str();
            let url = if s.starts_with("www.") {
                format!("http://{s}")
            } else if !s.contains("://") {
                format!("mailto:{s}")
            } else {
                s.to_string()
            };
            let at = x.r.start + m.start();
            out.push(RInl {
                k: K::Link(url, vec![text_at(s, at)]),
                r: at..at + s.len(),
            });
            last = m.end();
        }
        if last == 0 {
            out.push(x);
        } else if last < t.len() {
            out.push(text_at(&t[last..], x.r.start + last));
        }
    }
    out
}

/// The footnote marks `goldmark_quirks` hid in a caption (`\x02^label\x03`) as marks again.
fn caption_notes(xs: Vec<RInl>) -> Vec<RInl> {
    let mut out = Vec::with_capacity(xs.len());
    for x in xs {
        let K::Text(t) = &x.k else {
            out.push(x);
            continue;
        };
        if !t.contains('\x02') {
            out.push(x);
            continue;
        }
        let mut last = 0;
        for m in HIDDEN_NOTE.captures_iter(t) {
            let whole = m.get(0).unwrap();
            if whole.start() > last {
                out.push(RInl {
                    k: K::Text(t[last..whole.start()].into()),
                    r: x.r.clone(),
                });
            }
            out.push(RInl {
                k: K::FnRef(m[1].into()),
                r: x.r.clone(),
            });
            last = whole.end();
        }
        if last < t.len() {
            out.push(RInl {
                k: K::Text(t[last..].into()),
                r: x.r.clone(),
            });
        }
    }
    out
}

re!(HIDDEN_NOTE, r"\x02\^([^\x03]+)\x03");
re!(EMPTY_ITEM, r"^[ \t>]*(?:[-*+]|[0-9]{1,9}[.)])[ \t]*$");

/// A figure line's caption with its footnote marks (`[^x]`) hidden as `\x02^x\x03` (as long),
/// which pulldown-cmark reads as text: it takes a mark inside `![…]` as a link within the
/// image and then reads no image at all, while goldmark reads a figure with a footnote.
/// None when there's nothing to hide (or the caption has code, left as written).
fn hide_caption_notes(line: &str) -> Option<String> {
    let start = line.len() - line.trim_start_matches([' ', '\t', '>']).len();
    if !line[start..].starts_with("![") {
        return None;
    }
    // The caption runs to its matching `]`.
    let b = line.as_bytes();
    let (mut depth, mut end) = (0usize, None);
    let mut i = start + 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(i);
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let alt = &line[start + 2..end?];
    if !alt.contains("[^") || alt.contains('`') {
        return None;
    }
    let hidden = CAPTION_NOTE.replace_all(alt, "\x02^$1\x03");
    Some(format!(
        "{}{hidden}{}",
        &line[..start + 2],
        &line[start + 2 + alt.len()..]
    ))
}

re!(CAPTION_NOTE, r"\[\^([^\]\s\[]+)\]");

/// Makes pulldown-cmark read two things as the original's Markdown reader
/// (goldmark) does, changing only within lines so line numbers stay:
///
/// - A table header row with fewer cells than the delimiter row under it is
///   padded.
/// - An empty list item followed by a blank line ends every open list: the
///   blank line becomes an (unshown) HTML comment at the margin.
/// - A footnote mark in a figure's caption is a footnote (see
///   `hide_caption_notes`).
fn goldmark_quirks(src: &str) -> Option<String> {
    let lines: Vec<&str> = src.split('\n').collect();
    let mut pads = Vec::new();
    let mut ends = Vec::new();
    let mut notes = Vec::new();
    let mut fence: Option<(u8, usize)> = None;
    for i in 0..lines.len() {
        let line = lines[i].trim_start_matches([' ', '\t', '>']);
        let run = |c: u8| line.bytes().take_while(|&b| b == c).count();
        if let Some((c, n)) = fence {
            if run(c) >= n && line[run(c)..].trim().is_empty() {
                fence = None;
            }
            continue;
        }
        if let Some(c) = b"`~".iter().copied().find(|&c| run(c) >= 3) {
            fence = Some((c, run(c)));
            continue;
        }
        if let Some(l) = hide_caption_notes(lines[i]) {
            notes.push((i, l));
        }
        if EMPTY_ITEM.is_match(lines[i])
            && lines.get(i + 1).is_some_and(|l| l.trim().is_empty())
            && lines
                .get(i + 2)
                .is_some_and(|l| l.starts_with([' ', '\t']) && !l.trim().is_empty())
        {
            ends.push(i + 1);
        }
        if i == 0 || !is_delimiter_row(line) {
            continue;
        }
        let head = lines[i - 1].trim_start_matches([' ', '\t', '>']);
        let (want, have) = (cell_count(line), cell_count(head));
        if have > 0 && have < want && !head.trim().is_empty() && !is_delimiter_row(head) {
            pads.push((i - 1, want - have));
        }
    }
    if pads.is_empty() && ends.is_empty() && notes.is_empty() {
        return None;
    }
    let mut lines: Vec<String> = lines.into_iter().map(String::from).collect();
    for (i, l) in notes {
        lines[i] = l;
    }
    for i in ends {
        lines[i] = "<!---->".into();
    }
    for (i, n) in pads {
        let l = &mut lines[i];
        let trimmed = l.trim_end().len();
        l.truncate(trimmed);
        if !l.ends_with('|') || l.ends_with("\\|") {
            l.push_str(" |");
        }
        l.push_str(&" |".repeat(n));
    }
    Some(lines.join("\n"))
}

pub(crate) fn is_delimiter_row(line: &str) -> bool {
    let l = line.trim();
    l.contains('|')
        && l.contains('-')
        && l.trim_matches('|').split('|').all(|c| {
            let c = c.trim();
            let c = c.strip_prefix(':').unwrap_or(c);
            let c = c.strip_suffix(':').unwrap_or(c);
            !c.is_empty() && c.bytes().all(|b| b == b'-')
        })
}

fn cell_count(line: &str) -> usize {
    let l = line.trim();
    let l = l.strip_prefix('|').unwrap_or(l);
    let l = if l.ends_with('|') && !l.ends_with("\\|") {
        &l[..l.len() - 1]
    } else {
        l
    };
    if l.is_empty() {
        return 0;
    }
    let b = l.as_bytes();
    1 + (0..b.len())
        .filter(|&i| b[i] == b'|' && (i == 0 || b[i - 1] != b'\\'))
        .count()
}

fn parse_tree(body: &str) -> (Vec<RBlock>, Tree) {
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_SMART_PUNCTUATION
        | Options::ENABLE_MATH;
    let mut it = Parser::new_ext(body, opts).into_offset_iter().peekable();
    let mut tree = Tree {
        notes: HashMap::new(),
        duplicate_notes: Vec::new(),
    };
    let (blocks, _) = tree.blocks(&mut it);
    (blocks, tree)
}

// --- Model from the raw tree ------------------------------------------------------

/// Parses `source`, resolving image paths against `base_dir` (the document's
/// folder). Image paths in the model are absolute.
pub fn parse(source: &str, base_dir: Option<&Path>) -> Document {
    let normalized;
    let source = if source.contains('\r') {
        normalized = source.replace("\r\n", "\n").replace('\r', "\n");
        &normalized
    } else {
        source
    };
    let (meta, body) = split_front_matter(source);
    let line_base = source.matches('\n').count() - body.matches('\n').count();
    let padded = goldmark_quirks(body);
    let body = padded.as_deref().unwrap_or(body);
    let (raw, tree) = parse_tree(body);

    let mut p = P {
        src: body,
        base: base_dir.map(Path::to_path_buf),
        line_base,
        newlines: body.match_indices('\n').map(|(i, _)| i).collect(),
        notes: tree.notes,
        reading: HashSet::new(),
        inner: HashSet::new(),
        labels: HashMap::new(),
        warnings: Vec::new(),
    };
    let mut referenced = HashSet::new();
    fn refs_in(bs: &[RBlock], out: &mut HashSet<String>) {
        fn inl(xs: &[RInl], out: &mut HashSet<String>) {
            for x in xs {
                match &x.k {
                    K::FnRef(l) => {
                        out.insert(l.clone());
                    }
                    K::Emph(c)
                    | K::Strong(c)
                    | K::Strike(c)
                    | K::Mark(c)
                    | K::Link(_, c)
                    | K::Image(_, c) => inl(c, out),
                    _ => {}
                }
            }
        }
        for b in bs {
            match b {
                RBlock::Para(_, xs) | RBlock::Heading(_, _, xs) => inl(xs, out),
                RBlock::List(_, _, _, items) => items.iter().for_each(|i| refs_in(i, out)),
                RBlock::Quote(_, ch) => refs_in(ch, out),
                RBlock::Table(_, _, h, rows) => {
                    h.iter().for_each(|c| inl(c, out));
                    rows.iter().flatten().for_each(|c| inl(c, out));
                }
                _ => {}
            }
        }
    }
    refs_in(&raw, &mut referenced);
    for note in p.notes.values() {
        refs_in(note, &mut referenced);
    }
    let mut unused: Vec<&String> = p
        .notes
        .keys()
        .filter(|l| !referenced.contains(*l))
        .collect();
    unused.sort();
    for l in unused {
        p.warnings
            .push(format!("footnote nothing refers to: [^{l}]"));
    }
    for l in &tree.duplicate_notes {
        p.warnings
            .push(format!("footnote label used twice: [^{l}]"));
    }

    let mut blocks = p.blocks(&raw);
    raise_headings(&mut blocks);
    p.number(&mut blocks);
    p.resolve(&mut blocks);
    Document {
        meta,
        blocks,
        warnings: p.warnings,
    }
}

/// The citation styles front matter can name (`citation-style`), as Typst
/// names them; the first is the default.
pub const STYLES: &[&str] = &[
    "apa",
    "chicago-author-date",
    "harvard-cite-them-right",
    "ieee",
    "mla",
    "nature",
    "vancouver",
];

/// Resolves the citations against `bib`, the document's BibLaTeX file
/// (`Name.bib`; None if there's none): those of a key it lacks are marked
/// missing, with a warning. True when any citation is of a source it has:
/// then the reference list is shown, in the front matter's style, at the
/// first `[References]`, or at the end under a References heading.
pub fn use_bibliography(d: &mut Document, bib: Option<&[u8]>) -> bool {
    let keys = bib.map(bib_keys).unwrap_or_default();
    let mut lists = 0;
    let mut known = false;
    let mut missing = Vec::new();
    walk(
        &mut d.blocks,
        &mut |b| lists += (b.ty == BIBLIOGRAPHY) as usize,
        &mut |x| {
            for c in &mut x.cites {
                if keys.contains(&c.key) {
                    known = true;
                    continue;
                }
                c.missing = true;
                if !missing.contains(&c.key) {
                    missing.push(c.key.clone());
                }
            }
        },
    );
    if lists > 1 {
        d.warnings
            .push("[References] is there twice: the list is shown at the first".into());
    }
    for k in missing {
        d.warnings.push(format!(
            "citation of a source not in the document's references: @{k}"
        ));
    }
    if !known {
        return false;
    }
    let wanted = d.meta.citation_style.trim().to_lowercase();
    let style = if wanted.is_empty() {
        STYLES[0]
    } else if let Some(s) = STYLES.iter().find(|s| **s == wanted) {
        s
    } else {
        d.warnings.push(format!(
            "unknown citation style \"{}\": using {} (one of {})",
            d.meta.citation_style,
            STYLES[0],
            STYLES.join(", ")
        ));
        STYLES[0]
    };
    if lists > 0 {
        let mut first = true;
        walk(
            &mut d.blocks,
            &mut |b| {
                if b.ty == BIBLIOGRAPHY && std::mem::take(&mut first) {
                    b.text = style.to_string();
                }
            },
            &mut |_| {},
        );
    } else {
        d.blocks.push(Block {
            ty: HEADING,
            level: 1,
            inlines: vec![Inline::text("References")],
            ..Default::default()
        });
        d.blocks.push(Block {
            ty: BIBLIOGRAPHY,
            text: style.to_string(),
            ..Default::default()
        });
    }
    true
}

/// The keys of a BibLaTeX file's entries.
fn bib_keys(src: &[u8]) -> HashSet<String> {
    bib_entries(src).into_iter().map(|(k, _)| k).collect()
}

/// A BibLaTeX file's entries in order: each key and the bytes of its `@type{…}` (`@comment`,
/// `@string` and `@preamble` aren't entries; text between entries is skipped).
pub fn bib_entries(src: &[u8]) -> Vec<(String, std::ops::Range<usize>)> {
    let mut entries = Vec::new();
    let mut i = 0;
    while let Some(at) = src[i..].iter().position(|&c| c == b'@') {
        let start = i + at;
        let Some(open) = src[start..]
            .iter()
            .position(|&c| c == b'{' || c == b'(')
            .map(|o| start + o)
        else {
            break;
        };
        let ty = String::from_utf8_lossy(&src[start + 1..open])
            .trim()
            .to_ascii_lowercase();
        let end = bib_closing(src, open);
        i = end;
        if ty.is_empty() || ty.contains([' ', '\t', '\n', '@']) {
            i = start + 1;
            continue;
        }
        if matches!(ty.as_str(), "comment" | "string" | "preamble") {
            continue;
        }
        let body = &src[open + 1..(end - 1).max(open + 1)];
        let key = body.split(|&c| c == b',').next().unwrap_or_default();
        let key = String::from_utf8_lossy(key).trim().to_string();
        if !key.is_empty() {
            entries.push((key, start..end));
        }
    }
    entries
}

/// The offset just past the bracket matching the one at `src[open]`, or the
/// end when it isn't closed.
fn bib_closing(src: &[u8], open: usize) -> usize {
    let want = if src[open] == b'(' { b')' } else { b'}' };
    let mut depth = 0;
    let mut j = open + 1;
    while j < src.len() {
        match src[j] {
            b'\\' => j += 1,
            b'{' => depth += 1,
            b'}' if depth > 0 => depth -= 1,
            c if c == want && depth == 0 => return j + 1,
            _ => {}
        }
        j += 1;
    }
    src.len()
}

fn raise_headings(bs: &mut [Block]) {
    let mut top = 6;
    walk(
        bs,
        &mut |b| {
            if b.ty == HEADING {
                top = top.min(b.level)
            }
        },
        &mut |_| {},
    );
    if top > 1 {
        walk(
            bs,
            &mut |b| {
                if b.ty == HEADING {
                    b.level -= top - 1
                }
            },
            &mut |_| {},
        );
    }
}

struct P<'a> {
    src: &'a str,
    base: Option<PathBuf>,
    line_base: usize,
    newlines: Vec<usize>,
    notes: HashMap<String, Vec<RBlock>>,
    reading: HashSet<String>,
    inner: HashSet<String>,
    labels: HashMap<String, (&'static str, u32)>,
    warnings: Vec<String>,
}

enum Seg<'r> {
    Para(&'r [RInl]),
    Equation {
        tex: String,
        attrs: String,
        at: usize,
    },
}

impl P<'_> {
    fn line(&self, at: usize) -> u32 {
        (self.line_base + self.newlines.partition_point(|&n| n < at) + 1) as u32
    }

    fn raw(&self, r: &Range<usize>) -> &str {
        self.src[r.clone()].trim()
    }

    fn raw_of(&self, xs: &[RInl]) -> &str {
        match (xs.first(), xs.last()) {
            (Some(a), Some(b)) => self.src[a.r.start..b.r.end].trim(),
            _ => "",
        }
    }

    fn blocks(&mut self, bs: &[RBlock]) -> Vec<Block> {
        let mut out = Vec::new();
        for (i, b) in bs.iter().enumerate() {
            match b {
                RBlock::Para(r, xs) => {
                    // A table caption is taken by the table before it.
                    if i > 0
                        && matches!(bs[i - 1], RBlock::Table(..))
                        && TABLE_CAPTION.is_match(self.raw(r))
                    {
                        continue;
                    }
                    for seg in self.segments(xs) {
                        out.push(match seg {
                            Seg::Para(xs) => {
                                let mut b = self.paragraph(xs);
                                b.line = self.line(xs[0].r.start);
                                b
                            }
                            Seg::Equation { tex, attrs, at } => {
                                let (id, _) = parse_attrs(&attrs);
                                let text = tex.trim().to_string();
                                let error = self.check_tex(&text);
                                Block {
                                    ty: EQUATION,
                                    label: if id.starts_with("eq:") {
                                        id
                                    } else {
                                        String::new()
                                    },
                                    text,
                                    error,
                                    line: self.line(at),
                                    ..Default::default()
                                }
                            }
                        });
                    }
                }
                RBlock::Heading(r, level, xs) => out.push(Block {
                    ty: HEADING,
                    level: *level,
                    inlines: self.inlines(xs),
                    line: self.line(r.start),
                    ..Default::default()
                }),
                RBlock::List(r, start, tight, items) => out.push(Block {
                    ty: LIST,
                    ordered: start.is_some(),
                    start: start.unwrap_or(0),
                    tight: *tight,
                    items: items.iter().map(|i| self.blocks(i)).collect(),
                    line: self.line(r.start),
                    ..Default::default()
                }),
                RBlock::Quote(r, ch) => {
                    let mut ch = ch.clone();
                    let mut b = Block {
                        ty: QUOTE,
                        line: self.line(r.start),
                        ..Default::default()
                    };
                    if let Some((kind, title)) = self.callout(&mut ch) {
                        b.callout = kind;
                        b.title = Some(title);
                    }
                    b.children = self.blocks(&ch);
                    out.push(b);
                }
                RBlock::Code(r, lang, text) => out.push(Block {
                    ty: CODE_BLOCK,
                    lang: lang.clone(),
                    text: text.clone(),
                    line: self.line(r.start),
                    ..Default::default()
                }),
                RBlock::Rule(r) => out.push(Block {
                    ty: RULE,
                    line: self.line(r.start),
                    ..Default::default()
                }),
                RBlock::Table(r, align, head, rows) => {
                    let mut t = self.table(align, head, rows);
                    if let Some(RBlock::Para(nr, nxs)) = bs.get(i + 1)
                        && TABLE_CAPTION.is_match(self.raw(nr))
                    {
                        let caption = self.inlines(nxs);
                        (t.caption, t.label, _) = strip_caption(caption, &TABLE_CAPTION);
                    }
                    t.line = self.line(r.start);
                    out.push(t);
                }
            }
        }
        out
    }

    /// Splits a paragraph at its equations: lines starting `$$`, up to one
    /// ending `$$` (and perhaps an attribute block).
    fn segments<'r>(&self, xs: &'r [RInl]) -> Vec<Seg<'r>> {
        let mut lines: Vec<Range<usize>> = Vec::new();
        let mut a = 0;
        for (i, x) in xs.iter().enumerate() {
            if matches!(x.k, K::Soft | K::Hard) {
                lines.push(a..i);
                a = i + 1;
            }
        }
        lines.push(a..xs.len());
        lines.retain(|l| !l.is_empty());
        if !lines
            .iter()
            .any(|l| self.raw_of(&xs[l.clone()]).starts_with("$$"))
        {
            return vec![Seg::Para(xs)];
        }
        let mut out = Vec::new();
        let mut para: Option<usize> = None; // index in xs where the pending paragraph starts
        let mut i = 0;
        while i < lines.len() {
            let l = lines[i].clone();
            let raw = self.raw_of(&xs[l.clone()]);
            if !raw.starts_with("$$") {
                para.get_or_insert(l.start);
                i += 1;
                continue;
            }
            if let Some(s) = para.take() {
                out.push(Seg::Para(&xs[s..lines[i - 1].end]));
            }
            let at = xs[l.start].r.start;
            // Read by pulldown as display math, perhaps over several lines.
            if let K::Math(tex, true) = &xs[l.start].k {
                let rest: String = xs[l.start + 1..l.end]
                    .iter()
                    .map(|x| match &x.k {
                        K::Text(t) => t.as_str(),
                        _ => "\u{0}",
                    })
                    .collect();
                let rest = rest.trim();
                if rest.is_empty() || ATTR_BLOCK.is_match(rest) {
                    let attrs = ATTR_BLOCK
                        .captures(rest)
                        .map_or(String::new(), |c| c[1].to_string());
                    out.push(Seg::Equation {
                        tex: tex.clone(),
                        attrs,
                        at,
                    });
                    i += 1;
                    continue;
                }
            }
            // Otherwise as the original reads it, line by line.
            let mut tex = String::new();
            let mut attrs = String::new();
            let mut first = true;
            while i < lines.len() {
                let raw = self.raw_of(&xs[lines[i].clone()]);
                let line = if first { &raw[2..] } else { raw };
                first = false;
                i += 1;
                let mut s = line.trim_end();
                let mut a = "";
                if let Some(c) = TRAILING_ATTRS.captures(s) {
                    a = c.get(1).unwrap().as_str();
                    s = s[..c.get(0).unwrap().start()].trim_end();
                }
                if let Some(s) = s.strip_suffix("$$") {
                    tex.push_str(s);
                    attrs = a.to_string();
                    break;
                }
                tex.push_str(line);
                tex.push('\n');
            }
            out.push(Seg::Equation { tex, attrs, at });
        }
        if let Some(s) = para {
            out.push(Seg::Para(&xs[s..]));
        }
        out
    }

    fn callout(&self, ch: &mut Vec<RBlock>) -> Option<(String, String)> {
        let Some(RBlock::Para(r, xs)) = ch.first_mut() else {
            return None;
        };
        let raw = self.src[r.clone()].trim();
        let first = raw.split('\n').next().unwrap_or("").trim();
        let m = CALLOUT.captures(first)?;
        let kind = m[1].to_lowercase();
        let mut title = m.get(2).map_or("", |t| t.as_str()).trim().to_string();
        if title.is_empty() {
            let mut c = kind.chars();
            title = c
                .next()
                .map(|f| f.to_uppercase().chain(c).collect())
                .unwrap_or_default();
        }
        // Drop the inlines up to and including the first line's end.
        let cut = xs
            .iter()
            .position(|x| matches!(x.k, K::Soft | K::Hard))
            .map_or(xs.len(), |i| i + 1);
        xs.drain(..cut);
        if xs.is_empty() {
            ch.remove(0);
        } else {
            r.start = xs[0].r.start;
        }
        Some((kind, title))
    }

    fn paragraph(&mut self, xs: &[RInl]) -> Block {
        let raw = self.raw_of(xs);
        if let Some(m) = TOC_RE.captures(raw) {
            return Block {
                ty: TOC,
                level: m.get(1).map_or(3, |d| d.as_str().parse().unwrap()), // 3: as Word's default
                title: m.get(2).map(|t| t.as_str().to_string()),
                ..Default::default()
            };
        }
        match raw {
            "[References]" | "[references]" => {
                return Block {
                    ty: BIBLIOGRAPHY,
                    ..Default::default()
                };
            }
            r"\pagebreak" | r"\newpage" => {
                return Block {
                    ty: PAGE_BREAK,
                    ..Default::default()
                };
            }
            _ => {}
        }
        if let Some(b) = self.figure(xs) {
            return b;
        }
        if let Some(b) = self.grid(xs) {
            return b;
        }
        Block {
            ty: PARAGRAPH,
            inlines: self.inlines(xs),
            ..Default::default()
        }
    }

    /// A paragraph holding only an image and an optional attribute block.
    fn figure(&mut self, xs: &[RInl]) -> Option<Block> {
        let K::Image(url, alt) = &xs.first()?.k else {
            return None;
        };
        let mut rest = String::new();
        for x in &xs[1..] {
            match x.k {
                K::Text(_) => rest.push_str(&self.src[x.r.clone()]),
                K::Soft | K::Hard => {}
                _ => return None,
            }
        }
        let rest = rest.trim();
        let (id, kv) = if rest.is_empty() {
            (String::new(), HashMap::new())
        } else {
            parse_attrs(&ATTR_BLOCK.captures(rest)?[1])
        };
        let mut b = Block {
            ty: FIGURE,
            caption: self.inlines(alt),
            label: id,
            ..Default::default()
        };
        (b.src, b.missing) = self.image(url);
        figure_layout(&mut b, &kv);
        Some(b)
    }

    /// Two or more images ending in a `Figure:` caption.
    fn grid(&mut self, xs: &[RInl]) -> Option<Block> {
        let mut imgs = Vec::new();
        let mut c = 0;
        while c < xs.len() {
            match &xs[c].k {
                K::Image(url, alt) => imgs.push((url, alt)),
                K::Soft | K::Hard => {}
                K::Text(t) if t.trim().is_empty() => {}
                _ => break,
            }
            c += 1;
        }
        if imgs.len() < 2 || c == xs.len() {
            return None;
        }
        let mut caption = Vec::new();
        for x in &xs[c..] {
            self.inline(&mut caption, x);
        }
        let mut caption = split_refs(split_cites(merge_text(caption)));
        if let Some(f) = caption.first_mut().filter(|f| f.ty == TEXT) {
            f.text = f.text.trim_start_matches([' ', '\t']).to_string();
        }
        if !caption
            .first()
            .is_some_and(|f| f.ty == TEXT && FIGURE_CAPTION.is_match(&f.text))
        {
            return None;
        }
        let mut b = Block {
            ty: FIGURE,
            ..Default::default()
        };
        let kv;
        (b.caption, b.label, kv) = strip_caption(caption, &FIGURE_CAPTION);
        for (url, alt) in &imgs {
            let mut pic = Picture {
                alt: self.inlines(alt),
                ..Default::default()
            };
            (pic.src, pic.missing) = self.image(url);
            b.pictures.push(pic);
        }
        let cols = blocks::grid_columns(kv.get("columns").map_or("", String::as_str));
        b.columns = blocks::grid_rows(&cols, imgs.len());
        figure_layout(&mut b, &kv);
        Some(b)
    }

    /// An image reference's absolute path, or "" and what's missing.
    fn image(&mut self, dest: &str) -> (String, String) {
        if dest.is_empty() {
            return (String::new(), "no image".into());
        }
        if dest.contains("://") {
            self.warnings
                .push(format!("online images aren't supported: {dest}"));
            return (String::new(), dest.into());
        }
        match self.base.as_deref().and_then(|b| image_path(b, dest)) {
            Some(p) => (p.to_string_lossy().into_owned(), String::new()),
            None => {
                self.warnings.push(if is_local(dest) {
                    format!("image not found: {dest}")
                } else {
                    format!("image outside the document's folder: {dest}")
                });
                (String::new(), dest.into())
            }
        }
    }

    fn table(&mut self, align: &[Alignment], head: &[Vec<RInl>], rows: &[Vec<Vec<RInl>>]) -> Block {
        let align: Vec<&'static str> = align
            .iter()
            .map(|a| match a {
                Alignment::Left => "left",
                Alignment::Center => "center",
                Alignment::Right => "right",
                Alignment::None => "",
            })
            .collect();
        let n = align.len();
        let mut row = |cells: &[Vec<RInl>]| -> Vec<Vec<Inline>> {
            let mut out: Vec<Vec<Inline>> = cells
                .iter()
                .take(n)
                .map(|c| {
                    let mut xs = self.inlines(c);
                    cell_math(&mut xs);
                    xs
                })
                .collect();
            out.resize_with(n, Vec::new);
            out
        };
        let header = row(head);
        let rows = rows.iter().map(|r| row(r)).collect();
        Block {
            ty: TABLE,
            align,
            header,
            rows,
            ..Default::default()
        }
    }

    fn inlines(&mut self, xs: &[RInl]) -> Vec<Inline> {
        let mut out = Vec::new();
        for x in xs {
            self.inline(&mut out, x);
        }
        split_refs(split_cites(merge_text(out)))
    }

    fn inline(&mut self, out: &mut Vec<Inline>, x: &RInl) {
        match &x.k {
            K::Text(t) => out.push(Inline::text(t.as_str())),
            K::Soft => out.push(Inline::text(" ")),
            K::Hard => out.push(Inline {
                ty: LINE_BREAK,
                ..Default::default()
            }),
            K::Code(t) => out.push(Inline {
                ty: CODE,
                text: t.clone(),
                ..Default::default()
            }),
            K::Emph(c) => out.push(Inline::wrap(EMPH, self.inlines(c))),
            K::Strong(c) => out.push(Inline::wrap(STRONG, self.inlines(c))),
            K::Strike(c) => out.push(Inline::wrap(STRIKE, self.inlines(c))),
            K::Mark(c) => out.push(Inline::wrap(HIGHLIGHT, self.inlines(c))),
            K::Link(url, c) => out.push(Inline {
                url: url.clone(),
                ..Inline::wrap(LINK, self.inlines(c))
            }),
            K::Image(url, _) => {
                let (src, _) = self.image(url);
                out.push(Inline {
                    ty: IMAGE,
                    src,
                    ..Default::default()
                });
            }
            K::Html(h) => {
                let tag = h.replace(' ', "").to_lowercase();
                if tag == "<br>" || tag == "<br/>" {
                    out.push(Inline {
                        ty: LINE_BREAK,
                        ..Default::default()
                    });
                }
            }
            K::Math(tex, display) => {
                let text = tex.trim().to_string();
                let error = self.check_tex(&text);
                out.push(Inline {
                    ty: MATH,
                    text,
                    display: *display,
                    error,
                    ..Default::default()
                });
            }
            K::FnRef(label) => {
                let Some(note) = self.notes.get(label).cloned() else {
                    out.push(Inline::text(format!("[^{label}]")));
                    return;
                };
                if self.reading.contains(label) {
                    self.warnings
                        .push(format!("footnote marked inside itself: [^{label}]"));
                    return;
                }
                // Within a note, each note is read once: notes marking another
                // twice would otherwise copy it 2ⁿ times down a chain.
                if self.reading.is_empty() {
                    self.inner.clear();
                } else if self.inner.contains(label) {
                    self.warnings
                        .push(format!("footnote marked twice within a note: [^{label}]"));
                    return;
                }
                self.inner.insert(label.clone());
                self.reading.insert(label.clone());
                let blocks = self.blocks(&note);
                out.push(Inline {
                    ty: FOOTNOTE,
                    blocks,
                    ..Default::default()
                });
                self.reading.remove(label);
            }
        }
    }

    /// What would stop mitex reading the LaTeX (a `}` with no `{`), warned
    /// about; "" when nothing.
    fn check_tex(&mut self, tex: &str) -> String {
        let b = tex.as_bytes();
        let mut depth = 0i32;
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'\\' => i += 1,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth < 0 {
                        let msg = "a } with no { before it";
                        self.warnings
                            .push(format!("math can't be read ({msg}): {tex}"));
                        return msg.into();
                    }
                }
                _ => {}
            }
            i += 1;
        }
        String::new()
    }

    /// Numbers figures, tables and labelled equations in document order.
    fn number(&mut self, blocks: &mut [Block]) {
        let (mut figs, mut tables, mut eqs) = (0, 0, 0);
        let labels = &mut self.labels;
        let warnings = &mut self.warnings;
        walk(
            blocks,
            &mut |b| {
                let kind = match b.ty {
                    FIGURE => {
                        figs += 1;
                        b.number = figs;
                        KIND_FIGURE
                    }
                    TABLE => {
                        tables += 1;
                        b.number = tables;
                        KIND_TABLE
                    }
                    // One that can't be read isn't drawn as an equation.
                    EQUATION if !b.label.is_empty() && b.error.is_empty() => {
                        eqs += 1;
                        b.number = eqs;
                        KIND_EQUATION
                    }
                    _ => return,
                };
                if !b.label.is_empty() {
                    if labels.contains_key(&b.label) {
                        warnings.push(format!("label used twice: {}", b.label));
                    } else {
                        labels.insert(b.label.clone(), (kind, b.number));
                    }
                }
            },
            &mut |_| {},
        );
    }

    fn resolve(&mut self, blocks: &mut [Block]) {
        let labels = &self.labels;
        let warnings = &mut self.warnings;
        let mut dangling = HashSet::new();
        walk(blocks, &mut |_| {}, &mut |x| match x.ty {
            REF => match labels.get(&x.label) {
                Some(&(kind, n)) => (x.kind, x.number) = (kind, n),
                None => warnings.push(format!("reference to unknown label: @{}", x.label)),
            },
            TEXT => {
                for m in DANGLING.captures_iter(&x.text) {
                    if dangling.insert(m[1].to_string()) {
                        warnings.push(format!("footnote with no note: [^{}]", &m[1]));
                    }
                }
            }
            _ => {}
        });
    }
}

fn cell_math(xs: &mut [Inline]) {
    for x in xs {
        if x.ty == MATH {
            x.text = x.text.replace(r"\|", "|");
        }
        cell_math(&mut x.children);
    }
}

fn figure_layout(b: &mut Block, kv: &HashMap<String, String>) {
    if let Some(w) = kv.get("width") {
        b.width = parse_width(w);
    }
    let a = kv
        .get("align")
        .map(|a| a.to_lowercase())
        .unwrap_or_default();
    if a == "left" || a == "right" {
        b.position = a;
        b.wrap = kv
            .get("wrap")
            .is_some_and(|w| w.trim().eq_ignore_ascii_case("true"));
    }
    let br = kv
        .get("border")
        .map(|b| b.trim().to_lowercase())
        .unwrap_or_default();
    if br != "none" {
        b.border = br;
    }
}

fn parse_width(v: &str) -> f64 {
    match v.trim().trim_end_matches('%').trim().parse::<f64>() {
        Ok(f) if f > 0.0 && f.is_finite() => f.min(100.0),
        _ => 0.0,
    }
}

/// Reads `#id key=value key="quoted value" .class`.
pub(crate) fn parse_attrs(s: &str) -> (String, HashMap<String, String>) {
    let mut id = String::new();
    let mut kv = HashMap::new();
    for f in attr_fields(s) {
        if let Some(rest) = f.strip_prefix('#') {
            id = rest.to_string();
        } else if let Some((k, v)) = f.split_once('=') {
            kv.insert(
                k.to_lowercase(),
                v.trim_matches(['"', '\'', '“', '”', '‘', '’']).to_string(),
            );
        }
    }
    (id, kv)
}

/// Splits on spaces outside quotes.
fn attr_fields(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote = None;
    for r in s.chars() {
        match quote {
            Some(q) => {
                if r == q || (q == '“' && r == '”') {
                    quote = None;
                }
                cur.push(r);
            }
            None if matches!(r, '"' | '\'' | '“') => {
                quote = Some(r);
                cur.push(r);
            }
            None if r == ' ' || r == '\t' => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(r),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Strips `prefix` (`Table:`, `Figure:`) from a caption's front and an
/// attribute block from its end: the caption, the block's id and the rest.
fn strip_caption(
    mut xs: Vec<Inline>,
    prefix: &Regex,
) -> (Vec<Inline>, String, HashMap<String, String>) {
    if let Some(f) = xs.first_mut().filter(|f| f.ty == TEXT) {
        f.text = prefix
            .replace_all(&f.text, "")
            .trim_start_matches(' ')
            .to_string();
        if f.text.is_empty() {
            xs.remove(0);
        }
    }
    let mut id = String::new();
    let mut kv = HashMap::new();
    if let Some(l) = xs.last_mut().filter(|l| l.ty == TEXT)
        && let Some(c) = TRAILING_ATTRS.captures(&l.text)
    {
        (id, kv) = parse_attrs(&c[1]);
        let at = c.get(0).unwrap().start();
        l.text.truncate(at);
        if l.text.is_empty() {
            xs.pop();
        }
    }
    (xs, id, kv)
}

fn merge_text(xs: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::with_capacity(xs.len());
    for x in xs {
        if x.ty == TEXT && out.last().is_some_and(|l| l.ty == TEXT) {
            out.last_mut().unwrap().text.push_str(&x.text);
        } else {
            out.push(x);
        }
    }
    out
}

/// Turns `[@a]`, `[@a, p. 4]`, `[@a; @b]`, `[-@a]`, `@a` and `@a [p. 4]` in text into
/// citations; `@fig:a` and the like are left for `split_refs`.
fn split_cites(xs: Vec<Inline>) -> Vec<Inline> {
    let xs = split_text(xs, "@", |t, out| {
        let mut last = 0;
        for m in CITE_RE.captures_iter(t) {
            let Some(cites) = parse_cites(&m[1]) else {
                continue;
            };
            let whole = m.get(0).unwrap();
            if whole.start() > last {
                out.push(Inline::text(&t[last..whole.start()]));
            }
            out.push(Inline {
                ty: CITE,
                cites,
                ..Default::default()
            });
            last = whole.end();
        }
        last
    });
    split_text(xs, "@", |t, out| {
        let mut last = 0;
        for m in NARRATIVE.captures_iter(t) {
            let whole = m.get(0).unwrap();
            // Not inside a word (an email address) or a URL, nor a cross-reference.
            if whole.start() > 0 && {
                let c = t.as_bytes()[whole.start() - 1];
                c == b'_' || c == b'/' || c.is_ascii_alphanumeric()
            } || REF_KEY.is_match(&m[1])
            {
                continue;
            }
            if whole.start() > last {
                out.push(Inline::text(&t[last..whole.start()]));
            }
            out.push(Inline {
                ty: CITE,
                cites: vec![Cite {
                    key: m[1].to_string(),
                    locator: m.get(2).map_or("", |l| l.as_str().trim()).to_string(),
                    missing: false,
                    form: "prose",
                }],
                ..Default::default()
            });
            last = whole.end();
        }
        last
    })
}

fn parse_cites(s: &str) -> Option<Vec<Cite>> {
    s.split(';')
        .map(|item| {
            let m = CITE_ITEM.captures(item.trim())?;
            if REF_KEY.is_match(&m[2]) {
                return None;
            }
            let loc = m[3].strip_prefix(',').unwrap_or(&m[3]).trim();
            Some(Cite {
                key: m[2].to_string(),
                locator: loc.to_string(),
                missing: false,
                form: if m[1].is_empty() { "" } else { "year" },
            })
        })
        .collect()
}

/// Turns `@fig:a`, `@tbl:b` and `@eq:c` in text into references.
fn split_refs(xs: Vec<Inline>) -> Vec<Inline> {
    split_text(xs, "@", |t, out| {
        let mut last = 0;
        for m in REF_RE.captures_iter(t) {
            let whole = m.get(0).unwrap();
            // Not inside a word (an email address).
            if whole.start() > 0 && {
                let c = t.as_bytes()[whole.start() - 1];
                c == b'_' || c.is_ascii_alphanumeric()
            } {
                continue;
            }
            if whole.start() > last {
                out.push(Inline::text(&t[last..whole.start()]));
            }
            out.push(Inline {
                ty: REF,
                label: m[1].to_string(),
                ..Default::default()
            });
            last = whole.end();
        }
        last
    })
}

/// Runs `split` over each text run containing `needle`; it pushes what it
/// found and returns where its unsplit tail starts.
fn split_text(
    xs: Vec<Inline>,
    needle: &str,
    split: impl Fn(&str, &mut Vec<Inline>) -> usize,
) -> Vec<Inline> {
    let mut out = Vec::with_capacity(xs.len());
    for x in xs {
        if x.ty != TEXT || !x.text.contains(needle) {
            out.push(x);
            continue;
        }
        let last = split(&x.text, &mut out);
        if last == 0 {
            out.push(x);
        } else if last < x.text.len() {
            out.push(Inline::text(&x.text[last..]));
        }
    }
    out
}

// --- Images -------------------------------------------------------------------

/// Go's filepath.IsLocal: relative, and not escaping its folder.
fn is_local(p: &str) -> bool {
    let p = Path::new(p);
    if p.as_os_str().is_empty() {
        return false;
    }
    let mut depth = 0i32;
    for c in p.components() {
        match c {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The file an image reference names in `base` (the document's folder),
/// also through symlinks: its absolute path. Percent-encoded references
/// (`my%20picture.png`) are tried decoded too.
pub fn image_path(base: &Path, reference: &str) -> Option<PathBuf> {
    if reference.is_empty() || reference.contains("://") {
        return None;
    }
    let base = std::path::absolute(base).ok()?;
    let real_base = base.canonicalize().ok()?;
    let decoded = percent_decode(reference).filter(|d| d != reference);
    [Some(reference.to_string()), decoded]
        .into_iter()
        .flatten()
        .find_map(|r| {
            if !is_local(&r) {
                return None;
            }
            let p = base.join(&r);
            let real = p.canonicalize().ok()?;
            (real.starts_with(&real_base) && real.is_file()).then_some(p)
        })
}

// --- Word count -----------------------------------------------------------------

re!(FENCED, r"```[\s\S]*?```");
re!(QUOTE_LINES, r"(?m)^ {0,3}>.*$");
/// Lines that are directives, not words: page breaks, the table of contents and where the references go.
pub static DIRECTIVE_LINES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^[ \t]*(?:\\pagebreak|\\newpage|\[TOC\](?:\{[^}\n]*\})?|\[[Rr]eferences\])[ \t]*$",
    )
    .unwrap()
});
re!(IMAGES, r"!\[[^\]]*\]\([^)]*\)(\{[^}]*\})?");
re!(ID_ATTRS, r"\{#[^}]*\}");
re!(MARKS, r"[#>*_`~|:]+");
re!(CJK, r"[\p{Han}\p{Hiragana}\p{Katakana}ー]");
re!(
    WORD,
    r"[\p{L}\p{N}][\p{L}\p{N}'’]*(?:-[\p{L}\p{N}][\p{L}\p{N}'’]*)*"
);
re!(NOTE_MARK, r"(^|[^\\])\[\^[^\]\s]+\]");

/// Words in the document's body, as the original's status bar counts them
/// (Word's way: each CJK character is a word, a hyphenated word is one).
/// Front matter, figures, footnote texts and code fences don't count.
pub fn word_count(markdown: &str) -> usize {
    word_count_with(markdown, true)
}

/// `word_count`; with `quotes` false, block quotes' (and callouts') `>` lines don't count either.
pub fn word_count_with(markdown: &str, quotes: bool) -> usize {
    let body = stats_body(markdown);
    let body = FENCED.replace_all(&body, " ");
    let body = if quotes {
        body
    } else {
        QUOTE_LINES.replace_all(&body, " ").into_owned().into()
    };
    let body = DIRECTIVE_LINES.replace_all(&body, " ");
    let body = IMAGES.replace_all(&body, " ");
    let body = ID_ATTRS.replace_all(&body, " ");
    let body = MARKS.replace_all(&body, " ");
    let cjk = CJK.find_iter(&body).count();
    let rest = CJK.replace_all(&body, " ");
    cjk + WORD.find_iter(&rest).count()
}

/// A section of a document by its ATX headings: `level` 0 and `title` "" for words before the first.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub level: u8,
    pub title: String,
    /// Its own words, its heading's included (not its subsections').
    pub words: usize,
    /// Where it is in the text.
    pub range: Range<usize>,
}

re!(SECTION_FENCE, r"^ {0,3}(`{3,}|~{3,})");
re!(ATX, r"^ {0,3}(#{1,6})[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$");

/// The text split at its ATX headings (not those in code fences), each section's words counted
/// so they add up to `word_count_with(text, quotes)`. Words before the first heading are a section
/// only when there are some.
pub fn section_words(text: &str, quotes: bool) -> Vec<Section> {
    let start = front_matter_end(text);
    let mut cuts: Vec<(usize, u8, String)> = vec![(start, 0, String::new())];
    let mut fence = "";
    let mut at = start;
    while at < text.len() {
        let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
        let line = &text[at..end];
        let f = SECTION_FENCE
            .captures(line)
            .map(|c| c.get(1).unwrap().as_str());
        match f {
            Some(f)
                if fence.is_empty()
                    || (f.as_bytes()[0] == fence.as_bytes()[0] && f.len() >= fence.len()) =>
            {
                fence = if fence.is_empty() { f } else { "" };
            }
            _ if fence.is_empty() => {
                if let Some(h) = ATX.captures(line) {
                    let title = ID_ATTRS.replace_all(&h[2], "");
                    cuts.push((at, h[1].len() as u8, plain(&title).trim().to_string()));
                }
            }
            _ => {}
        }
        at = end + 1;
    }
    let ends: Vec<usize> = cuts
        .iter()
        .skip(1)
        .map(|c| c.0)
        .chain([text.len()])
        .collect();
    cuts.into_iter()
        .zip(ends)
        .map(|((from, level, title), to)| Section {
            level,
            title,
            words: word_count_with(&text[from..to], quotes),
            range: from..to,
        })
        .enumerate()
        .filter(|(i, s)| *i > 0 || s.words > 0)
        .map(|(_, s)| s)
        .collect()
}

re!(PLAIN_IMAGE, r"!\[([^\]]*)\]\([^)]*\)");
re!(PLAIN_LINK, r"\[([^\]]*)\]\([^)]*\)");
re!(PLAIN_NOTE, r"(^|[^\\])\[\^[^\]\s]+\]");
re!(PLAIN_MARKS, r"[*_`~]");
re!(PLAIN_HIGHLIGHT, r"==(\S(?:[^=]*\S)?)==");
re!(PLAIN_ESCAPE, r"\\(.)");

/// Markdown inline marks and footnote marks stripped, as captions and headings show in lists.
pub fn plain(s: &str) -> String {
    let s = PLAIN_IMAGE.replace_all(s, "$1");
    let s = PLAIN_LINK.replace_all(&s, "$1");
    let s = PLAIN_NOTE.replace_all(&s, "$1");
    let s = PLAIN_MARKS.replace_all(&s, "");
    let s = PLAIN_HIGHLIGHT.replace_all(&s, "$1");
    PLAIN_ESCAPE.replace_all(&s, "$1").into_owned()
}

pub(crate) fn front_matter_end(text: &str) -> usize {
    if !text.starts_with("---\n") && !text.starts_with("---\r\n") {
        return 0;
    }
    let mut start = text.find('\n').unwrap() + 1;
    loop {
        let nl = text[start..].find('\n').map(|i| start + i);
        let line = &text[start..nl.unwrap_or(text.len())];
        let t = line.trim();
        if t == "---" || t == "..." {
            return nl.map_or(text.len(), |n| n + 1);
        }
        match nl {
            Some(n) => start = n + 1,
            None => return 0,
        }
    }
}

/// The text after its front matter, without figures and footnote texts, footnote marks blanked.
pub fn stats_body(text: &str) -> String {
    let body = &text[front_matter_end(text)..];
    if !body.contains("![") && !body.contains("[^") {
        return body.to_string();
    }
    let normalized = body.replace("\r\n", "\n");
    let (raw, _) = parse_tree(&normalized);
    let mut p = P {
        src: &normalized,
        base: None,
        line_base: 0,
        newlines: Vec::new(),
        notes: HashMap::new(),
        reading: HashSet::new(),
        inner: HashSet::new(),
        labels: HashMap::new(),
        warnings: Vec::new(),
    };
    let mut skip: Vec<Range<usize>> = Vec::new();
    fn visit(p: &mut P, bs: &[RBlock], skip: &mut Vec<Range<usize>>) {
        for b in bs {
            match b {
                RBlock::Quote(_, ch) => visit(p, ch, skip),
                RBlock::List(_, _, _, items) => items.iter().for_each(|i| visit(p, i, skip)),
                RBlock::Para(r, xs)
                    if matches!(xs.first().map(|x| &x.k), Some(K::Image(..)))
                        && (p.figure(xs).is_some() || p.grid(xs).is_some()) =>
                {
                    skip.push(r.clone())
                }
                _ => {}
            }
        }
    }
    visit(&mut p, &raw, &mut skip);
    // Footnote texts: from each `[^label]:` to the next unindented line after a blank.
    let (mut at, mut in_note, mut blank) = (0, false, false);
    for line in normalized.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let t = line.trim_start();
        if line.len() - t.len() < 4 && t.starts_with("[^") && t.contains("]:") {
            (in_note, blank) = (true, false);
            skip.push(start..at);
        } else if in_note
            && (line.trim().is_empty()
                || !blank
                || line.starts_with("    ")
                || line.starts_with('\t'))
        {
            blank = line.trim().is_empty();
            skip.last_mut().unwrap().end = at;
        } else {
            in_note = false;
        }
    }
    skip.sort_by_key(|r| r.start);
    let mut out = String::new();
    let mut from = 0;
    for r in skip {
        if r.start < from {
            continue;
        }
        out.push_str(&normalized[from..r.start]);
        out.push('\n');
        from = r.end;
    }
    out.push_str(&normalized[from..]);
    NOTE_MARK.replace_all(&out, "$1 ").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A footnote in a figure's or a table's caption is a footnote there, as goldmark reads
    /// it; the figure stays a figure.
    #[test]
    fn footnotes_in_captions() {
        let src = "![A shell [@a].[^f]](p.png){#fig:s}\n\n| A |\n|---|\n| 1 |\n\n: Tab.[^g] {#tbl:t}\n\n```\n![x[^f]](p.png)\n```\n\n[^f]: Fig note.\n[^g]: Tab note.\n";
        let mut d = parse(src, None);
        let mut caps = Vec::new();
        let mut code = String::new();
        walk(
            &mut d.blocks,
            &mut |b| {
                if b.ty == FIGURE || b.ty == TABLE {
                    let notes: Vec<String> = b
                        .caption
                        .iter()
                        .filter(|x| x.ty == FOOTNOTE)
                        .map(|x| x.blocks.iter().map(|b| plain_text(&b.inlines)).collect())
                        .collect();
                    caps.push((
                        b.ty,
                        plain_text(&b.caption).contains("A shell") || b.ty == TABLE,
                        notes,
                    ));
                }
                if b.ty == CODE_BLOCK {
                    code = b.text.clone();
                }
            },
            &mut |_| {},
        );
        assert_eq!(
            caps,
            [
                (FIGURE, true, vec!["Fig note.".to_string()]),
                (TABLE, true, vec!["Tab note.".to_string()])
            ]
        );
        assert_eq!(code, "![x[^f]](p.png)", "code stays as written");
    }

    /// What the parse numbers, as internal/doc/numbering_test.go lists it.
    fn numbered(d: &mut Document) -> String {
        let mut out = String::new();
        walk(
            &mut d.blocks,
            &mut |x| {
                if x.number == 0 {
                    return;
                }
                let mut f = vec![x.ty.to_string(), x.number.to_string()];
                if !x.label.is_empty() {
                    f.push(x.label.clone());
                }
                if x.ty == FIGURE {
                    if !x.pictures.is_empty() {
                        f.push(format!(
                            "pictures={} columns={}",
                            x.pictures.len(),
                            x.columns
                                .iter()
                                .map(usize::to_string)
                                .collect::<Vec<_>>()
                                .join(",")
                        ));
                    }
                    if x.width > 0.0 {
                        f.push(format!("width={}", x.width));
                    }
                    if !x.position.is_empty() {
                        f.push(format!("align={}", x.position));
                    }
                    if x.wrap {
                        f.push("wrap".into());
                    }
                }
                out.push_str(&f.join(" "));
                out.push('\n');
            },
            &mut |_| {},
        );
        out
    }

    /// The editor numbers figures, tables and equations with its own reading
    /// of the Markdown; these samples (shared with the original) pin that
    /// both agree.
    #[test]
    fn numbering_samples() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/numbering");
        let mut failures = Vec::new();
        let mut n = 0;
        for e in std::fs::read_dir(&dir).unwrap() {
            let path = e.unwrap().path();
            if path.extension().is_none_or(|x| x != "md") {
                continue;
            }
            n += 1;
            let src = std::fs::read_to_string(&path).unwrap();
            let got = numbered(&mut parse(&src, Some(&dir)));
            let want = std::fs::read_to_string(path.with_extension("want")).unwrap();
            if got != want {
                failures.push(format!("{}:\ngot:\n{got}\nwant:\n{want}", path.display()));
            }
        }
        assert!(n > 0);
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn inline_forms() {
        let d = parse(
            "A ==mark== and $x^2$ see @fig:a [@smith, p. 4] www.example.com.",
            None,
        );
        let xs = &d.blocks[0].inlines;
        let tys: Vec<&str> = xs.iter().map(|x| x.ty).collect();
        assert_eq!(
            tys,
            [
                "text",
                "highlight",
                "text",
                "math",
                "text",
                "ref",
                "text",
                "cite",
                "text",
                "link",
                "text"
            ]
        );
        assert_eq!(xs[7].cites[0].locator, "p. 4");
        assert_eq!(xs[9].url, "http://www.example.com");
    }

    #[test]
    fn citations_resolve_against_the_bib() {
        let bib = b"@comment{x}\n@book{smith,\n title = {A {B} c},\n}\n@string(j = \"J\")\n@article ( jones, title = {T} )";
        assert_eq!(
            bib_keys(bib),
            HashSet::from(["smith".to_string(), "jones".to_string()])
        );

        // Known: the list goes at the end, in the default style; the unknown
        // citation is marked and warned about.
        let mut d = parse("See [@smith] and [@nobody].", None);
        assert!(use_bibliography(&mut d, Some(bib)));
        let cites: Vec<bool> = d.blocks[0]
            .inlines
            .iter()
            .flat_map(|x| x.cites.iter().map(|c| c.missing))
            .collect();
        assert_eq!(cites, [false, true]);
        let last = &d.blocks[d.blocks.len() - 2..];
        assert_eq!((last[0].ty, last[1].ty), (HEADING, BIBLIOGRAPHY));
        assert_eq!(last[1].text, "apa");
        assert_eq!(
            d.warnings,
            ["citation of a source not in the document's references: @nobody"]
        );

        // `[References]` takes the list, in the front matter's style.
        let mut d = parse(
            "---\ncitation-style: IEEE\n---\n\n[@smith]\n\n[References]\n\nEnd.",
            None,
        );
        assert!(use_bibliography(&mut d, Some(bib)));
        let lists: Vec<&str> = d
            .blocks
            .iter()
            .filter(|b| b.ty == BIBLIOGRAPHY)
            .map(|b| b.text.as_str())
            .collect();
        assert_eq!(lists, ["ieee"]);

        // No bib: nothing resolves and no list is added.
        let mut d = parse("See [@smith].", None);
        let blocks = d.blocks.len();
        assert!(!use_bibliography(&mut d, None));
        assert_eq!(d.blocks.len(), blocks);
    }

    #[test]
    fn words() {
        // "A self-driving car" and "It's 2 words": the figure and note don't count.
        assert_eq!(
            word_count(
                "---\ntitle: Not counted here\n---\n# A self-driving car\n\n![x](a.png){#fig:a}\n\nIt's 2 words.[^1]\n\n[^1]: Not these.\n"
            ),
            6
        );
        assert_eq!(word_count("日本語 ok"), 4);
    }

    #[test]
    fn words_detached_prose_not_captions_or_notes() {
        let md = "# Orchard
Apple[^source] trees.

![A single tree](tree.png) {width=50%}

![](a.png) ![](b.png)
Figure: Two trees
in spring {#fig:trees}

Figure: ordinary prose.

[^source]: A book.

    Another paragraph.

More apples.";
        assert_eq!(word_count(md), 8);
        let words: Vec<usize> = section_words(md, true).iter().map(|s| s.words).collect();
        assert_eq!(words, [8]);
    }

    #[test]
    fn words_directives_and_quotes() {
        let md = "\\pagebreak\n[TOC]{depth=2}\n[References]\n\n```\nnot these\n```\n\nOne two {#sec:x}\n\n> Quoted words here\n> [!note] More\n";
        assert_eq!(word_count_with(md, true), 7);
        assert_eq!(word_count_with(md, false), 2);
    }

    #[test]
    fn sections() {
        let md = "---\ntitle: T\n---\nIntro words.\n\n# The *first* {#sec:a}\n\nOne.\n\n```\n# not a heading\n```\n\n## Sub ##\n\nTwo three.\n\n> quoted\n";
        let s = section_words(md, true);
        let got: Vec<(u8, &str, usize)> = s
            .iter()
            .map(|s| (s.level, s.title.as_str(), s.words))
            .collect();
        assert_eq!(got, [(0, "", 2), (1, "The first", 3), (2, "Sub", 4)]);
        assert_eq!(s.iter().map(|s| s.words).sum::<usize>(), word_count(md));
        assert_eq!(
            &md[s[2].range.clone()],
            "## Sub ##\n\nTwo three.\n\n> quoted\n"
        );
        assert_eq!(section_words(md, false)[2].words, 3);
        // No words before the first heading: no section for them.
        assert_eq!(section_words("# A\n", true).len(), 1);
    }
}
