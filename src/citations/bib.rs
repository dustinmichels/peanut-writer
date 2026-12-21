//! Reads, edits and merges BibLaTeX files: the `Name.bib` a document keeps its cited sources in
//! (a port of the original's internal/bib). Delimiters are ASCII, so byte offsets are char
//! boundaries.

use std::collections::{HashMap, HashSet};

/// One `@type{key, …}` entry, as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: String,
    pub text: String,
}

/// `src`'s entries in order. `@comment`, `@string` and `@preamble` aren't entries; text between
/// entries is skipped.
pub fn entries(src: &str) -> Vec<Entry> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(at) = src[i..].find('@') {
        let start = i + at;
        let Some(open) = src[start..].find(['{', '(']).map(|o| start + o) else {
            break;
        };
        let typ = src[start + 1..open].trim().to_lowercase();
        if typ.is_empty() || typ.contains([' ', '\t', '\n', '@']) {
            i = start + 1;
            continue;
        }
        let close = closing(b, open);
        i = close.map_or(src.len(), |j| j + 1);
        if matches!(typ.as_str(), "comment" | "string" | "preamble") {
            continue;
        }
        let body = &src[open + 1..close.unwrap_or(src.len())];
        let key = body.split(',').next().unwrap_or_default().trim();
        if !key.is_empty() {
            out.push(Entry {
                key: key.to_string(),
                text: src[start..i].trim().to_string(),
            });
        }
    }
    out
}

/// The matching bracket's byte offset. An unfinished entry may end in a multibyte character.
fn closing(src: &[u8], open: usize) -> Option<usize> {
    let want = if src[open] == b'(' { b')' } else { b'}' };
    let (mut depth, mut quoted) = (0, false);
    let mut j = open + 1;
    while j < src.len() {
        match src[j] {
            b'\\' => j += 1,
            b'{' => depth += 1,
            b'}' if depth > 0 => depth -= 1,
            b'"' if want == b')' && depth == 0 => quoted = !quoted,
            c if c == want && depth == 0 && !quoted => return Some(j),
            _ => {}
        }
        j += 1;
    }
    None
}

/// The keys of `src`'s entries.
pub fn keys(src: &str) -> HashSet<String> {
    entries(src).into_iter().map(|e| e.key).collect()
}

/// `old` with the entries of `add` in place of those of the same key, and `add`'s others after
/// them; only entries whose key is in `keep` are kept (all of them when `keep` is None).
pub fn merge(old: &str, add: &str, keep: Option<&HashSet<String>>) -> String {
    let mut fresh: HashMap<String, String> = HashMap::new();
    let mut order = Vec::new();
    for e in entries(add) {
        if !fresh.contains_key(&e.key) {
            order.push(e.key.clone());
        }
        fresh.insert(e.key, e.text);
    }
    let mut out = String::new();
    let mut seen = HashSet::new();
    let mut write = |key: &str, text: &str| {
        if seen.contains(key) || keep.is_some_and(|k| !k.contains(key)) {
            return;
        }
        seen.insert(key.to_string());
        out.push_str(text);
        out.push_str("\n\n");
    };
    for e in entries(old) {
        write(&e.key, fresh.get(&e.key).unwrap_or(&e.text));
    }
    for k in &order {
        write(k, &fresh[k]);
    }
    if out.ends_with('\n') {
        out.pop();
    }
    out
}

/// One `name = value` of an entry. `value` is the text inside its braces or quotes; `raw`, when
/// set, is the value as written (a number, a macro, a `#` concatenation), written back as it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub name: String,
    pub value: String,
    pub raw: String,
}

impl Field {
    pub fn new(name: &str, value: &str) -> Field {
        Field {
            name: name.into(),
            value: value.into(),
            raw: String::new(),
        }
    }

    /// The value as the dialog shows it: inside its braces, or as written.
    pub fn get(&self) -> &str {
        if self.raw.is_empty() {
            &self.value
        } else {
            &self.raw
        }
    }
}

