//! A document as a single, self-contained web page (a port of the original's
//! internal/html): plain semantic HTML, styled from a template's
//! [`DocxStyle`], with pictures embedded as data URLs and math as SVG
//! pictures. Headings get ids, and the table of contents, cross-references
//! and footnotes link to what they point at.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::LazyLock;

use base64::Engine as _;
use regex::Regex;

use crate::doc::{self, Block, Document, Inline};
use crate::style::{DocxStyle, icon_text};

/// Renders `d` as an HTML page in style `st`. `title` is the page's title
/// when the front matter has none. `equations` draws each formula (LaTeX,
/// display) with text of the given size in pt as SVG, math in a line with its
/// baseline at the picture's middle, in the formulas' order; math without a
/// picture shows as its LaTeX source.
pub fn write(
    d: &Document,
    st: &DocxStyle,
    title: &str,
    equations: impl FnOnce(&[(String, bool)], f64) -> Vec<Option<String>>,
) -> String {
    let mut w = Writer {
        st: st.clone().with_paragraphs(&d.meta.paragraphs),
        out: String::new(),
        headings: HashMap::new(),
        toc: Vec::new(),
        placed: HashSet::new(),
        notes: Vec::new(),
        in_note: false,
        in_link: false,
        in_toc: false,
        images: HashMap::new(),
        math: HashMap::new(),
    };
    w.collect_headings(&d.blocks);
    w.draw_math(&d.blocks, equations);
    let m = d.meta.shown();
    w.title_block(&m);
    w.blocks(&d.blocks);
    w.footnotes();

    let page_title = match d.meta.title.trim() {
        "" => title,
        t => t,
    };
    let mut page = String::from(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n",
    );
    let _ = writeln!(page, "<title>{}</title>", esc(page_title));
    if !m.author.trim().is_empty() {
        let _ = writeln!(
            page,
            "<meta name=\"author\" content=\"{}\">",
            esc(m.author.trim())
        );
    }
    page.push_str("<meta name=\"generator\" content=\"Peanut Writer\">\n<style>\n");
    page.push_str(&w.css());
    page.push_str("</style>\n</head>\n<body>\n<article>\n");
    page.push_str(&w.out);
    page.push_str("</article>\n</body>\n</html>\n");
    page
}

struct Writer<'a> {
    st: DocxStyle,
    out: String,
    /// Each heading outside footnotes: (id, number).
    headings: HashMap<*const Block, (String, String)>,
    toc: Vec<TocEntry<'a>>,
    /// The ids given out: headings', then each label's on its first block (a
    /// label used twice marks only the first, as references resolve).
    placed: HashSet<String>,
    notes: Vec<String>,
    in_note: bool,
    /// Writing a link's text, where no other link can go.
    in_link: bool,
    /// Writing the table of contents, which leaves notes out.
    in_toc: bool,
    /// Path → data URL, "" when unreadable.
    images: HashMap<String, String>,
    /// (LaTeX, display) → picture; None when it can't be drawn.
    math: HashMap<(String, bool), Option<MathPic>>,
}

struct TocEntry<'a> {
    level: u8,
    id: String,
    number: String,
    heading: &'a Block,
}

/// Math drawn as SVG, its size in points.
struct MathPic {
    url: String,
    w: f64,
    h: f64,
}

