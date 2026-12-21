//! The document's block structure as goldmark (the original's Markdown reader, whose
//! numbering the printed document keeps) reads it: block quotes, list items and footnotes
//! hold blocks of their own (lazily continued paragraphs included), and code, HTML and
//! headings hold nothing that counts. A port of the original's lib/markdown/blocks.ts.

use regex::Regex;
use std::borrow::Cow;
use std::sync::LazyLock;

/// A line of a paragraph.
#[derive(Clone, Debug, PartialEq)]
pub struct ParaLine {
    /// Where its text starts (after its indentation and container marks).
    pub from: usize,
    /// The end of its line.
    pub to: usize,
    /// Columns of space before its text.
    pub indent: usize,
    /// 0-based.
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct Para {
    pub lines: Vec<ParaLine>,
    /// Followed by `===` (level 1) or `---` (2): that line and the level.
    pub underline: Option<(usize, u8)>,
    /// Underlined with text left over (not all of it a table): a heading.
    pub heading: bool,
}

#[derive(Clone, Debug)]
pub struct Equation {
    /// Its first and last lines.
    pub line: usize,
    pub end_line: usize,
    /// Its line's start at the top level, its `$$` inside a list or quote; and the end of its
    /// closing line (once closed).
    pub from: usize,
    pub to: usize,
    pub tex: String,
    /// Its attribute block `{…}`, or "".
    pub attrs: String,
    pub closed: bool,
}

/// A footnote's note, from its first line `[^label]: text`.
#[derive(Clone, Debug)]
pub struct NoteHead {
    pub label: String,
    /// Its line's start at the top level; its `[` inside a list, quote or note.
    pub from: usize,
    pub label_from: usize,
    /// After `[^label]: `.
    pub text_from: usize,
    /// The end of its last line with text.
    pub to: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoxKind {
    Root,
    Quote,
    Item,
    Note,
}

#[derive(Clone, Debug)]
pub struct Container {
    pub kind: BoxKind,
    /// Columns its lines' text is indented by (item, note).
    pub indent: usize,
    pub children: Vec<usize>,
    /// Item: nothing in it yet.
    empty: bool,
    /// Item: `-`, `*`, `+`, `.` or `)`.
    marker: u8,
    pub note: Option<NoteHead>,
}

#[derive(Clone, Debug)]
pub enum Node {
    Para(Para),
    Equation(Equation),
    Box(Container),
    /// A `#` heading: its line.
    Heading(ParaLine),
    /// Code, HTML or a rule.
    Other,
}

/// What a container's children read as: paragraphs split into text and tables.
pub enum Piece<'a> {
    /// A paragraph's text (not a heading), less its link reference definitions.
    Text(&'a [ParaLine]),
    /// A table.
    Table(&'a [ParaLine]),
    Node(usize),
}

/// The blocks read: `nodes[0]` is the root.
pub struct Tree {
    pub nodes: Vec<Node>,
    /// The lines (0-based, with text) of indented code and HTML blocks.
    pub code: Vec<usize>,
}

impl Tree {
    pub fn root(&self) -> &Container {
        self.container(0)
    }

    pub fn container(&self, id: usize) -> &Container {
        match &self.nodes[id] {
            Node::Box(c) => c,
            _ => unreachable!("not a container"),
        }
    }

    fn container_mut(&mut self, id: usize) -> &mut Container {
        match &mut self.nodes[id] {
            Node::Box(c) => c,
            _ => unreachable!("not a container"),
        }
    }

    fn para_mut(&mut self, id: usize) -> &mut Para {
        match &mut self.nodes[id] {
            Node::Para(p) => p,
            _ => unreachable!("not a paragraph"),
        }
    }

    /// Adds b to the innermost open container.
    fn add(&mut self, open: &[usize], b: Node) -> usize {
        let id = self.nodes.len();
        self.nodes.push(b);
        let parent = self.container_mut(*open.last().unwrap());
        parent.children.push(id);
        parent.empty = false;
        id
    }

    /// The notes still open run to `to`.
    fn extend_notes(&mut self, open: &[usize], to: usize) {
        for &k in &open[1..] {
            if let Some(n) = &mut self.container_mut(k).note {
                n.to = to;
            }
        }
    }

    /// `children` split as goldmark splits paragraphs: an underlined one is a heading after
    /// its table.
    pub fn pieces<'a>(&'a self, text: &str, children: &[usize]) -> Vec<Piece<'a>> {
        let mut out = Vec::with_capacity(children.len());
        for &id in children {
            let Node::Para(p) = &self.nodes[id] else {
                out.push(Piece::Node(id));
                continue;
            };
            let (lines, table) = split_paragraph(text, &p.lines, p.underline.is_some());
            if p.heading {
                if let Some(t) = table {
                    out.push(Piece::Table(t));
                }
                out.push(Piece::Node(id));
                continue;
            }
            if !lines.is_empty() {
                out.push(Piece::Text(lines));
            }
            if let Some(t) = table {
                out.push(Piece::Table(t));
            }
        }
        out
    }
}

const MAX: usize = usize::MAX;

/// The white space goldmark trims (no-break spaces and such are text to it).
pub fn trim_end(s: &str) -> &str {
    s.trim_end_matches([' ', '\t', '\r', '\n'])
}

/// Walks a line, counting columns (a tab runs to the next multiple of four) so
/// indentation can be taken a column at a time.
struct Cursor<'a> {
    s: &'a str,
    pos: usize,
    col: usize,
    /// Columns left of a tab only partly taken.
    virt: usize,
    /// The end of the line's last non-space.
    text_end: usize,
}

