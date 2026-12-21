//! Paints what `Editor::prepaint` laid out.

use crate::Editor;
use crate::layout::{CAPTION_LH, MATH_BAR, Picture, Shaped, Widget};
use gpui::WrappedLine;
use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, Edges, Element, ElementId, ElementInputHandler,
    Entity, GlobalElementId, InspectorElementId, LayoutId, PaintQuad, Pixels, Point, ShapedLine,
    Style, TextAlign, Window, fill, point, px, quad, relative,
};
use std::rc::Rc;
use theme::theme;

pub struct Frame {
    pub text_x: f32,
    pub width: f32,
    /// Each painted line's top (window coordinates) and layout.
    pub lines: Vec<(f32, Rc<Shaped>)>,
    /// Bands, rules, the active line and the selection, under the text.
    pub quads: Vec<PaintQuad>,
    pub cursor: Option<Bounds<Pixels>>,
    /// Line numbers and the empty document's hint, over the lines.
    pub labels: Vec<(Point<Pixels>, f32, ShapedLine)>,
    pub scrollbar: Option<Bounds<Pixels>>,
    pub menu: Option<Menu>,
    /// Widget buttons, drop marks and tooltips, over everything.
    pub overlay: Vec<PaintQuad>,
    pub overlay_text: Vec<(Point<Pixels>, f32, ShapedLine)>,
    /// A hovered reference's figure, over the overlay's card.
    pub overlay_images: Vec<(Bounds<Pixels>, std::sync::Arc<gpui::RenderImage>)>,
}

/// The `/` menu: its box, its rows' labels and height, and the highlighted row.
pub struct Menu {
    pub bounds: Bounds<Pixels>,
    pub rows: Vec<gpui::ShapedLine>,
    pub row_h: f32,
    pub selected: usize,
}

pub struct EditorElement {
    pub editor: Entity<Editor>,
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Frame;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Frame {
        self.editor
            .update(cx, |e, cx| e.prepaint(bounds, window, cx))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        frame: &mut Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.editor.read(cx).focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );
        let t = theme();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for q in frame.quads.drain(..) {
                window.paint_quad(q);
            }
            for (y, s) in &frame.lines {
                paint_line(frame.text_x, frame.width, *y, s, window, cx);
            }
            for (p, lh, line) in &frame.labels {
                line.paint(*p, px(*lh), TextAlign::Left, None, window, cx)
                    .ok();
            }
            if let Some(c) = frame.cursor {
                window.paint_quad(fill(c, t.roast));
            }
            if let Some(m) = &frame.menu {
                window.paint_quad(quad(
                    m.bounds,
                    Corners::all(px(8.)),
                    t.surface,
                    Edges::all(px(1.)),
                    t.border,
                    BorderStyle::Solid,
                ));
                let (x, y) = (m.bounds.left(), m.bounds.top() + px(4.));
                for (i, row) in m.rows.iter().enumerate() {
                    let top = y + px(i as f32 * m.row_h);
                    if i == m.selected {
                        window.paint_quad(quad(
                            Bounds::new(
                                point(x + px(4.), top),
                                gpui::size(m.bounds.size.width - px(8.), px(m.row_h)),
                            ),
                            Corners::all(px(5.)),
                            t.active,
                            Edges::default(),
                            t.active,
                            BorderStyle::Solid,
                        ));
                    }
                    row.paint(
                        point(x + px(12.), top),
                        px(m.row_h),
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    )
                    .ok();
                }
            }
            for q in frame.overlay.drain(..) {
                window.paint_quad(q);
            }
            for (p, lh, line) in &frame.overlay_text {
                line.paint(*p, px(*lh), TextAlign::Left, None, window, cx)
                    .ok();
            }
            for (b, img) in frame.overlay_images.drain(..) {
                window
                    .paint_image(b, b, Corners::all(px(4.)), img, 0, false)
                    .ok();
            }
            if let Some(b) = frame.scrollbar {
                window.paint_quad(quad(
                    b,
                    Corners::all(px(3.)),
                    t.marks.opacity(0.55),
                    Edges::default(),
                    t.marks,
                    BorderStyle::Solid,
                ));
            }
        });
    }
}