impl<'a> Writer<'a> {
    /// Gives each heading outside footnotes its id (doc::heading_ids), and a
    /// number when the style numbers headings (levels 1–3), and lists them
    /// for the table of contents, before any is written: the table of
    /// contents can come first.
    fn collect_headings(&mut self, bs: &'a [Block]) {
        fn go<'a>(
            w: &mut Writer<'a>,
            bs: &'a [Block],
            ids: &mut std::vec::IntoIter<String>,
            counts: &mut [usize; 3],
        ) {
            for b in bs {
                match b.ty {
                    doc::HEADING => {
                        let level = b.level.clamp(1, 6);
                        let id = ids.next().unwrap_or_default();
                        let mut number = String::new();
                        if w.st.numbered_headings && level <= 3 {
                            let l = level as usize;
                            counts[l - 1] += 1;
                            counts[l..].fill(0);
                            number = w.st.heading_number(&counts[..l]);
                        }
                        w.placed.insert(id.clone());
                        if !doc::plain_text(&b.inlines).trim().is_empty() {
                            w.toc.push(TocEntry {
                                level,
                                id: id.clone(),
                                number: number.clone(),
                                heading: b,
                            });
                        }
                        w.headings.insert(b as *const Block, (id, number));
                    }
                    doc::LIST => b.items.iter().for_each(|i| go(w, i, ids, counts)),
                    doc::QUOTE => go(w, &b.children, ids, counts),
                    _ => {}
                }
            }
        }
        let mut ids = doc::heading_ids(bs).into_iter();
        go(self, bs, &mut ids, &mut [0; 3]);
    }

    /// ` id="label"` for the first block with label, else "". A label that
    /// is a heading's id or a footnote's (fn:1, fnref:1) gets none: an id
    /// names one element, and those can't be referred to anyway.
    fn id_attr(&mut self, label: &str) -> String {
        if label.is_empty()
            || label.starts_with("fn:")
            || label.starts_with("fnref:")
            || !self.placed.insert(label.to_string())
        {
            return String::new();
        }
        format!(" id=\"{}\"", esc(label))
    }

    /// The running header, then the front matter's title, subtitle, author,
    /// topic, date and abstract, each only when given.
    fn title_block(&mut self, m: &doc::Meta) {
        let header = m.header.trim();
        if !header.is_empty() {
            let _ = writeln!(self.out, "<p class=\"running\">{}</p>", esc(header));
        }
        let names: Vec<(&str, &str)> = [
            ("subtitle", &m.subtitle),
            ("author", &m.author),
            ("topic", &m.topic),
            ("date", &m.date),
        ]
        .into_iter()
        .map(|(c, t)| (c, t.trim()))
        .filter(|(_, t)| !t.is_empty())
        .collect();
        let title = m.title.trim();
        let abstract_: Vec<&str> = m
            .abstract_
            .split('\n')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        if title.is_empty() && names.is_empty() && abstract_.is_empty() {
            return;
        }
        self.out.push_str("<header class=\"title\">\n");
        if !title.is_empty() || !names.is_empty() {
            self.out.push_str("<div class=\"names\">\n");
            if !title.is_empty() {
                let _ = writeln!(self.out, "<h1>{}</h1>", esc(title));
            }
            for (class, text) in names {
                let _ = writeln!(self.out, "<p class=\"{class}\">{}</p>", esc(text));
            }
            self.out.push_str("</div>\n");
        }
        if !abstract_.is_empty() {
            self.out.push_str(
                "<section class=\"abstract\">\n<p class=\"abstract-title\">Abstract</p>\n",
            );
            for p in abstract_ {
                let _ = writeln!(self.out, "<p>{}</p>", esc(p));
            }
            self.out.push_str("</section>\n");
        }
        self.out.push_str("</header>\n");
    }

    fn blocks(&mut self, bs: &[Block]) {
        for b in bs {
            self.block(b);
        }
    }

    fn block(&mut self, b: &Block) {
        match b.ty {
            doc::PARAGRAPH => {
                let s = self.inlines(&b.inlines);
                let _ = writeln!(self.out, "<p>{s}</p>");
            }
            doc::HEADING if self.in_note => {
                // A heading in a footnote stays out of the outline.
                let s = self.inlines(&b.inlines);
                let _ = writeln!(self.out, "<p><strong>{s}</strong></p>");
            }
            doc::HEADING => {
                let level = b.level.clamp(1, 6);
                let (id, number) = self
                    .headings
                    .get(&(b as *const Block))
                    .cloned()
                    .unwrap_or_default();
                let num = if number.is_empty() {
                    String::new()
                } else {
                    format!("<span class=\"num\">{number}</span> ")
                };
                let s = self.inlines(&b.inlines);
                let _ = writeln!(self.out, "<h{level} id=\"{id}\">{num}{s}</h{level}>");
            }
            doc::LIST => self.list(b),
            doc::QUOTE => {
                if b.callout.is_empty() {
                    self.out.push_str("<blockquote>\n");
                } else {
                    let _ = writeln!(
                        self.out,
                        "<blockquote class=\"callout callout-{}\">\n<p class=\"callout-title\">{}</p>",
                        esc(&b.callout),
                        esc(b.title.as_deref().unwrap_or_default())
                    );
                }
                self.blocks(&b.children);
                self.out.push_str("</blockquote>\n");
            }
            doc::CODE_BLOCK => {
                let class = if b.lang.is_empty() {
                    String::new()
                } else {
                    format!(" class=\"language-{}\"", esc(&b.lang))
                };
                let code = esc(b.text.strip_suffix('\n').unwrap_or(&b.text));
                let _ = writeln!(self.out, "<pre><code{class}>{code}</code></pre>");
            }
            doc::FIGURE => self.figure(b),
            doc::TABLE => self.table(b),
            doc::RULE => self.out.push_str("<hr>\n"),
            doc::PAGE_BREAK => self.out.push_str("<div class=\"pagebreak\"></div>\n"),
            doc::TOC => self.toc_block(b.level, b.toc_title()),
            doc::EQUATION => self.equation(b),
            doc::BIBLIOGRAPHY if !b.children.is_empty() => {
                self.out.push_str("<div class=\"references\">\n");
                self.blocks(&b.children);
                self.out.push_str("</div>\n");
            }
            _ => {}
        }
    }

    /// A list; a tight list's paragraphs are bare text in their items.
    fn list(&mut self, b: &Block) {
        let tag = if b.ordered { "ol" } else { "ul" };
        if b.ordered && b.start != 1 {
            let _ = writeln!(self.out, "<ol start=\"{}\">", b.start);
        } else {
            let _ = writeln!(self.out, "<{tag}>");
        }
        for item in &b.items {
            self.out.push_str("<li>");
            for c in item {
                if b.tight && c.ty == doc::PARAGRAPH {
                    let s = self.inlines(&c.inlines);
                    self.out.push_str(&s);
                } else {
                    self.out.push('\n');
                    self.block(c);
                }
            }
            self.out.push_str("</li>\n");
        }
        let _ = writeln!(self.out, "</{tag}>");
    }

    /// The picture (or a grid's pictures), centered unless placed left or
    /// right, then its caption.
    fn figure(&mut self, b: &Block) {
        let mut class = String::from("figure");
        if b.position == "left" || b.position == "right" {
            class = format!("{class} {}", b.position);
        }
        let border = doc::word_border(&b.border);
        if !border.is_empty() {
            let _ = write!(class, " border-{border}");
        }
        let mut width = if b.width > 0.0 {
            format!("width:{}%", num(b.width))
        } else {
            String::new()
        };
        let mut style = String::new();
        if b.wrap && !b.position.is_empty() {
            // Floated, the figure takes the width; the pictures fill it.
            class.push_str(" wrap");
            style = " style=\"max-width:50%\"".into();
            if !width.is_empty() {
                style = format!(" style=\"{width}\"");
                width = "width:100%".into();
            } else if !b.pictures.is_empty() {
                style = " style=\"width:50%\"".into();
            }
        }
        let id = self.id_attr(&b.label);
        let _ = writeln!(self.out, "<figure class=\"{class}\"{style}{id}>");
        let caption = doc::plain_text(&b.caption);
        if !b.pictures.is_empty() {
            for (room, row) in b.grid_rows() {
                let mut style = format!("grid-template-columns:repeat({room},1fr)");
                if !width.is_empty() {
                    let _ = write!(style, ";{width}");
                }
                let _ = writeln!(self.out, "<div class=\"grid\" style=\"{style}\">");
                for p in row {
                    let mut alt = doc::plain_text(&p.alt);
                    if alt.is_empty() {
                        alt.clone_from(&caption);
                    }
                    let pic = self.picture(&p.src, &p.missing, &alt, "");
                    let _ = writeln!(self.out, "{pic}");
                }
                self.out.push_str("</div>\n");
            }
        } else {
            let pic = self.picture(&b.src, &b.missing, &caption, &width);
            let _ = writeln!(self.out, "{pic}");
        }
        if !b.caption.is_empty() || !b.label.is_empty() {
            let c = self.caption("Figure", b);
            let _ = writeln!(self.out, "<figcaption>{c}</figcaption>");
        }
        self.out.push_str("</figure>\n");
    }

    /// An image as an img element, `style` its inline style; a placeholder
    /// when it's missing or can't be read.
    fn picture(&mut self, src: &str, missing: &str, alt: &str, style: &str) -> String {
        if src.is_empty() {
            return format!(
                "<em class=\"missing\">[missing image: {}]</em>",
                esc(missing)
            );
        }
        let u = self.image(src);
        if u.is_empty() {
            return format!("<em class=\"missing\">[image: {}]</em>", esc(&base(src)));
        }
        let style = if style.is_empty() {
            String::new()
        } else {
            format!(" style=\"{style}\"")
        };
        format!("<img src=\"{u}\" alt=\"{}\"{style}>", esc(alt))
    }

    /// The file at path as a data URL, "" when it can't be read or isn't a
    /// picture a browser draws (see [`picture_type`]).
    fn image(&mut self, path: &str) -> String {
        self.images
            .entry(path.to_string())
            .or_insert_with(|| {
                std::fs::read(path)
                    .ok()
                    .and_then(|b| picture_type(path, &b).map(|t| data_url(t, &b)))
                    .unwrap_or_default()
            })
            .clone()
    }

    /// "Figure N: caption" (or "Table N: …"); just the caption when
    /// unnumbered.
    fn caption(&mut self, kind: &str, b: &Block) -> String {
        let mut s = String::new();
        if b.number > 0 {
            s = format!("<span class=\"label\">{kind} {}</span>", b.number);
            if !b.caption.is_empty() {
                s.push_str(": ");
            }
        }
        s + &self.inlines(&b.caption)
    }

    /// The caption above, then the table.
    fn table(&mut self, b: &Block) {
        let cols = b.align.len();
        if cols == 0 {
            return;
        }
        let id = self.id_attr(&b.label);
        let _ = writeln!(self.out, "<figure class=\"table\"{id}>");
        if !b.caption.is_empty() || !b.label.is_empty() {
            let c = self.caption("Table", b);
            let _ = writeln!(self.out, "<figcaption>{c}</figcaption>");
        }
        let row = |w: &mut Self, cells: &[Vec<Inline>], tag: &str| {
            w.out.push_str("<tr>");
            for (c, align) in b.align.iter().enumerate() {
                let cell = cells.get(c).map_or(&[][..], Vec::as_slice);
                let align = match *align {
                    a @ ("left" | "center" | "right") => format!(" style=\"text-align:{a}\""),
                    _ => String::new(),
                };
                let s = w.inlines(cell);
                let _ = write!(w.out, "<{tag}{align}>{s}</{tag}>");
            }
            w.out.push_str("</tr>\n");
        };
        self.out.push_str("<table>\n<thead>\n");
        row(self, &b.header, "th");
        self.out.push_str("</thead>\n<tbody>\n");
        for r in &b.rows {
            row(self, r, "td");
        }
        self.out.push_str("</tbody>\n</table>\n</figure>\n");
    }

    /// The table of contents: headings of levels 1 to depth, linked.
    fn toc_block(&mut self, depth: u8, title: &str) {
        self.out.push_str("<nav class=\"toc\">\n");
        if !title.is_empty() {
            let _ = writeln!(self.out, "<p class=\"toc-title\">{}</p>", esc(title));
        }
        self.out.push_str("<ul>\n");
        let toc = std::mem::take(&mut self.toc);
        for e in toc.iter().filter(|e| e.level <= depth) {
            let num = if e.number.is_empty() {
                String::new()
            } else {
                format!("<span class=\"num\">{}</span> ", e.number)
            };
            // In a link, so references and links are plain text, and
            // without its notes' marks.
            let (in_link, in_toc) = (self.in_link, self.in_toc);
            (self.in_link, self.in_toc) = (true, true);
            let s = self.inlines(&e.heading.inlines);
            (self.in_link, self.in_toc) = (in_link, in_toc);
            let _ = writeln!(
                self.out,
                "<li class=\"l{}\"><a href=\"#{}\">{num}{s}</a></li>",
                e.level, e.id
            );
        }
        self.toc = toc;
        self.out.push_str("</ul>\n</nav>\n");
    }

    /// An equation block, centered; a numbered one has "(N)" at the right.
    fn equation(&mut self, b: &Block) {
        let id = if b.number > 0 {
            self.id_attr(&b.label)
        } else {
            String::new()
        };
        let _ = write!(self.out, "<div class=\"equation\"{id}>");
        let body = match self.math_pic(&b.text, true) {
            Some(p) if b.error.is_empty() => format!(
                "<img class=\"math\" src=\"{}\" alt=\"{}\" style=\"width:{}pt\">",
                p.url,
                esc(&b.text),
                num(p.w)
            ),
            _ => format!("<code>{}</code>", esc(&b.text)),
        };
        self.out.push_str(&body);
        if b.number > 0 {
            let _ = write!(self.out, "<span class=\"eqno\">({})</span>", b.number);
        }
        self.out.push_str("</div>\n");
    }

    /// The notes, numbered, each linking back to its mark.
    fn footnotes(&mut self) {
        if self.notes.is_empty() {
            return;
        }
        self.out
            .push_str("<section class=\"footnotes\">\n<hr>\n<ol>\n");
        for n in &self.notes {
            self.out.push_str(n);
        }
        self.out.push_str("</ol>\n</section>\n");
    }

    fn inlines(&mut self, xs: &[Inline]) -> String {
        let mut sb = String::new();
        self.inline(&mut sb, xs);
        sb
    }

    fn inline(&mut self, sb: &mut String, xs: &[Inline]) {
        for x in xs {
            match x.ty {
                doc::TEXT => sb.push_str(&esc(&x.text)),
                doc::STRONG => self.wrap(sb, "strong", &x.children),
                doc::EMPH => self.wrap(sb, "em", &x.children),
                doc::STRIKE => self.wrap(sb, "del", &x.children),
                doc::HIGHLIGHT => self.wrap(sb, "mark", &x.children),
                doc::CODE => {
                    let _ = write!(sb, "<code>{}</code>", esc(&x.text));
                }
                doc::LINK => {
                    let u = x.url.trim();
                    if !u.is_empty() && !self.in_link && !script_url(u) {
                        let _ = write!(sb, "<a href=\"{}\">", esc(&u.replace(' ', "%20")));
                        self.in_link = true;
                        self.inline(sb, &x.children);
                        self.in_link = false;
                        sb.push_str("</a>");
                    } else {
                        self.inline(sb, &x.children);
                    }
                }
                doc::LINE_BREAK => sb.push_str("<br>\n"),
                doc::IMAGE => {
                    if x.src.is_empty() {
                        sb.push_str("<em class=\"missing\">[missing image]</em>");
                        continue;
                    }
                    let u = self.image(&x.src);
                    let name = esc(&base(&x.src));
                    if u.is_empty() {
                        let _ = write!(sb, "<em class=\"missing\">[image: {name}]</em>");
                    } else {
                        let _ = write!(sb, "<img class=\"inline\" src=\"{u}\" alt=\"{name}\">");
                    }
                }
                doc::REF => self.reference(sb, x),
                doc::FOOTNOTE => self.footnote(sb, x),
                doc::MATH => self.inline_math(sb, &x.text, x.display, &x.error),
                doc::CITE if x.children.is_empty() => sb.push_str(&esc(&doc::cite_source(x))),
                doc::CITE => self.inline(sb, &x.children),
                _ => {}
            }
        }
    }

    fn wrap(&mut self, sb: &mut String, tag: &str, xs: &[Inline]) {
        let _ = write!(sb, "<{tag}>");
        self.inline(sb, xs);
        let _ = write!(sb, "</{tag}>");
    }

    /// "Figure N", "Table N" or "Equation N", linked to what it names (but
    /// not in a link's text); an unknown reference is a bold "??", as LaTeX
    /// writes it.
    fn reference(&mut self, sb: &mut String, x: &Inline) {
        let word = match x.kind {
            doc::KIND_FIGURE => "Figure",
            doc::KIND_TABLE => "Table",
            doc::KIND_EQUATION => "Equation",
            _ => {
                sb.push_str("<strong>??</strong>");
                return;
            }
        };
        if self.in_link {
            let _ = write!(sb, "{word} {}", x.number);
        } else {
            let _ = write!(
                sb,
                "<a class=\"ref\" href=\"#{}\">{word} {}</a>",
                esc(&x.label),
                x.number
            );
        }
    }

    /// The note's mark (unlinked in a link's text), its text kept for the
    /// end; a note within a note goes in brackets.
    fn footnote(&mut self, sb: &mut String, x: &Inline) {
        if self.in_toc {
            return;
        }
        if self.in_note {
            sb.push_str(" (");
            self.flat_text(sb, &x.blocks, false);
            sb.push(')');
            return;
        }
        let n = self.notes.len() + 1;
        let out = std::mem::take(&mut self.out);
        let in_link = self.in_link;
        (self.in_note, self.in_link) = (true, false);
        self.blocks(&x.blocks);
        let mut note = std::mem::replace(&mut self.out, out);
        (self.in_note, self.in_link) = (false, in_link);
        let back =
            format!(" <a class=\"back\" href=\"#fnref:{n}\" aria-label=\"Back to the text\">↩</a>");
        if let Some(s) = note.strip_suffix("</p>\n") {
            note = format!("{s}{back}</p>\n");
        } else {
            let _ = writeln!(note, "<p>{back}</p>");
        }
        self.notes
            .push(format!("<li id=\"fn:{n}\">\n{note}</li>\n"));
        if self.in_link {
            let _ = write!(sb, "<sup class=\"fnref\" id=\"fnref:{n}\">{n}</sup>");
        } else {
            let _ = write!(
                sb,
                "<sup class=\"fnref\"><a id=\"fnref:{n}\" href=\"#fn:{n}\">{n}</a></sup>"
            );
        }
    }

    /// Blocks in a line, for a note within a note: paragraphs, a list's
    /// items, a quote's text, code, an equation, a table's caption and cells
    /// and a figure's pictures and caption, a space between each (and before
    /// the first when `gap`). Labelled figures, tables and equations keep
    /// their ids. Returns whether anything went before what comes next.
    fn flat_text(&mut self, sb: &mut String, bs: &[Block], mut gap: bool) -> bool {
        fn add(sb: &mut String, gap: &mut bool, t: String) {
            if t.is_empty() {
                return;
            }
            if *gap {
                sb.push(' ');
            }
            sb.push_str(&t);
            *gap = true;
        }
        for b in bs {
            match b.ty {
                doc::PARAGRAPH | doc::HEADING => {
                    let t = self.inlines(&b.inlines);
                    add(sb, &mut gap, t);
                }
                doc::CODE_BLOCK => {
                    let s = b
                        .text
                        .strip_suffix('\n')
                        .unwrap_or(&b.text)
                        .replace('\n', " ");
                    if !s.is_empty() {
                        add(sb, &mut gap, format!("<code>{}</code>", esc(&s)));
                    }
                }
                doc::EQUATION => {
                    let mut m = String::new();
                    self.inline_math(&mut m, &b.text, true, &b.error);
                    if b.number > 0 {
                        let _ = write!(m, " ({})", b.number);
                        m = self.with_id(&b.label, m);
                    }
                    add(sb, &mut gap, m);
                }
                doc::FIGURE => {
                    let mut s = Vec::new();
                    let caption = doc::plain_text(&b.caption);
                    if !b.pictures.is_empty() {
                        let width = if b.width > 0.0 { b.width } else { 100.0 };
                        for (room, row) in b.grid_rows() {
                            let style =
                                format!("max-width:100%;width:{}%", num(width / room as f64 - 1.0));
                            for p in row {
                                let mut alt = doc::plain_text(&p.alt);
                                if alt.is_empty() {
                                    alt.clone_from(&caption);
                                }
                                s.push(self.picture(&p.src, &p.missing, &alt, &style));
                            }
                        }
                    } else {
                        let mut style = String::from("max-width:100%");
                        if b.width > 0.0 {
                            let _ = write!(style, ";width:{}%", num(b.width));
                        }
                        s.push(self.picture(&b.src, &b.missing, &caption, &style));
                    }
                    if !b.caption.is_empty() || !b.label.is_empty() {
                        s.push(self.caption("Figure", b));
                    }
                    let t = self.with_id(&b.label, s.join(" "));
                    add(sb, &mut gap, t);
                }
                doc::TABLE => {
                    if !b.caption.is_empty() || !b.label.is_empty() {
                        let c = self.caption("Table", b);
                        let t = self.with_id(&b.label, c);
                        add(sb, &mut gap, t);
                    }
                    for cell in b.header.iter().chain(b.rows.iter().flatten()) {
                        let t = self.inlines(cell);
                        add(sb, &mut gap, t);
                    }
                }
                _ => {}
            }
            gap = self.flat_text(sb, &b.children, gap);
            for item in &b.items {
                gap = self.flat_text(sb, item, gap);
            }
        }
        gap
    }

    /// `s` in a span with label as its id (see id_attr); `s` itself when
    /// the label gets none.
    fn with_id(&mut self, label: &str, s: String) -> String {
        let id = self.id_attr(label);
        if id.is_empty() {
            s
        } else {
            format!("<span{id}>{s}</span>")
        }
    }

    /// Draws all the math in bs, in one call of `equations`.
    fn draw_math(
        &mut self,
        bs: &[Block],
        equations: impl FnOnce(&[(String, bool)], f64) -> Vec<Option<String>>,
    ) {
        let ms = doc::readable_math_display(bs);
        if ms.is_empty() {
            return;
        }
        let mut pics = equations(&ms, self.font_size()).into_iter();
        for m in ms {
            let pic = pics.next().flatten().and_then(|svg| {
                let (w, h) = svg_size(&svg)?;
                Some(MathPic {
                    url: data_url("image/svg+xml", svg.as_bytes()),
                    w,
                    h,
                })
            });
            self.math.insert(m, pic);
        }
    }

    fn math_pic(&self, tex: &str, display: bool) -> Option<&MathPic> {
        self.math
            .get(&(tex.to_string(), display))
            .and_then(Option::as_ref)
    }

    /// Math in a line. Its picture's middle is its baseline, so it's lowered
    /// by half its height; display math (`$$…$$` in text) is centered on the
    /// line instead, a quarter of the text size above the baseline.
    fn inline_math(&self, sb: &mut String, tex: &str, display: bool, error: &str) {
        let p = match self.math_pic(tex, display) {
            Some(p) if error.is_empty() => p,
            _ => {
                let _ = write!(sb, "<code>{}</code>", esc(&tex.replace('\n', " ")));
                return;
            }
        };
        let mut lower = p.h / 2.0;
        if display {
            lower -= self.font_size() / 4.0;
        }
        let _ = write!(
            sb,
            "<img class=\"math\" src=\"{}\" alt=\"{}\" style=\"width:{}pt;vertical-align:{}pt\">",
            p.url,
            esc(tex),
            num(p.w),
            num(-lower)
        );
    }

    // --- Style ------------------------------------------------------------

    fn font_size(&self) -> f64 {
        if self.st.font_size > 0.0 {
            self.st.font_size
        } else {
            11.0
        }
    }

    /// The page's style sheet, from the template's Word style.
    fn css(&self) -> String {
        let st = &self.st;
        let fs = self.font_size();
        let text = color_or(&st.text_color, "222222");
        let accent = color_or(&st.accent_color, "999999");
        let line_height = if st.line_spacing > 0.0 {
            1.2 * st.line_spacing
        } else {
            1.4
        };
        let mut c = String::new();
        macro_rules! p {
            ($($t:tt)*) => { let _ = writeln!(c, $($t)*); };
        }
        p!(
            "body {{ margin: 0; background: #fff; color: #{text}; font-family: {}; font-size: {}pt; line-height: {}; }}",
            font_stack(&st.body_font, "serif"),
            num(fs),
            num(line_height)
        );
        p!("article {{ max-width: 42em; margin: 0 auto; padding: 3em 1.5em 4em; }}");
        p!("p {{ margin: 0 0 {}pt; }}", num(st.space_after.max(0.0)));
        if st.first_line_indent > 0.0 {
            // A paragraph after a paragraph, as in the PDF; not the first
            // after the running header.
            p!(
                "article > p:not(.running) + p, blockquote > p + p {{ text-indent: {}in; }}",
                num(st.first_line_indent)
            );
        }
        if st.justify {
            p!("article > p, blockquote > p, li {{ text-align: justify; hyphens: auto; }}");
        }
        let weight = if st.heading_bold { "bold" } else { "normal" };
        p!(
            "h1, h2, h3, h4, h5, h6 {{ font-family: {}; color: #{}; font-weight: {weight}; line-height: 1.25; margin: 1.4em 0 0.5em; }}",
            font_stack(&st.heading_font, "serif"),
            color_or(&st.heading_color, &text)
        );
        let sizes = if st.heading_sizes.is_empty() {
            vec![fs * 1.6, fs * 1.3, fs * 1.1]
        } else {
            st.heading_sizes.clone()
        };
        for level in 1..=6 {
            let size = sizes[level.min(sizes.len()) - 1];
            let size = if size <= 0.0 { fs } else { size };
            p!("h{level} {{ font-size: {}pt; }}", num(size));
        }
        p!(".num {{ margin-right: 0.25em; }}");
        if !st.heading_icon.is_empty() {
            p!(
                "article > :is(h1, h2, h3, h4, h5, h6)::before {{ content: {}; }}",
                css_string(&format!("{} ", icon_text(&st.heading_icon)))
            );
        }

        let title_size = if st.title_size > 0.0 {
            st.title_size
        } else {
            fs * 2.0
        };
        let align = match st.title_align.as_str() {
            a @ ("center" | "right") => a,
            _ => "left",
        };
        p!(".running {{ margin: 0 0 2em; text-align: right; font-size: 0.85em; opacity: 0.7; }}");
        p!("header.title {{ text-align: {align}; margin-bottom: 2.5em; }}");
        p!(
            "header.title h1 {{ font-size: {}pt; color: #{}; margin: 0 0 0.3em; }}",
            num(title_size),
            color_or(&st.title_color, &text)
        );
        p!("header.title .subtitle {{ font-size: 1.25em; margin-bottom: 0.6em; }}");
        p!(
            "header.title .author, header.title .topic, header.title .date {{ margin: 0 0 0.2em; }}"
        );
        if st.title_rule {
            p!(
                "header.title .names {{ border-bottom: 1px solid #{accent}; padding-bottom: 1em; }}"
            );
        }
        p!(
            ".abstract {{ margin: 1.5em auto 0; max-width: 34em; text-align: justify; font-size: 0.92em; }}"
        );
        p!(".abstract-title {{ font-weight: bold; text-align: center; margin-bottom: 0.4em; }}");

        let mono = font_stack(&st.mono_font, "monospace");
        p!("code {{ font-family: {mono}; font-size: 0.9em; }}");
        p!(
            "pre {{ font-family: {mono}; font-size: 0.9em; line-height: 1.4; background: #f5f5f4; padding: 0.8em 1em; border-radius: 4px; overflow-x: auto; margin: 0 0 1em; }}"
        );
        p!("pre code {{ font-size: 1em; }}");
        p!("blockquote {{ margin: 1em 0; padding-left: 1em; border-left: 3px solid #{accent}; }}");
        p!(
            ".callout {{ --c: #0969da; padding: 0.7em 1em; border-left-color: var(--c); background: color-mix(in srgb, var(--c) 7%, transparent); border-radius: 0 3px 3px 0; }}"
        );
        p!(
            ".callout-tip {{ --c: #1a7f37; }} .callout-important {{ --c: #8250df; }} .callout-warning {{ --c: #9a6700; }} .callout-caution {{ --c: #cf222e; }}"
        );
        p!(".callout-title {{ font-weight: bold; color: var(--c); margin-top: 0; }}");
        p!(".callout > :last-child {{ margin-bottom: 0; }}");
        p!("hr {{ border: 0; border-top: 1px solid #{accent}; margin: 1.5em 0; }}");
        p!(
            "ul, ol {{ margin: 0 0 {}pt; padding-left: 1.6em; }}",
            num(st.space_after.max(6.0))
        );
        p!("li > p {{ margin-bottom: 0.4em; }}");
        if !st.bullet.is_empty() {
            p!(
                "ul > li::marker {{ content: {}; }}",
                css_string(&format!("{}  ", st.bullet))
            );
            // The contents isn't a list to the reader.
            p!(".toc li::marker {{ content: none; }}");
        }

        let caption_size = if st.caption_size > 0.0 {
            st.caption_size
        } else {
            fs * 0.9
        };
        let italic = if st.caption_italic {
            "italic"
        } else {
            "normal"
        };
        p!("figure {{ margin: 1.5em 0; text-align: center; }}");
        p!("figure.left {{ text-align: left; }}");
        p!("figure.right {{ text-align: right; }}");
        p!("figure img {{ max-width: 100%; height: auto; }}");
        p!("figure.border-line img, figure.border-rounded img {{ border: 1px solid #969696; }}");
        p!("figure.border-rounded img {{ border-radius: 6px; }}");
        p!("figure.border-shadow img {{ box-shadow: 2px 3px 8px rgba(0,0,0,0.3); }}");
        p!(
            "figcaption {{ font-size: {}pt; color: #{}; font-style: {italic}; margin-top: 0.5em; }}",
            num(caption_size),
            color_or(&st.caption_color, &text)
        );
        p!("figure.table figcaption {{ margin: 0 0 0.5em; }}");
        p!(".grid {{ display: grid; gap: 0.5em; align-items: center; margin: 0 auto; }}");
        p!(".grid img {{ width: 100%; }}");
        p!(".grid + .grid {{ margin-top: 0.5em; }}");
        p!("figure.left .grid {{ margin-left: 0; }}");
        p!("figure.right .grid {{ margin-right: 0; }}");
        // Only the paragraphs after a wrapped figure go beside it, as in the PDF.
        p!("figure.wrap {{ margin: 0.3em 0 1em; }}");
        p!("figure.wrap.left {{ float: left; margin-right: 1.5em; }}");
        p!("figure.wrap.right {{ float: right; margin-left: 1.5em; }}");
        p!("figure.wrap ~ :not(p) {{ clear: both; }}");

        p!(
            "table {{ border-collapse: collapse; width: 100%; font-size: 0.95em; text-align: left; }}"
        );
        p!(
            "th, td {{ border-top: 1px solid #{accent}; border-bottom: 1px solid #{accent}; padding: 0.35em 0.6em; vertical-align: top; }}"
        );
        if let Some(fill) = color(&st.table_header_fill) {
            p!("th {{ background: #{fill}; }}");
        }

        p!(".equation {{ position: relative; text-align: center; margin: 1em 0; }}");
        p!(".eqno {{ position: absolute; right: 0; top: 50%; transform: translateY(-50%); }}");
        p!("img.math {{ max-width: 100%; height: auto; }}");
        p!("img.inline {{ height: 1.2em; vertical-align: -0.25em; }}");
        p!(".missing {{ opacity: 0.7; }}");

        p!(".toc {{ margin: 1.5em 0 2em; }}");
        p!(
            ".toc-title {{ font-family: {}; font-weight: bold; font-size: 1.2em; margin-bottom: 0.5em; }}",
            font_stack(&st.heading_font, "serif")
        );
        p!(".toc ul {{ list-style: none; padding: 0; margin: 0; }}");
        p!(".toc .l2 {{ padding-left: 1.5em; }}");
        p!(".toc .l3 {{ padding-left: 3em; }}");
        p!(".toc .l4, .toc .l5, .toc .l6 {{ padding-left: 4.5em; }}");
        p!(".toc a, a.ref, .fnref a, a.back {{ color: inherit; text-decoration: none; }}");
        p!(".toc a:hover, a.ref:hover, .fnref a:hover {{ text-decoration: underline; }}");
        p!(".fnref {{ line-height: 0; }}");
        p!(".footnotes {{ margin-top: 3em; font-size: 0.9em; }}");
        p!(".footnotes hr {{ width: 30%; margin-left: 0; }}");
        p!(".footnotes p {{ text-indent: 0; }}");
        p!(".pagebreak {{ break-after: page; }}");
        p!(".references p {{ padding-left: 2em; text-indent: -2em; }}");
        p!("@media print {{ article {{ max-width: none; padding: 0; }} a {{ color: inherit; }} }}");
        c
    }
}

