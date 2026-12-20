//! Paints what `Editor::prepaint` laid out.

use crate::Editor;
use crate::layout::{Picture, Shaped, Widget};
use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, Edges, Element, ElementId, ElementInputHandler,
    Entity, GlobalElementId, InspectorElementId, LayoutId, PaintQuad, Pixels, Style, TextAlign,
    Window, fill, point, px, quad, relative,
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
    pub scrollbar: Option<Bounds<Pixels>>,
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
            if let Some(c) = frame.cursor {
                window.paint_quad(fill(c, t.roast));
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
        let origin = point(px(x + s.inset + s.align_x(width)), px(y + s.pad_top));
        text.paint_background(origin, lh, TextAlign::Left, None, window, cx)
            .ok();
        text.paint(origin, lh, TextAlign::Left, None, window, cx)
            .ok();
    }
    let rect =
        |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x), px(y)), gpui::size(px(w), px(h)));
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
        Widget::Picture {
            picture,
            top,
            width: w,
            height: h,
            caption,
        } => {
            let card = rect(x - 2., y + 6., width + 4., s.height - 16.);
            window.paint_quad(quad(
                card,
                Corners::all(px(10.)),
                t.surface,
                Edges::all(px(1.)),
                t.border,
                BorderStyle::Solid,
            ));
            if let Picture::Ready(img) = picture {
                let b = rect(x + (width - w) / 2., y + top, *w, *h);
                window
                    .paint_image(b, b, Corners::all(px(6.)), img.clone(), 0, false)
                    .ok();
            }
            let cw = f32::from(caption.width());
            let cy = y + top + h + 8.;
            caption
                .paint(
                    point(px(x + (width - cw) / 2.), px(cy)),
                    px(18.),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
        }
    }
}
