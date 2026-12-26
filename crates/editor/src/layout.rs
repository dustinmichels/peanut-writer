//! How one source line looks: its style, the text shown (marks hidden or not), and its shaped layout.

use crate::markdown::{self as md, Kind};
use gpui::{
    Font, FontStyle, FontWeight, Hsla, RenderImage, ShapedLine, SharedString, StrikethroughStyle,
    TextRun, UnderlineStyle, WindowTextSystem, WrappedLine, font, px,
};
use std::ops::Range;
use std::sync::Arc;
use theme::{MONO_FONT, UI_FONT, WRITING_FONT, theme};

/// A picture's loading state, as far as the layout cares.
#[derive(Clone)]
pub enum Picture {
    Loading,
    Failed,
    Ready(Arc<RenderImage>),
}

impl Picture {
    pub fn key(&self) -> u64 {
        match self {
            Picture::Loading => 1,
            Picture::Failed => 2,
            Picture::Ready(img) => {
                let s = img.size(0);
                3 ^ (s.width.0 as u64) << 8 ^ (s.height.0 as u64) << 32
            }
        }
    }
}

/// Everything a line's layout depends on.
pub struct Input<'a> {
    pub text: &'a str,
    pub kind: Kind,
    /// View → Markdown: shows every mark, in mono.
    pub show_markdown: bool,
    pub width: f32,
    /// The front matter's title, author and date, on its first line.
    pub meta: Option<(String, String, String)>,
    pub picture: Option<Picture>,
    /// What the line is drawn as while its marks are hidden, when it's part of a block.
    pub block: BlockInput,
    /// Inline pieces drawn as something else while the marks are hidden.
    pub subs: Vec<Sub>,
    /// Misspelled words (line-relative), underlined however the line shows.
    pub spell: Vec<Range<usize>>,
    /// A callout's tint, for its band and rule.
    pub tint: Option<Hsla>,
}

/// A block line's look while its marks are hidden.
#[derive(Clone)]
pub enum BlockInput {
    None,
    /// A block's line drawn by its first line: no height.
    Collapsed,
    /// A picture alone on its line, at 0 (left), 0.5 (center) or 1 (right), and its caption
    /// as it reads.
    Picture {
        align: f32,
        caption: Cell,
    },
    /// A figure's pictures, the room in each row (see `blocks::grid_rows`), and the caption.
    Grid {
        pictures: Vec<Picture>,
        rows: Vec<usize>,
        caption: Cell,
    },
    /// A table's rows (the first the header), column alignments (see `items::table_rows`),
    /// and the caption.
    Table {
        rows: Vec<Vec<Cell>>,
        aligns: Vec<i8>,
        caption: Cell,
    },
    /// A display equation, typeset: its badge ("Equation 2"), its label ("@eq:x" or "Not
    /// numbered") and its number, if it has one.
    Math {
        picture: Picture,
        badge: String,
        label: String,
        number: Option<u32>,
    },
    /// The table of contents bar.
    Toc {
        title: String,
        depth: u8,
    },
}

/// A table cell as it reads: its text, and its runs (byte length, `md` flags or `BROKEN`).
pub type Cell = (String, Vec<(usize, u16)>);

/// Text as one plain run.
pub fn plain(text: String) -> Cell {
    let runs = vec![(text.len(), 0)];
    (text, runs)
}

/// A table cell's (or caption's) run that's a broken reference or citation (red).
pub const BROKEN: u16 = 1 << 15;

/// A cell's runs in `st`; one empty run if it has none.
fn cell_runs(parts: &[(usize, u16)], st: &Style) -> Vec<TextRun> {
    let t = theme();
    let mut runs: Vec<TextRun> = parts
        .iter()
        .map(|&(len, flags)| {
            let mut r = run(len, st, flags & !BROKEN);
            if flags & BROKEN != 0 {
                r.color = t.danger;
                r.background_color = Some(t.danger.opacity(0.12));
            }
            r
        })
        .collect();
    if runs.is_empty() {
        runs.push(run(0, st, 0));
    }
    runs
}

/// An inline piece (line-relative source range) shown as other text.
#[derive(Clone)]
pub struct Sub {
    pub range: Range<usize>,
    pub text: String,
    pub style: SubStyle,
}

#[derive(Clone)]
pub enum SubStyle {
    /// A cross-reference or citation.
    Pill,
    /// One that's broken (red).
    Broken,
    /// A citation, drawn a little smaller; broken (red) if true.
    Cite(bool),
    /// A footnote mark's number.
    Note,
    /// Inline math, typeset: drawn over the room its text leaves.
    Math(Picture),
}

