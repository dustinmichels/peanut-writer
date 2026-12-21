//! Tidies a document's Markdown: oxfmt lays it out (blank lines, list
//! markers, table columns, trailing spaces), and headings can be put in title
//! or sentence case. Port of the Go app's `internal/mdfmt`.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use regex::{Captures, Regex};

const TIMEOUT: Duration = Duration::from_secs(20);

/// How [`format`] cases headings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeadingCase {
    #[default]
    AsWritten,
    Title,
    Sentence,
}

/// What [`format`] does beyond oxfmt's layout.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub heading_case: HeadingCase,
    /// Makes `##` the top heading level (see [`lower_headings`]).
    pub top_level_h2: bool,
}

/// Lays `md` out with oxfmt (found each call), then applies `opts`.
pub fn format(md: &str, opts: &Options) -> Result<String, String> {
    let mut out = Oxfmt::find()?.format(md)?;
    match opts.heading_case {
        HeadingCase::Title => out = case_headings(&out, title_case),
        HeadingCase::Sentence => {
            let names = body_names(&out);
            out = case_headings(&out, |t| sentence_case(t, &names));
        }
        HeadingCase::AsWritten => {}
    }
    if opts.top_level_h2 {
        out = lower_headings(&out);
    }
    Ok(out)
}

/// The oxfmt formatter's native binary.
pub struct Oxfmt {
    pub bin: PathBuf,
}

