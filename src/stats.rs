//! Word stats: the document's words by section, matched across its backups, and the words and
//! layout of a word cloud (after wordcloudy). The counting itself is `render::doc`'s, which the
//! status bar uses too.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use render::doc::{DIRECTIVE_LINES, section_words, stats_body};

/// A section's words in each copy (the backups oldest first, then now), matched by its title and
/// which one of that title it is.
#[derive(Debug, PartialEq)]
pub struct Row {
    pub key: String,
    pub level: u8,
    pub title: String,
    /// Its words with its subsections', per copy; `None` where it isn't.
    pub counts: Vec<Option<usize>>,
    /// Its words alone, which the totals add up.
    pub own: Vec<Option<usize>>,
    /// Only in backups: removed since.
    pub gone: bool,
}

pub struct Table {
    /// The rows as the document is now, then removed ones.
    pub rows: Vec<Row>,
    /// Each copy's words.
    pub totals: Vec<usize>,
}

/// One row per section across `copies` (oldest first, the document now last).
pub fn table(copies: &[&str], quotes: bool) -> Table {
    let n = copies.len();
    let mut rows: Vec<Row> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    // Now first, so rows follow the document as it is.
    for col in (0..n).rev() {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let secs = section_words(copies[col], quotes);
        for (i, s) in secs.iter().enumerate() {
            let mut sum = s.words;
            if s.level > 0 {
                sum += secs[i + 1..]
                    .iter()
                    .take_while(|t| t.level > s.level)
                    .map(|t| t.words)
                    .sum::<usize>();
            }
            let nth = seen.entry(&s.title).or_default();
            let key = format!("{}\u{0}{nth}", s.title);
            *nth += 1;
            let r = *index.entry(key).or_insert_with_key(|key| {
                rows.push(Row {
                    key: key.clone(),
                    level: s.level,
                    title: s.title.clone(),
                    counts: vec![None; n],
                    own: vec![None; n],
                    gone: col + 1 < n,
                });
                rows.len() - 1
            });
            rows[r].counts[col] = Some(sum);
            rows[r].own[col] = Some(s.words);
        }
    }
    let totals = (0..n)
        .map(|i| rows.iter().map(|r| r.own[i].unwrap_or(0)).sum())
        .collect();
    Table { rows, totals }
}

/// The rows shown with those of `folded` folded (subsections hidden, as in the outline): each
/// row's index and whether it has subsections. Removed rows nest only among themselves.
pub fn shown(rows: &[Row], folded: &HashSet<String>) -> Vec<(usize, bool)> {
    let mut out = Vec::new();
    let mut hide = u8::MAX;
    for (i, r) in rows.iter().enumerate() {
        if i > 0 && r.gone != rows[i - 1].gone {
            hide = u8::MAX;
        }
        if r.level > hide {
            continue;
        }
        hide = if folded.contains(&r.key) {
            r.level
        } else {
            u8::MAX
        };
        let parent = r.level > 0
            && rows
                .get(i + 1)
                .is_some_and(|next| next.gone == r.gone && next.level > r.level);
        out.push((i, parent));
    }
    out
}

/// Now against the oldest copy.
pub fn delta(counts: &[Option<usize>]) -> i64 {
    let at = |c: Option<&Option<usize>>| c.copied().flatten().unwrap_or(0) as i64;
    at(counts.last()) - at(counts.first())
}

pub fn signed(d: i64) -> String {
    match d {
        0 => "0".into(),
        d if d > 0 => format!("+{d}"),
        d => format!("−{}", -d),
    }
}

/// Minutes to read `words` at 230 a minute, at least one.
pub fn reading_minutes(words: usize) -> usize {
    ((words as f64 / 230.).round() as usize).max(1)
}

/// 12,345.
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A backup's time, as "Dec 20, 3:04 PM".
pub fn when(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map_or_else(String::new, |t| t.format("%b %-d, %-I:%M %p").to_string())
}

/// The history chart's scale: it starts near the lowest count so small changes show.
pub fn chart_range(totals: &[usize]) -> (f64, f64) {
    let lo0 = totals.iter().copied().min().unwrap_or(0) as f64;
    let hi0 = totals.iter().copied().max().unwrap_or(0) as f64;
    let span = (hi0 - lo0).max(10.);
    let lo = (((lo0 - span * 0.3) / 10.).floor() * 10.).max(0.);
    let hi = ((hi0 + span * 0.3) / 10.).ceil() * 10.;
    (lo, hi)
}

