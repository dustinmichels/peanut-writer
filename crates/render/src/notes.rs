//! Footnotes (adding, rewriting and renumbering them), links, and excerpts of the sentence
//! around a place in the text (a port of the original's lib/markdown/footnotes.ts and text.ts,
//! and the footnote and link commands of lib/editor/commands.ts).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::doc;
use crate::items::{self, Mark, Note, apply_edits, scan};

macro_rules! re {
    ($name:ident, $re:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).unwrap());
    };
}

re!(
    BLOCK_START,
    r"^\s{0,3}(?:[#>|]|[-*+]\s|\d+[.)]\s|```|~~~|\$\$|(?:[-*_]\s*){3,}$)"
);
re!(
    BLOCK_LEAD,
    r"^\s{0,3}(?:#{1,6}\s+|>\s?|[-*+]\s+|\d+[.)]\s+|\[\^[^\]\s]+\]:\s*)*"
);
re!(OWN_LINE, r"^\s{0,3}(?:#|\||```|~~~|\$\$)");
re!(STOP, r#"[.!?](?:["'”’)\]]|\[\^[^\]\s]+\])*"#);
re!(SPACES, r"\s+");
const EXCERPT_MAX: usize = 200;

/// The sentence holding a place in the text, on one line: its text before and after the place,
/// and where it starts and ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Excerpt {
    pub before: String,
    pub after: String,
    pub start: usize,
    pub end: usize,
}

/// The sentence holding `range` in `text`, within its paragraph (or table cell), cut short with
/// “…” when it runs long.
pub fn sentence_around(text: &str, range: Range<usize>) -> Excerpt {
    let (from, to) = (range.start, range.end);
    let line_start = |pos: usize| text[..pos].rfind('\n').map_or(0, |i| i + 1);
    let line_end = |pos: usize| text[pos..].find('\n').map_or(text.len(), |i| pos + i);
    let mut a = line_start(from);
    let mut b = line_end(to);
    if text[a..b].trim_start().starts_with('|') {
        a = text[..from].rfind('|').map_or(0, |i| i + 1);
        if let Some(i) = text[to..b].find('|') {
            b = to + i;
        }
    } else {
        let own = OWN_LINE.is_match(&text[a..b]);
        while !own && a > 0 && !BLOCK_START.is_match(&text[a..line_end(a)]) {
            let prev = line_start(a - 1);
            let line = &text[prev..a - 1];
            if line.trim().is_empty() || OWN_LINE.is_match(line) {
                break;
            }
            a = prev;
        }
        while !own && b < text.len() {
            let next = &text[b + 1..line_end(b + 1)];
            if next.trim().is_empty() || BLOCK_START.is_match(next) {
                break;
            }
            b = line_end(b + 1);
        }
        a += BLOCK_LEAD.find(&text[a..from]).map_or(0, |m| m.end());
    }
    // The stops around the mention; one it's part of (a footnote mark after a stop) ends the
    // sentence with it.
    let (mut start, mut end) = (a, b);
    for m in STOP.find_iter(&text[a..b]) {
        let stop = a + m.end();
        let rest = &text[stop..b];
        let trimmed = rest.trim_start();
        // Before what doesn't carry on in lower case (“e.g. this” goes on).
        let ends = trimmed.is_empty()
            || (trimmed.len() < rest.len()
                && !trimmed.chars().next().is_some_and(char::is_lowercase));
        if !ends {
            continue;
        }
        if stop <= from {
            start = stop;
        } else {
            end = stop.max(to);
            break;
        }
    }
    while start < from && text[start..].starts_with(char::is_whitespace) {
        start += text[start..].chars().next().unwrap().len_utf8();
    }
    let mut before = SPACES.replace_all(&text[start..from], " ").into_owned();
    let mut after = SPACES
        .replace_all(&text[to..end.max(to)], " ")
        .trim_end()
        .to_string();
    if before.chars().count() > EXCERPT_MAX {
        let cut = before
            .char_indices()
            .rev()
            .nth(EXCERPT_MAX - 1)
            .map_or(0, |(i, _)| i);
        let from_space = before[cut..].find(' ').map_or(cut, |i| cut + i + 1);
        before = format!("…{}", &before[from_space..]);
    }
    if after.chars().count() > EXCERPT_MAX {
        let cut = after
            .char_indices()
            .nth(EXCERPT_MAX)
            .map_or(after.len(), |(i, _)| i);
        let at = after[..cut].rfind(' ').unwrap_or(cut);
        after = format!("{}…", &after[..at]);
    }
    Excerpt {
        before,
        after,
        start,
        end,
    }
}