impl Oxfmt {
    /// Looks for oxfmt beside the executable, then on PATH, then where
    /// Homebrew and mise install it: apps opened from Finder don't get the
    /// shell's PATH.
    pub fn find() -> Result<Oxfmt, String> {
        let name = if cfg!(windows) { "oxfmt.exe" } else { "oxfmt" };
        let mut candidates = Vec::new();
        // Canonical: `pw` may be a link (Homebrew, /usr/local/bin) to the app's binary.
        if let Some(dir) = std::env::current_exe()
            .and_then(|e| e.canonicalize())
            .ok()
            .and_then(|e| e.parent().map(Path::to_path_buf))
        {
            candidates.push(dir.join(name));
        }
        // Not a mise shim: it picks a version by the working folder.
        if let Some(path) = std::env::var_os("PATH") {
            candidates.extend(
                std::env::split_paths(&path)
                    .filter(|d| {
                        !d.to_string_lossy()
                            .replace('\\', "/")
                            .contains("/mise/shims")
                    })
                    .map(|d| d.join(name)),
            );
        }
        candidates.push("/opt/homebrew/bin/oxfmt".into());
        candidates.push("/usr/local/bin/oxfmt".into());
        if let Some(home) = std::env::var_os("HOME") {
            let installs = Path::new(&home).join(".local/share/mise/installs");
            for (tool, rel) in [
                ("aqua-oxc-project-oxc-oxfmt", "oxfmt"),
                ("npm-oxfmt", "node_modules/.bin/oxfmt"),
            ] {
                let mut versions: Vec<_> = std::fs::read_dir(installs.join(tool))
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path().join(rel))
                    .collect();
                versions.sort();
                versions.reverse(); // newest version first, roughly
                candidates.extend(versions);
            }
        }
        candidates
            .into_iter()
            .find(|p| p.is_file())
            .map(|bin| Oxfmt { bin })
            .ok_or_else(|| {
                "oxfmt wasn't found: it comes with the app; for a development build, run `mise install`".into()
            })
    }

    /// Returns `src` as oxfmt lays it out, or an error when that would change
    /// how the document reads.
    pub fn format(&self, src: &str) -> Result<String, String> {
        // oxfmt's math ends only at a bare `$$` line: equations' attribute
        // blocks are taken out and put back afterwards.
        let (md, attrs, closed) = take_equation_attrs(src);
        if !closed {
            return Err("an equation's closing $$ is missing".into());
        }
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("peanut-oxfmt-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let result = self.run(&dir, &md);
        let _ = std::fs::remove_dir_all(&dir);
        let formatted = result?;
        let out = put_equation_attrs(&formatted, &attrs)
            .ok_or("formatting would lose equation labels")?;
        // oxfmt reads some Markdown differently from the app: there its
        // layout would change the document, so it's not used.
        if block_boundaries(&out) != block_boundaries(src) || reading(&out) != reading(src) {
            return Err(
                "formatting would change how the document reads, so it's left as written".into(),
            );
        }
        Ok(out)
    }

    fn run(&self, dir: &Path, md: &str) -> Result<String, String> {
        let (cfg, file) = (dir.join("oxfmt.json"), dir.join("document.md"));
        // Code blocks keep their code as written.
        std::fs::write(&cfg, r#"{"embeddedLanguageFormatting": "off"}"#)
            .map_err(|e| e.to_string())?;
        std::fs::write(&file, md).map_err(|e| e.to_string())?;
        let mut child = Command::new(&self.bin)
            .arg("--config")
            .arg(&cfg)
            .args(["--write", "--threads", "1"])
            .arg(&file)
            .current_dir(dir)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let start = Instant::now();
        let status = loop {
            if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
                break s;
            }
            if start.elapsed() > TIMEOUT {
                let _ = child.kill();
                let _ = child.wait();
                return Err("oxfmt timed out".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        if !status.success() {
            let mut msg = String::new();
            if let Some(mut e) = child.stderr.take() {
                let _ = e.read_to_string(&mut msg);
            }
            let msg = msg.trim();
            return Err(if msg.is_empty() {
                status.to_string()
            } else {
                msg.to_string()
            });
        }
        std::fs::read_to_string(&file).map_err(|e| e.to_string())
    }
}

/// Goldmark ends an unmarked quote/list at a display equation, and allows
/// pipeless continuation rows in list tables. The Rust parser can otherwise
/// consider oxfmt's reparenting of those lines a harmless whitespace change.
fn block_boundaries(src: &str) -> (usize, usize) {
    let mut fence = String::new();
    let mut margin_math = 0;
    let mut lazy_rows = 0;
    let mut in_table = false;
    for line in src.lines() {
        if fence_line(line, &mut fence) || !fence.is_empty() || line.trim().is_empty() {
            in_table = false;
            continue;
        }
        if line.starts_with("$$") {
            margin_math += 1;
        }
        if line.contains('|') {
            in_table |= crate::doc::is_delimiter_row(line.trim_start_matches([' ', '\t', '>']));
        } else if in_table {
            lazy_rows += 1;
        }
    }
    (margin_math, lazy_rows)
}

/// The document `src` describes, as the renderers see it, without source
/// lines or differences in spacing within text.
fn reading(src: &str) -> String {
    static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""line":\d+,?"#).unwrap());
    static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:\\t| )+").unwrap());
    let mut d = crate::doc::parse(src, None);
    d.warnings.clear();
    let json = serde_json::to_string(&d).unwrap_or_default();
    SPACES
        .replace_all(&LINE.replace_all(&json, ""), " ")
        .into_owned()
}

// A line's quote markers and list marker, before its content.
static CONTAINER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[ \t]*>)*[ \t]*(?:(?:[-*+]|\d{1,9}[.)])[ \t]+)?[ \t]*").unwrap()
});
static MATH_CLOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\$\$[ \t]*(\{[^{}]*\})?[ \t]*$").unwrap());
static ATX_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^( {0,3}#{1,6}[ \t]+)(.*?)([ \t]+#+)?[ \t]*$").unwrap());
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ {0,3}(`{3,}|~{3,})").unwrap());
// Parts of a heading that aren't its words: code, math, link targets and
// reference labels, attribute blocks, cross-references, footnotes, autolinks,
// URLs, entities and escapes.
static PROTECTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"`+[^`]*`+|\$\$?(?:\\.|[^$\\])+\$\$?|\]\((?:[^()]|\([^()]*\))*\)|\]\([^)]*\)|\]\[[^\]]*\]",
        r"|\{[^}]*\}|@[0-9A-Za-z_:.-]+|\[\^[^\]]*\]|<[^>]*>|https?://\S+|&#?[0-9A-Za-z_]+;|\\."
    ))
    .unwrap()
});
// A word: letters and digits with their accents, joined by apostrophes and
// dots (don't, Node.js, U.S) or symbols (H+T, R&D, x=y; kept as they are).
static WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\p{L}\p{N}][\p{L}\p{M}\p{N}]*(?:['’.+&=^~|][\p{L}\p{N}][\p{L}\p{M}\p{N}]*)*")
        .unwrap()
});

fn trim_eol(line: &str) -> &str {
    line.trim_end_matches(['\r', '\n'])
}