// --- Word clouds ----------------------------------------------------------------

/// The sections a cloud can be of: label (indented by level) and where it is with its
/// subsections.
pub fn cloud_sections(text: &str) -> Vec<(String, Range<usize>)> {
    let all = section_words(text, true);
    all.iter()
        .enumerate()
        .map(|(i, s)| {
            let next = if s.level > 0 {
                all[i + 1..]
                    .iter()
                    .position(|n| n.level <= s.level)
                    .map(|p| i + 1 + p)
            } else {
                Some(i + 1)
            };
            let to = next
                .and_then(|n| all.get(n))
                .map_or(text.len(), |n| n.range.start);
            let name = match (s.level, s.title.as_str()) {
                (0, _) => "Before the first heading",
                (_, "") => "Untitled heading",
                (_, t) => t,
            };
            let indent = "\u{2003}".repeat((s.level as usize).saturating_sub(1));
            (format!("{indent}{name}"), s.range.start..to)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frequency {
    pub text: String,
    pub value: usize,
}

const STOP_WORDS: &str = "a about above after again against all also am an and any are aren't as \
at be because been before being below between both but by can cannot cant could couldn't crossref \
did didn't do does doesn't doing don't down during each eg etc cf few for from further had hadn't \
has hasn't have haven't having he he'd he'll he's her here here's hers herself him himself his how \
how's https i i'd i'll i'm i've if in into is isn't it it's its itself let's me more most mustn't \
my myself no nor not of off on once only or other ought our ours ourselves out over own pp same \
shan't she she'd she'll she's should shouldn't so some such than that that's the their theirs them \
themselves then there there's these they they'd they'll they're they've this those through to too \
under until up very was wasn't we we'd we'll we're we've were weren't what what's when when's where \
where's which while who who's whom why why's with won't would wouldn't www you you'd you'll you're \
you've your yours yourself yourselves";

static STOP: LazyLock<HashSet<&str>> = LazyLock::new(|| STOP_WORDS.split_whitespace().collect());

macro_rules! re {
    ($name:ident, $re:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).unwrap());
    };
}

re!(QUOTE_LINES, r"(?m)^ {0,3}>.*$");
re!(FENCE_OPEN, r"^ {0,3}(`{3,}|~{3,})");
re!(MATH, r"\$\$[\s\S]*?\$\$|\$[^$\n]+\$");
re!(CODE, r"`[^`\n]*`");
re!(IMAGES, r"!\[[^\]]*\]\([^)]*\)(\{[^}]*\})?");
re!(LINKS, r"\[([^\]]*)\]\([^)]*\)");
re!(CITES_ATTRS_HTML, r"\[[^\]]*@[^\]]*\]|\{[#.][^}]*\}|<[^>]+>");
re!(
    URLS_REFS,
    r"(?i)\b(?:https?://|www\.)\S+|@[\p{L}\p{N}_:.-]+"
);
re!(RUN_BREAK, r#"[.?!;:,()\[\]"“”\n]+"#);
re!(CLOUD_WORD, r"\p{L}+(?:[-']\p{L}+)*");

/// Fenced code blocks (closed ones) as blank lines.
fn without_fences(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut lines = s.split_inclusive('\n');
    while let Some(line) = lines.next() {
        let Some(open) = FENCE_OPEN
            .captures(line)
            .map(|c| c.get(0).unwrap().as_str().trim_start())
        else {
            out.push_str(line);
            continue;
        };
        let closes = |l: &str| {
            let t = l.trim_start_matches(' ');
            l.len() - t.len() <= 3 && t.starts_with(open)
        };
        // An unclosed fence stays, as the original's pattern leaves it.
        match lines.clone().position(closes) {
            Some(close) => {
                out.push('\n');
                lines.nth(close);
            }
            None => out.push_str(line),
        }
    }
    out
}

/// Markdown's text as it reads, without code, math, pictures, links' targets, citations,
/// footnote marks, labels and HTML; line breaks and punctuation stay, as where phrases end.
fn prose(markdown: &str) -> String {
    let s = without_fences(&stats_body(markdown));
    let s = DIRECTIVE_LINES.replace_all(&s, "\n");
    let s = MATH.replace_all(&s, "\n");
    let s = CODE.replace_all(&s, " ");
    let s = IMAGES.replace_all(&s, "\n");
    let s = LINKS.replace_all(&s, "$1");
    let s = CITES_ATTRS_HTML.replace_all(&s, " ");
    let s = URLS_REFS.replace_all(&s, " ");
    s.replace('’', "'")
}

/// The words of `markdown` that aren't stop words (2 letters or more), and with `phrases` the
/// pairs of them side by side within a sentence that occur twice or more; most frequent first.
/// Without `quotes`, block quotes' words don't count.
pub fn word_frequencies(markdown: &str, phrases: bool, quotes: bool) -> Vec<Frequency> {
    let markdown = if quotes {
        markdown.into()
    } else {
        QUOTE_LINES.replace_all(markdown, " ")
    };
    let mut singles: HashMap<String, usize> = HashMap::new();
    let mut pairs: HashMap<String, usize> = HashMap::new();
    let keep = |w: &str| w.chars().count() > 1 && !STOP.contains(w);
    let text = prose(&markdown);
    for run in RUN_BREAK.split(&text) {
        // Lowercase, possessive 's dropped; hyphenated words stay whole.
        let ws: Vec<String> = CLOUD_WORD
            .find_iter(run)
            .map(|m| {
                let mut w = m.as_str().to_lowercase();
                if w.ends_with("'s") {
                    w.truncate(w.len() - 2);
                }
                w
            })
            .collect();
        for (i, w) in ws.iter().enumerate() {
            if !keep(w) {
                continue;
            }
            *singles.entry(w.clone()).or_default() += 1;
            if phrases && let Some(next) = ws.get(i + 1).filter(|n| keep(n)) {
                *pairs.entry(format!("{w} {next}")).or_default() += 1;
            }
        }
    }
    let mut out: Vec<Frequency> = singles
        .into_iter()
        .chain(pairs.into_iter().filter(|(_, n)| *n > 1))
        .map(|(text, value)| Frequency { text, value })
        .collect();
    // shortcut: byte order, not the locale's, among equally frequent words.
    out.sort_by(|a, b| b.value.cmp(&a.value).then_with(|| a.text.cmp(&b.text)));
    out
}

/// A word of a cloud: its font size and its baseline's middle, from the box's center.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub text: String,
    pub value: usize,
    pub size: f32,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy)]
