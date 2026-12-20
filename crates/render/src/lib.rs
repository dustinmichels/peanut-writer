#![recursion_limit = "256"]
//! Markdown → document model → Typst pages.
//!
//! [`Engine`] keeps one Typst world alive, so a recompile after an edit
//! reuses everything the edit didn't touch (Typst's comemo caches).

pub mod doc;
mod world;

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use typst::diag::{Severity, SourceDiagnostic};
use typst::layout::{Frame, FrameItem, Transform};
use typst::model::Destination;
use typst_layout::PagedDocument;

pub use doc::word_count;
pub use typst_layout;

use world::PeanutWorld;

/// Built-in templates in the gallery's order: id, template.typ, template.json.
macro_rules! builtin {
    ($($id:literal),* $(,)?) => {
        &[$(($id,
            include_str!(concat!("../templates/", $id, "/template.typ")),
            include_str!(concat!("../templates/", $id, "/template.json")),
        )),*]
    };
}

static TEMPLATES: &[(&str, &str, &str)] = builtin!(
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
);

#[derive(Clone, Default)]
pub struct Request {
    pub markdown: String,
    /// The folder of the .md: pictures are read from it.
    pub base_dir: Option<PathBuf>,
    /// Overrides front matter's `template:` (else "classic").
    pub template: Option<String>,
    /// The document's BibLaTeX file, `Name.bib` beside `Name.md`; it may not exist.
    pub bibliography: Option<PathBuf>,
}

pub struct Output {
    pub pages: Vec<Page>,
    pub outline: Vec<OutlineEntry>,
    /// The template used.
    pub template: String,
    pub warnings: Vec<String>,
}

