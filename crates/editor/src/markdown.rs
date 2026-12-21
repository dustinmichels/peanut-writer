//! Line-level Markdown: block kinds, inline marks, and the editing rules built on them.

use regex::Regex;
use std::borrow::Cow;
use std::ops::Range;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Blank,
    Para,
    Heading(u8),
    Quote,
    Bullet,
    Ordered,
    /// A code block's ``` or ~~~ line.
    Fence,
    Code,
    /// A display equation's `$$` line.
    MathFence,
    Math,
    Rule,
    /// A line holding just a picture: `![caption](path){attrs}`.
    Image,
    Table,
    /// The front matter, `---` to `---` at the top.
    Meta,
}

/// The kind of each line, in order.
pub fn kinds(lines: &[&str]) -> Vec<Kind> {
    let mut out = Vec::with_capacity(lines.len());
    let mut i = 0;
    if lines.first().is_some_and(|l| l.trim_end() == "---")
        && let Some(end) = lines[1..]
            .iter()
            .position(|l| matches!(l.trim_end(), "---" | "..."))
    {
        out.resize(end + 2, Kind::Meta);
        i = end + 2;
    }
    let mut fence: Option<(u8, usize)> = None;
    let mut math = false;
    for line in &lines[i..] {
        let t = line.trim();
        let kind = if let Some((c, n)) = fence {
            if fence_of(line)
                .is_some_and(|(c2, n2, rest)| c2 == c && n2 >= n && rest.trim().is_empty())
            {
                fence = None;
                Kind::Fence
            } else {
                Kind::Code
            }
        } else if math {
            if t.contains("$$") {
                math = false;
                Kind::MathFence
            } else {
                Kind::Math
            }
        } else if let Some((c, n, _)) = fence_of(line) {
            fence = Some((c, n));
            Kind::Fence
        } else if let Some(rest) = t.strip_prefix("$$") {
            if rest.contains("$$") {
                Kind::Math
            } else {
                math = true;
                Kind::MathFence
            }
        } else {
            plain_kind(line)
        };
        out.push(kind);
    }
    out
}

/// The kind of a line outside code, math and front matter.
fn plain_kind(line: &str) -> Kind {
    let t = line.trim();
    if t.is_empty() {
        Kind::Blank
    } else if let Some((level, _)) = heading(line) {
        Kind::Heading(level)
    } else if t.starts_with('>') {
        Kind::Quote
    } else if is_rule(t) {
        Kind::Rule
    } else if let Some(item) = list_item(line) {
        if item.number.is_some() {
            Kind::Ordered
        } else {
            Kind::Bullet
        }
    } else if pictures(line).is_some() {
        Kind::Image
    } else if t.starts_with('|') {
        Kind::Table
    } else {
        Kind::Para
    }
}

/// A code fence's character, length and what follows it (the language).
pub fn fence_of(line: &str) -> Option<(u8, usize, &str)> {
    let t = line.trim_start();
    if line.len() - t.len() > 3 {
        return None;
    }
    let c = *t.as_bytes().first()?;
    if c != b'`' && c != b'~' {
        return None;
    }
    let n = t.bytes().take_while(|&b| b == c).count();
    let rest = &t[n..];
    (n >= 3 && !(c == b'`' && rest.contains('`'))).then_some((c, n, rest))
}

/// An ATX heading's level and the length of its `## ` prefix.
pub fn heading(line: &str) -> Option<(u8, usize)> {
    let n = line.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&n) {
        return None;
    }
    match line.as_bytes().get(n) {
        None => Some((n as u8, n)),
        Some(b' ' | b'\t') => Some((
            n as u8,
            n + line[n..]
                .bytes()
                .take_while(|&b| b == b' ' || b == b'\t')
                .count(),
        )),
        _ => None,
    }
}

fn is_rule(t: &str) -> bool {
    let Some(c) = t.bytes().next().filter(|c| matches!(c, b'-' | b'*' | b'_')) else {
        return false;
    };
    t.bytes().all(|b| b == c || b == b' ') && t.bytes().filter(|&b| b == c).count() >= 3
}