impl<'a> Cursor<'a> {
    fn new(s: &'a str) -> Self {
        Cursor {
            s,
            pos: 0,
            col: 0,
            virt: 0,
            text_end: trim_end(s).len(),
        }
    }

    fn rest(&self) -> &'a str {
        &self.s[self.pos..]
    }

    fn at(&self, i: usize) -> Option<u8> {
        self.s.as_bytes().get(self.pos + i).copied()
    }

    fn blank(&self) -> bool {
        self.pos >= self.text_end
    }

    /// The columns of white space ahead, counted up to max.
    fn indent(&self, max: usize) -> usize {
        let b = self.s.as_bytes();
        let (mut w, mut col) = (self.virt, self.col);
        for &c in &b[self.pos..] {
            if w >= max {
                break;
            }
            let t = match c {
                b' ' => 1,
                b'\t' => 4 - col % 4,
                _ => break,
            };
            w += t;
            col += t;
        }
        w
    }

    /// The character after the white space ahead.
    fn peek(&self) -> Option<u8> {
        self.s.as_bytes()[self.pos..]
            .iter()
            .copied()
            .find(|&c| c != b' ' && c != b'\t')
    }

    /// Takes n columns of white space.
    fn skip(&mut self, mut n: usize) {
        while n > 0 {
            if self.virt > 0 {
                let k = self.virt.min(n);
                self.virt -= k;
                n -= k;
                continue;
            }
            let t = match self.s.as_bytes().get(self.pos) {
                Some(b' ') => 1,
                Some(b'\t') => 4 - self.col % 4,
                _ => return,
            };
            self.pos += 1;
            self.col += t;
            if t > n {
                self.virt = t - n;
            }
            n -= t.min(n);
        }
    }

    fn skip_space(&mut self) {
        self.skip(self.indent(MAX));
    }

    fn advance(&mut self, n: usize) {
        self.pos += n;
        self.col += n;
        self.virt = 0;
    }

    /// Sets col from the line's start, after columns were counted from elsewhere.
    fn recount(&mut self) {
        self.col = self.s.as_bytes()[..self.pos].iter().fold(0, |col, &c| {
            if c == b'\t' {
                col + 4 - col % 4
            } else {
                col + 1
            }
        });
    }
}

/// Where an HTML block ends: a line passing the test, or (None) a blank line.
type HtmlEnd = Option<fn(&str) -> bool>;

/// What the line being read continues, when it isn't a paragraph.
#[derive(Clone, Copy)]
enum Leaf {
    Para(usize),
    Equation(usize),
    Fence(u8, usize),
    Html(HtmlEnd),
    Code,
}

