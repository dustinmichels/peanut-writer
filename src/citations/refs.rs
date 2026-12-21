//! A document's references as the citation manager shows and edits them (a port of the
//! original's internal/refs): the entries of its BibLaTeX file as `Reference`s, edited without
//! losing the fields they don't show, new ones keyed as Better BibTeX would, and imported from
//! BibTeX or RIS. It works on the file's text; reading and writing the file is the caller's.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use super::bib::{self, Field};

/// A source in a document's BibLaTeX file, as the citation dialog lists and edits it. Fields it
/// doesn't show are kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reference {
    pub key: String,
    /// BibLaTeX entry type: "article", "book"…
    pub ty: String,
    /// "Last, First" each.
    pub authors: Vec<String>,
    pub title: String,
    pub year: String,
    /// The journal or book it's in.
    pub container: String,
    /// Or institution.
    pub publisher: String,
    pub volume: String,
    pub issue: String,
    pub pages: String,
    pub doi: String,
    pub url: String,
    /// The Zotero library it was copied from; "" if entered by hand (read only).
    pub zotero: String,
    /// The file it links to, as written (read only).
    pub file: String,
}

/// The field that marks an entry copied from Zotero, naming the library.
pub const ZOTERO_FIELD: &str = "zotero-library";

const CITE_KEY: &str = r"[\p{L}\p{N}_](?:[\p{L}\p{N}_]|[:.#$%&\-+?<>~/][\p{L}\p{N}_])*";
static WHOLE_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^{CITE_KEY}$")).unwrap());
static REF_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:fig|tbl|eq):").unwrap());
static CITE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"\[(-?@{CITE_KEY}[^\[\]@;]*(?:;\s*-?@{CITE_KEY}[^\[\]@;]*)*)\]"
    ))
    .unwrap()
});
static ITEM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^(-?)@({CITE_KEY})")).unwrap());
static NARRATIVE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"@({CITE_KEY})(?: ?\[([^\[\]@]*)\])?")).unwrap());

/// Whether `s` can be a citation key (`[@s]`), as the document's parser reads them.
pub fn is_cite_key(s: &str) -> bool {
    WHOLE_KEY.is_match(s) && !REF_KEY.is_match(s)
}

/// A citation in a document's text: `[@a; -@b, p. 4]`, or `@a [p. 4]` in a sentence.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Citation {
    /// Byte offsets of the brackets (or of the `@` and the end).
    pub from: usize,
    pub to: usize,
    pub keys: Vec<String>,
    /// Each key's ("p. 4"), "" for none.
    pub locators: Vec<String>,
    /// Each key's `-`: the year only, "(2019)".
    pub year_only: Vec<bool>,
    /// In a sentence, `@a`: "Lee (2019)".
    pub narrative: bool,
}

/// The citations in `text`, in order.
pub fn citations(text: &str) -> Vec<Citation> {
    if !text.contains('@') {
        return Vec::new();
    }
    let mut out = Vec::new();
    'm: for m in CITE_RE.captures_iter(text) {
        let whole = m.get(0).unwrap();
        let mut c = Citation {
            from: whole.start(),
            to: whole.end(),
            ..Default::default()
        };
        for item in m[1].split(';').map(str::trim) {
            let Some(k) = ITEM_RE.captures(item) else {
                continue 'm;
            };
            let key = &k[2];
            if REF_KEY.is_match(key) {
                continue 'm;
            }
            let rest = item[k[0].len()..].trim_start();
            c.locators
                .push(rest.strip_prefix(',').unwrap_or(rest).trim_start().into());
            c.keys.push(key.into());
            c.year_only.push(!k[1].is_empty());
        }
        out.push(c);
    }
    let bracketed = out.len();
    for m in NARRATIVE_RE.captures_iter(text) {
        let whole = m.get(0).unwrap();
        // Not in a bracketed citation, a word (an email address), a URL or a cross-reference.
        let word = text[..whole.start()]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '/');
        if word
            || REF_KEY.is_match(&m[1])
            || out[..bracketed]
                .iter()
                .any(|c| c.from < whole.start() && whole.start() < c.to)
        {
            continue;
        }
        out.push(Citation {
            from: whole.start(),
            to: whole.end(),
            keys: vec![m[1].into()],
            locators: vec![m.get(2).map_or("", |l| l.as_str().trim()).into()],
            year_only: vec![false],
            narrative: true,
        });
    }
    out.sort_by_key(|c| c.from);
    out
}