re!(PLAIN_IMAGE, r"!\[([^\]]*)\]\([^)]*\)");
re!(PLAIN_LINK, r"\[([^\]]*)\]\([^)]*\)");
re!(PLAIN_MARK, r"\[\^[^\]\s]+\]");
re!(PLAIN_MARKS, r"[*_`~]");
re!(PLAIN_HIGHLIGHT, r"==(\S(?:[^=]*\S)?)==");
re!(PLAIN_ESCAPE, r"\\(.)");

/// Markdown (a caption) as it reads, without marks, links' targets or footnote marks.
pub fn plain(s: &str) -> String {
    let s = PLAIN_IMAGE.replace_all(s, "$1");
    let s = PLAIN_LINK.replace_all(&s, "$1");
    let s = PLAIN_MARK.replace_all(&s, "");
    let s = PLAIN_MARKS.replace_all(&s, "");
    let s = PLAIN_HIGHLIGHT.replace_all(&s, "$1");
    PLAIN_ESCAPE.replace_all(&s, "$1").into_owned()
}

// --- Links --------------------------------------------------------------------------------

re!(LITERAL, r"`[^`]*`|\$\$[^$]*\$\$|\$[^$\s][^$]*\$");
re!(SCHEME, r"(?i)^[a-z]+:");

/// Markdown (text selected in the editor) as a link's text: its unescaped brackets escaped
/// outside code and math, and a backslash ending it doubled.
pub fn link_text(md: &str) -> String {
    let escape = |p: &str| {
        let mut out = String::new();
        let mut backslashes = 0;
        for c in p.chars() {
            if (c == '[' || c == ']') && backslashes % 2 == 0 {
                out.push('\\');
            }
            backslashes = if c == '\\' { backslashes + 1 } else { 0 };
            out.push(c);
        }
        out
    };
    let mut out = String::new();
    let mut last = 0;
    for m in LITERAL.find_iter(md) {
        out.push_str(&escape(&md[last..m.start()]));
        out.push_str(m.as_str());
        last = m.end();
    }
    out.push_str(&escape(&md[last..]));
    if out.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1 {
        out.push('\\');
    }
    out
}

/// A link to `address` (a bare one gets `https://`, or `mailto:` with an `@`) reading `text`
/// (Markdown; empty shows the address). None without an address.
pub fn link_markdown(address: &str, text: &str) -> Option<String> {
    let mut target = address.trim().to_string();
    if target.is_empty() {
        return None;
    }
    if !SCHEME.is_match(&target) {
        target = if target.contains('@') {
            format!("mailto:{target}")
        } else {
            format!("https://{target}")
        };
    }
    let label = if text.trim().is_empty() {
        target.clone()
    } else {
        text.trim().to_string()
    };
    Some(format!(
        "[{}](<{}>)",
        link_text(&label),
        target.replace('<', "\\<").replace('>', "\\>")
    ))
}

/// The link the Link dialog changes, or the selection it makes one of.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkAt {
    pub range: Range<usize>,
    /// Markdown, as written.
    pub text: String,
    pub url: String,
    pub is_link: bool,
}

