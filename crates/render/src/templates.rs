//! The output templates: how a document looks as PDF (a Typst file) and as Word (`docx` styles).
//! Built-in ones are embedded; more are folders in the user's templates folder (see [`user_dir`]),
//! each holding `template.typ` and `template.json`. User templates are read afresh whenever
//! they're asked for, so an edit to one shows at the next compile.
//!
//! A document's own template (Design → Customize, Template Studio) is a [`Custom`], kept beside it
//! as `Name.template.json` and named in its front matter by [`CUSTOM_ID`].

mod unzip;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use typst::World;
use typst::layout::{Frame, FrameItem, Transform};
use typst::model::Destination;

use crate::style::DocxStyle;
use crate::{Engine, Page, Request, write_atomic};

/// Built-in templates in the gallery's order: id, template.typ, template.json.
macro_rules! builtin {
    ($($id:literal),* $(,)?) => {
        &[$(($id,
            include_str!(concat!("../templates/", $id, "/template.typ")),
            include_str!(concat!("../templates/", $id, "/template.json")),
        )),*]
    };
}

/// The everyday ones first (the ribbon shows the first six), then by kind, the illustrated
/// novelties last.
static BUILTIN: &[(&str, &str, &str)] = builtin!(
    "classic",
    "wordy",
    "basic",
    "minimal",
    "report",
    "academic",
    "memo",
    "studio-resume",
    "technical",
    "manuscript",
    "journal",
    "book",
    "editorial",
    "elegant",
    "peanut",
    "peanut-lite",
    "broadsheet",
    "concert-program",
    "field-guide",
    "pelagic",
    "perigee",
    "wayfinder",
    "bicycle",
    "common-ground",
);

/// Draws a template that has a [`Theme`], reading it as theme.json.
const STUDIO_TYP: &str = include_str!("../typst/studio.typ");

/// Sample documents the gallery shows templates with, by template id.
const SAMPLES: &[(&str, &str)] = &[
    ("academic", include_str!("../samples/academic.md")),
    ("bicycle", include_str!("../samples/bicycle.md")),
    ("broadsheet", include_str!("../samples/broadsheet.md")),
    ("classic", include_str!("../samples/classic.md")),
    ("common-ground", include_str!("../samples/common-ground.md")),
    (
        "concert-program",
        include_str!("../samples/concert-program.md"),
    ),
    ("elegant", include_str!("../samples/elegant.md")),
    ("field-guide", include_str!("../samples/field-guide.md")),
    ("manuscript", include_str!("../samples/manuscript.md")),
    ("minimal", include_str!("../samples/minimal.md")),
    ("peanut", include_str!("../samples/peanut.md")),
    ("report", include_str!("../samples/report.md")),
    ("studio-resume", include_str!("../samples/studio-resume.md")),
];

/// The template used when a document names none, or one that doesn't exist.
pub const DEFAULT: &str = "classic";

/// What a document's front matter names its own template ([`Custom`]) by. No other template can
/// have it.
pub const CUSTOM_ID: &str = "custom";

/// Each file read from a zip being imported is at most this big.
const MAX_IMPORT: usize = 8 << 20;

/// Whether a user template folder can't be named `id`.
fn reserved(id: &str) -> bool {
    id == CUSTOM_ID || BUILTIN.iter().any(|b| b.0 == id)
}

// --- Template --------------------------------------------------------------------------------

/// One output template.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub description: String,
    pub tags: Vec<String>,
    pub builtin: bool,
    pub docx: DocxStyle,
    /// A custom template's base template; "" for others.
    pub base: String,
    /// A custom template's changes to its base; a saved one's to the template it was made from.
    pub style: Style,
    /// The whole look, for a template drawn by Template Studio's Typst; None for others.
    pub theme: Option<Theme>,
    /// When a user template's files last changed, in Unix milliseconds; 0 for a built-in one.
    pub modified: u64,
    /// The Theme settings a template that draws itself reads, with its own look's values:
    /// Template Studio keeps its Typst and offers only these. None for others.
    pub studio: Option<Map<String, Value>>,
    /// The figure borders its template.typ adds, drawn by its `figure-borders`.
    pub borders: Vec<Border>,
    /// The user template's folder; None for a built-in one.
    dir: Option<PathBuf>,
    /// A custom template's base's Style.
    base_style: Style,
}

/// A figure border a template adds: its id, as `border=` names it, and its name in the figure
/// dialog.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Border {
    pub id: String,
    pub name: String,
}

impl Template {
    /// The user template's folder; None for a built-in one.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// The style.json Typst gets: a custom template's changes over its base's own. A theme's
    /// template draws all but its heading icon itself.
    pub fn typst_style(&self) -> Style {
        match &self.theme {
            Some(th) => Style {
                heading_icon: th.heading_icon.clone(),
                ..Style::default()
            },
            None => self.style.over(&self.base_style),
        }
    }

    /// The template's Typst file (a custom template's base's, or Template Studio's for its theme
    /// unless its base draws itself).
    pub fn source(&self) -> Result<String, String> {
        if self.theme.is_some() && self.studio.is_none() && self.dir.is_none() {
            return Ok(STUDIO_TYP.to_string());
        }
        if self.builtin {
            let id = if self.base.is_empty() {
                &self.id
            } else {
                &self.base
            };
            return BUILTIN
                .iter()
                .find(|b| b.0 == id)
                .map(|b| b.1.to_string())
                .ok_or_else(|| format!("there's no template \"{id}\""));
        }
        let dir = self.dir.as_deref().ok_or("the template has no folder")?;
        std::fs::read_to_string(dir.join("template.typ"))
            .map_err(|e| format!("{}: template.typ: {e}", self.name))
    }

    /// Whether the template is one of the user's (in the templates folder).
    pub fn is_user(&self) -> bool {
        !self.builtin && self.id != CUSTOM_ID
    }
}

// --- Style (Customize) -----------------------------------------------------------------------

/// The fonts, colors and look a document's custom template changes in the template it's based
/// on; "" and 0 keep the base's. Colors are RRGGBB. It reaches Word through `docx`, and Typst as
/// style.json, which the built-in templates read through style.typ.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Style {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub body_font: String,
    /// Headings and the title.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub heading_font: String,
    /// Code.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mono_font: String,
    /// Body text, points.
    #[serde(skip_serializing_if = "is_zero")]
    pub font_size: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text_color: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub heading_color: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title_color: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub caption_color: String,
    /// Rules and table borders.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub accent_color: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub table_header_fill: String,
    /// A multiple of single spacing: one of [`LINE_SPACINGS`].
    #[serde(skip_serializing_if = "is_zero")]
    pub line_spacing: f64,
    /// Every list level's marker: one of [`BULLETS`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub bullet: String,
    /// Before each heading: one of [`HEADING_ICONS`]; "none" for none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub heading_icon: String,
    /// One of [`HEADING_NUMBERS`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub heading_numbers: String,
    /// One of [`FOOTERS`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub footer: String,
}

fn is_zero(f: &f64) -> bool {
    *f == 0.0
}

