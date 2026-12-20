//! What the document holds beyond its lines: the blocks drawn as widgets, the numbered
//! figures, tables and equations, footnotes, and attribute lists.

use crate::markdown::{self as md, Kind};
use std::collections::HashMap;
use std::ops::Range;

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
                let mut e = l + 1;
                while e < n && kinds[e] == Kind::Image {
                    e += 1;
                }
                let caption = caption_line(e, "Figure:");
                if caption {
                    (Block::Grid { caption }, e + 1)
                } else if e - l > 1 {
                    (Block::Grid { caption }, e)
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

/// The figures, tables and labelled equations, numbered in document order.
pub fn items(lines: &[&str], blocks: &[BlockSpan]) -> Vec<Item> {
    let (mut figs, mut tables, mut eqs) = (0, 0, 0);
    let mut out = Vec::new();
    for b in blocks {
        let first = lines[b.lines.start];
        let last = lines[b.lines.end - 1];
        let (kind, number, label, caption) = match &b.block {
            Block::Picture => {
                figs += 1;
                let cap = md::image_line(first).map_or("", |(c, _, _)| &first[c]);
                (ItemKind::Figure, figs, attr(first, "#"), cap.to_string())
            }
            Block::Grid { caption } => {
                figs += 1;
                let (label, cap) = if *caption {
                    let body = last.trim_start().trim_start_matches("Figure:");
                    let body = attrs_range(body).map_or(body, |r| &body[..r.start]);
                    (attr(last, "#"), body.trim().to_string())
                } else {
                    (None, String::new())
                };
                (ItemKind::Figure, figs, label, cap)
            }
            Block::Table { caption } => {
                tables += 1;
                let (label, cap) = if *caption {
                    let body = last.trim_start();
                    let body = body
                        .strip_prefix("Table:")
                        .or_else(|| body.strip_prefix(':'))
                        .unwrap_or(body);
                    let body = attrs_range(body).map_or(body, |r| &body[..r.start]);
                    (attr(last, "#"), body.trim().to_string())
                } else {
                    (None, String::new())
                };
                (ItemKind::Table, tables, label, cap)
            }
            Block::Math => {
                let Some(label) = attr(last, "#") else {
                    continue;
                };
                eqs += 1;
                (ItemKind::Equation, eqs, Some(label), math_tex(lines, b))
            }
            _ => continue,
        };
        out.push(Item {
            kind,
            number,
            label: label.unwrap_or("").to_string(),
            caption,
            lines: b.lines.clone(),
        });
    }
    out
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

/// The footnotes: marks and notes, numbered by first mark.
#[derive(Default, Debug)]
pub struct Notes {
    /// Each mark `[^x]`: its byte range and label.
    pub marks: Vec<(Range<usize>, String)>,
    /// Each note: its label, whole byte range (with its line break) and text.
    pub notes: Vec<Note>,
    pub numbers: HashMap<String, u32>,
}

#[derive(Debug)]
pub struct Note {
    pub label: String,
    pub range: Range<usize>,
    pub text: String,
}

impl Notes {
    pub fn note(&self, label: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.label == label)
    }
}

/// A footnote mark's or note head's label at the start of `s` (`[^x]`), and its length.
fn note_label(s: &str) -> Option<(&str, usize)> {
    let rest = s.strip_prefix("[^")?;
    let end = rest.find(']')?;
    let label = &rest[..end];
    (!label.is_empty() && !label.contains([' ', '[', '\t'])).then_some((label, end + 3))
}

/// The footnotes of a document, from its lines (with their starts) and kinds.
pub fn footnotes(lines: &[&str], starts: &[usize], kinds: &[Kind]) -> Notes {
    let mut out = Notes::default();
    let mut l = 0;
    while l < lines.len() {
        let line = lines[l];
        if matches!(kinds[l], Kind::Code | Kind::Fence | Kind::Math | Kind::Meta) {
            l += 1;
            continue;
        }
        let mut from = 0;
        if let Some((label, len)) = note_label(line)
            && line[len..].starts_with(':')
        {
            // The note: this line, and the indented ones after it.
            let mut e = l + 1;
            while e < lines.len()
                && (lines[e].starts_with("    ") || lines[e].starts_with('\t'))
                && !lines[e].trim().is_empty()
            {
                e += 1;
            }
            let end = starts[e - 1] + lines[e - 1].len() + usize::from(e < lines.len());
            let body: Vec<&str> = std::iter::once(&line[len + 1..])
                .chain(lines[l + 1..e].iter().copied())
                .map(str::trim)
                .collect();
            out.notes.push(Note {
                label: label.to_string(),
                range: starts[l]..end,
                text: body.join(" ").trim().to_string(),
            });
            from = len + 1;
        }
        let mut i = from;
        while let Some(p) = line[i..].find("[^") {
            let at = i + p;
            match note_label(&line[at..]) {
                Some((label, len)) => {
                    out.marks
                        .push((starts[l] + at..starts[l] + at + len, label.to_string()));
                    i = at + len;
                }
                None => i = at + 2,
            }
        }
        l += 1;
    }
    let defined: std::collections::HashSet<_> = out.notes.iter().map(|n| &n.label).collect();
    let mut n = 0;
    for (_, label) in &out.marks {
        if !out.numbers.contains_key(label) && defined.contains(label) {
            n += 1;
            out.numbers.insert(label.clone(), n);
        }
    }
    out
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
        let b = blocks(&lines, &kinds(&lines));
        let i = items(&lines, &b);
        (b, i)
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
        let lines: Vec<&str> = doc.split('\n').collect();
        let mut starts = vec![0];
        for l in &lines {
            starts.push(starts.last().unwrap() + l.len() + 1);
        }
        let n = footnotes(&lines, &starts, &kinds(&lines));
        assert_eq!(n.marks.len(), 4);
        assert_eq!(n.numbers.get("x"), Some(&1));
        assert_eq!(n.numbers.get("y"), Some(&2));
        assert_eq!(n.numbers.get("z"), None);
        assert_eq!(n.note("y").unwrap().text, "Why more");
        assert_eq!(
            &doc[n.note("y").unwrap().range.clone()],
            "[^y]: Why\n    more\n"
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
