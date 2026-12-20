//! Template Studio: every part of the document's own theme, shown in place of the editor beside
//! its pages. Click an element on a page to see its settings; sliders set margins and spacing;
//! undo and redo step through the changes; Start from… takes another template's whole look;
//! Save as Template keeps it for any document, Update gives it back to the template it came from.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Bounds, Context, Entity, EventEmitter, MouseButton, MouseDownEvent, ObjectFit, Pixels,
    RenderImage, SharedString, Subscription, Window, canvas, div, img, prelude::*, px,
};
use image::{Frame, ImageBuffer};
use render::templates::{self, Custom, Region, Template, Theme};
use render::{Engine, Page, Request};
use serde_json::Value;
use theme::{UI_FONT, theme};

use super::widgets::{ColorEvent, ColorField, FontEvent, FontPicker, btn, checkbox, chips, heading, row, slider};
use crate::ui::{icon, tooltip};

pub enum StudioEvent {
    /// The document's own theme changed (and is saved beside it): redraw with it.
    Changed(Custom),
    /// Done: back to the editor.
    Done,
    /// The theme was removed: the document uses this template (its base) again.
    Removed(String),
    /// Open Save as Template for the document's own template.
    SaveAsTemplate(Custom),
    /// The user's template with this id was given the theme.
    Updated(String),
}

