//! styles.xml and numbering.xml.

use super::inline::{color, color_or, esc};
use super::{MAX_FONT_SIZE, NUM_BULLETS, NUM_HEADINGS, Writer, XML_HEADER, half, twips};

/// Run properties for a style: font ("" to inherit), bold, italic, color
/// ("" to inherit) and size in points (0 to inherit), in schema order.
pub(super) fn rpr(font: &str, bold: bool, italic: bool, col: &str, size: f64) -> String {
    let mut b = String::new();
    if !font.is_empty() {
        let f = esc(font);
        b.push_str(&format!(
            r#"<w:rFonts w:ascii="{f}" w:hAnsi="{f}" w:cs="{f}"/>"#
        ));
    }
    if bold {
        b.push_str("<w:b/><w:bCs/>");
    }
    if italic {
        b.push_str("<w:i/><w:iCs/>");
    }
    let c = color(col);
    if !c.is_empty() {
        b.push_str(&format!(r#"<w:color w:val="{c}"/>"#));
    }
    if size > 0.0 {
        let h = half(size.clamp(1.0, MAX_FONT_SIZE));
        b.push_str(&format!(r#"<w:sz w:val="{h}"/><w:szCs w:val="{h}"/>"#));
    }
    b
}

#[derive(Default)]
struct StyleDef {
    typ: &'static str,
    id: String,
    name: String,
    based_on: &'static str,
    next: &'static str,
    /// In the quick style gallery.
    quick: bool,
    /// Hidden until used.
    hidden: bool,
    priority: u32,
    ppr: String,
    rpr: String,
    /// tblPr, tcPr, tblStylePr…
    extra: String,
}

impl StyleDef {
    fn xml(&self, b: &mut String) {
        b.push_str(&format!(
            r#"<w:style w:type="{}" w:styleId="{}"><w:name w:val="{}"/>"#,
            self.typ, self.id, self.name
        ));
        if !self.based_on.is_empty() {
            b.push_str(&format!(r#"<w:basedOn w:val="{}"/>"#, self.based_on));
        }
        if !self.next.is_empty() {
            b.push_str(&format!(r#"<w:next w:val="{}"/>"#, self.next));
        }
        if self.priority > 0 {
            b.push_str(&format!(r#"<w:uiPriority w:val="{}"/>"#, self.priority));
        }
        if self.hidden {
            b.push_str("<w:semiHidden/><w:unhideWhenUsed/>");
        }
        if self.quick {
            b.push_str("<w:qFormat/>");
        }
        if !self.ppr.is_empty() {
            b.push_str(&format!("<w:pPr>{}</w:pPr>", self.ppr));
        }
        if !self.rpr.is_empty() {
            b.push_str(&format!("<w:rPr>{}</w:rPr>", self.rpr));
        }
        b.push_str(&self.extra);
        b.push_str("</w:style>");
    }
}

/// A paragraph style based on Normal, in the gallery.
fn para(id: &str, name: &str, next: &'static str, ppr: String, rpr: String) -> StyleDef {
    StyleDef {
        typ: "paragraph",
        id: id.into(),
        name: name.into(),
        based_on: "Normal",
        next,
        quick: true,
        ppr,
        rpr,
        ..Default::default()
    }
}

/// Where a list level's text starts, in twips.
pub(super) fn list_indent(level: usize) -> i64 {
    720 * (level as i64 + 1)
}

impl Writer<'_> {
    /// The font size of a heading level (1–6).
    pub(super) fn heading_size(&self, level: usize) -> f64 {
        let fs = self.st.font_size;
        let default = [fs * 1.6, fs * 1.3, fs * 1.1];
        let hs: &[f64] = if self.st.heading_sizes.is_empty() {
            &default
        } else {
            &self.st.heading_sizes
        };
        let s = hs[level.min(hs.len()) - 1];
        if s > 0.0 { s.min(MAX_FONT_SIZE) } else { fs }
    }

    pub(super) fn styles(&self) -> String {
        let st = &self.st;
        let mut b = format!(
            r#"{XML_HEADER}<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#
        );
        b.push_str(&format!(
            r#"<w:docDefaults><w:rPrDefault><w:rPr>{}<w:lang w:val="en-US"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="{}" w:line="{}" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>"#,
            rpr(&st.body_font, false, false, &st.text_color, st.font_size),
            twips(st.space_after),
            (240.0 * st.line_spacing + 0.5) as i64
        ));

        let no_indent = || r#"<w:ind w:firstLine="0"/>"#.to_string();
        let title_jc = match st.title_align.as_str() {
            "center" => "center",
            "right" => "right",
            _ => "left",
        };
        let jc = |v: &str| format!(r#"<w:jc w:val="{v}"/>"#);
        let spacing = |before: f64, after: f64| {
            format!(
                r#"<w:spacing w:before="{}" w:after="{}"/>"#,
                twips(before),
                twips(after)
            )
        };
        let caption_after = st.space_after.max(6.0);
        let accent = color_or(&st.accent_color, "auto");

        let mut normal = String::new();
        if st.first_line_indent > 0.0 {
            normal.push_str(&format!(
                r#"<w:ind w:firstLine="{}"/>"#,
                (st.first_line_indent * 1440.0 + 0.5) as i64
            ));
        }
        if st.justify {
            normal.push_str(&jc("both"));
        }
        b.push_str(r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/>"#);
        if !normal.is_empty() {
            b.push_str(&format!("<w:pPr>{normal}</w:pPr>"));
        }
        // The body font is repeated here: some readers (macOS's) skip docDefaults.
        b.push_str(&format!(
            "<w:rPr>{}</w:rPr></w:style>",
            rpr(&st.body_font, false, false, &st.text_color, st.font_size)
        ));
        b.push_str(r#"<w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/><w:uiPriority w:val="1"/><w:semiHidden/><w:unhideWhenUsed/></w:style>"#);
        b.push_str(concat!(
            r#"<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/>"#,
            r#"<w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>"#
        ));
        b.push_str(r#"<w:style w:type="numbering" w:default="1" w:styleId="NoList"><w:name w:val="No List"/><w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/></w:style>"#);

        let fs = st.font_size;
        let title_ppr = || spacing(0.0, 6.0) + &no_indent() + &jc(title_jc);
        let mut defs = vec![
            StyleDef {
                priority: 10,
                ..para(
                    "Title",
                    "Title",
                    "Normal",
                    title_ppr(),
                    rpr(
                        &st.heading_font,
                        st.heading_bold,
                        false,
                        &st.title_color,
                        st.title_size,
                    ),
                )
            },
            StyleDef {
                priority: 11,
                ..para(
                    "Subtitle",
                    "Subtitle",
                    "Normal",
                    title_ppr(),
                    rpr(
                        &st.heading_font,
                        false,
                        false,
                        &st.title_color,
                        (fs * 1.3).max(st.title_size * 0.55),
                    ),
                )
            },
            para(
                "Author",
                "Author",
                "Normal",
                spacing(4.0, 2.0) + &no_indent() + &jc(title_jc),
                rpr("", false, false, "", fs * 1.15),
            ),
            para(
                "Topic",
                "Topic",
                "Normal",
                spacing(0.0, 2.0) + &no_indent() + &jc(title_jc),
                rpr("", false, false, "", fs * 1.05),
            ),
            para(
                "Date",
                "Date",
                "Normal",
                spacing(0.0, 2.0) + &no_indent() + &jc(title_jc),
                rpr("", false, false, "", fs * 1.05),
            ),
            para(
                "AbstractTitle",
                "Abstract Title",
                "Abstract",
                "<w:keepNext/>".to_string() + &spacing(12.0, 4.0) + &no_indent() + &jc("center"),
                rpr("", true, false, "", 0.0),
            ),
            para(
                "Abstract",
                "Abstract",
                "Normal",
                r#"<w:ind w:left="720" w:right="720" w:firstLine="0"/>"#.into(),
                rpr("", false, false, "", fs * 0.95),
            ),
        ];
        if st.first_line_indent > 0.0 {
            // The body's first paragraph, and one after a heading, list,
            // figure or the like: Typst indents only a paragraph after a
            // paragraph.
            defs.push(para(
                "FirstParagraph",
                "First Paragraph",
                "Normal",
                no_indent(),
                String::new(),
            ));
        }
        for level in 1..=6 {
            let size = self.heading_size(level);
            let num_pr = if st.numbered_headings && level <= 3 {
                format!(
                    r#"<w:numPr><w:ilvl w:val="{}"/><w:numId w:val="{NUM_HEADINGS}"/></w:numPr>"#,
                    level - 1
                )
            } else {
                String::new()
            };
            defs.push(StyleDef {
                priority: 9,
                ..para(
                    &format!("Heading{level}"),
                    &format!("heading {level}"),
                    "Normal",
                    format!(
                        r#"<w:keepNext/><w:keepLines/>{num_pr}{}<w:ind w:left="0" w:firstLine="0"/>{}<w:outlineLvl w:val="{}"/>"#,
                        spacing(size * 0.9, (size * 0.3).max(3.0)),
                        jc("left"),
                        level - 1
                    ),
                    rpr(&st.heading_font, st.heading_bold, level >= 4 && !st.heading_bold, &st.heading_color, size),
                )
            });
        }
        defs.push(StyleDef {
            priority: 35,
            ..para(
                "Caption",
                "caption",
                "Normal",
                spacing(4.0, caption_after) + &no_indent() + &jc("center"),
                rpr(
                    "",
                    false,
                    st.caption_italic,
                    &st.caption_color,
                    st.caption_size,
                ),
            )
        });
        defs.push(para(
            "Figure",
            "Figure",
            "Caption",
            spacing(6.0, 4.0) + &no_indent() + &jc("center"),
            String::new(),
        ));
        defs.push(para(
            "Equation",
            "Equation",
            "Normal",
            spacing(6.0, 6.0) + &no_indent() + &jc("center"),
            String::new(),
        ));
        defs.push(StyleDef {
            priority: 29,
            ..para(
                "Quote",
                "Quote",
                "Normal",
                r#"<w:ind w:left="720" w:right="720" w:firstLine="0"/>"#.into(),
                rpr("", false, true, "", 0.0),
            )
        });
        defs.push(para(
            "SourceCode",
            "Source Code",
            "",
            r#"<w:shd w:val="clear" w:color="auto" w:fill="F2F2F2"/><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/><w:ind w:left="115" w:right="115" w:firstLine="0"/>"#.to_string()
                + &jc("left"),
            rpr(&st.mono_font, false, false, "", fs * 0.85),
        ));
        defs.push(StyleDef {
            typ: "character",
            id: "VerbatimChar".into(),
            name: "Verbatim Char".into(),
            based_on: "DefaultParagraphFont",
            quick: true,
            rpr: rpr(&st.mono_font, false, false, "", 0.0),
            ..Default::default()
        });
        defs.push(StyleDef {
            priority: 34,
            ..para(
                "ListParagraph",
                "List Paragraph",
                "",
                r#"<w:ind w:left="720" w:firstLine="0"/><w:contextualSpacing/>"#.into(),
                String::new(),
            )
        });
        defs.push(para(
            "TableText",
            "Table Text",
            "",
            r#"<w:spacing w:before="0" w:after="0"/>"#.to_string() + &no_indent() + &jc("left"),
            String::new(),
        ));
        defs.push(StyleDef {
            priority: 37,
            ..para(
                "Bibliography",
                "Bibliography",
                "Normal",
                r#"<w:ind w:left="720" w:hanging="720"/>"#.to_string() + &jc("left"),
                String::new(),
            )
        });
        defs.push(StyleDef {
            priority: 39,
            hidden: true,
            ..para(
                "TOCHeading",
                "TOC Heading",
                "Normal",
                "<w:keepNext/><w:keepLines/>".to_string()
                    + &spacing(self.heading_size(1) * 0.9, 6.0)
                    + &no_indent()
                    + &jc("left")
                    + r#"<w:outlineLvl w:val="9"/>"#,
                rpr(
                    &st.heading_font,
                    st.heading_bold,
                    false,
                    &st.heading_color,
                    self.heading_size(1),
                ),
            )
        });
        for level in 1..=6 {
            defs.push(StyleDef {
                quick: false,
                priority: 39,
                hidden: true,
                ..para(
                    &format!("TOC{level}"),
                    &format!("toc {level}"),
                    "Normal",
                    format!(
                        r#"<w:spacing w:after="100"/><w:ind w:left="{}" w:firstLine="0"/>{}"#,
                        220 * (level - 1),
                        jc("left")
                    ),
                    String::new(),
                )
            });
        }
        let hidden = |typ, id: &str, name: &str, based_on, ppr: String, rpr: String| StyleDef {
            typ,
            id: id.into(),
            name: name.into(),
            based_on,
            priority: 99,
            hidden: true,
            ppr,
            rpr,
            ..Default::default()
        };
        defs.push(hidden(
            "paragraph",
            "FootnoteText",
            "footnote text",
            "Normal",
            r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>"#.to_string() + &no_indent(),
            rpr("", false, false, "", fs * 0.85),
        ));
        defs.push(hidden(
            "paragraph",
            "FootnoteQuote",
            "Footnote Quote",
            "Quote",
            r#"<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>"#.into(),
            rpr("", false, false, "", fs * 0.85),
        ));
        defs.push(hidden(
            "character",
            "FootnoteReference",
            "footnote reference",
            "DefaultParagraphFont",
            String::new(),
            r#"<w:vertAlign w:val="superscript"/>"#.into(),
        ));
        defs.push(hidden(
            "character",
            "Hyperlink",
            "Hyperlink",
            "DefaultParagraphFont",
            String::new(),
            r#"<w:color w:val="0563C1"/><w:u w:val="single"/>"#.into(),
        ));
        defs.push(hidden(
            "paragraph",
            "Footer",
            "footer",
            "Normal",
            r#"<w:spacing w:after="0"/>"#.to_string() + &no_indent() + &jc("center"),
            rpr("", false, false, "", fs * 0.9),
        ));
        defs.push(hidden(
            "paragraph",
            "Header",
            "header",
            "Normal",
            r#"<w:spacing w:after="0"/>"#.to_string() + &no_indent() + &jc("right"),
            rpr("", false, false, "", fs * 0.9),
        ));
        let fill = color(&st.table_header_fill);
        let header_fill = if fill.is_empty() {
            String::new()
        } else {
            format!(r#"<w:shd w:val="clear" w:color="auto" w:fill="{fill}"/>"#)
        };
        defs.push(StyleDef {
            typ: "table",
            id: "PeanutTable".into(),
            name: "Peanut Table".into(),
            based_on: "TableNormal",
            quick: true,
            priority: 59,
            ppr: r#"<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>"#.to_string() + &no_indent(),
            extra: format!(
                concat!(
                    r#"<w:tblPr><w:tblBorders>"#,
                    r#"<w:top w:val="single" w:sz="8" w:space="0" w:color="{a}"/>"#,
                    r#"<w:bottom w:val="single" w:sz="8" w:space="0" w:color="{a}"/>"#,
                    r#"<w:insideH w:val="single" w:sz="4" w:space="0" w:color="{a}"/>"#,
                    r#"</w:tblBorders><w:tblCellMar><w:top w:w="60" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="60" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr>"#,
                    r#"<w:tblStylePr w:type="firstRow"><w:rPr><w:b/><w:bCs/></w:rPr><w:tcPr><w:tcBorders>"#,
                    r#"<w:bottom w:val="single" w:sz="8" w:space="0" w:color="{a}"/></w:tcBorders>{f}</w:tcPr></w:tblStylePr>"#
                ),
                a = accent,
                f = header_fill
            ),
            ..Default::default()
        });

        for d in &defs {
            d.xml(&mut b);
        }
        b.push_str("</w:styles>");
        b
    }

    /// numbering.xml: bullets, numbers (one instance per ordered list, so
    /// each starts at its own number) and heading numbers.
    pub(super) fn numbering(&self) -> String {
        let mut b = format!(
            r#"{XML_HEADER}<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#
        );
        let bullets: Vec<&str> = if self.st.bullet.is_empty() {
            vec!["•", "◦", "▪"]
        } else {
            vec![&self.st.bullet]
        };
        b.push_str(
            r#"<w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="hybridMultilevel"/>"#,
        );
        for l in 0..9 {
            b.push_str(&format!(
                r#"<w:lvl w:ilvl="{l}"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="{}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="360"/></w:pPr></w:lvl>"#,
                esc(bullets[l % bullets.len()]),
                list_indent(l)
            ));
        }
        b.push_str("</w:abstractNum>");
        if self.st.numbered_headings {
            b.push_str(
                r#"<w:abstractNum w:abstractNumId="1"><w:multiLevelType w:val="multilevel"/>"#,
            );
            let mut text = String::new();
            for l in 0..3 {
                if l > 0 {
                    text.push('.');
                }
                text.push_str(&format!("%{}", l + 1));
                b.push_str(&format!(
                    r#"<w:lvl w:ilvl="{l}"><w:start w:val="1"/><w:numFmt w:val="{}"/><w:pStyle w:val="Heading{}"/><w:suff w:val="tab"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="0" w:firstLine="0"/></w:pPr></w:lvl>"#,
                    self.st.heading_num_fmt(l),
                    l + 1
                ));
            }
            b.push_str("</w:abstractNum>");
        }
        // Each ordered list has its own definition starting at its first
        // number (readers other than Word ignore startOverride) as well as
        // the override Word goes by.
        for (i, &(level, start)) in self.ordered.iter().enumerate() {
            b.push_str(&format!(
                r#"<w:abstractNum w:abstractNumId="{}"><w:multiLevelType w:val="hybridMultilevel"/>"#,
                self.ordered_num(i) - 1
            ));
            for l in 0..9 {
                let s = if l == level { start } else { 1 };
                b.push_str(&format!(
                    r#"<w:lvl w:ilvl="{l}"><w:start w:val="{s}"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%{}."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="360"/></w:pPr></w:lvl>"#,
                    l + 1,
                    list_indent(l)
                ));
            }
            b.push_str("</w:abstractNum>");
        }
        b.push_str(&format!(
            r#"<w:num w:numId="{NUM_BULLETS}"><w:abstractNumId w:val="0"/></w:num>"#
        ));
        if self.st.numbered_headings {
            b.push_str(&format!(
                r#"<w:num w:numId="{NUM_HEADINGS}"><w:abstractNumId w:val="1"/></w:num>"#
            ));
        }
        for (i, &(level, start)) in self.ordered.iter().enumerate() {
            let n = self.ordered_num(i);
            b.push_str(&format!(
                r#"<w:num w:numId="{n}"><w:abstractNumId w:val="{}"/><w:lvlOverride w:ilvl="{level}"><w:startOverride w:val="{start}"/></w:lvlOverride></w:num>"#,
                n - 1
            ));
        }
        b.push_str("</w:numbering>");
        b
    }
}