/// The length of a line's quote markers (`> `, `> > `), each with one space after.
pub fn quote_prefix(line: &str) -> usize {
    let b = line.as_bytes();
    let mut i = b.iter().take_while(|&&c| c == b' ').count();
    if i > 3 || b.get(i) != Some(&b'>') {
        return 0;
    }
    let mut end = 0;
    while b.get(i) == Some(&b'>') {
        i += 1;
        if b.get(i) == Some(&b' ') {
            i += 1;
        }
        end = i;
        while b.get(i) == Some(&b' ') && b.get(i + 1) == Some(&b'>') {
            i += 1;
        }
    }
    end
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListItem {
    /// Leading whitespace, in bytes.
    pub indent: usize,
    pub marker: Range<usize>,
    /// Where the item's text starts.
    pub content: usize,
    pub number: Option<u64>,
    /// `-`, `*`, `+`, or an ordered item's `.` or `)`.
    pub delim: u8,
}

pub fn list_item(line: &str) -> Option<ListItem> {
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = &line.as_bytes()[indent..];
    let (len, number, delim) = match *rest.first()? {
        c @ (b'-' | b'*' | b'+') => (1, None, c),
        _ => {
            let d = rest.iter().take_while(|c| c.is_ascii_digit()).count();
            match rest.get(d) {
                Some(&c @ (b'.' | b')')) if (1..=9).contains(&d) => {
                    (d + 1, line[indent..indent + d].parse().ok(), c)
                }
                _ => return None,
            }
        }
    };
    if !matches!(rest.get(len), None | Some(b' ' | b'\t')) {
        return None;
    }
    let spaces = rest[len..].iter().take_while(|&&c| c == b' ').count();
    Some(ListItem {
        indent,
        marker: indent..indent + len,
        content: indent + len + spaces,
        number,
        delim,
    })
}

/// A picture line's caption and path ranges (the path as written, inside any `<…>`; see
/// `image_src`) and its `width=NN%` as a fraction.
pub fn image_line(line: &str) -> Option<(Range<usize>, Range<usize>, Option<f32>)> {
    let start = line.len() - line.trim_start().len();
    let (caption, url, end) = image_at(line, start)?;
    let rest = line[end..].trim();
    // A `\` line break ends a grid's row.
    if !(rest.is_empty() || rest == "\\" || (rest.starts_with('{') && rest.ends_with('}'))) {
        return None;
    }
    let width = rest
        .split_whitespace()
        .find_map(|a| a.trim_matches(['{', '}']).strip_prefix("width="))
        .and_then(|w| w.strip_suffix('%')?.parse::<f32>().ok())
        .map(|w| (w / 100.).clamp(0.05, 1.));
    Some((caption, url, width))
}

/// A line of pictures (a grid's row, maybe ending in a `\` line break): each one's path range,
/// and where a `Figure:` caption after them starts. One picture alone may carry its
/// attributes instead (see `image_line`).
pub fn pictures(line: &str) -> Option<(Vec<Range<usize>>, Option<usize>)> {
    let gap = |s: &str| s.len() - s.trim_start().len();
    let mut i = gap(line);
    let mut paths = Vec::new();
    while let Some((_, path, end)) = image_at(line, i) {
        paths.push(path);
        i = end + gap(&line[end..]);
    }
    let rest = line[i..].trim_end();
    if paths.is_empty() {
        None
    } else if rest.is_empty() || rest == "\\" {
        Some((paths, None))
    } else if rest
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("figure:"))
    {
        Some((paths, Some(i)))
    } else {
        (paths.len() == 1 && image_line(line).is_some()).then_some((paths, None))
    }
}