/// The inline link holding `sel` in `text`, or else `sel` as text to make a link of (its URL
/// when it is one).
pub fn link_at(text: &str, sel: Range<usize>) -> LinkAt {
    use pulldown_cmark::{Event, LinkType, Options, Parser, Tag};
    let fm = doc::front_matter_end(text);
    let opts = Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES | Options::ENABLE_MATH;
    for (e, r) in Parser::new_ext(&text[fm..], opts).into_offset_iter() {
        let r = r.start + fm..r.end + fm;
        if let Event::Start(Tag::Link {
            link_type: LinkType::Inline,
            dest_url,
            ..
        }) = e
            && r.start <= sel.start
            && r.end >= sel.end
            && let Some(close) = text[r.clone()].rfind("](")
        {
            return LinkAt {
                text: text[r.start + 1..r.start + close].to_string(),
                url: dest_url.to_string(),
                range: r,
                is_link: true,
            };
        }
    }
    let t = text[sel.clone()].to_string();
    LinkAt {
        url: if t.starts_with("http://") || t.starts_with("https://") {
            t.clone()
        } else {
            String::new()
        },
        text: t,
        range: sel,
        is_link: false,
    }
}

// --- Footnotes ------------------------------------------------------------------------------

fn numeric(l: &str) -> bool {
    !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit())
}

/// `text` with numbered footnotes relabelled 1, 2, 3… in the order their marks come, then notes
/// nothing marks, then marks with no note; named ones (`[^source]`) stay.
pub fn renumber(text: &str) -> String {
    let s = scan(text);
    let noted: Vec<&str> = s.notes.iter().map(|n| n.label.as_str()).collect();
    let mut next: HashMap<&str, String> = HashMap::new();
    let order = s
        .marks
        .iter()
        .filter(|m| noted.contains(&m.label.as_str()))
        .map(|m| m.label.as_str())
        .chain(noted.iter().copied())
        .chain(s.marks.iter().map(|m| m.label.as_str()));
    for l in order {
        if numeric(l) && !next.contains_key(l) {
            let n = (next.len() + 1).to_string();
            next.insert(l, n);
        }
    }
    let mut edits = Vec::new();
    let mut relabel = |label: &str, from: usize| {
        if let Some(to) = next.get(label)
            && to != label
        {
            edits.push((from..from + label.len(), to.clone()));
        }
    };
    for m in &s.marks {
        relabel(&m.label, m.range.start + 2);
    }
    for n in &s.notes {
        relabel(&n.label, n.range.start + 2);
    }
    apply_edits(text, edits)
}

