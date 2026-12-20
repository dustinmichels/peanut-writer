//! Editing commands for the ribbon and the keyboard: inline marks, line styles, callouts,
//! Clear Formatting, code blocks, list indent and inline math. None reaches into the front
//! matter, nor puts marks into code, math or tables, where they'd be text.

use super::*;
use crate::items::Block;

/// The inline styles at the cursor, for the ribbon's active states.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub highlight: bool,
    pub code: bool,
}

/// The styles Clear Formatting takes off.
const STYLES: u16 = md::BOLD | md::ITALIC | md::STRIKE | md::HIGHLIGHT | md::CODE;

type Changes = Vec<(Range<usize>, String)>;

/// A styled piece of a line, in document offsets: a span (`**x**`, `` `x` ``, a link) or a
/// math or link-target run (open and close 0).
struct Node {
    outer: Range<usize>,
    open: usize,
    close: usize,
    flags: u16,
}

/// A list item's first line.
#[derive(Clone)]
struct ItemLine {
    line: usize,
    /// The quotes it's in.
    depth: usize,
    /// Columns of the marker and of the text, after the quote markers.
    indent: usize,
    content: usize,
    /// An ordered item's number: its bytes and value.
    num: Option<(Range<usize>, u64)>,
}

fn leading(t: &str) -> &str {
    &t[..t.len() - t.trim_start_matches([' ', '\t']).len()]
}

/// The width of white space, a tab running to the next multiple of four.
fn columns(ws: &str) -> usize {
    ws.chars()
        .fold(0, |c, ch| if ch == '\t' { c + 4 - c % 4 } else { c + 1 })
}

/// The quote markers (`>`, a space or tab after) text starts with: up to `depth` of them,
/// their count and where they end.
fn quote_marks(text: &str, depth: usize) -> (usize, usize) {
    let b = text.as_bytes();
    let (mut n, mut at) = (0, 0);
    while n < depth {
        let ws = leading(&text[at..]).len();
        if b.get(at + ws) != Some(&b'>') {
            break;
        }
        at += ws + 1;
        if matches!(b.get(at), Some(b' ' | b'\t')) {
            at += 1;
        }
        n += 1;
    }
    (n, at)
}

/// A line's leading white space, then its heading marks or one quote marker (`> `).
fn line_prefix(t: &str) -> Range<usize> {
    let ws = leading(t).len();
    let rest = &t[ws..];
    let n = rest.bytes().take_while(|&b| b == b'#').count();
    let end = if (1..=6).contains(&n) && rest[n..].starts_with([' ', '\t']) {
        rest.len() - rest[n..].trim_start().len()
    } else if let Some(r) = rest.strip_prefix('>') {
        1 + usize::from(r.starts_with([' ', '\t']))
    } else {
        0
    };
    ws..ws + end
}

/// A table row's cells, trimmed (none for the `|---|` row): split at `|`s not escaped or in code.
fn table_cells(t: &str) -> Vec<Range<usize>> {
    let b = t.as_bytes();
    let mut bars = vec![];
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'`' => {
                let n = b[i..].iter().take_while(|&&c| c == b'`').count();
                let tick = "`".repeat(n);
                i = t[i + n..]
                    .find(&tick)
                    .map_or(i + n - 1, |j| i + n + j + n - 1);
            }
            b'|' => bars.push(i),
            _ => {}
        }
        i += 1;
    }
    let mut edges = vec![0];
    edges.extend(bars.iter().flat_map(|&p| [p, p + 1]));
    edges.push(t.len());
    let cells: Vec<Range<usize>> = edges
        .chunks(2)
        .map(|c| {
            let s = &t[c[0]..c[1]];
            let a = c[0] + s.len() - s.trim_start().len();
            a..a.max(c[0] + s.trim_end().len())
        })
        .filter(|r| !r.is_empty())
        .collect();
    if cells.iter().all(|r| {
        t[r.clone()]
            .bytes()
            .all(|c| matches!(c, b'-' | b':' | b' '))
    }) {
        return vec![];
    }
    cells
}

/// Where an offset goes through replacements sorted by start; `after` puts it after text
/// inserted right at it.
fn map_pos(p: usize, changes: &Changes, after: bool) -> usize {
    let mut delta = 0isize;
    for (r, s) in changes {
        if r.start > p {
            break;
        }
        if r.start == p && !(r.is_empty() && after) {
            continue;
        }
        if p < r.end {
            return (r.start as isize + delta) as usize + if after { s.len() } else { 0 };
        }
        delta += s.len() as isize - r.len() as isize;
    }
    (p as isize + delta) as usize
}

/// Changes in the order `splice` takes them: by start, an insertion before a replacement there.
fn sorted(mut changes: Changes) -> Changes {
    changes.sort_by_key(|c| (c.0.start, c.0.end));
    changes
}

impl Editor {
    /// Where the text begins, past the front matter.
    fn body_start(&self) -> usize {
        let l = self.body_line();
        if self.lines[l].kind == Kind::Meta {
            self.text.len()
        } else {
            self.lines[l].start
        }
    }

    /// Line l is indented code: four columns in, after a blank line or at the text's start, and
    /// not in a list.
    fn indented_code(&self, l: usize) -> bool {
        let indented = |i: usize| {
            !matches!(
                self.lines[i].kind,
                Kind::Blank | Kind::Meta | Kind::Fence | Kind::Code | Kind::MathFence | Kind::Math
            ) && columns(leading(self.line_text(i))) >= 4
        };
        if !indented(l) {
            return false;
        }
        let mut j = l;
        while j > 0 && indented(j - 1) {
            j -= 1;
        }
        if j == 0 || self.lines[j - 1].kind == Kind::Meta {
            return true;
        }
        if self.lines[j - 1].kind != Kind::Blank {
            return false; // a paragraph's next line
        }
        // shortcut: a list counts only when its item heads the paragraph above the blank lines.
        let mut k = j - 1;
        while k > 0 && (self.lines[k].kind == Kind::Blank || indented(k)) {
            k -= 1;
        }
        loop {
            match self.lines[k].kind {
                Kind::Bullet | Kind::Ordered => return false,
                Kind::Blank | Kind::Meta => return true,
                _ if k == 0 => return true,
                _ => k -= 1,
            }
        }
    }

    /// Front matter, code or math, where marks would be text.
    fn raw_line(&self, l: usize) -> bool {
        matches!(
            self.lines[l].kind,
            Kind::Meta | Kind::Fence | Kind::Code | Kind::MathFence | Kind::Math
        ) || self.indented_code(l)
    }