/// A citation of `keys`, each with its locator ("p. 4") and whether it's the year only:
/// `[@a; -@b, p. 4]`.
pub fn citation_markdown(keys: &[String], locators: &[String], year_only: &[bool]) -> String {
    let items: Vec<String> = keys
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let dash = if year_only.get(i) == Some(&true) {
                "-"
            } else {
                ""
            };
            match locators.get(i).map(|l| l.trim()) {
                Some(l) if !l.is_empty() => format!("{dash}@{k}, {l}"),
                _ => format!("{dash}@{k}"),
            }
        })
        .collect();
    format!("[{}]", items.join("; "))
}

/// A citation of `key` in a sentence: `@a`, or `@a [p. 4]`.
pub fn narrative_markdown(key: &str, locator: &str) -> String {
    match locator.trim() {
        "" => format!("@{key}"),
        l => format!("@{key} [{l}]"),
    }
}

/// How many times `text` cites each key.
pub fn cite_counts(text: &str) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    for c in citations(text) {
        for k in c.keys {
            *m.entry(k).or_default() += 1;
        }
    }
    m
}

/// The citation at byte offset `at` (inside or at its brackets), to change it.
pub fn citation_at(text: &str, at: usize) -> Option<Citation> {
    citations(text)
        .into_iter()
        .find(|c| c.from <= at && at <= c.to)
}

/// Where the next citation of `key` after byte offset `after` starts, round to the first from
/// the last; None if `text` doesn't cite it.
pub fn next_citation(text: &str, key: &str, after: usize) -> Option<usize> {
    let at: Vec<usize> = citations(text)
        .into_iter()
        .filter(|c| c.keys.iter().any(|k| k == key))
        .map(|c| c.from)
        .collect();
    at.iter().find(|&&f| f > after).or(at.first()).copied()
}

/// The text to insert at byte offset `at` of `text` for `citation`: with a space before it
/// unless one (or an opening parenthesis) is there.
pub fn spaced_citation(text: &str, at: usize, citation: &str) -> String {
    match text[..at].chars().next_back() {
        Some(c) if !c.is_whitespace() && c != '(' => format!(" {citation}"),
        _ => citation.to_string(),
    }
}

/// The range to delete to remove citation `c`: with the space before it when it ends a sentence
/// or clause ("as shown [@a]." reads "as shown.").
pub fn removal_range(text: &str, c: &Citation) -> std::ops::Range<usize> {
    let spaced = text[..c.from].ends_with(' ')
        && text[c.to..]
            .chars()
            .next()
            .is_none_or(|n| n.is_whitespace() || ".,;:!?)".contains(n));
    if spaced {
        c.from - 1..c.to
    } else {
        c.from..c.to
    }
}

/// The first path of a `file` field: Better BibTeX writes paths separated by `;`, JabRef and
/// Mendeley `description:path:type` each.
fn first_file(v: &str) -> String {
    let p = v.split(';').next().unwrap_or_default();
    let parts: Vec<&str> = p.split(':').collect();
    let p = if parts.len() == 3 { parts[1] } else { p };
    p.trim().to_string()
}

/// One of Reference's fields: the BibLaTeX fields it's read from, the first present first, and
/// the one it's written to when none is.
struct Slot {
    names: &'static [&'static str],
    write: fn(&str) -> &'static str,
    get: fn(&mut Reference) -> &mut String,
}

