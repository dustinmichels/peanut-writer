//! Equation: a display equation's LaTeX and reference name, drawn as it's typed; with no
//! equation, it inserts a new one.

use std::ops::Range;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    Context, Entity, EventEmitter, Focusable, ObjectFit, RenderImage, Subscription, Task, Window,
    div, img, prelude::*, px,
};
use image::{Frame, ImageBuffer};
use render::{Engine, items};
use theme::{UI_FONT, theme};

use super::{DialogEvent, apply, btn, field, footer, icon_btn, input, segs};
use crate::text_field::{TextField, TextFieldEvent};
use crate::ui::{modal, tooltip};

/// A button over the LaTeX: (label, title, before, after). It puts `before` and `after` around
/// the selection, the cursor after the selection.
type Snippet = (&'static str, &'static str, &'static str, &'static str);

const SNIPPETS: &[&[Snippet]] = &[
    &[
        ("a⁄b", "Fraction", "\\frac{", "}{}"),
        ("√x", "Square root", "\\sqrt{", "}"),
        ("xⁿ", "Superscript", "^{", "}"),
        ("xₙ", "Subscript", "_{", "}"),
        ("( )", "Brackets that grow", "\\left( ", " \\right)"),
    ],
    &[
        ("∑", "Sum", "\\sum_{i=1}^{n} ", ""),
        ("∫", "Integral", "\\int_{a}^{b} ", " \\,dx"),
        ("lim", "Limit", "\\lim_{x \\to \\infty} ", ""),
        (
            "[ ]",
            "Matrix",
            "\\begin{bmatrix} ",
            " & b \\\\ c & d \\end{bmatrix}",
        ),
    ],
    &[
        ("α", "alpha", "\\alpha ", ""),
        ("β", "beta", "\\beta ", ""),
        ("θ", "theta", "\\theta ", ""),
        ("π", "pi", "\\pi ", ""),
        ("σ", "sigma", "\\sigma ", ""),
        ("Δ", "Delta", "\\Delta ", ""),
    ],
    &[
        ("±", "Plus or minus", "\\pm ", ""),
        ("×", "Times", "\\times ", ""),
        ("·", "Dot", "\\cdot ", ""),
        ("≤", "Less than or equal", "\\leq ", ""),
        ("≥", "Greater than or equal", "\\geq ", ""),
        ("≠", "Not equal", "\\neq ", ""),
        ("≈", "Approximately", "\\approx ", ""),
        ("→", "Arrow", "\\to ", ""),
        ("∞", "Infinity", "\\infty ", ""),
    ],
];

/// Pixels a point the equation is drawn at (shown at half: sharp on Retina screens).
const DENSITY: f32 = 2.;

enum Drawing {
    Empty,
    Drawn(Arc<RenderImage>, f32, f32),
    Unreadable,
}

