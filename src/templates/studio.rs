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
    Bounds, Context, Entity, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, RenderImage, ScrollHandle, SharedString,
    Subscription, Window, canvas, div, img, prelude::*, px,
};
use image::{Frame, ImageBuffer};
use render::templates::{self, Custom, Region, Template, Theme};
use render::{Engine, Page, Request};
use serde_json::Value;
use theme::{UI_FONT, theme};

use super::inspector::{self, Guide};
use super::widgets::{
    ColorEvent, ColorField, FontEvent, FontPicker, btn, checkbox, chips, heading, row, slider,
};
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
    Color {
        optional: bool,
    },
    Bool,
    Choice(&'static [(&'static str, &'static str)]),
    Bullet,
    Font,
}

/// A setting: its key in the theme ("headings.<key>" for the heading level shown, "bullets" for
/// every list level's), its label and control.
struct Field(&'static str, &'static str, Kind);

const ALIGNS: &[(&str, &str)] = &[("left", "Left"), ("center", "Center"), ("right", "Right")];
const CASES: &[(&str, &str)] = &[
    ("none", "As typed"),
    ("upper", "All caps"),
    ("smallcaps", "Small caps"),
];
const WEIGHTS: &[(&str, &str)] = &[
    ("regular", "Regular"),
    ("medium", "Medium"),
    ("bold", "Bold"),
];
const RULES: &[(&str, &str)] = &[("none", "None"), ("below", "Below"), ("above", "Above")];
const PAGE_NUMBERS: &[(&str, &str)] = &[
    ("none", "None"),
    ("1", "1"),
    ("page", "Page 1"),
    ("of", "1 of 9"),
    ("dash", "– 1 –"),
];
const QUOTES: &[(&str, &str)] = &[("bar", "Bar"), ("indent", "Indent"), ("box", "Box")];
const TABLES: &[(&str, &str)] = &[
    ("ruled", "Ruled"),
    ("grid", "Grid"),
    ("lines", "Lines"),
    ("minimal", "Minimal"),
];
const LABELS: &[(&str, &str)] = &[
    ("plain", "Plain"),
    ("bold", "Bold"),
    ("smallcaps", "Small caps"),
    ("accent", "Accent"),
];
const PAPERS: &[(&str, &str)] = &[("letter", "Letter"), ("a4", "A4")];
const ICONS: &[(&str, &str)] = &[
    ("none", "None"),
    ("peanut", "🥜"),
    ("§", "§"),
    ("❧", "❧"),
    ("◆", "◆"),
    ("▸", "▸"),
    ("★", "★"),
    ("✦", "✦"),
];
const NUMBERINGS: &[(&str, &str)] = &[
    ("none", "None"),
    ("1.1", "1.1"),
    ("I.1", "I.1"),
    ("I.A.1", "I.A.1"),
    ("A.1", "A.1"),
];

const MARGIN: Kind = Kind::Num(0.25, 3., 0.05, "in");