struct Rect {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

/// Finds room for a width × height word among boxes (sorted by left), nearest the middle in an
/// oval of `aspect`. A gap can first open only at the top or bottom of a placed word, so it scans
/// those rows, merging occupied spans from left to right.
struct Gap<'a, R> {
    boxes: &'a [Rect],
    width: f32,
    height: f32,
    aspect: f32,
    random: R,
    best: f32,
    x: f32,
    y: f32,
}

impl<R: FnMut() -> f32> Gap<'_, R> {
    fn scan(&mut self, top: f32) {
        let bottom = top + self.height;
        let dy = bottom.max(-top);
        if dy * dy >= self.best {
            return;
        }
        let mut left = f32::NEG_INFINITY;
        for i in 0..self.boxes.len() {
            let b = self.boxes[i];
            if b.bottom <= top || b.top >= bottom {
                continue;
            }
            self.consider(left, b.left, top, dy);
            left = left.max(b.right);
        }
        self.consider(left, f32::INFINITY, top, dy);
    }

    fn consider(&mut self, left: f32, right: f32, top: f32, dy: f32) {
        if right - left < self.width {
            return;
        }
        let start = left.max((-self.width / 2.).min(right - self.width));
        let dx = (start + self.width).max(-start) / self.aspect;
        let score = (dx * dx + dy * dy) * (1. + (self.random)() * 0.06);
        if score < self.best {
            (self.best, self.x, self.y) = (score, start, top);
        }
    }
}