#[allow(clippy::large_enum_variant)] // one per line, shaped rarely
pub enum Widget {
    None,
    Bullet {
        x: f32,
        glyph: ShapedLine,
    },
    Rule,
    /// `\pagebreak`, drawn as a tag between two lines.
    PageBreak {
        tag: ShapedLine,
    },
    /// Pictures in a grid: each with its (x, y, w, h) from the line's top-left; and the
    /// caption, centered at caption_y.
    Grid {
        pictures: Vec<(Picture, f32, f32, f32, f32)>,
        caption: WrappedLine,
        caption_y: f32,
    },
    /// A table: each column's x (and the right edge), the row height, its cells (row, column,
    /// x offset in the column, text), and the caption below.
    Table {
        cols: Vec<f32>,
        row_h: f32,
        rows: usize,
        cells: Vec<(usize, usize, f32, ShapedLine)>,
        caption: WrappedLine,
    },
    /// A display equation, centered under a bar with its badge and label; its number at the
    /// right.
    Math {
        picture: Picture,
        w: f32,
        h: f32,
        badge: ShapedLine,
        label: ShapedLine,
        number: Option<ShapedLine>,
    },
    /// The table of contents bar: its heading and depth.
    Toc {
        title: ShapedLine,
        depth: ShapedLine,
    },
    Card {
        title: WrappedLine,
        title_lh: f32,
        meta: WrappedLine,
    },
    Picture {
        picture: Picture,
        top: f32,
        width: f32,
        height: f32,
        caption: WrappedLine,
        /// Where the picture sits: 0 left, 0.5 center, 1 right.
        align: f32,
    },
}

/// A shaped line.
pub struct Shaped {
    /// The shown text, soft-wrapped; None for a line drawn whole as a widget.
    pub text: Option<WrappedLine>,
    /// The shown pieces of the source: (source start, shown start, length).
    map: Vec<(usize, usize, usize)>,
    /// Where each wrapped row starts, in shown text.
    rows: Vec<usize>,
    pub font_size: f32,
    pub lh: f32,
    pub pad_top: f32,
    pub inset: f32,
    pub height: f32,
    /// A tinted band behind the line (code, math, front matter).
    pub band: Option<Hsla>,
    /// A rule down the left edge, and its width (quotes, front matter).
    pub rule: Option<(Hsla, f32)>,
    pub widget: Widget,
    /// Inline pictures (typeset math): where they start in the shown text, and their size.
    pub images: Vec<(usize, Picture, f32, f32)>,
    /// Text drawn smaller than the line (citations): where it starts in the shown text, its x
    /// offset there, and the text.
    pub labels: Vec<(usize, f32, ShapedLine)>,
}

struct Style {
    family: &'static str,
    weight: FontWeight,
    italic: bool,
    size: f32,
    lh: f32,
    color: Hsla,
    pad_top: f32,
    inset: f32,
    band: Option<Hsla>,
    rule: Option<(Hsla, f32)>,
}

/// The height of an equation's bar (its badge and label) above it.
pub const MATH_BAR: f32 = 28.;

/// The base font size and line height factor.
pub fn base(show_markdown: bool) -> (f32, f32) {
    if show_markdown {
        (14., 1.6)
    } else {
        (16., 1.7)
    }
}

fn style(kind: Kind, md_mode: bool) -> Style {
    let t = theme();
    let (s, f) = base(md_mode);
    let mut st = Style {
        family: if md_mode { MONO_FONT } else { WRITING_FONT },
        weight: FontWeight::NORMAL,
        italic: false,
        size: s,
        lh: s * f,
        color: t.ink,
        pad_top: 0.,
        inset: 0.,
        band: None,
        rule: None,
    };
    let mono = |st: &mut Style, em: f32, band: Hsla, color: Hsla| {
        st.family = MONO_FONT;
        st.size = if md_mode { s } else { s * em };
        st.band = Some(band);
        st.inset = 12.;
        st.color = color;
    };
    match kind {
        Kind::Heading(n) => {
            let table = if md_mode {
                [(1.3, 1.5, 0.3), (1.15, 1.5, 0.2), (1.05, 1.5, 0.1)]
            } else {
                [(1.75, 1.35, 0.5), (1.4, 1.4, 0.4), (1.18, f, 0.3)]
            };
            let (em, lh, pad) = table.get(n as usize - 1).copied().unwrap_or((1., f, 0.));
            st.size = s * em;
            st.lh = st.size * lh;
            st.pad_top = st.size * pad;
            st.color = t.roast;
            st.weight = if n <= 2 {
                FontWeight::BOLD
            } else {
                FontWeight(650.)
            };
        }
        Kind::Quote => {
            st.color = t.quote;
            st.italic = !md_mode;
            st.inset = 17.;
            st.rule = Some((t.shell, 3.));
        }
        Kind::Bullet | Kind::Ordered => st.color = t.accent_ink,
        Kind::Fence => mono(&mut st, 0.86, t.code_bg, t.marks),
        Kind::Code => mono(&mut st, 0.8, t.code_bg, t.roast),
        Kind::MathFence => mono(&mut st, 0.94, t.math_bg, t.marks),
        Kind::Math => mono(&mut st, 0.94, t.math_bg, t.math),
        Kind::Table => {
            st.family = MONO_FONT;
            st.size = if md_mode { s } else { s * 0.86 };
        }
        Kind::Meta => {
            mono(&mut st, 0.86, t.cream.opacity(0.6), t.muted);
            st.rule = Some((t.border, 2.));
        }
        Kind::Rule => st.color = t.marks,
        Kind::Blank | Kind::Para | Kind::Image => {}
    }
    st
}