#[derive(Clone, Copy)]
enum Kind {
    /// min, max, step, unit.
    Num(f64, f64, f64, &'static str),
    Color { optional: bool },
    Bool,
    Choice(&'static [(&'static str, &'static str)]),
    Bullet,
    Font,
}

/// A setting: its key in the theme ("headings.<key>" for the heading level shown, "bullets.<n>"
/// for a list level), its label and control.
struct Field(&'static str, &'static str, Kind);

const ALIGNS: &[(&str, &str)] = &[("left", "Left"), ("center", "Center"), ("right", "Right")];
const CASES: &[(&str, &str)] = &[("none", "As typed"), ("upper", "All caps"), ("smallcaps", "Small caps")];
const WEIGHTS: &[(&str, &str)] = &[("regular", "Regular"), ("medium", "Medium"), ("bold", "Bold")];
const RULES: &[(&str, &str)] = &[("none", "None"), ("below", "Below"), ("above", "Above")];
const PAGE_NUMBERS: &[(&str, &str)] =
    &[("none", "None"), ("1", "1"), ("page", "Page 1"), ("of", "1 of 9"), ("dash", "– 1 –")];
const QUOTES: &[(&str, &str)] = &[("bar", "Bar"), ("indent", "Indent"), ("box", "Box")];
const TABLES: &[(&str, &str)] = &[("ruled", "Ruled"), ("grid", "Grid"), ("lines", "Lines"), ("minimal", "Minimal")];
const LABELS: &[(&str, &str)] = &[("plain", "Plain"), ("bold", "Bold"), ("smallcaps", "Small caps"), ("accent", "Accent")];
const PAPERS: &[(&str, &str)] = &[("letter", "Letter"), ("a4", "A4")];
const ICONS: &[(&str, &str)] =
    &[("none", "None"), ("peanut", "🥜"), ("§", "§"), ("❧", "❧"), ("◆", "◆"), ("▸", "▸"), ("★", "★"), ("✦", "✦")];
const NUMBERINGS: &[(&str, &str)] =
    &[("none", "None"), ("1.1", "1.1"), ("I.1", "I.1"), ("I.A.1", "I.A.1"), ("A.1", "A.1")];

const MARGIN: Kind = Kind::Num(0.25, 3., 0.05, "in");

/// The sections, with their settings.
const SECTIONS: &[(&str, &str, &[Field])] = &[
    ("page", "Page", &[
        Field("paper", "Paper", Kind::Choice(PAPERS)),
        Field("marginTop", "Top margin", MARGIN),
        Field("marginBottom", "Bottom margin", MARGIN),
        Field("marginLeft", "Left margin", MARGIN),
        Field("marginRight", "Right margin", MARGIN),
        Field("columns", "Columns", Kind::Num(1., 3., 1., "")),
        Field("columnGap", "Column gap", Kind::Num(0., 1.5, 0.05, "in")),
    ]),
    ("header", "Header & footer", &[
        Field("headerAlign", "Header alignment", Kind::Choice(ALIGNS)),
        Field("headerSize", "Header size", Kind::Num(6., 24., 0.5, "pt")),
        Field("headerColor", "Header color", Kind::Color { optional: false }),
        Field("headerItalic", "Header italic", Kind::Bool),
        Field("headerRule", "Rule under header", Kind::Bool),
        Field("pageNumbers", "Page numbers", Kind::Choice(PAGE_NUMBERS)),
        Field("pageNumberAlign", "Page number alignment", Kind::Choice(ALIGNS)),
    ]),
    ("text", "Text", &[
        Field("bodyFont", "Body font", Kind::Font),
        Field("headingFont", "Heading font", Kind::Font),
        Field("monoFont", "Code font", Kind::Font),
        Field("fontSize", "Size", Kind::Num(6., 24., 0.5, "pt")),
        Field("textColor", "Color", Kind::Color { optional: false }),
        Field("accentColor", "Accent", Kind::Color { optional: false }),
        Field("lineSpacing", "Line spacing", Kind::Num(0.8, 3., 0.05, "×")),
        Field("paragraphSpacing", "Paragraph spacing", Kind::Num(0., 48., 1., "pt")),
        Field("firstLineIndent", "First-line indent", Kind::Num(0., 6., 0.25, "em")),
        Field("justify", "Justify", Kind::Bool),
        Field("hyphenate", "Hyphenate", Kind::Bool),
    ]),
    ("title", "Title block", &[
        Field("titleSize", "Title size", Kind::Num(8., 96., 1., "pt")),
        Field("titleColor", "Title color", Kind::Color { optional: false }),
        Field("titleBold", "Title bold", Kind::Bool),
        Field("titleCase", "Title case", Kind::Choice(CASES)),
        Field("titleAlign", "Alignment", Kind::Choice(ALIGNS)),
        Field("titleRule", "Rule below", Kind::Bool),
        Field("subtitleSize", "Subtitle size", Kind::Num(6., 72., 0.5, "pt")),
        Field("subtitleColor", "Subtitle color", Kind::Color { optional: false }),
        Field("subtitleItalic", "Subtitle italic", Kind::Bool),
        Field("bylineSize", "Byline size", Kind::Num(6., 36., 0.5, "pt")),
        Field("bylineColor", "Byline color", Kind::Color { optional: false }),
        Field("bylineCase", "Byline case", Kind::Choice(CASES)),
        Field("titleSpaceBelow", "Space below", Kind::Num(0., 144., 1., "pt")),
    ]),
    ("headings", "Headings", &[
        Field("headings.size", "Size", Kind::Num(6., 96., 0.5, "pt")),
        Field("headings.weight", "Weight", Kind::Choice(WEIGHTS)),
        Field("headings.italic", "Italic", Kind::Bool),
        Field("headings.color", "Color", Kind::Color { optional: false }),
        Field("headings.case", "Case", Kind::Choice(CASES)),
        Field("headings.align", "Alignment", Kind::Choice(ALIGNS)),
        Field("headings.spaceAbove", "Space above", Kind::Num(0., 96., 1., "pt")),
        Field("headings.spaceBelow", "Space below", Kind::Num(0., 96., 1., "pt")),
        Field("headings.rule", "Rule", Kind::Choice(RULES)),
        Field("headingNumbers", "Numbers", Kind::Choice(NUMBERINGS)),
        Field("headingIcon", "Icon", Kind::Choice(ICONS)),
        Field("chapterBreak", "Level 1 starts a page", Kind::Bool),
    ]),
    ("lists", "Lists", &[
        Field("bullets.0", "Level 1 bullet", Kind::Bullet),
        Field("bullets.1", "Level 2 bullet", Kind::Bullet),
        Field("bullets.2", "Level 3 bullet", Kind::Bullet),
        Field("bulletColor", "Bullet color", Kind::Color { optional: true }),
        Field("listIndent", "Indent", Kind::Num(0., 6., 0.1, "em")),
    ]),
    ("links", "Links & quotes", &[
        Field("linkColor", "Link color", Kind::Color { optional: true }),
        Field("linkUnderline", "Underline links", Kind::Bool),
        Field("quoteStyle", "Quote style", Kind::Choice(QUOTES)),
        Field("quoteColor", "Quote color", Kind::Color { optional: false }),
        Field("quoteItalic", "Quote italic", Kind::Bool),
    ]),
    ("code", "Code", &[
        Field("codeFill", "Background", Kind::Color { optional: true }),
        Field("codeSize", "Size", Kind::Num(0.5, 1.5, 0.01, "em")),
        Field("codeRadius", "Corners", Kind::Num(0., 12., 0.5, "pt")),
    ]),
    ("tables", "Tables", &[
        Field("tableStyle", "Style", Kind::Choice(TABLES)),
        Field("tableRuleColor", "Rule color", Kind::Color { optional: false }),
        Field("tableSize", "Text size", Kind::Num(0.5, 1.5, 0.01, "em")),
        Field("tableHeaderFill", "Header fill", Kind::Color { optional: true }),
        Field("tableHeaderColor", "Header text", Kind::Color { optional: true }),
        Field("tableHeaderBold", "Header bold", Kind::Bool),
        Field("tableStripeFill", "Stripes", Kind::Color { optional: true }),
    ]),
    ("captions", "Captions & footnotes", &[
        Field("captionSize", "Caption size", Kind::Num(6., 36., 0.5, "pt")),
        Field("captionColor", "Caption color", Kind::Color { optional: false }),
        Field("captionItalic", "Caption italic", Kind::Bool),
        Field("captionLabel", "Label", Kind::Choice(LABELS)),
        Field("captionAlign", "Alignment", Kind::Choice(ALIGNS)),
        Field("tableCaptionTop", "Table captions on top", Kind::Bool),
        Field("footnoteSize", "Footnote size", Kind::Num(5., 24., 0.5, "pt")),
    ]),
];

/// The section a picked element's settings are in.
fn section_for(kind: &str) -> &'static str {
    match kind {
        "text" | "equation" => "text",
        "heading" | "toc" => "headings",
        "title" | "subtitle" | "byline" => "title",
        "header" | "footer" => "header",
        "list" => "lists",
        "quote" | "link" => "links",
        "code" => "code",
        "table" => "tables",
        "caption" | "footnote" | "figure" => "captions",
        _ => "page",
    }
}

fn region_label(r: &Region) -> String {
    match r.kind.as_str() {
        "heading" => format!("Heading {}", r.level),
        "text" => "Body text".into(),
        "toc" => "Contents".into(),
        k => {
            let mut c = k.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        }
    }
}

/// The JSON pointer of a field's key, a heading's at `level`.
fn pointer(key: &str, level: usize) -> String {
    match key.split_once('.') {
        Some(("headings", k)) => format!("/headings/{level}/{k}"),
        Some((a, b)) => format!("/{a}/{b}"),
        None => format!("/{key}"),
    }
}

/// Three heading levels and bullets to edit (deeper ones are drawn as the last, so a copy of it
/// changes nothing).
fn filled(mut th: Theme) -> Theme {
    while !th.headings.is_empty() && th.headings.len() < 3 {
        th.headings.push(th.headings.last().unwrap().clone());
    }
    while !th.bullets.is_empty() && th.bullets.len() < 3 {
        th.bullets.push(th.bullets.last().unwrap().clone());
    }
    th
}

struct PageView {
    page: Page,
    image: Arc<RenderImage>,
    regions: Vec<Region>,
}

/// Points of page shown a pixel.
const PAGE_WIDTH: f32 = 440.;

pub struct TemplateStudio {
    md: Option<PathBuf>,
    markdown: String,
    base_dir: Option<PathBuf>,
    custom: Custom,
    /// What it's based on, for what a template that draws itself reads.
    template: Template,
    section: &'static str,
    level: usize,
    selection: Option<(usize, Region)>,
    undo: Vec<Theme>,
    redo: Vec<Theme>,
    last_edit: Option<(String, Instant)>,
    sample: bool,
    start_open: bool,
    pages: Vec<PageView>,
    page_bounds: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    in_flight: bool,
    pending: bool,
    error: Option<String>,
    fonts: HashMap<&'static str, Entity<FontPicker>>,
    colors: HashMap<String, Entity<ColorField>>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<StudioEvent> for TemplateStudio {}

impl TemplateStudio {
    /// Gives the document at `md` (None while untitled) its own theme: `existing`'s when `base`
    /// is it (`custom`) or its base, else one made from `base` (with any Customize changes).
    /// `markdown` and `base_dir` are the document's, drawn beside the settings. Read
    /// [`Self::custom`] after: the document should name `custom`.
    pub fn new(
        md: Option<PathBuf>,
        base: &str,
        existing: Option<Custom>,
        markdown: String,
        base_dir: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let keep = existing.filter(|c| base == templates::CUSTOM_ID || templates::get(base).id == c.base);
        let mut custom = keep.unwrap_or_else(|| Custom::new(base));
        if custom.theme.is_none() {
            custom.theme = Some(templates::theme_of(&custom.template()));
            custom.style = Default::default();
        }
        custom.theme = custom.theme.map(filled);
        let error = super::write_custom(md.as_deref(), &mut custom).err();
        let mut this = Self {
            md,
            markdown,
            base_dir,
            template: custom.template(),
            custom,
            section: "page",
            level: 0,
            selection: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            sample: false,
            start_open: false,
            pages: Vec::new(),
            page_bounds: Rc::default(),
            in_flight: false,
            pending: false,
            error,
            fonts: HashMap::new(),
            colors: HashMap::new(),
            _subs: Vec::new(),
        };
        this.draw(window, cx);
        this
    }