/// Tracks code fences line by line; true when `body` is a fence line.
fn fence_line(body: &str, open: &mut String) -> bool {
    let Some(c) = FENCE.captures(body) else {
        return false;
    };
    let (m0, m1) = (c.get(0).unwrap(), &c[1]);
    if open.is_empty() {
        *open = m1.to_string();
    } else if m1.as_bytes()[0] == open.as_bytes()[0]
        && m1.len() >= open.len()
        && body[m0.end()..].trim().is_empty()
    {
        open.clear();
    }
    true
}

/// The last line of each equation block (in quotes and lists too), outside
/// code fences; false when the last one never ends.
fn equation_ends(lines: &[&str]) -> (Vec<usize>, bool) {
    let mut ends = Vec::new();
    let mut open = String::new();
    let mut i = 0;
    while i < lines.len() {
        let body = trim_eol(lines[i]);
        if fence_line(body, &mut open) {
            i += 1;
            continue;
        }
        let content = &body[CONTAINER.find(body).map_or(0, |m| m.end())..];
        if !open.is_empty() || !content.starts_with("$$") {
            i += 1;
            continue;
        }
        // The opening line closes it too if more follows its `$$`.
        let (mut j, mut rest) = (i, &content[2..]);
        while !MATH_CLOSE.is_match(rest) {
            j += 1;
            if j == lines.len() {
                return (ends, false);
            }
            rest = trim_eol(lines[j]);
        }
        ends.push(j);
        i = j + 1;
    }
    (ends, true)
}

fn take_equation_attrs(src: &str) -> (String, Vec<String>, bool) {
    let mut lines: Vec<String> = src.split_inclusive('\n').map(String::from).collect();
    let (ends, closed) = equation_ends(&lines.iter().map(String::as_str).collect::<Vec<_>>());
    let mut attrs = Vec::new();
    for i in ends {
        let line = &lines[i];
        let body = trim_eol(line);
        let mut a = String::new();
        if let Some(g) = MATH_CLOSE.captures(body).and_then(|c| c.get(1)) {
            a = g.as_str().to_string();
            lines[i] = format!(
                "{}{}",
                body[..g.start()].trim_end_matches([' ', '\t']),
                &line[body.len()..]
            );
        }
        attrs.push(a);
    }
    (lines.concat(), attrs, closed)
}

fn put_equation_attrs(src: &str, attrs: &[String]) -> Option<String> {
    let mut lines: Vec<String> = src.split_inclusive('\n').map(String::from).collect();
    let (ends, closed) = equation_ends(&lines.iter().map(String::as_str).collect::<Vec<_>>());
    if !closed || ends.len() != attrs.len() {
        return None;
    }
    for (i, a) in ends.into_iter().zip(attrs) {
        if !a.is_empty() {
            let body_len = trim_eol(&lines[i]).len();
            lines[i].insert_str(body_len, &format!(" {a}"));
        }
    }
    Some(lines.concat())
}

// --- Heading case and levels ---------------------------------------------------

/// Replaces each ATX heading line outside front matter and code blocks with
/// what `edit` gives (the line without its break, and its heading captures).
fn each_heading(src: &str, mut edit: impl FnMut(&str, &Captures) -> String) -> String {
    each_line(src, |body| {
        ATX_HEADING.captures(body).map(|c| edit(body, &c))
    })
}

/// Replaces each line outside front matter and code blocks with what `edit`
/// gives for it (the line without its break), if anything.
fn each_line(src: &str, mut edit: impl FnMut(&str) -> Option<String>) -> String {
    let mut lines: Vec<String> = src.split_inclusive('\n').map(String::from).collect();
    let mut i = 0;
    // A `---` first line that's never closed is a rule, not front matter.
    if lines.first().is_some_and(|l| trim_eol(l) == "---")
        && let Some(j) = (1..lines.len()).find(|&j| matches!(lines[j].trim(), "---" | "..."))
    {
        i = j + 1;
    }
    let mut open = String::new();
    for line in lines.iter_mut().skip(i) {
        let body = trim_eol(line);
        if fence_line(body, &mut open) || !open.is_empty() {
            continue;
        }
        if let Some(new) = edit(body) {
            *line = new + &line[body.len()..];
        }
    }
    lines.concat()
}

fn level(c: &Captures) -> usize {
    c[1].matches('#').count()
}

/// Recases each heading with `recase` ([`title_case`] or [`sentence_case`]).
pub fn case_headings(src: &str, recase: impl Fn(&str) -> String) -> String {
    each_heading(src, |body, c| {
        let t = c.get(2).unwrap();
        format!(
            "{}{}{}",
            &body[..t.start()],
            recase(t.as_str()),
            &body[t.end()..]
        )
    })
}