/// The sections, with their settings.
const SECTIONS: &[(&str, &str, &[Field])] = &[
    (
        "page",
        "Page",
        &[
            Field("paper", "Paper", Kind::Choice(PAPERS)),
            Field("marginTop", "Top margin", MARGIN),
            Field("marginBottom", "Bottom margin", MARGIN),
            Field("marginLeft", "Left margin", MARGIN),
            Field("marginRight", "Right margin", MARGIN),
            Field("columns", "Columns", Kind::Num(1., 3., 1., "")),
            Field("columnGap", "Column gap", Kind::Num(0., 1.5, 0.05, "in")),
        ],
    ),
    (
        "header",
        "Header & footer",
        &[
            Field("headerAlign", "Header alignment", Kind::Choice(ALIGNS)),
            Field("headerSize", "Header size", Kind::Num(6., 24., 0.5, "pt")),
            Field(
                "headerColor",
                "Header color",
                Kind::Color { optional: false },
            ),
            Field("headerItalic", "Header italic", Kind::Bool),
            Field("headerRule", "Rule under header", Kind::Bool),
            Field("pageNumbers", "Page numbers", Kind::Choice(PAGE_NUMBERS)),
            Field(
                "pageNumberAlign",
                "Page number alignment",
                Kind::Choice(ALIGNS),
            ),
        ],
    ),
    (
        "text",
        "Text",
        &[
            Field("bodyFont", "Body font", Kind::Font),
            Field("headingFont", "Heading font", Kind::Font),
            Field("monoFont", "Code font", Kind::Font),
            Field("fontSize", "Size", Kind::Num(6., 24., 0.5, "pt")),
            Field("textColor", "Color", Kind::Color { optional: false }),
            Field("accentColor", "Accent", Kind::Color { optional: false }),
            Field("lineSpacing", "Line spacing", Kind::Num(0.8, 3., 0.05, "×")),
            Field(
                "paragraphSpacing",
                "Paragraph spacing",
                Kind::Num(0., 48., 1., "pt"),
            ),
            Field(
                "firstLineIndent",
                "First-line indent",
                Kind::Num(0., 6., 0.25, "em"),
            ),
            Field("justify", "Justify", Kind::Bool),
            Field("hyphenate", "Hyphenate", Kind::Bool),
        ],
    ),
    (
        "title",
        "Title block",
        &[
            Field("titleSize", "Title size", Kind::Num(8., 96., 1., "pt")),
            Field("titleColor", "Title color", Kind::Color { optional: false }),
            Field("titleBold", "Title bold", Kind::Bool),
            Field("titleCase", "Title case", Kind::Choice(CASES)),
            Field("titleAlign", "Alignment", Kind::Choice(ALIGNS)),
            Field("titleRule", "Rule below", Kind::Bool),
            Field(
                "subtitleSize",
                "Subtitle size",
                Kind::Num(6., 72., 0.5, "pt"),
            ),
            Field(
                "subtitleColor",
                "Subtitle color",
                Kind::Color { optional: false },
            ),
            Field("subtitleItalic", "Subtitle italic", Kind::Bool),
            Field("bylineSize", "Byline size", Kind::Num(6., 36., 0.5, "pt")),
            Field(
                "bylineColor",
                "Byline color",
                Kind::Color { optional: false },
            ),
            Field("bylineCase", "Byline case", Kind::Choice(CASES)),
            Field(
                "titleSpaceBelow",
                "Space below",
                Kind::Num(0., 144., 1., "pt"),
            ),
        ],
    ),
    (
        "headings",
        "Headings",
        &[
            Field("headings.size", "Size", Kind::Num(6., 96., 0.5, "pt")),
            Field("headings.weight", "Weight", Kind::Choice(WEIGHTS)),
            Field("headings.italic", "Italic", Kind::Bool),
            Field("headings.color", "Color", Kind::Color { optional: false }),
            Field("headings.case", "Case", Kind::Choice(CASES)),
            Field("headings.align", "Alignment", Kind::Choice(ALIGNS)),
            Field(
                "headings.spaceAbove",
                "Space above",
                Kind::Num(0., 96., 1., "pt"),
            ),
            Field(
                "headings.spaceBelow",
                "Space below",
                Kind::Num(0., 96., 1., "pt"),
            ),
            Field("headings.rule", "Rule", Kind::Choice(RULES)),
            Field("headingNumbers", "Numbers", Kind::Choice(NUMBERINGS)),
            Field("headingIcon", "Icon", Kind::Choice(ICONS)),
            Field("chapterBreak", "Level 1 starts a page", Kind::Bool),
        ],
    ),
    (
        "lists",
        "Lists",
        &[
            Field("bullets", "Bullets", Kind::Bullet),
            Field(
                "bulletColor",
                "Bullet color",
                Kind::Color { optional: true },
            ),
            Field("listIndent", "Indent", Kind::Num(0., 6., 0.1, "em")),
        ],
    ),
    (
        "links",
        "Links & quotes",
        &[
            Field("linkColor", "Link color", Kind::Color { optional: true }),
            Field("linkUnderline", "Underline links", Kind::Bool),
            Field("quoteStyle", "Quote style", Kind::Choice(QUOTES)),
            Field("quoteColor", "Quote color", Kind::Color { optional: false }),
            Field("quoteItalic", "Quote italic", Kind::Bool),
        ],
    ),
    (
        "code",
        "Code",
        &[
            Field("codeFill", "Background", Kind::Color { optional: true }),
            Field("codeSize", "Size", Kind::Num(0.5, 1.5, 0.01, "em")),
            Field("codeRadius", "Corners", Kind::Num(0., 12., 0.5, "pt")),
        ],
    ),
    (
        "tables",
        "Tables",
        &[
            Field("tableStyle", "Style", Kind::Choice(TABLES)),
            Field(
                "tableRuleColor",
                "Rule color",
                Kind::Color { optional: false },
            ),
            Field("tableSize", "Text size", Kind::Num(0.5, 1.5, 0.01, "em")),
            Field(
                "tableHeaderFill",
                "Header fill",
                Kind::Color { optional: true },
            ),
            Field(
                "tableHeaderColor",
                "Header text",
                Kind::Color { optional: true },
            ),
            Field("tableHeaderBold", "Header bold", Kind::Bool),
            Field("tableStripeFill", "Stripes", Kind::Color { optional: true }),
        ],
    ),
    (
        "captions",
        "Captions & footnotes",
        &[
            Field("captionSize", "Caption size", Kind::Num(6., 36., 0.5, "pt")),
            Field(
                "captionColor",
                "Caption color",
                Kind::Color { optional: false },
            ),
            Field("captionItalic", "Caption italic", Kind::Bool),
            Field("captionLabel", "Label", Kind::Choice(LABELS)),
            Field("captionAlign", "Alignment", Kind::Choice(ALIGNS)),
            Field("tableCaptionTop", "Table captions on top", Kind::Bool),
            Field(
                "footnoteSize",
                "Footnote size",
                Kind::Num(5., 24., 0.5, "pt"),
            ),
        ],
    ),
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
            c.next().map_or(String::new(), |f| {
                f.to_uppercase().collect::<String>() + c.as_str()
            })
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

/// Three heading levels to edit (deeper ones are drawn as the last, so a copy of it changes
/// nothing). Bullets stay as they are: deeper list levels cycle back to the first.
fn filled(mut th: Theme) -> Theme {
    while !th.headings.is_empty() && th.headings.len() < 3 {
        th.headings.push(th.headings.last().unwrap().clone());
    }
    th
}

const MARGINS: [&str; 4] = ["/marginTop", "/marginBottom", "/marginLeft", "/marginRight"];

fn same_margins(th: &Theme) -> bool {
    [th.margin_bottom, th.margin_left, th.margin_right]
        .iter()
        .all(|&m| m == th.margin_top)
}

/// The other elements on a page the picked one shares its style with: a change shows on them
/// all. Heading levels past the theme's last are drawn as it.
fn peers<'a>(
    elements: &'a [Region],
    picked: &'a Region,
    headings: usize,
) -> impl Iterator<Item = &'a Region> + 'a {
    let last = if headings == 0 {
        u32::MAX
    } else {
        headings as u32
    };
    let level = move |r: &Region| {
        if r.kind == "heading" {
            r.level.min(last)
        } else {
            0
        }
    };
    elements.iter().filter(move |r| {
        r.kind == picked.kind && level(r) == level(picked) && !inspector::same_element(r, picked)
    })
}

struct PageView {
    page: Page,
    image: Arc<RenderImage>,
    regions: Vec<Region>,
    elements: Vec<Region>,
}

struct Drag {
    guide: Guide,
    origin: Pixels,
    value: f64,
    down: MouseDownEvent,
}

