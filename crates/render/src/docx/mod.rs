//! The document as a Word (.docx) file (a port of the original's
//! internal/docx), styled from a template's [`DocxStyle`] with real Word
//! styles (Normal, Heading 1, Caption, …) so the result can be restyled in
//! Word. Figures and tables are numbered with SEQ fields and
//! cross-referenced with REF fields to bookmarks, so the numbers stay right
//! when the document is edited in Word.

mod blocks;
mod images;
mod inline;
mod math;
mod styles;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::doc::{Document, Meta};
use crate::style::DocxStyle;

use images::Pic;
use inline::{RunProps, esc};

/// What the writer needs drawn from outside.
pub trait Draw {
    /// An image Word can't show natively (anything but PNG, JPEG, GIF: e.g.
    /// SVG, WebP) as PNG bytes, drawn `width_pt` points wide. None → a short
    /// italic placeholder "[image: <file name>]".
    fn rasterize(&mut self, path: &str, width_pt: f64) -> Option<Vec<u8>>;
    /// Each formula (LaTeX, display) drawn with `size_pt` text as PNG at 192
    /// dpi, math in a line with its baseline at the picture's middle, in the
    /// formulas' order. None → the LaTeX source, in code style.
    fn equations(&mut self, ms: &[(String, bool)], size_pt: f64) -> Vec<Option<Vec<u8>>>;
}

/// Draws nothing: pictures Word can't show and math come out as text.
pub struct NoDraw;

impl Draw for NoDraw {
    fn rasterize(&mut self, _: &str, _: f64) -> Option<Vec<u8>> {
        None
    }
    fn equations(&mut self, _: &[(String, bool)], _: f64) -> Vec<Option<Vec<u8>>> {
        Vec::new()
    }
}

/// Renders `d` as a .docx file in style `st`. `dir` is the folder links to
/// files are relative to.
pub fn write(d: &Document, dir: Option<&Path>, st: &DocxStyle, draw: &mut dyn Draw) -> Vec<u8> {
    let mut w = Writer::new(st.clone().with_paragraphs(&d.meta.paragraphs), draw);
    w.dir = dir.map(Path::to_path_buf);
    let shown = d.meta.shown();
    w.header_text = shown.header.trim().to_string();
    w.collect_bookmarks(&d.blocks);
    w.draw_math(&d.blocks);
    w.title_block(&shown);
    w.blocks(&d.blocks);
    if w.out.is_empty() {
        w.out.push_str("<w:p/>");
    }
    let body = std::mem::take(&mut w.out);
    w.pack(&d.meta, &body)
}

// Relationship types.
const REL_BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const REL_STYLES: &str = "styles";
const REL_NUMBERING: &str = "numbering";
const REL_SETTINGS: &str = "settings";
const REL_FOOTNOTES: &str = "footnotes";
const REL_FOOTER: &str = "footer";
const REL_HEADER: &str = "header";
const REL_IMAGE: &str = "image";
const REL_HYPERLINK: &str = "hyperlink";

// Numbering instances: bullets share one, numbered headings (when the style
// has them) another, then each ordered list gets its own. Ids are
// contiguous, and each instance's definition (abstractNum) is its id - 1:
// some readers find them by position.
const NUM_BULLETS: usize = 1;
const NUM_HEADINGS: usize = 2;

/// The space between text columns, in twips (a quarter inch).
const COLUMN_GAP: i64 = 360;

/// The largest font size Word takes, in points.
const MAX_FONT_SIZE: f64 = 1638.0;

#[derive(Default)]
struct Part {
    rels: Vec<Rel>,
    ids: HashMap<String, String>,
    next: usize,
}

struct Rel {
    id: String,
    typ: &'static str,
    target: String,
    external: bool,
}

