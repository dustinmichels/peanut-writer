//! How a template looks outside Typst (Word, the web page): template.json's
//! `docx` (a port of the original's templates.DocxStyle).

use serde::{Deserialize, Serialize};

/// How a template looks in Word. Colors are RRGGBB.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct DocxStyle {
    /// "letter" or "a4".
    pub paper: String,
    /// Inches, every side.
    pub margin: f64,
    /// Text columns below the title block; 0 or 1 for one.
    pub columns: i64,
    pub body_font: String,
    /// Headings and the title.
    pub heading_font: String,
    /// Code.
    pub mono_font: String,
    /// Body text, points.
    pub font_size: f64,
    /// Multiple of single spacing.
    pub line_spacing: f64,
    /// Points after each paragraph.
    pub space_after: f64,
    /// Inches; 0 for none.
    pub first_line_indent: f64,
    pub justify: bool,
    pub text_color: String,
    pub heading_color: String,
    /// Points for levels 1–3; deeper levels use the last.
    pub heading_sizes: Vec<f64>,
    pub heading_bold: bool,
    /// 1, 1.1, 1.1.1
    pub numbered_headings: bool,
    /// Points.
    pub title_size: f64,
    pub title_color: String,
    /// "left", "center" or "right".
    pub title_align: String,
    /// Right-align dates and locations after " | ".
    pub entry_tabs: bool,
    /// A hairline under the title and byline.
    pub title_rule: bool,
    /// Points.
    pub caption_size: f64,
    pub caption_color: String,
    pub caption_italic: bool,
    /// Rules and table borders.
    pub accent_color: String,
    /// "" for none.
    pub table_header_fill: String,
    /// Centered in the footer.
    pub page_numbers: bool,
    /// Every list level's marker; "" for • ◦ ▪.
    pub bullet: String,
    /// Before each heading (see [`icon_text`]); "" for none.
    pub heading_icon: String,
    /// With `numbered_headings`, the Typst pattern ("1.1", "I.1", "I.A.1",
    /// "A.1"); "" for 1.1.
    pub heading_numbers: String,
}

/// Word styles a template.json leaves out take Wordy's look.
impl Default for DocxStyle {
    fn default() -> Self {
        let s = String::from;
        DocxStyle {
            paper: s("letter"),
            margin: 1.0,
            columns: 0,
            body_font: s("Aptos"),
            heading_font: s("Aptos Display"),
            mono_font: s("Menlo"),
            font_size: 11.0,
            line_spacing: 1.15,
            space_after: 8.0,
            first_line_indent: 0.0,
            justify: false,
            text_color: s("000000"),
            heading_color: s("0F4761"),
            heading_sizes: vec![20.0, 16.0, 14.0],
            heading_bold: false,
            numbered_headings: false,
            title_size: 28.0,
            title_color: s("000000"),
            title_align: s("left"),
            entry_tabs: false,
            title_rule: false,
            caption_size: 9.0,
            caption_color: s("0E2841"),
            caption_italic: true,
            accent_color: s("0F4761"),
            table_header_fill: String::new(),
            page_numbers: false,
            bullet: String::new(),
            heading_icon: String::new(),
            heading_numbers: String::new(),
        }
    }
}

impl DocxStyle {
    /// template.json's `docx` over the defaults; the defaults when it has none
    /// or can't be read.
    pub fn from_template_json(json: &str) -> DocxStyle {
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct Meta {
            docx: DocxStyle,
        }
        serde_json::from_str::<Meta>(json.trim_start_matches('\u{feff}'))
            .unwrap_or_default()
            .docx
    }

    /// The counting symbol of heading level `l` (from 0).
    fn heading_symbol(&self, l: usize) -> u8 {
        let p = if self.heading_numbers.is_empty() {
            "1.1"
        } else {
            &self.heading_numbers
        };
        let syms: Vec<u8> = p.bytes().filter(|&c| c != b'.').collect();
        syms.get(l.min(syms.len().saturating_sub(1)))
            .copied()
            .unwrap_or(b'1')
    }

    /// Word's numFmt for heading level `l` (from 0).
    pub fn heading_num_fmt(&self, l: usize) -> &'static str {
        match self.heading_symbol(l) {
            b'I' => "upperRoman",
            b'A' => "upperLetter",
            _ => "decimal",
        }
    }

    /// A heading's number from the counts of levels 1 to its own, as Typst
    /// writes it: 2.1, II.A.1.
    pub fn heading_number(&self, counts: &[usize]) -> String {
        counts
            .iter()
            .enumerate()
            .map(|(l, &n)| match self.heading_symbol(l) {
                _ if n < 1 => n.to_string(),
                b'I' => roman(n),
                b'A' => {
                    let mut s = Vec::new();
                    let mut n = n;
                    while n > 0 {
                        s.push(b'A' + ((n - 1) % 26) as u8);
                        n = (n - 1) / 26;
                    }
                    s.reverse();
                    String::from_utf8(s).unwrap()
                }
                _ => n.to_string(),
            })
            .collect::<Vec<_>>()
            .join(".")
    }

    /// The style with its paragraphs set apart the way front matter's
    /// `paragraphs` asks: "spaced" (a gap) or "indented" (the first line);
    /// others keep it. As peanut.typ's: a 0.75em gap or a 1.5em indent.
    pub fn with_paragraphs(mut self, p: &str) -> DocxStyle {
        let size = if self.font_size != 0.0 {
            self.font_size
        } else {
            11.0
        };
        match p {
            "spaced" if self.first_line_indent > 0.0 => {
                self.first_line_indent = 0.0;
                self.space_after = 0.75 * size;
            }
            "indented" if self.first_line_indent == 0.0 => {
                self.first_line_indent = 1.5 * size / 72.0;
                self.space_after = 0.0;
            }
            _ => {}
        }
        self
    }
}

/// A heading icon as text, for Word and the web page: the peanut is drawn
/// only in Typst.
pub fn icon_text(icon: &str) -> &str {
    if icon == "peanut" { "🥜" } else { icon }
}

fn roman(mut n: usize) -> String {
    const R: [(usize, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut s = String::new();
    for (v, r) in R {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_number() {
        for (pattern, counts, want) in [
            ("", &[2, 1][..], "2.1"),
            ("I.A.1", &[14, 2, 3][..], "XIV.B.3"),
            ("I.1", &[4, 9, 1][..], "IV.9.1"),
            ("A.1", &[28][..], "AB"),
            ("I.A.1", &[1, 2, 3, 4][..], "I.B.3.4"),
        ] {
            let st = DocxStyle {
                heading_numbers: pattern.into(),
                ..Default::default()
            };
            assert_eq!(st.heading_number(counts), want, "{pattern} {counts:?}");
        }
    }

    #[test]
    fn reads_template_docx() {
        let st =
            DocxStyle::from_template_json(r#"{"docx": {"bodyFont": "Georgia", "fontSize": 12}}"#);
        assert_eq!(st.body_font, "Georgia");
        assert_eq!(st.font_size, 12.0);
        assert_eq!(st.heading_font, "Aptos Display");
    }
}
