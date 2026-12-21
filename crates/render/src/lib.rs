#![recursion_limit = "256"]
//! Markdown → document model → Typst pages.
//!
//! [`Engine`] keeps one Typst world alive, so a recompile after an edit
//! reuses everything the edit didn't touch (Typst's comemo caches).

mod cite;
pub mod doc;
pub use cite::Citations;
pub mod docx;
pub mod html;
pub mod items;
pub mod mdfmt;
pub mod notes;
mod sample;
pub mod style;
pub mod tables;
pub mod templates;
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

/// Exports and template files replace their destination only after a complete write.
fn write_atomic(p: &Path, data: &[u8]) -> Result<(), String> {
    use std::fs;
    use std::io::{ErrorKind, Write};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);
    let failed = |e| format!("writing {}: {e}", p.display());
    let (tmp, mut file) = loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let tmp = p.with_file_name(format!(".pw-{}-{n}.tmp", std::process::id()));
        if tmp == p {
            continue;
        }
        match fs::File::create_new(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(failed(e)),
        }
    };
    let replace = || {
        if let Ok(meta) = fs::symlink_metadata(p)
            && meta.is_file()
        {
            file.set_permissions(meta.permissions())?;
        }
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, p)
    };
    replace().map_err(|e| {
        fs::remove_file(tmp).ok();
        failed(e)
    })
}

#[derive(Clone, Default)]
pub struct Request {
    pub markdown: String,
    /// The folder of the .md: pictures are read from it.
    pub base_dir: Option<PathBuf>,
    /// Overrides front matter's `template:` (else "classic").
    pub template: Option<String>,
    /// The document's BibLaTeX file, `Name.bib` beside `Name.md`; it may not exist.
    pub bibliography: Option<PathBuf>,
    /// The document's own template (`Name.template.json`), used when it names `custom`.
    pub custom: Option<templates::Custom>,
}

pub struct Output {
    pub pages: Vec<Page>,
    pub outline: Vec<OutlineEntry>,
    /// The template used.
    pub template: String,
    pub warnings: Vec<String>,
    /// Why the document's .bib can't be read, when it can't: the document is
    /// compiled without it, its citations unresolved.
    pub bib_error: Option<String>,
}

#[derive(Clone)]
pub struct Page {
    /// Equal keys mean identical pixels (source line marks aside).
    pub key: u64,
    pub width_pt: f32,
    pub height_pt: f32,
    /// (1-based source line, y, x in pt from the page top left), sorted by y.
    pub marks: Vec<(u32, f32, f32)>,
    /// The page's links (the table of contents', cross-references', URLs).
    /// Not in `key`: they don't change its pixels.
    pub links: Vec<PageLink>,
    pub page: typst_layout::Page,
}