    /// The selected lines a line style can go on: not front matter, code, math, tables or
    /// pictures (`# `, `> ` or `- ` would be text, or break them), nor, of several lines, the
    /// blank lines beside those (`> ` there would make an empty quote).
    fn styled_lines(&self) -> Vec<usize> {
        let (l0, l1) = self.sel_lines();
        let raw = |l: usize| {
            l < self.lines.len()
                && (self.raw_line(l) || matches!(self.lines[l].kind, Kind::Table | Kind::Image))
        };
        (l0..=l1)
            .filter(|&l| {
                !raw(l)
                    && (l0 == l1
                        || self.lines[l].kind != Kind::Blank
                        || !(l.checked_sub(1).is_some_and(raw) || raw(l + 1)))
            })
            .collect()
    }

    /// Line l's styled pieces.
    fn nodes(&self, l: usize) -> Vec<Node> {
        let line = &self.lines[l];
        let text = self.line_text(l);
        let (segs, spans) = md::inline(text, md::prefix_len(text, line.kind)..text.len());
        let at = |r: Range<usize>| line.start + r.start..line.start + r.end;
        let runs = segs
            .into_iter()
            .filter(|s| s.flags & (md::MATH | md::URL) != 0)
            .map(|s| Node {
                outer: at(s.range),
                open: 0,
                close: 0,
                flags: s.flags & (md::MATH | md::URL),
            });
        spans
            .into_iter()
            .map(|s| Node {
                outer: at(s.outer),
                open: s.open,
                close: s.close,
                flags: s.flags,
            })
            .chain(runs)
            .collect()
    }

    /// The innermost span styled `flag` around from–to: reaching to it from the left (`left`:
    /// a cursor just after one is in it) or from it on.
    fn around(&self, from: usize, to: usize, left: bool, flag: u16) -> Option<Node> {
        self.nodes(self.line_of(from))
            .into_iter()
            .filter(|n| {
                let r = &n.outer;
                n.flags & flag != 0
                    && n.open > 0
                    && r.end >= to
                    && if left {
                        r.start < from && from <= r.end
                    } else {
                        r.start <= from && from < r.end
                    }
            })
            .min_by_key(|n| n.outer.len())
    }

    /// A span's marks for `flag` (`***x***` gives two each side for bold, one for italic).
    fn marks_of(n: &Node, flag: u16) -> Changes {
        let (o, c) = if n.flags == md::BOLD | md::ITALIC && flag & (md::BOLD | md::ITALIC) != 0 {
            let k = if flag == md::ITALIC { 1 } else { 2 };
            (k, k)
        } else {
            (n.open, n.close)
        };
        let r = &n.outer;
        vec![
            (r.start..r.start + o, String::new()),
            (r.end - c..r.end, String::new()),
        ]
    }

    /// from–to grown over the code, math, link or style it would cut: marks can't open in one
    /// and close outside it.
    fn snap(&self, r: Range<usize>) -> Range<usize> {
        let (mut a, mut b) = (r.start, r.end);
        for n in self.nodes(self.line_of(r.start)) {
            let o = &n.outer;
            if o.start < r.start && r.start < o.end && o.end <= r.end {
                a = a.min(o.start);
            }
            if o.start >= r.start && o.start < r.end && r.end < o.end {
                b = b.max(o.end);
            }
        }
        a..b
    }

    /// Marks around r, and none of the same style inside, which would close them early
    /// (bolding `a **b** c` gives `**a b c**`).
    fn wrap(&self, r: Range<usize>, s: &str, flag: u16) -> Changes {
        let mut out = vec![(r.start..r.start, s.to_string())];
        for n in self.nodes(self.line_of(r.start)) {
            if n.flags & flag != 0 && n.open > 0 && r.start <= n.outer.start && n.outer.end <= r.end
            {
                out.extend(Self::marks_of(&n, flag));
            }
        }
        out.push((r.end..r.end, s.to_string()));
        out
    }

    /// Where line l's text starts: past its quote markers, list marker or heading marks, and a
    /// note's `[^1]:`.
    fn text_start(&self, l: usize) -> usize {
        let text = self.line_text(l);
        let mut p = quote_marks(text, usize::MAX).1;
        if let Some(i) = md::list_item(&text[p..]) {
            p += i.content;
        } else if let Some((_, n)) = md::heading(&text[p..]) {
            p += n;
        }
        let rest = &text[p..];
        if let Some(label) = rest.strip_prefix("[^")
            && let Some(end) = label.find("]:")
            && !label[..end].contains([']', ' '])
        {
            p += 2 + end + 2;
        }
        p
    }

    /// The stretches of text from–to takes in: one per line of a paragraph, heading, quote or
    /// list item, one per table cell, without their marks and the white space around. Figures,
    /// captions, the table of contents and page breaks are left as written.
    fn text_spans(&self, from: usize, to: usize) -> Vec<Range<usize>> {
        let mut out = vec![];
        for l in self.line_of(from)..=self.line_of(to) {
            let line = &self.lines[l];
            if self.raw_line(l)
                || matches!(line.kind, Kind::Blank | Kind::Rule | Kind::Image)
                || self.is_atomic(l)
            {
                continue;
            }
            let block = self.block_at(l).map(|b| &b.block);
            let text = self.line_text(l);
            let pieces = match block {
                Some(Block::Table { .. }) if line.kind == Kind::Table => table_cells(text),
                Some(
                    Block::Picture
                    | Block::Grid { .. }
                    | Block::Table { .. }
                    | Block::Math
                    | Block::Toc
                    | Block::PageBreak,
                ) => continue,
                _ if line.kind == Kind::Table => table_cells(text),
                _ => {
                    let mut end = text.trim_end().len();
                    if let Kind::Heading(_) = line.kind {
                        // A closing `##`.
                        let h = text[..end].trim_end_matches('#');
                        if h.len() < end && h.ends_with([' ', '\t']) {
                            end = h.len();
                        }
                    }
                    std::iter::once(self.text_start(l)..end).collect()
                }
            };
            for r in pieces {
                let (a, b) = (
                    (line.start + r.start).max(from),
                    (line.start + r.end).min(to),
                );
                if a >= b {
                    continue;
                }
                let s = &self.text[a..b];
                let (a, b) = (
                    a + s.len() - s.trim_start().len(),
                    b - (s.len() - s.trim_end().len()),
                );
                if a < b {
                    out.push(a..b);
                }
            }
        }
        out
    }

    /// The word at or beside an offset.
    fn word_around(&self, p: usize) -> Option<Range<usize>> {
        let line = &self.lines[self.line_of(p)];
        let w = |c: &char| c.is_alphanumeric() || *c == '_';
        let back: usize = self.text[line.start..p]
            .chars()
            .rev()
            .take_while(w)
            .map(char::len_utf8)
            .sum();
        let on: usize = self.text[p..line.end]
            .chars()
            .take_while(w)
            .map(char::len_utf8)
            .sum();
        (back + on > 0).then(|| p - back..p + on)
    }