impl Guide {
    fn field(self) -> &'static Field {
        SECTIONS
            .iter()
            .flat_map(|s| s.2)
            .find(|f| f.0 == self.key)
            .unwrap()
    }

    fn adjust(self, value: f64, steps: f64) -> f64 {
        let Kind::Num(min, max, step, _) = self.field().2 else {
            unreachable!()
        };
        let value = value + steps * step;
        ((value.clamp(min, max) / step).round() * step * 100.).round() / 100.
    }

    fn label(self, value: f64) -> String {
        let Field(_, label, Kind::Num(_, _, _, unit)) = self.field() else {
            unreachable!()
        };
        format!("{label}: {value} {unit}")
    }
}

// Unlike a gallery thumbnail, the Studio sample exercises the styles even when the
// document doesn't contain an example.
const SAMPLE: &str = r#"---
title: Lorem Ipsum Dolor Sit Amet
subtitle: Consectetur adipiscing elit
author: Marcus Tullius
date: December 2026
header: Lorem Ipsum
---

[TOC]

# Lorem ipsum dolor

Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.[^1]

Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur, with **bold**, *italic*, `inline code` and [a link](https://example.com).

## Consectetur adipiscing

- Nemo enim ipsam voluptatem
- Quia voluptas sit aspernatur
  - Aut odit aut fugit
    - Sed quia consequuntur

1. Neque porro quisquam est
2. Qui dolorem ipsum quia dolor

> [!NOTE] Nota bene
> Nam libero tempore, cum soluta nobis est eligendi optio.

> Quis autem vel eum iure reprehenderit qui in ea voluptate velit esse quam nihil molestiae consequatur?

### Tempor incididunt

At vero eos et accusamus et iusto odio dignissimos ducimus (@tbl:sample).

| Lorem    | Ipsum | Dolor |
| :------- | :---: | ----: |
| Sit amet |  12   | 3,400 |
| Elit sed |   7   | 1,250 |

Table: Lorem ipsum dolor sit amet {#tbl:sample}

```python
def lorem(ipsum):
    return [dolor for dolor in ipsum if dolor.sit()]
```

$$ e^{i\pi} + 1 = 0 $$

[^1]: Lorem ipsum dolor sit amet, a footnote.
"#;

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
    focus: FocusHandle,
    scroll: ScrollHandle,
    page: usize,
    guide: Option<usize>,
    drag: Option<Drag>,
    undo: Vec<Theme>,
    redo: Vec<Theme>,
    last_edit: Option<(String, Instant)>,
    sample: bool,
    /// One margin for all four sides.
    linked: bool,
    /// The element under the pointer, by page.
    hovered: Option<(usize, Region)>,
    /// The page margins' guides are drawn.
    margin_guides: bool,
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
        let keep =
            existing.filter(|c| base == templates::CUSTOM_ID || templates::get(base).id == c.base);
        let mut custom = keep.unwrap_or_else(|| Custom::new(base));
        if custom.theme.is_none() {
            custom.theme = Some(templates::theme_of(&custom.template()));
            custom.style = Default::default();
        }
        custom.theme = custom.theme.map(filled);
        let error = super::write_custom(md.as_deref(), &mut custom).err();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = Self {
            md,
            markdown,
            base_dir,
            template: custom.template(),
            custom,
            section: "page",
            level: 0,
            selection: None,
            focus,
            scroll: ScrollHandle::new(),
            page: 0,
            guide: None,
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            sample: false,
            linked: false,
            hovered: None,
            margin_guides: true,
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
        this.linked = same_margins(this.theme());
        this.draw(window, cx);
        this
    }

    /// The document's own template.
    pub fn custom(&self) -> &Custom {
        &self.custom
    }

    pub(crate) fn saved_as(
        &mut self,
        md: PathBuf,
        markdown: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.base_dir = md.parent().map(std::path::Path::to_path_buf);
        self.md = Some(md);
        self.markdown = markdown;
        if !self.sample {
            self.draw(window, cx);
        }
    }

    fn theme(&self) -> &Theme {
        self.custom
            .theme
            .as_ref()
            .expect("Template Studio's custom has a theme")
    }

    // --- Drawing the pages ----------------------------------------------------------------

    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.in_flight {
            self.pending = true;
            return;
        }
        self.in_flight = true;
        let req = Request {
            markdown: if self.sample {
                SAMPLE.to_string()
            } else {
                self.markdown.clone()
            },
            base_dir: if self.sample {
                None
            } else {
                self.base_dir.clone()
            },
            bibliography: if self.sample {
                None
            } else {
                self.md.as_ref().map(|p| p.with_extension("bib"))
            },
            template: Some(templates::CUSTOM_ID.into()),
            custom: Some(self.custom.clone()),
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
                                let buffer =
                                    ImageBuffer::from_raw(w, h, bgra).expect("w*h*4 bytes");
                                let image = Arc::new(RenderImage::new([Frame::new(buffer)]));
                                let regions = templates::regions(&page);
                                let elements = inspector::elements(&regions);
                                PageView {
                                    page,
                                    image,
                                    regions,
                                    elements,
                                }
                            })
                            .collect::<Vec<_>>(),
                    )
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.in_flight = false;
                match result {
                    Ok(pages) => {
                        this.hovered = None;
                        let old = std::mem::replace(&mut this.pages, pages);
                        this.page = this.page.min(this.pages.len().saturating_sub(1));
                        if let Some((ix, r)) = this.selection.take() {
                            // Reflow can move a selected paragraph onto another page.
                            let found = |p: &PageView| {
                                p.elements
                                    .iter()
                                    .position(|v| inspector::same_element(v, &r))
                            };
                            let next =
                                this.pages
                                    .get(ix)
                                    .and_then(found)
                                    .map(|j| (ix, j))
                                    .or_else(|| {
                                        this.pages
                                            .iter()
                                            .enumerate()
                                            .find_map(|(i, p)| found(p).map(|j| (i, j)))
                                    });
                            if let Some((i, j)) = next {
                                this.page = i;
                                this.selection = Some((i, this.pages[i].elements[j].clone()));
                            }
                        }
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

    /// The element at `pos` on page `ix`.
    fn element_at(&self, ix: usize, pos: gpui::Point<Pixels>) -> Option<Region> {
        let b = self.page_bounds.borrow().get(ix).copied()?;
        let p = self.pages.get(ix)?;
        let scale = f32::from(b.size.width) / p.page.width_pt;
        let x = f32::from(pos.x - b.origin.x) / scale;
        let y = f32::from(pos.y - b.origin.y) / scale;
        templates::region_at(&p.regions, x, y)
            .and_then(|r| p.elements.iter().find(|v| inspector::same_element(v, r)))
            .cloned()
    }

    fn click_page(&mut self, ix: usize, e: &MouseDownEvent, cx: &mut Context<Self>) {
        if ix >= self.pages.len() {
            return;
        }
        let hit = self.element_at(ix, e.position);
        self.page = ix;
        self.select(hit, cx);
    }

    fn hover_page(&mut self, ix: usize, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            return;
        }
        let hovered = self.element_at(ix, e.position).map(|r| (ix, r));
        if hovered != self.hovered {
            self.hovered = hovered;
            cx.notify();
        }
    }

    fn show_sample(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        if on == self.sample {
            return;
        }
        self.sample = on;
        self.page = 0;
        self.scroll.scroll_to_item(0);
        self.select(None, cx);
        self.draw(window, cx);
    }

    fn toggle_margin_guides(&mut self, cx: &mut Context<Self>) {
        self.margin_guides = !self.margin_guides;
        // The guides are numbered afresh; a margin being dragged is dropped.
        self.guide = None;
        if self
            .drag
            .as_ref()
            .is_some_and(|d| d.guide.key.starts_with("margin"))
        {
            self.drag = None;
        }
        cx.notify();
    }

    fn select(&mut self, region: Option<Region>, cx: &mut Context<Self>) {
        self.guide = None;
        self.selection = region.map(|r| (self.page, r));
        if let Some((_, r)) = &self.selection {
            self.section = section_for(&r.kind);
            if r.kind == "heading" {
                self.level = (r.level as usize).clamp(1, self.theme().headings.len()) - 1;
            }
        }
        cx.notify();
    }

    fn guides(&self, i: usize, reads: Option<&[String]>) -> Vec<Guide> {
        let p = &self.pages[i];
        let selected = self
            .selection
            .as_ref()
            .filter(|(ix, _)| *ix == i)
            .map(|(_, r)| r);
        let mut guides = inspector::guides(
            self.theme(),
            reads,
            p.page.width_pt,
            p.page.height_pt,
            &p.regions,
            selected,
        );
        if !self.margin_guides {
            guides.retain(|g| !g.key.starts_with("margin"));
        }
        guides
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        if key == "escape" {
            if self.drag.take().is_none() {
                self.select(None, cx);
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let Some(page) = self.pages.get(self.page) else {
            return;
        };
        if self.drag.is_some() {
            return;
        }
        if key == "tab" || self.guide.is_some() {
            let guides = self.guides(
                self.page,
                templates::studio_reads(&self.template).as_deref(),
            );
            let i = self.guide.unwrap_or(0);
            if key == "tab" {
                let n = guides.len() + 1;
                let at = self.guide.map_or(0, |i| i + 1);
                self.guide =
                    ((at + if e.keystroke.modifiers.shift {
                        n - 1
                    } else {
                        1
                    }) % n)
                        .checked_sub(1);
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if let Some(g) = guides.get(i) {
                let by = match key {
                    "up" | "right" => 1.,
                    "down" | "left" => -1.,
                    "home" => f64::NEG_INFINITY,
                    "end" => f64::INFINITY,
                    _ => return,
                };
                if g.key.starts_with("margin") {
                    self.linked = false;
                }
                self.set(
                    pointer(g.key, g.level),
                    g.adjust(g.value, by).into(),
                    window,
                    cx,
                );
                cx.stop_propagation();
                return;
            }
        }
        let elements = &page.elements;
        let at = self
            .selection
            .as_ref()
            .and_then(|(_, r)| elements.iter().position(|v| v == r));
        let n = elements.len();
        let (mut page, mut ix) = (self.page, at.unwrap_or(0));
        match key {
            "home" => ix = 0,
            "end" => ix = n.saturating_sub(1),
            "up" | "left" => {
                if at == Some(0) {
                    page = (page + self.pages.len() - 1) % self.pages.len();
                }
                ix = at
                    .and_then(|i| i.checked_sub(1))
                    .unwrap_or_else(|| self.pages[page].elements.len().saturating_sub(1));
            }
            "down" | "right" => {
                if at.is_some_and(|i| i + 1 == n) || n == 0 {
                    page = (page + 1) % self.pages.len();
                    ix = 0;
                } else if at.is_some() {
                    ix += 1;
                }
            }
            "enter" | "space" => {}
            _ => return,
        }
        self.page = page;
        self.scroll.scroll_to_item(page + 1);
        self.select(self.pages[page].elements.get(ix).cloned(), cx);
        cx.stop_propagation();
    }

    fn move_guide(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.drag else { return };
        let Some(p) = self.pages.get(self.page) else {
            return;
        };
        let g = drag.guide;
        let pos = if g.vertical {
            e.position.x
        } else {
            e.position.y
        };
        let v = g.adjust(
            g.dragged(f32::from(pos - drag.origin), PAGE_WIDTH / p.page.width_pt),
            0.,
        );
        if v != drag.value {
            drag.value = v;
            cx.notify();
        }
    }

    fn finish_guide(&mut self, _: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else { return };
        let g = drag.guide;
        if drag.value == g.value {
            self.click_page(self.page, &drag.down, cx);
        } else {
            // A drag, however long, is a single edit. Esc drops the preview without writing.
            self.last_edit = None;
            if g.key.starts_with("margin") {
                self.linked = false;
            }
            self.set(pointer(g.key, g.level), drag.value.into(), window, cx);
            self.last_edit = None;
        }
        cx.notify();
    }

    fn handle(
        &self,
        i: usize,
        j: usize,
        g: Guide,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme();
        let active = self.page == i && self.guide == Some(j);
        let value = if active {
            self.drag.as_ref().map_or(g.value, |d| d.value)
        } else {
            g.value
        };
        let pos = px(g.position(value) * scale - 4.);
        let start = px(g.start * scale);
        let len = px(g.length * scale);
        let name = SharedString::from(format!("guide-{i}-{j}"));
        // The space a spacing guide sets, from its element's edge to the guide.
        let band = (!g.key.starts_with("margin")).then(|| {
            let (a, b) = (g.position(0.), g.position(value));
            div()
                .absolute()
                .left(start)
                .top(px(a.min(b) * scale))
                .w(len)
                .h(px((a - b).abs() * scale))
                .bg(t.accent.opacity(0.1))
                .border_l_1()
                .border_r_1()
                .border_dashed()
                .border_color(t.accent)
        });
        let handle = div()
            .id(name.clone())
            .group(name.clone())
            .absolute()
            .when(g.vertical, |d| {
                d.left(pos).top(start).w(px(9.)).h(len).cursor_col_resize()
            })
            .when(!g.vertical, |d| {
                d.left(start).top(pos).w(len).h(px(9.)).cursor_row_resize()
            })
            .child(
                div()
                    .absolute()
                    .border_dashed()
                    .border_color(if active {
                        t.accent
                    } else {
                        t.muted.opacity(0.6)
                    })
                    .when(g.vertical, |d| d.left(px(4.)).h_full().border_l_1())
                    .when(!g.vertical, |d| d.top(px(4.)).w_full().border_t_1()),
            )
            // Its measurement shows while it's hovered, picked or dragged.
            .child(
                div()
                    .absolute()
                    .top(px(6.))
                    .left(px(6.))
                    .bg(t.surface)
                    .px(px(4.))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(t.accent)
                    .text_color(t.ink)
                    .text_size(px(11.))
                    .whitespace_nowrap()
                    .when(!active, |d| {
                        d.opacity(0.).group_hover(name.clone(), |s| s.opacity(1.))
                    })
                    .child(g.label(value)),
            )
            .tooltip(tooltip(format!(
                "{}. Drag or use arrow keys; Escape cancels a drag.",
                g.label(value)
            )))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    this.page = i;
                    this.guide = Some(j);
                    this.drag = Some(Drag {
                        guide: g,
                        value: g.value,
                        origin: if g.vertical {
                            e.position.x
                        } else {
                            e.position.y
                        },
                        down: e.clone(),
                    });
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        div().absolute().inset_0().children(band).child(handle)
    }

    // --- Changing the theme ---------------------------------------------------------------

    /// Applies `th` (tidied), saves it and draws the pages again; Err (shown) when it's wrong.
    fn apply(&mut self, mut th: Theme, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Err(e) = th.check() {
            self.error = Some(e);
            cx.notify();
            return false;
        }
        self.level = self.level.min(th.headings.len().saturating_sub(1));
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
        self.set_all(ptr.clone(), vec![(ptr, v)], window, cx);
    }

    /// Sets the settings at each pointer, as one undo step with the edits to `key` just before.
    fn set_all(
        &mut self,
        key: String,
        edits: Vec<(String, Value)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.theme().clone();
        let mut json = serde_json::to_value(&before).unwrap_or_default();
        let mut changed = false;
        for (ptr, v) in edits {
            let Some(slot) = json.pointer_mut(&ptr) else {
                return;
            };
            changed |= *slot != v;
            *slot = v;
        }
        if !changed {
            return;
        }
        let Ok(th) = serde_json::from_value::<Theme>(json) else {
            return;
        };
        let ptr = key;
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
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(th) = from.pop() else { return };
        to.push(current);
        self.last_edit = None;
        self.apply(th, window, cx);
    }

    fn start_from(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.start_open = false;
        self.guide = None;
        self.selection = None;
        self.last_edit = None;
        let t = templates::get(id);
        let th = filled(templates::theme_of(&t));
        // Changing the Typst drawing cannot be undone by restoring just the theme.
        if t.id != self.custom.base && (t.studio.is_some() || self.template.studio.is_some()) {
            let answer = window.prompt(
                gpui::PromptLevel::Warning,
                &format!("Replace this document's design with “{}”?", t.name),
                Some("This changes the template's drawing and clears Template Studio's undo history."),
                &["Replace", "Cancel"],
                cx,
            );
            cx.spawn_in(window, async move |this, cx| {
                if answer.await == Ok(0) {
                    this.update_in(cx, |this, window, cx| {
                        this.custom.base = t.id.clone();
                        this.template = t;
                        this.undo.clear();
                        this.redo.clear();
                        this.linked = same_margins(&th);
                        this.apply(th, window, cx);
                    })
                    .ok();
                }
            })
            .detach();
            cx.notify();
            return;
        }
        self.undo.push(self.theme().clone());
        self.redo.clear();
        self.linked = same_margins(&th);
        self.apply(th, window, cx);
    }

    /// Links or unlinks the margins; linking gives all four the top one.
    fn toggle_linked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.linked = !self.linked;
        if self.linked {
            let top = Value::from(self.theme().margin_top);
            self.set_all(
                "margins".into(),
                MARGINS
                    .iter()
                    .map(|p| (p.to_string(), top.clone()))
                    .collect(),
                window,
                cx,
            );
        }
        cx.notify();
    }

    /// The margins: one slider for all four while linked, and the link to switch.
    fn margins(
        &mut self,
        fields: &[&'static Field],
        json: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let t = theme();
        // A template that draws itself may read only some margins: those are set one by one.
        let all = fields.len() == 4;
        let linked = self.linked && all;
        let mut d = div().flex().flex_col();
        if all {
            d = d.child(row(
                "Margins",
                btn(
                    "studio-link-margins",
                    if linked { "All sides" } else { "Each side" },
                    false,
                )
                .when(linked, |d| d.bg(t.active).border_color(t.accent))
                .tooltip(tooltip(if linked {
                    "Unlink Margins: set each margin on its own"
                } else {
                    "Link Margins: use one margin for all four sides"
                }))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_linked(window, cx))),
            ));
        }
        if linked {
            let Kind::Num(min, max, step, unit) = MARGIN else {
                unreachable!()
            };
            let view = cx.entity().downgrade();
            return d.child(row(
                "All sides",
                slider(
                    "margins-all",
                    self.theme().margin_top,
                    (min, max, step),
                    unit,
                    Rc::new(move |v, window, cx| {
                        view.update(cx, |this, cx| {
                            let v = Value::from(v);
                            this.set_all(
                                "margins".into(),
                                MARGINS.iter().map(|p| (p.to_string(), v.clone())).collect(),
                                window,
                                cx,
                            )
                        })
                        .ok();
                    }),
                    window,
                    cx,
                ),
            ));
        }
        for f in fields {
            let control = self.control(f, json, window, cx);
            d = d.child(row(f.1, control));
        }
        d
    }

    /// A bullet for each list level, each but a lone one removable, and Add a level.
    fn bullets(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let t = theme();
        let bullets = self.theme().bullets.clone();
        let n = bullets.len();
        let edit = |this: &mut Self,
                    f: &dyn Fn(&mut Vec<String>),
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            let mut b = this.theme().bullets.clone();
            f(&mut b);
            this.set("/bullets".into(), Value::from(b), window, cx);
        };
        let mut d = div().flex().flex_col().child(
            div()
                .text_size(px(12.))
                .text_color(t.muted)
                .child("Deeper levels cycle back to the first."),
        );
        for (i, current) in bullets.iter().enumerate() {
            let view = cx.entity().downgrade();
            let control = chips(
                &format!("/bullets/{i}"),
                super::widgets::plain(templates::BULLETS),
                current,
                Rc::new(move |v, window, cx| {
                    view.update(cx, |this, cx| {
                        this.set(format!("/bullets/{i}"), Value::String(v.into()), window, cx)
                    })
                    .ok();
                }),
            );
            let remove = (n > 1).then(|| {
                div()
                    .id(SharedString::from(format!("bullet-remove-{i}")))
                    .flex_none()
                    .p(px(3.))
                    .rounded(px(5.))
                    .text_color(t.muted)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover).text_color(t.danger))
                    .child(icon("x").size(px(13.)))
                    .tooltip(tooltip("Remove Level"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        edit(
                            this,
                            &|b| {
                                b.remove(i);
                            },
                            window,
                            cx,
                        )
                    }))
            });
            d = d.child(row(
                &format!("Level {}", i + 1),
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().flex_1().min_w_0().child(control))
                    .children(remove),
            ));
        }
        if n < 6 {
            d = d.child(
                div().pt(px(4.)).child(
                    btn("bullet-add", "Add a level", false)
                        .tooltip(tooltip(
                            "Add Level: set the bullet for one more nesting level",
                        ))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            edit(
                                this,
                                &|b| b.push(b.last().cloned().unwrap_or("•".into())),
                                window,
                                cx,
                            )
                        })),
                ),
            );
        }
        d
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
            let v = json
                .pointer(ptr)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            f.update(cx, |f, cx| f.set(&v, "", cx));
        }
    }

    // --- Controls -------------------------------------------------------------------------

    fn font(
        &mut self,
        key: &'static str,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<FontPicker> {
        if let Some(p) = self.fonts.get(key) {
            return p.clone();
        }
        let p = cx.new(|cx| FontPicker::new(value, value, cx));
        self._subs.push(
            cx.subscribe_in(&p, window, move |this, _, e: &FontEvent, window, cx| {
                let FontEvent::Picked(v) = e;
                // Every font of a theme needs a name: "the template's" keeps it.
                if !v.is_empty() {
                    this.set(format!("/{key}"), Value::String(v.clone()), window, cx);
                }
            }),
        );
        self.fonts.insert(key, p.clone());
        p
    }

    fn color(
        &mut self,
        ptr: &str,
        value: &str,
        optional: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ColorField> {
        if let Some(f) = self.colors.get(ptr) {
            return f.clone();
        }
        // What no color shows: the text's for a color, nothing for a fill.
        let none = optional.then_some(if ptr.ends_with("Fill") {
            "None"
        } else {
            "Text's"
        });
        let f = cx.new(|cx| ColorField::new(value, "", cx).clearable(none));
        let p = ptr.to_string();
        self._subs.push(
            cx.subscribe_in(&f, window, move |this, _, e: &ColorEvent, window, cx| {
                let ColorEvent::Changed(v) = e;
                if optional || !v.is_empty() {
                    this.set(p.clone(), Value::String(v.clone()), window, cx);
                }
            }),
        );
        self.colors.insert(ptr.to_string(), f.clone());
        f
    }

    fn control(
        &mut self,
        f: &Field,
        json: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let ptr = pointer(f.0, self.level);
        let value = json.pointer(&ptr).cloned().unwrap_or(Value::Null);
        let view = cx.entity().downgrade();
        let setter = {
            let ptr = ptr.clone();
            move |v: Value, window: &mut Window, cx: &mut gpui::App| {
                view.update(cx, |this, cx| this.set(ptr.clone(), v, window, cx))
                    .ok();
            }
        };
        match f.2 {
            Kind::Num(min, max, step, unit) => {
                let int = f.0 == "columns";
                slider(
                    &ptr,
                    value.as_f64().unwrap_or(min),
                    (min, max, step),
                    unit,
                    Rc::new(move |v, w, cx| {
                        setter(
                            if int {
                                Value::from(v as i64)
                            } else {
                                Value::from(v)
                            },
                            w,
                            cx,
                        )
                    }),
                    window,
                    cx,
                )
                .into_any_element()
            }
            Kind::Bool => checkbox(
                &ptr,
                value.as_bool().unwrap_or(false),
                Rc::new(move |on, w, cx| setter(Value::Bool(on), w, cx)),
            )
            .into_any_element(),
            Kind::Choice(opts) => chips(
                &ptr,
                opts.iter()
                    .map(|(v, l)| (v.to_string(), l.to_string()))
                    .collect(),
                value.as_str().unwrap_or_default(),
                Rc::new(move |v, w, cx| setter(Value::String(v.into()), w, cx)),
            )
            .into_any_element(),
            Kind::Bullet => self.bullets(cx).into_any_element(),
            Kind::Color { optional } => self
                .color(
                    &ptr,
                    value.as_str().unwrap_or_default(),
                    optional,
                    window,
                    cx,
                )
                .into_any_element(),
            Kind::Font => self
                .font(f.0, value.as_str().unwrap_or_default(), window, cx)
                .into_any_element(),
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
        let has = |key: &str| inspector::reads(reads.as_deref(), key);
        let shown: Vec<&(&str, &str, &[Field])> = SECTIONS
            .iter()
            .filter(|s| s.0 == "page" || s.2.iter().any(|f| has(f.0)))
            .collect();
        if !shown.iter().any(|s| s.0 == self.section) {
            self.section = "page";
        }
        let section = *SECTIONS.iter().find(|s| s.0 == self.section).unwrap();

        let nav = div()
            .flex()
            .flex_wrap()
            .gap(px(4.))
            .children(shown.iter().map(|&&(id, label, _)| {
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
                        this.select(None, cx);
                        cx.notify();
                    }))
            }));
        let picked = self
            .selection
            .as_ref()
            .map_or("Whole document".to_string(), |(_, r)| region_label(r));
        let mut settings = div().flex().flex_col().child(heading(section.1));
        if section.0 == "headings" {
            let level = self.level;
            settings = settings.child(row(
                "Level",
                chips(
                    "heading-level",
                    (1..=self.theme().headings.len())
                        .map(|l| (l.to_string(), format!("Heading {l}")))
                        .collect(),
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
        let margins: Vec<&'static Field> = section
            .2
            .iter()
            .filter(|f| f.0.starts_with("margin") && has(f.0))
            .collect();
        for f in section.2 {
            if !has(f.0) {
                continue;
            }
            if f.0.starts_with("margin") {
                // All of them at the first.
                if std::ptr::eq(f, margins[0]) {
                    let m = self.margins(&margins, &json, window, cx);
                    settings = settings.child(m);
                }
            } else if let Kind::Bullet = f.2 {
                let b = self.bullets(cx);
                settings = settings.child(b);
            } else {
                let control = self.control(f, &json, window, cx);
                settings = settings.child(row(f.1, control));
            }
        }

        let base = templates::get(&self.custom.base);
        let updatable =
            (base.is_user() && base.theme.is_some()).then(|| (base.id.clone(), base.name.clone()));
        let header = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                crate::ui::button("studio-close", "x")
                    .tooltip(tooltip("Close Template Studio"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(StudioEvent::Done))),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(17.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(t.roast)
                    .child("Template Studio"),
            )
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
        let start_list =
            self.start_open.then(|| {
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
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.start_from(&id, window, cx)
                            }))
                    }))
            });

        let pane = div()
            .w(px(400.))
            .flex_none()
            .flex()
            .flex_col()
            .border_l_1()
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
                    .when(reads.is_some(), |d| {
                        d.child(div().text_size(px(12.)).text_color(t.muted).child(format!(
                            "{} draws its own artwork; here are the settings it reads.",
                            base.name
                        )))
                    })
                    .children(start_list)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .text_color(t.muted)
                            .child(icon("focus").size(px(13.)))
                            .child(format!("{picked} — click the page to select an element")),
                    )
                    .child(nav),
            )
            .child(
                div()
                    .id("studio-settings")
                    .flex_1()
                    .overflow_y_scroll()
                    .px(px(16.))
                    .pb(px(12.))
                    .child(settings),
            )
            .when_some(self.error.clone(), |d, e| {
                d.child(div().px(px(16.)).text_color(t.danger).child(e))
            })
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
                        btn("studio-remove", "Reset to Template", false)
                            .text_color(t.danger)
                            .tooltip(tooltip(
                                "Reset to Template: drop these changes and go back to the template's look",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| this.remove(cx))),
                    )
                    .child(div().flex_1())
                    .when_some(updatable, |d, (id, name)| {
                        d.child(
                            btn("studio-update", &format!("Update “{name}”"), false)
                                .tooltip(tooltip("Update: give the template this look"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.update_template(id.clone(), cx)
                                })),
                        )
                    })
                    .child(
                        btn("studio-save", "Save as Template", false).on_click(cx.listener(
                            |this, _, _, cx| {
                                cx.emit(StudioEvent::SaveAsTemplate(this.custom.clone()))
                            },
                        )),
                    )
                    .child(
                        btn("studio-done", "Done", true)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(StudioEvent::Done))),
                    ),
            );

        // The pages, each click picking the element under it.
        let bounds = self.page_bounds.clone();
        bounds
            .borrow_mut()
            .resize(self.pages.len(), Bounds::default());
        let pages = div()
            .id("studio-pages")
            .track_focus(&self.focus)
            .track_scroll(&self.scroll)
            .on_key_down(cx.listener(Self::key))
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .bg(t.canvas)
            .flex()
            .flex_col()
            .items_center()
            .gap(px(18.))
            .py(px(20.))
            .child({
                let pressed = |d: gpui::Stateful<gpui::Div>, on: bool| {
                    d.when(on, |d| d.bg(t.active).border_color(t.accent).text_color(t.roast))
                };
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .w(px(PAGE_WIDTH))
                    .child(
                        div()
                            .w_full()
                            .text_size(px(12.))
                            .text_color(t.muted)
                            .child("Click anything on the page to inspect its style. Drag a guide to change spacing; Escape cancels."),
                    )
                    .child(
                        pressed(btn("studio-doc", "Your document", false), !self.sample)
                            .tooltip(tooltip("Your Document: preview the template on this document"))
                            .on_click(cx.listener(|this, _, w, cx| this.show_sample(false, w, cx))),
                    )
                    .child(
                        pressed(btn("studio-sample", "Sample text", false), self.sample)
                            .tooltip(tooltip(
                                "Sample Text: preview the template on placeholder text with one of everything",
                            ))
                            .on_click(cx.listener(|this, _, w, cx| this.show_sample(true, w, cx))),
                    )
                    .child(
                        pressed(btn("studio-guides", "Margin guides", false), self.margin_guides)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_margin_guides(cx))),
                    )
                    .child(
                        crate::ui::Disable::disabled(
                            btn("studio-clear", "Clear selection", false),
                            self.selection.is_none(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.selection.is_some() {
                                this.select(None, cx)
                            }
                        })),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.muted)
                            .child("Tab: guides · Arrow keys: inspect or adjust"),
                    )
            })
            .children(self.pages.iter().enumerate().map(|(i, p)| {
                let scale = PAGE_WIDTH / p.page.width_pt;
                let sel = self
                    .selection
                    .as_ref()
                    .filter(|(ix, _)| *ix == i)
                    .map(|(_, r)| r.clone());
                let hovered = self
                    .hovered
                    .as_ref()
                    .filter(|(ix, _)| *ix == i)
                    .map(|(_, r)| r.clone());
                let box_at = |r: &Region, pad: f32| {
                    div()
                        .absolute()
                        .left(px(r.x * scale - pad))
                        .top(px(r.y * scale - pad))
                        .w(px(r.w * scale + 2. * pad))
                        .h(px(r.h * scale + 2. * pad))
                };
                // The label goes on what's hovered, else on what's picked.
                let labelled = hovered.clone().or_else(|| sel.clone()).map(|r| {
                    let hovering = sel.as_ref().is_none_or(|s| !inspector::same_element(s, &r));
                    let inside = r.y * scale < 25.;
                    box_at(&r, 0.)
                        .when(hovering, |d| {
                            d.border_1().border_dashed().border_color(t.accent).bg(t.accent.opacity(0.08))
                        })
                        .child(
                            div()
                                .absolute()
                                .left(px(-1.))
                                .when(inside, |d| d.top_0())
                                .when(!inside, |d| d.bottom(px(r.h * scale + 3.)))
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(3.))
                                .border_1()
                                .border_color(t.accent)
                                .bg(t.surface)
                                .text_color(t.ink)
                                .text_size(px(11.))
                                .whitespace_nowrap()
                                .child(region_label(&r)),
                        )
                });
                let peer_boxes: Vec<_> = self
                    .selection
                    .as_ref()
                    .map(|(_, picked)| {
                        peers(&p.elements, picked, self.theme().headings.len())
                            .map(|r| {
                                box_at(r, 0.)
                                    .border_1()
                                    .border_color(t.accent.opacity(0.35))
                                    .bg(t.accent.opacity(0.04))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let b = bounds.clone();
                div()
                    .id(("studio-page", i))
                    .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                        this.hover_page(i, e, cx)
                    }))
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        if !on && this.hovered.as_ref().is_some_and(|(ix, _)| *ix == i) {
                            this.hovered = None;
                            cx.notify();
                        }
                    }))
                    .relative()
                    .flex_none()
                    .w(px(PAGE_WIDTH))
                    .h(px(p.page.height_pt * scale))
                    .bg(gpui::white())
                    .shadow_md()
                    .cursor_pointer()
                    .child(img(p.image.clone()).size_full().object_fit(ObjectFit::Fill))
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                if let Some(slot) = b.borrow_mut().get_mut(i) {
                                    *slot = bounds;
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .children(peer_boxes)
                    .when_some(sel, |d, r| {
                        d.child(
                            box_at(&r, 2.)
                                .border_2()
                                .rounded(px(3.))
                                .border_color(t.accent)
                                .bg(t.accent.opacity(0.05)),
                        )
                    })
                    .children(labelled)
                    .children(
                        self.guides(i, reads.as_deref())
                            .into_iter()
                            .enumerate()
                            .map(|(j, g)| self.handle(i, j, g, scale, cx)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                            this.focus.focus(window, cx);
                            this.click_page(i, e, cx);
                        }),
                    )
            }));

        div()
            .size_full()
            .flex()
            .font_family(UI_FONT)
            .text_size(px(13.))
            .text_color(t.ink)
            .bg(t.surface)
            .on_mouse_move(cx.listener(Self::move_guide))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::finish_guide))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::finish_guide))
            .child(pages)
            .child(pane)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peers_share_the_kind_and_level_drawn() {
        let r = |kind: &str, level, line| Region {
            kind: kind.into(),
            level,
            line,
            x: 0.,
            y: 0.,
            w: 1.,
            h: 1.,
        };
        let els = [
            r("heading", 2, 1),
            r("heading", 2, 5),
            r("heading", 4, 9),
            r("text", 0, 2),
        ];
        let lines = |picked: &Region, n| peers(&els, picked, n).map(|p| p.line).collect::<Vec<_>>();
        // Levels past the theme's last are drawn as it.
        assert_eq!(lines(&els[0], 3), [5]);
        assert_eq!(lines(&els[0], 2), [5, 9]);
        assert_eq!(lines(&els[3], 3), Vec::<u32>::new());
    }
}
