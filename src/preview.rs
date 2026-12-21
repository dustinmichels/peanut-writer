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
const PAD_BOTTOM: f32 = 40.;
/// Zoom in or out a step: ×1.15, from 30% to 300%.
pub const ZOOM_STEP: f32 = 1.15;
const ZOOM_MIN: f32 = 0.3;
const ZOOM_MAX: f32 = 3.;

#[derive(Clone, Copy, PartialEq)]
pub enum Zoom {
    Fit,
    Scale(f32),
}

pub enum PreviewEvent {
    /// The user scrolled the pages to this fractional 0-based source line.
    Scrolled(f32),
    /// The user clicked a link to this 0-based source line (a table of contents entry).
    Clicked(usize),
    /// The user clicked a page where this fractional 0-based source line is drawn.
    Picked(f32),
    /// A compile finished.
    Updated,
}

struct Raster {
    key: u64,
    density: f32,
    image: Arc<RenderImage>,
}

pub struct Preview {
    engine: Arc<Mutex<Engine>>,
    pages: Vec<Page>,
    images: HashMap<usize, Raster>,
    drawing: bool,
    scroll: ScrollHandle,
    pub zoom: Zoom,
    in_flight: bool,
    pending: Option<Request>,
    pub rendering: bool,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    pub outline: Vec<OutlineEntry>,
    pub template: String,
    /// The offset we set programmatically, so it isn't echoed back as a user scroll.
    synced_offset: Option<Pixels>,
    last_offset: Pixels,
}

impl EventEmitter<PreviewEvent> for Preview {}