/// Makes `##` the top heading level: with a `#` heading, each heading gets
/// one more `#` (a `######` one stays, there being no level 7).
pub fn lower_headings(src: &str) -> String {
    let mut top = 6;
    each_heading(src, |body, c| {
        top = top.min(level(c));
        body.to_string()
    });
    if top != 1 {
        return src.to_string();
    }
    each_heading(src, |body, c| {
        if level(c) == 6 {
            return body.to_string();
        }
        let at = body.find('#').unwrap();
        format!("{}#{}", &body[..at], &body[at..])
    })
}

/// Moves every heading by `by` levels (+1: `#` → `##`); unchanged if any
/// would go past `#` or `######`.
pub fn shift_headings(src: &str, by: i32) -> String {
    let (mut top, mut deepest) = (6, 1);
    each_heading(src, |body, c| {
        let n = level(c) as i32;
        top = top.min(n);
        deepest = deepest.max(n);
        body.to_string()
    });
    if by == 0 || top + by < 1 || deepest + by > 6 {
        return src.to_string();
    }
    each_heading(src, |body, _| {
        let at = body.find('#').unwrap();
        if by > 0 {
            format!("{}{}{}", &body[..at], "#".repeat(by as usize), &body[at..])
        } else {
            format!("{}{}", &body[..at], &body[at + (-by) as usize..])
        }
    })
}

/// Minor words stay lowercase in a title unless they start or end it, or
/// start a phrase (APA; not "up" or "off", often adverbs).
fn minor(w: &str) -> bool {
    matches!(
        w,
        "a" | "an"
            | "the"
            | "and"
            | "as"
            | "but"
            | "for"
            | "if"
            | "nor"
            | "or"
            | "so"
            | "yet"
            | "at"
            | "by"
            | "in"
            | "of"
            | "on"
            | "per"
            | "to"
            | "via"
            | "vs"
    )
}

/// Capitalizes a heading's words, except minor words in the middle. Words
/// with digits or inner capitals (NASA, iPhone, 3D) are kept as they are.
pub fn title_case(text: &str) -> String {
    each_word(text, |w, first, last, before| {
        let lower = w.to_lowercase();
        if minor(&lower) && !first && !last && !starts_phrase(before) {
            lower
        } else {
            capitalize(w)
        }
    })
}

/// Capitalizes a heading's first word, any word starting a phrase, and "I";
/// the rest are lowercased, except `names`, and all capitals are kept as
/// names if the heading isn't in Title Case.
pub fn sentence_case(text: &str, names: &HashSet<String>) -> String {
    let keep = has_lower_major(text);
    each_word(text, |w, first, _, before| {
        let lower = w.to_lowercase();
        if first
            || starts_phrase(before)
            || lower == "i"
            || lower.starts_with("i'")
            || lower.starts_with("i’")
        {
            capitalize(w)
        } else if keep || names.contains(w) {
            w.to_string()
        } else {
            lower
        }
    })
}

/// Capitalized words the body's prose has mid-sentence (after a letter,
/// digit, comma or semicolon), taken as names: "lives in Massachusetts".
fn body_names(src: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    each_line(src, |body| {
        if ATX_HEADING.is_match(body) {
            return None;
        }
        let mut at = 0;
        for (from, to) in PROTECTED
            .find_iter(body)
            .map(|m| (m.start(), m.end()))
            .chain([(body.len(), body.len())])
        {
            for w in WORD.find_iter(&body[at..from]) {
                let (s, word) = (at + w.start(), w.as_str());
                if word.chars().next().is_some_and(char::is_uppercase)
                    && body[..s]
                        .trim_end_matches(|c: char| c.is_whitespace() || "*_\"“‘([".contains(c))
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || ",;".contains(c))
                {
                    names.insert(word.to_string());
                }
            }
            at = to;
        }
        None
    });
    names
}

/// Whether text has a lowercase word after its first that title case would
/// capitalize.
fn has_lower_major(text: &str) -> bool {
    let plain = PROTECTED.replace_all(text, " ");
    WORD.find_iter(&plain).enumerate().any(|(i, m)| {
        let w = m.as_str();
        i > 0 && !minor(w) && w.chars().next().is_some_and(char::is_lowercase) && !keep_as_is(w)
    })
}