fn paint_line(x: f32, width: f32, y: f32, s: &Shaped, window: &mut Window, cx: &mut App) {
    let t = theme();
    let lh = px(s.lh);
    if let Some(text) = &s.text {
        let origin = point(px(x + s.inset), px(y + s.pad_top));
        text.paint_background(origin, lh, TextAlign::Left, None, window, cx)
            .ok();
        text.paint(origin, lh, TextAlign::Left, None, window, cx)
            .ok();
    }
    let rect =
        |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x), px(y)), gpui::size(px(w), px(h)));
    // Inline math is drawn with its baseline at its middle: that goes on the text's baseline.
    let baseline = s.text.as_ref().map_or(s.lh / 2., |t| {
        let l = &t.unwrapped_layout;
        (s.lh - f32::from(l.ascent + l.descent)) / 2. + f32::from(l.ascent)
    });
    for (shown, picture, w, h) in &s.images {
        if let Picture::Ready(img) = picture {
            let (ix, iy) = s.pos_of_shown(*shown);
            let b = rect(x + ix + 1., y + s.pad_top + iy + baseline - h / 2., *w, *h);
            window
                .paint_image(b, b, Corners::default(), img.clone(), 0, false)
                .ok();
        }
    }
    // Smaller text, its baseline on the line's.
    for (shown, dx, label) in &s.labels {
        let (ix, iy) = s.pos_of_shown(*shown);
        let own = (s.lh - f32::from(label.ascent + label.descent)) / 2. + f32::from(label.ascent);
        label
            .paint(
                point(px(x + ix + dx), px(y + s.pad_top + iy + baseline - own)),
                lh,
                TextAlign::Left,
                None,
                window,
                cx,
            )
            .ok();
    }
    // A caption, each wrapped row centered in the widget (its wrap width).
    let centered = |line: &WrappedLine, cy: f32, window: &mut Window, cx: &mut App| {
        line.paint(
            point(px(x + 12.), px(cy)),
            px(CAPTION_LH),
            TextAlign::Center,
            None,
            window,
            cx,
        )
        .ok();
    };
    let card = |window: &mut Window| {
        window.paint_quad(quad(
            rect(x - 2., y + 6., width + 4., s.height - 16.),
            Corners::all(px(10.)),
            t.surface,
            Edges::all(px(1.)),
            t.border,
            BorderStyle::Solid,
        ))
    };
    match &s.widget {
        Widget::None => {}
        Widget::Bullet { x: bx, glyph } => {
            glyph
                .paint(
                    point(px(x + bx), px(y + s.pad_top)),
                    lh,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
        }
        Widget::Rule => window.paint_quad(fill(rect(x, y + s.lh / 2. - 0.75, width, 1.5), t.marks)),
        Widget::PageBreak { tag } => {
            let (tw, mid) = (f32::from(tag.width()) + 20., y + s.height / 2.);
            let tx = x + (width - tw) / 2.;
            window.paint_quad(fill(rect(x, mid - 0.5, tx - x - 8., 1.), t.border));
            window.paint_quad(fill(
                rect(tx + tw + 8., mid - 0.5, tx - x - 8., 1.),
                t.border,
            ));
            window.paint_quad(quad(
                rect(tx, mid - 11., tw, 22.),
                Corners::all(px(11.)),
                t.surface,
                Edges::all(px(1.)),
                t.border,
                BorderStyle::Solid,
            ));
            tag.paint(
                point(px(tx + 10.), px(mid - 10.)),
                px(20.),
                TextAlign::Left,
                None,
                window,
                cx,
            )
            .ok();
        }
        Widget::Card {
            title,
            title_lh,
            meta,
        } => {
            let card = rect(x - 2., y, width + 4., s.height - 20.);
            window.paint_quad(quad(
                card,
                Corners::all(px(10.)),
                t.cream.opacity(0.75),
                Edges::all(px(1.)),
                t.border,
                BorderStyle::Solid,
            ));
            window.paint_quad(fill(rect(x - 2., y + 8., 3., s.height - 36.), t.shell));
            let tl = px(*title_lh);
            title
                .paint(
                    point(px(x + 14.), px(y + 16.)),
                    tl,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            let ty = y + 16. + title_lh * (title.wrap_boundaries().len() + 1) as f32 + 4.;
            meta.paint(
                point(px(x + 14.), px(ty)),
                px(20.),
                TextAlign::Left,
                None,
                window,
                cx,
            )
            .ok();
        }
        Widget::Grid {
            pictures,
            caption,
            caption_y,
        } => {
            card(window);
            for (picture, px_, py, w, h) in pictures {
                let b = rect(x + px_, y + py, *w, *h);
                match picture {
                    Picture::Ready(img) => {
                        window
                            .paint_image(b, b, Corners::all(px(6.)), img.clone(), 0, false)
                            .ok();
                    }
                    _ => window.paint_quad(quad(
                        b,
                        Corners::all(px(6.)),
                        t.cream,
                        Edges::all(px(1.)),
                        t.border,
                        BorderStyle::Solid,
                    )),
                }
            }
            centered(caption, y + caption_y, window, cx);
        }
        Widget::Table {
            cols,
            row_h,
            rows,
            cells,
            caption,
        } => {
            let (top, w) = (y + 10., *cols.last().unwrap_or(&0.));
            window.paint_quad(quad(
                rect(x, top, w, row_h * *rows as f32),
                Corners::all(px(4.)),
                t.surface,
                Edges::all(px(1.)),
                t.border,
                BorderStyle::Solid,
            ));
            window.paint_quad(fill(rect(x + 1., top + 1., w - 2., row_h - 1.), t.cream));
            for r in 1..*rows {
                window.paint_quad(fill(rect(x, top + r as f32 * row_h, w, 1.), t.border));
            }
            for c in &cols[1..cols.len().saturating_sub(1)] {
                window.paint_quad(fill(rect(x + c, top, 1., row_h * *rows as f32), t.border));
            }
            for (r, c, dx, line) in cells {
                line.paint(
                    point(px(x + cols[*c] + dx), px(top + *r as f32 * row_h)),
                    px(*row_h),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            }
            centered(caption, top + row_h * *rows as f32 + 8., window, cx);
        }
        Widget::Math {
            picture,
            w,
            h,
            badge,
            label,
            number,
        } => {
            // The bar: the badge as a tag, then the label.
            let bw = f32::from(badge.width()) + 16.;
            window.paint_quad(quad(
                rect(x, y + 4., bw, 20.),
                Corners::all(px(10.)),
                t.cream,
                Edges::all(px(1.)),
                t.border,
                BorderStyle::Solid,
            ));
            badge
                .paint(
                    point(px(x + 8.), px(y + 4.)),
                    px(20.),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            label
                .paint(
                    point(px(x + bw + 8.), px(y + 4.)),
                    px(20.),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            let top = y + MATH_BAR + 12.;
            if let Picture::Ready(img) = picture {
                let b = rect(x + (width - w) / 2., top, *w, *h);
                window
                    .paint_image(b, b, Corners::default(), img.clone(), 0, false)
                    .ok();
            }
            if let Some(n) = number {
                let nw = f32::from(n.width());
                n.paint(
                    point(px(x + width - nw - 8.), px(top + h / 2. - s.lh / 2.)),
                    px(s.lh),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            }
        }
        Widget::Toc { title, depth } => {
            window.paint_quad(quad(
                rect(x - 2., y + 4., width + 4., s.height - 8.),
                Corners::all(px(8.)),
                t.cream.opacity(0.75),
                Edges::all(px(1.)),
                t.border,
                BorderStyle::Solid,
            ));
            let my = y + s.height / 2. - 10.;
            title
                .paint(
                    point(px(x + 12.), px(my)),
                    px(20.),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            let dw = f32::from(depth.width());
            depth
                .paint(
                    point(px(x + width - dw - 12.), px(my)),
                    px(20.),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
        }
        Widget::Picture {
            picture,
            top,
            width: w,
            height: h,
            caption,
            align,
        } => {
            card(window);
            if let Picture::Ready(img) = picture {
                let b = rect(x + 12. + (width - 24. - w) * align, y + top, *w, *h);
                window
                    .paint_image(b, b, Corners::all(px(6.)), img.clone(), 0, false)
                    .ok();
            }
            centered(caption, y + top + h + 8., window, cx);
        }
    }
}