impl Part {
    /// The id of a relationship to target, added if new.
    fn add(&mut self, typ: &'static str, target: &str, external: bool) -> String {
        let key = format!("{typ} {target}");
        if let Some(id) = self.ids.get(&key) {
            return id.clone();
        }
        self.next += 1;
        let id = format!("rId{}", self.next);
        self.ids.insert(key, id.clone());
        self.rels.push(Rel {
            id: id.clone(),
            typ,
            target: target.to_string(),
            external,
        });
        id
    }
}

struct Writer<'a> {
    st: DocxStyle,
    draw: &'a mut dyn Draw,

    // twips; text_w is one column's width
    page_w: i64,
    page_h: i64,
    margin: i64,
    text_w: i64,
    /// Text columns below the title block.
    cols: i64,

    /// Where paragraphs go.
    out: String,
    /// The relationships of the part being written are the footnotes'.
    in_note_part: bool,
    doc_rels: Part,
    note_rels: Part,

    /// Pictures read or drawn, by index.
    pics: Vec<Pic>,
    /// Picture cache, by path (and raster width, or math); None for one Word can't show.
    cache: HashMap<String, Option<usize>>,
    /// Pictures placed, in order: word/media/image1.png, …
    media: Vec<usize>,
    /// The last drawing id.
    drawing: u32,

    /// Figure/table/equation label → bookmark name.
    bookmarks: HashMap<String, String>,
    /// Labels whose bookmark is written.
    placed: HashSet<String>,
    /// Each heading's bookmark name, in document order (outside footnotes).
    headings: Vec<String>,
    /// The next heading's index in `headings`.
    heading_at: usize,
    /// What `#anchor` links name (a label or heading id) → bookmark name.
    anchors: HashMap<String, String>,
    bookmark_id: u32,
    /// The folder links to files are relative to.
    dir: Option<PathBuf>,

    /// Footnote parts, in order.
    notes: Vec<String>,
    in_note: bool,
    /// Runs that start the next paragraph (a footnote's mark).
    prefix: &'static str,

    /// Style of body paragraphs here: "" (Normal), Quote, FootnoteText…
    para_style: &'static str,
    /// The block being written follows a paragraph.
    after_para: bool,
    /// Twips in from the left margin the blocks being written start: in list items and quotes.
    indent: i64,
    /// And from the right margin: in quotes.
    right: i64,
    /// Ordered lists' numbering instances: (level, start).
    ordered: Vec<(usize, u64)>,
    has_toc: bool,
    /// The front matter's header, shown in the page header; "" for none.
    header_text: String,
}

/// Converts points to twentieths of a point, for paragraph spacing, which
/// Word takes from 0 to 1584pt.
fn twips(pt: f64) -> i64 {
    (pt.clamp(0.0, 1584.0) * 20.0).round() as i64
}

/// Converts points to half-points, the unit of font sizes.
fn half(pt: f64) -> i64 {
    (pt * 2.0).round() as i64
}

/// Converts points to English Metric Units, the unit of drawings.
fn emu(pt: f64) -> i64 {
    (pt * 12700.0).round() as i64
}