/// The picture `![alt](path "title")` at `at`, as goldmark reads it: its alt text's range
/// (balanced brackets), its path's (`<…>` with spaces, or bare with balanced parentheses),
/// and its end.
pub fn image_at(s: &str, at: usize) -> Option<(Range<usize>, Range<usize>, usize)> {
    let b = s.as_bytes();
    if !s[at..].starts_with("![") {
        return None;
    }
    let mut i = at + 2;
    let mut depth = 0;
    loop {
        match *b.get(i)? {
            b'\\' => i += 1,
            b'[' => depth += 1,
            b']' if depth == 0 => break,
            b']' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    let alt = at + 2..i;
    if b.get(i + 1) != Some(&b'(') {
        return None;
    }
    let spaces = |i: usize| {
        b[i.min(b.len())..]
            .iter()
            .take_while(|c| matches!(c, b' ' | b'\t'))
            .count()
    };
    i += 2;
    i += spaces(i);
    let path = if b.get(i) == Some(&b'<') {
        let from = i + 1;
        i = from;
        loop {
            match *b.get(i)? {
                b'\\' => i += 1,
                b'>' => break,
                b'<' | b'\n' => return None,
                _ => {}
            }
            i += 1;
        }
        i += 1;
        from..i - 1
    } else {
        let (from, mut depth) = (i, 0);
        loop {
            match b.get(i) {
                Some(b'\\') => i += 1,
                Some(b'(') => depth += 1,
                Some(b')') if depth > 0 => depth -= 1,
                None | Some(b')' | b' ' | b'\t') => break,
                _ => {}
            }
            i += 1;
        }
        from..i.min(b.len())
    };
    let gap = spaces(i);
    i += gap;
    if gap > 0
        && let Some(&open) = b.get(i).filter(|c| matches!(c, b'"' | b'\'' | b'('))
    {
        let close = if open == b'(' { b')' } else { open };
        i += 1;
        loop {
            match *b.get(i)? {
                b'\\' => i += 1,
                c if c == close => break,
                _ => {}
            }
            i += 1;
        }
        i += 1;
        i += spaces(i);
    }
    (b.get(i) == Some(&b')')).then_some((alt, path, i + 1))
}

/// A picture's path as goldmark reads it: backslash escapes undone, then numeric and named
/// character references (`&#38;`, `&amp;`).
pub fn image_src(raw: &str) -> Cow<'_, str> {
    static ESCAPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\([!-/:-@\[-`{-~])").unwrap());
    static NUMERIC: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"&#(?:[xX]([0-9a-fA-F]+)|([0-9]{1,7}));").unwrap());
    static NAMED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&[A-Za-z0-9]+;").unwrap());
    if !raw.contains(['\\', '&']) {
        return Cow::Borrowed(raw);
    }
    let s = ESCAPE.replace_all(raw, "$1");
    let s = NUMERIC.replace_all(&s, |c: &regex::Captures| {
        // goldmark reads decimal ones with Go's base prefixes: a leading 0 is octal, and 0
        // when it isn't.
        let code = match (c.get(1), c.get(2)) {
            (Some(h), _) => u32::from_str_radix(h.as_str(), 16).ok(),
            (_, Some(d)) if d.len() > 1 && d.as_str().starts_with('0') => {
                Some(u32::from_str_radix(d.as_str(), 8).unwrap_or(0))
            }
            (_, Some(d)) => d.as_str().parse().ok(),
            _ => None,
        };
        code.filter(|&c| c > 0)
            .and_then(char::from_u32)
            .unwrap_or('\u{fffd}')
            .to_string()
    });
    let s = NAMED.replace_all(&s, |c: &regex::Captures| {
        match &c[0] {
            "&amp;" => "&",
            "&lt;" => "<",
            "&gt;" => ">",
            "&quot;" => "\"",
            "&apos;" => "'",
            "&nbsp;" => "\u{a0}",
            other => other,
        }
        .to_string()
    });
    Cow::Owned(s.into_owned())
}

// Inline styles, as bit flags on a run of text.
pub const BOLD: u16 = 1;
pub const ITALIC: u16 = 1 << 1;
pub const STRIKE: u16 = 1 << 2;
pub const HIGHLIGHT: u16 = 1 << 3;
pub const CODE: u16 = 1 << 4;
pub const LINK: u16 = 1 << 5;
pub const MATH: u16 = 1 << 6;
/// A cross-reference, `@fig:x`.
pub const REF: u16 = 1 << 7;
/// Markdown syntax: hidden unless the line shows its marks.
pub const MARK: u16 = 1 << 8;
/// A link's `](url)`.
pub const URL: u16 = 1 << 9;
/// A footnote mark, `[^1]`.
pub const FOOTNOTE: u16 = 1 << 10;
/// A citation, `[@key, p. 4]`.
pub const CITE: u16 = 1 << 11;
/// A misspelled word (set by the spell checker, not the parse).
pub const SPELL: u16 = 1 << 12;

/// A run of a line with one set of styles.
#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub range: Range<usize>,
    pub flags: u16,
}

/// Styled text with its opening and closing marks: `**x**` is outer 0..5, open 2, close 2.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub outer: Range<usize>,
    pub open: usize,
    pub close: usize,
    pub flags: u16,
}

/// Parses `range` of `s` into contiguous styled runs, and the styled spans in it.
pub fn inline(s: &str, range: Range<usize>) -> (Vec<Seg>, Vec<Span>) {
    let mut p = Inline {
        s: s.as_bytes(),
        segs: Vec::new(),
        spans: Vec::new(),
    };
    p.scan(range, 0);
    (p.segs, p.spans)
}

struct Inline<'a> {
    s: &'a [u8],
    segs: Vec<Seg>,
    spans: Vec<Span>,
}

fn space(b: Option<&u8>) -> bool {
    b.is_none_or(|b| b.is_ascii_whitespace())
}

fn word(b: Option<&u8>) -> bool {
    b.is_some_and(|&b| b.is_ascii_alphanumeric() || b >= 0x80)
}

impl Inline<'_> {
    fn push(&mut self, range: Range<usize>, flags: u16) {
        if range.is_empty() {
            return;
        }
        match self.segs.last_mut() {
            Some(last) if last.flags == flags && last.range.end == range.start => {
                last.range.end = range.end
            }
            _ => self.segs.push(Seg { range, flags }),
        }
    }

    fn run(&self, i: usize, end: usize) -> usize {
        self.s[i..end]
            .iter()
            .take_while(|&&b| b == self.s[i])
            .count()
    }

    /// The end of the code span opening at i, if it closes before end.
    fn code_end(&self, i: usize, end: usize) -> Option<usize> {
        let n = self.run(i, end);
        let mut j = i + n;
        while j < end {
            if self.s[j] == b'`' {
                let m = self.run(j, end);
                if m == n {
                    return Some(j + m);
                }
                j += m;
            } else {
                j += 1;
            }
        }
        None
    }

    fn scan(&mut self, range: Range<usize>, flags: u16) {
        let (mut i, end) = (range.start, range.end);
        let mut plain = i;
        while i < end {
            match self.construct(i, end, flags, plain) {
                Some(next) => {
                    i = next;
                    plain = next;
                }
                None => i += 1,
            }
        }
        self.push(plain..end, flags);
    }

    /// Parses the construct at i, if any, after flushing plain..i; returns where it ends.
    fn construct(&mut self, i: usize, end: usize, flags: u16, plain: usize) -> Option<usize> {
        let s = self.s;
        let c = s[i];
        let prev = i.checked_sub(1).and_then(|p| s.get(p));
        match c {
            b'\\' if i + 1 < end && s[i + 1].is_ascii_punctuation() => {
                self.push(plain..i, flags);
                self.push(i..i + 1, flags | MARK);
                self.push(i + 1..i + 2, flags);
                Some(i + 2)
            }
            b'`' => {
                let close = self.code_end(i, end)?;
                let n = self.run(i, end);
                self.push(plain..i, flags);
                let f = flags | CODE;
                self.push(i..i + n, f | MARK);
                self.push(i + n..close - n, f);
                self.push(close - n..close, f | MARK);
                self.spans.push(Span {
                    outer: i..close,
                    open: n,
                    close: n,
                    flags: CODE,
                });
                Some(close)
            }
            // `$$…$$`, or `$…$` whose content doesn't start or end with a space and whose
            // closing `$` isn't followed by a digit ("costs $5 or $10" stays text).
            b'$' => {
                let open = if s.get(i + 1) == Some(&b'$') { 2 } else { 1 };
                if open == 1 && space(s.get(i + 1)) {
                    return None;
                }
                let mut j = i + open;
                let close = loop {
                    if j >= end {
                        return None;
                    }
                    match s[j] {
                        b'\\' => j += 2,
                        b'$' if open == 2 => {
                            if j + 1 < end && s[j + 1] == b'$' {
                                break j;
                            }
                            j += 1;
                        }
                        b'$' => {
                            if space(s.get(j - 1)) || s.get(j + 1).is_some_and(u8::is_ascii_digit) {
                                return None;
                            }
                            break j;
                        }
                        _ => j += 1,
                    }
                };
                self.push(plain..i, flags);
                self.push(i..close + open, flags | MATH);
                Some(close + open)
            }
            b'[' if s[i + 1..end].starts_with(b"@") || s[i + 1..end].starts_with(b"-@") => {
                let j = i + s[i..end].iter().position(|&b| b == b']')?;
                if s.get(j + 1) == Some(&b'(') {
                    return self.link(i, end, flags, plain);
                }
                // `[` and `]` bound it, so it's whole characters.
                if !is_citation(std::str::from_utf8(&s[i..=j]).ok()?) {
                    return None;
                }
                self.push(plain..i, flags);
                self.push(i..j + 1, flags | CITE);
                Some(j + 1)
            }
            b'[' | b'!' => self.link(i, end, flags, plain),
            b'@' if !word(prev) && !matches!(prev, Some(b'_' | b'/')) => {
                let rest = &s[i + 1..end];
                let colon = rest.iter().position(|&b| b == b':');
                if !colon.is_some_and(|c| {
                    matches!(&rest[..c], b"fig" | b"tbl" | b"eq" | b"sec" | b"lst")
                }) {
                    // `@` starts at a character, and `end` ends one.
                    let j = i + narrative_len(std::str::from_utf8(&s[i..end]).ok()?)?;
                    self.push(plain..i, flags);
                    self.push(i..j, flags | CITE);
                    return Some(j);
                }
                let colon = colon?;
                let n = rest[colon + 1..]
                    .iter()
                    .take_while(|&&b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                    .count();
                if n == 0 {
                    return None;
                }
                let j = i + 1 + colon + 1 + n;
                self.push(plain..i, flags);
                self.push(i..j, flags | REF);
                Some(j)
            }
            b'*' | b'_' | b'~' | b'=' => self.emphasis(i, end, flags, plain),
            _ => None,
        }
    }

    fn link(&mut self, i: usize, end: usize, flags: u16, plain: usize) -> Option<usize> {
        let s = self.s;
        let open = if s[i] == b'!' { 2 } else { 1 };
        if s.get(i + open - 1) != Some(&b'[') {
            return None;
        }
        if open == 1 && s.get(i + 1) == Some(&b'^') {
            let j = i + s[i..end].iter().position(|&b| b == b']')?;
            self.push(plain..i, flags);
            self.push(i..j + 1, flags | FOOTNOTE);
            return Some(j + 1);
        }
        let mut depth = 0;
        let close = (i + open..end).find(|&j| {
            match s[j] {
                b'[' => depth += 1,
                b']' if depth == 0 => return true,
                b']' => depth -= 1,
                _ => {}
            }
            false
        })?;
        if s.get(close + 1) != Some(&b'(') {
            return None;
        }
        let paren = close + 2 + s[close + 2..end].iter().position(|&b| b == b')')?;
        self.push(plain..i, flags);
        self.push(i..i + open, flags | LINK | MARK);
        self.scan(i + open..close, flags | LINK);
        self.push(close..close + 2, flags | LINK | MARK);
        self.push(close + 2..paren, flags | URL | MARK);
        self.push(paren..paren + 1, flags | LINK | MARK);
        self.spans.push(Span {
            outer: i..paren + 1,
            open,
            close: paren + 1 - close,
            flags: LINK,
        });
        Some(paren + 1)
    }

    fn emphasis(&mut self, i: usize, end: usize, flags: u16, plain: usize) -> Option<usize> {
        let s = self.s;
        let c = s[i];
        let n = self.run(i, end);
        let style = match (c, n) {
            (b'~', 2) => STRIKE,
            (b'=', 2) => HIGHLIGHT,
            (b'*' | b'_', 1) => ITALIC,
            (b'*' | b'_', 2) => BOLD,
            (b'*' | b'_', 3) => BOLD | ITALIC,
            _ => return None,
        };
        let prev = i.checked_sub(1).and_then(|p| s.get(p));
        if space(s.get(i + n)) || (c == b'_' && word(prev)) {
            return None;
        }
        let mut j = i + n;
        let close = loop {
            if j >= end {
                return None;
            }
            if s[j] == b'`' {
                j = self.code_end(j, end).unwrap_or(j + self.run(j, end));
            } else if s[j] == c {
                let m = self.run(j, end);
                if m == n && j > i + n && !space(s.get(j - 1)) && !(c == b'_' && word(s.get(j + m)))
                {
                    break j;
                }
                j += m;
            } else {
                j += 1;
            }
        };
        let f = flags | style;
        self.push(plain..i, flags);
        self.push(i..i + n, f | MARK);
        self.scan(i + n..close, f);
        self.push(close..close + n, f | MARK);
        self.spans.push(Span {
            outer: i..close + n,
            open: n,
            close: n,
            flags: style,
        });
        Some(close + n)
    }
}

const KEY: &str = r"[\p{L}\p{N}_](?:[\p{L}\p{N}_]|[:.#$%&\-+?<>~/][\p{L}\p{N}_])*";

fn ref_label(key: &str) -> bool {
    ["fig:", "tbl:", "eq:"].iter().any(|p| key.starts_with(p))
}

/// Whether `[…]` is a citation as the document reads it: Pandoc keys (`[@a, p. 4; -@b]`),
/// none a cross-reference's label (`[@fig:a]`).
pub(crate) fn is_citation(s: &str) -> bool {
    static CITE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"^\[(-?@{KEY}[^\[\]@;]*(?:;\s*-?@{KEY}[^\[\]@;]*)*)\]$"
        ))
        .unwrap()
    });
    CITE.is_match(s)
        && s[1..s.len() - 1]
            .split(';')
            .all(|item| !ref_label(item.trim_start().trim_start_matches(['-', '@'])))
}