/// The line spacings Customize offers.
pub const LINE_SPACINGS: &[f64] = &[1.0, 1.5, 2.0];
/// The bullets Customize and Template Studio offer.
pub const BULLETS: &[&str] = &["•", "◦", "▪", "■", "●", "–", "➤", "✓", "★"];
/// The heading icons: "none" for none; the peanut is drawn only in Typst.
pub const HEADING_ICONS: &[&str] = &["none", "peanut", "§", "❧", "◆", "▸", "★", "✦"];
/// Typst numbering patterns: each level's counting symbol, the last repeating for deeper levels.
pub const HEADING_NUMBERS: &[&str] = &["none", "1.1", "I.1", "I.A.1", "A.1"];
/// "page" is the page number alone, centered, in place of the template's own footer.
pub const FOOTERS: &[&str] = &["none", "page"];

fn or(a: &str, b: &str) -> String {
    if a.is_empty() { b } else { a }.to_string()
}

fn or_f(a: f64, b: f64) -> f64 {
    if a == 0.0 { b } else { a }
}

/// A font name on one line, single spaced.
fn tidy_font(f: &mut String) {
    *f = f
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
}

/// A color upper case, without "#"; Err unless it's RRGGBB (or "" when `optional`).
fn tidy_color(c: &mut String, optional: bool) -> Result<(), String> {
    *c = c.trim().trim_start_matches('#').to_uppercase();
    let ok = c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit());
    if ok || (optional && c.is_empty()) {
        Ok(())
    } else {
        Err(format!("{c:?} isn't a color: use RRGGBB"))
    }
}

impl Style {
    /// `self` with `b`'s values where it keeps the base's.
    fn over(&self, b: &Style) -> Style {
        Style {
            body_font: or(&self.body_font, &b.body_font),
            heading_font: or(&self.heading_font, &b.heading_font),
            mono_font: or(&self.mono_font, &b.mono_font),
            font_size: or_f(self.font_size, b.font_size),
            text_color: or(&self.text_color, &b.text_color),
            heading_color: or(&self.heading_color, &b.heading_color),
            title_color: or(&self.title_color, &b.title_color),
            caption_color: or(&self.caption_color, &b.caption_color),
            accent_color: or(&self.accent_color, &b.accent_color),
            table_header_fill: or(&self.table_header_fill, &b.table_header_fill),
            line_spacing: or_f(self.line_spacing, b.line_spacing),
            bullet: or(&self.bullet, &b.bullet),
            heading_icon: or(&self.heading_icon, &b.heading_icon),
            heading_numbers: or(&self.heading_numbers, &b.heading_numbers),
            footer: or(&self.footer, &b.footer),
        }
    }

    /// Tidies the style (colors upper case, without "#"; fonts on one line) and reports what's
    /// wrong with it.
    pub fn check(&mut self) -> Result<(), String> {
        for f in [
            &mut self.body_font,
            &mut self.heading_font,
            &mut self.mono_font,
        ] {
            tidy_font(f);
        }
        if self.font_size != 0.0 && !(6.0..=72.0).contains(&self.font_size) {
            return Err(format!(
                "a font size of {}pt is out of range (6–72)",
                self.font_size
            ));
        }
        for c in [
            &mut self.text_color,
            &mut self.heading_color,
            &mut self.title_color,
            &mut self.caption_color,
            &mut self.accent_color,
            &mut self.table_header_fill,
        ] {
            tidy_color(c, true)?;
        }
        if self.line_spacing != 0.0 && !LINE_SPACINGS.contains(&self.line_spacing) {
            return Err(format!(
                "a line spacing of {} isn't one of 1, 1.5, 2",
                self.line_spacing
            ));
        }
        let one_of = |v: &str, what: &str, opts: &[&str]| {
            if v.is_empty() || opts.contains(&v) {
                Ok(())
            } else {
                Err(format!("{v:?} isn't {what}: use one of {}", opts.join(" ")))
            }
        };
        one_of(&self.bullet, "a bullet", BULLETS)?;
        one_of(&self.heading_icon, "a heading icon", HEADING_ICONS)?;
        one_of(
            &self.heading_numbers,
            "a heading numbering",
            HEADING_NUMBERS,
        )?;
        one_of(&self.footer, "a footer", FOOTERS)
    }
}

// --- Custom ----------------------------------------------------------------------------------

/// A document's own template: the template it's based on with some fonts, colors and look
/// changed, or a whole [`Theme`] made in Template Studio (`base` is then what it started from).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Custom {
    pub base: String,
    pub style: Style,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
}

impl Custom {
    /// A custom template based on `base` with nothing changed: a theme's template's starts with
    /// its theme.
    pub fn new(base: &str) -> Custom {
        let t = get(base);
        Custom {
            base: t.id,
            style: Style::default(),
            theme: t.theme,
        }
    }

    /// Tidies it and reports what's wrong with it.
    pub fn check(&mut self) -> Result<(), String> {
        self.style.check()?;
        match &mut self.theme {
            Some(th) => th.check(),
            None => Ok(()),
        }
    }

    /// The custom template: its base under [`CUSTOM_ID`] with its Style applied to the Word
    /// styles, or its theme. A base that's gone is [`DEFAULT`].
    pub fn template(&self) -> Template {
        let mut t = get(&self.base);
        if let Some(th) = &self.theme {
            let mut ct = Template {
                id: CUSTOM_ID.into(),
                name: "Custom".into(),
                base: t.id.clone(),
                theme: Some(th.clone()),
                docx: th.docx(),
                tags: t.tags.clone(),
                description: format!("This document's own template, started from {}.", t.name),
                ..Template::default()
            };
            if t.studio.is_some() {
                // Drawn by the base's own Typst.
                ct.studio = t.studio;
                ct.builtin = t.builtin;
                ct.dir = t.dir;
                ct.borders = t.borders;
            }
            return ct;
        }
        t.description = format!("This document's own version of {}.", t.name);
        t.base_style = std::mem::take(&mut t.style);
        t.base = std::mem::replace(&mut t.id, CUSTOM_ID.into());
        t.style = self.style.clone();
        t.name = "Custom".into();
        let (s, d) = (&self.style, &mut t.docx);
        d.body_font = or(&s.body_font, &d.body_font);
        d.heading_font = or(&s.heading_font, &d.heading_font);
        d.mono_font = or(&s.mono_font, &d.mono_font);
        d.font_size = or_f(s.font_size, d.font_size);
        d.text_color = or(&s.text_color, &d.text_color);
        d.heading_color = or(&s.heading_color, &d.heading_color);
        d.title_color = or(&s.title_color, &d.title_color);
        d.caption_color = or(&s.caption_color, &d.caption_color);
        d.accent_color = or(&s.accent_color, &d.accent_color);
        d.table_header_fill = or(&s.table_header_fill, &d.table_header_fill);
        d.line_spacing = or_f(s.line_spacing, d.line_spacing);
        d.bullet = or(&s.bullet, &d.bullet);
        d.heading_icon = if s.heading_icon == "none" {
            String::new()
        } else {
            or(&s.heading_icon, &d.heading_icon)
        };
        match s.heading_numbers.as_str() {
            "" => {}
            "none" => d.numbered_headings = false,
            n => {
                d.numbered_headings = true;
                d.heading_numbers = n.into();
            }
        }
        if !s.footer.is_empty() {
            d.page_numbers = s.footer == "page";
        }
        t
    }
}