/// The file name of a path.
fn base(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

/// The MIME type `data`, the file at `path`, is shown by; None when it's
/// surely broken, as the PDF and Word file find it: empty, a .png, .jpg or
/// .gif that doesn't decode, or a .svg that isn't an SVG (see [`is_svg`]).
/// Formats not checked here (WebP, …) are taken on trust.
fn picture_type(path: &str, data: &[u8]) -> Option<&'static str> {
    if let Ok(r) = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()
        && let Some(format) = r.format()
        && r.into_dimensions().is_ok()
    {
        return Some(format.to_mime_type()); // as Word shows it, whatever its name says
    }
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let typ = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "avif" => "image/avif",
        _ => "application/octet-stream",
    };
    match typ {
        _ if data.is_empty() => None,
        "image/png" | "image/jpeg" | "image/gif" => None,
        "image/svg+xml" if !is_svg(data) => None,
        t => Some(t),
    }
}

/// Whether data is XML a browser (and Typst, which reads SVG with the same
/// parser) draws as an SVG: well-formed, UTF-8, entities declared, one root,
/// an svg element; no attribute twice, no undeclared prefix.
fn is_svg(data: &[u8]) -> bool {
    let Ok(s) = std::str::from_utf8(data.strip_prefix("\u{feff}".as_bytes()).unwrap_or(data))
    else {
        return false;
    };
    let opts = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    roxmltree::Document::parse_with_options(s, opts)
        .is_ok_and(|d| d.root_element().tag_name().name() == "svg")
}