impl Preview {
    pub fn new() -> Self {
        Self {
            engine: Arc::new(Mutex::new(Engine::new())),
            pages: Vec::new(),
            images: HashMap::new(),
            drawing: false,
            scroll: ScrollHandle::new(),
            zoom: Zoom::Fit,
            in_flight: false,
            pending: None,
            rendering: false,
            error: None,
            warnings: Vec::new(),
            outline: Vec::new(),
            template: "classic".into(),
            synced_offset: None,
            last_offset: px(0.),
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
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { engine.lock().unwrap().compile(&req) })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.in_flight = false;
                match result {
                    Ok(out) => {
                        this.error = None;
                        this.warnings = out.warnings;
                        // A malformed Name.bib doesn't stop the preview; it's a note instead.
                        if let Some(e) = out.bib_error {
                            this.warnings.insert(0, format!("References: {e}"));
                        }
                        this.outline = out.outline;
                        this.template = out.template;
                        this.pages = out.pages;
                    }
                    Err(e) => this.error = Some(e),
                }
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

    /// Keep visible pages plus one neighbor on each side. One job at a time lets a
    /// scroll or zoom redirect work without queuing a whole book of obsolete images.
    fn draw_visible(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scale = self.scale();
        let top = f32::from(-self.scroll.offset().y);
        let bottom = top + f32::from(self.scroll.bounds().size.height);
        let visible = visible_pages(self.pages.iter().map(|p| p.height_pt * scale), top, bottom);
        let keep = visible.start.saturating_sub(1)..(visible.end + 1).min(self.pages.len());
        self.images.retain(|ix, r| {
            if keep.contains(ix) {
                return true;
            }
            retire(r.image.clone(), window);
            false
        });
        if self.drawing {
            return;
        }
        let density = self.wanted_density(window);
        let Some(ix) = visible.chain(keep).find(|i| {
            self.images
                .get(i)
                .is_none_or(|r| r.key != self.pages[*i].key || r.density != density)
        }) else {
            return;
        };
        let page = self.pages[ix].clone();
        let key = page.key;
        self.drawing = true;
        cx.spawn_in(window, async move |this, cx| {
            let image = cx
                .background_executor()
                .spawn(async move { raster(&page, density) })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.drawing = false;
                if this.pages.get(ix).is_some_and(|p| p.key == key)
                    && let Some(old) = this.images.insert(
                        ix,
                        Raster {
                            key,
                            density,
                            image,
                        },
                    )
                {
                    retire(old.image, window);
                }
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
                let page_w = self.pages.first().map_or(595., |p| p.width_pt);
                if width <= 0. {
                    1.
                } else {
                    ((width - 2. * SIDE) / page_w).clamp(ZOOM_MIN, ZOOM_MAX)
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
        let s = (self.scale() * step).clamp(ZOOM_MIN, ZOOM_MAX);
        self.set_zoom(Zoom::Scale(s), cx);
    }

    pub fn zoom_fit(&mut self, cx: &mut Context<Self>) {
        self.set_zoom(Zoom::Fit, cx);
    }

    /// Zooms, keeping the line at the top where it was (the editor's, when linked).
    fn set_zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        let line = interpolate(
            &self.anchors(),
            f32::from(-self.scroll.offset().y) + 12.,
            true,
        );
        self.zoom = zoom;
        self.scroll_to_line(line, cx);
    }

    /// The furthest the pages scroll down, worked out from their sizes: right even before
    /// pages just typeset or zoomed are laid out.
    fn max_scroll(&self) -> f32 {
        let scale = self.scale();
        let content = PAD_TOP
            + PAD_BOTTOM
            + self
                .pages
                .iter()
                .map(|p| p.height_pt * scale + PAGE_GAP)
                .sum::<f32>()
            - if self.pages.is_empty() { 0. } else { PAGE_GAP };
        (content - f32::from(self.scroll.bounds().size.height)).max(0.)
    }

    /// Scroll anchors: (0-based source line, y in the scrolled content), increasing in both.
    fn anchors(&self) -> Vec<(f32, f32)> {
        let scale = self.scale();
        let mut out: Vec<(f32, f32)> = vec![(0., 0.)];
        let mut top = PAD_TOP;
        for p in &self.pages {
            for &(line, y, _) in &p.marks {
                let line = line.saturating_sub(1) as f32;
                let y = top + y * scale;
                if out.last().is_none_or(|&(l, py)| line > l && y >= py) {
                    out.push((line, y));
                }
            }
            top += p.height_pt * scale + PAGE_GAP;
        }
        out
    }

    /// Scrolls so `line` (fractional, 0-based) is at the top, without echoing a scroll event.
    pub fn scroll_to_line(&mut self, line: f32, cx: &mut Context<Self>) {
        let y = interpolate(&self.anchors(), line, false) - 12.;
        let y = px(y.clamp(0., self.max_scroll()));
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
                .map(|p| p.height_pt * scale + PAGE_GAP)
                .sum::<f32>();
        let content_y =
            f32::from(e.position().y - self.scroll.bounds().origin.y - self.scroll.offset().y);
        let y_pt = (content_y - top) / scale;
        // Pages are centered in the padded column, as wide as the widest page.
        let widest = self.pages.iter().map(|p| p.width_pt).fold(0., f32::max);
        let inner = f32::from(self.scroll.bounds().size.width).max(widest * scale + 2. * SIDE);
        let left = (inner - view.width_pt * scale) / 2.;
        let content_x =
            f32::from(e.position().x - self.scroll.bounds().origin.x - self.scroll.offset().x);
        let x_pt = (content_x - left) / scale;
        match view.link_at(x_pt, y_pt) {
            Some(LinkTarget::Url(url)) => return cx.open_url(url),
            Some(&LinkTarget::Position { page, y_pt }) => {
                let Some(target) = self.pages.get(page) else {
                    return;
                };
                let line = target
                    .marks
                    .iter()
                    .rev()
                    .find(|&&(_, y, _)| y <= y_pt + 4.)
                    .or(target.marks.first())
                    .map(|&(line, _, _)| line);
                let top = PAD_TOP
                    + self.pages[..page]
                        .iter()
                        .map(|p| p.height_pt * scale + PAGE_GAP)
                        .sum::<f32>();
                let y = px((top + y_pt * scale - 12.).clamp(0., self.max_scroll()));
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
        let mut top = PAD_TOP;
        let column: Vec<PageMarks> = self
            .pages
            .iter()
            .map(|p| {
                let at = top;
                top += p.height_pt * scale + PAGE_GAP;
                (at, p.marks.as_slice())
            })
            .collect();
        cx.emit(PreviewEvent::Picked(picked_line(
            &column, ix, x_pt, y_pt, scale,
        )));
    }
}

/// A page's top down the column (px) and its marks (line, y, x).
type PageMarks<'a> = (f32, &'a [(u32, f32, f32)]);

/// The fractional 0-based source line drawn at (`x`, `y`) pt on page `ix` of `pages` (each's
/// top down the column, in px, and its marks): the last line begun before it (on an earlier
/// page, or above and left of it on this one, so a second column's lines wait for its x), and
/// how far the click is down to the next line's mark.
fn picked_line(pages: &[PageMarks], ix: usize, x: f32, y: f32, scale: f32) -> f32 {
    let (mut line, mut from) = (0, 0.);
    for (i, &(top, marks)) in pages.iter().enumerate().take(ix + 1) {
        for &(l, my, mx) in marks {
            if l > line && (i < ix || (my <= y && mx <= x)) {
                line = l;
                from = top + my * scale;
            }
        }
    }
    if line == 0 {
        return 0.;
    }
    let next = pages
        .iter()
        .flat_map(|&(top, marks)| marks.iter().map(move |&(l, my, _)| (l, top + my * scale)))
        .filter(|&(l, _)| l > line)
        .min_by_key(|&(l, _)| l);
    let click = pages[ix].0 + y * scale;
    let t = match next {
        Some((_, to)) if to > from => ((click - from) / (to - from)).clamp(0., 1.),
        _ => 0.,
    };
    let next = next.map_or(line, |(l, _)| l);
    (line - 1) as f32 + t * (next - line) as f32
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

fn visible_pages(
    heights: impl Iterator<Item = f32>,
    top: f32,
    bottom: f32,
) -> std::ops::Range<usize> {
    let mut y = PAD_TOP;
    let mut range = 0..0;
    for height in heights {
        if y > bottom {
            break;
        }
        range.end += 1;
        y += height;
        if y < top {
            range.start += 1;
        }
        y += PAGE_GAP;
    }
    range
}

fn retire(image: Arc<RenderImage>, window: &mut Window) {
    window.on_next_frame(move |window, _| {
        window.drop_image(image).ok();
    });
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
        self.draw_visible(window, cx);
        let scale = self.scale();
        let t = theme();
        // The error banner floats over the pages, so their positions (clicks, scroll sync) hold.
        let banner = self.error.clone().map(|error| {
            div()
                .absolute()
                .top(px(10.))
                .left(px(SIDE))
                .right(px(SIDE))
                .flex()
                .gap(px(8.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(10.))
                .bg(t.surface)
                .border_1()
                .border_color(t.danger.opacity(0.5))
                .text_size(px(12.5))
                .text_color(t.ink)
                .child(crate::ui::icon("triangle-alert").text_color(t.danger))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .gap(px(4.))
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child("Peanut couldn't typeset the latest changes."),
                        )
                        .child(
                            div()
                                .font_family(theme::MONO_FONT)
                                .text_size(px(11.5))
                                .whitespace_normal()
                                .child(error),
                        ),
                )
        });
        let pages = div()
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
                    .pb(px(PAD_BOTTOM))
                    .px(px(SIDE))
                    .children(self.pages.iter().enumerate().map(|(ix, p)| {
                        let w = px(p.width_pt * scale);
                        let h = px(p.height_pt * scale);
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
                            .when_some(self.images.get(&ix), |d, raster| {
                                d.child(
                                    img(raster.image.clone())
                                        .size_full()
                                        .object_fit(ObjectFit::Fill),
                                )
                            })
                    })),
            );
        let typesetting = (self.pages.is_empty() && self.error.is_none()).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .text_color(t.muted)
                .child("Typesetting…")
        });
        div()
            .relative()
            .size_full()
            .child(pages)
            .children(banner)
            .children(typesetting)
    }
}