/// Where the document at `md` keeps its own template: `Name.template.json` beside `Name.md`.
pub fn custom_path(md: &Path) -> PathBuf {
    md.with_extension("template.json")
}

/// The custom template kept in the file at `p`; None if there's none.
pub fn read_custom(p: &Path) -> Result<Option<Custom>, String> {
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    let b = match std::fs::read(p) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{name}: {e}")),
    };
    let mut c: Custom = serde_json::from_slice(&b).map_err(|e| format!("{name}: {e}"))?;
    c.check().map_err(|e| format!("{name}: {e}"))?;
    Ok(Some(c))
}

/// Tidies `c` and keeps it in the file at `p`.
pub fn write_custom(p: &Path, c: &mut Custom) -> Result<(), String> {
    c.check()?;
    let mut b = serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?;
    b.push(b'\n');
    write_atomic(p, &b)
}

/// The template a document names by `id`: its own one (`custom`) for [`CUSTOM_ID`].
pub fn resolve(id: &str, custom: Option<&Custom>) -> Template {
    match custom {
        Some(c) if id == CUSTOM_ID => c.template(),
        _ => get(id),
    }
}

/// Adds `c` to the user's templates folder as a new template named `name`, which keeps `c`'s
/// changes to its base, and returns its id.
pub fn save(c: &Custom, name: &str, description: &str) -> Result<String, String> {
    let mut c = c.clone();
    c.check()?;
    let mut t = c.template();
    let src = t.source()?;
    t.name = name.trim().to_string();
    if t.name.is_empty() {
        return Err("a template needs a name".into());
    }
    t.description = description.trim().to_string();
    if t.theme.is_none() {
        t.style = t.typst_style();
    }
    let dir = create(&slug(&t.name), src.as_bytes(), &t)?;
    Ok(file_name(&dir))
}

// --- Theme (Template Studio) -----------------------------------------------------------------

/// A whole look, every part of it set: what Template Studio edits. A template with one is drawn
/// by studio.typ, which reads it as theme.json, and its Word styles come from it. Colors are
/// RRGGBB; one that may be "" is none. Read over [`Theme::default`], so an older theme lacking
/// newer settings gets the defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Theme {
    // Page. Margins and the gap in inches.
    pub paper: String,
    pub margin_top: f64,
    pub margin_bottom: f64,
    pub margin_left: f64,
    pub margin_right: f64,
    /// Below the title block: 1–3.
    pub columns: i64,
    pub column_gap: f64,
    // The header and the page numbers in the footer.
    pub header_align: String,
    pub header_size: f64,
    pub header_color: String,
    pub header_italic: bool,
    pub header_rule: bool,
    pub page_numbers: String,
    pub page_number_align: String,
    // Body text.
    pub body_font: String,
    pub heading_font: String,
    pub mono_font: String,
    pub font_size: f64,
    pub text_color: String,
    pub accent_color: String,
    pub line_spacing: f64,
    /// Points between paragraphs.
    pub paragraph_spacing: f64,
    /// Em; 0 for none.
    pub first_line_indent: f64,
    pub justify: bool,
    pub hyphenate: bool,
    // The title block. Sizes in points.
    pub title_size: f64,
    pub title_color: String,
    pub title_bold: bool,
    pub title_case: String,
    pub title_align: String,
    pub title_rule: bool,
    pub subtitle_size: f64,
    pub subtitle_color: String,
    pub subtitle_italic: bool,
    pub byline_size: f64,
    pub byline_color: String,
    pub byline_case: String,
    pub title_space_below: f64,
    // Headings: levels 1–3, deeper ones as the last.
    #[serde(deserialize_with = "headings_or_default")]
    pub headings: Vec<HeadingStyle>,
    pub heading_numbers: String,
    pub heading_icon: String,
    pub chapter_break: bool,
    // Lists.
    #[serde(deserialize_with = "bullets_or_default")]
    pub bullets: Vec<String>,
    pub bullet_color: String,
    pub list_indent: f64,
    // Links and quotes.
    pub link_color: String,
    pub link_underline: bool,
    pub quote_style: String,
    pub quote_color: String,
    pub quote_italic: bool,
    // Code.
    pub code_fill: String,
    /// Em of the text around it.
    pub code_size: f64,
    pub code_radius: f64,
    // Tables.
    pub table_style: String,
    pub table_rule_color: String,
    pub table_header_fill: String,
    pub table_header_color: String,
    pub table_header_bold: bool,
    pub table_stripe_fill: String,
    pub table_size: f64,
    // Captions and footnotes.
    pub caption_size: f64,
    pub caption_color: String,
    pub caption_italic: bool,
    pub caption_label: String,
    pub caption_align: String,
    pub table_caption_top: bool,
    pub footnote_size: f64,
}

/// One heading level's look. Sizes and spaces in points.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HeadingStyle {
    pub size: f64,
    pub weight: String,
    pub italic: bool,
    pub color: String,
    pub case: String,
    pub align: String,
    pub space_above: f64,
    pub space_below: f64,
    pub rule: String,
}

pub const ALIGNS: &[&str] = &["left", "center", "right"];
pub const CASES: &[&str] = &["none", "upper", "smallcaps"];
pub const WEIGHTS: &[&str] = &["regular", "medium", "bold"];
pub const HEADING_RULES: &[&str] = &["none", "below", "above"];
/// 1, Page 1, 1 of 9, – 1 –.
pub const PAGE_NUMBER_STYLES: &[&str] = &["none", "1", "page", "of", "dash"];
pub const QUOTE_STYLES: &[&str] = &["bar", "indent", "box"];
/// Booktabs, every cell boxed, rows ruled, a rule under the header.
pub const TABLE_STYLES: &[&str] = &["ruled", "grid", "lines", "minimal"];
pub const CAPTION_LABELS: &[&str] = &["plain", "bold", "smallcaps", "accent"];

fn headings_or_default<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<HeadingStyle>, D::Error> {
    let v = Option::<Vec<HeadingStyle>>::deserialize(d)?.unwrap_or_default();
    Ok(if v.is_empty() {
        Theme::default().headings
    } else {
        v
    })
}

fn bullets_or_default<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = Option::<Vec<String>>::deserialize(d)?.unwrap_or_default();
    Ok(if v.is_empty() {
        Theme::default().bullets
    } else {
        v
    })
}