const SLOTS: &[Slot] = &[
    Slot {
        names: &["title"],
        write: |_| "title",
        get: |r| &mut r.title,
    },
    Slot {
        names: &["date", "year"],
        write: |_| "date",
        get: |r| &mut r.year,
    },
    Slot {
        names: &["journaltitle", "journal", "booktitle", "maintitle"],
        write: |t| {
            if t == "article" {
                "journaltitle"
            } else {
                "booktitle"
            }
        },
        get: |r| &mut r.container,
    },
    Slot {
        names: &["publisher", "institution", "school", "organization"],
        write: |t| {
            if t == "report" || t == "thesis" {
                "institution"
            } else {
                "publisher"
            }
        },
        get: |r| &mut r.publisher,
    },
    Slot {
        names: &["volume"],
        write: |_| "volume",
        get: |r| &mut r.volume,
    },
    Slot {
        names: &["number", "issue"],
        write: |_| "number",
        get: |r| &mut r.issue,
    },
    Slot {
        names: &["pages"],
        write: |_| "pages",
        get: |r| &mut r.pages,
    },
    Slot {
        names: &["doi"],
        write: |_| "doi",
        get: |r| &mut r.doi,
    },
    Slot {
        names: &["url"],
        write: |_| "url",
        get: |r| &mut r.url,
    },
];

/// The index of the first of `fields` named one of `names`.
fn find(fields: &[Field], names: &[&str]) -> Option<usize> {
    names
        .iter()
        .find_map(|n| fields.iter().position(|f| f.name == *n))
}

/// `e` as the dialog shows it.
pub fn reference(e: &bib::Entry) -> Reference {
    let (ty, fields) = bib::fields(e);
    let mut r = Reference {
        key: e.key.clone(),
        ty,
        ..Default::default()
    };
    if let Some(i) = find(&fields, &["author", "editor"]) {
        r.authors = split_authors(fields[i].get());
    }
    for s in SLOTS {
        if let Some(i) = find(&fields, s.names) {
            *(s.get)(&mut r) = fields[i].get().trim().to_string();
        }
    }
    if let Some(i) = find(&fields, &[ZOTERO_FIELD]) {
        r.zotero = fields[i].get().trim().to_string();
    }
    if let Some(i) = find(&fields, &["file"]) {
        r.file = first_file(fields[i].get());
    }
    if r.year.len() > 4 && r.year.is_char_boundary(4) && find(&fields, &["date"]).is_some() {
        r.year.truncate(4); // 2020-05-01
    }
    r
}

/// Splits `A and B` at the top level (`{Smith and Sons}` is one).
fn split_authors(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let (mut depth, mut last, mut i) = (0i32, 0, 0);
    let mut push = |a: &str| {
        let a = a.trim();
        if !a.is_empty() {
            out.push(a.to_string());
        }
    };
    while i < b.len() {
        match b[i] {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            b' ' | b'\n' | b'\t'
                if depth == 0
                    && i + 5 <= b.len()
                    && b[i + 1..i + 4].eq_ignore_ascii_case(b"and")
                    && matches!(b[i + 4], b' ' | b'\n' | b'\t') =>
            {
                push(&s[last..i]);
                last = i + 5;
                i += 4;
            }
            _ => {}
        }
        i += 1;
    }
    push(&s[last..]);
    out
}

/// `fields` (those of `old`) with `r`'s changes from `old`.
fn apply(mut fields: Vec<Field>, old: &Reference, r: &Reference) -> Vec<Field> {
    let mut set = |names: &[&str], write: &str, v: &str, was: &str| {
        if v == was {
            return;
        }
        match find(&fields, names) {
            Some(i) if v.is_empty() => {
                fields.remove(i);
            }
            Some(i) => fields[i] = Field::new(&fields[i].name.clone(), v),
            None if !v.is_empty() => fields.push(Field::new(write, v)),
            None => {}
        }
    };
    set(
        &["author", "editor"],
        "author",
        &r.authors.join(" and "),
        &old.authors.join(" and "),
    );
    let (mut r, mut old) = (r.clone(), old.clone());
    for s in SLOTS {
        let ty = r.ty.clone();
        set(s.names, (s.write)(&ty), (s.get)(&mut r), (s.get)(&mut old));
    }
    fields
}