pub struct EquationDialog {
    markdown: String,
    /// The equation edited (its range, from `render::items::scan(..).equations`), or none.
    eq: Option<Range<usize>>,
    /// A new equation goes in place of this (the selected lines), else at the cursor.
    replace: Option<Range<usize>>,
    number: u32,
    engine: Arc<Mutex<Engine>>,
    tex: Entity<TextField>,
    label: Entity<TextField>,
    drawing: Drawing,
    retired: Vec<Arc<RenderImage>>,
    _draw: Task<()>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<DialogEvent> for EquationDialog {}

impl EquationDialog {
    /// Edits the display equation at `eq` in `markdown`; without it, inserts `tex` (selected
    /// text) in place of `replace`, or at the cursor. `engine` draws it (the preview's).
    pub fn new(
        markdown: String,
        eq: Option<Range<usize>>,
        tex: String,
        replace: Option<Range<usize>>,
        engine: Arc<Mutex<Engine>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let scan = items::scan(&markdown);
        let found = eq
            .as_ref()
            .and_then(|r| scan.equations.iter().find(|e| e.range.start == r.start));
        let number = eq
            .as_ref()
            .and_then(|r| {
                scan.items
                    .iter()
                    .find(|x| x.kind == items::Kind::Equation && x.range.start == r.start)
            })
            .map_or(0, |x| x.number);
        let tex_text = found.map_or(tex, |e| e.tex.clone());
        let label_text = found.map(|e| e.label.clone()).unwrap_or_default();
        // shortcut: one line of LaTeX (the original's text area took several); TeX reads a
        // formula on one line the same.
        let tex = cx.new(|cx| {
            let mut f = TextField::new("E = mc^2", cx);
            f.set_text(
                &tex_text.split_whitespace().collect::<Vec<_>>().join(" "),
                cx,
            );
            f
        });
        let label = cx.new(|cx| {
            let mut f = TextField::new("eq:name", cx);
            f.set_text(&label_text, cx);
            f
        });
        let _subs = vec![
            cx.subscribe_in(
                &tex,
                window,
                |this, _, e: &TextFieldEvent, window, cx| match e {
                    TextFieldEvent::Changed => this.redraw(true, window, cx),
                    TextFieldEvent::Submit { .. } => this.submit(cx),
                    TextFieldEvent::Cancel => cx.emit(DialogEvent::Close),
                    _ => {}
                },
            ),
            cx.subscribe(&label, |this, _, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Submit { .. } => this.submit(cx),
                TextFieldEvent::Cancel => cx.emit(DialogEvent::Close),
                _ => cx.notify(),
            }),
        ];
        tex.focus_handle(cx).focus(window, cx);
        let mut this = Self {
            markdown,
            eq: found.map(|e| e.range.clone()),
            replace,
            number,
            engine,
            tex,
            label,
            drawing: Drawing::Empty,
            retired: Vec::new(),
            _draw: Task::ready(()),
            _subs,
        };
        this.redraw(false, window, cx);
        this
    }

    /// Draws the LaTeX (with `wait`, a moment after typing stops).
    fn redraw(&mut self, wait: bool, window: &mut Window, cx: &mut Context<Self>) {
        let want = self.tex.read(cx).text().trim().to_string();
        if want.is_empty() {
            self.set_drawing(Drawing::Empty, window, cx);
            self._draw = Task::ready(());
            return;
        }
        let engine = self.engine.clone();
        self._draw = cx.spawn_in(window, async move |this, cx| {
            if wait {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
            }
            let drawn = cx
                .background_executor()
                .spawn(async move {
                    let page = engine
                        .lock()
                        .ok()?
                        .draw_math(&[(want, true)], 16.)
                        .pop()
                        .flatten()?;
                    let page = render::Page {
                        key: 0,
                        width_pt: 0.,
                        height_pt: 0.,
                        marks: Vec::new(),
                        links: Vec::new(),
                        page,
                    };
                    let (w, h, bgra) = render::rasterize(&page, DENSITY);
                    let buffer = ImageBuffer::from_raw(w, h, bgra)?;
                    Some((Arc::new(RenderImage::new([Frame::new(buffer)])), w, h))
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                let d = match drawn {
                    Some((image, w, h)) => {
                        Drawing::Drawn(image, w as f32 / DENSITY, h as f32 / DENSITY)
                    }
                    None => Drawing::Unreadable,
                };
                this.set_drawing(d, window, cx);
            })
            .ok();
        });
    }

    fn set_drawing(&mut self, d: Drawing, window: &mut Window, cx: &mut Context<Self>) {
        if let Drawing::Drawn(image, ..) = std::mem::replace(&mut self.drawing, d) {
            self.retired.push(image);
        }
        // Free the old drawing's texture a frame later, so none is mid-paint.
        let retired = std::mem::take(&mut self.retired);
        window.on_next_frame(move |window, _| {
            for image in retired {
                window.drop_image(image).ok();
            }
        });
        cx.notify();
    }

