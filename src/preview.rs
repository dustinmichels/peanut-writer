//! The preview: Typst pages, compiled in-process on a background thread and
//! rasterized only when a page's content (or the needed pixel density) changes.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use gpui::{
    ClickEvent, Context, EventEmitter, ObjectFit, Pixels, RenderImage, ScrollHandle, Window, div,
    img, point, prelude::*, px,
};
use image::{Frame, ImageBuffer};
use render::{Engine, LinkTarget, OutlineEntry, Page, Request};
use theme::theme;

const PAD_TOP: f32 = 26.;
const PAGE_GAP: f32 = 18.;
const SIDE: f32 = 28.;

#[derive(Clone, Copy, PartialEq)]
pub enum Zoom {
    Fit,
    Scale(f32),
}

pub enum PreviewEvent {
    /// The user scrolled the pages to this fractional 0-based source line.
    Scrolled(f32),
    /// The user clicked a page where this 0-based source line is drawn.
    Clicked(usize),
    /// A compile finished.
    Updated,
}

struct PageView {
    page: Page,
    image: Option<Arc<RenderImage>>,
}

pub struct Preview {
    engine: Arc<Mutex<Engine>>,
    pages: Vec<PageView>,
    /// Pixels per pt of the current rasters.
    density: f32,
    scroll: ScrollHandle,
    pub zoom: Zoom,
    in_flight: bool,
    pending: Option<Request>,
    last_request: Option<Request>,
    pub rendering: bool,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    pub outline: Vec<OutlineEntry>,
    pub template: String,
    /// The offset we set programmatically, so it isn't echoed back as a user scroll.
    synced_offset: Option<Pixels>,
    last_offset: Pixels,
    retired: Vec<Arc<RenderImage>>,
}

impl EventEmitter<PreviewEvent> for Preview {}