#[derive(Clone)]
pub struct Page {
    /// Equal keys mean identical pixels (source line marks aside).
    pub key: u64,
    pub width_pt: f32,
    pub height_pt: f32,
    /// (1-based source line, y in pt from the page top), sorted by y.
    pub marks: Vec<(u32, f32)>,
    pub page: typst_layout::Page,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutlineEntry {
    pub level: u8,
    pub title: String,
    /// 1-based source line.
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct TemplateInfo {
    pub id: String,
    pub name: String,
    pub description: String,
}

/// The built-in templates, in the gallery's order.
pub fn templates() -> Vec<TemplateInfo> {
    TEMPLATES
        .iter()
        .map(|(id, _, json)| {
            let v: Value =
                serde_json::from_str(json.trim_start_matches('\u{feff}')).unwrap_or_default();
            let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            TemplateInfo {
                id: id.to_string(),
                name: s("name"),
                description: s("description"),
            }
        })
        .collect()
}

/// Draws a page as BGRA8 (premultiplied, row-major) on white.
pub fn rasterize(page: &Page, pixels_per_pt: f32) -> (u32, u32, Vec<u8>) {
    let opts = typst_render::RenderOptions {
        pixel_per_pt: (pixels_per_pt as f64).into(),
        render_bleed: false,
    };
    let pixmap = typst_render::render(&page.page, &opts);
    let (w, h) = (pixmap.width(), pixmap.height());
    let mut data = pixmap.take();
    for px in data.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    (w, h, data)
}

pub struct Engine {
    world: PeanutWorld,
    /// LaTeX mitex can't read, and why: shown as its source from then on.
    bad_math: HashMap<String, String>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

/// A compiled document and what was learned on the way.
struct Compiled {
    doc: PagedDocument,
    outline: Vec<OutlineEntry>,
    template: String,
    warnings: Vec<String>,
}

impl Engine {
    pub fn new() -> Engine {
        Engine {
            world: PeanutWorld::new(),
            bad_math: HashMap::new(),
        }
    }

    pub fn compile(&mut self, req: &Request) -> Result<Output, String> {
        let c = self.run(req, true)?;
        let pages = c.doc.pages().iter().map(page).collect();
        Ok(Output {
            pages,
            outline: c.outline,
            template: c.template,
            warnings: c.warnings,
        })
    }

    pub fn export_pdf(&mut self, req: &Request, path: &Path) -> Result<(), String> {
        let c = self.run(req, false)?;
        let pdf = typst_pdf::pdf(&c.doc, &typst_pdf::PdfOptions::default())
            .map_err(|e| self.diagnostics(&e))?;
        std::fs::write(path, pdf).map_err(|e| format!("writing {}: {e}", path.display()))
    }

    fn run(&mut self, req: &Request, preview: bool) -> Result<Compiled, String> {
        let mut d = doc::parse(&req.markdown, req.base_dir.as_deref());
        let outline = doc::outline(&d.blocks)
            .into_iter()
            .map(|(level, title, line)| OutlineEntry { level, title, line })
            .collect();
        // Read at every compile, so edits made elsewhere (Zotero, a text editor) show at the next keystroke.
        let bib = req
            .bibliography
            .as_deref()
            .and_then(|p| std::fs::read(p).ok());
        if doc::use_bibliography(&mut d, bib.as_deref()) {
            self.world.set_file("refs.bib", bib.unwrap());
        }
        let wanted = req
            .template
            .clone()
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| d.meta.template.clone());
        let (id, typ, meta) = match TEMPLATES.iter().find(|t| t.0 == wanted) {
            Some(t) => *t,
            None => {
                let t = TEMPLATES[0];
                if !wanted.is_empty() {
                    let name = templates()[0].name.clone();
                    d.warnings.push(format!(
                        "there's no template \"{wanted}\", so {name} is used"
                    ));
                }
                t
            }
        };
        let meta: Value =
            serde_json::from_str(meta.trim_start_matches('\u{feff}')).unwrap_or_default();
        let studio = meta.get("studio").filter(|s| s.is_object());
        // A template that draws itself but not columns gets the theme's
        // columns from style.typ's custom-look, around the body.
        let style = json!({ "inspector": false, "columns": studio.is_some_and(|s| s.get("columns").is_none()) });
        let theme = studio.map_or(Value::Null, |s| merge(&default_theme(), s));
        self.world.set_source("template.typ", typ);
        self.world
            .set_file("style.json", style.to_string().into_bytes());
        self.world
            .set_file("theme.json", theme.to_string().into_bytes());
        self.world.set_preview(preview);

        let mut bad_images: HashSet<String> = HashSet::new();
        let (mut tried_math, mut tried_images) = (false, false);
        let result = loop {
            let (json, images) = doc_json(&d, &self.bad_math, &bad_images);
            self.world.set_file("doc.json", json);
            self.world.set_images(images.clone());
            let warned = typst::compile::<PagedDocument>(&self.world);
            match warned.output {
                Ok(doc) => break Ok((doc, warned.warnings)),
                Err(errors) => {
                    if !tried_math {
                        tried_math = true;
                        if self.find_bad_math(&d) {
                            continue;
                        }
                    }
                    if !tried_images {
                        tried_images = true;
                        let found = self.failing(
                            "",
                            &images
                                .iter()
                                .map(|(v, _)| format!("#image(\"{v}\")"))
                                .collect::<Vec<_>>(),
                        );
                        if !found.is_empty() {
                            for (i, why) in found {
                                bad_images.insert(images[i].1.clone());
                                d.warnings.push(format!(
                                    "image can't be read ({why}): {}",
                                    Path::new(&images[i].1)
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                ));
                            }
                            continue;
                        }
                    }
                    break Err(self.diagnostics(&errors));
                }
            }
        };
        typst::comemo::evict(10);
        let (doc, typst_warnings) = result?;
        let mut warnings = d.warnings;
        for tex in doc::readable_math(&d.blocks) {
            if let Some(why) = self.bad_math.get(&tex) {
                warnings.push(format!("math can't be read ({why}): {tex}"));
            }
        }
        warnings.extend(
            typst_warnings
                .iter()
                .filter(|w| !w.message.contains("unknown font family"))
                .map(|w| self.diagnostic(w)),
        );
        Ok(Compiled {
            doc,
            outline,
            template: id.to_string(),
            warnings,
        })
    }

    /// Finds the math mitex can't read among the document's not known to be
    /// unreadable; true if any was found.
    fn find_bad_math(&mut self, d: &doc::Document) -> bool {
        let mut texs = doc::readable_math(&d.blocks);
        texs.retain(|t| !self.bad_math.contains_key(t));
        let lines: Vec<String> = texs
            .iter()
            .map(|t| format!("#let _ = mimath({})", typst_string(t)))
            .collect();
        let found = self.failing("#import \"mitex/lib.typ\": mimath\n", &lines);
        if self.bad_math.len() > 1000 {
            self.bad_math.clear();
        }
        for (i, why) in &found {
            self.bad_math.insert(texs[*i].clone(), why.clone());
        }
        !found.is_empty()
    }

    /// Runs each Typst line after `head` and finds those that fail, by index,
    /// with Typst's reason. Typst stops at the first failing line, so the
    /// check runs again on those after it.
    fn failing(&mut self, head: &str, lines: &[String]) -> Vec<(usize, String)> {
        let first = head.matches('\n').count();
        let mut bad = Vec::new();
        let mut from = 0;
        while from < lines.len() {
            // Lines already checked are left blank, so each keeps its place.
            let src = format!("{head}{}{}\n", "\n".repeat(from), lines[from..].join("\n"));
            let Err(errors) = self.world.check(&src) else {
                break;
            };
            let at = errors.iter().find_map(|e| {
                std::iter::once(e.span.id().map(|_| e.span))
                    .flatten()
                    .chain(e.trace.iter().map(|t| t.span.into()))
                    .find_map(|s| self.world.check_line(s))
            });
            let Some(i) = at
                .and_then(|l| l.checked_sub(first))
                .filter(|&i| i >= from && i < lines.len())
            else {
                break;
            };
            bad.push((i, errors[0].message.to_string()));
            from = i + 1;
        }
        bad
    }

    fn diagnostics(&self, ds: &[SourceDiagnostic]) -> String {
        ds.iter()
            .map(|d| self.diagnostic(d))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// As `typst compile --diagnostic-format short` writes it.
    fn diagnostic(&self, d: &SourceDiagnostic) -> String {
        let kind = match d.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        match self.world.locate(d.span) {
            Some(loc) => format!("{loc}: {kind}: {}", d.message),
            None => format!("{kind}: {}", d.message),
        }
    }
}

/// A page with its preview marks (invisible links to `peanut:<line>`) found
/// and a key that leaves them out: they move with lines added above the page,
/// though it looks the same.
fn page(p: &typst_layout::Page) -> Page {
    let mut marks = Vec::new();
    let mut h = DefaultHasher::new();
    p.fill.hash(&mut h);
    walk_frame(&p.frame, Transform::identity(), &mut h, &mut marks);
    marks.sort_by(|a, b| a.1.total_cmp(&b.1));
    let size = p.frame.size();
    Page {
        key: h.finish(),
        width_pt: size.x.to_pt() as f32,
        height_pt: size.y.to_pt() as f32,
        marks,
        page: p.clone(),
    }
}

fn walk_frame(frame: &Frame, ts: Transform, h: &mut DefaultHasher, marks: &mut Vec<(u32, f32)>) {
    frame.size().hash(h);
    for (pos, item) in frame.items() {
        match item {
            FrameItem::Link(Destination::Url(url), _) if url.starts_with("peanut") => {
                if let Some(line) = url.strip_prefix("peanut:").and_then(|l| l.parse().ok()) {
                    marks.push((line, pos.transform(ts).y.to_pt() as f32));
                }
            }
            FrameItem::Group(g) => {
                pos.hash(h);
                g.transform.hash(h);
                g.clip.hash(h);
                let ts = ts
                    .pre_concat(Transform::translate(pos.x, pos.y))
                    .pre_concat(g.transform);
                walk_frame(&g.frame, ts, h, marks);
            }
            _ => {
                pos.hash(h);
                item.hash(h);
            }
        }
    }
}

/// Quotes s as a Typst string literal, on one line.
fn typst_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// --- doc.json -------------------------------------------------------------------

/// The document as doc.json: only what it shows, unreadable math marked, and
/// its images named `/img/<n>.<ext>` (those in `bad_images` shown missing).
/// Also returns each image's name with its real path.
fn doc_json(
    d: &doc::Document,
    bad_math: &HashMap<String, String>,
    bad_images: &HashSet<String>,
) -> (Vec<u8>, Vec<(String, String)>) {
    let mut shown = doc::Document {
        meta: d.meta.shown(),
        blocks: cap_depth(d.blocks.clone(), 0),
        warnings: d.warnings.clone(),
    };
    let mut placed: Vec<(String, String)> = Vec::new();
    let mut place = |src: &mut String, missing: Option<&mut String>| {
        if src.is_empty() {
            return;
        }
        if bad_images.contains(src.as_str()) {
            if let Some(m) = missing {
                *m = Path::new(src.as_str())
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
            }
            src.clear();
            return;
        }
        let name = match placed.iter().find(|(_, real)| real == src) {
            Some((name, _)) => name.clone(),
            None => {
                let ext = Path::new(src.as_str())
                    .extension()
                    .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()));
                let name = format!("/img/{}{}", placed.len(), ext.unwrap_or_default());
                placed.push((name.clone(), src.clone()));
                name
            }
        };
        *src = name;
    };
    let mut labels = HashSet::new();
    let mut place_block = |b: &mut doc::Block| {
        place(&mut b.src, Some(&mut b.missing));
        for p in &mut b.pictures {
            place(&mut p.src, Some(&mut p.missing));
        }
    };
    doc::walk(
        &mut shown.blocks,
        &mut |b| {
            place_block(b);
            if b.ty == doc::EQUATION
                && b.error.is_empty()
                && let Some(why) = bad_math.get(&b.text)
            {
                b.error = why.clone();
            }
            // A label used twice would stop Typst: only the first keeps it.
            if !b.label.is_empty() && b.number > 0 && !labels.insert(b.label.clone()) {
                b.label.clear();
            }
        },
        &mut |_| {},
    );
    doc::walk(&mut shown.blocks, &mut |_| {}, &mut |x| {
        place(&mut x.src, None);
        if x.ty == doc::MATH
            && x.error.is_empty()
            && let Some(why) = bad_math.get(&x.text)
        {
            x.error = why.clone();
        }
    });
    // A note flattened to text loses its figures' labels: a reference to one
    // is shown unresolved, as Typst would stop at it.
    doc::walk(&mut shown.blocks, &mut |_| {}, &mut |x| {
        if x.ty == doc::REF && !labels.contains(&x.label) {
            x.kind = "";
        }
    });
    (serde_json::to_vec(&shown).unwrap(), placed)
}

/// How deeply quotes, lists, notes and styled text nest in doc.json: Typst
/// gives up on deeper documents. What's deeper is flattened into the level
/// at the cap, keeping its text.
const MAX_DEPTH: usize = 12;

fn cap_depth(bs: Vec<doc::Block>, depth: usize) -> Vec<doc::Block> {
    let mut out = Vec::with_capacity(bs.len());
    for mut b in bs {
        match b.ty {
            doc::QUOTE if depth >= MAX_DEPTH => {
                out.extend(cap_depth(b.children, depth));
                continue;
            }
            doc::QUOTE => b.children = cap_depth(std::mem::take(&mut b.children), depth + 1),
            doc::LIST if depth >= MAX_DEPTH => {
                for item in b.items {
                    out.extend(cap_depth(item, depth));
                }
                continue;
            }
            doc::LIST => {
                let items = std::mem::take(&mut b.items);
                for item in items {
                    // A tight item's blocks run together: one with a list or
                    // quote flattened into it needs paragraph breaks.
                    if depth + 1 >= MAX_DEPTH
                        && item.iter().any(|x| x.ty == doc::QUOTE || x.ty == doc::LIST)
                    {
                        b.tight = false;
                    }
                    b.items.push(cap_depth(item, depth + 1));
                }
            }
            _ => {}
        }
        b.inlines = cap_inlines(std::mem::take(&mut b.inlines), depth);
        b.caption = cap_inlines(std::mem::take(&mut b.caption), depth);
        for cell in b.header.iter_mut().chain(b.rows.iter_mut().flatten()) {
            *cell = cap_inlines(std::mem::take(cell), depth);
        }
        for p in &mut b.pictures {
            p.alt = cap_inlines(std::mem::take(&mut p.alt), depth);
        }
        out.push(b);
    }
    out
}

fn cap_inlines(xs: Vec<doc::Inline>, depth: usize) -> Vec<doc::Inline> {
    let mut out = Vec::with_capacity(xs.len());
    for mut x in xs {
        if x.ty == doc::FOOTNOTE && depth > MAX_DEPTH {
            out.push(text(" ("));
            out.extend(cap_inlines(run_of(&x.blocks), depth));
            out.push(text(")"));
            continue;
        } else if x.ty == doc::FOOTNOTE {
            x.blocks = cap_depth(std::mem::take(&mut x.blocks), depth + 1);
        } else if !x.children.is_empty() && depth >= MAX_DEPTH {
            out.extend(cap_inlines(x.children, depth));
            continue;
        } else if !x.children.is_empty() {
            x.children = cap_inlines(std::mem::take(&mut x.children), depth + 1);
        }
        out.push(x);
    }
    out
}

fn text(s: &str) -> doc::Inline {
    doc::Inline {
        ty: doc::TEXT,
        text: s.into(),
        ..Default::default()
    }
}

/// The text of blocks as one run, a space apart.
fn run_of(bs: &[doc::Block]) -> Vec<doc::Inline> {
    let mut out = Vec::new();
    let add = |xs: &[doc::Inline], out: &mut Vec<doc::Inline>| {
        if xs.is_empty() {
            return;
        }
        if !out.is_empty() {
            out.push(text(" "));
        }
        out.extend_from_slice(xs);
    };
    for b in bs {
        match b.ty {
            doc::QUOTE => add(&run_of(&b.children), &mut out),
            doc::LIST => b.items.iter().for_each(|i| add(&run_of(i), &mut out)),
            doc::CODE_BLOCK => add(
                &[doc::Inline {
                    ty: doc::CODE,
                    text: b.text.clone(),
                    ..Default::default()
                }],
                &mut out,
            ),
            doc::EQUATION => add(
                &[doc::Inline {
                    ty: doc::MATH,
                    text: b.text.clone(),
                    error: b.error.clone(),
                    ..Default::default()
                }],
                &mut out,
            ),
            _ => {
                add(&b.inlines, &mut out);
                add(&b.caption, &mut out);
                for cell in b.header.iter().chain(b.rows.iter().flatten()) {
                    add(cell, &mut out);
                }
            }
        }
    }
    out
}

// --- Template Studio themes ---------------------------------------------------------

/// Template Studio's plain look: what a theme's settings are before a
/// template's `studio` values are merged over them.
fn default_theme() -> Value {
    let h = |size: f64, above: u32, below: u32| {
        json!({"size": size, "weight": "bold", "italic": false, "color": "1F2933", "case": "none", "align": "left",
               "spaceAbove": above, "spaceBelow": below, "rule": "none"})
    };
    json!({
        "paper": "letter", "marginTop": 1, "marginBottom": 1, "marginLeft": 1, "marginRight": 1, "columns": 1, "columnGap": 0.3,
        "headerAlign": "right", "headerSize": 9, "headerColor": "6B7280", "headerItalic": true, "headerRule": false,
        "pageNumbers": "1", "pageNumberAlign": "center",
        "bodyFont": "Georgia", "headingFont": "Helvetica Neue", "monoFont": "Menlo", "fontSize": 11,
        "textColor": "1F2933", "accentColor": "2F6F8F", "lineSpacing": 1.3, "paragraphSpacing": 8, "firstLineIndent": 0,
        "justify": false, "hyphenate": true,
        "titleSize": 26, "titleColor": "1F2933", "titleBold": true, "titleCase": "none", "titleAlign": "left", "titleRule": false,
        "subtitleSize": 14, "subtitleColor": "6B7280", "subtitleItalic": true,
        "bylineSize": 10, "bylineColor": "6B7280", "bylineCase": "none", "titleSpaceBelow": 24,
        "headings": [h(18.0, 22, 8), h(14.0, 18, 6), h(11.5, 14, 4)],
        "headingNumbers": "none", "headingIcon": "none", "chapterBreak": false,
        "bullets": ["•", "◦", "▪"], "bulletColor": "", "listIndent": 0.5,
        "linkColor": "2F6F8F", "linkUnderline": false,
        "quoteStyle": "bar", "quoteColor": "4B5563", "quoteItalic": true,
        "codeFill": "F3F4F6", "codeSize": 0.86, "codeRadius": 3,
        "tableStyle": "ruled", "tableRuleColor": "1F2933", "tableHeaderFill": "", "tableHeaderColor": "", "tableHeaderBold": true,
        "tableStripeFill": "", "tableSize": 0.95,
        "captionSize": 9.5, "captionColor": "4B5563", "captionItalic": true, "captionLabel": "bold", "captionAlign": "center",
        "tableCaptionTop": true, "footnoteSize": 8.5,
    })
}

/// `over`'s values over `base`'s, objects and arrays merged entry by entry
/// (an array entry base lacks starts as base's last).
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn welcome() -> Request {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        Request {
            markdown: std::fs::read_to_string(dir.join("welcome.md")).unwrap(),
            base_dir: Some(dir),
            ..Default::default()
        }
    }