impl<'a> Writer<'a> {
    fn new(mut st: DocxStyle, draw: &'a mut dyn Draw) -> Self {
        // A hand-edited template.json can hold anything: values are kept
        // within what Word reads (font sizes up to 1638pt, line spacing up to
        // 132 lines).
        if st.font_size.is_nan() || st.font_size <= 0.0 {
            st.font_size = 11.0;
        }
        st.font_size = st.font_size.min(MAX_FONT_SIZE);
        if st.line_spacing.is_nan() || st.line_spacing <= 0.0 {
            st.line_spacing = 1.0;
        }
        st.line_spacing = st.line_spacing.min(132.0);
        if st.margin.is_nan() || st.margin <= 0.0 {
            st.margin = 1.0;
        }
        if st.title_size <= 0.0 {
            st.title_size = st.font_size * 2.5;
        }
        if st.caption_size <= 0.0 {
            st.caption_size = st.font_size * 0.9;
        }
        if st.mono_font.is_empty() {
            st.mono_font = "Menlo".into();
        }
        let (page_w, page_h) = if st.paper.eq_ignore_ascii_case("a4") {
            (11906, 16838)
        } else {
            (12240, 15840)
        };
        // At least an inch of text each way, and columns at least an inch wide.
        let margin = (st.margin * 1440.0)
            .min((page_w.min(page_h) - 1440) as f64 / 2.0)
            .round() as i64;
        let cols = st
            .columns
            .max(1)
            .min((page_w - 2 * margin + COLUMN_GAP) / (1440 + COLUMN_GAP));
        let text_w = (page_w - 2 * margin - COLUMN_GAP * (cols - 1)) / cols;
        st.first_line_indent = st.first_line_indent.min(text_w as f64 / 1440.0);
        Writer {
            st,
            draw,
            page_w,
            page_h,
            margin,
            text_w,
            cols,
            out: String::new(),
            in_note_part: false,
            // The document part's fixed relationships come first: styles,
            // numbering, settings, footnotes, footer, header.
            doc_rels: Part {
                next: 6,
                ..Default::default()
            },
            note_rels: Part::default(),
            pics: Vec::new(),
            cache: HashMap::new(),
            media: Vec::new(),
            drawing: 0,
            bookmarks: HashMap::new(),
            placed: HashSet::new(),
            headings: Vec::new(),
            heading_at: 0,
            anchors: HashMap::new(),
            bookmark_id: 0,
            dir: None,
            notes: Vec::new(),
            in_note: false,
            prefix: "",
            para_style: "",
            after_para: false,
            indent: 0,
            right: 0,
            ordered: Vec::new(),
            has_toc: false,
            header_text: String::new(),
        }
    }

    /// The relationships of the part being written.
    fn part(&mut self) -> &mut Part {
        if self.in_note_part {
            &mut self.note_rels
        } else {
            &mut self.doc_rels
        }
    }

    /// The numbering id of the i'th ordered list.
    fn ordered_num(&self, i: usize) -> usize {
        if self.st.numbered_headings {
            NUM_HEADINGS + 1 + i
        } else {
            NUM_BULLETS + 1 + i
        }
    }

    fn text_height_pt(&self) -> f64 {
        (self.page_h - 2 * self.margin) as f64 / 20.0
    }

    /// Zips the parts.
    fn pack(&self, m: &Meta, body: &str) -> Vec<u8> {
        let fixed = |id: &str, typ, target: &str| Rel {
            id: id.into(),
            typ,
            target: target.into(),
            external: false,
        };
        let mut rels = vec![
            fixed("rId1", REL_STYLES, "styles.xml"),
            fixed("rId2", REL_NUMBERING, "numbering.xml"),
            fixed("rId3", REL_SETTINGS, "settings.xml"),
            fixed("rId4", REL_FOOTNOTES, "footnotes.xml"),
        ];
        if self.st.page_numbers {
            rels.push(fixed("rId5", REL_FOOTER, "footer1.xml"));
        }
        if !self.header_text.is_empty() {
            rels.push(fixed("rId6", REL_HEADER, "header1.xml"));
        }
        let mut parts: Vec<(&str, String)> = vec![
            ("[Content_Types].xml", self.content_types()),
            ("_rels/.rels", PACKAGE_RELS.to_string()),
            (
                "docProps/core.xml",
                format!(
                    "{XML_HEADER}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
                     xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" \
                     xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title><dc:creator>{}</dc:creator></cp:coreProperties>",
                    esc(&m.title),
                    esc(&m.author)
                ),
            ),
            (
                "word/_rels/document.xml.rels",
                rels_xml(rels.iter().chain(&self.doc_rels.rels)),
            ),
            ("word/document.xml", self.document(body)),
            ("word/styles.xml", self.styles()),
            ("word/numbering.xml", self.numbering()),
            ("word/settings.xml", self.settings()),
            (
                "word/footnotes.xml",
                format!(
                    "{XML_HEADER}<w:footnotes {NAMESPACES}>{FOOTNOTE_SEPARATORS}{}</w:footnotes>",
                    self.notes.concat()
                ),
            ),
        ];
        if !self.note_rels.rels.is_empty() {
            parts.push((
                "word/_rels/footnotes.xml.rels",
                rels_xml(self.note_rels.rels.iter()),
            ));
        }
        if self.st.page_numbers {
            parts.push(("word/footer1.xml", self.footer()));
        }
        if !self.header_text.is_empty() {
            parts.push(("word/header1.xml", self.header()));
        }
        let mut z = Zip::default();
        for (name, body) in &parts {
            z.add(name, body.as_bytes());
        }
        for &i in &self.media {
            let p = &self.pics[i];
            z.add(&format!("word/media/{}", p.name), &p.data);
        }
        z.finish()
    }

