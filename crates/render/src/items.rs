//! Figures, tables, display equations, cross-references and footnotes as written in the
//! Markdown: found with their places in the source and numbered as the document numbers them,
//! and the Markdown the dialogs write for them (a port of the original's lib/markdown/items.ts
//! and attrs.ts, and the Markdown side of lib/actions).
//!
//! Text changes come back as the whole new text: [`diff`] makes it one replacement for the editor.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use regex::Regex;

use crate::doc;
use crate::tables::Table;

macro_rules! re {
    ($name:ident, $re:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).unwrap());
    };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Figure,
    Table,
    Equation,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Figure, Kind::Table, Kind::Equation];

    /// What a reference to it reads as: "Figure" 2.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Figure => "Figure",
            Kind::Table => "Table",
            Kind::Equation => "Equation",
        }
    }

    /// Its labels' prefix: `fig`:cat.
    pub fn prefix(self) -> &'static str {
        match self {
            Kind::Figure => "fig",
            Kind::Table => "tbl",
            Kind::Equation => "eq",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub src: String,
    /// A grid picture's own description; "" for a single picture.
    pub alt: String,
}

/// A figure, table or labelled equation (outside footnotes), numbered by kind in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: Kind,
    pub number: u32,
    /// "" when it has none.
    pub label: String,
    /// As written (Markdown); an equation's is its TeX on one line.
    pub caption: String,
    /// Figure: its paragraph. Table: header row through its caption (or last row). Equation:
    /// its first `$$` through its label. Inside a list or quote, from the block's text.
    pub range: Range<usize>,
    /// 1-based line of `range.start`.
    pub line: u32,
    /// Inside a list or quote: what begins each further line of it (`> `, spaces); else "".
    pub prefix: String,
    pub pictures: Vec<Picture>,
    /// Grid: pictures to a row, or to each row in turn (see `blocks::grid_rows`); empty =
    /// the default.
    pub columns: Vec<usize>,
    /// Percent of the text width; 0 = natural (a grid: the full width).
    pub width: f64,
    /// "", "left" or "right".
    pub position: String,
    pub wrap: bool,
    /// "" for none.
    pub border: String,
    /// Table: header row through its last row.
    pub table: Range<usize>,
    /// Table: its caption paragraph, when it has one.
    pub caption_range: Option<Range<usize>>,
}

/// A closed display equation at the top level, labelled or not.
#[derive(Clone, Debug, PartialEq)]
pub struct Equation {
    /// Its opening `$$` through its closing one (and label).
    pub range: Range<usize>,
    pub tex: String,
    /// An `eq:` label, or "".
    pub label: String,
}

/// A cross-reference in the text: `@label`.
#[derive(Clone, Debug, PartialEq)]
pub struct RefAt {
    pub range: Range<usize>,
    pub label: String,
}

/// A footnote mark in the text: `[^label]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub label: String,
    pub range: Range<usize>,
    /// In a note's own text.
    pub in_note: bool,
    /// Marks with a note, outside notes, count 1, 2, 3… in order, as printed; 0 for the rest.
    pub number: u32,
}

/// A footnote's note at the top level: `[^label]: text`, with the indented lines after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub label: String,
    /// Its `[` through the end of its last line with text.
    pub range: Range<usize>,
    /// After `[^label]: `.
    pub text_from: usize,
    /// As written.
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub items: Vec<Item>,
    pub equations: Vec<Equation>,
    pub refs: Vec<RefAt>,
    pub marks: Vec<Mark>,
    pub notes: Vec<Note>,
}

impl Scan {
    /// What a reference to `label` reads as: "Figure 2", or "" when nothing has it.
    pub fn ref_text(&self, label: &str) -> String {
        self.items
            .iter()
            .find(|x| !label.is_empty() && x.label == label)
            .map(|x| format!("{} {}", x.kind.name(), x.number))
            .unwrap_or_default()
    }
}

// --- Patterns -------------------------------------------------------------------

/// An image as goldmark reads it: alt (group 1), then a `<…>` (2) or bare (3) destination,
/// maybe a title.
const IMAGE: &str = r#"!\[((?:\\.|[^\[\]\\]|\[(?:\\.|[^\[\]\\])*\])*)\]\(\s*(?:<((?:\\.|[^<>\n\\])*)>|((?:\\.|[^\s()\\]|\((?:\\.|[^\s()\\])*\))*))(?:\s+(?:"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\((?:\\.|[^()\\])*\)))?\s*\)"#;
static FIGURE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^{IMAGE}(?:\s|\\\n)*(\{{[^{{}}]*\}})?\s*$")).unwrap());
static IMAGE_AT: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^{IMAGE}")).unwrap());
re!(GAP, r"^(?:\s|\\\n)*");
re!(TRAILING_ATTRS, r"\s*(\{[^{}]*\})\s*$");
re!(TABLE_CAPTION, r"(?i)^(?:table:|:\s)");
re!(FIGURE_CAPTION, r"(?i)^figure:");
re!(EQUATION, r"(?s)^\$\$(.*)\$\$[ \t]*(\{[^{}]*\})?\s*$");
re!(REF, r"@((?:fig|tbl|eq):[A-Za-z0-9_\-]*[A-Za-z0-9_])");
re!(MARK, r"\[\^([^\]\s]+)\]");
re!(SRC_ESCAPE, r"\\([!-/:-@\[-`{-~])");
re!(CHAR_REF, r"&#(?:[xX]([0-9a-fA-F]{1,6})|([0-9]{1,7}));");
re!(ALT_ESCAPE, r"\\([\]\[\\])");
re!(NEWLINE_SPACE, r"\s*\n\s*");
// Kept in a caption as written: code, math, footnote marks, citations; group 1 is escaped.
re!(
    CAPTION_KEEP,
    r"`[^`]*`|\$\$[^$]*\$\$|\$[^$\s][^$]*\$|\[\^[^\[\]\s\\]+\]|\[-?@[^\[\]\\]*\]|\B@[\w.:\-]+ ?\[[^\[\]@\\]*\]|([\]\[\\])"
);

