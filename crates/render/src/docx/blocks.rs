//! Paragraphs, lists, quotes, figures, tables and the title block.

use std::collections::HashSet;

use crate::doc::{self, Block, Inline, Meta};
use crate::style::icon_text;

use super::Writer;
use super::inline::{RunProps, color, color_or};
use super::styles::list_indent;
use super::{NUM_BULLETS, twips};

// Indents, in twips: a quote's on each side, and a code block's text from
// its shading.
const QUOTE_INDENT: i64 = 720;
const CODE_PAD: i64 = 115;

/// Normal Table's cell margin on each side, in twips.
pub(super) const GRID_CELL_PAD: i64 = 108;

/// How far in from each margin a paragraph style sets its text, in twips
/// (see styles).
fn style_indent(style: &str) -> (i64, i64) {
    match style {
        "Quote" | "FootnoteQuote" => (QUOTE_INDENT, QUOTE_INDENT),
        "SourceCode" => (CODE_PAD, CODE_PAD),
        _ => (0, 0),
    }
}

impl Writer<'_> {
    /// Writes a paragraph in `style` ("" for Normal) with further paragraph
    /// properties `ppr` (which must follow pStyle in schema order) and runs.
    pub(super) fn para(&mut self, style: &str, ppr: &str, runs: &str) {
        self.out.push_str("<w:p>");
        if !style.is_empty() || !ppr.is_empty() {
            self.out.push_str("<w:pPr>");
            if !style.is_empty() {
                self.out
                    .push_str(&format!(r#"<w:pStyle w:val="{style}"/>"#));
            }
            self.out.push_str(ppr);
            self.out.push_str("</w:pPr>");
        }
        self.out.push_str(self.prefix);
        self.prefix = "";
        self.out.push_str(runs);
        self.out.push_str("</w:p>");
    }

    /// Writes the front matter's title, subtitle, author, topic, date and
    /// abstract, each only when given. With text columns, it's a section of
    /// its own, across the page.
    pub(super) fn title_block(&mut self, m: &Meta) {
        let mut lines: Vec<(&str, &str)> = [
            ("Title", m.title.as_str()),
            ("Subtitle", &m.subtitle),
            ("Author", &m.author),
            ("Topic", &m.topic),
            ("Date", &m.date),
        ]
        .into_iter()
        .filter(|l| !l.1.trim().is_empty())
        .collect();
        // The rule goes under the title and byline, above the abstract.
        let rule_at = if self.st.title_rule {
            lines.len() as i64 - 1
        } else {
            -1
        };
        if !m.abstract_.trim().is_empty() {
            lines.push(("AbstractTitle", "Abstract"));
            for p in m.abstract_.split('\n') {
                let p = p.trim();
                if !p.is_empty() {
                    lines.push(("Abstract", p));
                }
            }
        }
        // A gap between the title block and the text.
        let gap = format!(
            r#"<w:spacing w:after="{}"/>"#,
            twips((self.st.space_after * 2.0).max(18.0))
        );
        let n = lines.len();
        for (i, (style, text)) in lines.into_iter().enumerate() {
            let mut ppr = String::new();
            if i as i64 == rule_at {
                ppr = format!(
                    r#"<w:pBdr><w:bottom w:val="single" w:sz="4" w:space="8" w:color="{}"/></w:pBdr>{gap}"#,
                    color_or(&self.st.accent_color, "auto")
                );
            }
            if i == n - 1 {
                if i as i64 != rule_at {
                    ppr = gap.clone();
                }
                if self.cols > 1 {
                    ppr.push_str(&self.sect_pr(1, false));
                }
            }
            let runs = self.run(text, RunProps::default());
            self.para(style, &ppr, &runs);
        }
    }

    pub(super) fn blocks(&mut self, bs: &[Block]) {
        for (i, b) in bs.iter().enumerate() {
            let prev = i.checked_sub(1).map(|j| &bs[j]);
            self.after_para = prev.is_some_and(|p| p.ty == doc::PARAGRAPH);
            let after_entry = self.st.entry_tabs
                && prev.is_some_and(|p| p.ty == doc::HEADING && (p.level == 2 || p.level == 3));
            self.block(b, after_entry);
        }
    }

    /// A résumé row with a right tab, preserving inline formatting and
    /// heading bookmarks: (tabs, runs). Only a literal separator in prose
    /// counts.
    fn entry(&mut self, xs: &[Inline], dotted: bool) -> (String, String) {
        for (i, x) in xs.iter().enumerate() {
            if x.ty != doc::TEXT {
                continue;
            }
            let Some((left, right)) = x.text.split_once(" | ") else {
                continue;
            };
            let leader = if dotted { r#" w:leader="dot""# } else { "" };
            let tabs = format!(
                r#"<w:tabs><w:tab w:val="right"{leader} w:pos="{}"/></w:tabs>"#,
                self.text_w - self.right
            );
            let p = RunProps {
                i: !dotted,
                ..Default::default()
            };
            let mut runs = self.inlines(&xs[..i], p);
            runs.push_str(&self.run(&format!("{left}\t{right}"), p));
            runs.push_str(&self.inlines(&xs[i + 1..], p));
            return (tabs, runs);
        }
        (String::new(), self.inlines(xs, RunProps::default()))
    }

    pub(super) fn block(&mut self, b: &Block, after_entry: bool) {
        match b.ty {
            doc::PARAGRAPH => {
                let mut style = self.para_style;
                if style.is_empty() && !self.after_para && self.st.first_line_indent > 0.0 {
                    // As in the PDF, only a paragraph after a paragraph is indented.
                    style = "FirstParagraph";
                }
                if after_entry {
                    let (tabs, runs) = self.entry(&b.inlines, false);
                    let ppr = tabs + &self.ind(style, 0);
                    self.para(style, &ppr, &runs);
                } else {
                    let runs = self.inlines(&b.inlines, RunProps::default());
                    let ppr = self.ind(style, 0);
                    self.para(style, &ppr, &runs);
                }
            }
            doc::HEADING => {
                if self.in_note {
                    // A heading in a footnote stays out of the outline and the TOC.
                    let runs = self.inlines(
                        &b.inlines,
                        RunProps {
                            b: true,
                            ..Default::default()
                        },
                    );
                    let (style, ppr) = (self.para_style, self.ind(self.para_style, 0));
                    self.para(style, &ppr, &runs);
                    return;
                }
                let (tabs, mut runs) = if self.st.entry_tabs && (b.level == 2 || b.level == 3) {
                    self.entry(&b.inlines, true)
                } else {
                    (String::new(), self.inlines(&b.inlines, RunProps::default()))
                };
                if !self.st.heading_icon.is_empty() {
                    let icon = format!("{} ", icon_text(&self.st.heading_icon));
                    runs = self.run(&icon, RunProps::default()) + &runs;
                }
                let name = self.headings.get(self.heading_at).cloned();
                self.heading_at += 1;
                if let Some(name) = name {
                    self.bookmark_id += 1;
                    let id = self.bookmark_id;
                    runs = format!(
                        r#"<w:bookmarkStart w:id="{id}" w:name="{name}"/>{runs}<w:bookmarkEnd w:id="{id}"/>"#
                    );
                }
                let style = format!("Heading{}", b.level.clamp(1, 6));
                let ppr = tabs + &self.ind(&style, 0);
                self.para(&style, &ppr, &runs);
            }
            doc::LIST => self.list(b, 0, self.indent),
            doc::QUOTE => {
                let (style, left, right) = (self.para_style, self.indent, self.right);
                self.para_style = if self.in_note {
                    "FootnoteQuote"
                } else {
                    "Quote"
                };
                self.indent += QUOTE_INDENT;
                self.right += QUOTE_INDENT;
                if !b.callout.is_empty() {
                    let runs = self.run(
                        b.title.as_deref().unwrap_or_default(),
                        RunProps {
                            b: true,
                            ..Default::default()
                        },
                    );
                    let (s, ppr) = (self.para_style, self.ind(self.para_style, 0));
                    self.para(s, &ppr, &runs);
                }
                self.blocks(&b.children);
                (self.para_style, self.indent, self.right) = (style, left, right);
            }
            doc::CODE_BLOCK => {
                // The style has no space between lines; the block gets space
                // above and below on its first and last lines.
                let text = b.text.strip_suffix('\n').unwrap_or(&b.text);
                let lines: Vec<&str> = text.split('\n').collect();
                for (i, line) in lines.iter().enumerate() {
                    let before = if i == 0 { 120 } else { 0 };
                    let after = if i == lines.len() - 1 {
                        twips(self.st.space_after.max(6.0))
                    } else {
                        0
                    };
                    let mut ppr = String::new();
                    if before > 0 || after > 0 {
                        ppr = format!(r#"<w:spacing w:before="{before}" w:after="{after}"/>"#);
                    }
                    ppr.push_str(&self.ind("SourceCode", CODE_PAD));
                    let runs = self.run(line, RunProps::default());
                    self.para("SourceCode", &ppr, &runs);
                }
            }
            doc::FIGURE => self.figure(b),
            doc::TABLE => self.table(b),
            doc::RULE => {
                let mut ind = self.ind("", 0);
                if ind.is_empty() {
                    ind = r#"<w:ind w:firstLine="0"/>"#.into();
                }
                let ppr = format!(
                    r#"<w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="{}"/></w:pBdr>{ind}"#,
                    color_or(&self.st.accent_color, "auto")
                );
                self.para("", &ppr, "");
            }
            doc::PAGE_BREAK => self.para("", "", r#"<w:r><w:br w:type="page"/></w:r>"#),
            doc::TOC => self.toc(b.level, b.toc_title()),
            doc::EQUATION => self.equation(b),
            doc::BIBLIOGRAPHY => {
                for e in &b.children {
                    let runs = self.inlines(&e.inlines, RunProps::default());
                    self.para("Bibliography", "", &runs);
                }
            }
            _ => {}
        }
    }

    /// The indent putting a paragraph in `style` `pad` twips inside where the
    /// blocks being written start (in a list item or a quote); "" when the
    /// style puts it there already.
    pub(super) fn ind(&self, style: &str, pad: i64) -> String {
        let (left, right) = (self.indent + pad, self.right + pad);
        if style_indent(style) == (left, right) {
            return String::new();
        }
        format!(r#"<w:ind w:left="{left}" w:right="{right}" w:firstLine="0"/>"#)
    }

    /// The width blocks have where they're being written, in twips.
    pub(super) fn avail_w(&self) -> i64 {
        (self.text_w - self.indent - self.right).max(1440)
    }

    /// Writes a list's items at level `depth`, `base` twips in from the
    /// margin (where the list's container starts); nested lists go one
    /// deeper, and other blocks in an item start where its text does. Each
    /// ordered list has its own numbering instance, so it starts at its
    /// start. In a quote, items keep the quote's style.
    fn list(&mut self, b: &Block, depth: usize, base: i64) {
        let depth = depth.min(8);
        let mut num = NUM_BULLETS;
        if b.ordered {
            self.ordered.push((depth, b.start));
            num = self.ordered_num(self.ordered.len() - 1);
        }
        let loose = if b.tight {
            ""
        } else {
            r#"<w:contextualSpacing w:val="0"/>"#
        };
        let text = base + list_indent(depth); // where the items' text starts
        let num_pr =
            format!(r#"<w:numPr><w:ilvl w:val="{depth}"/><w:numId w:val="{num}"/></w:numPr>"#);
        let cont = format!(
            r#"<w:ind w:left="{text}" w:right="{}" w:firstLine="0"/>{loose}"#,
            self.right
        );
        let mut style = "ListParagraph";
        let mut first = format!("{num_pr}{loose}");
        // The numbering's indents are for a list at the margin in List
        // Paragraph. Anywhere else, the indent is given here; in a footnote,
        // items keep the note's size, and in a quote, its look.
        let quoted = self.para_style == "Quote" || self.para_style == "FootnoteQuote";
        if self.in_note || quoted || base > 0 {
            if self.in_note || quoted {
                style = self.para_style;
            }
            first = format!(
                r#"{num_pr}<w:ind w:left="{text}" w:right="{}" w:hanging="360"/>{loose}"#,
                self.right
            );
        }
        for item in &b.items {
            let mut rest: &[Block] = item;
            if let Some(p) = item.first().filter(|p| p.ty == doc::PARAGRAPH) {
                let runs = self.inlines(&p.inlines, RunProps::default());
                self.para(style, &first, &runs);
                rest = &item[1..];
            } else {
                self.para(style, &first, "");
            }
            for c in rest {
                match c.ty {
                    doc::LIST => self.list(c, depth + 1, base),
                    doc::PARAGRAPH => {
                        let runs = self.inlines(&c.inlines, RunProps::default());
                        self.para(style, &cont, &runs);
                    }
                    _ => {
                        let saved = self.indent;
                        self.indent = text;
                        self.block(c, false);
                        self.indent = saved;
                    }
                }
            }
        }
    }

    /// Writes the picture (or a grid's pictures), centered unless placed left
    /// or right, then its caption, aligned with it.
    fn figure(&mut self, b: &Block) {
        if b.wrap && !b.position.is_empty() && self.indent == 0 && self.right == 0 {
            self.wrapped_figure(b);
            return;
        }
        let captioned = !b.caption.is_empty() || !b.label.is_empty();
        let mut place = self.ind("", 0); // indented in a list item or a quote, then aligned
        if !b.position.is_empty() {
            place.push_str(&format!(r#"<w:jc w:val="{}"/>"#, b.position));
        }
        if !b.pictures.is_empty() {
            self.picture_grid(b);
            if captioned {
                let runs = self.caption_runs("Figure", b);
                self.para("Caption", &place, &runs);
            } else {
                // A little space under the grid, keeping Word's count of
                // figures in step with the numbering.
                let runs = if b.number > 0 {
                    self.hidden_seq("Figure")
                } else {
                    String::new()
                };
                let ppr = format!(
                    r#"<w:spacing w:before="0" w:after="0" w:line="{}" w:lineRule="exact"/><w:ind w:firstLine="0"/>"#,
                    twips(self.st.space_after.max(6.0))
                );
                self.para("", &ppr, &runs);
            }
            return;
        }
        let mut runs = if b.src.is_empty() {
            self.run(
                &format!("[missing image: {}]", b.missing),
                RunProps {
                    i: true,
                    ..Default::default()
                },
            )
        } else {
            let want = if b.width > 0.0 {
                b.width / 100.0 * self.avail_w() as f64 / 20.0
            } else {
                0.0
            };
            self.picture(&b.src, want, &doc::plain_text(&b.caption), &b.border)
        };
        let mut ppr = place.clone();
        if captioned {
            ppr = format!("<w:keepNext/>{place}");
        } else if b.number > 0 {
            // Keep Word's count of figures in step with the numbering.
            runs.push_str(&self.hidden_seq("Figure"));
        }
        self.para("Figure", &ppr, &runs);
        if captioned {
            let runs = self.caption_runs("Figure", b);
            self.para("Caption", &place, &runs);
        }
    }

    /// Writes a figure the text wraps around (as peanut.typ's _wrapped) as a
    /// floating one-cell table at the left or right margin, the figure in it
    /// as wide as the table. A natural size is at most half the width.
    fn wrapped_figure(&mut self, b: &Block) {
        let avail = self.avail_w();
        let mut box_w = avail / 2;
        if b.width > 0.0 {
            box_w = (avail as f64 * b.width / 100.0) as i64;
        } else if b.pictures.is_empty() && !b.src.is_empty() {
            if let Some(p) = self.native(&b.src) {
                box_w = box_w.min((self.pics[p].px as f64 * 0.75 * 20.0) as i64);
            } else if let Some((sw, _)) = super::images::svg_size(&b.src) {
                box_w = box_w.min((sw * 20.0) as i64);
            }
        }
        self.out.push_str(&format!(
            concat!(
                r#"<w:tbl><w:tblPr><w:tblpPr w:leftFromText="284" w:rightFromText="284" w:bottomFromText="142" w:vertAnchor="text" w:horzAnchor="margin" w:tblpXSpec="{pos}"/><w:tblOverlap w:val="never"/>"#,
                r#"<w:tblW w:w="{w}" w:type="dxa"/><w:tblLayout w:type="fixed"/><w:tblCellMar><w:left w:w="0" w:type="dxa"/><w:right w:w="0" w:type="dxa"/></w:tblCellMar></w:tblPr>"#,
                r#"<w:tblGrid><w:gridCol w:w="{w}"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/></w:tcPr>"#
            ),
            pos = b.position,
            w = box_w
        ));
        let mut inner = b.clone();
        inner.wrap = false;
        inner.position.clear();
        inner.width = 100.0;
        let text_w = self.text_w;
        self.text_w = box_w; // the figure fills the cell
        self.figure(&inner);
        self.text_w = text_w;
        self.out.push_str("</w:tc></w:tr></w:tbl>");
    }

    /// Writes a grid's pictures as a borderless table, each row split evenly
    /// (see `Block::grid_rows`), each picture as wide as its cell; the rows
    /// keep with what follows.
    fn picture_grid(&mut self, b: &Block) {
        let avail = self.avail_w();
        let mut width = avail;
        if b.width > 0.0 {
            width = (avail as f64 * b.width / 100.0) as i64;
        }
        // Cell k of a row with room for r starts at edge(k, r); the table's
        // grid columns lie between the edges of every row.
        let edge = |k: usize, r: usize| width * k as i64 / r as i64;
        let mut edges: Vec<i64> = b
            .grid_rows()
            .flat_map(|(r, _)| (0..=r).map(move |k| edge(k, r)))
            .collect();
        edges.sort_unstable();
        edges.dedup();
        let col = |x: i64| edges.partition_point(|&e| e < x);
        let mut jc = if b.position.is_empty() {
            "center"
        } else {
            &b.position
        };
        // Word centers a table between the margins; in a list item or a
        // quote, it's placed by its indent instead.
        let mut ind = String::new();
        if self.indent > 0 || self.right > 0 {
            let mut at = self.indent;
            match jc {
                "center" => at += (avail - width) / 2,
                "right" => at += avail - width,
                _ => {}
            }
            jc = "left";
            ind = format!(r#"<w:tblInd w:w="{at}" w:type="dxa"/>"#);
        }
        self.out.push_str(&format!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="{width}" w:type="dxa"/><w:jc w:val="{jc}"/>{ind}<w:tblLayout w:type="fixed"/></w:tblPr><w:tblGrid>"#
        ));
        for w in edges.windows(2) {
            self.out
                .push_str(&format!(r#"<w:gridCol w:w="{}"/>"#, w[1] - w[0]));
        }
        self.out.push_str("</w:tblGrid>");
        for (room, row) in b.grid_rows() {
            self.out.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
            for c in 0..room {
                let (from, to) = (edge(c, room), edge(c + 1, room));
                let span = col(to) - col(from);
                let span = if span > 1 {
                    format!(r#"<w:gridSpan w:val="{span}"/>"#)
                } else {
                    String::new()
                };
                let cell_w = to - from;
                let pic_w = (cell_w - 2 * GRID_CELL_PAD).max(20) as f64 / 20.0;
                self.out.push_str(&format!(
                    r#"<w:tc><w:tcPr><w:tcW w:w="{cell_w}" w:type="dxa"/>{span}<w:vAlign w:val="center"/></w:tcPr>"#
                ));
                let runs = match row.get(c) {
                    None => String::new(),
                    Some(pic) if pic.src.is_empty() => self.run(
                        &format!("[missing image: {}]", pic.missing),
                        RunProps {
                            i: true,
                            ..Default::default()
                        },
                    ),
                    Some(pic) => {
                        let mut alt = doc::plain_text(&pic.alt);
                        if alt.is_empty() {
                            alt = doc::plain_text(&b.caption);
                        }
                        self.picture(&pic.src, pic_w, &alt, &b.border)
                    }
                };
                self.para("Figure", r#"<w:keepNext/><w:jc w:val="center"/>"#, &runs);
                self.out.push_str("</w:tc>");
            }
            self.out.push_str("</w:tr>");
        }
        self.out.push_str("</w:tbl>");
    }

    /// "Figure N: caption" (or "Table N: …"), with "Figure N" bookmarked
    /// when the block has a label, for REF fields to point at.
    pub(super) fn caption_runs(&mut self, kind: &str, b: &Block) -> String {
        let mut sb = String::new();
        if b.number > 0 {
            let name = self.place_bookmark(&b.label, &mut sb);
            sb.push_str(&self.run(&format!("{kind} "), RunProps::default()));
            self.seq(&mut sb, kind, b.number);
            if name {
                sb.push_str(&format!(r#"<w:bookmarkEnd w:id="{}"/>"#, self.bookmark_id));
            }
            if !b.caption.is_empty() {
                sb.push_str(&self.run(": ", RunProps::default()));
            }
        }
        sb.push_str(&self.inlines(&b.caption, RunProps::default()));
        sb
    }

    /// Starts the bookmark of `label` in `sb` unless it has none or is
    /// placed already (a label used twice marks only the first); true if it
    /// did, and the caller ends it.
    pub(super) fn place_bookmark(&mut self, label: &str, sb: &mut String) -> bool {
        let Some(name) = self.bookmarks.get(label) else {
            return false;
        };
        if !self.placed.insert(label.to_string()) {
            return false;
        }
        self.bookmark_id += 1;
        sb.push_str(&format!(
            r#"<w:bookmarkStart w:id="{}" w:name="{name}"/>"#,
            self.bookmark_id
        ));
        true
    }

    /// Writes a figure's, table's or equation's number n as a SEQ field, or
    /// in a footnote as plain text: the note's mark counts it in the body
    /// (see footnote), where Word's numbering of the rest can see it.
    pub(super) fn seq(&self, sb: &mut String, kind: &str, n: u32) {
        if self.in_note {
            sb.push_str(&self.run(&n.to_string(), RunProps::default()));
            return;
        }
        self.field(
            sb,
            &format!("SEQ {kind} \\* ARABIC"),
            &n.to_string(),
            RunProps::default(),
        );
    }

    /// Counts a figure or table that has no caption without showing it (in
    /// a footnote, its mark counts it).
    pub(super) fn hidden_seq(&self, kind: &str) -> String {
        let mut sb = String::new();
        if !self.in_note {
            self.field(
                &mut sb,
                &format!("SEQ {kind} \\* ARABIC \\h"),
                "",
                RunProps::default(),
            );
        }
        sb
    }

    /// Writes the caption above, then the table across the width there is
    /// (indented in a list item or a quote) with its header row repeated on
    /// each page.
    fn table(&mut self, b: &Block) {
        let cols = b.align.len();
        if cols == 0 {
            return;
        }
        let captioned = !b.caption.is_empty() || !b.label.is_empty();
        if captioned {
            let ppr = format!("<w:keepNext/>{}", self.ind("", 0));
            let runs = self.caption_runs("Table", b);
            self.para("Caption", &ppr, &runs);
        }
        let col_w = self.avail_w() / cols as i64;
        let ind = if self.indent > 0 {
            format!(r#"<w:tblInd w:w="{}" w:type="dxa"/>"#, self.indent)
        } else {
            String::new()
        };
        self.out.push_str(&format!(
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="PeanutTable"/><w:tblW w:w="{}" w:type="dxa"/>{ind}<w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="1" w:noVBand="1"/></w:tblPr><w:tblGrid>"#,
            col_w * cols as i64
        ));
        for _ in 0..cols {
            self.out.push_str(&format!(r#"<w:gridCol w:w="{col_w}"/>"#));
        }
        self.out.push_str("</w:tblGrid>");
        let fill = color(&self.st.table_header_fill);
        let row = |w: &mut Self, cells: &[Vec<Inline>], header: bool| {
            w.out.push_str("<w:tr>");
            if header {
                w.out
                    .push_str("<w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>");
            }
            for (c, align) in b.align.iter().enumerate() {
                let cell: &[Inline] = cells.get(c).map_or(&[], |c| c);
                w.out.push_str(&format!(
                    r#"<w:tc><w:tcPr><w:tcW w:w="{col_w}" w:type="dxa"/>"#
                ));
                let mut p = RunProps::default();
                if header {
                    p.b = true;
                    if !fill.is_empty() {
                        w.out.push_str(&format!(
                            r#"<w:shd w:val="clear" w:color="auto" w:fill="{fill}"/>"#
                        ));
                    }
                }
                w.out.push_str("</w:tcPr>");
                let jc = match *align {
                    "center" => "center",
                    "right" => "right",
                    _ => "left",
                };
                let runs = w.inlines(cell, p);
                w.para("TableText", &format!(r#"<w:jc w:val="{jc}"/>"#), &runs);
                w.out.push_str("</w:tc>");
            }
            w.out.push_str("</w:tr>");
        };
        row(self, &b.header, true);
        for r in &b.rows {
            row(self, r, false);
        }
        self.out.push_str("</w:tbl>");
        // A little space under the table (which also keeps two tables apart).
        let runs = if !captioned && b.number > 0 {
            self.hidden_seq("Table")
        } else {
            String::new()
        };
        let ppr = format!(
            r#"<w:spacing w:before="0" w:after="0" w:line="{}" w:lineRule="exact"/><w:ind w:firstLine="0"/>"#,
            twips(self.st.space_after.max(6.0))
        );
        self.para("", &ppr, &runs);
    }

    /// Writes its title as a heading (none when "") and a TOC field that
    /// Word fills in, with headings of levels 1 to `depth`.
    fn toc(&mut self, depth: u8, title: &str) {
        self.has_toc = true;
        if !title.is_empty() {
            let runs = self.run(title, RunProps::default());
            self.para("TOCHeading", "", &runs);
        }
        let mut sb = String::new();
        self.field(
            &mut sb,
            &format!("TOC \\o \"1-{depth}\" \\h \\z \\u"),
            "Right-click and choose Update Field to build the table of contents.",
            RunProps::default(),
        );
        self.para("", r#"<w:ind w:firstLine="0"/>"#, &sb);
    }

    /// Names a bookmark for each labelled figure, table and equation, the
    /// first one only when a label is used twice (as references resolve),
    /// and for each heading outside footnotes, for `#anchor` links to reach
    /// them by their label or id (doc::heading_ids).
    pub(super) fn collect_bookmarks(&mut self, blocks: &[Block]) {
        let ids = doc::heading_ids(blocks);
        let mut used = HashSet::new();
        let mut at = 0;
        fn walk(
            w: &mut Writer,
            bs: &[Block],
            ids: &[String],
            at: &mut usize,
            used: &mut HashSet<String>,
        ) {
            for b in bs {
                if b.ty == doc::HEADING
                    && let Some(id) = ids.get(*at)
                {
                    *at += 1;
                    let name = bookmark_name(id, used);
                    w.anchors.insert(id.clone(), name.clone());
                    w.headings.push(name);
                }
                if matches!(b.ty, doc::FIGURE | doc::TABLE | doc::EQUATION)
                    && !b.label.is_empty()
                    && b.number > 0
                    && !w.bookmarks.contains_key(&b.label)
                {
                    let name = bookmark_name(&b.label, used);
                    w.bookmarks.insert(b.label.clone(), name.clone());
                    w.anchors.insert(b.label.clone(), name);
                }
                walk(w, &b.children, ids, at, used);
                for item in &b.items {
                    walk(w, item, ids, at, used);
                }
            }
        }
        walk(self, blocks, &ids, &mut at, &mut used);
    }
}

/// A hidden Word bookmark name for `label`: it starts with an underscore,
/// holds only letters, digits and underscores, is at most 40 characters, and
/// isn't in `used` (case-insensitively).
pub(super) fn bookmark_name(label: &str, used: &mut HashSet<String>) -> String {
    let mut base: String = "_Ref".into();
    base.extend(label.chars().map(|c| {
        if c == '_' || c.is_ascii_alphanumeric() {
            c
        } else {
            '_'
        }
    }));
    base.truncate(40);
    let mut name = base.clone();
    let mut i = 2;
    while used.contains(&name.to_lowercase()) {
        let suffix = i.to_string();
        name = format!("{}{suffix}", &base[..base.len().min(40 - suffix.len())]);
        i += 1;
    }
    used.insert(name.to_lowercase());
    name
}