impl Preview {
    pub fn new() -> Self {
        Self {
            engine: Arc::new(Mutex::new(Engine::new())),
            pages: Vec::new(),
            density: 0.,
            scroll: ScrollHandle::new(),
            zoom: Zoom::Fit,
            in_flight: false,
            pending: None,
            last_request: None,
            rendering: false,
            error: None,
            warnings: Vec::new(),
            outline: Vec::new(),
            template: "classic".into(),
            synced_offset: None,
            last_offset: px(0.),
            retired: Vec::new(),
        }
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn engine(&self) -> Arc<Mutex<Engine>> {
        self.engine.clone()
    }

    /// Typesets a document. While a compile runs, only the newest request waits.
    pub fn update(&mut self, req: Request, window: &mut Window, cx: &mut Context<Self>) {
        self.rendering = true;
        if self.in_flight {
            self.pending = Some(req);
        } else {
            self.start(req, window, cx);
        }
        cx.notify();
    }

    fn start(&mut self, req: Request, window: &mut Window, cx: &mut Context<Self>) {
        self.in_flight = true;
        let engine = self.engine.clone();
        let density = self.wanted_density(window);
        let have: HashMap<u64, Arc<RenderImage>> = if density == self.density {
            self.pages
                .iter()
                .filter_map(|p| Some((p.page.key, p.image.clone()?)))
                .collect()
        } else {
            HashMap::new()
        };
        self.last_request = Some(req.clone());
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let out = engine.lock().unwrap().compile(&req)?;
                    let images: Vec<Option<Arc<RenderImage>>> = out
                        .pages
                        .iter()
                        .map(|p| {
                            have.get(&p.key)
                                .cloned()
                                .or_else(|| Some(raster(p, density)))
                        })
                        .collect();
                    Ok::<_, String>((out, images))
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.in_flight = false;
                match result {
                    Ok((out, images)) => {
                        this.error = None;
                        this.warnings = out.warnings;
                        // A malformed Name.bib doesn't stop the preview; it's a note instead.
                        if let Some(e) = out.bib_error {
                            this.warnings.insert(0, format!("References: {e}"));
                        }
                        this.outline = out.outline;
                        this.template = out.template;
                        let old = std::mem::take(&mut this.pages);
                        this.density = density;
                        this.pages = out
                            .pages
                            .into_iter()
                            .zip(images)
                            .map(|(page, image)| PageView { page, image })
                            .collect();
                        let live: std::collections::HashSet<_> = this
                            .pages
                            .iter()
                            .filter_map(|p| p.image.as_ref().map(|i| i.id))
                            .collect();
                        this.retired.extend(
                            old.into_iter()
                                .filter_map(|p| p.image)
                                .filter(|i| !live.contains(&i.id)),
                        );
                    }
                    Err(e) => this.error = Some(e),
                }
                // Free GPU textures of pages no longer shown, a frame later so none is mid-paint.
                let retired = std::mem::take(&mut this.retired);
                window.on_next_frame(move |window, _| {
                    for image in retired {
                        window.drop_image(image).ok();
                    }
                });
                match this.pending.take() {
                    Some(next) => this.start(next, window, cx),
                    None => this.rendering = false,
                }
                cx.emit(PreviewEvent::Updated);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Screen pixels per pt of the page at this zoom.
    fn scale(&self) -> f32 {
        match self.zoom {
            Zoom::Scale(s) => s,
            Zoom::Fit => {
                let width = f32::from(self.scroll.bounds().size.width);
                let page_w = self.pages.first().map_or(595., |p| p.page.width_pt);
                if width <= 0. {
                    1.
                } else {
                    ((width - 2. * SIDE) / page_w).clamp(0.3, 4.)
                }
            }
        }
    }

    /// Raster pixels per pt: screen scale times the display's, in steps so resizing doesn't re-rasterize constantly.
    fn wanted_density(&self, window: &Window) -> f32 {
        let d = self.scale() * window.scale_factor();
        (d * 4.).ceil() / 4.
    }

    pub fn zoom_label(&self) -> String {
        match self.zoom {
            Zoom::Fit => "Fit".into(),
            Zoom::Scale(s) => format!("{}%", (s * 100.).round()),
        }
    }

    pub fn zoom_by(&mut self, step: f32, cx: &mut Context<Self>) {
        let s = (self.scale() * step).clamp(0.3, 4.);
        self.zoom = Zoom::Scale(s);
        cx.notify();
    }

    pub fn zoom_fit(&mut self, cx: &mut Context<Self>) {
        self.zoom = Zoom::Fit;
        cx.notify();
    }

    /// Scroll anchors: (0-based source line, y in the scrolled content), increasing in both.
    fn anchors(&self) -> Vec<(f32, f32)> {
        let scale = self.scale();
        let mut out: Vec<(f32, f32)> = vec![(0., 0.)];
        let mut top = PAD_TOP;
        for p in &self.pages {
            for &(line, y) in &p.page.marks {
                let line = line.saturating_sub(1) as f32;
                let y = top + y * scale;
                if out.last().is_none_or(|&(l, py)| line > l && y >= py) {
                    out.push((line, y));
                }
            }
            top += p.page.height_pt * scale + PAGE_GAP;
        }
        out
    }

    /// Scrolls so `line` (fractional, 0-based) is at the top, without echoing a scroll event.
    pub fn scroll_to_line(&mut self, line: f32, cx: &mut Context<Self>) {
        let y = interpolate(&self.anchors(), line, false) - 12.;
        let max = f32::from(self.scroll.max_offset().y);
        let y = px(y.clamp(0., max.max(0.)));
        self.scroll.set_offset(point(px(0.), -y));
        self.synced_offset = Some(-y);
        cx.notify();
    }

    fn on_click_page(&mut self, ix: usize, e: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.pages.get(ix) else {
            return;
        };
        let scale = self.scale();
        let top = PAD_TOP
            + self.pages[..ix]
                .iter()
                .map(|p| p.page.height_pt * scale + PAGE_GAP)
                .sum::<f32>();
        let content_y =
            f32::from(e.position().y - self.scroll.bounds().origin.y - self.scroll.offset().y);
        let y_pt = (content_y - top) / scale;
        // Pages are centered in the padded column, as wide as the widest page.
        let widest = self.pages.iter().map(|p| p.page.width_pt).fold(0., f32::max);
        let inner = f32::from(self.scroll.bounds().size.width).max(widest * scale + 2. * SIDE);
        let left = (inner - view.page.width_pt * scale) / 2.;
        let content_x =
            f32::from(e.position().x - self.scroll.bounds().origin.x - self.scroll.offset().x);
        let x_pt = (content_x - left) / scale;
        match view.page.link_at(x_pt, y_pt) {
            Some(LinkTarget::Url(url)) => return cx.open_url(url),
            Some(&LinkTarget::Position { page, y_pt }) => {
                let Some(target) = self.pages.get(page) else {
                    return;
                };
                let line = target
                    .page
                    .marks
                    .iter()
                    .rev()
                    .find(|&&(_, y)| y <= y_pt + 4.)
                    .or(target.page.marks.first())
                    .map(|&(line, _)| line);
                let top = PAD_TOP
                    + self.pages[..page]
                        .iter()
                        .map(|p| p.page.height_pt * scale + PAGE_GAP)
                        .sum::<f32>();
                let max = f32::from(self.scroll.max_offset().y);
                let y = px((top + y_pt * scale - 12.).clamp(0., max.max(0.)));
                self.scroll.set_offset(point(self.scroll.offset().x, -y));
                self.synced_offset = Some(-y);
                cx.notify();
                if let Some(line) = line {
                    cx.emit(PreviewEvent::Clicked(line.saturating_sub(1) as usize));
                }
                return;
            }
            None => {}
        }
        if let Some(&(line, _)) = view
            .page
            .marks
            .iter()
            .rev()
            .find(|&&(_, y)| y <= y_pt + 4.)
            .or(view.page.marks.first())
        {
            cx.emit(PreviewEvent::Clicked(line.saturating_sub(1) as usize));
        }
    }
}

impl Default for Preview {
    fn default() -> Self {
        Self::new()
    }
}

/// Interpolates along anchors: line → y (`inverse` = false) or y → line.
fn interpolate(anchors: &[(f32, f32)], x: f32, inverse: bool) -> f32 {
    let key = |a: &(f32, f32)| if inverse { a.1 } else { a.0 };
    let val = |a: &(f32, f32)| if inverse { a.0 } else { a.1 };
    let i = anchors.partition_point(|a| key(a) <= x);
    match (i.checked_sub(1).map(|j| &anchors[j]), anchors.get(i)) {
        (Some(a), Some(b)) => {
            let t = (x - key(a)) / (key(b) - key(a)).max(f32::EPSILON);
            val(a) + t * (val(b) - val(a))
        }
        (Some(a), None) => val(a),
        (None, Some(b)) => val(b),
        (None, None) => 0.,
    }
}

fn raster(page: &Page, density: f32) -> Arc<RenderImage> {
    let (w, h, bgra) = render::rasterize(page, density);
    let buffer = ImageBuffer::from_raw(w, h, bgra).expect("rasterize returns w*h*4 bytes");
    Arc::new(RenderImage::new([Frame::new(buffer)]))
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A user scroll (not ours): report where the editor should go.
        let offset = self.scroll.offset().y;
        if offset != self.last_offset {
            self.last_offset = offset;
            if self.synced_offset.take() != Some(offset) {
                let line = interpolate(&self.anchors(), f32::from(-offset) + 12., true);
                cx.emit(PreviewEvent::Scrolled(line));
            }
        }
        // Zoomed or resized enough to need sharper (or lighter) rasters.
        if !self.pages.is_empty()
            && !self.in_flight
            && self.wanted_density(window) != self.density
            && let Some(req) = self.last_request.clone()
        {
            self.rendering = true;
            self.start(req, window, cx);
        }

        let scale = self.scale();
        let t = theme();
        div()
            .id("preview")
            .size_full()
            .overflow_y_scroll()
            .overflow_x_scroll()
            .track_scroll(&self.scroll)
            .bg(t.canvas)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(PAGE_GAP))
                    .pt(px(PAD_TOP))
                    .pb(px(40.))
                    .px(px(SIDE))
                    .children(self.pages.iter().enumerate().map(|(ix, p)| {
                        let w = px(p.page.width_pt * scale);
                        let h = px(p.page.height_pt * scale);
                        div()
                            .id(("page", ix))
                            .flex_none()
                            .w(w)
                            .h(h)
                            .bg(gpui::white())
                            .shadow_md()
                            .on_click(cx.listener(move |this, e, window, cx| {
                                this.on_click_page(ix, e, window, cx)
                            }))
                            .when_some(p.image.clone(), |d, image| {
                                d.child(img(image).size_full().object_fit(ObjectFit::Fill))
                            })
                    })),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::interpolate;

    #[test]
    fn interpolates_both_ways_and_clamps() {
        let a = [(0., 0.), (10., 100.), (20., 400.)];
        assert_eq!(interpolate(&a, 5., false), 50.);
        assert_eq!(interpolate(&a, 15., false), 250.);
        assert_eq!(interpolate(&a, 250., true), 15.);
        assert_eq!(interpolate(&a, 99., false), 400.);
    }
}