    #[test]
    fn cites_sources_in_the_bib() {
        let dir = std::env::temp_dir().join(format!("pw-bib-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bib = dir.join("Doc.bib");
        std::fs::write(
            &bib,
            "@book{smith, author = {Smith, Ann}, title = {On Peanuts}, year = {2020}}\n",
        )
        .unwrap();
        let mut engine = Engine::new();
        let req = Request {
            markdown: "As shown [@smith, p. 4].\n".into(),
            bibliography: Some(bib),
            ..Default::default()
        };
        let out = engine.compile(&req).unwrap_or_else(|e| panic!("{e}"));
        std::fs::remove_dir_all(&dir).ok();
        let unexpected: Vec<_> = out
            .warnings
            .iter()
            .filter(|w| !w.contains("font"))
            .collect();
        assert!(unexpected.is_empty(), "{unexpected:?}");
        let text = format!("{:?}", out.pages[0].page.frame);
        assert!(text.contains("Peanuts"), "the reference list is typeset");
    }

    #[test]
    fn compiles_welcome() {
        let mut engine = Engine::new();
        let mut req = welcome();
        let t = Instant::now();
        let out = engine.compile(&req).unwrap_or_else(|e| panic!("{e}"));
        let first = t.elapsed();
        assert!(!out.pages.is_empty());
        assert_eq!(out.template, "classic");
        assert!(out.pages.iter().map(|p| p.marks.len()).sum::<usize>() > 10);
        assert!(
            out.pages
                .iter()
                .all(|p| p.marks.windows(2).all(|w| w[0].1 <= w[1].1))
        );
        let titles: Vec<&str> = out.outline.iter().map(|o| o.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Writing",
                "Formatting",
                "Numbered lists",
                "Quotations",
                "Figures",
                "Picture grids",
                "Tables",
                "Math",
                "Cross-references",
                "Make it yours"
            ]
        );
        assert_eq!(
            out.outline[0],
            OutlineEntry {
                level: 1,
                title: "Writing".into(),
                line: 10
            }
        );
        assert_eq!(out.outline[1].level, 2);
        let unexpected: Vec<_> = out
            .warnings
            .iter()
            .filter(|w| !w.contains("font"))
            .collect();
        assert!(unexpected.is_empty(), "{unexpected:?}");

        // An edit late in the document leaves the first page as it was.
        req.markdown = req.markdown.replace("Make it yours", "Make it yourz");
        let t = Instant::now();
        let again = engine.compile(&req).unwrap();
        let second = t.elapsed();
        assert_eq!(again.pages[0].key, out.pages[0].key);
        eprintln!("welcome: first compile {first:?}, after a one-character edit {second:?}");

        let (w, h, px) = rasterize(&out.pages[0], 1.0);
        assert_eq!(px.len(), (w * h * 4) as usize);
        assert_eq!(&px[..4], &[255, 255, 255, 255]);
    }

    #[test]
    fn unreadable_math_shows_as_source() {
        let mut engine = Engine::new();
        let req = Request {
            markdown: "Fine $x^2$ and odd $\\frac{1}$ here.\n".into(),
            ..Default::default()
        };
        let out = engine.compile(&req).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(out.pages.len(), 1);
        assert!(
            out.warnings
                .iter()
                .any(|w| w.starts_with("math can't be read")),
            "{:?}",
            out.warnings
        );
    }

    #[test]
    fn every_template_compiles() {
        let mut engine = Engine::new();
        let mut req = welcome();
        for t in templates() {
            req.template = Some(t.id.clone());
            let out = engine
                .compile(&req)
                .unwrap_or_else(|e| panic!("{}: {e}", t.id));
            assert_eq!(out.template, t.id);
        }
        assert_eq!(templates().len(), 23);
    }
}