/// A plain, readable look.
impl Default for Theme {
    fn default() -> Self {
        let s = String::from;
        let h = |size: f64, above: f64, below: f64| HeadingStyle {
            size,
            weight: s("bold"),
            italic: false,
            color: s("1F2933"),
            case: s("none"),
            align: s("left"),
            space_above: above,
            space_below: below,
            rule: s("none"),
        };
        Theme {
            paper: s("letter"),
            margin_top: 1.0,
            margin_bottom: 1.0,
            margin_left: 1.0,
            margin_right: 1.0,
            columns: 1,
            column_gap: 0.3,
            header_align: s("right"),
            header_size: 9.0,
            header_color: s("6B7280"),
            header_italic: true,
            header_rule: false,
            page_numbers: s("1"),
            page_number_align: s("center"),
            body_font: s("Georgia"),
            heading_font: s("Helvetica Neue"),
            mono_font: s("Menlo"),
            font_size: 11.0,
            text_color: s("1F2933"),
            accent_color: s("2F6F8F"),
            line_spacing: 1.3,
            paragraph_spacing: 8.0,
            first_line_indent: 0.0,
            justify: false,
            hyphenate: true,
            title_size: 26.0,
            title_color: s("1F2933"),
            title_bold: true,
            title_case: s("none"),
            title_align: s("left"),
            title_rule: false,
            subtitle_size: 14.0,
            subtitle_color: s("6B7280"),
            subtitle_italic: true,
            byline_size: 10.0,
            byline_color: s("6B7280"),
            byline_case: s("none"),
            title_space_below: 24.0,
            headings: vec![h(18.0, 22.0, 8.0), h(14.0, 18.0, 6.0), h(11.5, 14.0, 4.0)],
            heading_numbers: s("none"),
            heading_icon: s("none"),
            chapter_break: false,
            bullets: vec![s("•"), s("◦"), s("▪")],
            bullet_color: String::new(),
            list_indent: 0.5,
            link_color: s("2F6F8F"),
            link_underline: false,
            quote_style: s("bar"),
            quote_color: s("4B5563"),
            quote_italic: true,
            code_fill: s("F3F4F6"),
            code_size: 0.86,
            code_radius: 3.0,
            table_style: s("ruled"),
            table_rule_color: s("1F2933"),
            table_header_fill: String::new(),
            table_header_color: String::new(),
            table_header_bold: true,
            table_stripe_fill: String::new(),
            table_size: 0.95,
            caption_size: 9.5,
            caption_color: s("4B5563"),
            caption_italic: true,
            caption_label: s("bold"),
            caption_align: s("center"),
            table_caption_top: true,
            footnote_size: 8.5,
        }
    }
}

impl Theme {
    /// Tidies the theme (colors upper case, without "#"; fonts on one line) and reports what's
    /// wrong with it.
    pub fn check(&mut self) -> Result<(), String> {
        let mut errs: Vec<String> = Vec::new();
        let color = |errs: &mut Vec<String>, name: &str, c: &mut String, optional: bool| {
            if tidy_color(c, optional).is_err() {
                errs.push(format!("{name}: {c:?} isn't a color, use RRGGBB"));
            }
        };
        let num = |errs: &mut Vec<String>, name: &str, v: f64, lo: f64, hi: f64| {
            if !(lo..=hi).contains(&v) {
                errs.push(format!("{name}: {v} is out of range ({lo}–{hi})"));
            }
        };
        let one_of = |errs: &mut Vec<String>, name: &str, v: &str, opts: &[&str]| {
            if !opts.contains(&v) {
                errs.push(format!("{name}: {v:?} isn't one of {}", opts.join(", ")));
            }
        };
        let e = &mut errs;
        one_of(e, "paper", &self.paper, &["letter", "a4"]);
        for (name, m) in [
            ("top margin", self.margin_top),
            ("bottom margin", self.margin_bottom),
            ("left margin", self.margin_left),
            ("right margin", self.margin_right),
        ] {
            num(e, name, m, 0.25, 3.0);
        }
        num(e, "columns", self.columns as f64, 1.0, 3.0);
        num(e, "column gap", self.column_gap, 0.0, 1.5);
        one_of(e, "header alignment", &self.header_align, ALIGNS);
        num(e, "header size", self.header_size, 6.0, 24.0);
        color(e, "header color", &mut self.header_color, false);
        one_of(e, "page numbers", &self.page_numbers, PAGE_NUMBER_STYLES);
        one_of(e, "page number alignment", &self.page_number_align, ALIGNS);

        for f in [
            &mut self.body_font,
            &mut self.heading_font,
            &mut self.mono_font,
        ] {
            tidy_font(f);
        }
        if self.body_font.is_empty() || self.heading_font.is_empty() || self.mono_font.is_empty() {
            e.push("every font needs a name".into());
        }
        num(e, "font size", self.font_size, 6.0, 72.0);
        color(e, "text color", &mut self.text_color, false);
        color(e, "accent color", &mut self.accent_color, false);
        num(e, "line spacing", self.line_spacing, 0.8, 3.0);
        num(e, "paragraph spacing", self.paragraph_spacing, 0.0, 48.0);
        num(e, "first-line indent", self.first_line_indent, 0.0, 6.0);

        num(e, "title size", self.title_size, 8.0, 96.0);
        color(e, "title color", &mut self.title_color, false);
        one_of(e, "title case", &self.title_case, CASES);
        one_of(e, "title alignment", &self.title_align, ALIGNS);
        num(e, "subtitle size", self.subtitle_size, 6.0, 72.0);
        color(e, "subtitle color", &mut self.subtitle_color, false);
        num(e, "byline size", self.byline_size, 6.0, 36.0);
        color(e, "byline color", &mut self.byline_color, false);
        one_of(e, "byline case", &self.byline_case, CASES);
        num(
            e,
            "space below the title",
            self.title_space_below,
            0.0,
            144.0,
        );

        if self.headings.is_empty() || self.headings.len() > 6 {
            e.push("headings: give 1 to 6 levels".into());
        }
        for (i, h) in self.headings.iter_mut().enumerate() {
            let l = format!("heading {} ", i + 1);
            num(e, &format!("{l}size"), h.size, 6.0, 96.0);
            one_of(e, &format!("{l}weight"), &h.weight, WEIGHTS);
            color(e, &format!("{l}color"), &mut h.color, false);
            one_of(e, &format!("{l}case"), &h.case, CASES);
            one_of(e, &format!("{l}alignment"), &h.align, ALIGNS);
            num(e, &format!("{l}space above"), h.space_above, 0.0, 96.0);
            num(e, &format!("{l}space below"), h.space_below, 0.0, 96.0);
            one_of(e, &format!("{l}rule"), &h.rule, HEADING_RULES);
        }
        one_of(e, "heading numbers", &self.heading_numbers, HEADING_NUMBERS);
        one_of(e, "heading icon", &self.heading_icon, HEADING_ICONS);

        if self.bullets.is_empty() || self.bullets.len() > 6 {
            e.push("bullets: give 1 to 6 levels".into());
        }
        for b in &self.bullets {
            one_of(e, "bullet", b, BULLETS);
        }
        color(e, "bullet color", &mut self.bullet_color, true);
        num(e, "list indent", self.list_indent, 0.0, 6.0);
        color(e, "link color", &mut self.link_color, true);
        one_of(e, "quote style", &self.quote_style, QUOTE_STYLES);
        color(e, "quote color", &mut self.quote_color, false);
        color(e, "code background", &mut self.code_fill, true);
        num(e, "code size", self.code_size, 0.5, 1.5);
        num(e, "code corners", self.code_radius, 0.0, 12.0);
        one_of(e, "table style", &self.table_style, TABLE_STYLES);
        color(e, "table rule color", &mut self.table_rule_color, false);
        color(e, "table header fill", &mut self.table_header_fill, true);
        color(e, "table header color", &mut self.table_header_color, true);
        color(e, "table stripe fill", &mut self.table_stripe_fill, true);
        num(e, "table text size", self.table_size, 0.5, 1.5);
        num(e, "caption size", self.caption_size, 6.0, 36.0);
        color(e, "caption color", &mut self.caption_color, false);
        one_of(e, "caption label", &self.caption_label, CAPTION_LABELS);
        one_of(e, "caption alignment", &self.caption_align, ALIGNS);
        num(e, "footnote size", self.footnote_size, 5.0, 24.0);

        if errs.is_empty() {
            Ok(())
        } else {
            Err(format!("theme: {}", errs.join("; ")))
        }
    }