/// Trims `r`'s fields, drops empty authors and checks the values can be written in braces.
fn clean(r: &mut Reference) -> Result<(), String> {
    r.key = r.key.trim().to_string();
    r.ty = r.ty.trim().to_lowercase();
    if r.ty.is_empty() {
        r.ty = "misc".into();
    }
    if !r.ty.chars().all(char::is_alphabetic) {
        return Err(format!("{:?} isn't a reference type", r.ty));
    }
    r.authors = r
        .authors
        .iter()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .collect();
    let mut vals = vec![r.authors.join(" and ")];
    for s in SLOTS {
        let p = (s.get)(r);
        *p = p.trim().to_string();
        vals.push(p.clone());
    }
    if r.title.is_empty() && r.authors.is_empty() {
        return Err("A reference needs a title or an author".into());
    }
    match vals.iter().find(|v| !bib::balanced(v)) {
        Some(v) => Err(format!(
            "{v:?} has a {{ without its }} (or the other way round)"
        )),
        None => Ok(()),
    }
}

/// `s`'s letters and digits, lower case.
fn key_word(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

const STOP_WORDS: &[&str] = &["a", "an", "the", "of", "on", "in", "and", "for", "to", "at"];

/// A key for `r` as Better BibTeX would make one, `smith2020title`, not one of `taken`.
fn new_key(r: &Reference, taken: &HashSet<String>) -> String {
    let who = r
        .authors
        .first()
        .map_or(String::new(), |a| match a.split_once(',') {
            Some((last, _)) => key_word(last),
            None => key_word(a.split_whitespace().last().unwrap_or_default()),
        });
    let word = r
        .title
        .split_whitespace()
        .map(key_word)
        .find(|w| !w.is_empty() && !STOP_WORDS.contains(&w.as_str()))
        .unwrap_or_default();
    let mut base = format!("{who}{}{word}", key_word(&r.year));
    if base.is_empty() || !is_cite_key(&base) {
        base = "ref".into();
    }
    if !taken.contains(&base) {
        return base;
    }
    ('a'..='z')
        .map(|c| format!("{base}{c}"))
        .chain((2..).map(|n| format!("{base}-{n}")))
        .find(|k| !taken.contains(k))
        .unwrap()
}

/// The references in `b`, a BibLaTeX file, in order.
pub fn list(b: &str) -> Vec<Reference> {
    bib::entries(b).iter().map(reference).collect()
}

/// `b` with `r` written into it, and `r` as saved. With `old` "", `r` is new: its key is made up
/// if it has none. A saved reference keeps its key (citations use it), and the fields the
/// dialog doesn't show.
pub fn save(b: &str, old: &str, mut r: Reference) -> Result<(String, Reference), String> {
    clean(&mut r)?;
    let entries = bib::entries(b);
    let taken: HashSet<String> = entries.iter().map(|e| e.key.clone()).collect();
    let was = (!old.is_empty())
        .then(|| entries.iter().find(|e| e.key == old))
        .flatten();
    let mut fields = Vec::new();
    let mut before = Reference::default();
    if !old.is_empty() {
        let Some(was) = was else {
            return Err(format!("the references have no @{old} any more"));
        };
        r.key = old.to_string();
        fields = bib::fields(was).1;
        before = reference(was);
    } else if r.key.is_empty() {
        r.key = new_key(&r, &taken);
    } else if !is_cite_key(&r.key) {
        return Err(format!(
            "{:?} can't be a key: use letters, digits and _, with single : . - / between them",
            r.key
        ));
    } else if taken.contains(&r.key) {
        return Err(format!("the references have a @{} already", r.key));
    }
    let add = bib::format(&r.ty, &r.key, &apply(fields, &before, &r));
    let saved = reference(&bib::entries(&add)[0]);
    Ok((bib::merge(b, &add, None), saved))
}

/// `b` without the references of `keys`; empty when none is left.
pub fn delete(b: &str, keys: &[&str]) -> String {
    let mut keep = bib::keys(b);
    for k in keys {
        keep.remove(*k);
    }
    if keep.is_empty() {
        return String::new();
    }
    bib::merge(b, "", Some(&keep))
}

// ---- Import ----

/// A reference found in text to import, with the key it would get, and the key of the
/// reference already in the document it is the same source as ("" if none).
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub reference: Reference,
    pub duplicate: String,
}