fn run(len: usize, st: &Style, flags: u16) -> TextRun {
    let t = theme();
    let mut f: Font = font(st.family);
    f.weight = if flags & md::BOLD != 0 {
        FontWeight::BOLD
    } else {
        st.weight
    };
    if st.italic || flags & md::ITALIC != 0 {
        f.style = FontStyle::Italic;
    }
    let mut r = TextRun {
        len,
        font: f,
        color: st.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    if flags & (md::CODE | md::MATH) != 0 {
        r.font.family = MONO_FONT.into();
        r.font.style = FontStyle::Normal;
        r.color = if flags & md::CODE != 0 {
            t.roast
        } else {
            t.math
        };
    }
    if flags & md::REF != 0 {
        r.font = font(UI_FONT);
        r.color = t.accent_ink;
        r.background_color = Some(t.hover);
    }
    if flags & md::FOOTNOTE != 0 {
        r.color = t.accent_ink;
    }
    if flags & md::HIGHLIGHT != 0 {
        r.background_color = Some(t.highlight);
    }
    if flags & md::CITE != 0 {
        r.color = t.accent_ink;
    }
    if flags & md::SPELL != 0 {
        r.underline = Some(UnderlineStyle {
            color: Some(t.danger),
            thickness: px(1.),
            wavy: true,
        });
    }
    if flags & md::STRIKE != 0 {
        r.strikethrough = Some(StrikethroughStyle {
            thickness: px(1.),
            color: None,
        });
    }
    if flags & md::MARK != 0 {
        r.color = if flags & md::URL != 0 {
            t.muted
        } else {
            t.marks
        };
    } else if flags & md::LINK != 0 {
        r.color = t.accent_ink;
        r.underline = Some(UnderlineStyle {
            color: Some(t.marks),
            thickness: px(1.),
            wavy: false,
        });
    }
    r
}

/// A citation's text cut to fit `max` wide, ending `…` and its closing bracket: after its last
/// whole citation (`;`) that fits, else its last whole word, else its last character.
fn fit_cite(text: &str, max: f32, width: impl Fn(&str) -> f32) -> String {
    if width(text) <= max {
        return text.to_string();
    }
    let bracketed = (text.starts_with('(') && text.ends_with(')'))
        || (text.starts_with('[') && text.ends_with(']'));
    let close = if bracketed {
        &text[text.len() - 1..]
    } else {
        ""
    };
    let body = &text[..text.len() - close.len()];
    let cut = |i: usize| {
        let head = body[..i].trim_end_matches([' ', ',']);
        let gap = if head.ends_with(';') { " " } else { "" };
        format!("{head}{gap}…{close}")
    };
    let words: Vec<usize> = body.match_indices(' ').map(|(i, _)| i).rev().collect();
    let by_cite = words.iter().filter(|&&i| body[..i].ends_with(';'));
    if let Some(s) = by_cite
        .chain(&words)
        .map(|&i| cut(i))
        .find(|s| width(s) <= max)
    {
        return s;
    }
    // One long word: the most characters that fit.
    let ends: Vec<usize> = body.char_indices().map(|(i, _)| i).skip(1).collect();
    let n = ends.partition_point(|&i| width(&cut(i)) <= max);
    cut(if n == 0 {
        ends.first().copied().unwrap_or(body.len())
    } else {
        ends[n - 1]
    })
}

/// A line out of sight (outside the focused section): no height, nothing drawn.
pub fn hidden() -> Shaped {
    Shaped {
        text: None,
        map: Vec::new(),
        rows: vec![0],
        font_size: 0.,
        lh: 0.,
        pad_top: 0.,
        inset: 0.,
        height: 0.,
        band: None,
        rule: None,
        widget: Widget::None,
        images: Vec::new(),
        labels: Vec::new(),
    }
}

/// A rough height for a line not shaped yet.
pub fn estimate(text: &str, kind: Kind, show_markdown: bool, width: f32) -> f32 {
    let st = style(kind, show_markdown);
    let chars = text.chars().count().max(1) as f32;
    let rows = (chars * st.size * 0.48 / (width - st.inset).max(50.)).ceil();
    match kind {
        Kind::Meta if !show_markdown => 0.,
        Kind::Image if !show_markdown => 200.,
        _ => st.pad_top + rows * st.lh,
    }
}

fn shape_one(
    ts: &WindowTextSystem,
    text: String,
    size: f32,
    runs: &[TextRun],
    wrap: Option<f32>,
) -> WrappedLine {
    ts.shape_text(SharedString::from(text), px(size), runs, wrap.map(px), None)
        .ok()
        .and_then(|mut v| (!v.is_empty()).then(|| v.swap_remove(0)))
        .unwrap_or_default()
}

pub(crate) fn shape_line(
    ts: &WindowTextSystem,
    text: String,
    size: f32,
    family: &'static str,
    color: Hsla,
) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: font(family),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    ts.shape_line(text.into(), px(size), &[run], None)
}