    fn content_types(&self) -> String {
        let mut b = String::from(XML_HEADER);
        b.push_str(concat!(
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
            r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
            r#"<Default Extension="png" ContentType="image/png"/>"#,
            r#"<Default Extension="jpeg" ContentType="image/jpeg"/>"#,
            r#"<Default Extension="gif" ContentType="image/gif"/>"#,
            r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#,
            r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#,
            r#"<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#,
            r#"<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>"#,
            r#"<Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/>"#,
        ));
        if self.st.page_numbers {
            b.push_str(r#"<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>"#);
        }
        if !self.header_text.is_empty() {
            b.push_str(r#"<Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>"#);
        }
        b.push_str(r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#);
        b
    }

    fn document(&self, body: &str) -> String {
        format!(
            "{XML_HEADER}<w:document {NAMESPACES}><w:body>{body}{}</w:body></w:document>",
            self.sect_pr(self.cols, self.cols > 1)
        )
    }

    /// A section's properties: the page, with `cols` text columns. A
    /// continuous section follows the one before on the same page.
    fn sect_pr(&self, cols: i64, continuous: bool) -> String {
        let mut b = String::from("<w:sectPr>");
        if !self.header_text.is_empty() {
            b.push_str(r#"<w:headerReference w:type="default" r:id="rId6"/>"#);
        }
        if self.st.page_numbers {
            b.push_str(r#"<w:footerReference w:type="default" r:id="rId5"/>"#);
        }
        if continuous {
            b.push_str(r#"<w:type w:val="continuous"/>"#);
        }
        let edge = 720.min(self.margin / 2);
        let m = self.margin;
        b.push_str(&format!(
            r#"<w:pgSz w:w="{}" w:h="{}"/><w:pgMar w:top="{m}" w:right="{m}" w:bottom="{m}" w:left="{m}" w:header="{edge}" w:footer="{edge}" w:gutter="0"/>"#,
            self.page_w, self.page_h
        ));
        if cols > 1 {
            b.push_str(&format!(
                r#"<w:cols w:num="{cols}" w:space="{COLUMN_GAP}"/>"#
            ));
        } else {
            b.push_str(r#"<w:cols w:space="720"/>"#);
        }
        b.push_str("</w:sectPr>");
        b
    }

    fn footer(&self) -> String {
        let mut b = format!(
            r#"{XML_HEADER}<w:ftr {NAMESPACES}><w:p><w:pPr><w:pStyle w:val="Footer"/><w:jc w:val="center"/></w:pPr>"#
        );
        self.field(&mut b, "PAGE", "1", RunProps::default());
        b.push_str("</w:p></w:ftr>");
        b
    }

    /// The page header: the front matter's header, at the right.
    fn header(&self) -> String {
        format!(
            r#"{XML_HEADER}<w:hdr {NAMESPACES}><w:p><w:pPr><w:pStyle w:val="Header"/></w:pPr>{}</w:p></w:hdr>"#,
            self.run(&self.header_text, RunProps::default())
        )
    }

    fn settings(&self) -> String {
        let update = if self.has_toc {
            r#"<w:updateFields w:val="true"/>"#
        } else {
            ""
        };
        format!(
            concat!(
                "{}",
                r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
                r#"<w:zoom w:percent="100"/><w:defaultTabStop w:val="720"/><w:characterSpacingControl w:val="doNotCompress"/>"#,
                "{}",
                r#"<w:footnotePr><w:footnote w:id="-1"/><w:footnote w:id="0"/></w:footnotePr>"#,
                r#"<w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat>"#,
                "</w:settings>"
            ),
            XML_HEADER, update
        )
    }
}

fn rels_xml<'r>(rels: impl Iterator<Item = &'r Rel>) -> String {
    let mut b = format!(
        r#"{XML_HEADER}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#
    );
    for r in rels {
        let mode = if r.external {
            r#" TargetMode="External""#
        } else {
            ""
        };
        b.push_str(&format!(
            r#"<Relationship Id="{}" Type="{REL_BASE}{}" Target="{}"{mode}/>"#,
            r.id,
            r.typ,
            esc(&r.target)
        ));
    }
    b.push_str("</Relationships>");
    b
}

const XML_HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

const NAMESPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#
);

const PACKAGE_RELS: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>"#,
    "</Relationships>"
);

const FOOTNOTE_SEPARATORS: &str = concat!(
    r#"<w:footnote w:type="separator" w:id="-1"><w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/><w:ind w:firstLine="0"/></w:pPr><w:r><w:separator/></w:r></w:p></w:footnote>"#,
    r#"<w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/><w:ind w:firstLine="0"/></w:pPr><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>"#
);

/// A zip archive of deflated files, built in memory.
#[derive(Default)]
pub(crate) struct Zip {
    data: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

impl Zip {
    pub(crate) fn add(&mut self, name: &str, body: &[u8]) {
        let mut crc = flate2::Crc::new();
        crc.update(body);
        let mut enc =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(body).expect("writing to memory");
        let packed = enc.finish().expect("writing to memory");
        let offset = self.data.len() as u32;
        // version, flags (UTF-8 names), deflate, time, date (1980-01-01), crc, sizes, name length.
        let mut common = Vec::with_capacity(26);
        for v in [20u16, 0x0800, 8, 0, 0x21] {
            common.extend_from_slice(&v.to_le_bytes());
        }
        for v in [crc.sum(), packed.len() as u32, body.len() as u32] {
            common.extend_from_slice(&v.to_le_bytes());
        }
        common.extend_from_slice(&(name.len() as u16).to_le_bytes());

        self.data.extend_from_slice(&0x04034b50u32.to_le_bytes());
        self.data.extend_from_slice(&common);
        self.data.extend_from_slice(&0u16.to_le_bytes()); // extra length
        self.data.extend_from_slice(name.as_bytes());
        self.data.extend_from_slice(&packed);

        self.central.extend_from_slice(&0x02014b50u32.to_le_bytes());
        self.central.extend_from_slice(&20u16.to_le_bytes()); // made by
        self.central.extend_from_slice(&common);
        // extra, comment, disk, internal attributes; external attributes; offset
        self.central.extend_from_slice(&[0; 8]);
        self.central.extend_from_slice(&0u32.to_le_bytes());
        self.central.extend_from_slice(&offset.to_le_bytes());
        self.central.extend_from_slice(name.as_bytes());
        self.count += 1;
    }

    pub(crate) fn finish(mut self) -> Vec<u8> {
        let at = self.data.len() as u32;
        let size = self.central.len() as u32;
        self.data.append(&mut self.central);
        self.data.extend_from_slice(&0x06054b50u32.to_le_bytes());
        self.data.extend_from_slice(&[0; 4]); // disks
        self.data.extend_from_slice(&self.count.to_le_bytes());
        self.data.extend_from_slice(&self.count.to_le_bytes());
        self.data.extend_from_slice(&size.to_le_bytes());
        self.data.extend_from_slice(&at.to_le_bytes());
        self.data.extend_from_slice(&0u16.to_le_bytes()); // comment length
        self.data
    }
}