#[cfg(test)]
mod tests {
    use super::{interpolate, picked_line};

    #[test]
    fn a_click_picks_the_line_above_left_of_it_part_way_to_the_next() {
        // Two columns on page 1: lines 1 and 3 on the left, 5 on the right; page 2 starts with 7.
        let p1: &[(u32, f32, f32)] = &[(1, 10., 50.), (5, 10., 300.), (3, 100., 50.)];
        let p2: &[(u32, f32, f32)] = &[(7, 20., 50.)];
        let pages = [(0., p1), (1000., p2)];
        // Left column, halfway between line 1 (y 10) and line 3 (y 100): 0-based 0 + ½ · 2.
        assert_eq!(picked_line(&pages, 0, 60., 55., 1.), 1.);
        // Right column at its top: line 5, before the next one (7) on page 2.
        assert_eq!(picked_line(&pages, 0, 310., 10., 1.), 4.);
        // Left column below line 3: line 3 on its way to 5, whose mark is above it: no progress.
        assert_eq!(picked_line(&pages, 0, 60., 200., 1.), 2.);
        // Page 2 above its first mark: the last line of page 1 (5) toward 7.
        let t = (1010. - 10.) / (1020. - 10.);
        assert_eq!(picked_line(&pages, 1, 60., 10., 1.), 4. + t * 2.);
        // Before any mark.
        assert_eq!(picked_line(&pages, 0, 10., 5., 1.), 0.);
    }

    #[test]
    fn viewport_skips_offscreen_pages_and_handles_gaps() {
        use super::visible_pages;
        let book = || std::iter::repeat_n(800., 350);
        assert_eq!(visible_pages(book(), 0., 900.), 0..2);
        assert_eq!(visible_pages(book(), 830., 840.), 1..1);
        assert_eq!(
            visible_pages(book(), 26. + 349. * 818., 350. * 818.),
            349..350
        );
        assert_eq!(
            visible_pages([100., 200., 300.].into_iter(), 128., 365.),
            1..3
        );
    }

    #[test]
    fn interpolates_both_ways_and_clamps() {
        let a = [(0., 0.), (10., 100.), (20., 400.)];
        assert_eq!(interpolate(&a, 5., false), 50.);
        assert_eq!(interpolate(&a, 15., false), 250.);
        assert_eq!(interpolate(&a, 250., true), 15.);
        assert_eq!(interpolate(&a, 99., false), 400.);
    }
}
