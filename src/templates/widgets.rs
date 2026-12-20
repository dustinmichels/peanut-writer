//! Controls the design views share: buttons, choice chips, sliders, color fields and the font
//! picker (fonts drawn in themselves).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Context, DragMoveEvent, Entity, EventEmitter, Focusable, Hsla, SharedString, Stateful,
    Subscription, Window, div, prelude::*, px, rgb,
};
use theme::{UI_FONT, theme};

use crate::text_field::{TextField, TextFieldEvent};
use crate::ui::{icon, tooltip};

pub type OnPick = Rc<dyn Fn(&str, &mut Window, &mut App)>;
pub type OnNumber = Rc<dyn Fn(f64, &mut Window, &mut App)>;
pub type OnToggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A dialog or pane button; `primary` is the accent one.
pub fn btn(id: impl Into<SharedString>, label: &str, primary: bool) -> Stateful<Div> {
    let t = theme();
    div()
        .id(gpui::ElementId::Name(id.into()))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .h(px(28.))
        .px(px(12.))
        .rounded(px(7.))
        .border_1()
        .cursor_pointer()
        .when(primary, |d| {
            d.bg(t.accent)
                .border_color(t.accent)
                .text_color(gpui::white())
        })
        .when(!primary, |d| {
            d.border_color(t.border_strong)
                .text_color(t.ink)
                .hover(|s| s.bg(t.hover))
        })
        .child(label.to_string())
}

use gpui::Div;

/// A small section heading.
pub fn heading(text: &str) -> Div {
    let t = theme();
    div()
        .mt(px(10.))
        .mb(px(2.))
        .text_size(px(12.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(t.quote)
        .child(text.to_uppercase())
}

/// A labeled row: the label on the left, the control on the right.
pub fn row(label: &str, control: impl IntoElement) -> Div {
    let t = theme();
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .py(px(4.))
        .child(
            div()
                .w(px(130.))
                .flex_none()
                .text_color(t.muted)
                .child(label.to_string()),
        )
        .child(div().flex_1().min_w_0().child(control))
}

/// One of `options` (value, label), as a row of chips.
pub fn chips(id: &str, options: Vec<(String, String)>, current: &str, on_pick: OnPick) -> Div {
    let t = theme();
    div()
        .flex()
        .flex_wrap()
        .gap(px(4.))
        .children(options.into_iter().map(|(v, label)| {
            let on = v == current;
            let pick = on_pick.clone();
            div()
                .id(SharedString::from(format!("{id}-{v}")))
                .px(px(9.))
                .py(px(2.))
                .rounded(px(6.))
                .border_1()
                .border_color(if on { t.accent } else { t.border })
                .when(on, |d| d.bg(t.active).text_color(t.roast))
                .cursor_pointer()
                .child(label)
                .on_click(move |_, w, cx| pick(&v, w, cx))
        }))
}

/// `options` as (value, label) pairs from plain values.
pub fn plain(values: &[&str]) -> Vec<(String, String)> {
    values
        .iter()
        .map(|v| (v.to_string(), v.to_string()))
        .collect()
}

/// An RRGGBB color; transparent for none.
pub fn color(hex: &str) -> Hsla {
    match u32::from_str_radix(hex, 16) {
        Ok(v) if hex.len() == 6 => rgb(v).into(),
        _ => gpui::transparent_black(),
    }
}

/// A checkbox.
pub fn checkbox(id: &str, on: bool, on_toggle: OnToggle) -> impl IntoElement {
    let t = theme();
    div()
        .id(SharedString::from(id.to_string()))
        .flex()
        .items_center()
        .justify_center()
        .size(px(18.))
        .rounded(px(4.))
        .border_1()
        .border_color(if on { t.accent } else { t.border_strong })
        .when(on, |d| {
            d.bg(t.accent)
                .child(icon("check").size(px(13.)).text_color(gpui::white()))
        })
        .cursor_pointer()
        .on_click(move |_, w, cx| on_toggle(!on, w, cx))
}

/// What a slider's drag carries: its id.
struct SliderDrag(SharedString);

struct NoDragImage;

impl Render for NoDragImage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// A slider from `min` to `max` in `step`s, dragged along its track or nudged with − and +.
pub fn slider(
    id: &str,
    value: f64,
    (min, max, step): (f64, f64, f64),
    unit: &str,
    on_change: OnNumber,
) -> impl IntoElement {
    let t = theme();
    let id: SharedString = id.to_string().into();
    let snap = move |v: f64| ((v.clamp(min, max) / step).round() * step * 100.).round() / 100.;
    let frac = ((value - min) / (max - min)).clamp(0., 1.) as f32;
    let (dec, inc, drag) = (on_change.clone(), on_change.clone(), on_change);
    let drag_id = id.clone();
    let nudge = |id: SharedString, label: &'static str, by: f64, f: OnNumber| {
        div()
            .id(id)
            .w(px(18.))
            .text_color(t.muted)
            .cursor_pointer()
            .child(label)
            .on_click(move |_, w, cx| f(snap(value + by), w, cx))
    };
    let shown = if step < 1. {
        format!("{value:.2}")
    } else {
        format!("{value}")
    };
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(nudge(format!("{id}-dec").into(), "−", -step, dec))
        .child(
            div()
                .id(id.clone())
                .relative()
                .flex_1()
                .h(px(18.))
                .cursor_pointer()
                .child(
                    div()
                        .absolute()
                        .top(px(8.))
                        .left_0()
                        .right_0()
                        .h(px(3.))
                        .rounded(px(2.))
                        .bg(t.border_strong),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(8.))
                        .left_0()
                        .w(gpui::relative(frac))
                        .h(px(3.))
                        .rounded(px(2.))
                        .bg(t.accent),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .left(gpui::relative(frac))
                        .ml(px(-7.))
                        .size(px(14.))
                        .rounded_full()
                        .bg(t.surface)
                        .border_2()
                        .border_color(t.accent),
                )
                .on_drag(SliderDrag(id.clone()), |_, _, _, cx| {
                    cx.new(|_| NoDragImage)
                })
                .on_drag_move::<SliderDrag>(move |e: &DragMoveEvent<SliderDrag>, w, cx| {
                    if e.drag(cx).0 != drag_id {
                        return;
                    }
                    let b = e.bounds;
                    let f =
                        f64::from((e.event.position.x - b.origin.x) / b.size.width).clamp(0., 1.);
                    let v = snap(min + f * (max - min));
                    if v != value {
                        drag(v, w, cx);
                    }
                }),
        )
        .child(nudge(format!("{id}-inc").into(), "+", step, inc))
        .child(
            div()
                .w(px(64.))
                .text_color(t.muted)
                .child(format!("{shown} {unit}")),
        )
}