    fn put(&mut self, s: Snippet, window: &mut Window, cx: &mut Context<Self>) {
        let (_, _, before, after) = s;
        self.tex.update(cx, |f, cx| {
            let sel = f.selection();
            let text = f.text().to_string();
            let picked = &text[sel.clone()];
            let new = format!(
                "{}{before}{picked}{after}{}",
                &text[..sel.start],
                &text[sel.end..]
            );
            let at = sel.start + before.len() + picked.len();
            f.set_text(&new, cx);
            f.set_selection(at..at, cx);
        });
        self.tex.focus_handle(cx).focus(window, cx);
        self.redraw(true, window, cx);
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let tex = self.tex.read(cx).text().to_string();
        if tex.trim().is_empty() {
            return self.remove(cx);
        }
        // A name is an `eq:` label, which numbers the equation.
        let label = self.label.read(cx).text().to_string();
        match &self.eq {
            Some(r) => {
                let new = items::set_equation(&self.markdown, r.clone(), &tex, &label);
                cx.emit(apply(&self.markdown, &new, None));
            }
            None => {
                let md = items::equation_markdown(&tex, &items::ref_label("eq", &label));
                match &self.replace {
                    Some(r) => cx.emit(DialogEvent::Apply {
                        range: r.clone(),
                        cursor: Some(r.start + md.len()),
                        text: md,
                    }),
                    None => cx.emit(DialogEvent::Insert {
                        text: md,
                        cursor: None,
                    }),
                }
            }
        }
        cx.emit(DialogEvent::Close);
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = &self.eq {
            let new = items::delete_block(&self.markdown, r.clone());
            cx.emit(apply(&self.markdown, &new, None));
        }
        cx.emit(DialogEvent::Close);
    }
}

impl Render for EquationDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let editing = self.eq.is_some();
        let title = match (editing, self.number) {
            (false, _) => "Insert Equation".to_string(),
            (true, 0) => "Equation".to_string(),
            (true, n) => format!("Equation {n}"),
        };
        let tools = div()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .children(SNIPPETS.iter().enumerate().map(|(g, group)| {
                segs().children(group.iter().enumerate().map(|(i, &s)| {
                    let (label, title, before, after) = s;
                    let tip = if after.is_empty() {
                        format!("{title}: {}", before.trim())
                    } else {
                        format!("{title}: {}…{}", before.trim(), after.trim())
                    };
                    div()
                        .id(("eq-snippet", g * 16 + i))
                        .flex()
                        .items_center()
                        .justify_center()
                        .min_w(px(28.))
                        .h(px(26.))
                        .px(px(6.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.hover))
                        .child(label)
                        .tooltip(tooltip(tip))
                        .on_click(cx.listener(move |this, _, window, cx| this.put(s, window, cx)))
                }))
            }));
        let has_label = !self.label.read(cx).text().trim().is_empty();
        let drawing = div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .min_h(px(90.))
            .p(px(12.))
            .rounded(px(10.))
            .border_1()
            .border_color(t.border)
            .bg(gpui::white())
            .map(|d| match &self.drawing {
                Drawing::Drawn(image, w, h) => d.child(
                    img(image.clone())
                        .w(px(*w))
                        .h(px(*h))
                        .max_w_full()
                        .object_fit(ObjectFit::Contain),
                ),
                Drawing::Unreadable => d.text_color(t.danger).child("This LaTeX can't be read."),
                Drawing::Empty => d.text_color(t.muted).child("The equation shows here."),
            })
            .when(self.number > 0 && has_label, |d| {
                d.child(
                    div()
                        .absolute()
                        .right(px(12.))
                        .text_color(gpui::black())
                        .child(format!("({})", self.number)),
                )
            });
        modal(
            "equation-dialog",
            &title,
            cx.listener(|_, _: &(), _, cx| cx.emit(DialogEvent::Close)),
            div()
                .w(px(620.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .font_family(UI_FONT)
                .child(field(
                    "LaTeX",
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(tools)
                        .child(input(&self.tex)),
                    Some("Return is done.".into()),
                ))
                .child(drawing)
                .child(field(
                    "Reference name",
                    input(&self.label).w(px(240.)),
                    Some("Named, it's numbered and can be referred to.".into()),
                ))
                .child(footer(
                    editing
                        .then(|| {
                            icon_btn("eq-delete", "trash-2", "Delete equation")
                                .text_color(t.danger)
                                .tooltip(tooltip("Delete equation"))
                                .on_click(cx.listener(|this, _, _, cx| this.remove(cx)))
                                .into_any_element()
                        })
                        .into_iter()
                        .chain([
                            div().flex_1().into_any_element(),
                            btn("eq-cancel", "Cancel", false)
                                .tooltip(tooltip("Cancel (Esc)"))
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                                .into_any_element(),
                            btn("eq-ok", if editing { "Done" } else { "Insert" }, true)
                                .tooltip(tooltip(if editing {
                                    "Done (↩)"
                                } else {
                                    "Insert the equation (↩)"
                                }))
                                .on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                                .into_any_element(),
                        ]),
                )),
        )
    }
}