/// A widget's caption line height.
pub const CAPTION_LH: f32 = 18.;

/// A widget's caption, wrapped to the widget's inner width (`width - 24`), and the height its
/// rows past the first add.
fn shape_caption(ts: &WindowTextSystem, (text, parts): Cell, width: f32) -> (WrappedLine, f32) {
    let st = Style {
        family: UI_FONT,
        weight: FontWeight::NORMAL,
        italic: false,
        size: 12.,
        lh: CAPTION_LH,
        color: theme().muted,
        pad_top: 0.,
        inset: 0.,
        band: None,
        rule: None,
    };
    let runs = cell_runs(&parts, &st);
    let c = shape_one(ts, text, 12., &runs, Some((width - 24.).max(20.)));
    let extra = CAPTION_LH * c.wrap_boundaries().len() as f32;
    (c, extra)
}

pub fn shape(inp: &Input, ts: &WindowTextSystem) -> Shaped {
    let t = theme();
    let mut st = style(inp.kind, inp.show_markdown);
    let (s, _) = base(inp.show_markdown);
    let hidden = !inp.show_markdown;
    let text = inp.text;
    let mut out = Shaped {
        text: None,
        map: Vec::new(),
        rows: vec![0],
        font_size: st.size,
        lh: st.lh,
        pad_top: st.pad_top,
        inset: st.inset,
        height: 0.,
        band: inp.tint.map(|c| c.opacity(0.12)).or(st.band),
        rule: inp.tint.map(|c| (c, 3.)).or(st.rule),
        widget: Widget::None,
        images: Vec::new(),
        labels: Vec::new(),
    };

    // Lines drawn whole as something else while their Markdown is hidden.
    if hidden {
        let avail = inp.width - 24.;
        let caption_line = |c: &Cell| shape_caption(ts, c.clone(), inp.width);
        match &inp.block {
            BlockInput::Collapsed => return self::hidden(),
            BlockInput::Grid {
                pictures,
                rows,
                caption,
            } => {
                let gap = 8.;
                let (mut placed, mut y) = (Vec::new(), 18.);
                let mut rest = &pictures[..];
                for &room in rows {
                    let (row, more) = rest.split_at(room.min(rest.len()));
                    rest = more;
                    let cell = (avail - gap * (room - 1) as f32) / room as f32;
                    let mut row_h: f32 = 0.;
                    for (i, p) in row.iter().enumerate() {
                        let h = match p {
                            Picture::Ready(img) => {
                                let sz = img.size(0);
                                (cell * sz.height.0.max(1) as f32 / sz.width.0.max(1) as f32)
                                    .min(320.)
                            }
                            Picture::Loading => 100.,
                            Picture::Failed => 40.,
                        };
                        let x = 12. + i as f32 * (cell + gap);
                        placed.push((p.clone(), x, y, cell, h));
                        row_h = row_h.max(h);
                    }
                    y += row_h + gap;
                }
                let (caption, extra) = caption_line(caption);
                out.height = y + 8. + 18. + 22. + extra;
                out.widget = Widget::Grid {
                    pictures: placed,
                    caption,
                    caption_y: y + 4.,
                };
                return out;
            }
            BlockInput::Table {
                rows,
                aligns,
                caption,
            } => {
                let size = s * 0.88;
                let n = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                let mut cells = Vec::new();
                let mut natural = vec![24.0f32; n];
                for (r, row) in rows.iter().enumerate() {
                    let cell_st = Style {
                        family: WRITING_FONT,
                        weight: if r == 0 {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        },
                        italic: false,
                        size,
                        lh: size,
                        color: t.ink,
                        pad_top: 0.,
                        inset: 0.,
                        band: None,
                        rule: None,
                    };
                    for (c, (text, parts)) in row.iter().enumerate() {
                        let runs = cell_runs(parts, &cell_st);
                        let line = ts.shape_line(text.clone().into(), px(size), &runs, None);
                        natural[c] = natural[c].max(line.width().as_f32() + 20.);
                        cells.push((r, c, text, runs, line));
                    }
                }
                let total: f32 = natural.iter().sum();
                let scale = if total > inp.width {
                    inp.width / total
                } else {
                    1.
                };
                let mut cols = vec![0.];
                for w in &natural {
                    cols.push(cols.last().unwrap() + w * scale);
                }
                let cells = cells
                    .into_iter()
                    .map(|(r, c, text, runs, line)| {
                        let room = cols[c + 1] - cols[c] - 20.;
                        // Too wide for its column: cut to end in "…" (the table dialog shows it whole).
                        let line = if line.width().as_f32() > room {
                            let mut tail = runs[runs.len() - 1].clone();
                            tail.len = "…".len();
                            let ell = ts
                                .shape_line("…".into(), px(size), &[tail], None)
                                .width()
                                .as_f32();
                            let at = line
                                .index_for_x(px((room - ell).max(0.)))
                                .unwrap_or(text.len());
                            let at = text[..at].trim_end().len();
                            let mut cut = Vec::new();
                            let mut left = at;
                            for r in &runs {
                                if left == 0 && !cut.is_empty() {
                                    break;
                                }
                                let mut r = r.clone();
                                r.len = r.len.min(left);
                                left -= r.len;
                                cut.push(r);
                            }
                            cut.last_mut().unwrap().len += "…".len();
                            let s = format!("{}…", &text[..at]);
                            ts.shape_line(s.into(), px(size), &cut, None)
                        } else {
                            line
                        };
                        let free = (room - line.width().as_f32()).max(0.);
                        let dx = match aligns.get(c) {
                            Some(1) => free,
                            Some(2) => free / 2.,
                            _ => 0.,
                        };
                        (r, c, 10. + dx, line)
                    })
                    .collect();
                let row_h = size * 1.9;
                let (caption, extra) = caption_line(caption);
                out.height = 10. + row_h * rows.len() as f32 + 8. + 18. + 14. + extra;
                out.widget = Widget::Table {
                    cols,
                    row_h,
                    rows: rows.len(),
                    cells,
                    caption,
                };
                return out;
            }
            BlockInput::Math {
                picture,
                badge,
                label,
                number,
            } => {
                // Room for the number at the right, and as much at the left to stay centered.
                let avail = if number.is_some() { avail - 96. } else { avail };
                let (w, h) = match picture {
                    Picture::Ready(img) => {
                        // Typeset at twice the size drawn, for sharpness.
                        let sz = img.size(0);
                        let (w, h) = (sz.width.0 as f32 / 2., sz.height.0 as f32 / 2.);
                        let k = (avail / w.max(1.)).min(1.);
                        (w * k, h * k)
                    }
                    _ => (avail, st.lh),
                };
                out.height = MATH_BAR + h + 24.;
                out.widget = Widget::Math {
                    picture: picture.clone(),
                    w,
                    h,
                    badge: shape_line(ts, badge.clone(), 12., UI_FONT, t.roast),
                    label: shape_line(ts, label.clone(), 12., UI_FONT, t.muted),
                    number: number
                        .map(|n| shape_line(ts, format!("({n})"), s, WRITING_FONT, t.ink)),
                };
                return out;
            }
            BlockInput::Toc { title, depth } => {
                let title = if title.is_empty() {
                    "(no heading)"
                } else {
                    title
                };
                out.height = 44.;
                out.widget = Widget::Toc {
                    title: shape_line(ts, format!("☰  {title}"), 14., UI_FONT, t.roast),
                    depth: shape_line(
                        ts,
                        if *depth == 1 {
                            "Level 1 only ▾".into()
                        } else {
                            format!("Levels 1–{depth} ▾")
                        },
                        12.,
                        UI_FONT,
                        t.muted,
                    ),
                };
                return out;
            }
            BlockInput::None | BlockInput::Picture { .. } => {}
        }
        match inp.kind {
            Kind::Meta => {
                out.band = None;
                out.rule = None;
                let Some((title, author, date)) = &inp.meta else {
                    return out;
                };
                let (title, color) = if title.is_empty() {
                    ("Untitled", t.muted)
                } else {
                    (title.as_str(), t.roast)
                };
                let size = s * 1.4;
                let mut font = font(WRITING_FONT);
                font.weight = FontWeight::SEMIBOLD;
                let run = TextRun {
                    len: title.len(),
                    font,
                    color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let title = shape_one(ts, title.into(), size, &[run], Some(inp.width - 32.));
                let title_lh = size * 1.3;
                let meta = [author.as_str(), date.as_str()]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                let run = TextRun {
                    len: meta.len(),
                    font: gpui::font(UI_FONT),
                    color: t.muted,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let meta = shape_one(ts, meta, 13., &[run], Some(inp.width - 32.));
                out.height = 16.
                    + title_lh * (title.wrap_boundaries().len() + 1) as f32
                    + 24.
                    + 16.
                    + 20. * (meta.wrap_boundaries().len() + 1) as f32;
                out.widget = Widget::Card {
                    title,
                    title_lh,
                    meta,
                };
                return out;
            }
            Kind::Image => {
                if let Some((cap, path, frac)) = md::image_line(text) {
                    let picture = inp.picture.clone().unwrap_or(Picture::Loading);
                    let avail = inp.width - 24.;
                    let (w, h) = match &picture {
                        Picture::Ready(img) => {
                            let sz = img.size(0);
                            let (nw, nh) = (sz.width.0.max(1) as f32, sz.height.0.max(1) as f32);
                            let w = frac.map_or(nw, |f| f * avail).min(avail);
                            let h = w * nh / nw;
                            if h > 420. {
                                (420. * nw / nh, 420.)
                            } else {
                                (w, h)
                            }
                        }
                        Picture::Loading => (avail, 120.),
                        Picture::Failed => (avail, 0.),
                    };
                    let caption = match (&picture, &inp.block) {
                        (Picture::Failed, _) => {
                            plain(format!("Picture not found: {}", &text[path]))
                        }
                        (_, BlockInput::Picture { caption, .. }) => caption.clone(),
                        _ => plain(text[cap].to_string()),
                    };
                    let (caption, extra) = shape_caption(ts, caption, inp.width);
                    out.height = 6. + 12. + h + 8. + 18. + 12. + 10. + extra;
                    out.widget = Widget::Picture {
                        picture,
                        top: 18.,
                        width: w,
                        height: h,
                        caption,
                        align: match inp.block {
                            BlockInput::Picture { align, .. } => align,
                            _ => 0.5,
                        },
                    };
                    return out;
                }
            }
            Kind::Rule => {
                out.height = st.lh;
                out.widget = Widget::Rule;
                return out;
            }
            Kind::Para if md::is_page_break(text) => {
                out.height = st.lh * 1.5;
                out.widget = Widget::PageBreak {
                    tag: shape_line(ts, "Page break".into(), 12., UI_FONT, t.muted),
                };
                return out;
            }
            Kind::Fence => {
                // The language, small and to the right, on the code's band.
                let lang = md::fence_of(text).map_or("", |f| f.2.trim_start());
                let start = text.len() - lang.len();
                let size = s * 0.68;
                let run = TextRun {
                    len: lang.len(),
                    font: font(MONO_FONT),
                    color: t.muted,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped = shape_one(ts, lang.into(), size, &[run], None);
                out.inset = (inp.width - 12. - shaped.width().as_f32()).max(0.);
                out.text = Some(shaped);
                out.map.push((start, 0, lang.len()));
                out.font_size = size;
                out.lh = (size * 1.6).max(16.);
                out.height = out.lh;
                return out;
            }
            _ => {}
        }
    }

    // Styled runs over the source line.
    let mut segs: Vec<md::Seg> = Vec::new();
    match inp.kind {
        Kind::Para
        | Kind::Heading(_)
        | Kind::Quote
        | Kind::Bullet
        | Kind::Ordered
        | Kind::Table
        | Kind::Image => {
            let pre = md::prefix_len(text, inp.kind);
            let pre_flags = if inp.kind == Kind::Ordered {
                0
            } else {
                md::MARK
            };
            if pre > 0 {
                segs.push(md::Seg {
                    range: 0..pre,
                    flags: pre_flags,
                });
            }
            // A heading's closing `#`s are marks.
            let end = match inp.kind {
                Kind::Heading(_) => md::heading_end(text).max(pre),
                _ => text.len(),
            };
            segs.extend(md::inline(text, pre..end).0);
            if end < text.len() {
                segs.push(md::Seg {
                    range: end..text.len(),
                    flags: md::MARK,
                });
            }
            // A bullet, also in a quote (after its bar).
            let bullet = match inp.kind {
                Kind::Bullet => md::list_item(text).map(|item| (0., 0, item)),
                Kind::Quote => {
                    let q = md::quote_prefix(text);
                    md::list_item(&text[q..])
                        .filter(|item| item.number.is_none())
                        .map(|item| (st.inset, q, item))
                }
                _ => None,
            };
            if hidden && let Some((left, q, item)) = bullet {
                let x = left
                    + text[q..q + item.indent]
                        .chars()
                        .map(|c| if c == '\t' { 4 } else { 1 })
                        .sum::<usize>() as f32
                        * s
                        * 0.3;
                st.inset = x + s * 1.2;
                let glyph = shape_line(ts, "•".into(), st.size, WRITING_FONT, t.accent_ink);
                out.widget = Widget::Bullet { x, glyph };
            }
        }
        _ => segs.push(md::Seg {
            range: 0..text.len(),
            flags: 0,
        }),
    }

    // Misspelled words cut the runs they fall in.
    if !inp.spell.is_empty() {
        let mut cut = Vec::with_capacity(segs.len());
        for seg in segs {
            let mut at = seg.range.start;
            for r in &inp.spell {
                let (a, b) = (r.start.max(at), r.end.min(seg.range.end));
                if a >= b {
                    continue;
                }
                if a > at {
                    cut.push(md::Seg {
                        range: at..a,
                        flags: seg.flags,
                    });
                }
                cut.push(md::Seg {
                    range: a..b,
                    flags: seg.flags | md::SPELL,
                });
                at = b;
            }
            if at < seg.range.end {
                cut.push(md::Seg {
                    range: at..seg.range.end,
                    flags: seg.flags,
                });
            }
        }
        segs = cut;
    }

    // Subs start and end on run boundaries.
    if hidden {
        for at in inp.subs.iter().flat_map(|x| [x.range.start, x.range.end]) {
            if let Some(i) = segs
                .iter()
                .position(|g| g.range.start < at && at < g.range.end)
            {
                let g = segs[i].clone();
                segs[i].range.end = at;
                segs.insert(
                    i + 1,
                    md::Seg {
                        range: at..g.range.end,
                        flags: g.flags,
                    },
                );
            }
        }
    }

    let mut shown = String::with_capacity(text.len());
    let mut runs = Vec::with_capacity(segs.len());
    let mut skip_to = 0;
    for seg in segs {
        if seg.range.end <= skip_to {
            continue;
        }
        if hidden && let Some(sub) = inp.subs.iter().find(|x| x.range.start == seg.range.start) {
            // The piece shows as the sub's text, as one place for the cursor.
            out.map.push((sub.range.start, shown.len(), 0));
            let mut r = run(sub.text.len(), &st, 0);
            let mut filler = None;
            match &sub.style {
                SubStyle::Cite(broken) => {
                    // A line's runs share one size: the citation is shaped apart, smaller, and
                    // drawn over non-breaking figure spaces as wide.
                    let (size, color) = (
                        st.size * 0.85,
                        if *broken { t.danger } else { t.accent_ink },
                    );
                    let max = ((inp.width - st.inset) * 0.5).min(320.);
                    let text = fit_cite(&sub.text, max, |s| {
                        shape_line(ts, s.to_string(), size, UI_FONT, color)
                            .width()
                            .as_f32()
                    });
                    let label = shape_line(ts, text, size, UI_FONT, color);
                    let space = shape_line(ts, "\u{2007}".into(), st.size, UI_FONT, t.ink)
                        .width()
                        .as_f32()
                        .max(1.);
                    let w = label.width().as_f32() + 4.;
                    let n = (w / space).ceil().max(1.) as usize;
                    out.labels
                        .push((shown.len(), (n as f32 * space - w) / 2. + 2., label));
                    r.font = font(UI_FONT);
                    r.background_color = Some(if *broken {
                        t.danger.opacity(0.12)
                    } else {
                        t.hover
                    });
                    filler = Some("\u{2007}".repeat(n));
                }
                SubStyle::Pill | SubStyle::Broken => {
                    let broken = matches!(sub.style, SubStyle::Broken);
                    r.font = font(UI_FONT);
                    r.color = if broken { t.danger } else { t.accent_ink };
                    r.background_color = Some(if broken {
                        t.danger.opacity(0.12)
                    } else {
                        t.hover
                    });
                }
                SubStyle::Note => {
                    r.color = t.accent_ink;
                    r.font.weight = FontWeight::SEMIBOLD;
                }
                SubStyle::Math(p) => {
                    if let Picture::Ready(img) = p {
                        let sz = img.size(0);
                        let (mut w, mut h) = (sz.width.0 as f32 / 2., sz.height.0 as f32 / 2.);
                        if h > st.lh * 1.3 {
                            w *= st.lh * 1.3 / h;
                            h = st.lh * 1.3;
                        }
                        out.images.push((shown.len(), p.clone(), w, h));
                    }
                }
            }
            let piece = filler.as_deref().unwrap_or(&sub.text);
            r.len = piece.len();
            shown.push_str(piece);
            runs.push(r);
            skip_to = sub.range.end;
            continue;
        }
        if hidden && seg.flags & md::MARK != 0 {
            continue;
        }
        let Range { start, end } = seg.range;
        match out.map.last_mut() {
            Some((s0, d0, l)) if *s0 + *l == start => *l += end - start,
            _ => out.map.push((start, shown.len(), end - start)),
        }
        shown.push_str(&text[start..end]);
        runs.push(run(end - start, &st, seg.flags));
    }
    let wrapped = shape_one(
        ts,
        shown,
        st.size,
        &runs,
        Some((inp.width - st.inset).max(20.)),
    );
    let ul = &wrapped.unwrapped_layout;
    out.rows.extend(
        wrapped
            .wrap_boundaries()
            .iter()
            .map(|b| ul.runs[b.run_ix].glyphs[b.glyph_ix].index),
    );
    out.inset = st.inset;
    out.height = st.pad_top + st.lh * out.rows.len() as f32;
    out.text = Some(wrapped);
    out
}

impl Shaped {
    fn len(&self) -> usize {
        self.text.as_ref().map_or(0, |t| t.text.len())
    }

    /// Where a source offset shows; offsets in hidden marks show where the next shown text starts.
    pub fn to_shown(&self, src: usize) -> usize {
        for &(s, d, l) in &self.map {
            if src < s {
                return d;
            }
            if src <= s + l {
                return d + src - s;
            }
        }
        self.len()
    }

    /// The source offset at a shown one; between two pieces, the later (past hidden opening marks).
    pub fn to_source(&self, shown: usize) -> usize {
        // The last piece starting at or before it (a sub's piece, of no length, its start).
        let mut best = 0;
        for &(s, d, l) in &self.map {
            if d > shown {
                break;
            }
            best = s + (shown - d).min(l);
        }
        best
    }

    /// Where a shown index sits: (x, top), relative to the line's text origin.
    pub fn pos_of_shown(&self, shown: usize) -> (f32, f32) {
        let row = self.row_of(shown);
        (self.x_of(shown, row), self.pad_top + row as f32 * self.lh)
    }

    fn row_of(&self, shown: usize) -> usize {
        self.rows.partition_point(|&r| r <= shown).saturating_sub(1)
    }

    fn row_end(&self, row: usize) -> usize {
        self.rows.get(row + 1).copied().unwrap_or(self.len())
    }

    fn x_of(&self, shown: usize, row: usize) -> f32 {
        let Some(t) = &self.text else {
            return self.inset;
        };
        let ul = &t.unwrapped_layout;
        let x = (ul.x_for_index(shown) - ul.x_for_index(self.rows[row])).as_f32();
        self.inset + x
    }

    /// The caret's (x, top) for a source offset, relative to the line's text origin.
    pub fn caret(&self, src: usize) -> (f32, f32) {
        let shown = self.to_shown(src);
        let row = self.row_of(shown);
        (self.x_of(shown, row), self.pad_top + row as f32 * self.lh)
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// The caret's row, for moving up and down.
    pub fn caret_row(&self, src: usize) -> usize {
        self.row_of(self.to_shown(src))
    }

    /// The source offset nearest x on a wrapped row.
    pub fn index_at_row(&self, row: usize, x: f32) -> usize {
        let Some(t) = &self.text else { return 0 };
        let row = row.min(self.rows.len() - 1);
        let (start, end) = (self.rows[row], self.row_end(row));
        let ul = &t.unwrapped_layout;
        let mut i = ul
            .closest_index_for_x(px((x - self.inset).max(0.)) + ul.x_for_index(start))
            .clamp(start, end);
        // The end of a wrapped row is the start of the next: stay before its trailing space.
        if row + 1 < self.rows.len() && i == end {
            i = t.text[..end]
                .char_indices()
                .next_back()
                .map_or(start, |(j, _)| j.max(start));
        }
        self.to_source(i)
    }

    /// The source offset nearest a point relative to the line's text origin.
    pub fn index_at(&self, x: f32, y: f32) -> usize {
        let row = ((y - self.pad_top) / self.lh).floor().max(0.) as usize;
        self.index_at_row(row, x)
    }

    /// Selection rectangles (x0, y0, x1, y1) for a source range, relative to the text origin;
    /// `eol` adds the line break's width when the selection runs past the line's end.
    pub fn rects(&self, src: Range<usize>, eol: bool, width: f32) -> Vec<(f32, f32, f32, f32)> {
        if self.text.is_none()
            || matches!(
                self.widget,
                Widget::Card { .. }
                    | Widget::Picture { .. }
                    | Widget::Rule
                    | Widget::Grid { .. }
                    | Widget::Table { .. }
                    | Widget::Math { .. }
                    | Widget::Toc { .. }
            )
        {
            return vec![(0., 0., width, self.height)];
        }
        let (a, b) = (self.to_shown(src.start), self.to_shown(src.end));
        let mut out = Vec::new();
        for row in 0..self.rows.len() {
            let (rs, re) = (self.rows[row], self.row_end(row));
            let last = row + 1 == self.rows.len();
            let (s, e) = (a.max(rs), b.min(re));
            if s > e || (s == e && !(last && eol && b >= re)) {
                continue;
            }
            let y = self.pad_top + row as f32 * self.lh;
            let mut x1 = self.x_of(e, row);
            if (last && eol) || (!last && b > re) {
                x1 += self.font_size * 0.4;
            }
            out.push((self.x_of(s, row), y, x1, y + self.lh));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::fit_cite;

    fn fit(text: &str, max: usize) -> String {
        fit_cite(text, max as f32, |s| s.chars().count() as f32)
    }

    #[test]
    fn cuts_citations_whole_then_words_then_characters() {
        assert_eq!(fit("(Smith 2020)", 12), "(Smith 2020)");
        assert_eq!(
            fit("(Smith 2020; Jones and Brown 2021; Lee 2019)", 30),
            "(Smith 2020; …)"
        );
        assert_eq!(
            fit("(A very long title of a book, 2020)", 16),
            "(A very long…)"
        );
        assert_eq!(fit("Smith et al. (2020)", 10), "Smith et…");
        assert_eq!(fit("[Supercalifragilistic]", 8), "[Super…]");
    }
}