/// Reads the blocks of `text` from offset `from` (after the front matter), the start of
/// 0-based line `first`.
#[allow(unused_assignments)] // `commit!` clears the leaf some branches then set
pub fn read(text: &str, from: usize, first: usize) -> Tree {
    let root = Container {
        kind: BoxKind::Root,
        indent: 0,
        children: Vec::new(),
        empty: false,
        marker: 0,
        note: None,
    };
    let mut t = Tree {
        nodes: vec![Node::Box(root)],
        code: Vec::new(),
    };
    let mut open: Vec<usize> = vec![0];
    let mut leaf: Option<Leaf> = None;
    // A blank line came after a list item with nothing in it: goldmark ends every list at
    // the next line, unless it starts an item.
    let mut after_empty = false;
    // The end of the line before when it has text: the notes still open after it run there.
    let mut text_end: Option<usize> = None;
    let mut next = from;
    for i in first.. {
        if next > text.len() {
            break;
        }
        let start = next;
        let end = text[start..].find('\n').map_or(text.len(), |p| start + p);
        next = end + 1;
        if let Some(te) = text_end {
            t.extend_notes(&open, te);
        }
        let line = &text[start..end];
        let mut cur = Cursor::new(line);
        text_end = (!cur.blank()).then_some(end);

        // The containers the line carries on.
        let mut matched = 1;
        while matched < open.len() {
            let c = t.container(open[matched]);
            let (kind, indent, empty, marker) = (c.kind, c.indent, c.empty, c.marker);
            if kind == BoxKind::Quote {
                if cur.indent(4) > 3 || cur.peek() != Some(b'>') {
                    break;
                }
                cur.skip_space();
                cur.advance(1);
                if matches!(cur.at(0), Some(b' ' | b'\t')) {
                    cur.skip(1);
                }
            } else if cur.blank() {
                // Blank lines carry on lists and footnotes.
            } else if cur.indent(indent) >= indent
                && !(kind == BoxKind::Item && (after_empty || (empty && ends_list(&cur, marker))))
            {
                cur.skip(indent);
            } else {
                break;
            }
            matched += 1;
        }
        if cur.blank()
            && open[1..matched].iter().any(|&o| {
                let c = t.container(o);
                c.kind == BoxKind::Item && c.empty
            })
        {
            after_empty = true;
        }
        let all = matched == open.len();

        // Blocks that take whole lines end with their container.
        match leaf {
            None | Some(Leaf::Para(_)) => {}
            Some(_) if !all => leaf = None,
            Some(Leaf::Fence(c, n)) => {
                if cur.indent(MAX) <= 3 && fence_closes(cur.rest().trim_start(), c, n) {
                    leaf = None;
                }
                continue;
            }
            Some(Leaf::Html(Some(ends))) => {
                if !cur.blank() {
                    t.code.push(i);
                }
                if ends(cur.rest()) {
                    leaf = None;
                }
                continue;
            }
            Some(Leaf::Html(None)) => {
                if !cur.blank() {
                    t.code.push(i);
                    continue;
                }
                leaf = None;
            }
            Some(Leaf::Equation(id)) => {
                if let Node::Equation(eq) = &mut t.nodes[id] {
                    add_equation(eq, cur.rest(), i, end);
                    if eq.closed {
                        leaf = None;
                    }
                }
                continue;
            }
            Some(Leaf::Code) => {
                if cur.blank() {
                    continue;
                }
                if cur.indent(MAX) >= 4 {
                    t.code.push(i);
                    continue;
                }
                leaf = None;
            }
        }

        // New blocks; once one starts, the unmatched containers are done.
        macro_rules! commit {
            () => {{
                open.truncate(matched);
                leaf = None;
            }};
        }
        let mut opened = false; // a container started on this line
        let mut taken = false; // the line went to a block that isn't a paragraph
        loop {
            if cur.blank() {
                break;
            }
            let in_para = matches!(leaf, Some(Leaf::Para(_)));
            let ind = cur.indent(MAX);
            let base = cur.pos;
            if ind >= 4 {
                if in_para {
                    break; // carries on the paragraph
                }
                commit!();
                t.add(&open, Node::Other);
                leaf = Some(Leaf::Code);
                t.code.push(i);
                taken = true;
                break;
            }
            let pad = cur.virt; // columns of a tab a container took part of
            cur.skip_space();
            let r = trim_end(cur.rest());
            // goldmark looks for list markers and HTML after spaces only, not tabs.
            let spaces = !line[base..cur.pos].contains('\t');
            if r.starts_with('>') {
                commit!();
                let quote = Container {
                    kind: BoxKind::Quote,
                    indent: 0,
                    children: Vec::new(),
                    empty: false,
                    marker: 0,
                    note: None,
                };
                let id = t.add(&open, Node::Box(quote));
                open.push(id);
                matched = open.len();
                opened = true;
                cur.advance(1);
                if matches!(cur.at(0), Some(b' ' | b'\t')) {
                    cur.skip(1);
                }
                continue;
            }
            // A paragraph in this container, which the line could carry on.
            let mut p = match leaf {
                Some(Leaf::Para(p)) if all && !opened => Some(p),
                _ => None,
            };
            if let Some(id) = p
                && !r.is_empty()
                && (r.bytes().all(|b| b == b'=') || r.bytes().all(|b| b == b'-'))
            {
                // Underlined: a heading, unless a table takes all of it; then the line is
                // read afresh.
                let level = if r.starts_with('=') { 1 } else { 2 };
                let Node::Para(para) = &t.nodes[id] else {
                    unreachable!()
                };
                let heading = !split_paragraph(text, &para.lines, true).0.is_empty();
                let para = t.para_mut(id);
                para.underline = Some((i, level));
                leaf = None;
                if heading {
                    para.heading = true;
                    taken = true;
                    break;
                }
                p = None;
            }
            if thematic_break(r) {
                commit!();
                t.add(&open, Node::Other);
                taken = true;
                break;
            }
            if let Some((len, number, marker)) = list_marker(r).filter(|_| spaces) {
                let empty = trim_end(&r[len..]).is_empty();
                // Only a non-empty item, numbered 1 if numbered, interrupts a paragraph.
                if !(p.is_some() && (empty || number.is_some_and(|n| n != 1))) {
                    commit!();
                    cur.advance(len);
                    // goldmark measures the space after a marker as if the container's text
                    // started at column 0 (the columns left of a tab are spaces).
                    cur.col = cur.pos - base + pad;
                    let w = cur.indent(MAX);
                    let offset = if empty || w > 4 { 1 } else { w };
                    if !empty {
                        cur.skip(offset);
                    }
                    cur.recount();
                    let item = Container {
                        kind: BoxKind::Item,
                        indent: ind + len + offset,
                        children: Vec::new(),
                        empty: true,
                        marker,
                        note: None,
                    };
                    let id = t.add(&open, Node::Box(item));
                    open.push(id);
                    matched = open.len();
                    opened = true;
                    after_empty = false;
                    continue;
                }
            }
            let hashes = r.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&hashes)
                && matches!(r.as_bytes().get(hashes), None | Some(b' ' | b'\t'))
            {
                commit!();
                let heading = ParaLine {
                    from: start + cur.pos,
                    to: end,
                    indent: ind,
                    line: i,
                };
                t.add(&open, Node::Heading(heading));
                taken = true;
                break;
            }
            if let Some((c, n)) = fence_open(r) {
                commit!();
                t.add(&open, Node::Other);
                leaf = Some(Leaf::Fence(c, n));
                taken = true;
                break;
            }
            if r.starts_with("$$") {
                commit!();
                let mut eq = Equation {
                    line: i,
                    end_line: i,
                    from: if open.len() > 1 {
                        start + cur.pos
                    } else {
                        start
                    },
                    to: end,
                    tex: String::new(),
                    attrs: String::new(),
                    closed: false,
                };
                add_equation(&mut eq, &cur.rest()[2..], i, end);
                let closed = eq.closed;
                let id = t.add(&open, Node::Equation(eq));
                if !closed {
                    leaf = Some(Leaf::Equation(id));
                }
                taken = true;
                break;
            }
            let in_para = matches!(leaf, Some(Leaf::Para(_)));
            if spaces
                && r.starts_with('<')
                && let Some(ends) = html_start(r, in_para)
            {
                commit!();
                t.add(&open, Node::Other);
                if !ends.is_some_and(|f| f(r)) {
                    leaf = Some(Leaf::Html(ends));
                }
                t.code.push(i);
                taken = true;
                break;
            }
            if let Some((label, len)) = note_start(r)
                && !label
                    .trim_matches(['\t', '\n', '\x0B', '\x0C', '\r', ' '])
                    .is_empty()
            {
                commit!();
                let at = start + cur.pos;
                let space = usize::from(matches!(cur.at(len), Some(b' ' | b'\t')));
                // goldmark starts the note's text as many characters early as a partly
                // taken tab had columns left.
                cur.advance(len - pad);
                let head = NoteHead {
                    label: label.to_string(),
                    from: if open.len() == 1 { start } else { at },
                    label_from: at + 2,
                    text_from: at + len + space,
                    to: end,
                };
                let note = Container {
                    kind: BoxKind::Note,
                    indent: 4,
                    children: Vec::new(),
                    empty: false,
                    marker: 0,
                    note: Some(head),
                };
                let id = t.add(&open, Node::Box(note));
                open.push(id);
                matched = open.len();
                opened = true;
                continue;
            }
            break;
        }

        if taken {
            continue;
        }
        if cur.blank() {
            open.truncate(matched);
            if matches!(leaf, Some(Leaf::Para(_))) {
                leaf = None;
            }
            continue;
        }
        let indent = cur.indent(MAX);
        cur.skip_space();
        let pl = ParaLine {
            from: start + cur.pos,
            to: end,
            indent,
            line: i,
        };
        // Text after a paragraph carries it on, even (lazily) when the line doesn't continue
        // the paragraph's quote or list item.
        match leaf {
            Some(Leaf::Para(id)) if !opened => t.para_mut(id).lines.push(pl),
            _ => {
                commit!();
                let para = Para {
                    lines: vec![pl],
                    underline: None,
                    heading: false,
                };
                let id = t.add(&open, Node::Para(para));
                leaf = Some(Leaf::Para(id));
            }
        }
    }
    if let Some(te) = text_end {
        t.extend_notes(&open, te);
    }
    t
}