    /// The theme as Word styles: as close as Word's one margin, heading color and weight, and
    /// bullet come.
    pub fn docx(&self) -> DocxStyle {
        let none = |v: &str| {
            if v == "none" {
                String::new()
            } else {
                v.to_string()
            }
        };
        let first = self.headings.first().cloned().unwrap_or_default();
        DocxStyle {
            paper: self.paper.clone(),
            // The same text width.
            margin: (self.margin_left + self.margin_right) / 2.0,
            columns: self.columns,
            body_font: self.body_font.clone(),
            heading_font: self.heading_font.clone(),
            mono_font: self.mono_font.clone(),
            font_size: self.font_size,
            line_spacing: self.line_spacing,
            space_after: self.paragraph_spacing,
            first_line_indent: self.first_line_indent * self.font_size / 72.0,
            justify: self.justify,
            text_color: self.text_color.clone(),
            heading_color: first.color,
            heading_sizes: self.headings.iter().map(|h| h.size).collect(),
            heading_bold: first.weight == "bold",
            numbered_headings: self.heading_numbers != "none",
            title_size: self.title_size,
            title_color: self.title_color.clone(),
            // Word's title is left or centered.
            title_align: if self.title_align == "right" {
                "left".into()
            } else {
                self.title_align.clone()
            },
            entry_tabs: false,
            title_rule: self.title_rule,
            caption_size: self.caption_size,
            caption_color: self.caption_color.clone(),
            caption_italic: self.caption_italic,
            accent_color: self.accent_color.clone(),
            table_header_fill: self.table_header_fill.clone(),
            page_numbers: self.page_numbers != "none",
            // Word's own • ◦ ▪ for the default bullets.
            bullet: if self.bullets == Theme::default().bullets {
                String::new()
            } else {
                self.bullets.first().cloned().unwrap_or_default()
            },
            heading_icon: none(&self.heading_icon),
            heading_numbers: none(&self.heading_numbers),
        }
    }
}

/// The template's look as a theme: its own, or one made from its Word styles (which a custom
/// template's changes are in), close to how it looks.
pub fn theme_of(t: &Template) -> Theme {
    if let Some(th) = &t.theme {
        return th.clone();
    }
    if let Some(studio) = &t.studio {
        return studio_theme(studio, &t.typst_style()).unwrap_or_default();
    }
    let (d, mut th) = (&t.docx, Theme::default());
    if d.paper == "a4" {
        th.paper = "a4".into();
    }
    let m = or_f(d.margin, 1.0).clamp(0.25, 3.0);
    (
        th.margin_top,
        th.margin_bottom,
        th.margin_left,
        th.margin_right,
    ) = (m, m, m, m);
    th.columns = d.columns.clamp(1, 3);
    th.body_font = or(&d.body_font, &th.body_font);
    th.heading_font = or(&d.heading_font, &th.heading_font);
    th.mono_font = or(&d.mono_font, &th.mono_font);
    th.font_size = or_f(d.font_size, th.font_size);
    th.text_color = or(&d.text_color, &th.text_color);
    th.accent_color = or(&d.accent_color, &th.accent_color);
    th.link_color = th.accent_color.clone();
    th.table_rule_color = th.text_color.clone();
    th.line_spacing = or_f(d.line_spacing, th.line_spacing).clamp(0.8, 3.0);
    th.paragraph_spacing = d.space_after.min(48.0);
    th.first_line_indent = (d.first_line_indent * 72.0 / th.font_size).min(6.0);
    th.justify = d.justify;
    th.title_size = or_f(d.title_size, th.title_size);
    th.title_color = or(&d.title_color, &th.title_color);
    th.title_bold = d.heading_bold;
    if ALIGNS.contains(&d.title_align.as_str()) {
        th.title_align = d.title_align.clone();
    }
    th.title_rule = d.title_rule;
    for (i, h) in th.headings.iter_mut().enumerate() {
        if let Some(&size) = d.heading_sizes.get(i).or(d.heading_sizes.last()) {
            h.size = size;
        }
        h.color = or(&d.heading_color, &h.color);
        if !d.heading_bold {
            h.weight = "regular".into();
        }
    }
    if d.numbered_headings {
        th.heading_numbers = or(&d.heading_numbers, "1.1");
    }
    th.heading_icon = or(&d.heading_icon, "none");
    if !d.bullet.is_empty() {
        th.bullets = vec![d.bullet.clone()];
    }
    th.caption_size = or_f(d.caption_size, th.caption_size);
    th.caption_color = or(&d.caption_color, &th.caption_color);
    th.caption_italic = d.caption_italic;
    th.table_header_fill = d.table_header_fill.clone();
    if !d.page_numbers {
        th.page_numbers = "none".into();
    }
    th
}

/// A template that draws itself as a theme: its Studio values (headings merged level by level)
/// over the default theme, with Customize's changes `s` made.
fn studio_theme(studio: &Map<String, Value>, s: &Style) -> Result<Theme, String> {
    let base = serde_json::to_value(Theme::default()).expect("a theme is JSON");
    let mut th: Theme = serde_json::from_value(merge(&base, &Value::Object(studio.clone())))
        .map_err(|e| e.to_string())?;
    th.body_font = or(&s.body_font, &th.body_font);
    th.heading_font = or(&s.heading_font, &th.heading_font);
    th.mono_font = or(&s.mono_font, &th.mono_font);
    th.font_size = or_f(s.font_size, th.font_size);
    th.text_color = or(&s.text_color, &th.text_color);
    th.title_color = or(&s.title_color, &th.title_color);
    th.caption_color = or(&s.caption_color, &th.caption_color);
    th.accent_color = or(&s.accent_color, &th.accent_color);
    th.table_header_fill = or(&s.table_header_fill, &th.table_header_fill);
    th.line_spacing = or_f(s.line_spacing, th.line_spacing);
    th.heading_icon = or(&s.heading_icon, &th.heading_icon);
    th.heading_numbers = or(&s.heading_numbers, &th.heading_numbers);
    if !s.heading_color.is_empty() {
        for h in &mut th.headings {
            h.color = s.heading_color.clone();
        }
    }
    if !s.bullet.is_empty() {
        th.bullets = vec![s.bullet.clone()];
    }
    if s.footer == "none" {
        th.page_numbers = "none".into();
    }
    Ok(th)
}