/// A reference parsed from text to import: from BibTeX, an entry whose fields are all kept;
/// from RIS, only those Reference has.
struct Incoming {
    r: Reference,
    entry: Option<bib::Entry>,
}

static RIS_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^[A-Z][A-Z0-9]  -").unwrap());
pub(super) static YEAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{4}").unwrap());

/// The references in `text`: RIS when it has RIS tags (`TY  - JOUR`), else BibTeX.
fn parse(text: &str) -> Result<Vec<Incoming>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let out: Vec<Incoming> = if text.lines().any(|line| line.starts_with("TY  -")) {
        parse_ris(text)
    } else {
        bib::entries(text)
            .into_iter()
            .map(|e| Incoming {
                r: reference(&e),
                entry: Some(e),
            })
            .collect()
    };
    if out.is_empty() {
        return Err("No references found: paste BibTeX (@article{…}) or RIS (TY  - JOUR …)".into());
    }
    Ok(out)
}

/// Normalized forms of `r` for spotting the same source twice: its DOI, and its title's
/// letters with its year.
fn same_as(r: &Reference) -> Vec<String> {
    let mut out = Vec::new();
    let d = super::lookup::norm_doi(&r.doi);
    if !d.is_empty() {
        out.push(format!("doi:{d}"));
    }
    let t = key_word(&r.title);
    if !t.is_empty() {
        out.push(format!("title:{t}/{}", r.year));
    }
    out
}

/// Gives each of `inc` a key not taken (its own when it has a free valid one) and says which
/// reference of `have`, or earlier of `inc`, it duplicates.
fn keyed(have: &[Reference], inc: &[Incoming]) -> Vec<Candidate> {
    let mut taken = HashSet::new();
    let mut seen: HashMap<String, String> = HashMap::new();
    let note = |r: &Reference, seen: &mut HashMap<String, String>| {
        for s in same_as(r) {
            seen.entry(s).or_insert_with(|| r.key.clone());
        }
    };
    for r in have {
        taken.insert(r.key.clone());
        note(r, &mut seen);
    }
    inc.iter()
        .map(|x| {
            let mut r = x.r.clone();
            if r.key.is_empty() || !is_cite_key(&r.key) || taken.contains(&r.key) {
                r.key = new_key(&r, &taken);
            }
            taken.insert(r.key.clone());
            let duplicate = same_as(&r)
                .iter()
                .find_map(|s| seen.get(s).cloned())
                .unwrap_or_default();
            note(&r, &mut seen);
            Candidate {
                reference: r,
                duplicate,
            }
        })
        .collect()
}

/// The references `text` holds, to import into `b`, a BibLaTeX file.
pub fn preview(b: &str, text: &str) -> Result<Vec<Candidate>, String> {
    Ok(keyed(&list(b), &parse(text)?))
}

/// `b` with the references of `text` at the indexes `pick` (as `preview` lists them) added,
/// under the keys `preview` gave them.
pub fn import(b: &str, text: &str, pick: &[usize]) -> Result<String, String> {
    let inc = parse(text)?;
    let cs = keyed(&list(b), &inc);
    let mut add = String::new();
    for &i in pick.iter().filter(|&&i| i < inc.len()) {
        let (x, key) = (&inc[i], &cs[i].reference.key);
        let e = match &x.entry {
            Some(e) if &e.key == key => e.text.clone(),
            Some(e) => bib::format(&x.r.ty, key, &bib::fields(e).1),
            None => {
                let mut r = x.r.clone();
                r.key = key.clone();
                clean(&mut r)?;
                bib::format(&r.ty, key, &apply(Vec::new(), &Reference::default(), &r))
            }
        };
        add.push_str(&e);
        add.push_str("\n\n");
    }
    Ok(bib::merge(b, &add, None))
}