/// The length of the citation in the text that `s` starts with, `@key` or `@key [p. 4]` (one
/// that reads "Lee (2019, p. 4)"), as the document reads it; none for a cross-reference.
pub(crate) fn narrative_len(s: &str) -> Option<usize> {
    static CITE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!(r"^@({KEY})(?: ?\[[^\[\]@]*\])?")).unwrap());
    let m = CITE.captures(s)?;
    (!ref_label(&m[1])).then(|| m[0].len())
}

/// Where an ATX heading's text ends: before its closing `#`s and the space before them.
pub fn heading_end(line: &str) -> usize {
    let Some((_, pre)) = heading(line) else {
        return line.len();
    };
    let t = line.trim_end_matches([' ', '\t']);
    let body = t.trim_end_matches('#');
    if body.len() <= pre {
        pre.min(line.len())
    } else if body.len() == t.len() || !body.ends_with([' ', '\t']) {
        line.len()
    } else {
        body.trim_end_matches([' ', '\t']).len()
    }
}

/// A line internal/doc reads as a page break.
pub fn is_page_break(line: &str) -> bool {
    matches!(line.trim(), "\\pagebreak" | "\\newpage")
}

/// Where a line's text starts after its block markup (heading #s, quote marks, list marker).
pub fn prefix_len(line: &str, kind: Kind) -> usize {
    match kind {
        Kind::Heading(_) => heading(line).map_or(0, |h| h.1),
        // A bullet in a quote is drawn as one; a number shows.
        Kind::Quote => {
            let q = quote_prefix(line);
            q + list_item(&line[q..])
                .filter(|i| i.number.is_none())
                .map_or(0, |i| i.content)
        }
        Kind::Bullet | Kind::Ordered => list_item(line).map_or(0, |l| l.content),
        _ => 0,
    }
}