/// `over`'s values over `base`'s, objects and arrays merged entry by entry (an array entry base
/// lacks starts as base's last).
fn merge(base: &Value, over: &Value) -> Value {
    match over {
        Value::Object(o) => {
            let mut m = base.as_object().cloned().unwrap_or_default();
            for (k, v) in o {
                let merged = merge(m.get(k).unwrap_or(&Value::Null), v);
                m.insert(k.clone(), merged);
            }
            Value::Object(m)
        }
        Value::Array(o) => {
            let b = base.as_array();
            Value::Array(
                o.iter()
                    .enumerate()
                    .map(|(i, v)| {
                        merge(
                            b.and_then(|b| b.get(i).or(b.last()))
                                .unwrap_or(&Value::Null),
                            v,
                        )
                    })
                    .collect(),
            )
        }
        _ => over.clone(),
    }
}

/// The settings a template that draws itself reads (its `studio`), a heading level's as
/// `headings.<key>`; None for a theme Studio draws, which reads them all.
pub fn studio_reads(t: &Template) -> Option<Vec<String>> {
    let studio = t.studio.as_ref()?;
    let mut keys: Vec<String> = studio.keys().cloned().collect();
    if let Some(Value::Object(h)) = studio.get("headings").and_then(|h| h.get(0)) {
        keys.extend(h.keys().map(|k| format!("headings.{k}")));
    }
    Some(keys)
}

// --- The templates -----------------------------------------------------------------------------

#[cfg(test)]
thread_local! {
    /// Tests' templates folder.
    pub(crate) static TEST_DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Where user templates live: ~/Library/Application Support/Peanut Writer GPUI/templates.
pub fn user_dir() -> Option<PathBuf> {
    #[cfg(test)]
    return Some(TEST_DIR.with(|d| d.borrow().clone()).unwrap_or_else(|| {
        std::env::temp_dir().join(format!("pw-no-templates-{}", std::process::id()))
    }));
    #[cfg(not(test))]
    {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join("Library/Application Support/Peanut Writer GPUI/templates"))
    }
}

/// The old Peanut Writer app's templates folder: read (never written) for templates made there.
fn original_dir() -> Option<PathBuf> {
    #[cfg(test)]
    return None;
    #[cfg(not(test))]
    {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join("Library/Application Support/Peanut Writer/templates"))
    }
}

/// The old app's template `id`, when this app's templates folder has none of that id.
fn original(id: &str) -> Result<Template, String> {
    let dir = original_dir()
        .filter(|_| !reserved(id) && is_local(id))
        .map(|d| d.join(id))
        .filter(|d| d.is_dir())
        .ok_or_else(|| format!("there's no template \"{id}\""))?;
    load_user(&dir)
}

/// The built-in templates, then the user's (with the old app's not made again here), by name.
pub fn list() -> Vec<Template> {
    let mut out: Vec<Template> = BUILTIN
        .iter()
        .filter_map(|b| load_builtin(b.0).ok())
        .collect();
    let mut user: Vec<Template> = Vec::new();
    for dir in [user_dir(), original_dir()].into_iter().flatten() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for t in entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter(|e| !reserved(&e.file_name().to_string_lossy()))
            .filter_map(|e| load_user(&e.path()).ok())
        {
            if !user.iter().any(|u| u.id == t.id) {
                user.push(t);
            }
        }
    }
    user.sort_by_key(|t| t.name.to_lowercase());
    out.extend(user);
    out
}

/// A key that changes when any user template is added, removed or edited: poll it to redraw
/// a document whose template changed on disk.
pub fn stamp() -> u64 {
    let mut h = DefaultHasher::new();
    for entries in [user_dir(), original_dir()]
        .into_iter()
        .flatten()
        .filter_map(|d| std::fs::read_dir(d).ok())
    {
        for e in entries.flatten() {
            e.file_name().hash(&mut h);
            for f in ["template.typ", "template.json"] {
                modified_ms(&e.path().join(f)).hash(&mut h);
            }
        }
    }
    h.finish()
}

/// A template by id, falling back to [`DEFAULT`].
pub fn get(id: &str) -> Template {
    let found = if BUILTIN.iter().any(|b| b.0 == id) {
        load_builtin(id).ok()
    } else {
        user(id).or_else(|_| original(id)).ok()
    };
    found.unwrap_or_else(|| load_builtin(DEFAULT).expect("embedded"))
}

/// Why a document naming the template `id` gets [`DEFAULT`] instead: its folder can't be read,
/// or there's none. None when `id` is "", [`CUSTOM_ID`] or a template there is.
pub fn problem(id: &str) -> Option<String> {
    let used = get(id);
    if id.is_empty() || id == CUSTOM_ID || used.id == id {
        return None;
    }
    if let Some(dir) = user_dir()
        && !reserved(id)
        && is_local(id)
        && dir.join(id).is_dir()
        && let Err(e) = load_user(&dir.join(id))
    {
        return Some(format!(
            "the template \"{id}\" can't be read ({e}), so {} is used",
            used.name
        ));
    }
    Some(format!(
        "there's no template \"{id}\", so {} is used",
        used.name
    ))
}

/// Whether `id` names a folder right inside the templates folder.
fn is_local(id: &str) -> bool {
    !id.is_empty() && !id.contains(['/', '\\']) && id != "." && id != ".."
}

fn load_builtin(id: &str) -> Result<Template, String> {
    let b = BUILTIN
        .iter()
        .find(|b| b.0 == id)
        .ok_or_else(|| format!("there's no template \"{id}\""))?;
    let mut t = decode(b.2)?;
    t.id = id.into();
    t.builtin = true;
    Ok(t)
}

fn modified_ms(p: &Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn load_user(dir: &Path) -> Result<Template, String> {
    std::fs::metadata(dir.join("template.typ")).map_err(|e| format!("template.typ: {e}"))?;
    let b = std::fs::read_to_string(dir.join("template.json"))
        .map_err(|e| format!("template.json: {e}"))?;
    let mut t = decode(&b)?;
    t.id = file_name(dir);
    t.dir = Some(dir.to_path_buf());
    t.builtin = false;
    if t.name.is_empty() {
        t.name = t.id.clone();
    }
    t.modified = ["template.typ", "template.json"]
        .iter()
        .map(|f| modified_ms(&dir.join(f)))
        .max()
        .unwrap_or(0);
    Ok(t)
}

/// Reads template.json; Word styles left out take Wordy's look. Its style (a saved custom
/// template's changes) and theme are checked: Typst can't read a color that isn't RRGGBB.
fn decode(json: &str) -> Result<Template, String> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Meta {
        name: String,
        description: String,
        tags: Vec<String>,
        docx: DocxStyle,
        style: Style,
        theme: Option<Theme>,
        studio: Option<Map<String, Value>>,
        borders: Vec<Border>,
    }
    let err = |e: String| format!("template.json: {e}");
    let m: Meta = serde_json::from_str(json.trim_start_matches('\u{feff}'))
        .map_err(|e| err(e.to_string()))?;
    let mut t = Template {
        name: m.name,
        description: m.description,
        tags: m.tags,
        docx: m.docx,
        style: m.style,
        theme: m.theme,
        studio: m.studio,
        borders: m.borders,
        ..Template::default()
    };
    t.style.check().map_err(err)?;
    if let (Some(studio), None) = (&t.studio, &t.theme) {
        studio_theme(studio, &Style::default())
            .and_then(|mut th| th.check())
            .map_err(err)?;
    }
    if let Some(th) = &mut t.theme {
        th.check().map_err(err)?;
        t.docx = th.docx();
    }
    Ok(t)
}