// --- Color field ----------------------------------------------------------------------------

pub enum ColorEvent {
    /// RRGGBB, or "" for none (the template's).
    Changed(String),
}

/// Colors offered beside the hex field.
const SWATCHES: &[&str] = &[
    "000000", "1F2933", "4B5563", "6B7280", "AA0000", "B45309", "2F6F8F", "0F4761", "1A7F37",
    "8250DF", "F3F4F6", "FFFFFF",
];

/// A color: preset swatches, an RRGGBB field, and ↺ back to the template's.
pub struct ColorField {
    field: Entity<TextField>,
    /// What none shows: the template's color.
    inherited: String,
    _sub: Subscription,
}

impl EventEmitter<ColorEvent> for ColorField {}

impl ColorField {
    pub fn new(value: &str, inherited: &str, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            let mut f = TextField::new("RRGGBB", cx);
            f.set_text(value, cx);
            f
        });
        let sub = cx.subscribe(&field, |this, f, e: &TextFieldEvent, cx| {
            if let TextFieldEvent::Changed | TextFieldEvent::Submit { .. } = e {
                let v = f
                    .read(cx)
                    .text()
                    .trim()
                    .trim_start_matches('#')
                    .to_uppercase();
                if v.is_empty() || (v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit())) {
                    cx.emit(ColorEvent::Changed(v));
                }
                cx.notify();
                let _ = this;
            }
        });
        Self {
            field,
            inherited: inherited.into(),
            _sub: sub,
        }
    }

    pub fn set(&mut self, value: &str, inherited: &str, cx: &mut Context<Self>) {
        self.inherited = inherited.into();
        if self.field.read(cx).text() != value {
            self.field.update(cx, |f, cx| f.set_text(value, cx));
        }
        cx.notify();
    }

    fn pick(&mut self, v: &str, cx: &mut Context<Self>) {
        self.field.update(cx, |f, cx| f.set_text(v, cx));
        cx.emit(ColorEvent::Changed(v.into()));
        cx.notify();
    }
}

impl Render for ColorField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let own = self
            .field
            .read(cx)
            .text()
            .trim()
            .trim_start_matches('#')
            .to_uppercase();
        let shown = if own.is_empty() {
            &self.inherited
        } else {
            &own
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .size(px(20.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(t.border_strong)
                    .bg(color(shown)),
            )
            .child(
                div()
                    .w(px(78.))
                    .h(px(24.))
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .rounded(px(5.))
                    .border_1()
                    .border_color(t.border)
                    .bg(t.field)
                    .child(self.field.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(2.))
                    .children(SWATCHES.iter().map(|&s| {
                        div()
                            .id(SharedString::from(format!("swatch-{s}")))
                            .size(px(14.))
                            .rounded(px(3.))
                            .border_1()
                            .border_color(if shown == s { t.accent } else { t.border })
                            .bg(color(s))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| this.pick(s, cx)))
                    })),
            )
            .child(div().id("color-reset").w(px(16.)).text_color(t.muted).when(
                !own.is_empty(),
                |d| {
                    d.cursor_pointer()
                        .child("↺")
                        .tooltip(tooltip("Reset: go back to the template's value"))
                        .on_click(cx.listener(|this, _, _, cx| this.pick("", cx)))
                },
            ))
    }
}

// --- Font picker ----------------------------------------------------------------------------

pub enum FontEvent {
    /// A font's name, or "" for the template's.
    Picked(String),
}