/// Whether the rest of a line, from where a list's last item's text would start, ends the
/// list when that item is empty: a marker of another kind, or a rule, after under four spaces.
fn ends_list(cur: &Cursor, marker: u8) -> bool {
    if cur.indent(4) > 3 {
        return false;
    }
    let rest = cur.rest();
    let sp = rest.len() - rest.trim_start_matches(' ').len();
    let Some((len, _, m)) = list_marker(&rest[sp..]) else {
        return false;
    };
    m != marker || thematic_break(trim_end(&rest[sp + len - 1..]))
}

/// A list marker: its length, number (ordered) and last character.
fn list_marker(r: &str) -> Option<(usize, Option<u64>, u8)> {
    let b = r.as_bytes();
    let (len, number) = match *b.first()? {
        b'-' | b'+' | b'*' => (1, None),
        _ => {
            let d = b.iter().take_while(|c| c.is_ascii_digit()).count();
            if !(1..=9).contains(&d) || !matches!(b.get(d), Some(b'.' | b')')) {
                return None;
            }
            (d + 1, r[..d].parse().ok())
        }
    };
    matches!(b.get(len), None | Some(b' ' | b'\t')).then(|| (len, number, b[len - 1]))
}

fn thematic_break(r: &str) -> bool {
    let Some(c) = r.bytes().next().filter(|c| matches!(c, b'*' | b'-' | b'_')) else {
        return false;
    };
    r.bytes().all(|b| b == c || b == b' ' || b == b'\t')
        && r.bytes().filter(|&b| b == c).count() >= 3
}