/// RIS reference types as BibLaTeX's.
fn ris_type(t: &str) -> &'static str {
    match t {
        "JOUR" | "JFULL" | "MGZN" | "NEWS" | "EJOUR" => "article",
        "BOOK" | "EBOOK" | "EDBOOK" => "book",
        "CHAP" | "ECHAP" => "incollection",
        "CONF" | "CPAPER" => "inproceedings",
        "RPRT" | "GOVDOC" => "report",
        "THES" => "thesis",
        "ELEC" | "WEB" | "BLOG" => "online",
        _ => "misc",
    }
}

/// Reads RIS records (`TY  - JOUR` … `ER  -`).
fn parse_ris(text: &str) -> Vec<Incoming> {
    let mut out = Vec::new();
    let mut cur: Option<Reference> = None;
    let (mut start, mut end) = (String::new(), String::new());
    let mut finish = |cur: &mut Option<Reference>, start: &mut String, end: &mut String| {
        let Some(mut r) = cur.take() else { return };
        r.pages = match (start.is_empty(), end.is_empty()) {
            (false, false) => format!("{start}--{end}"),
            (false, true) => start.clone(),
            _ => r.pages,
        };
        start.clear();
        end.clear();
        if !r.title.is_empty() || !r.authors.is_empty() {
            out.push(Incoming { r, entry: None });
        }
    };
    for line in text.lines() {
        let line = line.trim_end();
        if line.len() < 5 || !RIS_TAG.is_match(line) {
            continue;
        }
        let (tag, v) = (&line[..2], line[5..].trim());
        if tag == "TY" {
            finish(&mut cur, &mut start, &mut end);
            cur = Some(Reference {
                ty: ris_type(v).into(),
                ..Default::default()
            });
            continue;
        }
        let Some(r) = cur.as_mut() else { continue };
        let set = |p: &mut String| {
            if p.is_empty() {
                *p = v.to_string();
            }
        };
        match tag {
            "ER" => finish(&mut cur, &mut start, &mut end),
            "AU" | "A1" => r.authors.push(v.into()),
            "TI" | "T1" => set(&mut r.title),
            "PY" | "Y1" | "DA" => {
                if let (Some(y), true) = (YEAR_RE.find(v), r.year.is_empty()) {
                    r.year = y.as_str().into();
                }
            }
            "JO" | "JF" | "T2" | "BT" | "JA" => set(&mut r.container),
            "PB" => set(&mut r.publisher),
            "VL" => set(&mut r.volume),
            "IS" => set(&mut r.issue),
            "SP" => start = v.into(),
            "EP" => end = v.into(),
            "DO" => set(&mut r.doi),
            "UR" => set(&mut r.url),
            _ => {}
        }
    }
    finish(&mut cur, &mut start, &mut end);
    out
}

// ---- How a reference reads in lists: plainly, not in the citation style ----

/// `s` without BibLaTeX's braces ({DNA} keeps its capitals).
pub fn plain(s: &str) -> String {
    s.replace(['{', '}'], "")
}

fn last_name(a: &str) -> String {
    plain(match a.split_once(',') {
        Some((last, _)) => last,
        None => a.split_whitespace().last().unwrap_or_default(),
    })
}

/// "Smith", "Smith & Doe", "Smith et al."
pub fn authors_short(a: &[String]) -> String {
    match a {
        [] => String::new(),
        [first, _, _, ..] => format!("{} et al.", last_name(first)),
        _ => a
            .iter()
            .map(|x| last_name(x))
            .collect::<Vec<_>>()
            .join(" & "),
    }
}