    /// Edits with the selection from–to mapped through: `from` after text inserted at it.
    fn apply(&mut self, changes: Changes, from: usize, to: usize, cx: &mut Context<Self>) {
        let changes = sorted(changes);
        let sel = (map_pos(from, &changes, true), map_pos(to, &changes, false));
        self.edit(changes, Some(sel), EditKind::Other, cx);
    }

    /// The inline styles at the cursor (or the selection's start).
    pub fn active_marks(&self) -> Marks {
        let pos = self.sel().start;
        let l = self.line_of(pos);
        let mut m = Marks::default();
        if self.raw_line(l) {
            return m;
        }
        for n in self.nodes(l) {
            if n.open > 0 && n.outer.start < pos && pos <= n.outer.end {
                m.bold |= n.flags & md::BOLD != 0;
                m.italic |= n.flags & md::ITALIC != 0;
                m.strike |= n.flags & md::STRIKE != 0;
                m.highlight |= n.flags & md::HIGHLIGHT != 0;
                m.code |= n.flags & md::CODE != 0;
            }
        }
        m
    }

    /// Bold (`**`), italic (`*`), strikethrough, highlight or code on the selection (or the
    /// word at the cursor), or off where it has it. Over several lines or table cells, each
    /// one's text; code, math and the front matter stay as written. Pressed twice, it undoes.
    pub fn toggle_inline(&mut self, marker: &str, cx: &mut Context<Self>) {
        let flag = match marker {
            "**" | "__" => md::BOLD,
            "*" | "_" => md::ITALIC,
            "~~" => md::STRIKE,
            "`" => md::CODE,
            "==" => md::HIGHLIGHT,
            _ => return,
        };
        let s = marker;
        let sel = self.sel();
        let body = self.body_start();
        let (mut from, mut to) = (sel.start, sel.end);
        if from < body {
            if to <= body {
                return;
            }
            from = body;
        }
        let l = self.line_of(from);
        let spans = if from < to {
            self.text_spans(from, to)
        } else {
            vec![]
        };
        if l != self.line_of(to) || spans.len() > 1 {
            if spans.is_empty() {
                return;
            }
            let snapped: Vec<_> = spans.into_iter().map(|r| self.snap(r)).collect();
            let styled: Vec<_> = snapped
                .iter()
                .map(|r| self.around(r.start, r.end, false, flag))
                .collect();
            let changes = if styled.iter().all(Option::is_some) {
                styled
                    .iter()
                    .flatten()
                    .flat_map(|n| Self::marks_of(n, flag))
                    .collect()
            } else {
                snapped
                    .iter()
                    .zip(&styled)
                    .filter(|(_, n)| n.is_none())
                    .flat_map(|(r, _)| self.wrap(r.clone(), s, flag))
                    .collect()
            };
            let (a, b) = (snapped[0].start, snapped[snapped.len() - 1].end);
            return self.apply(changes, a, b, cx);
        }
        let pair = from == to && self.empty_pair(from, s, flag);
        // In code or math marks would be text; but for an empty pair that made the line a fence.
        if self.raw_line(l)
            && !(pair
                && self.lines[l].kind == Kind::Fence
                && self.block_at(l).is_some_and(|b| b.lines.start == l))
        {
            return;
        }
        let n = s.len();
        if pair {
            let changes = vec![
                (from - n..from, String::new()),
                (from..from + n, String::new()),
            ];
            return self.edit(changes, Some((from - n, from - n)), EditKind::Other, cx);
        }
        if from < to {
            // The text, without a line's marks (`> `, `- `) or the white space around.
            if let [r] = &spans[..] {
                (from, to) = (r.start, r.end);
            } else {
                let t = &self.text[from..to];
                from += t.len() - t.trim_start().len();
                to = to.max(from) - (t.len() - t.trim_end().len()).min(to - from);
            }
        }
        let inside = self.around(from, from, true, flag).or_else(|| {
            (from < to)
                .then(|| self.around(from, to, false, flag))
                .flatten()
        });
        if let Some(node) = inside {
            let changes = sorted(Self::marks_of(&node, flag));
            let sel = (map_pos(from, &changes, false), map_pos(to, &changes, false));
            return self.edit(changes, Some(sel), EditKind::Other, cx);
        }
        if from == to
            && let Some(w) = self.word_around(from)
        {
            (from, to) = (w.start, w.end);
        }
        // In inline code or math, or a link's target, marks would be text.
        for node in self.nodes(l) {
            let o = &node.outer;
            if node.flags & (md::CODE | md::MATH) != 0 && o.start < from && o.end > to {
                return;
            }
            if node.flags & md::URL != 0 && o.start <= from && o.end >= to {
                return;
            }
        }
        if from == to {
            return self.edit(
                vec![(from..from, s.repeat(2))],
                Some((from + n, from + n)),
                EditKind::Other,
                cx,
            );
        }
        let r = self.snap(from..to);
        let changes = self.wrap(r.clone(), s, flag);
        self.apply(changes, r.start, r.end, cx);
    }

    /// Whether pos is between an empty pair pressing `s` left (`**|**`; `*|*` in `***|***`,
    /// not in `**|**`), to be taken away again.
    fn empty_pair(&self, pos: usize, s: &str, flag: u16) -> bool {
        let c = s.as_bytes()[0];
        let b = self.text.as_bytes();
        let before = b[..pos].iter().rev().take_while(|&&x| x == c).count();
        let after = b[pos..].iter().take_while(|&&x| x == c).count();
        let enough = if s.len() == 1 && c != b'`' {
            before % 2 == 1
        } else {
            before >= s.len()
        };
        before == after && enough && self.around(pos, pos, true, flag).is_none()
    }

    /// Takes bold, italic, strikethrough, highlight and code marks off the selection: those it
    /// holds both of. With none to take off (or no selection), the quote or callout around the
    /// cursor becomes normal text. Links stay.
    pub fn clear_formatting(&mut self, cx: &mut Context<Self>) {
        let sel = self.sel();
        let (from, to) = (sel.start.max(self.body_start()), sel.end);
        let mut changes = vec![];
        if from < to {
            for l in self.line_of(from)..=self.line_of(to) {
                if self.raw_line(l) {
                    continue;
                }
                for n in self.nodes(l) {
                    if n.flags & STYLES != 0 && from <= n.outer.start && n.outer.end <= to {
                        let r = &n.outer;
                        changes.push((r.start..r.start + n.open, String::new()));
                        changes.push((r.end - n.close..r.end, String::new()));
                    }
                }
            }
        }
        if changes.is_empty() {
            let changes = self.unquote_at(self.line_of(self.head));
            return self.edit(changes, None, EditKind::Other, cx);
        }
        self.apply(changes, from, to, cx);
    }