/// Places `words` (most frequent first) to fill a width × height box, biggest first, each in the
/// free gap nearest the middle; then scales the cloud to fit. `measure(text, size)` is a word's
/// ink (left and right of its middle, ascent, descent); `seed` picks among equally good spots.
pub fn layout_cloud(
    words: &[Frequency],
    width: f32,
    height: f32,
    seed: u32,
    mut measure: impl FnMut(&str, f32) -> (f32, f32, f32, f32),
) -> Vec<Placed> {
    if words.is_empty() || width <= 0. || height <= 0. {
        return Vec::new();
    }
    let mut seed = seed;
    let mut random = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f32 / 4294967296.
    };
    let peak = (words[0].value as f32).ln();
    let mut boxes: Vec<Rect> = Vec::new();
    let mut placed: Vec<Placed> = words
        .iter()
        .map(|w| {
            let size = if peak > 0. {
                (30. + 70. * (w.value as f32).ln() / peak).round()
            } else {
                60.
            };
            let (l, r, a, d) = measure(&w.text, size);
            let gap = (size * 0.14).ceil() + 5.;
            let mut g = Gap {
                boxes: &boxes,
                width: (l + r).ceil() + gap,
                height: (a + d).ceil() + gap,
                aspect: width / height,
                random: &mut random,
                best: f32::INFINITY,
                x: 0.,
                y: 0.,
            };
            g.scan(-g.height / 2.);
            for b in g.boxes {
                g.scan(b.top - g.height);
                g.scan(b.bottom);
            }
            let b = Rect {
                left: g.x,
                top: g.y,
                right: g.x + g.width,
                bottom: g.y + g.height,
            };
            let i = boxes.partition_point(|o| o.left <= b.left);
            boxes.insert(i, b);
            Placed {
                text: w.text.clone(),
                value: w.value,
                size,
                x: (b.left + b.right + l - r) / 2.,
                y: (b.top + b.bottom + a - d) / 2.,
            }
        })
        .collect();
    let left = boxes[0].left;
    let right = boxes
        .iter()
        .map(|b| b.right)
        .fold(f32::NEG_INFINITY, f32::max);
    let top = boxes.iter().map(|b| b.top).fold(f32::INFINITY, f32::min);
    let bottom = boxes
        .iter()
        .map(|b| b.bottom)
        .fold(f32::NEG_INFINITY, f32::max);
    let scale = (width * 0.96 / (right - left))
        .min(height * 0.96 / (bottom - top))
        .min(height * 0.45 / placed[0].size);
    for w in &mut placed {
        w.x = (w.x - (left + right) / 2.) * scale;
        w.y = (w.y - (top + bottom) / 2.) * scale;
        w.size *= scale;
    }
    placed
}

/// The family clouds are drawn in, on screen and in PNGs alike, so they measure the same.
pub const CLOUD_FONT: &str = "Helvetica Neue";