/// "Smith & Doe 2021", or "No author".
pub fn who_when(r: &Reference) -> String {
    let s = [authors_short(&r.authors), r.year.clone()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if s.is_empty() { "No author".into() } else { s }
}

/// An empty reference to fill in.
pub fn blank() -> Reference {
    Reference {
        ty: "article".into(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Editing a reference Zotero exported changes only what was edited: the fields the dialog
    /// doesn't show, a full date and a bare macro stay.
    #[test]
    fn save_keeps_other_fields() {
        let b = r#"@article{smith2020,
  title = {On {DNA}, and Other Things},
  author = {Smith, Jane and {World Health Organization}},
  date = {2020-05-01},
  journaltitle = "Nature",
  month = may,
  abstract = {Long, with {braces}.},
}

@book{lee2019, title = {Other}}
"#;
        let refs = list(b);
        assert_eq!(refs.len(), 2);
        let mut r = refs[0].clone();
        assert_eq!(r.title, "On {DNA}, and Other Things");
        assert_eq!(r.year, "2020");
        assert_eq!(r.container, "Nature");
        assert_eq!(r.authors, ["Smith, Jane", "{World Health Organization}"]);
        r.volume = "12".into();
        r.container.clear();
        let (b, _) = save(b, &r.key.clone(), r).unwrap();
        let e = bib::entries(&b);
        assert_eq!(
            e.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(),
            ["smith2020", "lee2019"]
        );
        for want in [
            "date = {2020-05-01}",
            "month = may",
            "abstract = {Long, with {braces}.}",
            "volume = {12}",
            "title = {On {DNA}, and Other Things}",
        ] {
            assert!(
                e[0].text.contains(want),
                "missing {want:?} in\n{}",
                e[0].text
            );
        }
        assert!(
            !e[0].text.contains("Nature"),
            "cleared journal kept:\n{}",
            e[0].text
        );

        // A new one gets a key Better BibTeX's way, not one taken.
        let new = |authors: &str, title: &str| Reference {
            ty: "book".into(),
            authors: vec![authors.into()],
            title: title.into(),
            year: "2020".into(),
            ..Default::default()
        };
        let (b, n) = save(&b, "", new("Smith, Jane", "The Origin")).unwrap();
        assert_eq!(n.key, "smith2020origin");
        let (b, n) = save(&b, "", new("Jane Smith", "Origin")).unwrap();
        assert_eq!(n.key, "smith2020origina");
        assert!(
            save(
                &b,
                "",
                Reference {
                    key: "lee2019".into(),
                    ..new("A", "B")
                }
            )
            .is_err()
        );
        assert!(
            save(
                &b,
                "",
                Reference {
                    title: "{x".into(),
                    ..new("A", "")
                }
            )
            .is_err()
        );

        let b = delete(&b, &["smith2020", "lee2019", "smith2020origin"]);
        assert_eq!(list(&b).len(), 1);
        assert_eq!(delete(&b, &["smith2020origina"]), "");
    }

    /// Importing spots sources the document has (by DOI, or title and year) and gives a taken
    /// key a new one, keeping a BibTeX entry's other fields.
    #[test]
    fn import_bibtex() {
        let have = "@article{smith2020, title = {Peanuts}, date = {2020}, doi = {10.1000/ABC}}";
        let paste = "@article{smith2020, title = {Legumes}, author = {Smith, Ann}, year = 2021, abstract = {Kept.}}
@misc{x, title = {Other}, doi = {https://doi.org/10.1000/abc}}
@book{y, title = {{P}eanuts}, year = {2020}}
";
        let cs = preview(have, paste).unwrap();
        let got: Vec<(&str, &str)> = cs
            .iter()
            .map(|c| (c.reference.key.as_str(), c.duplicate.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("smith2021legumes", ""),
                ("x", "smith2020"),
                ("y", "smith2020")
            ]
        );
        let b = import(have, paste, &[0]).unwrap();
        let e = bib::entries(&b);
        assert_eq!(e.len(), 2);
        assert_eq!(e[1].key, "smith2021legumes");
        assert!(e[1].text.contains("abstract = {Kept.}"), "{b}");
        assert!(preview(have, "nothing here").is_err());
    }

    #[test]
    fn import_recognizes_the_first_ris_record_after_a_bom() {
        let ris = "\u{feff}TY  - BOOK\r\nTI  - Café\r\nER  -\r\n";
        let b = import("", ris, &[0]).unwrap();
        assert_eq!(list(&b)[0].title, "Café");
    }

    #[test]
    fn import_ris() {
        let ris = "TY  - JOUR\r\nAU  - Smith, Jane\r\nAU  - Doe, J.\r\nTI  - Nuts & Bolts\r\nT2  - Nut Science\r\nPY  - 2019/05/02/\r\nVL  - 7\r\nSP  - 10\r\nEP  - 20\r\nDO  - 10.1/x\r\nER  - \r\n\
TY  - BOOK\nAU  - Lee, Kim\nTI  - Shells\nPB  - Acorn\nPY  - 2001\nER  -\n";
        let b = import("", ris, &[0, 1]).unwrap();
        let refs = list(&b);
        assert_eq!(refs.len(), 2, "{b}");
        let (a, k) = (&refs[0], &refs[1]);
        assert_eq!(
            (
                a.key.as_str(),
                a.ty.as_str(),
                a.year.as_str(),
                a.container.as_str(),
                a.pages.as_str(),
                a.doi.as_str()
            ),
            (
                "smith2019nuts",
                "article",
                "2019",
                "Nut Science",
                "10--20",
                "10.1/x"
            )
        );
        assert_eq!(a.authors.len(), 2);
        assert_eq!(
            (k.ty.as_str(), k.publisher.as_str(), k.key.as_str()),
            ("book", "Acorn", "lee2001shells")
        );
    }

    #[test]
    fn citations_in_text() {
        let t = "As [@a, p. 4] and [@b; @c-d, ch. 2]. Not [@fig:x] nor [see].";
        let cs = citations(t);
        assert_eq!(cs.len(), 2);
        assert_eq!(cs[1].keys, ["b", "c-d"]);
        assert_eq!(cs[1].locators, ["", "ch. 2"]);
        assert_eq!(&t[cs[0].from..cs[0].to], "[@a, p. 4]");
        assert_eq!(
            citation_markdown(&cs[1].keys, &cs[1].locators, &cs[1].year_only),
            "[@b; @c-d, ch. 2]"
        );
        let u = "@a [p. 4] said [-@b; @c], mail x@y.org, medium.com/@e, @fig:z, @d.";
        let us = citations(u);
        let spans: Vec<&str> = us.iter().map(|c| &u[c.from..c.to]).collect();
        assert_eq!(spans, ["@a [p. 4]", "[-@b; @c]", "@d"]);
        assert!(us[0].narrative && !us[1].narrative);
        assert_eq!(us[0].locators, ["p. 4"]);
        assert_eq!(us[1].year_only, [true, false]);
        assert_eq!(
            citation_markdown(&us[1].keys, &us[1].locators, &us[1].year_only),
            "[-@b; @c]"
        );
        assert_eq!(narrative_markdown("a", " p. 4"), "@a [p. 4]");
        assert_eq!(cite_counts("[@a] [@a; @b]")["a"], 2);
        assert_eq!(next_citation(t, "b", 0), Some(cs[1].from));
        assert_eq!(next_citation(t, "a", 10), Some(cs[0].from));
        assert_eq!(citation_at(t, 5), Some(cs[0].clone()));
        assert_eq!(spaced_citation("as", 2, "[@a]"), " [@a]");
        assert_eq!(spaced_citation("(", 1, "[@a]"), "[@a]");
        let t = "as shown [@a]. Then [@b] went";
        let c = citations(t);
        assert_eq!(removal_range(t, &c[0]), 8..13);
        assert_eq!(removal_range(t, &c[1]), 19..24);
        let t = "see[@a]x";
        assert_eq!(removal_range(t, &citations(t)[0]), 3..7);
    }

    #[test]
    fn short_labels() {
        let r = Reference {
            authors: vec!["Smith, J.".into(), "Jane Doe".into()],
            year: "2021".into(),
            ..Default::default()
        };
        assert_eq!(who_when(&r), "Smith & Doe 2021");
        assert_eq!(
            authors_short(&["{WHO}".into(), "B".into(), "C".into()]),
            "WHO et al."
        );
        assert_eq!(who_when(&Reference::default()), "No author");
    }
}