// --- Scanning --------------------------------------------------------------------

/// The document's items, display equations, cross-references and footnotes.
pub fn scan(text: &str) -> Scan {
    let fm = doc::front_matter_end(text);
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_MATH;
    // Paragraphs, tables and display equations outside notes, as goldmark reads them (the
    // printed document's numbering): (is table, range, nested).
    let mut blocks: Vec<(bool, Range<usize>, bool)> = Vec::new();
    let tree = blocks::read(text, fm, text[..fm].matches('\n').count());
    tree_blocks(text, &tree, &tree.root().children, false, &mut blocks);
    let mut literal: Vec<Range<usize>> = Vec::new();
    // (label, range, top level)
    let mut defs: Vec<(String, Range<usize>, bool)> = Vec::new();
    let (mut containers, mut in_note) = (0usize, 0usize);
    for (e, r) in Parser::new_ext(&text[fm..], opts).into_offset_iter() {
        let r = r.start + fm..r.end + fm;
        match e {
            Event::Start(Tag::List(_) | Tag::BlockQuote(_)) => containers += 1,
            Event::End(TagEnd::List(_) | TagEnd::BlockQuote(_)) => containers -= 1,
            Event::Start(Tag::FootnoteDefinition(l)) => {
                defs.push((l.to_string(), r, in_note == 0 && containers == 0));
                in_note += 1;
            }
            Event::End(TagEnd::FootnoteDefinition) => in_note -= 1,
            Event::Code(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock | Tag::MetadataBlock(_)) => {
                literal.push(r)
            }
            _ => {}
        }
    }
    let in_literal = |at: usize| literal.iter().any(|r| r.contains(&at));

    let mut items = Vec::new();
    let mut equations = Vec::new();
    let mut i = 0;
    while i < blocks.len() {
        let (is_table, ref r, nested) = blocks[i];
        let (from, prefix) = block_start(text, r.start, nested);
        let to = trim_end(text, from, r.end);
        let src = unprefixed(&text[from..to], &prefix);
        let mut item = Item {
            kind: Kind::Figure,
            number: 0,
            label: String::new(),
            caption: String::new(),
            range: from..to,
            line: line_of(text, from),
            prefix: prefix.clone(),
            pictures: Vec::new(),
            columns: Vec::new(),
            width: 0.,
            position: String::new(),
            wrap: false,
            border: String::new(),
            table: 0..0,
            caption_range: None,
        };
        if is_table {
            item.kind = Kind::Table;
            item.table = from..to;
            if let Some(&(false, ref c, _)) = blocks.get(i + 1) {
                let (cfrom, _) = block_start(text, c.start, nested);
                let cto = trim_end(text, cfrom, c.end);
                let between = &text[to..cfrom];
                let raw = unprefixed(&text[cfrom..cto], &prefix);
                if between.chars().all(|ch| ch.is_whitespace() || ch == '>')
                    && TABLE_CAPTION.is_match(raw.trim())
                {
                    let mut caption = TABLE_CAPTION.replace(raw.trim(), "").into_owned();
                    let mut attrs = None;
                    if let Some(m) = TRAILING_ATTRS.captures(&caption) {
                        attrs = Some(m[1].to_string());
                        caption.truncate(m.get(0).unwrap().start());
                    }
                    item.caption = caption.trim().to_string();
                    item.label = parse_attrs(attrs.as_deref()).id;
                    item.caption_range = Some(cfrom..cto);
                    item.range.end = cto;
                    i += 1;
                }
            }
            items.push(item);
        } else if let Some(m) = EQUATION.captures(&src) {
            let tex = m[1].trim().to_string();
            let id = parse_attrs(m.get(2).map(|g| g.as_str())).id;
            let label = if id.starts_with("eq:") {
                id
            } else {
                String::new()
            };
            if !nested {
                equations.push(Equation {
                    range: from..to,
                    tex: tex.clone(),
                    label: label.clone(),
                });
            }
            if !label.is_empty() && tex_reads(&tex) {
                item.kind = Kind::Equation;
                item.label = label;
                item.caption = tex.split_whitespace().collect::<Vec<_>>().join(" ");
                items.push(item);
            }
        } else if let Some(f) = figure_of(&src) {
            item.caption = f.caption;
            item.label = f.label;
            item.pictures = f.pictures;
            item.columns = f.columns;
            item.width = f.width;
            item.position = f.position;
            item.wrap = f.wrap;
            item.border = f.border;
            items.push(item);
        }
        i += 1;
    }
    let mut count = [0u32; 3];
    for x in &mut items {
        let k = Kind::ALL.iter().position(|k| *k == x.kind).unwrap();
        count[k] += 1;
        x.number = count[k];
    }

    let body = &text[fm..];
    let refs = REF
        .captures_iter(body)
        .filter_map(|m| {
            let g = m.get(0).unwrap();
            let at = g.start() + fm;
            let prev = text[..at].chars().next_back();
            (!in_literal(at) && !prev.is_some_and(|c| c.is_alphanumeric() || c == '_')).then(|| {
                RefAt {
                    range: at..g.end() + fm,
                    label: m[1].to_string(),
                }
            })
        })
        .collect();

    let mut marks: Vec<Mark> = Vec::new();
    for m in MARK.captures_iter(body) {
        let g = m.get(0).unwrap();
        let at = g.start() + fm;
        let escapes = text[..at].bytes().rev().take_while(|&b| b == b'\\').count();
        if escapes % 2 == 1 || in_literal(at) || defs.iter().any(|d| d.1.start == at) {
            continue;
        }
        marks.push(Mark {
            label: m[1].to_string(),
            range: at..g.end() + fm,
            in_note: defs.iter().any(|d| d.1.contains(&at)),
            number: 0,
        });
    }
    let noted: HashSet<&str> = defs.iter().map(|d| d.0.as_str()).collect();
    let mut n = 0;
    for m in &mut marks {
        if !m.in_note && noted.contains(m.label.as_str()) {
            n += 1;
            m.number = n;
        }
    }
    let notes = defs
        .iter()
        .filter(|d| d.2)
        .map(|(label, r, _)| {
            let to = trim_end(text, r.start, r.end);
            let head = (r.start + label.len() + 4).min(to); // after `[^label]:`
            let text_from = to - text[head..to].trim_start_matches([' ', '\t']).len();
            Note {
                label: label.clone(),
                range: r.start..to,
                text_from,
                text: text.get(text_from..to).unwrap_or("").to_string(),
            }
        })
        .collect();
    Scan {
        items,
        equations,
        refs,
        marks,
        notes,
    }
}