/// A link's area on its page, in pt from the page's top left.
#[derive(Clone, Debug, PartialEq)]
pub struct PageLink {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub target: LinkTarget,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinkTarget {
    Url(String),
    /// A place in the document: 0-based page, y in pt from its top.
    Position {
        page: usize,
        y_pt: f32,
    },
}

impl Page {
    /// The link at (x, y) pt on the page, if any.
    pub fn link_at(&self, x: f32, y: f32) -> Option<&LinkTarget> {
        self.links
            .iter()
            .find(|l| x >= l.x && x <= l.x + l.w && y >= l.y && y <= l.y + l.h)
            .map(|l| &l.target)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutlineEntry {
    pub level: u8,
    pub title: String,
    /// 1-based source line.
    pub line: u32,
}

pub type TemplateInfo = templates::Template;

/// The built-in templates in the gallery's order, then the user's by name.
pub fn templates() -> Vec<TemplateInfo> {
    templates::list()
}

/// A template's Word style (the web page's too); Classic's for an unknown id.
pub fn docx_style(template: &str) -> style::DocxStyle {
    templates::get(template).docx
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

/// Compiles a standalone Typst source (no imports of the templates' files needed) and draws its
/// first page as PNG, `pixels_per_pt` pixels a point. For one-off pictures, like a word cloud.
pub fn typst_png(src: &str, pixels_per_pt: f64) -> Result<Vec<u8>, String> {
    let mut world = PeanutWorld::new();
    world.set_preview(false);
    let doc = world.compile_src(src).map_err(|ds| {
        ds.iter()
            .map(|d| d.message.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let page = doc.pages().first().ok_or("nothing to draw")?;
    let opts = typst_render::RenderOptions {
        pixel_per_pt: pixels_per_pt.into(),
        render_bleed: false,
    };
    typst_render::render(page, &opts)
        .encode_png()
        .map_err(|e| e.to_string())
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
    bib_error: Option<String>,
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
        let intro = c.doc.introspector();
        let pages = c.doc.pages().iter().map(|p| page(p, intro)).collect();
        Ok(Output {
            pages,
            outline: c.outline,
            template: c.template,
            warnings: c.warnings,
            bib_error: c.bib_error,
        })
    }

    /// Writes the document as a Word file, styled by its template's `docx`
    /// styles, its math and pictures Word can't show drawn as PNG.
    pub fn export_docx(&mut self, req: &Request, path: &Path) -> Result<(), String> {
        let mut d = doc::parse(&req.markdown, req.base_dir.as_deref());
        self.use_bib(req, &mut d);
        self.citations(&d)?.apply(&mut d);
        let wanted = req
            .template
            .as_deref()
            .filter(|t| !t.is_empty())
            .unwrap_or(&d.meta.template);
        let st = templates::resolve(wanted, req.custom.as_ref()).docx;
        let data = docx::write(&d, req.base_dir.as_deref(), &st, self);
        write_atomic(path, &data)
    }

    /// Draws each formula (LaTeX, display) with `size_pt` text, a page each
    /// in one Typst run (Go's equationsTyp): math in a line gets as much room
    /// below its baseline as above, so its baseline is the page's middle.
    /// None for math mitex can't read.
    pub fn draw_math(
        &mut self,
        ms: &[(String, bool)],
        size_pt: f64,
    ) -> Vec<Option<typst_layout::Page>> {
        let mut out = vec![None; ms.len()];
        if ms.is_empty() {
            return out;
        }
        self.world.set_preview(false);
        let mut checked = false;
        loop {
            let idx: Vec<usize> = (0..ms.len())
                .filter(|&i| !self.bad_math.contains_key(&ms[i].0))
                .collect();
            if idx.is_empty() {
                return out;
            }
            let eqs: String = idx
                .iter()
                .map(|&i| format!("({}, {}), ", typst_string(&ms[i].0), ms[i].1))
                .collect();
            let src = format!(
                r#"#import "mitex/lib.typ": mimath
#set page(width: auto, height: auto, margin: 0pt, fill: none)
#set text(size: {size_pt:.2}pt, top-edge: "bounds", bottom-edge: "bounds")
#let draw(tex, display) = {{
  let eq = box(mimath(tex, block: display))
  if display {{ box(inset: 1pt, eq) }} else {{
    context {{
      let above = measure({{ set text(bottom-edge: "baseline"); eq }}).height
      let below = measure(eq).height - above
      let h = calc.max(above, below) + 1pt
      box(inset: (top: h - above, bottom: h - below, x: 1pt), eq)
    }}
  }}
}}
#let eqs = ({eqs})
#for (i, (tex, display)) in eqs.enumerate() {{
  if i > 0 {{ pagebreak() }}
  draw(tex, display)
}}
"#
            );
            match self.world.compile_src(&src) {
                Ok(doc) => {
                    for (&i, page) in idx.iter().zip(doc.pages()) {
                        out[i] = Some(page.clone());
                    }
                    return out;
                }
                Err(_) if !checked => {
                    checked = true;
                    let texs = idx.iter().map(|&i| ms[i].0.clone()).collect();
                    if !self.find_bad_tex(texs) {
                        return out;
                    }
                }
                Err(_) => return out,
            }
        }
    }

    /// One formula drawn as PNG (see `draw_math`), `pixels_per_pt` pixels a point; None for
    /// math mitex can't read.
    pub fn math_png(
        &mut self,
        tex: &str,
        display: bool,
        size_pt: f64,
        pixels_per_pt: f64,
    ) -> Option<Vec<u8>> {
        let page = self
            .draw_math(&[(tex.to_string(), display)], size_pt)
            .pop()
            .flatten()?;
        Self::png(&page, pixels_per_pt)
    }

    /// The page as PNG, `pixels_per_pt` pixels a point, transparent where
    /// nothing is drawn.
    fn png(page: &typst_layout::Page, pixels_per_pt: f64) -> Option<Vec<u8>> {
        let opts = typst_render::RenderOptions {
            pixel_per_pt: pixels_per_pt.into(),
            render_bleed: false,
        };
        typst_render::render(page, &opts).encode_png().ok()
    }

    pub fn export_pdf(&mut self, req: &Request, path: &Path) -> Result<(), String> {
        let c = self.run(req, false)?;
        let pdf = typst_pdf::pdf(&c.doc, &typst_pdf::PdfOptions::default())
            .map_err(|e| self.diagnostics(&e))?;
        write_atomic(path, &pdf)
    }

    /// Writes the document as one self-contained web page, titled by the
    /// file's name when the front matter has no title.
    pub fn export_html(&mut self, req: &Request, path: &Path) -> Result<(), String> {
        let mut d = doc::parse(&req.markdown, req.base_dir.as_deref());
        self.use_bib(req, &mut d);
        self.citations(&d)?.apply(&mut d);
        let wanted = req
            .template
            .as_deref()
            .filter(|t| !t.is_empty())
            .unwrap_or(&d.meta.template);
        let st = templates::resolve(wanted, req.custom.as_ref()).docx;
        let title = path.file_stem().unwrap_or_default().to_string_lossy();
        let page = html::write(&d, &st, &title, |ms, size| {
            let opts = typst_svg::SvgOptions::default();
            self.draw_math(ms, size)
                .iter()
                .map(|p| p.as_ref().map(|p| typst_svg::svg(p, &opts)))
                .collect()
        });
        write_atomic(path, page.as_bytes())
    }

    /// Reads the document's .bib (at every compile, so edits made elsewhere,
    /// in Zotero or a text editor, show at the next keystroke) and resolves
    /// the citations against it. A .bib Typst can't read is left out, its
    /// citations unresolved, and why is returned.
    fn use_bib(&mut self, req: &Request, d: &mut doc::Document) -> Option<String> {
        let mut bib = req
            .bibliography
            .as_deref()
            .and_then(|p| std::fs::read(p).ok());
        let mut error = None;
        if let Some(b) = &bib {
            self.world.set_file("refs.bib", b.clone());
            if let Err(errors) = self.world.check("#bibliography(\"refs.bib\")\n") {
                let why: Vec<String> = errors.iter().map(|e| e.message.to_string()).collect();
                error = Some(why.join("\n"));
                bib = None;
            }
        }
        doc::use_bibliography(d, bib.as_deref());
        error
    }

    fn run(&mut self, req: &Request, preview: bool) -> Result<Compiled, String> {
        let mut d = doc::parse(&req.markdown, req.base_dir.as_deref());
        let outline = doc::outline(&d.blocks)
            .into_iter()
            .map(|(level, title, line)| OutlineEntry { level, title, line })
            .collect();
        let bib_error = self.use_bib(req, &mut d);
        let wanted = req
            .template
            .clone()
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| d.meta.template.clone());
        let tpl = templates::resolve(&wanted, req.custom.as_ref());
        d.warnings.extend(templates::problem(&wanted));
        let id = tpl.id.clone();
        let typ = tpl.source()?;
        // Template Studio's preview inspects a theme's elements. A template that draws itself
        // but not columns gets the theme's columns from style.typ's custom-look, around the body.
        let mut style = serde_json::to_value(tpl.typst_style()).unwrap_or_default();
        style["inspector"] = json!(tpl.theme.is_some());
        style["columns"] = json!(
            tpl.studio
                .as_ref()
                .is_some_and(|s| !s.contains_key("columns"))
        );
        let theme = if tpl.theme.is_some() || tpl.studio.is_some() {
            serde_json::to_value(templates::theme_of(&tpl)).unwrap_or_default()
        } else {
            Value::Null
        };
        self.world.set_source("template.typ", &typ);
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
        if !self.bad_math.is_empty() {
            for tex in doc::readable_math(&d.blocks) {
                if let Some(why) = self.bad_math.get(&tex) {
                    warnings.push(format!("math can't be read ({why}): {tex}"));
                }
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
            bib_error,
        })
    }