/// `s` as a folder name: lowercase letters, digits and dashes, at most 64 of them.
fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut replacing = false;
    for c in s.to_lowercase().chars() {
        let safe = c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if safe || !replacing {
            out.push(if safe { c } else { '-' });
        }
        replacing = !safe;
    }
    let out = out.trim_matches('-');
    out[..out.len().min(64)].trim_end_matches('-').to_string()
}

/// One of the user's templates (not a built-in one) by id: a folder named exactly `id`.
pub fn user(id: &str) -> Result<Template, String> {
    let missing = || format!("there's no template \"{id}\" in your templates folder");
    let dir = user_dir().ok_or_else(missing)?;
    if reserved(id) || !is_local(id) {
        return Err(missing());
    }
    // Exactly id, whatever case the disk ignores.
    let found = std::fs::read_dir(&dir)
        .map_err(|_| missing())?
        .flatten()
        .any(|e| e.file_name().to_string_lossy() == id && e.file_type().is_ok_and(|t| t.is_dir()));
    if !found {
        return Err(missing());
    }
    load_user(&dir.join(id)).map_err(|_| missing())
}

/// Sets a user template's name and description.
pub fn rename(id: &str, name: &str, description: &str) -> Result<(), String> {
    let mut t = user(id)?;
    t.name = name.trim().to_string();
    if t.name.is_empty() {
        return Err("a template needs a name".into());
    }
    t.description = description.trim().to_string();
    write_meta(t.dir.as_deref().expect("a user template"), &t)
}

/// Gives the user's template `id`, one made in Template Studio, the theme `th`.
pub fn set_theme(id: &str, th: &Theme) -> Result<(), String> {
    let mut t = user(id)?;
    if t.theme.is_none() {
        return Err(format!("{} wasn't made in Template Studio", t.name));
    }
    let mut th = th.clone();
    th.check()?;
    t.docx = th.docx();
    t.theme = Some(th);
    let dir = t.dir.clone().expect("a user template");
    // Drawn as this app draws themes, unless it draws itself.
    if t.studio.is_none() {
        write_atomic(&dir.join("template.typ"), STUDIO_TYP.as_bytes())?;
    }
    write_meta(&dir, &t)
}

/// Removes a user template's folder.
pub fn delete(id: &str) -> Result<(), String> {
    let t = user(id)?;
    std::fs::remove_dir_all(t.dir.expect("a user template")).map_err(|e| e.to_string())
}

/// A user template as a zip holding its folder, for [`import`] on another computer.
pub fn export(id: &str) -> Result<Vec<u8>, String> {
    let t = user(id)?;
    let dir = t.dir.expect("a user template");
    let mut zip = crate::docx::Zip::default();
    for name in ["template.typ", "template.json"] {
        let b = std::fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
        zip.add(&format!("{}/{name}", t.id), &b);
    }
    Ok(zip.finish())
}