/// What Enter does at byte `col` of `line`: replace `range` (line-relative) with `insert`.
/// Continues a list or quote; on an empty item it ends the list instead.
pub fn newline(line: &str, kind: Kind, col: usize) -> (Range<usize>, String) {
    let quote = quote_prefix(line);
    let after = &line[quote..];
    let item = list_item(after);
    let content = quote + item.as_ref().map_or(0, |l| l.content);
    let markup = quote > 0 || item.is_some();
    if markup && line[content..].trim().is_empty() && col >= content {
        // An empty item or quote line: take its markup off rather than continue it.
        let keep = item.as_ref().filter(|_| quote > 0).map_or(0, |_| quote);
        return (keep..line.len(), String::new());
    }
    let mut insert = String::from("\n");
    if col >= quote {
        insert.push_str(&line[..quote]);
    }
    if let Some(item) = item.filter(|_| col >= content) {
        insert.push_str(&after[..item.indent]);
        match item.number {
            Some(n) => insert.push_str(&format!("{}{}", n + 1, item.delim as char)),
            None => insert.push(item.delim as char),
        }
        insert.push(' ');
    } else if kind == Kind::Code {
        insert.push_str(&line[..line.len() - line.trim_start().len()]);
    }
    (col..col, insert)
}

/// The spaces one Tab nests a line by: a list item's marker width, else two.
pub fn indent_unit(line: &str) -> usize {
    list_item(line).map_or(2, |l| (l.marker.len() + 1).max(2))
}