    /// The quote around line l as normal text: its own `>` off each of its lines (those of
    /// quotes around it kept, lazy lines as they are), and, for a callout, its `[!KIND]` gone,
    /// a title kept as a paragraph of its own.
    pub(crate) fn unquote_at(&self, l: usize) -> Changes {
        let n = self.lines.len();
        let depth = |i: usize| {
            if matches!(
                self.lines[i].kind,
                Kind::Meta | Kind::Fence | Kind::Code | Kind::MathFence | Kind::Math
            ) {
                0
            } else {
                quote_marks(self.line_text(i), usize::MAX).0
            }
        };
        let lazy = |i: usize| self.lines[i].kind == Kind::Para && depth(i) == 0;
        let has_text = |i: usize| {
            let t = self.line_text(i);
            !t[quote_marks(t, usize::MAX).1..].trim().is_empty()
        };
        // The quote paragraph above a run of lazy lines, with at least d markers.
        let lazy_head = |i: usize, d: usize| {
            let mut k = i;
            while k > 0 && lazy(k) {
                k -= 1;
            }
            (depth(k) >= d && has_text(k)).then_some(k)
        };
        let mut l = l;
        if depth(l) == 0 {
            match lazy(l).then(|| lazy_head(l, 1)).flatten() {
                Some(k) => l = k,
                None => return vec![],
            }
        }
        let d = depth(l);
        let mut a = l;
        while a > 0 {
            if depth(a - 1) >= d {
                a -= 1;
            } else if let Some(k) = lazy(a - 1).then(|| lazy_head(a - 1, d)).flatten() {
                a = k;
            } else {
                break;
            }
        }
        let mut b = l;
        while b + 1 < n && (depth(b + 1) >= d || (lazy(b + 1) && has_text(b))) {
            b += 1;
        }
        let first = self.line_text(a);
        let callout = items::callout(&first[quote_marks(first, d).1..]);
        let mut changes = vec![];
        for i in a..=b {
            let line = &self.lines[i];
            let t = self.line_text(i);
            let keep = quote_marks(t, d - 1).1;
            let at = line.start + keep;
            if i == a
                && let Some((_, title)) = callout
            {
                if title.is_empty() {
                    changes.push((
                        line.start..(line.end + 1).min(self.text.len()),
                        String::new(),
                    ));
                } else {
                    let rest = format!("{title}\n{}", t[..keep].trim_end());
                    changes.push((at..line.end, rest));
                }
            } else {
                let m = quote_marks(&t[keep..], 1).1;
                if m > 0 {
                    changes.push((at..at + m, String::new()));
                }
            }
        }
        changes
    }

    /// Makes the selected lines a heading, quote, list, code block or plain text (a quote or
    /// list again, plain text). Code, math, tables and pictures stay as they are.
    pub fn set_block_style(&mut self, style: BlockStyle, cx: &mut Context<Self>) {
        if style == BlockStyle::CodeBlock {
            return self.toggle_code_block(cx);
        }
        let list = matches!(style, BlockStyle::BulletList | BlockStyle::NumberedList);
        let mut lines = self.styled_lines();
        if list && lines.len() > 1 {
            lines.retain(|&l| self.lines[l].kind != Kind::Blank);
        }
        let filled: Vec<usize> = lines
            .iter()
            .copied()
            .filter(|&l| self.lines[l].kind != Kind::Blank)
            .collect();
        let all = |k: Kind| !filled.is_empty() && filled.iter().all(|&l| self.lines[l].kind == k);
        let toggled_off = match style {
            BlockStyle::Quote => all(Kind::Quote),
            BlockStyle::BulletList => all(Kind::Bullet),
            BlockStyle::NumberedList => all(Kind::Ordered),
            _ => false,
        };
        let mut changes = Vec::new();
        for (n, &l) in lines.iter().enumerate() {
            let line = &self.lines[l];
            let text = &self.text[line.start..line.end];
            // Blank lines between the selected paragraphs stay blank, not empty headings.
            if matches!(style, BlockStyle::Heading(_))
                && lines.len() > 1
                && line.kind == Kind::Blank
            {
                continue;
            }
            let item =
                md::list_item(text).filter(|_| matches!(line.kind, Kind::Bullet | Kind::Ordered));
            let old = match item {
                Some(i) if list && !toggled_off => i.indent..i.content,
                Some(i) => 0..i.content,
                None => line_prefix(text),
            };
            let new = match style {
                _ if toggled_off => String::new(),
                BlockStyle::Heading(h) => format!("{} ", "#".repeat(h.clamp(1, 6) as usize)),
                BlockStyle::Quote => "> ".into(),
                BlockStyle::BulletList => "- ".into(),
                BlockStyle::NumberedList => format!("{}. ", n + 1),
                BlockStyle::Normal | BlockStyle::CodeBlock => String::new(),
            };
            if text[old.clone()] != new {
                changes.push((line.start + old.start..line.start + old.end, new));
            }
        }
        self.edit(changes, None, EditKind::Other, cx);
    }

    /// Fences the selected lines (with a fence longer than any in them, which would close it
    /// early), or takes the fences off the code block the cursor is in.
    fn toggle_code_block(&mut self, cx: &mut Context<Self>) {
        let (l0, l1) = self.sel_lines();
        let l0 = l0.max(self.body_line());
        if l0 > l1 || self.lines[l0].kind == Kind::Meta {
            return;
        }
        let mut changes = Vec::new();
        if matches!(self.lines[l0].kind, Kind::Code | Kind::Fence) {
            let Some(b) = self.block_at(l0) else { return };
            let open = b.lines.start;
            let last = b.lines.end - 1;
            let close = (last > open && self.lines[last].kind == Kind::Fence).then_some(last);
            for f in [Some(open), close].into_iter().flatten() {
                let line = &self.lines[f];
                let end = (line.end + 1).min(self.text.len());
                changes.push((line.start..end, String::new()));
            }
        } else {
            let longest = (l0..=l1)
                .filter_map(|l| {
                    let t = self.line_text(l);
                    let t = t
                        .strip_prefix(leading(t))
                        .filter(|_| leading(t).len() <= 3)?;
                    let n = t.bytes().take_while(|&b| b == b'`').count();
                    (n >= 3).then_some(n + 1)
                })
                .max()
                .unwrap_or(3);
            let fence = "`".repeat(longest);
            let (a, b) = (self.lines[l0].start, self.lines[l1].end);
            let p = a + fence.len() + 1;
            changes.push((a..a, format!("{fence}\n")));
            changes.push((b..b, format!("\n{fence}")));
            return self.edit(changes, Some((p, p)), EditKind::Other, cx);
        }
        self.edit(changes, None, EditKind::Other, cx);
    }