/// `p` with `.` and `..` resolved and no leading `/`.
fn clean(p: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in p.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// Adds the template in the zip at `p` (as [`export`] writes it, or with the files at the top
/// of the zip) to the user's templates folder as a new template, and returns its folder.
pub fn import(p: &Path) -> Result<PathBuf, String> {
    let shown = file_name(p);
    let data = std::fs::read(p).map_err(|e| format!("{shown}: {e}"))?;
    let not_zip = || format!("{shown} isn't a template zip");
    let mut entries = unzip::entries(&data).ok_or_else(not_zip)?;
    // As some zippers write names: with `\` (Windows), or `./` or `/` first.
    for e in &mut entries {
        e.name = clean(&e.name.replace('\\', "/"));
    }
    let split = |n: &str| match n.rfind('/') {
        Some(i) => (n[..=i].to_string(), n[i + 1..].to_string()),
        None => (String::new(), n.to_string()),
    };
    // The first entry of each usable name.
    let usable = |i: usize| {
        let n = &entries[i].name;
        let (dir, name) = split(n);
        dir.matches('/').count() <= 1
            && !dir.starts_with("__MACOSX/")
            && (name == "template.typ" || name == "template.json")
            && entries[..i].iter().all(|e| &e.name != n)
    };
    // The first folder holding both: the zip may hold another template, or a stray file.
    let (typ, meta) = (0..entries.len())
        .filter(|&i| usable(i) && split(&entries[i].name).1 == "template.typ")
        .find_map(|i| {
            let want = format!("{}template.json", split(&entries[i].name).0);
            let j = (0..entries.len()).find(|&j| entries[j].name == want && usable(j))?;
            Some((i, j))
        })
        .ok_or_else(|| {
            format!("{shown} doesn't hold a template: it needs template.typ and template.json, side by side")
        })?;
    let src = unzip::read(&data, &entries[typ], MAX_IMPORT)?;
    let json = unzip::read(&data, &entries[meta], MAX_IMPORT)?;
    let mut t = decode(&String::from_utf8_lossy(&json))?;
    let mut base = slug(split(&entries[typ].name).0.trim_end_matches('/'));
    if base.is_empty() {
        base = slug(&p.file_stem().unwrap_or_default().to_string_lossy());
    }
    t.name = t.name.trim().to_string();
    if t.name.is_empty() {
        t.name = if base.is_empty() {
            "Imported template".into()
        } else {
            base.clone()
        };
    }
    create(&base, &src, &t)
}

/// Writes a new user template into a new folder named `base` (or base-2, base-3… if that's
/// taken) and returns the folder.
fn create(base: &str, src: &[u8], t: &Template) -> Result<PathBuf, String> {
    let root = user_dir().ok_or("there's no templates folder")?;
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let base = if base.is_empty() { "template" } else { base };
    let mut id = base.to_string();
    for i in 2.. {
        // list skips user folders with reserved names.
        if !reserved(&id) {
            let dir = root.join(&id);
            match std::fs::create_dir(&dir) {
                Ok(()) => {
                    let written = std::fs::write(dir.join("template.typ"), src)
                        .map_err(|e| e.to_string())
                        .and_then(|_| write_meta(&dir, t));
                    if let Err(e) = written {
                        std::fs::remove_dir_all(&dir).ok();
                        return Err(e);
                    }
                    return Ok(dir);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        id = format!("{base}-{i}");
    }
    unreachable!()
}

/// Writes the template's template.json into `dir`.
fn write_meta(dir: &Path, t: &Template) -> Result<(), String> {
    #[derive(Serialize)]
    struct Meta<'a> {
        name: &'a str,
        description: &'a str,
        #[serde(skip_serializing_if = "<[_]>::is_empty")]
        tags: &'a [String],
        docx: &'a DocxStyle,
        #[serde(skip_serializing_if = "is_default_style")]
        style: &'a Style,
        #[serde(skip_serializing_if = "Option::is_none")]
        theme: Option<&'a Theme>,
        #[serde(skip_serializing_if = "Option::is_none")]
        studio: Option<&'a Map<String, Value>>,
        #[serde(skip_serializing_if = "<[_]>::is_empty")]
        borders: &'a [Border],
    }
    fn is_default_style(s: &&Style) -> bool {
        **s == Style::default()
    }
    let mut b = serde_json::to_vec_pretty(&Meta {
        name: &t.name,
        description: &t.description,
        tags: &t.tags,
        docx: &t.docx,
        style: &t.style,
        theme: t.theme.as_ref(),
        studio: t.studio.as_ref(),
        borders: &t.borders,
    })
    .map_err(|e| e.to_string())?;
    b.push(b'\n');
    write_atomic(&dir.join("template.json"), &b)
}

// --- Gallery previews ------------------------------------------------------------------------

/// The sample document a template's preview shows: its own, else its base template's, else
/// Classic's.
pub fn sample_for(t: &Template) -> &'static str {
    [t.id.as_str(), t.base.as_str()]
        .iter()
        .find_map(|id| SAMPLES.iter().find(|s| s.0 == *id))
        .or_else(|| SAMPLES.iter().find(|s| s.0 == DEFAULT))
        .map(|s| s.1)
        .unwrap_or_default()
}

/// The first page of a sample document in template `id` (the document's own `custom` for
/// [`CUSTOM_ID`]) as PNG, `pixels_per_pt` pixels a point. Each is kept in the user's cache
/// folder, so Typst draws it again only when the template, its sample or the app has changed.
pub fn sample_png(
    engine: &mut Engine,
    id: &str,
    custom: Option<&Custom>,
    pixels_per_pt: f32,
) -> Result<Vec<u8>, String> {
    let t = resolve(id, custom);
    let src = t.source()?;
    let sample = sample_for(&t);
    let path = preview_path(&t, &src, sample, pixels_per_pt);
    if let Some(b) = path.as_deref().and_then(|p| std::fs::read(p).ok()) {
        return Ok(b);
    }
    let req = Request {
        markdown: sample.into(),
        template: Some(t.id.clone()),
        custom: custom.cloned(),
        ..Request::default()
    };
    let c = engine.run(&req, false)?;
    let page = c.doc.pages().first().ok_or("no pages")?;
    let png = Engine::png(page, pixels_per_pt as f64).ok_or("the page can't be drawn")?;
    // Only the latest preview of each template is kept. A failed write only means drawing it
    // again next time.
    if let Some(p) = path
        && let Some(dir) = p.parent()
    {
        let prefix = file_name(&p)
            .split('-')
            .next()
            .unwrap_or_default()
            .to_string()
            + "-";
        if let Ok(old) = std::fs::read_dir(dir) {
            for e in old.flatten() {
                if file_name(&e.path()).starts_with(&prefix) {
                    std::fs::remove_file(e.path()).ok();
                }
            }
        }
        if std::fs::create_dir_all(dir).is_ok() {
            std::fs::write(&p, &png).ok();
        }
    }
    Ok(png)
}

/// Where a template's preview is cached: named by a hash of its id, then a hash of all that drew
/// it and the app's binary (which holds Typst and the renderer).
fn preview_path(t: &Template, src: &str, sample: &str, pixels_per_pt: f32) -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let home = std::env::var_os("HOME")?;
    let exe = std::env::current_exe().ok()?;
    let meta = std::fs::metadata(&exe).ok()?;
    let mut h = DefaultHasher::new();
    src.hash(&mut h);
    serde_json::to_string(&t.typst_style()).ok()?.hash(&mut h);
    serde_json::to_string(&t.theme).ok()?.hash(&mut h);
    sample.hash(&mut h);
    pixels_per_pt.to_bits().hash(&mut h);
    (exe, meta.len(), meta.modified().ok()).hash(&mut h);
    let mut idh = DefaultHasher::new();
    t.id.hash(&mut idh);
    Some(
        PathBuf::from(home)
            .join("Library/Caches/Peanut Writer GPUI/previews")
            .join(format!("{:016x}-{:016x}.png", idh.finish(), h.finish())),
    )
}

/// The font families Typst can use (the system's and its own), by name.
pub fn fonts(engine: &Engine) -> Vec<String> {
    let mut names: Vec<String> = engine
        .world
        .book()
        .families()
        .map(|(n, _)| n.to_string())
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

// --- Template Studio's inspector -------------------------------------------------------------

/// An element of the page Template Studio's inspector can pick, in points from the page's top
/// left: its kind ("heading", "title", "list", "table", "caption", …), a heading's level, and
/// its source line (0 when it has none).
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub kind: String,
    pub level: u32,
    pub line: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// The inspectable elements on a page compiled with a theme (the preview of a document with a
/// Template Studio theme marks them).
pub fn regions(page: &Page) -> Vec<Region> {
    fn walk(frame: &Frame, ts: Transform, out: &mut Vec<Region>) {
        for (pos, item) in frame.items() {
            match item {
                FrameItem::Link(Destination::Url(url), size) => {
                    let Some(rest) = url.strip_prefix("peanut-region:") else {
                        continue;
                    };
                    let mut parts = rest.splitn(3, ':');
                    let (Some(kind), Some(level), Some(line)) =
                        (parts.next(), parts.next(), parts.next())
                    else {
                        continue;
                    };
                    let at = pos.transform(ts);
                    out.push(Region {
                        kind: kind.into(),
                        level: level.parse().unwrap_or(0),
                        line: line.parse().unwrap_or(0),
                        x: at.x.to_pt() as f32,
                        y: at.y.to_pt() as f32,
                        w: size.x.to_pt() as f32,
                        h: size.y.to_pt() as f32,
                    });
                }
                FrameItem::Group(g) => {
                    let ts = ts
                        .pre_concat(Transform::translate(pos.x, pos.y))
                        .pre_concat(g.transform);
                    walk(&g.frame, ts, out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&page.page.frame, Transform::identity(), &mut out);
    out
}

/// The smallest region at (x, y), in points.
pub fn region_at(regions: &[Region], x: f32, y: f32) -> Option<&Region> {
    regions
        .iter()
        .filter(|r| {
            r.w > 0. && r.h > 0. && x >= r.x && y >= r.y && x <= r.x + r.w && y <= r.y + r.h
        })
        .min_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)))
}

#[cfg(test)]
mod tests;