/// A code fence's character and length (a backtick fence's info string holds no backtick).
fn fence_open(r: &str) -> Option<(u8, usize)> {
    let c = *r.as_bytes().first().filter(|c| matches!(c, b'`' | b'~'))?;
    let n = r.bytes().take_while(|&b| b == c).count();
    (n >= 3 && !(c == b'`' && r[n..].contains('`'))).then_some((c, n))
}

/// Whether a line closes a fence: at least as many of its character, and nothing else.
fn fence_closes(line: &str, c: u8, n: usize) -> bool {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return false;
    }
    let m = t.bytes().take_while(|&b| b == c).count();
    m >= n && t[m..].trim_matches([' ', '\t', '\r']).is_empty()
}

/// Takes a line of an equation (after its `$$` on the first), closing it when the line ends
/// with `$$` and maybe an attribute block.
fn add_equation(eq: &mut Equation, s: &str, line: usize, end: usize) {
    match display_math_close(s) {
        None => {
            eq.tex.push_str(s);
            eq.tex.push('\n');
        }
        Some((at, attrs)) => {
            eq.tex.push_str(&s[..at]);
            eq.attrs = attrs.to_string();
            eq.closed = true;
            eq.end_line = line;
            eq.to = end;
        }
    }
}

/// The `$$` closing a display equation on a line, and its attribute block: the line's
/// text, less an optional attribute block, ends with it.
pub fn display_math_close(s: &str) -> Option<(usize, &str)> {
    let ws = |c: char| matches!(c, ' ' | '\t' | '\n' | '\x0C' | '\r');
    s.match_indices("$$").find_map(|(at, _)| {
        let rest = s[at + 2..].trim_start_matches(ws);
        if rest.is_empty() {
            return Some((at, ""));
        }
        let inner = rest.strip_prefix('{')?;
        let close = inner
            .find(['{', '}'])
            .filter(|&c| inner.as_bytes()[c] == b'}')?;
        inner[close + 1..]
            .trim_matches(ws)
            .is_empty()
            .then(|| (at, &rest[..close + 2]))
    })
}