/// The paragraphs, tables and display equations of `children`, outside notes, in order.
fn tree_blocks(
    text: &str,
    tree: &blocks::Tree,
    children: &[usize],
    nested: bool,
    out: &mut Vec<(bool, Range<usize>, bool)>,
) {
    use blocks::{BoxKind, Node, Piece};
    for p in tree.pieces(text, children) {
        match p {
            Piece::Text(l) => out.push((false, l[0].from..l[l.len() - 1].to, nested)),
            Piece::Table(l) => out.push((true, l[0].from..l[l.len() - 1].to, nested)),
            Piece::Node(id) => match &tree.nodes[id] {
                Node::Equation(eq) => out.push((false, eq.from..eq.to, nested)),
                Node::Box(c) if c.kind != BoxKind::Note => {
                    tree_blocks(text, tree, &c.children, true, out)
                }
                _ => {}
            },
        }
    }
}

/// Where a block at `at` starts, and (nested) the prefix of its further lines: its line's
/// markers, list markers as spaces.
fn block_start(text: &str, at: usize, nested: bool) -> (usize, String) {
    let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
    if !nested {
        return (line, String::new());
    }
    let prefix = text[line..at]
        .chars()
        .map(|c| {
            if c == '>' || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect();
    (at, prefix)
}

/// `end`, before the white space ending `text[from..end]`.
fn trim_end(text: &str, from: usize, end: usize) -> usize {
    from + text[from..end].trim_end().len()
}

/// A block's text without the prefix of its further lines.
fn unprefixed(s: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        return s.to_string();
    }
    let p = prefix.trim_end();
    s.split('\n')
        .enumerate()
        .map(|(i, l)| {
            if i == 0 {
                l
            } else {
                l.strip_prefix(prefix)
                    .or_else(|| l.strip_prefix(p))
                    .unwrap_or(l.trim_start())
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 1-based line of `at`.
pub fn line_of(text: &str, at: usize) -> u32 {
    text[..at].matches('\n').count() as u32 + 1
}

/// Mirrors the document's check of an equation's TeX: one with a `}` that closes nothing isn't
/// drawn, so it isn't numbered.
fn tex_reads(tex: &str) -> bool {
    let mut depth = 0i32;
    let mut it = tex.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => {
                it.next();
            }
            '{' => depth += 1,
            '}' => {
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

// --- Attributes and figures -----------------------------------------------------------

/// An attribute block, `{#id key=value}`, as the document reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attrs {
    pub id: String,
    pub width: f64,
    pub position: String,
    /// Only with a position.
    pub wrap: bool,
    pub columns: Vec<usize>,
    pub border: String,
}

/// Reads an attribute block with its braces; a value that isn't a number (`width=50px`) counts
/// for nothing.
pub fn parse_attrs(block: Option<&str>) -> Attrs {
    let mut out = Attrs::default();
    let Some(b) = block else { return out };
    let inner = b
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(b);
    let (id, kv) = doc::parse_attrs(inner);
    out.id = id;
    let get = |k: &str| kv.get(k).map(|v| v.trim()).unwrap_or("");
    if let Ok(w) = get("width").trim_end_matches('%').trim().parse::<f64>()
        && w.is_finite()
        && w > 0.
    {
        out.width = w.min(100.);
    }
    let a = get("align").to_lowercase();
    if a == "left" || a == "right" {
        out.position = a;
        out.wrap = get("wrap").eq_ignore_ascii_case("true");
    }
    let b = get("border").to_lowercase();
    if b != "none" {
        out.border = b;
    }
    out.columns = blocks::grid_columns(get("columns"));
    out
}

/// A figure as `figure_markdown` writes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FigureSpec {
    /// One, or two or more for a grid.
    pub pictures: Vec<Picture>,
    pub caption: String,
    pub label: String,
    /// Percent; 0 = natural (a grid: the full width).
    pub width: f64,
    /// "", "left" or "right".
    pub position: String,
    /// Only with a position.
    pub wrap: bool,
    /// Grid: pictures to a row, or to each row in turn; empty = the default.
    pub columns: Vec<usize>,
    /// "" for none.
    pub border: String,
}

impl From<&Item> for FigureSpec {
    fn from(x: &Item) -> Self {
        FigureSpec {
            pictures: x.pictures.clone(),
            caption: x.caption.clone(),
            label: x.label.clone(),
            width: x.width,
            position: x.position.clone(),
            wrap: x.wrap,
            columns: x.columns.clone(),
            border: x.border.clone(),
        }
    }
}

/// A paragraph holding only an image and maybe an attribute block, or a grid: two or more
/// images apart only by white space, then a `Figure:` caption.
fn figure_of(text: &str) -> Option<FigureSpec> {
    // Code spans and math bind tighter than an alt text's brackets: matched with theirs
    // hidden, read from the text.
    let hidden = blocks::masked(text);
    if let Some(m) = FIGURE.captures(&hidden) {
        let g = |i: usize| m.get(i).map(|x| &text[x.range()]);
        let a = parse_attrs(g(4));
        return Some(FigureSpec {
            pictures: vec![Picture {
                src: image_src(g(2).or(g(3)).unwrap_or("")),
                alt: String::new(),
            }],
            caption: unescape_alt(g(1).unwrap_or("")),
            label: a.id,
            width: a.width,
            position: a.position,
            wrap: a.wrap,
            columns: Vec::new(),
            border: a.border,
        });
    }
    let mut pictures = Vec::new();
    let mut pos = 0;
    while let Some(m) = IMAGE_AT.captures(&hidden[pos..]) {
        let g = |i: usize| m.get(i).map(|x| &text[pos + x.start()..pos + x.end()]);
        pictures.push(Picture {
            src: image_src(g(2).or(g(3)).unwrap_or("")),
            alt: unescape_alt(g(1).unwrap_or("")),
        });
        pos += m.get(0).unwrap().end();
        pos += GAP.find(&text[pos..]).map_or(0, |g| g.end());
    }
    let rest = &text[pos..];
    if pictures.len() < 2 || !FIGURE_CAPTION.is_match(rest) {
        return None;
    }
    let mut caption = FIGURE_CAPTION.replace(rest, "").into_owned();
    let mut attrs = None;
    if let Some(m) = TRAILING_ATTRS.captures(&caption) {
        attrs = Some(m[1].to_string());
        caption.truncate(m.get(0).unwrap().start());
    }
    let a = parse_attrs(attrs.as_deref());
    Some(FigureSpec {
        pictures,
        caption: caption.trim().to_string(),
        label: a.id,
        width: a.width,
        position: a.position,
        wrap: a.wrap,
        columns: a.columns,
        border: a.border,
    })
}

/// An image's destination as goldmark reads it: escapes undone, then character references.
fn image_src(raw: &str) -> String {
    let s = SRC_ESCAPE.replace_all(raw, "$1");
    let s = CHAR_REF.replace_all(&s, |c: &regex::Captures| {
        let code = match (c.get(1), c.get(2)) {
            (Some(h), _) => u32::from_str_radix(h.as_str(), 16).ok(),
            (_, Some(d)) => d.as_str().parse().ok(),
            _ => None,
        };
        code.and_then(char::from_u32)
            .filter(|&ch| ch != '\0')
            .unwrap_or('\u{fffd}')
            .to_string()
    });
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&nbsp;", "\u{a0}")
        .replace("&amp;", "&")
}

fn unescape_alt(s: &str) -> String {
    ALT_ESCAPE.replace_all(s, "$1").into_owned()
}

/// Escapes brackets and backslashes, leaving code, math, footnote marks and citations as
/// written.
fn escape_caption(s: &str) -> String {
    let s = NEWLINE_SPACE.replace_all(s, " ");
    CAPTION_KEEP
        .replace_all(&s, |c: &regex::Captures| match c.get(1) {
            Some(g) => format!("\\{}", g.as_str()),
            None => c[0].to_string(),
        })
        .into_owned()
}

/// `src` as an image's destination, between `<…>` when it holds spaces or parentheses.
fn destination(src: &str) -> String {
    if src.contains(|c: char| c.is_whitespace() || "()<>".contains(c)) {
        format!("<{}>", src.replace('<', "\\<").replace('>', "\\>"))
    } else {
        src.to_string()
    }
}

/// One picture as `![caption](src){attrs}`; a grid as its pictures one to a line, then
/// `Figure: caption {attrs}`.
pub fn figure_markdown(f: &FigureSpec) -> String {
    let grid = f.pictures.len() > 1;
    let mut attrs = Vec::new();
    if !f.label.is_empty() {
        attrs.push(format!("#{}", f.label));
    }
    if grid {
        let n = f.pictures.len();
        let cols = match f.columns.as_slice() {
            [] => vec![n.min(3).to_string()],
            c => c.iter().map(|c| (*c).clamp(1, n).to_string()).collect(),
        };
        attrs.push(format!("columns={}", cols.join(",")));
    }
    if f.width > 0. {
        attrs.push(format!("width={}%", f.width.round()));
    }
    if !f.position.is_empty() {
        attrs.push(format!("align={}", f.position));
        if f.wrap {
            attrs.push("wrap=true".into());
        }
    }
    if !f.border.is_empty()
        && f.border
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        attrs.push(format!("border={}", f.border));
    }
    let block = if attrs.is_empty() {
        String::new()
    } else {
        format!("{{{}}}", attrs.join(" "))
    };
    if !grid {
        let src = f.pictures.first().map_or("", |p| p.src.as_str());
        return format!(
            "![{}]({}){block}",
            escape_caption(&f.caption),
            destination(src)
        );
    }
    let caption = NEWLINE_SPACE.replace_all(&f.caption, " ");
    let last = ["Figure:", caption.trim(), &block]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    f.pictures
        .iter()
        .map(|p| format!("![{}]({})", escape_caption(&p.alt), destination(&p.src)))
        .chain([last])
        .collect::<Vec<_>>()
        .join("\n")
}

/// Where `caret`, a byte offset into `f.caption`, falls in `figure_markdown(f)`.
pub fn figure_caret(f: &FigureSpec, caret: usize) -> usize {
    let before = f.caption.get(..caret).unwrap_or(&f.caption);
    if f.pictures.len() <= 1 {
        return 2 + escape_caption(before).len();
    }
    let md = figure_markdown(f);
    md.rfind("\nFigure:")
        .map_or(md.len(), |i| i + "\nFigure: ".len() + before.len())
}

/// A table's caption line. One ending in braces and no label gets an empty attribute block, so
/// its braces aren't read as one.
pub fn caption_markdown(caption: &str, label: &str) -> String {
    let text = NEWLINE_SPACE.replace_all(caption, " ");
    let text = text.trim();
    let attrs = if !label.is_empty() {
        format!("{{#{label}}}")
    } else if TRAILING_ATTRS.is_match(text) {
        "{}".into()
    } else {
        String::new()
    };
    ["Table:", text, &attrs]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A display equation on lines of its own, its label after the closing `$$`.
pub fn equation_markdown(tex: &str, label: &str) -> String {
    let attrs = if label.is_empty() {
        String::new()
    } else {
        format!(" {{#{label}}}")
    };
    format!("$$\n{}\n$${attrs}", tex.trim())
}

/// The Markdown of a table with its caption line; a table with neither caption nor label gets
/// none. Also where its caption starts in it.
pub fn table_markdown(t: &Table, caption: &str, label: &str) -> (String, usize) {
    let grid = t.markdown();
    let at = grid.len() + "\n\nTable: ".len();
    if caption.trim().is_empty() && label.is_empty() {
        return (grid, at);
    }
    (
        format!("{grid}\n\n{}", caption_markdown(caption, label)),
        at,
    )
}

// --- Labels and references -------------------------------------------------------------------

/// Letters with accents, and their letters without.
const ACCENTED: &str = "ÀÁÂÃÄÅàáâãäåÇçÈÉÊËèéêëÌÍÎÏìíîïÑñÒÓÔÕÖØòóôõöøÙÚÛÜùúûüÝýÿ";
const PLAIN: &str = "AAAAAAaaaaaaCcEEEEeeeeIIIIiiiiNnOOOOOOooooooUUUUuuuuYyy";

// shortcut: only Latin-1 accents are dropped (the original normalizes all Unicode); upgrade with
// unicode-normalization if names in other scripts matter.
fn unaccent(c: char) -> char {
    ACCENTED
        .chars()
        .position(|a| a == c)
        .and_then(|i| PLAIN.chars().nth(i))
        .unwrap_or(c)
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s
        .to_lowercase()
        .chars()
        .filter(|c| !"*_`~[]()".contains(*c))
    {
        let c = unaccent(c);
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let parts: Vec<&str> = out.split('-').filter(|p| !p.is_empty()).take(4).collect();
    if parts.is_empty() {
        "item".into()
    } else {
        parts.join("-")
    }
}

/// `<prefix>:<slug of text>`, numbered if another item has it.
pub fn unique_label(prefix: &str, text: &str, items: &[Item], except: &str) -> String {
    let taken: HashSet<&str> = items
        .iter()
        .map(|x| x.label.as_str())
        .filter(|l| !l.is_empty() && *l != except)
        .collect();
    let fallback = match prefix {
        "fig" => "figure",
        "tbl" => "table",
        _ => "equation",
    };
    let base = format!(
        "{prefix}:{}",
        slug(if text.trim().is_empty() {
            fallback
        } else {
            text
        })
    );
    let mut label = base.clone();
    let mut n = 2;
    while taken.contains(label.as_str()) {
        label = format!("{base}-{n}");
        n += 1;
    }
    label
}

/// A name typed in a dialog as a cross-reference can use it, after its kind's prefix ("cat"
/// names a figure `fig:cat`): accents dropped, anything else a reference can't hold as a dash.
/// "" when nothing is left.
pub fn ref_label(prefix: &str, typed: &str) -> String {
    let t = typed.trim();
    let t = t
        .strip_prefix(prefix)
        .and_then(|r| r.strip_prefix(':'))
        .unwrap_or(t);
    let mut l = String::new();
    for c in t.chars().map(unaccent) {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            if !(c == '-' && l.ends_with('-')) {
                l.push(c);
            }
        } else if !l.ends_with('-') {
            l.push('-');
        }
    }
    let l = l.trim_matches('-');
    if l.is_empty() {
        String::new()
    } else {
        format!("{prefix}:{l}")
    }
}

/// Points every reference to label `from` in `text` at `to`: the replacements.
pub fn relabel_changes(text: &str, from: &str, to: &str) -> Vec<(Range<usize>, String)> {
    if from.is_empty() || from == to {
        return Vec::new();
    }
    let needle = format!("@{from}");
    let word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(&needle)
        .filter(|&(i, _)| !text[..i].chars().next_back().is_some_and(word))
        .filter(|&(i, _)| {
            // Not a longer label: `@fig:a-b` isn't `@fig:a`.
            let rest: String = text[i + needle.len()..]
                .chars()
                .take_while(|&c| word(c) || c == ':' || c == '-')
                .collect();
            !rest.chars().any(word)
        })
        .map(|(i, _)| (i + 1..i + needle.len(), to.to_string()))
        .collect()
}

/// `after` (an edit of `before`) with references following the labels the edit renamed: items
/// pair up by kind and order; a label still in use after, or one already in use before, is
/// left alone, so moving items or reusing a label doesn't steal references.
pub fn follow_labels(before: &str, after: &str) -> String {
    let (a, b) = (scan(before).items, scan(after).items);
    let had: HashSet<&str> = a.iter().map(|x| x.label.as_str()).collect();
    let has: HashSet<&str> = b.iter().map(|x| x.label.as_str()).collect();
    let mut edits = Vec::new();
    for kind in Kind::ALL {
        let xa: Vec<&Item> = a.iter().filter(|x| x.kind == kind).collect();
        let xb: Vec<&Item> = b.iter().filter(|x| x.kind == kind).collect();
        if xa.len() != xb.len() {
            continue;
        }
        for (x, y) in xa.iter().zip(&xb) {
            let (from, to) = (x.label.as_str(), y.label.as_str());
            if !from.is_empty()
                && !to.is_empty()
                && from != to
                && !has.contains(from)
                && !had.contains(to)
            {
                edits.extend(relabel_changes(after, from, to));
            }
        }
    }
    apply_edits(after, edits)
}

/// `text` with `edits` (disjoint ranges) made.
pub fn apply_edits(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|e| e.0.start);
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (r, s) in edits {
        out.push_str(&text[at..r.start]);
        out.push_str(&s);
        at = r.end;
    }
    out.push_str(&text[at..]);
    out
}

/// The one replacement making `old` into `new`: the range of `old` and its new text.
pub fn diff(old: &str, new: &str) -> (Range<usize>, String) {
    let pre = old
        .char_indices()
        .zip(new.chars())
        .find(|((_, a), b)| a != b)
        .map_or(old.len().min(new.len()), |((i, _), _)| i);
    let max = old.len().min(new.len()) - pre;
    let mut suf = 0;
    for (a, b) in old[pre..].chars().rev().zip(new[pre..].chars().rev()) {
        if a != b || suf + a.len_utf8() > max {
            break;
        }
        suf += a.len_utf8();
    }
    (pre..old.len() - suf, new[pre..new.len() - suf].to_string())
}

/// `md` written inside a list or quote: its further lines carry `prefix`.
fn prefixed(md: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        md.to_string()
    } else {
        md.replace('\n', &format!("\n{prefix}"))
    }
}

// --- Writing items ------------------------------------------------------------------------

/// `text` with the figure `item` written as `f` (given a label from its caption when the name
/// is empty), and other figures showing a picture in `renamed` (new src by old) following it;
/// references follow a changed label.
pub fn set_figure(text: &str, item: &Item, f: &FigureSpec, renamed: &[(String, String)]) -> String {
    let items = scan(text).items;
    let mut spec = f.clone();
    spec.label = ref_label("fig", &f.label);
    if spec.label.is_empty() {
        spec.label = unique_label("fig", &f.caption, &items, &item.label);
    }
    let new_src = |s: &str| {
        renamed
            .iter()
            .find(|(old, _)| old == s)
            .map_or(s.to_string(), |(_, new)| new.clone())
    };
    let mut edits = vec![(
        item.range.clone(),
        prefixed(&figure_markdown(&spec), &item.prefix),
    )];
    for it in &items {
        if it.kind != Kind::Figure
            || it.range.start == item.range.start
            || !it
                .pictures
                .iter()
                .any(|p| renamed.iter().any(|r| r.0 == p.src))
        {
            continue;
        }
        let mut s = FigureSpec::from(it);
        for p in &mut s.pictures {
            p.src = new_src(&p.src);
        }
        edits.push((it.range.clone(), prefixed(&figure_markdown(&s), &it.prefix)));
    }
    follow_labels(text, &apply_edits(text, edits))
}

/// The label a table gets: the name typed, else one from its caption when it has one.
pub fn table_label(typed: &str, caption: &str, items: &[Item], except: &str) -> String {
    let l = ref_label("tbl", typed);
    if l.is_empty() && !caption.trim().is_empty() {
        return unique_label("tbl", caption, items, except);
    }
    l
}

/// `text` with the table `item` (and its caption) written anew; references follow a changed
/// label.
pub fn set_table(text: &str, item: &Item, t: &Table, caption: &str, label: &str) -> String {
    let items = scan(text).items;
    let id = table_label(label, caption, &items, &item.label);
    let (md, _) = table_markdown(t, caption, &id);
    let new = apply_edits(
        text,
        vec![(
            item.table.start..item.range.end,
            prefixed(&md, &item.prefix),
        )],
    );
    follow_labels(text, &new)
}

/// `text` with the display equation at `range` written anew; references follow a changed
/// label.
pub fn set_equation(text: &str, range: Range<usize>, tex: &str, label: &str) -> String {
    let md = equation_markdown(tex, &ref_label("eq", label));
    follow_labels(text, &apply_edits(text, vec![(range, md)]))
}

/// `text` without the block at `range`, and the blank lines after it.
pub fn delete_block(text: &str, range: Range<usize>) -> String {
    let end =
        range.end + text[range.end..].len() - text[range.end..].trim_start_matches('\n').len();
    apply_edits(text, vec![(range.start..end, String::new())])
}

/// `text` with a reference to `item` put in place of `at` (a reference being changed, or the
/// selection), first giving the item a label if it has none; and the offset after the
/// reference.
pub fn insert_cross_ref(
    text: &str,
    item: &Item,
    at: Range<usize>,
    changing: bool,
) -> (String, usize) {
    let items = scan(text).items;
    let mut edits = Vec::new();
    let mut label = item.label.clone();
    if label.is_empty() {
        label = unique_label(item.kind.prefix(), &item.caption, &items, "");
        match item.kind {
            Kind::Figure => {
                let mut f = FigureSpec::from(item);
                f.label = label.clone();
                edits.push((
                    item.range.clone(),
                    prefixed(&figure_markdown(&f), &item.prefix),
                ));
            }
            Kind::Equation => {
                edits.push((item.range.end..item.range.end, format!(" {{#{label}}}")))
            }
            Kind::Table => match &item.caption_range {
                Some(r) => edits.push((r.clone(), caption_markdown(&item.caption, &label))),
                None => edits.push((
                    item.table.end..item.table.end,
                    format!(
                        "\n{}\n{}{}",
                        item.prefix.trim_end(),
                        item.prefix,
                        caption_markdown("", &label)
                    ),
                )),
            },
        }
    }
    let before = if changing {
        None
    } else {
        text[..at.start].chars().next_back()
    };
    let space = before.is_some_and(|c| !c.is_whitespace() && c != '(' && c != '[');
    let insert = format!("{}@{label}", if space { " " } else { "" });
    let shift: isize = edits
        .iter()
        .filter(|(r, _)| r.end <= at.start)
        .map(|(r, s)| s.len() as isize - r.len() as isize)
        .sum();
    let cursor = (at.start as isize + shift) as usize + insert.len();
    edits.push((at, insert));
    (apply_edits(text, edits), cursor)
}

/// The sentences referring to `label`: (the reference, the excerpt around it).
pub fn mentions(text: &str, s: &Scan, label: &str) -> Vec<(Range<usize>, crate::notes::Excerpt)> {
    if label.is_empty() {
        return Vec::new();
    }
    s.refs
        .iter()
        .filter(|r| r.label == label)
        .map(|r| {
            (
                r.range.clone(),
                crate::notes::sentence_around(text, r.range.clone()),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dialogs number as print does: each sample's `.want` is what `doc::parse` numbers.
    #[test]
    fn numbering_samples() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/numbering");
        for name in [
            "basics",
            "captions",
            "code",
            "images",
            "lists-and-quotes",
            "white-space",
        ] {
            let md = std::fs::read_to_string(dir.join(format!("{name}.md"))).unwrap();
            let want = std::fs::read_to_string(dir.join(format!("{name}.want"))).unwrap();
            let mut got = String::new();
            for x in scan(&md).items {
                let mut f = vec![x.kind.name().to_lowercase(), x.number.to_string()];
                if !x.label.is_empty() {
                    f.push(x.label.clone());
                }
                if x.kind == Kind::Figure {
                    if x.pictures.len() > 1 {
                        f.push(format!(
                            "pictures={} columns={}",
                            x.pictures.len(),
                            blocks::grid_rows(&x.columns, x.pictures.len())
                                .iter()
                                .map(usize::to_string)
                                .collect::<Vec<_>>()
                                .join(",")
                        ));
                    }
                    if x.width > 0. {
                        f.push(format!("width={}", x.width));
                    }
                    if !x.position.is_empty() {
                        f.push(format!("align={}", x.position));
                    }
                    if x.wrap {
                        f.push("wrap".into());
                    }
                }
                got += &(f.join(" ") + "\n");
            }
            assert_eq!(got, want, "{name}");
        }
    }

    #[test]
    fn finds_and_numbers_items() {
        let md = "---\ntitle: x\n---\n\n![A cat](images/cat.png){#fig:cat width=50% align=left wrap=true border=line}\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\nTable: Numbers {#tbl:n}\n\n$$\nE = mc^2\n$$ {#eq:e}\n\n$$\nx\n$$\n\n![a](x.png)\n![b](<my y.png>)\nFigure: Two {#fig:two columns=2}\n\nSee @fig:cat, @tbl:n and @eq:e; not `@fig:cat` or a@fig:cat.\n";
        let s = scan(md);
        let k: Vec<(Kind, u32, &str)> = s
            .items
            .iter()
            .map(|x| (x.kind, x.number, x.label.as_str()))
            .collect();
        assert_eq!(
            k,
            [
                (Kind::Figure, 1, "fig:cat"),
                (Kind::Table, 1, "tbl:n"),
                (Kind::Equation, 1, "eq:e"),
                (Kind::Figure, 2, "fig:two"),
            ]
        );
        let cat = &s.items[0];
        assert_eq!(cat.caption, "A cat");
        assert_eq!(
            (cat.width, cat.position.as_str(), cat.wrap),
            (50., "left", true)
        );
        assert_eq!(cat.border, "line");
        assert_eq!(
            &md[cat.range.clone()],
            "![A cat](images/cat.png){#fig:cat width=50% align=left wrap=true border=line}"
        );
        let t = &s.items[1];
        assert_eq!(t.caption, "Numbers");
        assert!(md[t.range.clone()].ends_with("{#tbl:n}"));
        assert!(md[t.table.clone()].ends_with("| 1 | 2 |"));
        let grid = &s.items[3];
        assert_eq!(grid.pictures[1].src, "my y.png");
        assert_eq!(grid.columns, [2]);
        assert_eq!(s.equations.len(), 2);
        assert_eq!(s.equations[0].tex, "E = mc^2");
        let refs: Vec<&str> = s.refs.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(refs, ["fig:cat", "tbl:n", "eq:e"]);
        assert_eq!(s.ref_text("tbl:n"), "Table 1");
        assert_eq!(s.ref_text("fig:nope"), "");
    }

    #[test]
    fn figure_markdown_round_trips() {
        let f = FigureSpec {
            pictures: vec![Picture {
                src: "images/a b.png".into(),
                alt: String::new(),
            }],
            caption: "A [big] cat[^1] and $x_[1]$ after @lee [p. 4] [-@kim]".into(),
            label: "fig:a".into(),
            width: 49.6,
            position: "right".into(),
            wrap: true,
            columns: Vec::new(),
            border: "shadow".into(),
        };
        let md = figure_markdown(&f);
        assert_eq!(
            md,
            r"![A \[big\] cat[^1] and $x_[1]$ after @lee [p. 4] [-@kim]](<images/a b.png>){#fig:a width=50% align=right wrap=true border=shadow}"
        );
        let back = &scan(&md).items[0];
        assert_eq!(
            back.caption,
            "A [big] cat[^1] and $x_[1]$ after @lee [p. 4] [-@kim]"
        );
        assert_eq!(back.pictures[0].src, "images/a b.png");
        let grid = FigureSpec {
            pictures: vec![
                Picture {
                    src: "a.png".into(),
                    alt: "one".into(),
                },
                Picture {
                    src: "b.png".into(),
                    alt: String::new(),
                },
            ],
            caption: "Both".into(),
            columns: vec![5],
            ..Default::default()
        };
        assert_eq!(
            figure_markdown(&grid),
            "![one](a.png)\n![](b.png)\nFigure: Both {columns=2}"
        );
        let md = "![](a.png)\n![](b.png)\n![](c.png)\nFigure: Three {columns=2,1}";
        let three = &scan(md).items[0];
        assert_eq!(three.columns, [2, 1]);
        assert_eq!(figure_markdown(&FigureSpec::from(three)), md);
        assert_eq!(
            figure_caret(&grid, 2),
            "![one](a.png)\n![](b.png)\nFigure: Bo".len()
        );
    }

    #[test]
    fn set_figure_follows_renames_and_labels() {
        let md = "![A](images/a.png){#fig:a}\n\n![B](images/a.png)\n\nSee @fig:a.\n";
        let s = scan(md);
        let mut f = FigureSpec::from(&s.items[0]);
        f.label = "Sunny day".into();
        f.pictures[0].src = "images/sun.png".into();
        let out = set_figure(
            md,
            &s.items[0],
            &f,
            &[("images/a.png".into(), "images/sun.png".into())],
        );
        assert_eq!(
            out,
            "![A](images/sun.png){#fig:Sunny-day}\n\n![B](images/sun.png)\n\nSee @fig:Sunny-day.\n"
        );
        // No name: one from the caption.
        let s = scan(&out);
        let mut f = FigureSpec::from(&s.items[1]);
        f.label.clear();
        let out = set_figure(&out, &s.items[1], &f, &[]);
        assert!(out.contains("![B](images/sun.png){#fig:b}"), "{out}");
    }

    #[test]
    fn renaming_a_label_updates_references_unless_taken() {
        let before =
            "![A](a.png){#fig:a}\n\n![B](b.png){#fig:b}\n\n@fig:a, @fig:a-2 and (@fig:a).\n";
        let after = before.replace("{#fig:a}", "{#fig:cat}");
        assert_eq!(
            follow_labels(before, &after),
            "![A](a.png){#fig:cat}\n\n![B](b.png){#fig:b}\n\n@fig:cat, @fig:a-2 and (@fig:cat).\n"
        );
        // Taking another item's label steals nothing.
        let taken = before.replace("{#fig:a}", "{#fig:b}");
        assert_eq!(follow_labels(before, &taken), taken);
        // Moving items around isn't renaming.
        let swapped =
            "![B](b.png){#fig:b}\n\n![A](a.png){#fig:a}\n\n@fig:a, @fig:a-2 and (@fig:a).\n";
        assert_eq!(follow_labels(before, swapped), swapped);
        assert!(relabel_changes("x@fig:a @fig:a:b", "fig:a", "fig:z").is_empty());
    }

    #[test]
    fn labels() {
        assert_eq!(ref_label("fig", " fig:Café au lait! "), "fig:Cafe-au-lait");
        assert_eq!(ref_label("eq", "???"), "");
        let items = scan("![x](a.png){#fig:a-cat}").items;
        assert_eq!(unique_label("fig", "A *cat*", &items, ""), "fig:a-cat-2");
        assert_eq!(
            unique_label("fig", "A *cat*", &items, "fig:a-cat"),
            "fig:a-cat"
        );
        assert_eq!(unique_label("tbl", "", &items, ""), "tbl:table");
        assert_eq!(
            unique_label("fig", "one two three four five", &[], ""),
            "fig:one-two-three-four"
        );
    }

    #[test]
    fn writes_tables_and_equations() {
        let md = "Text.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nTable: Old {#tbl:old}\n\nSee @tbl:old.\n\n$$\nx\n$$ {#eq:x}\n";
        let s = scan(md);
        let mut t = Table::parse(&md[s.items[0].table.clone()]);
        t.rows[0][1] = "3".into();
        let out = set_table(md, &s.items[0], &t, "New", "tbl:new");
        assert_eq!(
            out,
            "Text.\n\n| a   | b   |\n| --- | --- |\n| 1   | 3   |\n\nTable: New {#tbl:new}\n\nSee @tbl:new.\n\n$$\nx\n$$ {#eq:x}\n"
        );
        let eq = &scan(&out).equations[0];
        let out2 = set_equation(&out, eq.range.clone(), " y ", "why");
        assert!(out2.ends_with("$$\ny\n$$ {#eq:why}\n"), "{out2}");
        assert_eq!(caption_markdown("Sizes {big}", ""), "Table: Sizes {big} {}");
        let (bare, _) = table_markdown(&Table::empty(1, 1), "", "");
        assert!(!bare.contains("Table:"));
        assert_eq!(delete_block("a\n\n$$\nx\n$$\n\nb", 3..10), "a\n\nb");
    }

    #[test]
    fn cross_refs_label_what_they_point_to() {
        let md = "| a |\n|---|\n| 1 |\n\nSee";
        let s = scan(md);
        let (out, cursor) = insert_cross_ref(md, &s.items[0], md.len()..md.len(), false);
        assert_eq!(
            out,
            "| a |\n|---|\n| 1 |\n\nTable: {#tbl:table}\n\nSee @tbl:table"
        );
        assert_eq!(cursor, out.len());
        let quoted = scan("> ![a](a.png)\n> ![b](b.png)\n> Figure: In a quote\n");
        assert_eq!(quoted.items[0].prefix, "> ");
        assert_eq!(quoted.items[0].caption, "In a quote");
        let md = "![A dog](d.png)\n\n(";
        let s = scan(md);
        let (out, _) = insert_cross_ref(md, &s.items[0], md.len()..md.len(), false);
        assert_eq!(out, "![A dog](d.png){#fig:a-dog}\n\n(@fig:a-dog");
    }

    #[test]
    fn diff_is_one_replacement() {
        assert_eq!(diff("abcdef", "abXYef"), (2..4, "XY".into()));
        assert_eq!(diff("aaa", "aaaa"), (3..3, "a".into()));
        assert_eq!(diff("é1", "é2"), (2..3, "2".into()));
        assert_eq!(diff("same", "same"), (4..4, String::new()));
    }
}
