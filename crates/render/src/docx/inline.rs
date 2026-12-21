//! Runs: text, formatting, links, references, footnotes.

use std::path::Path;

use crate::doc::{self, Block, Inline};

use super::styles::rpr;
use super::{REL_HYPERLINK, Writer, half};

/// The character properties that nesting accumulates.
#[derive(Clone, Copy, Default)]
pub(super) struct RunProps {
    pub b: bool,
    pub i: bool,
    pub strike: bool,
    pub code: bool,
    pub mark: bool,
    /// Character style.
    pub style: &'static str,
    /// Points to lower the run by (an inline equation).
    pub lower: f64,
}

pub(super) const FOOTNOTE_MARK: &str = r#"<w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> </w:t></w:r>"#;

impl Writer<'_> {
    /// The run properties element, "" when there are none.
    pub(super) fn r_pr(&self, p: RunProps) -> String {
        let (mut style, mut font) = (p.style, "");
        if p.code {
            if style.is_empty() {
                style = "VerbatimChar";
            } else {
                font = &self.st.mono_font;
            }
        }
        let mut props = rpr(font, p.b, p.i, "", 0.0);
        if p.strike {
            props.push_str("<w:strike/>");
        }
        if p.lower != 0.0 {
            props.push_str(&format!(r#"<w:position w:val="{}"/>"#, -half(p.lower)));
        }
        if p.mark {
            props.push_str(r#"<w:highlight w:val="yellow"/>"#);
        }
        if !style.is_empty() {
            props = format!(r#"<w:rStyle w:val="{style}"/>{props}"#);
        }
        if props.is_empty() {
            return props;
        }
        format!("<w:rPr>{props}</w:rPr>")
    }

    /// Text as a run; tabs become Word tabs and newlines line breaks.
    pub(super) fn run(&self, text: &str, p: RunProps) -> String {
        let text = clean(text);
        if text.is_empty() {
            return String::new();
        }
        let mut b = String::from("<w:r>");
        b.push_str(&self.r_pr(p));
        let mut start = 0;
        let flush = |b: &mut String, end: usize, start: usize| {
            if end > start {
                b.push_str(&format!(
                    r#"<w:t xml:space="preserve">{}</w:t>"#,
                    esc(&text[start..end])
                ));
            }
        };
        for (i, c) in text.bytes().enumerate() {
            match c {
                b'\t' => {
                    flush(&mut b, i, start);
                    b.push_str("<w:tab/>");
                    start = i + 1;
                }
                b'\n' => {
                    flush(&mut b, i, start);
                    b.push_str("<w:br/>");
                    start = i + 1;
                }
                _ => {}
            }
        }
        flush(&mut b, text.len(), start);
        b.push_str("</w:r>");
        b
    }

    /// Writes a complex field with instruction `instr` and the cached result.
    pub(super) fn field(&self, sb: &mut String, instr: &str, result: &str, p: RunProps) {
        let rpr = self.r_pr(p);
        sb.push_str(&format!(
            r#"<w:r>{rpr}<w:fldChar w:fldCharType="begin"/></w:r><w:r>{rpr}<w:instrText xml:space="preserve"> {} </w:instrText></w:r><w:r>{rpr}<w:fldChar w:fldCharType="separate"/></w:r>"#,
            esc(instr)
        ));
        sb.push_str(&self.run(result, p));
        sb.push_str(&format!(
            r#"<w:r>{rpr}<w:fldChar w:fldCharType="end"/></w:r>"#
        ));
    }

    pub(super) fn inlines(&mut self, xs: &[Inline], p: RunProps) -> String {
        let mut sb = String::new();
        self.inline(&mut sb, xs, p);
        sb
    }

    fn inline(&mut self, sb: &mut String, xs: &[Inline], p: RunProps) {
        for x in xs {
            let mut q = p;
            match x.ty {
                doc::TEXT => sb.push_str(&self.run(&x.text, p)),
                doc::STRONG => {
                    q.b = true;
                    self.inline(sb, &x.children, q);
                }
                doc::EMPH => {
                    q.i = true;
                    self.inline(sb, &x.children, q);
                }
                doc::STRIKE => {
                    q.strike = true;
                    self.inline(sb, &x.children, q);
                }
                doc::HIGHLIGHT => {
                    q.mark = true;
                    self.inline(sb, &x.children, q);
                }
                doc::CODE => {
                    q.code = true;
                    sb.push_str(&self.run(&x.text.replace('\n', " "), q));
                }
                doc::LINK => self.link(sb, x, p),
                doc::LINE_BREAK => sb.push_str("<w:r><w:br/></w:r>"),
                doc::IMAGE => {
                    let r = self.inline_image(&x.src, p);
                    sb.push_str(&r);
                }
                doc::REF => self.reference(sb, x, p),
                doc::FOOTNOTE => self.footnote(sb, x, p),
                doc::MATH => {
                    let r = self.math(x, p);
                    sb.push_str(&r);
                }
                doc::CITE => {
                    if x.children.is_empty() {
                        sb.push_str(&self.run(&doc::cite_source(x), p));
                    } else {
                        self.inline(sb, &x.children, p);
                    }
                }
                _ => {}
            }
        }
    }

    /// A link: to a heading, figure, table or equation (`#anchor`) as a link
    /// within the document, and to anything else as an external one. A link
    /// to an anchor that isn't there is plain text.
    fn link(&mut self, sb: &mut String, x: &Inline, p: RunProps) {
        let target = x.url.trim();
        let mut q = p;
        q.style = "Hyperlink";
        if let Some(anchor) = target.strip_prefix('#') {
            let anchor = percent_decode(anchor).unwrap_or_else(|| anchor.to_string());
            let Some(name) = self.anchors.get(&anchor).cloned() else {
                self.inline(sb, &x.children, p);
                return;
            };
            sb.push_str(&format!(r#"<w:hyperlink w:anchor="{name}" w:history="1">"#));
        } else if target.is_empty() {
            self.inline(sb, &x.children, p);
            return;
        } else {
            let t = self.link_target(target);
            let id = self.part().add(REL_HYPERLINK, &t, true);
            sb.push_str(&format!(r#"<w:hyperlink r:id="{id}" w:history="1">"#));
        }
        self.inline(sb, &x.children, q);
        sb.push_str("</w:hyperlink>");
    }

    /// Where a link outside the document goes. A file path (no scheme) is
    /// relative to the document's folder, not the Word file's, which may be
    /// saved elsewhere: it becomes a file: URL to where the file is.
    fn link_target(&self, target: &str) -> String {
        let plain = || target.replace(' ', "%20");
        let Some(dir) = &self.dir else {
            return plain();
        };
        let (rest, fragment) = match target.split_once('#') {
            Some((r, f)) => (r, Some(f)),
            None => (target, None),
        };
        let (path, query) = match rest.split_once('?') {
            Some((p, q)) => (p, Some(q)),
            None => (rest, None),
        };
        let has_scheme = path.split_once(':').is_some_and(|(s, _)| {
            s.starts_with(|c: char| c.is_ascii_alphabetic())
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        });
        if has_scheme || path.starts_with("//") || path.is_empty() {
            return plain();
        }
        // A % that escapes nothing, as in a path like 100%.pdf, is itself.
        let path = percent_decode(path).unwrap_or_else(|| path.to_string());
        let mut p = Path::new(&path).to_path_buf();
        if !p.is_absolute() {
            p = dir.join(p);
        }
        let mut p = p.to_string_lossy().replace('\\', "/");
        if !p.starts_with('/') {
            p.insert(0, '/'); // C:/… on Windows
        }
        let mut url = String::from("file://");
        for b in p.bytes() {
            if b.is_ascii_alphanumeric() || b"-._~/$&+,:;=@".contains(&b) {
                url.push(b as char);
            } else {
                url.push_str(&format!("%{b:02X}"));
            }
        }
        if let Some(q) = query {
            url.push('?');
            url.push_str(q);
        }
        if let Some(f) = fragment {
            url.push('#');
            url.push_str(f);
        }
        url
    }

    /// "Figure N", "Table N" or "Equation N" as a REF field to the
    /// bookmarked number; an unknown reference is a bold "??", as LaTeX
    /// writes it.
    fn reference(&self, sb: &mut String, x: &Inline, p: RunProps) {
        let word = match x.kind {
            doc::KIND_FIGURE => "Figure",
            doc::KIND_TABLE => "Table",
            doc::KIND_EQUATION => {
                // The bookmark holds just the number, which is shown in brackets.
                sb.push_str(&self.run("Equation ", p));
                let n = x.number.to_string();
                match self.bookmarks.get(&x.label) {
                    Some(name) => self.field(sb, &format!("REF {name} \\h"), &n, p),
                    None => sb.push_str(&self.run(&n, p)),
                }
                return;
            }
            _ => {
                let mut q = p;
                q.b = true;
                sb.push_str(&self.run("??", q));
                return;
            }
        };
        let text = format!("{word} {}", x.number);
        match self.bookmarks.get(&x.label) {
            Some(name) => self.field(sb, &format!("REF {name} \\h"), &text, p),
            None => sb.push_str(&self.run(&text, p)),
        }
    }

    /// The note's reference mark, its text going into footnotes.xml.
    fn footnote(&mut self, sb: &mut String, x: &Inline, p: RunProps) {
        if self.in_note {
            // Word has no notes within notes: the text goes in brackets.
            sb.push_str(&self.run(" (", p));
            self.flat_text(sb, &x.blocks, p, false);
            sb.push_str(&self.run(")", p));
            return;
        }
        let id = self.notes.len() + 1;
        let out = std::mem::take(&mut self.out);
        let (style, indent, right) = (self.para_style, self.indent, self.right);
        self.in_note_part = true;
        self.para_style = "FootnoteText";
        self.in_note = true;
        self.prefix = FOOTNOTE_MARK;
        // The note starts at its own margin, wherever its mark is.
        (self.indent, self.right) = (0, 0);
        // The mark starts the note's first paragraph (in a quote, too), or
        // is one of its own before a table, list, picture or the like (not
        // in its first cell or item).
        let mut first: &[Block] = &x.blocks;
        while first.first().is_some_and(|b| b.ty == doc::QUOTE) {
            first = &first[0].children;
        }
        if let Some(b) = first.first()
            && b.ty != doc::PARAGRAPH
            && b.ty != doc::HEADING
        {
            self.para("FootnoteText", "", "");
        }
        self.blocks(&x.blocks);
        if !self.prefix.is_empty() {
            self.para("FootnoteText", "", "");
        }
        let body = std::mem::replace(&mut self.out, out);
        self.in_note_part = false;
        self.para_style = style;
        self.in_note = false;
        (self.indent, self.right) = (indent, right);
        self.notes
            .push(format!(r#"<w:footnote w:id="{id}">{body}</w:footnote>"#));
        sb.push_str(&format!(
            r#"<w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr><w:footnoteReference w:id="{id}"/></w:r>"#
        ));
        // The note's numbered figures, tables and equations show plain
        // numbers; hidden SEQ fields here count them where the mark is,
        // keeping Word's numbering of later ones in the text in step.
        let mut kinds = Vec::new();
        doc::walk(
            &mut x.blocks.clone(),
            &mut |b| {
                if let Some(k) = seq_kind(b) {
                    kinds.push(k);
                }
            },
            &mut |_| {},
        );
        for k in kinds {
            sb.push_str(&self.hidden_seq(k));
        }
    }

    /// Writes blocks in a line, for a note within a note: paragraphs, a
    /// list's items, a quote's text, code, an equation, a table's caption and
    /// cells and a figure's pictures and caption, a space between each (and
    /// before the first when `gap`). Returns whether anything went before
    /// what comes next.
    fn flat_text(&mut self, sb: &mut String, bs: &[Block], p: RunProps, mut gap: bool) -> bool {
        let add = |w: &Self, sb: &mut String, runs: String, gap: &mut bool| {
            if runs.is_empty() {
                return;
            }
            if *gap {
                sb.push_str(&w.run(" ", p));
            }
            sb.push_str(&runs);
            *gap = true;
        };
        for b in bs {
            match b.ty {
                doc::PARAGRAPH | doc::HEADING => {
                    let r = self.inlines(&b.inlines, p);
                    add(self, sb, r, &mut gap);
                }
                doc::CODE_BLOCK => {
                    let mut q = p;
                    q.code = true;
                    let r = self.run(
                        &b.text
                            .strip_suffix('\n')
                            .unwrap_or(&b.text)
                            .replace('\n', " "),
                        q,
                    );
                    add(self, sb, r, &mut gap);
                }
                doc::EQUATION => {
                    let m = Inline {
                        ty: doc::MATH,
                        text: b.text.clone(),
                        display: true,
                        error: b.error.clone(),
                        ..Default::default()
                    };
                    let mut runs = self.math(&m, p);
                    if b.number > 0 {
                        runs.push_str(&self.run(&format!(" ({})", b.number), p));
                    }
                    add(self, sb, runs, &mut gap);
                }
                doc::FIGURE => {
                    let mut runs = String::new();
                    let caption = doc::plain_text(&b.caption);
                    if !b.pictures.is_empty() {
                        // As wide as in a grid (see picture_grid), so a row fits a line.
                        let mut col_w = self.avail_w();
                        if b.width > 0.0 {
                            col_w = (col_w as f64 * b.width / 100.0) as i64;
                        }
                        let widths = b.grid_rows().flat_map(|(room, row)| {
                            let w = (col_w / room as i64 - 2 * super::blocks::GRID_CELL_PAD).max(20)
                                as f64
                                / 20.0;
                            row.iter().map(move |_| w)
                        });
                        for (i, (pic, width)) in b.pictures.iter().zip(widths).enumerate() {
                            if i > 0 {
                                runs.push_str(&self.run(" ", p));
                            }
                            let mut alt = doc::plain_text(&pic.alt);
                            if alt.is_empty() {
                                alt = caption.clone();
                            }
                            runs.push_str(&self.flat_picture(
                                &pic.src,
                                &pic.missing,
                                width,
                                &alt,
                                p,
                            ));
                        }
                    } else {
                        let want = if b.width > 0.0 {
                            b.width / 100.0 * self.avail_w() as f64 / 20.0
                        } else {
                            0.0
                        };
                        runs.push_str(&self.flat_picture(&b.src, &b.missing, want, &caption, p));
                    }
                    if !b.caption.is_empty() || !b.label.is_empty() {
                        runs.push_str(&self.run(" ", p));
                        runs.push_str(&self.caption_runs("Figure", b));
                    }
                    add(self, sb, runs, &mut gap);
                }
                doc::TABLE => {
                    if !b.caption.is_empty() || !b.label.is_empty() {
                        let r = self.caption_runs("Table", b);
                        add(self, sb, r, &mut gap);
                    }
                    for cell in b.header.iter().chain(b.rows.iter().flatten()) {
                        let r = self.inlines(cell, p);
                        add(self, sb, r, &mut gap);
                    }
                }
                _ => {}
            }
            gap = self.flat_text(sb, &b.children, p, gap);
            for item in &b.items {
                gap = self.flat_text(sb, item, p, gap);
            }
        }
        gap
    }

    /// A figure's picture in a line, `width_pt` wide (0 for its natural size).
    fn flat_picture(
        &mut self,
        src: &str,
        missing: &str,
        width_pt: f64,
        alt: &str,
        mut p: RunProps,
    ) -> String {
        if src.is_empty() {
            p.i = true;
            return self.run(&format!("[missing image: {missing}]"), p);
        }
        self.picture(src, width_pt, alt, "")
    }
}

/// The SEQ name of a numbered figure, table or equation.
pub(super) fn seq_kind(b: &Block) -> Option<&'static str> {
    if b.number == 0 {
        return None;
    }
    match b.ty {
        doc::FIGURE => Some("Figure"),
        doc::TABLE => Some("Table"),
        doc::EQUATION => Some("Equation"),
        _ => None,
    }
}

/// Decodes %XX escapes; None when one is malformed or the result isn't UTF-8.
fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

/// Drops characters XML can't hold (and carriage returns).
pub(super) fn clean(s: &str) -> std::borrow::Cow<'_, str> {
    if s.chars().all(xml_char) {
        return s.into();
    }
    s.chars()
        .filter(|&c| xml_char(c))
        .collect::<String>()
        .into()
}

/// Escapes text for XML content or attributes.
pub(super) fn esc(s: &str) -> String {
    let mut b = String::with_capacity(s.len());
    for c in clean(s).chars() {
        match c {
            '&' => b.push_str("&amp;"),
            '<' => b.push_str("&lt;"),
            '>' => b.push_str("&gt;"),
            '"' => b.push_str("&#34;"),
            '\'' => b.push_str("&#39;"),
            '\t' => b.push_str("&#x9;"),
            '\n' => b.push_str("&#xA;"),
            c => b.push(c),
        }
    }
    b
}

/// An RRGGBB color (a leading # allowed), or "" when it isn't one.
pub(super) fn color(c: &str) -> String {
    let c = c.trim();
    let c = c.strip_prefix('#').unwrap_or(c);
    if c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()) {
        c.to_ascii_uppercase()
    } else {
        String::new()
    }
}

pub(super) fn color_or(c: &str, fallback: &str) -> String {
    let c = color(c);
    if c.is_empty() {
        fallback.to_string()
    } else {
        c
    }
}