/// A font picker whose choices are drawn in their own fonts ("No preview" for fonts only Typst
/// has), searchable.
pub struct FontPicker {
    value: String,
    inherited: String,
    open: bool,
    search: Entity<TextField>,
    /// Fonts the window can draw.
    drawable: Option<Arc<std::collections::HashSet<String>>>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<FontEvent> for FontPicker {}

impl FontPicker {
    pub fn new(value: &str, inherited: &str, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextField::new("Search fonts", cx));
        let subs = vec![
            cx.subscribe(&search, |this, _, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Cancel => {
                    this.open = false;
                    cx.notify();
                }
                TextFieldEvent::Submit { .. } => {
                    if let Some(first) = this.choices(cx).into_iter().next() {
                        this.pick(first, cx);
                    }
                }
                _ => cx.notify(),
            }),
            cx.observe_global::<super::Thumbnails>(|_, cx| cx.notify()),
        ];
        Self {
            value: value.into(),
            inherited: inherited.into(),
            open: false,
            search,
            drawable: None,
            _subs: subs,
        }
    }

    pub fn set(&mut self, value: &str, inherited: &str, cx: &mut Context<Self>) {
        self.value = value.into();
        self.inherited = inherited.into();
        cx.notify();
    }

    fn pick(&mut self, v: String, cx: &mut Context<Self>) {
        self.open = false;
        if v != self.value {
            self.value = v.clone();
            cx.emit(FontEvent::Picked(v));
        }
        cx.notify();
    }

    /// The fonts matching the search; with none typed, "" (the template's) first.
    fn choices(&self, cx: &mut Context<Self>) -> Vec<String> {
        let q = self.search.read(cx).text().trim().to_lowercase();
        let fonts = super::typst_fonts(cx).unwrap_or_default();
        let mut out: Vec<String> = Vec::new();
        if q.is_empty() {
            out.push(String::new());
        }
        // A chosen font Typst can't find is still offered, so it shows as chosen.
        if !self.value.is_empty()
            && !fonts.contains(&self.value)
            && self.value.to_lowercase().contains(&q)
        {
            out.push(self.value.clone());
        }
        out.extend(
            fonts
                .iter()
                .filter(|f| f.to_lowercase().contains(&q))
                .cloned(),
        );
        out
    }
}

impl Render for FontPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let drawable = self
            .drawable
            .get_or_insert_with(|| {
                Arc::new(window.text_system().all_font_names().into_iter().collect())
            })
            .clone();
        let label = |v: &str, inherited: &str| {
            if v.is_empty() {
                format!("Template's ({inherited})")
            } else {
                v.to_string()
            }
        };
        let font_of = |v: &str| {
            if v.is_empty() {
                self.inherited.clone()
            } else {
                v.to_string()
            }
        };
        let current = font_of(&self.value);
        let button = div()
            .id("font-button")
            .flex()
            .items_center()
            .justify_between()
            .h(px(28.))
            .px(px(8.))
            .rounded(px(6.))
            .border_1()
            .border_color(t.border)
            .bg(t.field)
            .cursor_pointer()
            .child(
                div()
                    .when(drawable.contains(&current), |d| {
                        d.font_family(SharedString::from(current.clone()))
                    })
                    .child(label(&self.value, &self.inherited)),
            )
            .child(icon("chevron-down"))
            .on_click(cx.listener(|this, _, window, cx| {
                this.open = !this.open;
                if this.open {
                    this.search.update(cx, |f, cx| f.set_text("", cx));
                    this.search.focus_handle(cx).focus(window, cx);
                }
                cx.notify();
            }));
        let mut root = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .font_family(UI_FONT)
            .child(button);
        if self.open {
            let choices = self.choices(cx);
            let listed = super::typst_fonts(cx).is_some();
            root = root.child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(t.border)
                    .bg(t.surface)
                    .child(
                        div()
                            .h(px(28.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .border_b_1()
                            .border_color(t.border)
                            .child(self.search.clone()),
                    )
                    .child(
                        div()
                            .id("font-list")
                            .max_h(px(260.))
                            .overflow_y_scroll()
                            .when(!listed, |d| {
                                d.child(div().p(px(8.)).text_color(t.muted).child("Listing fonts…"))
                            })
                            .children(choices.into_iter().enumerate().map(|(i, v)| {
                                let f = font_of(&v);
                                let can = drawable.contains(&f);
                                let on = v == self.value;
                                div()
                                    .id(("font", i))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .px(px(8.))
                                    .py(px(3.))
                                    .cursor_pointer()
                                    .when(on, |d| d.bg(t.active))
                                    .hover(|s| s.bg(t.hover))
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .when(can, |d| {
                                                d.font_family(SharedString::from(f.clone()))
                                            })
                                            .child(label(&v, &self.inherited)),
                                    )
                                    .when(!can, |d| {
                                        d.child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(t.muted)
                                                .child("No preview"),
                                        )
                                    })
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| this.pick(v.clone(), cx)),
                                    )
                            })),
                    ),
            );
        }
        root
    }
}