fn data_url(typ: &str, b: &[u8]) -> String {
    format!(
        "data:{typ};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(b)
    )
}

/// An SVG's size in points, from its root element's width and height (Typst
/// writes them in pt).
fn svg_size(svg: &str) -> Option<(f64, f64)> {
    let d = roxmltree::Document::parse(svg).ok()?;
    let root = d.root_element();
    if root.tag_name().name() != "svg" {
        return None;
    }
    let w = svg_length(root.attribute("width").unwrap_or_default());
    let h = svg_length(root.attribute("height").unwrap_or_default());
    (w > 0.0 && h > 0.0).then_some((w, h))
}

/// An SVG length in pt or px (or unitless, as px) in points; 0 for anything
/// else.
fn svg_length(s: &str) -> f64 {
    let s = s.trim();
    let (v, scale) = match s.strip_suffix("pt") {
        Some(v) => (v, 1.0),
        None => (s.strip_suffix("px").unwrap_or(s), 0.75),
    };
    match v.parse::<f64>() {
        Ok(v) if v > 0.0 => v * scale,
        _ => 0.0,
    }
}

/// A CSS string literal.
fn css_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `font`, quoted, then `generic`: "sans-serif" for fonts whose name says
/// they are, else generic as given.
fn font_stack(font: &str, generic: &str) -> String {
    static SANS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)sans|helvetica|arial|avenir|aptos|inter|verdana|segoe|futura|gill")
            .unwrap()
    });
    let font: String = font
        .trim()
        .chars()
        .filter(|c| !"\"'\\<>;{}".contains(*c) && !c.is_control())
        .collect();
    if font.is_empty() {
        return generic.to_string();
    }
    let generic = if generic == "serif" && SANS.is_match(&font) {
        "sans-serif"
    } else {
        generic
    };
    format!("\"{font}\", {generic}")
}