/// `e`'s type (lower case) and its fields in order.
pub fn fields(e: &Entry) -> (String, Vec<Field>) {
    let src = e.text.as_str();
    let Some(open) = src.find(['{', '(']) else {
        return (String::new(), Vec::new());
    };
    let typ = src[..open].trim_start_matches('@').trim().to_lowercase();
    let end = closing(src.as_bytes(), open).unwrap_or(src.len());
    let body = &src[open + 1..end];
    let bb = body.as_bytes();
    let Some(comma) = body.find(',') else {
        return (typ, Vec::new());
    };
    let mut out = Vec::new();
    let mut i = comma + 1;
    while i < body.len() {
        let Some(eq) = body[i..].find('=') else {
            break;
        };
        let name = body[i..i + eq].trim_matches(',').trim().to_lowercase();
        let start = i + eq + 1;
        let mut j = start;
        // The value runs to the next comma outside braces and quotes.
        let (mut depth, mut quoted) = (0, false);
        while j < bb.len() {
            match bb[j] {
                b'\\' => j += 1,
                b'{' => depth += 1,
                b'}' if depth > 0 => depth -= 1,
                b'"' if depth == 0 => quoted = !quoted,
                b',' if depth == 0 && !quoted => break,
                _ => {}
            }
            j += 1;
        }
        let j = j.min(body.len());
        let raw = body[start..j].trim();
        i = j + 1;
        if name.is_empty() {
            continue;
        }
        out.push(match delimited(raw) {
            Some(v) => Field::new(&name, v),
            None => Field {
                name,
                value: String::new(),
                raw: raw.to_string(),
            },
        });
    }
    (typ, out)
}

/// The text inside `raw`'s one pair of braces or quotes.
fn delimited(raw: &str) -> Option<&str> {
    let b = raw.as_bytes();
    if b.len() < 2 {
        return None;
    }
    if b[0] == b'{' && closing(b, 0) == Some(b.len() - 1) {
        return Some(&raw[1..raw.len() - 1]);
    }
    raw.strip_prefix('"')?
        .strip_suffix('"')
        .filter(|s| !s.contains('"'))
}

/// An entry of type `typ` and `key`, its fields' values in braces.
pub fn format(typ: &str, key: &str, fields: &[Field]) -> String {
    let mut s = format!("@{typ}{{{key},\n");
    for f in fields {
        if f.raw.is_empty() {
            s.push_str(&format!("  {} = {{{}}},\n", f.name, f.value));
        } else {
            s.push_str(&format!("  {} = {},\n", f.name, f.raw));
        }
    }
    s.push('}');
    s
}

/// Whether `s`'s braces pair up, as a value in braces needs.
pub fn balanced(s: &str) -> bool {
    let b = s.as_bytes();
    let mut depth = 0i32;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
        i += 1;
    }
    // A trailing unpaired backslash would escape the field's closing brace.
    depth == 0 && i == b.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_skip_comments_and_keep_text() {
        let src = "% a comment\n@comment{x}\n@string{n = \"N\"}\n@article{a, title = {T {x}}}\nnot @ entry\n@book(b, title = \"B\")";
        let es = entries(src);
        assert_eq!(
            es.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(es[0].text, "@article{a, title = {T {x}}}");
        let (typ, fs) = fields(&es[1]);
        assert_eq!(typ, "book");
        assert_eq!(fs, [Field::new("title", "B")]);
    }

    #[test]
    fn quoted_parentheses_do_not_end_the_entry() {
        let es = entries("@book(k, title=\"A (short) story\", year=2024)");
        let (_, fs) = fields(&es[0]);
        assert_eq!(fs[0].get(), "A (short) story");
        assert_eq!(fs[1].get(), "2024");
    }

    #[test]
    fn unfinished_unicode_fields_keep_the_last_character() {
        for raw in ["café", "{café", "東京"] {
            let es = entries(&format!("@book{{k, title={raw}"));
            assert_eq!(fields(&es[0]).1[0].get(), raw);
        }
        assert!(!balanced("trailing\\"));
        assert!(balanced("escaped\\\\"));
    }

    #[test]
    fn merge_replaces_and_keeps() {
        let old = "@a{x, t={1}}\n\n@a{y, t={2}}";
        let got = merge(old, "@a{y, t={3}}\n@a{z, t={4}}", None);
        assert_eq!(got, "@a{x, t={1}}\n\n@a{y, t={3}}\n\n@a{z, t={4}}\n");
        let keep: HashSet<String> = ["z".to_string()].into();
        assert_eq!(merge(&got, "", Some(&keep)), "@a{z, t={4}}\n");
    }

    #[test]
    fn round_trip() {
        let e =
            &entries("@article{k, title = {On {DNA}, and}, year = 2020, month = may # \"x\"}")[0];
        let (typ, fs) = fields(e);
        let out = format(&typ, &e.key, &fs);
        assert_eq!(
            out,
            "@article{k,\n  title = {On {DNA}, and},\n  year = 2020,\n  month = may # \"x\",\n}"
        );
        assert_eq!(fields(&entries(&out)[0]), (typ, fs));
        assert!(balanced("a {b} \\{"));
        assert!(!balanced("}{"));
    }
}