/// Rewrites text's words with `recase(word, first, last, before)`, skipping
/// protected parts and words kept as they are.
fn each_word(text: &str, mut recase: impl FnMut(&str, bool, bool, &str) -> String) -> String {
    let mut words = Vec::new();
    let mut at = 0;
    for (from, to) in PROTECTED
        .find_iter(text)
        .map(|m| (m.start(), m.end()))
        .chain([(text.len(), text.len())])
    {
        words.extend(
            WORD.find_iter(&text[at..from])
                .map(|w| (at + w.start(), at + w.end())),
        );
        at = to;
    }
    let mut out = String::with_capacity(text.len());
    at = 0;
    let n = words.len();
    for (i, (from, to)) in words.into_iter().enumerate() {
        let w = &text[from..to];
        out.push_str(&text[at..from]);
        at = to;
        if keep_as_is(w) {
            out.push_str(w);
        } else {
            out.push_str(&recase(w, i == 0, i + 1 == n, &text[..from]));
        }
    }
    out.push_str(&text[at..]);
    out
}

fn capitalize(w: &str) -> String {
    let mut cs = w.chars();
    cs.next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(cs).collect())
}

/// Whether w has a digit, a symbol (H+T), or a capital after its first letter.
fn keep_as_is(w: &str) -> bool {
    w.chars()
        .enumerate()
        .any(|(i, c)| c.is_numeric() || "+&=^~|".contains(c) || (i > 0 && c.is_uppercase()))
}