/// An RRGGBB color (a leading # allowed), uppercase; None when it isn't one.
fn color(c: &str) -> Option<String> {
    let c = c.trim();
    let c = c.strip_prefix('#').unwrap_or(c);
    (c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit())).then(|| c.to_ascii_uppercase())
}

fn color_or(c: &str, fallback: &str) -> String {
    color(c).unwrap_or_else(|| fallback.to_string())
}

/// `v` for CSS: at most two decimals, no trailing zeros.
fn num(v: f64) -> String {
    ((v * 100.0).round() / 100.0).to_string()
}

/// Whether a link to `u` would run code when followed (a javascript:,
/// vbscript: or data: URL), read as browsers do: ignoring the tabs, newlines
/// and other control characters in it, and what esc drops.
fn script_url(u: &str) -> bool {
    let u: String = u.chars().filter(|&c| c > ' ' && !dropped(c)).collect();
    u.split_once(':').is_some_and(|(scheme, _)| {
        matches!(
            scheme.to_lowercase().as_str(),
            "javascript" | "vbscript" | "data"
        )
    })
}

/// Whether esc leaves c out: characters HTML can't hold, and carriage
/// returns.
fn dropped(c: char) -> bool {
    (c < '\u{20}' && c != '\t' && c != '\n') || matches!(c, '\u{7f}' | '\u{fffe}' | '\u{ffff}')
}