/// Text as a note's Markdown: lines after the first indented, to stay in the note.
fn note_body(text: &str) -> String {
    text.trim()
        .split('\n')
        .enumerate()
        .map(|(i, l)| {
            if i == 0 || l.trim().is_empty() {
                l.trim_end().to_string()
            } else {
                format!("    {}", l.trim_end())
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `text` with a note for `label` reading `note` (and its mark at `pos` when `mark`): after the
/// note of the nearest mark before `pos`, or before the first note, or at the end; then
/// renumbered. Also the offset after the new mark (else `pos`).
fn add_note(text: &str, label: &str, pos: usize, mark: bool, note: &str) -> (String, usize) {
    let s = scan(text);
    let head = format!("[^{label}]: {}", note_body(note));
    let body = doc::front_matter_end(text);
    let open = pos > 0 && pos == body && !text[..pos].ends_with('\n');
    let mark_text = format!("{}[^{label}]", if open { "\n" } else { "" });
    let after = s
        .marks
        .iter()
        .rfind(|m| {
            !m.in_note
                && m.range.end <= pos
                && m.label != label
                && s.notes.iter().any(|n| n.label == m.label)
        })
        .and_then(|m| s.notes.iter().find(|n| n.label == m.label));
    let (at, note_md) = if let Some(n) = after {
        (n.range.end, format!("\n\n{head}"))
    } else if let Some(n) = s.notes.first() {
        (n.range.start, format!("{head}\n\n"))
    } else {
        let gap = if text.ends_with("\n\n") {
            ""
        } else if text.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        (text.len(), format!("{gap}{head}"))
    };
    let mut edits = vec![(at..at, note_md)];
    if mark {
        edits.insert(0, (pos..pos, mark_text));
    }
    let added = apply_edits(text, edits);
    // Which mark is new: its place among the marks keeps through renumbering.
    let index = mark.then(|| s.marks.iter().filter(|m| m.range.start < pos).count());
    let out = renumber(&added);
    let cursor = match index {
        Some(i) => scan(&out).marks.get(i).map_or(pos, |m| m.range.end),
        None => pos,
    };
    (out, cursor)
}

/// `text` with a new numbered footnote reading `note`: its mark at `pos` (after the front
/// matter) and its note with the others, in order; then renumbered. Also the offset after the
/// mark.
pub fn insert_footnote(text: &str, pos: usize, note: &str) -> (String, usize) {
    let s = scan(text);
    let max = s
        .marks
        .iter()
        .map(|m| m.label.as_str())
        .chain(s.notes.iter().map(|n| n.label.as_str()))
        .filter(|l| numeric(l))
        .filter_map(|l| l.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    let pos = pos.max(doc::front_matter_end(text));
    add_note(text, &(max + 1).to_string(), pos, true, note)
}

/// `label`'s note as the footnote dialog edits it, its lines unindented; "" when there's none.
pub fn note_text(text: &str, label: &str) -> String {
    scan(text)
        .notes
        .iter()
        .find(|n| n.label == label)
        .map(|n| n.text.replace("\n    ", "\n").replace("\n\t", "\n"))
        .unwrap_or_default()
}

/// `text` with the note of `label`'s mark set to `note`: its note rewritten, or one added.
pub fn write_note(text: &str, label: &str, note: &str) -> String {
    let s = scan(text);
    if let Some(n) = s.notes.iter().find(|n| n.label == label) {
        return apply_edits(
            text,
            vec![(n.text_from..n.range.end.max(n.text_from), note_body(note))],
        );
    }
    let mark = s
        .marks
        .iter()
        .find(|m| m.label == label && !m.in_note)
        .or_else(|| s.marks.iter().find(|m| m.label == label));
    match mark {
        Some(m) => add_note(text, label, m.range.end, false, note).0,
        None => text.to_string(),
    }
}

/// A footnote as printed, for the All Notes list: its mark in its sentence, and its note.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteRow {
    pub mark: Mark,
    pub excerpt: Excerpt,
    /// None when the mark has no note.
    pub note: Option<Note>,
}

/// Each footnote mark outside notes, in order, beside its note.
pub fn notes_list(text: &str) -> Vec<NoteRow> {
    let items::Scan { marks, notes, .. } = scan(text);
    marks
        .into_iter()
        .filter(|m| !m.in_note)
        .map(|m| NoteRow {
            excerpt: sentence_around(text, m.range.clone()),
            note: notes.iter().find(|n| n.label == m.label).cloned(),
            mark: m,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_marks_and_notes() {
        let md =
            "A[^a] b[^2] `[^x]` \\[^y] c[^none].\n\n[^2]: Two\n    more.\n\n[^a]: Named[^2].\n";
        let s = scan(md);
        let marks: Vec<(&str, bool, u32)> = s
            .marks
            .iter()
            .map(|m| (m.label.as_str(), m.in_note, m.number))
            .collect();
        assert_eq!(
            marks,
            [
                ("a", false, 1),
                ("2", false, 2),
                ("none", false, 0),
                ("2", true, 0)
            ]
        );
        assert_eq!(s.notes.len(), 2);
        assert_eq!(s.notes[0].text, "Two\n    more.");
        assert_eq!(&md[s.notes[0].range.clone()], "[^2]: Two\n    more.");
        assert_eq!(note_text(md, "2"), "Two\nmore.");
    }

    #[test]
    fn inserts_and_renumbers_footnotes() {
        let md = "One[^1] two three[^2].\n\n[^1]: First.\n\n[^2]: Second.\n";
        let pos = md.find(" three").unwrap();
        let (out, cursor) = insert_footnote(md, pos, "New\nline");
        assert_eq!(
            out,
            "One[^1] two[^2] three[^3].\n\n[^1]: First.\n\n[^2]: New\n    line\n\n[^3]: Second.\n"
        );
        assert_eq!(&out[..cursor], "One[^1] two[^2]");
        // Into a document without notes, after its front matter.
        let (out, cursor) = insert_footnote("---\ntitle: x\n---\nText", 0, "Note");
        assert_eq!(out, "---\ntitle: x\n---\n[^1]Text\n\n[^1]: Note");
        assert_eq!(cursor, "---\ntitle: x\n---\n[^1]".len());
    }

    #[test]
    fn renumbers_in_mark_order() {
        let md = "a[^7] b[^src] c[^3]\n\n[^3]: three\n\n[^src]: s\n\n[^7]: seven\n\n[^9]: orphan\n";
        assert_eq!(
            renumber(md),
            "a[^1] b[^src] c[^2]\n\n[^2]: three\n\n[^src]: s\n\n[^1]: seven\n\n[^3]: orphan\n"
        );
    }

    #[test]
    fn writes_notes() {
        let md = "a[^1] b[^2]\n\n[^1]: old\n";
        assert_eq!(write_note(md, "1", "new"), "a[^1] b[^2]\n\n[^1]: new\n");
        assert_eq!(
            write_note(md, "2", "two"),
            "a[^1] b[^2]\n\n[^1]: old\n\n[^2]: two\n"
        );
    }

    #[test]
    fn lists_notes_beside_sentences() {
        let md = "Intro. The cat sat[^1]. Next one[^x].\n\n[^1]: A note.\n";
        let rows = notes_list(md);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].mark.number, 1);
        assert_eq!(rows[0].excerpt.before, "The cat sat");
        assert_eq!(rows[0].excerpt.after, ".");
        assert_eq!(rows[0].note.as_ref().unwrap().text, "A note.");
        assert!(rows[1].note.is_none());
        assert_eq!(rows[1].excerpt.before, "Next one");
    }

    #[test]
    fn sentences() {
        let md = "# Head\n\nFirst. See e.g. this @fig:a here! Last.\n";
        let at = md.find("@fig:a").unwrap();
        let e = sentence_around(md, at..at + 6);
        assert_eq!(
            (e.before.as_str(), e.after.as_str()),
            ("See e.g. this ", " here!")
        );
        let t = "| a | x @tbl:b y |\n";
        let at = t.find('@').unwrap();
        let e = sentence_around(t, at..at + 6);
        assert_eq!((e.before.as_str(), e.after.as_str()), ("x ", " y"));
    }

    #[test]
    fn links_and_plain_text() {
        assert_eq!(
            link_markdown("example.com", "").unwrap(),
            "[https://example.com](<https://example.com>)"
        );
        assert_eq!(
            link_markdown("a@b.c", "[x] `[y]`\\").unwrap(),
            "[\\[x\\] `[y]`\\\\](<mailto:a@b.c>)"
        );
        assert!(link_markdown("  ", "x").is_none());
        let md = "See [the *site*](<https://a.b/c d>) now";
        let at = link_at(md, 8..8);
        assert!(at.is_link);
        assert_eq!(
            (at.text.as_str(), at.url.as_str()),
            ("the *site*", "https://a.b/c d")
        );
        assert_eq!(&md[at.range], "[the *site*](<https://a.b/c d>)");
        let at = link_at(md, 0..3);
        assert_eq!((at.is_link, at.text.as_str()), (false, "See"));
        assert_eq!(plain("A *big* [cat](x)[^1] ==yes=="), "A big cat yes");
    }
}