    /// The document's own template.
    pub fn custom(&self) -> &Custom {
        &self.custom
    }

    /// The document's text changed: draw it again.
    pub fn set_markdown(&mut self, markdown: String, window: &mut Window, cx: &mut Context<Self>) {
        self.markdown = markdown;
        if !self.sample {
            self.draw(window, cx);
        }
    }

    fn theme(&self) -> &Theme {
        self.custom.theme.as_ref().expect("Template Studio's custom has a theme")
    }

    // --- Drawing the pages ----------------------------------------------------------------

    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_flight {
            self.pending = true;
            return;
        }
        self.in_flight = true;
        let req = Request {
            markdown: if self.sample { templates::sample_for(&self.template).to_string() } else { self.markdown.clone() },
            base_dir: if self.sample { None } else { self.base_dir.clone() },
            template: Some(templates::CUSTOM_ID.into()),
            custom: Some(self.custom.clone()),
            ..Request::default()
        };
        let density = PAGE_WIDTH / 612. * window.scale_factor();
        let engine = super::shared_engine(cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let mut e = engine.lock().unwrap();
                    let out = e.get_or_insert_with(Engine::new).compile(&req)?;
                    Ok::<_, String>(
                        out.pages
                            .into_iter()
                            .map(|page| {
                                let (w, h, bgra) = render::rasterize(&page, density);
                                let buffer = ImageBuffer::from_raw(w, h, bgra).expect("w*h*4 bytes");
                                let image = Arc::new(RenderImage::new([Frame::new(buffer)]));
                                let regions = templates::regions(&page);
                                PageView { page, image, regions }
                            })
                            .collect::<Vec<_>>(),
                    )
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.in_flight = false;
                match result {
                    Ok(pages) => {
                        let old = std::mem::replace(&mut this.pages, pages);
                        window.on_next_frame(move |window, _| {
                            for p in old {
                                window.drop_image(p.image).ok();
                            }
                        });
                    }
                    Err(e) => this.error = Some(e),
                }
                if std::mem::take(&mut this.pending) {
                    this.draw(window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn click_page(&mut self, ix: usize, e: &MouseDownEvent, cx: &mut Context<Self>) {
        let (Some(b), Some(p)) = (self.page_bounds.borrow().get(ix).copied(), self.pages.get(ix)) else {
            return;
        };
        let scale = f32::from(b.size.width) / p.page.width_pt;
        let x = f32::from(e.position.x - b.origin.x) / scale;
        let y = f32::from(e.position.y - b.origin.y) / scale;
        self.selection = templates::region_at(&p.regions, x, y).cloned().map(|r| (ix, r));
        if let Some((_, r)) = &self.selection {
            self.section = section_for(&r.kind);
            if r.kind == "heading" {
                self.level = (r.level as usize).clamp(1, 3) - 1;
            }
        }
        cx.notify();
    }

    // --- Changing the theme ---------------------------------------------------------------

    /// Applies `th` (tidied), saves it and draws the pages again; Err (shown) when it's wrong.
    fn apply(&mut self, mut th: Theme, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Err(e) = th.check() {
            self.error = Some(e);
            cx.notify();
            return false;
        }
        self.custom.theme = Some(th);
        match super::write_custom(self.md.as_deref(), &mut self.custom) {
            Ok(()) => {
                self.error = None;
                cx.emit(StudioEvent::Changed(self.custom.clone()));
            }
            Err(e) => self.error = Some(format!("Couldn't save the theme: {e}")),
        }
        self.sync_controls(cx);
        self.draw(window, cx);
        cx.notify();
        true
    }

    /// Sets the setting at `ptr` to `v`, as one undo step with the edits to it just before.
    fn set(&mut self, ptr: String, v: Value, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.theme().clone();
        let mut json = serde_json::to_value(&before).unwrap_or_default();
        let Some(slot) = json.pointer_mut(&ptr) else { return };
        if *slot == v {
            return;
        }
        *slot = v;
        let Ok(th) = serde_json::from_value::<Theme>(json) else { return };
        let same_gesture = self
            .last_edit
            .as_ref()
            .is_some_and(|(k, at)| *k == ptr && at.elapsed() < Duration::from_millis(800));
        if self.apply(th, window, cx) {
            if !same_gesture {
                self.undo.push(before);
                if self.undo.len() > 50 {
                    self.undo.remove(0);
                }
                self.redo.clear();
            }
            self.last_edit = Some((ptr, Instant::now()));
        }
    }

    fn travel(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.custom.theme.clone().expect("a theme");
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(th) = from.pop() else { return };
        to.push(current);
        self.last_edit = None;
        self.apply(th, window, cx);
    }

    fn start_from(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.start_open = false;
        let t = templates::get(id);
        let th = filled(templates::theme_of(&t));
        // A template that draws itself is drawn by its own Typst: based on it, or no longer
        // on one. Undo can't cross the change of drawing.
        if t.studio.is_some() || self.template.studio.is_some() {
            self.custom.base = t.id.clone();
            self.undo.clear();
            self.redo.clear();
        } else {
            self.undo.push(self.theme().clone());
            self.redo.clear();
        }
        self.apply(th, window, cx);
        self.template = self.custom.template();
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        match super::remove_custom(self.md.as_deref()) {
            Ok(()) => cx.emit(StudioEvent::Removed(templates::get(&self.custom.base).id)),
            Err(e) => {
                self.error = Some(format!("Couldn't remove the theme: {e}"));
                cx.notify();
            }
        }
    }

    fn update_template(&mut self, id: String, cx: &mut Context<Self>) {
        match templates::set_theme(&id, self.theme()) {
            Ok(()) => cx.emit(StudioEvent::Updated(id)),
            Err(e) => {
                self.error = Some(format!("Couldn't update the template: {e}"));
                cx.notify();
            }
        }
    }

    /// The fonts and colors shown in their controls, after an undo or Start from….
    fn sync_controls(&mut self, cx: &mut Context<Self>) {
        let json = serde_json::to_value(self.theme()).unwrap_or_default();
        for (key, p) in &self.fonts {
            let v = json[*key].as_str().unwrap_or_default().to_string();
            p.update(cx, |p, cx| p.set(&v, &v, cx));
        }
        for (ptr, f) in &self.colors {
            let v = json.pointer(ptr).and_then(Value::as_str).unwrap_or_default().to_string();
            f.update(cx, |f, cx| f.set(&v, "", cx));
        }
    }

    // --- Controls -------------------------------------------------------------------------

    fn font(&mut self, key: &'static str, value: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<FontPicker> {
        if let Some(p) = self.fonts.get(key) {
            return p.clone();
        }
        let p = cx.new(|cx| FontPicker::new(value, value, cx));
        self._subs.push(cx.subscribe_in(&p, window, move |this, _, e: &FontEvent, window, cx| {
            let FontEvent::Picked(v) = e;
            // Every font of a theme needs a name: "the template's" keeps it.
            if !v.is_empty() {
                this.set(format!("/{key}"), Value::String(v.clone()), window, cx);
            }
        }));
        self.fonts.insert(key, p.clone());
        p
    }

    fn color(&mut self, ptr: &str, value: &str, optional: bool, window: &mut Window, cx: &mut Context<Self>) -> Entity<ColorField> {
        if let Some(f) = self.colors.get(ptr) {
            return f.clone();
        }
        let f = cx.new(|cx| ColorField::new(value, "", cx));
        let p = ptr.to_string();
        self._subs.push(cx.subscribe_in(&f, window, move |this, _, e: &ColorEvent, window, cx| {
            let ColorEvent::Changed(v) = e;
            if optional || !v.is_empty() {
                this.set(p.clone(), Value::String(v.clone()), window, cx);
            }
        }));
        self.colors.insert(ptr.to_string(), f.clone());
        f
    }

    fn control(&mut self, f: &Field, json: &Value, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let ptr = pointer(f.0, self.level);
        let value = json.pointer(&ptr).cloned().unwrap_or(Value::Null);
        let view = cx.entity().downgrade();
        let setter = {
            let ptr = ptr.clone();
            move |v: Value, window: &mut Window, cx: &mut gpui::App| {
                view.update(cx, |this, cx| this.set(ptr.clone(), v, window, cx)).ok();
            }
        };
        match f.2 {
            Kind::Num(min, max, step, unit) => {
                let int = f.0 == "columns";
                slider(&ptr, value.as_f64().unwrap_or(min), (min, max, step), unit, Rc::new(move |v, w, cx| {
                    setter(if int { Value::from(v as i64) } else { Value::from(v) }, w, cx)
                }))
                .into_any_element()
            }
            Kind::Bool => {
                checkbox(&ptr, value.as_bool().unwrap_or(false), Rc::new(move |on, w, cx| setter(Value::Bool(on), w, cx))).into_any_element()
            }
            Kind::Choice(opts) => chips(
                &ptr,
                opts.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect(),
                value.as_str().unwrap_or_default(),
                Rc::new(move |v, w, cx| setter(Value::String(v.into()), w, cx)),
            )
            .into_any_element(),
            Kind::Bullet => chips(
                &ptr,
                super::widgets::plain(templates::BULLETS),
                value.as_str().unwrap_or_default(),
                Rc::new(move |v, w, cx| setter(Value::String(v.into()), w, cx)),
            )
            .into_any_element(),
            Kind::Color { optional } => self.color(&ptr, value.as_str().unwrap_or_default(), optional, window, cx).into_any_element(),
            Kind::Font => self.font(f.0, value.as_str().unwrap_or_default(), window, cx).into_any_element(),
        }
    }
}

impl Render for TemplateStudio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let json = serde_json::to_value(self.theme()).unwrap_or_default();
        // A template that draws itself reads only some settings; Page always (columns work in
        // any template).
        let reads = templates::studio_reads(&self.template);
        let has = |key: &str| reads.as_ref().is_none_or(|r| r.iter().any(|k| k == key || k == key.split('.').next().unwrap_or(key)));
        let shown: Vec<&(&str, &str, &[Field])> =
            SECTIONS.iter().filter(|s| s.0 == "page" || s.2.iter().any(|f| has(f.0))).collect();
        if !shown.iter().any(|s| s.0 == self.section) {
            self.section = "page";
        }
        let section = *SECTIONS.iter().find(|s| s.0 == self.section).unwrap();

        let nav = div().flex().flex_wrap().gap(px(4.)).children(shown.iter().map(|&&(id, label, _)| {
            let on = id == self.section;
            div()
                .id(SharedString::from(format!("section-{id}")))
                .px(px(9.))
                .py(px(3.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(on, |d| d.bg(t.active).text_color(t.roast))
                .hover(|s| s.bg(t.hover))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.section = id;
                    this.selection = None;
                    cx.notify();
                }))
        }));
        let picked = self.selection.as_ref().map_or("Whole document".to_string(), |(_, r)| region_label(r));
        let mut settings = div().flex().flex_col().child(heading(section.1));
        if section.0 == "headings" {
            let level = self.level;
            settings = settings.child(row(
                "Level",
                chips(
                    "heading-level",
                    (1..=3).map(|l| (l.to_string(), format!("Heading {l}"))).collect(),
                    &(level + 1).to_string(),
                    {
                        let view = cx.entity().downgrade();
                        Rc::new(move |v, _, cx| {
                            let l = v.parse::<usize>().unwrap_or(1) - 1;
                            view.update(cx, |this, cx| {
                                this.level = l;
                                cx.notify();
                            })
                            .ok();
                        })
                    },
                ),
            ));
        }
        for f in section.2 {
            if section.0 == "page" || has(f.0) {
                let control = self.control(f, &json, window, cx);
                settings = settings.child(row(f.1, control));
            }
        }

        let base = templates::get(&self.custom.base);
        let updatable = (base.is_user() && base.theme.is_some()).then(|| (base.id.clone(), base.name.clone()));
        let header = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().flex_1().text_size(px(17.)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(t.roast).child("Template Studio"))
            .child(
                crate::ui::button("studio-undo", "undo-2")
                    .when(self.undo.is_empty(), |d| d.opacity(0.4))
                    .tooltip(tooltip("Undo"))
                    .on_click(cx.listener(|this, _, window, cx| this.travel(true, window, cx))),
            )
            .child(
                crate::ui::button("studio-redo", "redo-2")
                    .when(self.redo.is_empty(), |d| d.opacity(0.4))
                    .tooltip(tooltip("Redo"))
                    .on_click(cx.listener(|this, _, window, cx| this.travel(false, window, cx))),
            )
            .child(
                btn("studio-start", "Start from…", false)
                    .tooltip(tooltip("Start from another template's whole look"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start_open = !this.start_open;
                        cx.notify();
                    })),
            );
        let start_list = self.start_open.then(|| {
            div()
                .id("studio-start-list")
                .max_h(px(240.))
                .overflow_y_scroll()
                .rounded(px(6.))
                .border_1()
                .border_color(t.border)
                .children(templates::list().into_iter().map(|tp| {
                    let id = tp.id.clone();
                    div()
                        .id(SharedString::from(format!("start-{id}")))
                        .px(px(8.))
                        .py(px(3.))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.hover))
                        .child(tp.name)
                        .on_click(cx.listener(move |this, _, window, cx| this.start_from(&id, window, cx)))
                }))
        });

