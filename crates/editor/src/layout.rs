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
    /// Shows the line's Markdown marks (the cursor's line, or View → Markdown).
    pub revealed: bool,
    pub show_markdown: bool,
    pub width: f32,
    /// The front matter's title, author and date, on its first line.
    pub meta: Option<(String, String, String)>,
    pub picture: Option<Picture>,
}

pub enum Widget {
    None,
    Bullet {
        x: f32,
        glyph: ShapedLine,
    },
    Rule,
    Card {
        title: WrappedLine,
        title_lh: f32,
        meta: ShapedLine,
    },
    Picture {
        picture: Picture,
        top: f32,
        width: f32,
        height: f32,
        caption: ShapedLine,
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
    /// Right-aligns the text (a code fence's language).
    pub right: bool,
    pub widget: Widget,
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
        right: false,
        widget: Widget::None,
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

fn shape_line(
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

pub fn shape(inp: &Input, ts: &WindowTextSystem) -> Shaped {
    let t = theme();
    let mut st = style(inp.kind, inp.show_markdown);
    let (s, _) = base(inp.show_markdown);
    let hidden = !inp.revealed && !inp.show_markdown;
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
        band: st.band,
        rule: st.rule,
        right: false,
        widget: Widget::None,
    };

    // Lines drawn whole as something else while their Markdown is hidden.
    if hidden {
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
                let meta = shape_line(ts, meta, 13., UI_FONT, t.muted);
                out.height =
                    16. + title_lh * (title.wrap_boundaries().len() + 1) as f32 + 24. + 16. + 20.;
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
                    let caption = match picture {
                        Picture::Failed => format!("Picture not found: {}", &text[path]),
                        _ => text[cap].to_string(),
                    };
                    let caption = shape_line(ts, caption, 13., UI_FONT, t.muted);
                    out.height = 6. + 12. + h + 8. + 18. + 12. + 10.;
                    out.widget = Widget::Picture {
                        picture,
                        top: 18.,
                        width: w,
                        height: h,
                        caption,
                    };
                    return out;
                }
            }
            Kind::Rule => {
                out.height = st.lh;
                out.widget = Widget::Rule;
                return out;
            }
            Kind::Fence => {
                // The language, small and to the right, on the code's band.
                let lang = md::fence_of(text).map_or("", |f| f.2.trim());
                let start = lang.as_ptr() as usize - text.as_ptr() as usize;
                let size = s * 0.68;
                let run = TextRun {
                    len: lang.len(),
                    font: font(MONO_FONT),
                    color: t.muted,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                out.text = Some(shape_one(ts, lang.into(), size, &[run], None));
                out.map.push((start, 0, lang.len()));
                out.font_size = size;
                out.lh = (size * 1.6).max(16.);
                out.height = out.lh;
                out.right = true;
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
            segs.extend(md::inline(text, pre..text.len()).0);
            if hidden
                && inp.kind == Kind::Bullet
                && let Some(item) = md::list_item(text)
            {
                let x = text[..item.indent]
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

    let mut shown = String::with_capacity(text.len());
    let mut runs = Vec::with_capacity(segs.len());
    for seg in segs {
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
        let mut best = 0;
        for &(s, d, l) in &self.map {
            if shown >= d && shown <= d + l {
                best = s + shown - d;
                if shown < d + l {
                    break;
                }
            }
        }
        best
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
                Widget::Card { .. } | Widget::Picture { .. } | Widget::Rule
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

    /// The text's x offset within the line (right-aligned fence labels).
    pub fn align_x(&self, width: f32) -> f32 {
        match (&self.text, self.right) {
            (Some(t), true) => width - 12. - t.width().as_f32(),
            _ => 0.,
        }
    }
}