/// Whether the word after `before` begins a phrase (after a colon, a dash,
/// or a question or exclamation mark).
fn starts_phrase(before: &str) -> bool {
    before
        .trim_end_matches(|c: char| c.is_whitespace() || "*_\"“‘([".contains(c))
        .chars()
        .next_back()
        .is_some_and(|c| ":—–?!".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_case_cases() {
        for (inp, want) in [
            ("the lord of the rings", "The Lord of the Rings"),
            ("The Lord Of The Rings", "The Lord of the Rings"),
            ("what we are up to", "What We Are Up To"),
            (
                "results: a summary of the findings",
                "Results: A Summary of the Findings",
            ),
            ("NASA and the iPhone in 3D", "NASA and the iPhone in 3D"),
            ("don't panic", "Don't Panic"),
            ("über alles", "Über Alles"),
            ("using `the_api` in go", "Using `the_api` in Go"),
            ("see @fig:the-chart for more", "See @fig:the-chart for More"),
            ("intro {#sec:the-intro}", "Intro {#sec:the-intro}"),
            (
                "a [link to it](https://x.io/a/the)",
                "A [Link to It](https://x.io/a/the)",
            ),
            (
                "see [it](https://x.io/A_(b)_the)",
                "See [It](https://x.io/A_(b)_the)",
            ),
            ("*what* is *the* point", "*What* Is *the* Point"),
            ("the $\\sin x$ of a wave", "The $\\sin x$ of a Wave"),
            ("the $a \\$ b$ of it", "The $a \\$ b$ of It"),
            ("re\u{301}sume\u{301} tips", "Re\u{301}sume\u{301} Tips"),
            (
                "getting started with node.js",
                "Getting Started With Node.js",
            ),
            ("e.g. the config.yaml file", "E.g. the Config.yaml File"),
            ("modeling h+t and r&d", "Modeling h+t and r&d"),
        ] {
            assert_eq!(title_case(inp), want, "{inp:?}");
        }
    }

    #[test]
    fn sentence_case_cases() {
        for (inp, want) in [
            ("The Lord Of The Rings", "The lord of the rings"),
            (
                "results: A Summary Of The Findings",
                "Results: A summary of the findings",
            ),
            ("NASA And The iPhone In 3D", "NASA and the iPhone in 3D"),
            (
                "what I'm Doing And Why I Care",
                "What I'm doing and why I care",
            ),
            ("Using `The_API` In Go", "Using `The_API` in go"),
            ("See @fig:The-Chart For More", "See @fig:The-Chart for more"),
            ("*What* Is *The* Point", "*What* is *the* point"),
            ("The U.S. Economy", "The U.S. economy"),
            ("Modeling H+T", "Modeling H+T"),
            ("Q&A With The Team", "Q&A with the team"),
            (
                "week 4: fight and build in Boston (Sep 29)",
                "Week 4: Fight and build in Boston (Sep 29)",
            ),
            (
                "Fight And Build In Boston (Sep 29)",
                "Fight and build in boston (sep 29)",
            ),
        ] {
            assert_eq!(sentence_case(inp, &HashSet::new()), want, "{inp:?}");
        }
    }

    #[test]
    fn sentence_case_keeps_body_names() {
        let inp = "# Application To Massachusetts And Boston\n\nWe moved to *Massachusetts*. Boston is big.\n\n```\nin Fenced\n```\n";
        let names = body_names(inp);
        assert_eq!(
            case_headings(inp, |t| sentence_case(t, &names))
                .lines()
                .next(),
            Some("# Application to Massachusetts and boston")
        );
    }

    #[test]
    fn case_headings_skips_front_matter_and_code() {
        let inp = "---\ntitle: the front matter\n---\n\n# the first part ##\n\nbody text of the part\n\n````md\n# a fenced heading\n```\n# still fenced\n````\n\n   ## the last part\n";
        let want = "---\ntitle: the front matter\n---\n\n# The First Part ##\n\nbody text of the part\n\n````md\n# a fenced heading\n```\n# still fenced\n````\n\n   ## The Last Part\n";
        assert_eq!(case_headings(inp, title_case), want);
        assert_eq!(
            case_headings("---\n\n# the first part\n", title_case),
            "---\n\n# The First Part\n"
        );
    }

    #[test]
    fn lower_headings_cases() {
        let inp = "---\ntitle: x\n---\n\n# Part\n\n```\n# fenced\n```\n\n  ## Detail ##\n\n###### Deepest\n";
        let want = "---\ntitle: x\n---\n\n## Part\n\n```\n# fenced\n```\n\n  ### Detail ##\n\n###### Deepest\n";
        assert_eq!(lower_headings(inp), want);
        let already = "## Part\n\n### Detail\n";
        assert_eq!(lower_headings(already), already);
    }

    #[test]
    fn shift_headings_cases() {
        let inp = "---\ntitle: x\n---\n\n## Part\n\n```\n## fenced\n```\n\n  ### Detail ##\n";
        let down = "---\ntitle: x\n---\n\n# Part\n\n```\n## fenced\n```\n\n  ## Detail ##\n";
        assert_eq!(shift_headings(inp, -1), down);
        assert_eq!(shift_headings(down, 1), inp);
        for (s, by) in [
            ("# Part\n\n## Detail\n", -1),
            ("## Part\n\n###### Deepest\n", 1),
        ] {
            assert_eq!(shift_headings(s, by), s);
        }
    }

    const MESSY: &str = "---\ntitle:   My Report\ntemplate: report\n---\n#   Sales   \n\n\nAs @fig:chart shows, sales went up (@tbl:sales).   \n* one\n* two\n\n![Sales over time](images/chart.png){#fig:chart width=70% align=left}\n\n![](images/before.png)\n![](images/after.png)\nFigure: Before and after {#fig:pair columns=2 width=90%}\n\n|Year|Sales|\n|-|-:|\n|2025|100|\n\nTable: Sales by year {#tbl:sales}\n\nText *with* a note.[^1] and a hard  \nbreak.\n\nMath $x_{i} * y_{j}^2$ costs $5 or $10, as @eq:one says.\n\n$$\na_{1} * b_{2}\n$$ {#eq:one}\n\n> $$\n> a\n> $$ {#eq:quoted}\n\n- $$\n  b\n  $$ {#eq:listed}\n\n[TOC]\n\n\\pagebreak\n\n```js\nconst a = {b:1}\n```\n\n[^1]: The note.\n## Methods\n";

    // Needs oxfmt installed; skipped (passes) without it.
    #[test]
    fn format_keeps_document() {
        let Ok(o) = Oxfmt::find() else { return };
        let got = o.format(MESSY).unwrap();
        assert_ne!(got, MESSY, "nothing was formatted");
        assert!(
            got.contains("const a = {b:1}\n"),
            "code was formatted:\n{got}"
        );
        assert_eq!(o.format(&got).unwrap(), got, "formatting isn't stable");
    }

    #[test]
    fn format_leaves_what_it_would_change() {
        let Ok(o) = Oxfmt::find() else { return };
        for src in [
            "1. | a | b |\n   |---|---|\n   | 1 | 2 |\nA row of the table, without pipes\n",
            "- item\n$$ x $$ {#eq:a}\n",
            "> quote\n$$ x $$\n",
            "Text\n\n$$\nx\n",
        ] {
            assert!(o.format(src).is_err(), "{src:?} formatted");
        }
    }
}