        let pane = div()
            .w(px(400.))
            .flex_none()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(t.border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .px(px(16.))
                    .pt(px(12.))
                    .pb(px(8.))
                    .border_b_1()
                    .border_color(t.border)
                    .child(header)
                    .children(start_list)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .text_color(t.muted)
                            .child(icon("focus").size(px(13.)))
                            .child(format!("Selected: {picked} — click an element on the page to see its settings")),
                    )
                    .child(nav),
            )
            .child(div().id("studio-settings").flex_1().overflow_y_scroll().px(px(16.)).pb(px(12.)).child(settings))
            .when_some(self.error.clone(), |d, e| d.child(div().px(px(16.)).text_color(t.danger).child(e)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .px(px(16.))
                    .py(px(10.))
                    .border_t_1()
                    .border_color(t.border)
                    .child(
                        btn("studio-remove", "Remove", false)
                            .text_color(t.danger)
                            .tooltip(tooltip("Remove: go back to the template it started from"))
                            .on_click(cx.listener(|this, _, _, cx| this.remove(cx))),
                    )
                    .child(div().flex_1())
                    .when_some(updatable, |d, (id, name)| {
                        d.child(
                            btn("studio-update", &format!("Update “{name}”"), false)
                                .tooltip(tooltip("Update: give the template this look"))
                                .on_click(cx.listener(move |this, _, _, cx| this.update_template(id.clone(), cx))),
                        )
                    })
                    .child(
                        btn("studio-save", "Save as Template", false)
                            .on_click(cx.listener(|this, _, _, cx| cx.emit(StudioEvent::SaveAsTemplate(this.custom.clone())))),
                    )
                    .child(btn("studio-done", "Done", true).on_click(cx.listener(|_, _, _, cx| cx.emit(StudioEvent::Done)))),
            );

        // The pages, each click picking the element under it.
        let bounds = self.page_bounds.clone();
        bounds.borrow_mut().resize(self.pages.len(), Bounds::default());
        let pages = div()
            .id("studio-pages")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .bg(t.canvas)
            .flex()
            .flex_col()
            .items_center()
            .gap(px(18.))
            .py(px(20.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(checkbox(
                        "studio-sample",
                        self.sample,
                        {
                            let view = cx.entity().downgrade();
                            Rc::new(move |on, window, cx| {
                                view.update(cx, |this, cx| {
                                    this.sample = on;
                                    this.selection = None;
                                    this.draw(window, cx);
                                })
                                .ok();
                            })
                        },
                    ))
                    .child(div().text_color(t.muted).child("Sample text")),
            )
            .children(self.pages.iter().enumerate().map(|(i, p)| {
                let scale = PAGE_WIDTH / p.page.width_pt;
                let sel = self.selection.as_ref().filter(|(ix, _)| *ix == i).map(|(_, r)| r.clone());
                let b = bounds.clone();
                div()
                    .relative()
                    .flex_none()
                    .w(px(PAGE_WIDTH))
                    .h(px(p.page.height_pt * scale))
                    .bg(gpui::white())
                    .shadow_md()
                    .cursor_pointer()
                    .child(img(p.image.clone()).size_full().object_fit(ObjectFit::Fill))
                    .child(
                        canvas(move |bounds, _, _| {
                            if let Some(slot) = b.borrow_mut().get_mut(i) {
                                *slot = bounds;
                            }
                        }, |_, _, _, _| {})
                        .absolute()
                        .size_full(),
                    )
                    .when_some(sel, |d, r| {
                        d.child(
                            div()
                                .absolute()
                                .left(px(r.x * scale - 2.))
                                .top(px(r.y * scale - 2.))
                                .w(px(r.w * scale + 4.))
                                .h(px(r.h * scale + 4.))
                                .border_2()
                                .rounded(px(3.))
                                .border_color(t.accent),
                        )
                    })
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| this.click_page(i, e, cx)))
            }));

        div()
            .size_full()
            .flex()
            .font_family(UI_FONT)
            .text_size(px(13.))
            .text_color(t.ink)
            .bg(t.surface)
            .child(pane)
            .child(pages)
    }
}