    /// Finds the math mitex can't read among the document's not known to be
    /// unreadable; true if any was found.
    fn find_bad_math(&mut self, d: &doc::Document) -> bool {
        self.find_bad_tex(doc::readable_math(&d.blocks))
    }

    /// Finds the math mitex can't read among `texs` not known to be
    /// unreadable; true if any was found.
    fn find_bad_tex(&mut self, mut texs: Vec<String>) -> bool {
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
}

/// Word's pictures, drawn by Typst at 192 dpi.
impl docx::Draw for Engine {
    fn rasterize(&mut self, path: &str, width_pt: f64) -> Option<Vec<u8>> {
        let ext = Path::new(path)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let name = format!("/img/raster.{ext}");
        self.world
            .set_images(vec![(name.clone(), path.to_string())]);
        self.world.set_preview(false);
        let src = format!(
            "#set page(width: auto, height: auto, margin: 0pt, fill: none)\n#image({}, width: {width_pt:.2}pt)\n",
            typst_string(&name)
        );
        let doc = self.world.compile_src(&src).ok()?;
        Engine::png(doc.pages().first()?, 192.0 / 72.0)
    }

    fn equations(&mut self, ms: &[(String, bool)], size_pt: f64) -> Vec<Option<Vec<u8>>> {
        self.draw_math(ms, size_pt)
            .iter()
            .map(|p| p.as_ref().and_then(|p| Engine::png(p, 192.0 / 72.0)))
            .collect()
    }
}

impl Engine {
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
fn page(p: &typst_layout::Page, intro: &typst_layout::PagedIntrospector) -> Page {
    let mut marks = Vec::new();
    let mut links = Vec::new();
    let mut h = DefaultHasher::new();
    p.fill.hash(&mut h);
    let mut found = Found {
        h: &mut h,
        marks: &mut marks,
        links: &mut links,
        intro,
    };
    walk_frame(&p.frame, Transform::identity(), &mut found);
    marks.sort_by(|a, b| a.1.total_cmp(&b.1));
    let size = p.frame.size();
    Page {
        key: h.finish(),
        width_pt: size.x.to_pt() as f32,
        height_pt: size.y.to_pt() as f32,
        marks,
        links,
        page: p.clone(),
    }
}

/// What walking a page's frame collects.
struct Found<'a> {
    h: &'a mut DefaultHasher,
    marks: &'a mut Vec<(u32, f32, f32)>,
    links: &'a mut Vec<PageLink>,
    intro: &'a typst_layout::PagedIntrospector,
}

fn walk_frame(frame: &Frame, ts: Transform, f: &mut Found) {
    frame.size().hash(f.h);
    for (pos, item) in frame.items() {
        match item {
            FrameItem::Link(Destination::Url(url), _) if url.starts_with("peanut") => {
                if let Some(line) = url.strip_prefix("peanut:").and_then(|l| l.parse().ok()) {
                    let p = pos.transform(ts);
                    f.marks.push((line, p.y.to_pt() as f32, p.x.to_pt() as f32));
                }
            }
            FrameItem::Link(dest, size) => {
                pos.hash(f.h);
                item.hash(f.h);
                let to = |p: typst::introspection::PagedPosition| LinkTarget::Position {
                    page: p.page.get() - 1,
                    y_pt: p.point.y.to_pt() as f32,
                };
                let target = match dest {
                    Destination::Url(u) => Some(LinkTarget::Url(u.to_string())),
                    Destination::Position(p) => Some(to(*p)),
                    Destination::Location(loc) => f.intro.position(*loc).map(to),
                };
                if let Some(target) = target {
                    // The corners' bounding box, for a link in a rotated or scaled group.
                    let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(a, b)| {
                        let c = typst::layout::Point::new(pos.x + size.x * a, pos.y + size.y * b)
                            .transform(ts);
                        (c.x.to_pt() as f32, c.y.to_pt() as f32)
                    });
                    let min = |g: fn(&(f32, f32)) -> f32| {
                        corners.iter().map(g).fold(f32::INFINITY, f32::min)
                    };
                    let max = |g: fn(&(f32, f32)) -> f32| {
                        corners.iter().map(g).fold(f32::NEG_INFINITY, f32::max)
                    };
                    let (x, y) = (min(|c| c.0), min(|c| c.1));
                    f.links.push(PageLink {
                        x,
                        y,
                        w: max(|c| c.0) - x,
                        h: max(|c| c.1) - y,
                        target,
                    });
                }
            }
            FrameItem::Group(g) => {
                pos.hash(f.h);
                g.transform.hash(f.h);
                g.clip.hash(f.h);
                let ts = ts
                    .pre_concat(Transform::translate(pos.x, pos.y))
                    .pre_concat(g.transform);
                walk_frame(&g.frame, ts, f);
            }
            _ => {
                pos.hash(f.h);
                item.hash(f.h);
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
    fn toc_links_point_at_the_headings_pages() {
        let req = Request {
            markdown:
                "[TOC]\n\n\\pagebreak\n\n# First\n\nText.\n\n\\pagebreak\n\n# Second\n\nMore.\n"
                    .into(),
            ..Default::default()
        };
        let out = Engine::new()
            .compile(&req)
            .unwrap_or_else(|e| panic!("{e}"));
        let pages: Vec<usize> = out.pages[0]
            .links
            .iter()
            .filter_map(|l| match l.target {
                LinkTarget::Position { page, .. } => Some(page),
                _ => None,
            })
            .collect();
        assert!(pages.contains(&1) && pages.contains(&2), "{pages:?}");
        let l = &out.pages[0].links[0];
        assert!(l.w > 0.0 && l.h > 0.0);
        assert!(
            out.pages[0]
                .link_at(l.x + l.w / 2.0, l.y + l.h / 2.0)
                .is_some()
        );
    }

    #[test]
    fn html_export_of_welcome() {
        let dir = std::env::temp_dir().join(format!("pw-html-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("welcome.html");
        let previous = dir.join("previous.html");
        std::fs::write(&previous, "older version").unwrap();
        std::fs::hard_link(&previous, &path).unwrap();
        Engine::new()
            .export_html(&welcome(), &path)
            .unwrap_or_else(|e| panic!("{e}"));
        let page = std::fs::read_to_string(&path).unwrap();
        assert_eq!(std::fs::read_to_string(previous).unwrap(), "older version");
        std::fs::remove_dir_all(dir).unwrap();
        assert!(
            page.contains("<img class=\"math\" src=\"data:image/svg+xml;base64,"),
            "math is drawn"
        );
        assert!(
            page.contains("<img src=\"data:image/svg+xml;base64,"),
            "pictures are embedded"
        );
    }

    #[test]
    fn a_broken_bib_leaves_citations_unresolved() {
        let dir = std::env::temp_dir().join(format!("pw-badbib-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bib = dir.join("Doc.bib");
        std::fs::write(
            &bib,
            "@book{smith, author = {Smith, Ann, title = {On Peanuts}\n",
        )
        .unwrap();
        let mut engine = Engine::new();
        let req = Request {
            markdown: "As shown [@smith, p. 4].\n".into(),
            bibliography: Some(bib.clone()),
            ..Default::default()
        };
        let out = engine.compile(&req).unwrap_or_else(|e| panic!("{e}"));
        assert!(out.bib_error.is_some(), "the .bib's error is reported");
        assert!(
            out.warnings.iter().any(|w| w.contains("@smith")),
            "{:?}",
            out.warnings
        );
        assert!(!out.pages.is_empty());

        // Fixed, it's read at the next compile.
        std::fs::write(
            &bib,
            "@book{smith, author = {Smith, Ann}, title = {On Peanuts}, year = {2020}}\n",
        )
        .unwrap();
        let out = engine.compile(&req).unwrap_or_else(|e| panic!("{e}"));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(out.bib_error, None);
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
    fn renders_past_ten_thousand_blocks() {
        // Empty paragraphs exercise the block loop without laying out hundreds of pages.
        let mut world = PeanutWorld::new();
        world.set_file("style.json", b"{}".to_vec());
        world.set_file("theme.json", b"null".to_vec());
        let doc = world
            .compile_src(
                r#"#import "peanut.typ": render
#let empty = (type: "paragraph")
#let last = (type: "paragraph", inlines: ((type: "text", text: "Done"),))
#render((blocks: (empty,) * 10000 + (last,)))"#,
            )
            .unwrap();
        assert!(format!("{:?}", doc.pages().last().unwrap().frame).contains("Done"));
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
        assert_eq!(templates().iter().filter(|t| t.builtin).count(), 23);
    }
}