/// A footnote label at the start of `s` (after its `[^`), as goldmark reads it: to the first
/// `]` not escaped, no `[`, on one line. Its length.
pub fn label_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    loop {
        match *b.get(i)? {
            b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 2,
            b']' => return (i > 0).then_some(i),
            b'[' | b'\n' => return None,
            _ => i += 1,
        }
    }
}

/// A note's opening `[^label]:`: the label and the opening's length.
fn note_start(r: &str) -> Option<(&str, usize)> {
    let n = label_len(r.strip_prefix("[^")?)?;
    r[2 + n..].starts_with("]:").then(|| (&r[2..2 + n], n + 4))
}

const BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "meta",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

/// An HTML attribute, as goldmark reads it.
pub const HTML_ATTR: &str =
    r#"(?:\s+[a-zA-Z_:][a-zA-Z0-9:._-]*(?:\s*=\s*(?:[^"'=<>`\x00-\x20]+|'[^']*'|"[^"]*"))?)"#;
static TAG_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^<(/ *)?([a-zA-Z][a-zA-Z0-9-]*)({HTML_ATTR}*) */?> *$"
    ))
    .unwrap()
});
static TAG_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^<(?:/ *)?([a-zA-Z][a-zA-Z0-9-]*)(?: |/?>|$)").unwrap());
static RAW_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^<(?:script|pre|style|textarea)(?:\s|/?>|$)").unwrap());

fn block_tag(tag: &str) -> bool {
    BLOCK_TAGS.contains(&tag.to_ascii_lowercase().as_str())
}

/// The start of an HTML block, and where it ends. A lone tag of another kind can't interrupt
/// a paragraph.
fn html_start(line: &str, in_para: bool) -> Option<HtmlEnd> {
    if RAW_START.is_match(line) {
        return Some(Some(|s| {
            let s = s.to_ascii_lowercase();
            ["</script>", "</pre>", "</style>", "</textarea>"]
                .iter()
                .any(|e| s.contains(e))
        }));
    }
    if line.starts_with("<!--") {
        return Some(Some(|s| s.contains("-->")));
    }
    if line.starts_with("<?") {
        return Some(Some(|s| s.contains("?>")));
    }
    if line.starts_with("<![CDATA[") {
        return Some(Some(|s| s.contains("]]>")));
    }
    if line.starts_with("<!") && line.as_bytes().get(2).is_some_and(u8::is_ascii_uppercase) {
        return Some(Some(|s| s.contains('>')));
    }
    if let Some(m) = TAG_LINE.captures(line) {
        let tag = m[2].to_ascii_lowercase();
        if block_tag(&tag) {
            return Some(None);
        }
        if !in_para
            && !["script", "style", "pre"].contains(&tag.as_str())
            && !(m.get(1).is_some() && !m[3].is_empty())
        {
            return Some(None);
        }
    }
    TAG_START
        .captures(line)
        .filter(|m| block_tag(&m[1]))
        .map(|_| None)
}

// A link reference definition (`[name]: url "title"`), which goldmark takes out of the
// paragraph it starts: on one line, or with its url or title on the next.
const LINK_LABEL: &str = r"^\[(?:\\.|[^\[\]\\])+\]:\s*";
const LINK_URL: &str = r"(?:<[^>]*>|\S+)";
const LINK_TITLE: &str = r#"(?:"[^"]*"|'[^']*'|\([^)]*\))"#;
static LINK_DEF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"{LINK_LABEL}{LINK_URL}(?:\s+{LINK_TITLE})?\s*$")).unwrap()
});
static LINK_LABEL_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("{LINK_LABEL}$")).unwrap());
static LINK_URL_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^{LINK_URL}(?:\s+{LINK_TITLE})?\s*$")).unwrap());
static LINK_URL_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"{LINK_LABEL}{LINK_URL}\s*$")).unwrap());
static LINK_TITLE_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^{LINK_TITLE}\s*$")).unwrap());