/// The front matter's title, author and date.
pub fn meta_fields(lines: &[&str]) -> (String, String, String) {
    let get = |key: &str| {
        lines
            .iter()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
            .map(|v| v.trim().trim_matches(['"', '\'']).to_string())
            .unwrap_or_default()
    };
    (get("title"), get("author"), get("date"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visible(s: &str) -> String {
        let (segs, _) = inline(s, 0..s.len());
        segs.iter()
            .filter(|g| g.flags & MARK == 0)
            .map(|g| &s[g.range.clone()])
            .collect()
    }

    #[test]
    fn hides_inline_marks() {
        assert_eq!(
            visible("**Bold**, _italic_, ~~strike~~ and `code`."),
            "Bold, italic, strike and code."
        );
        assert_eq!(
            visible("See [the guide](https://x.y/z) and ==this==."),
            "See the guide and this."
        );
        assert_eq!(visible("*a **b** c*"), "a b c");
        // Not marks: intraword underscores, unclosed runs, prices, escapes.
        assert_eq!(
            visible("snake_case_name and *open"),
            "snake_case_name and *open"
        );
        assert_eq!(visible("costs $5 or $10"), "costs $5 or $10");
        assert_eq!(visible(r"a \*literal\* star"), "a *literal* star");
        // Code spans are literal inside.
        assert_eq!(visible("`**x**`"), "**x**");
    }

    #[test]
    fn styles_nest() {
        let s = "**b _i_**";
        let (segs, spans) = inline(s, 0..s.len());
        let i = segs.iter().find(|g| &s[g.range.clone()] == "i").unwrap();
        assert_eq!(i.flags, BOLD | ITALIC);
        assert_eq!(
            spans.iter().map(|x| x.outer.clone()).collect::<Vec<_>>(),
            [4..7, 0..s.len()]
        );
        let s = "see @fig:peanut. $x^2$";
        let (segs, _) = inline(s, 0..s.len());
        assert_eq!(
            segs.iter()
                .filter(|g| g.flags != 0)
                .map(|g| &s[g.range.clone()])
                .collect::<Vec<_>>(),
            ["@fig:peanut", "$x^2$"]
        );
    }

    #[test]
    fn line_kinds() {
        let doc = "---\ntitle: x\n---\n# H\n\n- a\n  1. b\n> q\n```rust\n# not heading\n```\n$$\nx\n$$\n---\n![c](p.png){width=50%}\n| t |";
        let lines: Vec<&str> = doc.split('\n').collect();
        use Kind::*;
        assert_eq!(
            kinds(&lines),
            [
                Meta,
                Meta,
                Meta,
                Heading(1),
                Blank,
                Bullet,
                Ordered,
                Quote,
                Fence,
                Code,
                Fence,
                MathFence,
                Math,
                MathFence,
                Rule,
                Image,
                Table
            ]
        );
        assert_eq!(
            image_line("![c](p.png){width=50%}"),
            Some((2..3, 5..10, Some(0.5)))
        );
    }

    fn flagged(s: &str, flag: u16) -> Vec<&str> {
        let (segs, _) = inline(s, 0..s.len());
        segs.iter()
            .filter(|g| g.flags & flag != 0)
            .map(|g| &s[g.range.clone()])
            .collect()
    }

    #[test]
    fn math_citations_and_closing_marks() {
        assert_eq!(flagged("a $$x y$$ b", MATH), ["$$x y$$"]);
        // A closing `$` after a space closes nothing, so the next `$` opens.
        assert_eq!(flagged("$a $b$", MATH), ["$b$"]);
        // A cross-reference's label isn't a citation key.
        assert_eq!(
            flagged("See [@smith, p. 4] and [@fig:a].", CITE),
            ["[@smith, p. 4]"]
        );
        assert_eq!(
            flagged("@smith [p. 4] said, @lee. [-@kim] a@b.org @fig:a", CITE),
            ["@smith [p. 4]", "@lee", "[-@kim]"]
        );
        assert_eq!(flagged("[@fig:a]", REF), ["@fig:a"]);
        assert_eq!(heading_end("## Title ##"), 8);
        assert_eq!(heading_end("# C#"), 4);
        assert_eq!(heading_end("## ##"), 3);
        assert_eq!(prefix_len("> - item", Kind::Quote), 4);
        assert_eq!(prefix_len("> 1. item", Kind::Quote), 2);
    }

    #[test]
    fn picture_paths() {
        let path = |l: &str| image_line(l).map(|(_, p, _)| image_src(&l[p]).into_owned());
        assert_eq!(
            path("![x](<my picture.png>){#fig:a}").as_deref(),
            Some("my picture.png")
        );
        assert_eq!(
            path("![x](shot(1).png \"A title\")").as_deref(),
            Some("shot(1).png")
        );
        // As the document reads them (the original's "image sources" test).
        assert_eq!(path("![x](R&amp;D\\_1.png)").as_deref(), Some("R&D_1.png"));
        assert_eq!(
            path("![x](<a&#38;b&#x26;c &#38;amp; &#0065; &foo;.png>)").as_deref(),
            Some("a&b&c & 5 &foo;.png")
        );
    }

    #[test]
    fn enter_continues_lists_and_quotes() {
        let nl = |line: &str, kind| newline(line, kind, line.len());
        assert_eq!(nl("- item", Kind::Bullet), (6..6, "\n- ".into()));
        assert_eq!(nl("  * nested", Kind::Bullet), (10..10, "\n  * ".into()));
        assert_eq!(nl("9. nine", Kind::Ordered), (7..7, "\n10. ".into()));
        assert_eq!(nl("> quoted", Kind::Quote), (8..8, "\n> ".into()));
        assert_eq!(nl("> - in quote", Kind::Quote), (12..12, "\n> - ".into()));
        // An empty item ends the list; plain text just breaks.
        assert_eq!(nl("- ", Kind::Bullet), (0..2, String::new()));
        assert_eq!(nl("> - ", Kind::Quote), (2..4, String::new()));
        assert_eq!(nl("text", Kind::Para), (4..4, "\n".into()));
        // Splitting an item before its text doesn't duplicate the marker.
        assert_eq!(newline("- item", Kind::Bullet, 0), (0..0, "\n".into()));
    }
}