/// Text escaped for HTML content or attributes, dropped characters left out.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if dropped(c) => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"---
title: Links <script>alert(1)</script>
---

[TOC]

# Intro

See @fig:a, @tbl:t, @eq:e, @fig:in and @fig:nowhere.[^1] A "quoted" <b>tag</b> & more.

[Read @fig:a first[^2]](https://example.com) or [don't](JavaScript:alert(1)) or [this](java&#xFFFF;script:alert(1)).

[^1]: A note with its own @fig:a and nested notes.[^2][^3]

[^2]: Nested.

    - item one

    ```
    code two
    ```

    > quoted three

[^3]: ![Inside](a.png){#fig:in}

# Intro

## Fn 1

> # In a quote

- # In a list

![A](a.png){#fig:a}

![Again](a.png){#fig:a}

![Named like a heading](a.png){#intro}

![Named like a note](a.png){#fn:1}

| x |
|---|
| 1 |

Table: T {#tbl:t}

$$ E = mc^2 $$ {#eq:e}
"#;

    fn png() -> Vec<u8> {
        let mut b = Vec::new();
        image::GrayImage::new(1, 1)
            .write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png)
            .unwrap();
        b
    }

    /// Every in-page link lands on exactly one element, links don't nest,
    /// and the document's text can't add markup or script.
    #[test]
    fn html_links_resolve_and_text_is_escaped() {
        let dir = std::env::temp_dir().join(format!("pw-html-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pic = png();
        std::fs::write(dir.join("a.png"), &pic).unwrap();
        let d = doc::parse(SAMPLE, Some(&dir));
        let st = DocxStyle {
            numbered_headings: true,
            ..crate::docx_style("classic")
        };
        let out = write(&d, &st, "", |_, _| Vec::new());
        std::fs::remove_dir_all(&dir).ok();

        let mut ids: HashMap<&str, usize> = HashMap::new();
        for m in Regex::new(r#" id="([^"]*)""#).unwrap().captures_iter(&out) {
            *ids.entry(m.get(1).unwrap().as_str()).or_default() += 1;
        }
        for (id, n) in &ids {
            assert!(*n == 1, "id {id:?} used {n} times");
        }
        let hrefs: Vec<_> = Regex::new(r##" href="#([^"]*)""##)
            .unwrap()
            .captures_iter(&out)
            .map(|m| m.get(1).unwrap().as_str())
            .collect();
        assert!(hrefs.len() >= 10, "only {} in-page links", hrefs.len());
        for h in hrefs {
            assert_eq!(ids.get(h), Some(&1), "link to #{h} has no target");
        }
        for a in out.split("<a ").skip(1) {
            assert!(
                a.contains("</a>"),
                "link inside a link: <a {}",
                &a[..a.len().min(60)]
            );
        }
        let want = "(Nested. item one <code>code two</code> quoted three)";
        assert!(
            out.contains(want),
            "a note within a note isn't {want:?} in a line"
        );
        let want = format!(
            r#"(<span id="fig:in"><img src="{}" alt="Inside" style="max-width:100%"> <span class="label">Figure 1</span>: Inside</span>)"#,
            data_url("image/png", &pic)
        );
        assert!(
            out.contains(&want),
            "a figure in a note within a note isn't {want:?}"
        );
        let lower = out.to_lowercase();
        for bad in ["<script>", "<b>", "javascript:"] {
            assert!(!lower.contains(bad), "output holds {bad} from the text");
        }
    }

    /// A picture the PDF and Word file show as a placeholder is one on the
    /// web page too, not a broken-image icon; one not checked is kept.
    #[test]
    fn html_broken_pictures_are_placeholders() {
        let pic = png();
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4">"#;
        let cases: [(&str, Vec<u8>, Option<&str>); 11] = [
            ("empty.png", vec![], None),
            ("damaged.png", b"\x89PNG\r\n\x1a\ngarbage".to_vec(), None),
            ("photo.jpg", pic, Some("image/png")), // as Word shows it
            ("page.svg", b"<!doctype html><html></html>".to_vec(), None),
            ("cut.svg", format!("{svg}<g>").into(), None),
            ("xlink.svg", format!(r##"{svg}<use xlink:href="#a"/></svg>"##).into(), None),
            ("nbsp.svg", format!("{svg}<text>a&nbsp;b</text></svg>").into(), None),
            ("empty.webp", vec![], None),
            ("drawing.svg", format!("{svg}</svg>").into(), Some("image/svg+xml")),
            (
                "illustrator.svg",
                b"<?xml version=\"1.0\"?>\n<!DOCTYPE svg [\n<!ENTITY ns_svg \"http://www.w3.org/2000/svg\">\n]>\n<svg xmlns=\"&ns_svg;\"/>".to_vec(),
                Some("image/svg+xml"),
            ),
            ("photo.webp", b"RIFF\x00\x00\x00\x00WEBPVP8 ".to_vec(), Some("image/webp")),
        ];
        for (name, data, want) in cases {
            assert_eq!(picture_type(name, &data), want, "{name}");
        }
    }

    #[test]
    fn html_math_pictures_and_sizes() {
        let d = doc::parse("Inline $x$ here.\n\n$$ y $$ {#eq:y}\n", None);
        let svg = |w: &str, h: &str| {
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"></svg>"#)
        };
        let out = write(&d, &DocxStyle::default(), "T", |ms, size| {
            assert_eq!(size, 11.0);
            assert_eq!(ms, [("x".to_string(), false), ("y".to_string(), true)]);
            vec![Some(svg("10pt", "8pt")), Some(svg("16px", "abc"))]
        });
        // x: lowered by half its height; y: no size, so its source.
        assert!(
            out.contains("style=\"width:10pt;vertical-align:-4pt\""),
            "{out}"
        );
        assert!(out.contains("<div class=\"equation\" id=\"eq:y\"><code>y</code><span class=\"eqno\">(1)</span></div>"), "{out}");
        assert!(out.contains("<title>T</title>"));
        assert_eq!(svg_length("16px"), 12.0);
    }
}