/// How many lines the link reference definition starting at `lines[k]` takes, 0 for none.
fn definition_lines(text: &str, lines: &[ParaLine], k: usize) -> usize {
    let s = &text[lines[k].from..lines[k].to];
    if !s.starts_with('[') {
        return 0;
    }
    if let Some(next) = lines.get(k + 1).map(|l| &text[l.from..l.to]) {
        if LINK_LABEL_ONLY.is_match(s) {
            return if LINK_URL_LINE.is_match(next) { 2 } else { 0 };
        }
        if LINK_URL_ONLY.is_match(s) && LINK_TITLE_LINE.is_match(next) {
            return 2;
        }
    }
    usize::from(LINK_DEF.is_match(s))
}

/// The columns of a table's delimiter row (`|:--|--:|`); None when the line isn't one.
/// Dashes alone (`---`) count only with `dashes`.
pub fn delimiter_columns(line: &str, dashes: bool) -> Option<usize> {
    if !line
        .chars()
        .all(|c| c.is_whitespace() || matches!(c, '|' | ':' | '-'))
        || (!dashes && line.trim().bytes().all(|b| b == b'-'))
    {
        return None;
    }
    let mut cols: Vec<&str> = line.split('|').collect();
    if cols.first().is_some_and(|c| c.trim().is_empty()) {
        cols.remove(0);
    }
    if cols.last().is_some_and(|c| c.trim().is_empty()) {
        cols.pop();
    }
    let ok = |c: &&str| {
        let c = c.trim();
        let c = c.strip_prefix(':').unwrap_or(c);
        let c = c.strip_suffix(':').unwrap_or(c);
        !c.is_empty() && c.bytes().all(|b| b == b'-')
    };
    (!cols.is_empty() && cols.iter().all(ok)).then_some(cols.len())
}

/// A table header's cells as goldmark splits them: at every `|` not escaped.
fn header_cells(line: &str) -> usize {
    let s = line.trim().as_bytes();
    let mut pos = usize::from(s.first() == Some(&b'|'));
    let limit = if s.last() == Some(&b'|') {
        s.len() - 1
    } else {
        s.len()
    };
    let mut n = 0;
    while pos < limit {
        let mut c = pos;
        while c < limit && !(s[c] == b'|' && (c == 0 || s[c - 1] != b'\\')) {
            c += 1;
        }
        n += 1;
        pos = c + 1;
    }
    n
}

/// A paragraph's lines split as goldmark splits them: link reference definitions starting
/// it taken out, then a table from the first delimiter row (if the line above has no more
/// cells; otherwise there's none) to the end. An underlined paragraph's lines are read
/// without their indentation, so any delimiter row counts, and dashes alone make one but on
/// the last line.
pub fn split_paragraph<'a>(
    text: &str,
    lines: &'a [ParaLine],
    underlined: bool,
) -> (&'a [ParaLine], Option<&'a [ParaLine]>) {
    let mut k = 0;
    while k < lines.len() {
        match definition_lines(text, lines, k) {
            0 => break,
            n => k += n,
        }
    }
    let lines = &lines[k..];
    let row = |l: &ParaLine| &text[l.from..l.to];
    for i in 1..lines.len() {
        let cols = if lines[i].indent > 3 && !underlined {
            None
        } else {
            delimiter_columns(row(&lines[i]), underlined && i < lines.len() - 1)
        };
        let Some(cols) = cols else { continue };
        // A header with fewer cells is filled out; one with more isn't a table.
        if header_cells(row(&lines[i - 1])) <= cols {
            return (&lines[..i - 1], Some(&lines[i - 1..]));
        }
        break;
    }
    (lines, None)
}

/// A picture grid's `columns` attribute: pictures to a row (`3`), or to each row in turn
/// (`2,1`); empty when it isn't one.
pub fn grid_columns(s: &str) -> Vec<usize> {
    s.split(',')
        .map(|c| c.trim().parse::<usize>().ok().filter(|&c| c > 0))
        .collect::<Option<_>>()
        .unwrap_or_default()
}