/// A Typst page drawing `placed` as laid out in a width × height box: on `bg`, the i-th word in
/// `colors[i % len]` (RGB).
pub fn cloud_typst(
    placed: &[Placed],
    width: f32,
    height: f32,
    bg: [u8; 3],
    colors: &[[u8; 3]],
) -> String {
    let rgb = |c: [u8; 3]| format!("rgb({}, {}, {})", c[0], c[1], c[2]);
    let mut s = format!(
        "#set page(width: {width}pt, height: {height}pt, margin: 0pt, fill: {})\n\
         #set text(font: (\"{CLOUD_FONT}\", \"Helvetica\", \"Arial\"), weight: \"bold\", \
         top-edge: \"baseline\", bottom-edge: \"baseline\")\n",
        rgb(bg)
    );
    for (i, w) in placed.iter().enumerate() {
        let text = w.text.replace('\\', "\\\\").replace('"', "\\\"");
        s += &format!(
            "#place(top + center, dx: {:.2}pt, dy: {:.2}pt, text(size: {:.2}pt, fill: {}, \"{text}\"))\n",
            w.x,
            w.y + height / 2.,
            w.size,
            rgb(colors[i % colors.len()]),
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_match_across_backups() {
        let old = "Intro.\n\n# A\n\none\n\n# Gone\n\nbye now\n\n# A\n\ntwo two\n";
        let now = "# A\n\none one\n\n## Sub\n\nthree three three\n\n# A\n\ntwo\n";
        let t = table(&[old, now], true);
        let got: Vec<(&str, u8, Vec<Option<usize>>, bool)> = t
            .rows
            .iter()
            .map(|r| (r.title.as_str(), r.level, r.counts.clone(), r.gone))
            .collect();
        assert_eq!(
            got,
            [
                // The first "A" now holds its subsection's words.
                ("A", 1, vec![Some(2), Some(7)], false),
                ("Sub", 2, vec![None, Some(4)], false),
                // The second "A" matches the second "A" of the backup.
                ("A", 1, vec![Some(3), Some(2)], false),
                ("", 0, vec![Some(1), None], true),
                ("Gone", 1, vec![Some(3), None], true),
            ]
        );
        assert_eq!(t.totals, [9, 9]);
        assert_eq!(t.totals[1], render::doc::word_count(now));
        assert_eq!(delta(&t.rows[0].counts), 5);
        assert_eq!(delta(&t.rows[4].counts), -3);
        assert_eq!(signed(-3), "−3");
    }

    #[test]
    fn folding_hides_subsections() {
        let now = "# A\n\nx\n\n## B\n\ny\n\n### C\n\nz\n\n# D\n\nw\n";
        let t = table(&[now], true);
        let open = shown(&t.rows, &HashSet::new());
        assert_eq!(open, [(0, true), (1, true), (2, false), (3, false)]);
        let folded = HashSet::from([t.rows[0].key.clone()]);
        assert_eq!(shown(&t.rows, &folded), [(0, true), (3, false)]);
    }

    #[test]
    fn cloud_counts_prose_words() {
        let md = [
            "---",
            "title: Gardens",
            "---",
            "# Community gardens {#sec:gardens}",
            "",
            "The community gardens feed Ada's street (@fig:g). See [the plan](https://example.com/plan) [@smith2020].",
            "",
            "\\pagebreak",
            "[TOC]{depth=2}",
            "",
            "```",
            "gardens gardens gardens",
            "```",
            "",
            "![Gardens](images/g.png){#fig:g}",
            "",
            "![](a.png) ![](b.png) Figure: Community gardens",
            "",
            "Gardens[^note]",
            "",
            "[^note]: Hidden gardens",
        ]
        .join("\n");
        let f: HashMap<String, usize> = word_frequencies(&md, true, true)
            .into_iter()
            .map(|w| (w.text, w.value))
            .collect();
        let want: HashMap<String, usize> = [
            ("community gardens", 2),
            ("community", 2),
            ("gardens", 3),
            ("feed", 1),
            ("ada", 1),
            ("street", 1),
            ("see", 1),
            ("plan", 1),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        assert_eq!(f, want);
        let quoted = word_frequencies("Apples.\n\n> Pears pears.\n", false, false);
        assert_eq!(
            quoted,
            [Frequency {
                text: "apples".into(),
                value: 1
            }]
        );
    }

    #[test]
    fn cloud_words_dont_overlap() {
        let words: Vec<Frequency> = (1..=30)
            .map(|i| Frequency {
                text: "w".repeat(i % 7 + 2),
                value: 31 - i,
            })
            .collect();
        let measure = |t: &str, size: f32| {
            let w = t.len() as f32 * size * 0.6;
            (w / 2., w / 2., size * 0.7, size * 0.2)
        };
        let placed = layout_cloud(&words, 800., 400., 1, measure);
        assert_eq!(placed.len(), 30);
        let ink = |p: &Placed| {
            let (l, r, a, d) = measure(&p.text, p.size);
            (p.x - l, p.x + r, p.y - a, p.y + d)
        };
        for (i, p) in placed.iter().enumerate() {
            let (l, r, t, b) = ink(p);
            assert!(
                l >= -400. && r <= 400. && t >= -200. && b <= 200.,
                "{p:?} outside the box"
            );
            for q in &placed[i + 1..] {
                let (l2, r2, t2, b2) = ink(q);
                assert!(
                    r <= l2 || r2 <= l || b <= t2 || b2 <= t,
                    "{p:?} overlaps {q:?}"
                );
            }
        }
        assert!(placed[0].size > placed[29].size);
    }

    #[test]
    fn sections_for_clouds_include_subsections() {
        let text = "Intro.\n\n# A\n\nx\n\n## B\n\ny\n\n# C\n";
        let s = cloud_sections(text);
        let labels: Vec<&str> = s.iter().map(|s| s.0.as_str()).collect();
        assert_eq!(labels, ["Before the first heading", "A", "\u{2003}B", "C"]);
        assert_eq!(&text[s[1].1.clone()], "# A\n\nx\n\n## B\n\ny\n\n");
    }

    #[test]
    fn numbers() {
        assert_eq!(thousands(1234567), "1,234,567");
        assert_eq!(thousands(999), "999");
        assert_eq!(reading_minutes(0), 1);
        assert_eq!(reading_minutes(1000), 4);
        assert_eq!(chart_range(&[100, 105]), (90., 110.));
    }
}