    /// Makes the quote the cursor is in (from any of its lines; outside one, the selected
    /// lines as a new quote) a callout of `kind`: its `[!KIND]` added, or changed (keeping its
    /// title) if it has one.
    pub fn set_callout(&mut self, kind: &str, cx: &mut Context<Self>) {
        let quoted = |e: &Self, l: usize| {
            e.line_text(l)
                .trim_start_matches([' ', '\t'])
                .starts_with('>')
        };
        let marker = format!("[!{}]", kind.to_uppercase());
        self.transact(cx, |e, cx| {
            if !quoted(e, e.line_of(e.head)) {
                if e.styled_lines().is_empty() {
                    return;
                }
                e.set_block_style(BlockStyle::Quote, cx);
            }
            let mut first = e.line_of(e.sel().start);
            while first > 0 && quoted(e, first - 1) {
                first -= 1;
            }
            let t = e.line_text(first);
            let start = e.lines[first].start;
            let p = quote_marks(t, 1).1;
            let old = t[p..].strip_prefix("[!").and_then(|k| {
                let end = k.find(']')?;
                let ok = k.starts_with(|c: char| c.is_ascii_alphabetic())
                    && k[..end]
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '_' || c == '-');
                ok.then_some(start + p..start + p + 2 + end + 1)
            });
            let change = match old {
                Some(r) => (r, marker),
                None => (start..start, format!("> {marker}\n")),
            };
            e.edit(vec![change], None, EditKind::Other, cx);
        });
    }

    /// The list item starting on line l (in quotes or not).
    fn item_line(&self, l: usize) -> Option<ItemLine> {
        if !matches!(
            self.lines.get(l)?.kind,
            Kind::Bullet | Kind::Ordered | Kind::Quote
        ) {
            return None;
        }
        let t = self.line_text(l);
        let (depth, q) = quote_marks(t, usize::MAX);
        let rest = &t[q..];
        let it = md::list_item(rest)?;
        let indent = columns(&rest[..it.indent]);
        let space = columns(leading(&rest[it.marker.end..]));
        let space = if space == 0 || space > 4 { 1 } else { space };
        let at = self.lines[l].start + q + it.marker.start;
        Some(ItemLine {
            line: l,
            depth,
            indent,
            content: indent + it.marker.len() + space,
            num: it.number.map(|n| (at..at + it.marker.len() - 1, n)),
        })
    }

    /// Line l's text after `depth` quote markers, or None when it has fewer (it's outside).
    fn quoted_text(&self, l: usize, depth: usize) -> Option<&str> {
        let t = self.line_text(l);
        let raw = matches!(
            self.lines[l].kind,
            Kind::Fence | Kind::Code | Kind::MathFence | Kind::Math
        );
        let (n, at) = quote_marks(t, depth);
        (raw || n == depth).then(|| &t[at..])
    }

    /// Up from item `it`: the item before it at its level, and the item it's nested in.
    fn list_above(&self, it: &ItemLine) -> (Option<ItemLine>, Option<ItemLine>) {
        let mut sibling = None;
        let mut j = it.line;
        while j > 0 {
            j -= 1;
            let Some(rest) = self.quoted_text(j, it.depth) else {
                break;
            };
            if rest.trim().is_empty() {
                continue;
            }
            if let Some(o) = self.item_line(j).filter(|o| o.depth == it.depth) {
                if it.indent >= o.content {
                    return (sibling, Some(o));
                }
                if o.indent <= it.indent && sibling.is_none() {
                    sibling = Some(o);
                }
                continue;
            }
            // Other text: an item's (indented, or a lazy line) goes on; a paragraph or
            // heading of its own ends the list.
            let cols = columns(leading(rest));
            let starts = j == 0
                || self
                    .quoted_text(j - 1, it.depth)
                    .is_none_or(|t| t.trim().is_empty());
            let lone = self.lines[j].kind != Kind::Para || starts;
            if cols <= it.indent && lone && !self.raw_line(j) {
                break;
            }
        }
        (sibling, None)
    }

    /// The last line of item `it`, with its sub-items and other content.
    fn item_end(&self, it: &ItemLine) -> usize {
        let mut end = it.line;
        let mut blank = false;
        for j in it.line + 1..self.lines.len() {
            let Some(rest) = self.quoted_text(j, it.depth) else {
                break;
            };
            if rest.trim().is_empty() {
                blank = true;
                continue;
            }
            let lazy = !blank && self.lines[j].kind == Kind::Para && self.item_line(j).is_none();
            if columns(leading(rest)) >= it.content || lazy {
                end = j;
                blank = false;
            } else {
                break;
            }
        }
        end
    }

    /// The item after `it` at its level.
    fn next_sibling(&self, it: &ItemLine) -> Option<ItemLine> {
        let mut j = self.item_end(it) + 1;
        while self
            .quoted_text(j.min(self.lines.len() - 1), it.depth)
            .is_some_and(|t| t.trim().is_empty())
            && j < self.lines.len()
        {
            j += 1;
        }
        let o = self.item_line(j).filter(|o| o.depth == it.depth)?;
        self.list_above(&o)
            .0
            .is_some_and(|s| s.line == it.line)
            .then_some(o)
    }

    /// New numbers for the ordered items after `it` counting on from it, as Enter leaves them
    /// (`offset` -2 when it ends the list): CodeMirror's renumberList.
    fn renumber_after(&self, it: &ItemLine, offset: i64) -> Changes {
        let mut out = vec![];
        let Some((_, mut prev)) = it.num.clone() else {
            return out;
        };
        let mut cur = it.clone();
        while let Some(next) = self.next_sibling(&cur) {
            let Some((r, n)) = next.num.clone() else {
                break;
            };
            if n != prev + 1 {
                break;
            }
            out.push((r, (prev as i64 + 2 + offset).to_string()));
            prev = n;
            cur = next;
        }
        out
    }

    /// Enter: continues a list or quote (renumbering the ordered items after), or ends it on an
    /// empty item.
    pub(crate) fn newline(&mut self, cx: &mut Context<Self>) {
        let sel = self.sel();
        let l = self.line_of(sel.start);
        let line = &self.lines[l];
        let text = self.line_text(l);
        let col = sel.start - line.start;
        let (r, insert) = md::newline(text, line.kind, col);
        let it = self.item_line(l).filter(|i| i.num.is_some());
        let q = md::quote_prefix(text);
        let content = md::list_item(&text[q..]).map_or(usize::MAX, |i| q + i.content);
        if r.is_empty() {
            let p = sel.start + insert.len();
            let mut changes = vec![(sel, insert)];
            if let Some(it) = it.filter(|_| col >= content) {
                changes.extend(self.renumber_after(&it, 0));
            }
            self.edit(sorted(changes), Some((p, p)), EditKind::Other, cx);
        } else {
            let r = line.start + r.start..line.start + r.end;
            let mut changes = vec![(r.clone(), insert)];
            if let Some(it) = it {
                changes.extend(self.renumber_after(&it, -2));
            }
            self.edit(
                sorted(changes),
                Some((r.start, r.start)),
                EditKind::Other,
                cx,
            );
        }
    }

    /// Tab/⇧Tab on a list item: nests it under the item before it (`more`), or lifts it to its
    /// parent's level, with its sub-items and the selected lines after it; numbers follow (a
    /// nested item carries on the sub-list it joins, or starts one at 1). The first item and a
    /// top-level one stay. False off a list item.
    fn indent_list(&mut self, more: bool, cx: &mut Context<Self>) -> bool {
        let (l0, l1) = self.sel_lines();
        let Some(it) = self.item_line(l0) else {
            return false;
        };
        let (prev, parent) = self.list_above(&it);
        let mut changes = vec![];
        let (target, number) = if more {
            let Some(prev) = prev else { return true };
            // Joining a sub-list the item before has already.
            let sub = (prev.line + 1..it.line)
                .rev()
                .filter_map(|j| self.item_line(j))
                .find(|o| {
                    o.depth == it.depth && self.list_above(o).1.is_some_and(|p| p.line == prev.line)
                });
            match sub {
                Some(s) => (s.indent, s.num.map_or(1, |n| n.1 + 1)),
                None => (prev.content, 1),
            }
        } else {
            let Some(parent) = parent else { return true };
            // The items after it in its sub-list become its own, starting at 1.
            if let Some((r, _)) = self.next_sibling(&it).and_then(|n| n.num) {
                changes.push((r, "1".to_string()));
            }
            (parent.indent, parent.num.map_or(1, |n| n.1 + 1))
        };
        if let Some((r, _)) = &it.num {
            changes.push((r.clone(), number.to_string()));
        }
        let delta = target as isize - it.indent as isize;
        for j in it.line..=l1.max(self.item_end(&it)) {
            let t = self.line_text(j);
            let from = self.lines[j].start + quote_marks(t, it.depth).1;
            let rest = &self.text[from..self.lines[j].end];
            let ws = leading(rest);
            if ws.len() == rest.len() {
                continue;
            }
            let insert = " ".repeat((columns(ws) as isize + delta).max(0) as usize);
            if insert != ws {
                changes.push((from..from + ws.len(), insert));
            }
        }
        self.edit(sorted(changes), None, EditKind::Other, cx);
        true
    }

    /// Tab, ⌘]: nests a list item, else indents the selected lines.
    pub fn indent(&mut self, cx: &mut Context<Self>) {
        if !self.indent_list(true, cx) {
            self.shift_lines(true, cx);
        }
    }

    /// ⇧Tab, ⌘[: lifts a list item out a level, else outdents the selected lines.
    pub fn outdent(&mut self, cx: &mut Context<Self>) {
        if !self.indent_list(false, cx) {
            self.shift_lines(false, cx);
        }
    }

    fn shift_lines(&mut self, more: bool, cx: &mut Context<Self>) {
        let (l0, l1) = self.sel_lines();
        let mut changes = Vec::new();
        for l in l0.max(self.body_line())..=l1 {
            if self.lines[l].kind == Kind::Meta {
                continue;
            }
            let text = self.line_text(l);
            let unit = md::indent_unit(text.trim_start());
            let start = self.lines[l].start;
            if more {
                changes.push((start..start, " ".repeat(unit)));
            } else {
                let n = text.bytes().take_while(|&b| b == b' ').count().min(unit);
                changes.push((start..start + n, String::new()));
            }
        }
        self.edit(changes, None, EditKind::Other, cx);
    }

    /// Wraps text selected within a line in `$…$`, the text left selected, and tells whether
    /// it did: not with no such selection, in the front matter, code or math, nor where `$…$`
    /// wouldn't read whole (holding a `$`, ending in a `\`, a digit right after).
    pub fn make_inline_math(&mut self, cx: &mut Context<Self>) -> bool {
        let sel = self.sel();
        let l = self.line_of(sel.start);
        let text = &self.text[sel.clone()];
        let tex = text.trim();
        if tex.is_empty() || l != self.line_of(sel.end) || self.raw_line(l) {
            return false;
        }
        let a = sel.start + text.len() - text.trim_start().len();
        let b = a + tex.len();
        let in_code = self.nodes(l).into_iter().any(|n| {
            n.flags & (md::CODE | md::MATH) != 0 && n.outer.start <= a && b <= n.outer.end
        });
        // Read as the math parser reads it: a backslash escapes what follows.
        let mut bare = String::new();
        let mut chars = tex.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                if chars.next().is_none() {
                    bare.push(c);
                }
            } else {
                bare.push(c);
            }
        }
        let digit_after = self.text[b..].starts_with(|c: char| c.is_ascii_digit());
        if in_code || bare.contains('$') || bare.ends_with('\\') || digit_after {
            return false;
        }
        self.edit(
            vec![(a..a, "$".into()), (b..b, "$".into())],
            Some((a + 1, b + 1)),
            EditKind::Other,
            cx,
        );
        true
    }

    /// ⇧⌘\: to the bracket matching the one beside the cursor.
    pub(crate) fn matching_bracket(&mut self, cx: &mut Context<Self>) {
        let h = self.head;
        let found = self
            .bracket_match(h, false)
            .or_else(|| self.bracket_match(h, true))
            .or_else(|| h.checked_sub(1).and_then(|p| self.bracket_match(p, true)))
            .or_else(|| {
                (h < self.text.len())
                    .then(|| self.bracket_match(h + 1, false))
                    .flatten()
            });
        if let Some((start, end)) = found {
            let to = if start == h { end + 1 } else { end };
            self.move_to(to, false, cx);
        }
    }

    /// The bracket before pos (`forward` false) or at it, and where its match is: (bracket's
    /// start, match's start). CodeMirror's matchBrackets, by text.
    fn bracket_match(&self, pos: usize, forward: bool) -> Option<(usize, usize)> {
        let b = self.text.as_bytes();
        let at = if forward { pos } else { pos.checked_sub(1)? };
        let c = *b.get(at)?;
        let (open, close, dir) = match c {
            b'(' => (b'(', b')', 1),
            b'[' => (b'[', b']', 1),
            b'{' => (b'{', b'}', 1),
            b')' => (b')', b'(', -1),
            b']' => (b']', b'[', -1),
            b'}' => (b'}', b'{', -1),
            _ => return None,
        };
        let mut depth = 0;
        let mut i = at as isize;
        // shortcut: as CodeMirror, it looks no further than 10000 characters.
        for _ in 0..10_000 {
            i += dir;
            let Some(&x) = usize::try_from(i).ok().and_then(|i| b.get(i)) else {
                break;
            };
            if x == open {
                depth += 1;
            } else if x == close {
                if depth == 0 {
                    return Some((at, i as usize));
                }
                depth -= 1;
            }
        }
        None
    }

    /// ⌘U/⇧⌘U: back to the selection before (or on to the one after), or, the last step being
    /// an edit, undo (redo) it, as CodeMirror's undoSelection.
    pub(crate) fn undo_selection(&mut self, redo: bool, cx: &mut Context<Self>) {
        let mut undo = std::mem::take(&mut self.sel_undo);
        let mut redo_stack = std::mem::take(&mut self.sel_redo);
        let (from, to) = if redo {
            (&mut redo_stack, &mut undo)
        } else {
            (&mut undo, &mut redo_stack)
        };
        let Some((a, h)) = from.pop() else {
            (self.sel_undo, self.sel_redo) = (undo, redo_stack);
            return if redo { self.redo(cx) } else { self.undo(cx) };
        };
        to.push((self.anchor, self.head));
        // `select` records the step; this one is already in the stacks.
        self.select(a, h, cx);
        (self.sel_undo, self.sel_redo) = (undo, redo_stack);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `f` on `doc` with the selection marked `‸…‸` (or a cursor `‸`), and gives the text
    /// after with the selection marked, as old commands.test.ts.
    fn run(
        cx: &mut gpui::TestAppContext,
        doc: &str,
        f: impl FnOnce(&mut Editor, &mut Context<Editor>),
    ) -> String {
        let marks: Vec<usize> = doc
            .match_indices('‸')
            .enumerate()
            .map(|(i, (p, _))| p - i * '‸'.len_utf8())
            .collect();
        let text = doc.replace('‸', "");
        let (a, b) = (marks[0], *marks.last().unwrap());
        let (editor, cx) = cx.add_window_view(move |window, cx| Editor::new(&text, window, cx));
        editor.update(cx, |e, cx| {
            e.select(a, b, cx);
            f(e, cx);
        });
        editor.read_with(cx, |e, _| {
            let r = e.sel();
            let t = &e.text;
            let mid = if r.is_empty() {
                String::new()
            } else {
                format!("{}‸", &t[r.clone()])
            };
            format!("{}‸{mid}{}", &t[..r.start], &t[r.end..])
        })
    }

    // Select All then a line style: code blocks, display math and tables stay as they are,
    // and a code comment keeps its `#`.
    #[gpui::test]
    fn line_styles_leave_code_math_and_tables(cx: &mut gpui::TestAppContext) {
        let doc = "‸Text\n\n```py\n# comment\n```\n\n$$\nx\n$$\n\n| a |\n|---|\n| b |\n‸";
        let keep = "```py\n# comment\n```\n\n$$\nx\n$$\n\n| a |\n|---|\n| b |\n";
        let style = |s: BlockStyle| {
            move |e: &mut Editor, cx: &mut Context<Editor>| e.set_block_style(s, cx)
        };
        assert_eq!(
            run(cx, doc, style(BlockStyle::Heading(1))),
            format!("# ‸Text\n\n{keep}‸")
        );
        assert_eq!(
            run(cx, doc, style(BlockStyle::Quote)),
            format!("> ‸Text\n\n{keep}‸")
        );
        assert_eq!(
            run(cx, doc, style(BlockStyle::BulletList)),
            format!("- ‸Text\n\n{keep}‸")
        );
        assert_eq!(
            run(cx, "```py\n#‸ comment\n```", style(BlockStyle::Normal)),
            "```py\n#‸ comment\n```"
        );
        // A fence longer than any in the code.
        assert_eq!(
            run(cx, "‸a\n````\nb\n````‸", style(BlockStyle::CodeBlock)),
            "`````\n‸a\n````\nb\n````\n`````"
        );
    }

    // Clearing a quote's formatting takes off its own `>`s only (an outer quote's stay), and a
    // callout's marker line, keeping its title as a paragraph.
    #[gpui::test]
    fn unquote(cx: &mut gpui::TestAppContext) {
        let clear = |e: &mut Editor, cx: &mut Context<Editor>| {
            let c = e.unquote_at(e.line_of(e.head));
            e.edit(c, None, EditKind::Other, cx)
        };
        assert_eq!(
            run(cx, "> a\nlazy\n>b‸\n\nafter", clear),
            "a\nlazy\nb‸\n\nafter"
        );
        assert_eq!(run(cx, "> [!NOTE]\n> a‸", clear), "a‸");
        assert_eq!(run(cx, "> [!TIP] Title\n> a‸", clear), "Title\n\na‸");
        assert_eq!(run(cx, "> x\n>\n> > a\n> > b‸", clear), "> x\n>\n> a\n> b‸");
        assert_eq!(run(cx, "> > [!NOTE] T\n> > a‸", clear), "> T\n>\n> a‸");
        // From a lazy line too.
        assert_eq!(run(cx, "> a\nla‸zy", clear), "a\nla‸zy");
    }

    // A callout is made from text, a blank line or a quote (from any of its lines), and another
    // kind replaces its marker, keeping its title.
    #[gpui::test]
    fn callouts(cx: &mut gpui::TestAppContext) {
        let set =
            |k: &'static str| move |e: &mut Editor, cx: &mut Context<Editor>| e.set_callout(k, cx);
        assert_eq!(run(cx, "‸", set("Note")), "> [!NOTE]\n> ‸");
        assert_eq!(run(cx, "Hi‸", set("Tip")), "> [!TIP]\n> Hi‸");
        assert_eq!(run(cx, "> a\n> b‸", set("Note")), "> [!NOTE]\n> a\n> b‸");
        assert_eq!(
            run(cx, "> [!NOTE] Title\n> b‸", set("Warning")),
            "> [!WARNING] Title\n> b‸"
        );
        assert_eq!(run(cx, "‸a\nb‸", set("tip")), "> [!TIP]\n> ‸a\n> b‸");
    }

    // Styles go on the text selected, so they read as styles: not around a line's marks or
    // white space, not cutting into code, nor into code blocks or the front matter. Pressed
    // twice, they undo.
    #[gpui::test]
    fn toggle_mark(cx: &mut gpui::TestAppContext) {
        let cases = [
            ("‸> a quote‸", "> **‸a quote‸**"),
            ("say ‸two words ‸now", "say **‸two words‸** now"),
            ("‸- item‸", "- **‸item‸**"),
            ("‸a `co‸de` b", "**‸a `code`‸** b"),
            ("a ‸**bold**‸ b", "a ‸bold‸ b"),
            ("```\ncode x‸\n```", "```\ncode x‸\n```"),
            ("    code x‸", "    code x‸"),
            (
                "---\ntitle: ‸X‸\n---\n\nText",
                "---\ntitle: ‸X‸\n---\n\nText",
            ),
            (
                "| a | b |\n|---|---|\n| ‸c | d‸ |",
                "| a | b |\n|---|---|\n| **‸c** | **d‸** |",
            ),
            // The word at the cursor; marks of the style inside go.
            ("a wo‸rd b", "a **‸word‸** b"),
            ("‸a **b** c‸", "**‸a b c‸**"),
            // Nothing in inline code, math or a link's target.
            ("`co‸de`", "`co‸de`"),
            ("[a](ur‸l)", "[a](ur‸l)"),
        ];
        for (doc, want) in cases {
            assert_eq!(
                run(cx, doc, |e, cx| e.toggle_inline("**", cx)),
                want,
                "{doc}"
            );
        }
        let twice = |m: &'static str| {
            move |e: &mut Editor, cx: &mut Context<Editor>| {
                e.toggle_inline(m, cx);
                e.toggle_inline(m, cx);
            }
        };
        // Not `****` (a rule) or `~~~~` (a code fence, taking the rest with it).
        assert_eq!(run(cx, "a\n\n‸\n\nb", twice("**")), "a\n\n‸\n\nb");
        assert_eq!(run(cx, "a\n\n‸\n\nb", twice("~~")), "a\n\n‸\n\nb");
        assert_eq!(run(cx, "a **‸** b", twice("*")), "a **‸** b");
        // ⌘I writes `*x*`.
        let (editor, cx) = cx.add_window_view(|window, cx| Editor::new("a b", window, cx));
        cx.update(|window, cx| {
            init(cx);
            window.focus(&editor.focus_handle(cx), cx)
        });
        editor.update(cx, |e, cx| e.select(2, 3, cx));
        cx.simulate_keystrokes("cmd-i");
        editor.read_with(cx, |e, _| {
            assert_eq!(e.text, "a *b*");
            assert_eq!(
                e.active_marks(),
                Marks {
                    italic: true,
                    ..Marks::default()
                }
            );
        });
    }

    // Clear Formatting takes off only the marks wholly selected, never links; with no
    // selection it only unquotes.
    #[gpui::test]
    fn clear_formatting_rules(cx: &mut gpui::TestAppContext) {
        let clear = |e: &mut Editor, cx: &mut Context<Editor>| e.clear_formatting(cx);
        assert_eq!(run(cx, "‸**a** [b](u) `c`‸", clear), "‸a [b](u) c‸");
        assert_eq!(run(cx, "**a ‸b** c‸", clear), "**a ‸b** c‸");
        assert_eq!(run(cx, "> **b‸**", clear), "**b‸**");
    }

    #[gpui::test]
    fn inline_math_guards(cx: &mut gpui::TestAppContext) {
        let math = |e: &mut Editor, cx: &mut Context<Editor>| {
            e.make_inline_math(cx);
        };
        assert_eq!(run(cx, "a ‸x+1 ‸b", math), "a $‸x+1‸$ b");
        assert_eq!(run(cx, "‸a$b‸", math), "‸a$b‸");
        assert_eq!(run(cx, "‸a\\‸", math), "‸a\\‸");
        assert_eq!(run(cx, "‸x‸2", math), "‸x‸2");
        assert_eq!(run(cx, "`‸x‸`", math), "`‸x‸`");
        assert_eq!(run(cx, "```\n‸x‸\n```", math), "```\n‸x‸\n```");
    }

    // Tab nests an item under the one before it, with its sub-items, numbers following;
    // ⇧Tab lifts it back. The first item stays.
    #[gpui::test]
    fn list_indent(cx: &mut gpui::TestAppContext) {
        let more = |e: &mut Editor, cx: &mut Context<Editor>| e.indent(cx);
        let less = |e: &mut Editor, cx: &mut Context<Editor>| e.outdent(cx);
        assert_eq!(run(cx, "- a‸\n- b", more), "- a‸\n- b");
        assert_eq!(run(cx, "- a\n- b‸\n  - c", more), "- a\n  - b‸\n    - c");
        assert_eq!(run(cx, "1. a\n2. b‸\n3. c", more), "1. a\n   1. b‸\n3. c");
        assert_eq!(
            run(cx, "1. a\n   1. x\n2. b‸", more),
            "1. a\n   1. x\n   2. b‸"
        );
        assert_eq!(
            run(cx, "1. a\n   1. b‸\n   2. c", less),
            "1. a\n2. b‸\n   1. c"
        );
        assert_eq!(run(cx, "- a‸", less), "- a‸");
        assert_eq!(run(cx, "> - a\n> - b‸", more), "> - a\n>   - b‸");
        // Off a list, the lines indent.
        assert_eq!(run(cx, "a‸", more), "  a‸");
    }

    // Enter in an ordered list renumbers the items after it; ending it on an empty item too.
    #[gpui::test]
    fn enter_renumbers(cx: &mut gpui::TestAppContext) {
        let enter = |e: &mut Editor, cx: &mut Context<Editor>| e.newline(cx);
        assert_eq!(
            run(cx, "1. a‸\n2. b\n3. c", enter),
            "1. a\n2. ‸\n3. b\n4. c"
        );
        assert_eq!(run(cx, "1. a\n2. ‸\n3. b", enter), "1. a\n‸\n2. b");
    }

    #[gpui::test]
    fn matching_bracket_and_selection_undo(cx: &mut gpui::TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| Editor::new("f(a [b] c)", window, cx));
        cx.update(|window, cx| {
            init(cx);
            window.focus(&editor.focus_handle(cx), cx)
        });
        let head = |cx: &mut gpui::VisualTestContext| editor.read_with(cx, |e, _| e.head);
        editor.update(cx, |e, cx| e.select(1, 1, cx));
        cx.simulate_keystrokes("cmd-shift-\\");
        assert_eq!(head(cx), 10);
        cx.simulate_keystrokes("cmd-shift-\\");
        assert_eq!(head(cx), 1);
        cx.simulate_keystrokes("cmd-u");
        assert_eq!(head(cx), 10);
        cx.simulate_keystrokes("cmd-shift-u");
        assert_eq!(head(cx), 1);
    }
}