/// The room in each row of a grid of `n` pictures: `columns` (see `grid_columns`) in turn,
/// its last repeating, each at most `n`; empty `columns` means `n`, up to 3, to a row.
pub fn grid_rows(columns: &[usize], n: usize) -> Vec<usize> {
    let default = [n.clamp(1, 3)];
    let cols = if columns.is_empty() {
        &default[..]
    } else {
        columns
    };
    let mut rows = Vec::new();
    let mut placed = 0;
    while placed < n {
        let r = cols[rows.len().min(cols.len() - 1)].clamp(1, n);
        rows.push(r);
        placed += r;
    }
    rows
}

/// `s` with the brackets and backslashes of its code spans and math hidden (as \x01, so
/// offsets stay): they bind tighter than an alt text's brackets and a footnote's mark.
pub fn masked(s: &str) -> Cow<'_, str> {
    if !s.contains(['`', '$']) {
        return Cow::Borrowed(s);
    }
    let b = s.as_bytes();
    let mut out = b.to_vec();
    let run = |i: usize, c: u8| b[i..].iter().take_while(|&&x| x == c).count();
    // `\` then any character but a line break, else None.
    let escape = |j: usize| (b.get(j + 1).is_some_and(|&c| c != b'\n')).then_some(j + 2);
    let mut i = 0;
    while i < b.len() {
        let prev = i.checked_sub(1).map(|p| b[p]);
        let end = match b[i] {
            b'`' if !matches!(prev, Some(b'\\' | b'`')) => {
                let n = run(i, b'`');
                let mut j = i + n;
                let mut close = None;
                while j < b.len() {
                    if b[j] == b'`' {
                        let m = run(j, b'`');
                        if m == n {
                            close = Some(j + m);
                            break;
                        }
                        j += m;
                    } else {
                        j += 1;
                    }
                }
                if close.is_none() {
                    i += n;
                    continue;
                }
                close
            }
            b'$' if prev != Some(b'\\') && b.get(i + 1) == Some(&b'$') => {
                let mut j = i + 2;
                loop {
                    match b.get(j) {
                        None => break None,
                        Some(b'\\') => match escape(j) {
                            Some(k) => j = k,
                            None => break None,
                        },
                        Some(b'$') if b.get(j + 1) == Some(&b'$') => break Some(j + 2),
                        Some(_) => j += 1,
                    }
                }
            }
            b'$' if prev != Some(b'\\')
                && s[i + 1..]
                    .chars()
                    .next()
                    .is_some_and(|c| !c.is_whitespace() && c != '$') =>
            {
                let mut j = i + 1;
                loop {
                    match b.get(j) {
                        None => break None,
                        Some(b'\\') => match escape(j) {
                            Some(k) => j = k,
                            None => break None,
                        },
                        Some(b'$') => {
                            let ok = !s[..j].chars().next_back().is_some_and(char::is_whitespace)
                                && !b.get(j + 1).is_some_and(u8::is_ascii_digit);
                            break ok.then_some(j + 1);
                        }
                        Some(_) => j += 1,
                    }
                }
            }
            _ => None,
        };
        match end {
            Some(e) => {
                for c in &mut out[i..e] {
                    if matches!(c, b'[' | b']' | b'\\') {
                        *c = 1;
                    }
                }
                i = e;
            }
            None => i += 1,
        }
    }
    // Only ASCII bytes changed, to ASCII.
    Cow::Owned(String::from_utf8(out).unwrap())
}

#[cfg(test)]
mod grid_tests {
    use super::*;

    #[test]
    fn grid_rows_follow_columns() {
        assert_eq!(grid_columns(" 2, 1"), [2, 1]);
        assert!(grid_columns("2,x").is_empty() && grid_columns("0").is_empty());
        assert_eq!(grid_rows(&[2, 1], 3), [2, 1]);
        assert_eq!(grid_rows(&[2, 1], 5), [2, 1, 1, 1]);
        assert_eq!(grid_rows(&[3], 4), [3, 3]);
        assert_eq!(grid_rows(&[9], 2), [2]);
        assert_eq!(grid_rows(&[], 5), [3, 3]);
        assert!(grid_rows(&[2], 0).is_empty());
    }
}
