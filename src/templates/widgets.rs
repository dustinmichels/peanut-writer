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

/// One of `options` (value, label), as a row of chips: a radio group, one tab stop whose arrow
/// keys move the choice round, Home and End to the first and last.
pub fn chips(
    id: &str,
    options: Vec<(String, String)>,
    current: &str,
    on_pick: OnPick,
) -> Stateful<Div> {
    let t = theme();
    let values: Vec<String> = options.iter().map(|(v, _)| v.clone()).collect();
    let at = values.iter().position(|v| v == current);
    let keys = on_pick.clone();
    div()
        .id(SharedString::from(id.to_string()))
        .tab_index(0)
        .rounded(px(6.))
        .focus_visible(|s| s.bg(t.hover))
        .on_key_down(move |e, w, cx| {
            let key = e.keystroke.key.as_str();
            if let Some(j) = radio_step(at, values.len(), key) {
                keys(&values[j], w, cx);
                cx.stop_propagation();
            }
        })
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

/// The choice a radio group's `key` moves to from `at` (none: the first) of `n`.
fn radio_step(at: Option<usize>, n: usize, key: &str) -> Option<usize> {
    let i = at.unwrap_or(0);
    match key {
        _ if n == 0 => None,
        "right" | "down" => Some((i + 1) % n),
        "left" | "up" => Some((i + n - 1) % n),
        "home" => Some(0),
        "end" => Some(n - 1),
        _ => None,
    }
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

/// `v` kept in `min`–`max` and on a `step`.
fn snap(v: f64, (min, max, step): (f64, f64, f64)) -> f64 {
    ((v.clamp(min, max) / step).round() * step * 100.).round() / 100.
}

/// A typed number kept in `min`–`max` (to a thousandth); None for nonsense.
fn typed_number(raw: &str, (min, max): (f64, f64)) -> Option<f64> {
    let v = raw.trim().parse::<f64>().ok().filter(|v| v.is_finite())?;
    Some((v.clamp(min, max) * 1000.).round() / 1000.)
}

fn shown(value: f64, step: f64) -> String {
    if step < 1. {
        format!("{value:.2}")
    } else {
        format!("{value}")
    }
}

/// A slider's state between frames: the value last set (so − and + and the keys step from it,
/// not from the frame drawn before) and the box to type one in, which ↩ or leaving it commits.
struct NumberBox {
    field: Entity<TextField>,
    value: f64,
    range: (f64, f64, f64),
    on_change: Option<OnNumber>,
    _subs: [Subscription; 2],
}

impl NumberBox {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| TextField::new("", cx));
        let focus = field.focus_handle(cx);
        let subs = [
            cx.subscribe_in(&field, window, |this, _, e: &TextFieldEvent, w, cx| {
                if let TextFieldEvent::Submit { .. } = e {
                    this.commit(w, cx)
                }
            }),
            cx.on_blur(&focus, window, |this, w, cx| this.commit(w, cx)),
        ];
        Self {
            field,
            value: f64::NAN,
            range: (0., 1., 1.),
            on_change: None,
            _subs: subs,
        }
    }

    /// The box shows what was kept: the value clamped, or the old one for nonsense.
    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (min, max, _) = self.range;
        if let Some(v) = typed_number(self.field.read(cx).text(), (min, max)) {
            self.change(v, window, cx);
        }
        self.show(cx);
    }

    fn change(&mut self, v: f64, window: &mut Window, cx: &mut Context<Self>) {
        if v != self.value {
            self.value = v;
            if let Some(f) = self.on_change.clone() {
                f(v, window, cx);
            }
            self.show(cx);
        }
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        let text = shown(self.value, self.range.2);
        if self.field.read(cx).text() != text {
            self.field.update(cx, |f, cx| f.set_text(&text, cx));
        }
    }
}

/// A slider from `min` to `max` in `step`s: dragged along its track, nudged with − and +, the
/// arrow keys, Page Up/Down, Home and End, or typed in its box.
pub fn slider(
    id: &str,
    value: f64,
    range: (f64, f64, f64),
    unit: &str,
    on_change: OnNumber,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let t = theme();
    let (min, max, step) = range;
    let id: SharedString = id.to_string().into();
    let state = window.use_keyed_state(
        gpui::ElementId::Name(format!("{id}-state").into()),
        cx,
        NumberBox::new,
    );
    let field = state.update(cx, |b, cx| {
        b.range = range;
        b.on_change = Some(on_change);
        // Typing isn't overwritten; a value changed elsewhere (undo, a guide) is shown.
        if b.value != value {
            b.value = value;
            if !b.field.focus_handle(cx).is_focused(window) {
                b.show(cx);
            }
        }
        b.field.clone()
    });
    let frac = ((value - min) / (max - min)).clamp(0., 1.) as f32;
    let drag_id = id.clone();
    let nudge = |id: SharedString, label: &'static str, by: f64| {
        let state = state.clone();
        div()
            .id(id)
            .w(px(18.))
            .text_color(t.muted)
            .cursor_pointer()
            .child(label)
            .on_click(move |_, w, cx| {
                state.update(cx, |b, cx| b.change(snap(b.value + by, range), w, cx))
            })
    };
    let (keys, drag) = (state.clone(), state.clone());
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(nudge(format!("{id}-dec").into(), "−", -step))
        .child(
            div()
                .id(id.clone())
                .tab_index(0)
                .on_key_down(move |e, w, cx| {
                    let page = step.max((max - min) / 10.);
                    keys.update(cx, |b, cx| {
                        let v = match e.keystroke.key.as_str() {
                            "right" | "up" => b.value + step,
                            "left" | "down" => b.value - step,
                            "pageup" => b.value + page,
                            "pagedown" => b.value - page,
                            "home" => min,
                            "end" => max,
                            _ => return,
                        };
                        b.change(snap(v, range), w, cx);
                        cx.stop_propagation();
                    })
                })
                .relative()
                .flex_1()
                .h(px(18.))
                .rounded(px(4.))
                .focus_visible(|s| s.bg(t.hover))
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
                    drag.update(cx, |b, cx| {
                        b.change(snap(min + f * (max - min), range), w, cx)
                    });
                }),
        )
        .child(nudge(format!("{id}-inc").into(), "+", step))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .w(px(78.))
                .h(px(24.))
                .px(px(6.))
                .rounded(px(5.))
                .border_1()
                .border_color(t.border)
                .bg(t.field)
                .child(div().flex_1().min_w_0().child(field))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(t.muted)
                        .child(unit.to_string()),
                ),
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

/// A color typed in RRGGBB (or RGB, doubled), as `#abc` is.
fn typed_color(raw: &str) -> Option<String> {
    let v = raw.trim().trim_start_matches('#').to_uppercase();
    if !v.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match v.len() {
        0 | 6 => Some(v),
        3 => Some(v.chars().flat_map(|c| [c, c]).collect()),
        _ => None,
    }
}

/// What a color field's button beside it does.
enum Clear {
    /// ↺: back to the template's color ("" is it).
    Reset,
    /// ✕: no color, which this names ("None", "Text's").
    None(SharedString),
    /// No button: the color can't be left out.
    Off,
}

/// A color: preset swatches, an RRGGBB field, and a button to reset or clear it.
pub struct ColorField {
    field: Entity<TextField>,
    /// What none shows: the template's color.
    inherited: String,
    clear: Clear,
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
        let sub = cx.subscribe(&field, |_, f, e: &TextFieldEvent, cx| {
            let text = f.read(cx).text().to_string();
            match e {
                // While typing only a whole RRGGBB counts: "abc" may be the start of "abcdef".
                TextFieldEvent::Changed => {
                    let partial = text.trim().trim_start_matches('#').len() == 3;
                    if let Some(v) = typed_color(&text).filter(|_| !partial) {
                        cx.emit(ColorEvent::Changed(v));
                    }
                }
                TextFieldEvent::Submit { .. } => {
                    if let Some(v) = typed_color(&text) {
                        if v != text {
                            f.update(cx, |f, cx| f.set_text(&v, cx));
                        }
                        cx.emit(ColorEvent::Changed(v));
                    }
                }
                _ => return,
            }
            cx.notify();
        });
        Self {
            field,
            inherited: inherited.into(),
            clear: Clear::Reset,
            _sub: sub,
        }
    }

    /// For a color that can be left out, `none` naming what that shows; None for one that
    /// can't. Instead of ↺ back to the template's.
    pub fn clearable(mut self, none: Option<&str>) -> Self {
        self.clear = none.map_or(Clear::Off, |n| Clear::None(n.to_string().into()));
        self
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
            .child(match &self.clear {
                Clear::Reset => div().id("color-reset").w(px(16.)).text_color(t.muted).when(
                    !own.is_empty(),
                    |d| {
                        d.cursor_pointer()
                            .child("↺")
                            .tooltip(tooltip("Reset: go back to the template's value"))
                            .on_click(cx.listener(|this, _, _, cx| this.pick("", cx)))
                    },
                ),
                Clear::None(none) => div()
                    .id("color-clear")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(20.))
                    .rounded(px(5.))
                    .text_color(t.muted)
                    .child(icon("x").size(px(13.)))
                    .tooltip(tooltip(format!("{none}: use no color")))
                    .when(own.is_empty(), |d| d.opacity(0.35))
                    .when(!own.is_empty(), |d| {
                        d.cursor_pointer()
                            .hover(|s| s.bg(t.hover).text_color(t.danger))
                            .on_click(cx.listener(|this, _, _, cx| this.pick("", cx)))
                    }),
                Clear::Off => div().id("color-clear"),
            })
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
    /// The choice ↑↓ (or the pointer) highlight, which ↩ picks.
    selected: usize,
    scroll: gpui::ScrollHandle,
    /// Where the pointer last moved: a list scrolling under a resting pointer doesn't select.
    pointer: gpui::Point<gpui::Pixels>,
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
                    if let Some(v) = this.choices(cx).into_iter().nth(this.selected) {
                        this.pick(v, cx);
                    }
                }
                TextFieldEvent::Up => this.step(-1, cx),
                TextFieldEvent::Down => this.step(1, cx),
                TextFieldEvent::Changed => {
                    this.selected = 0;
                    this.scroll.scroll_to_item(0);
                    cx.notify()
                }
            }),
            cx.observe_global::<super::Thumbnails>(|_, cx| cx.notify()),
        ];
        Self {
            value: value.into(),
            inherited: inherited.into(),
            open: false,
            selected: 0,
            scroll: gpui::ScrollHandle::new(),
            pointer: Default::default(),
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

    /// Moves the highlight `by` choices, wrapping round.
    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.choices(cx).len();
        if n == 0 {
            return;
        }
        self.selected = (self.selected as isize + by).rem_euclid(n as isize) as usize;
        self.scroll.scroll_to_item(self.selected);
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
                    // Opens on the current font.
                    let value = this.value.clone();
                    this.selected = this
                        .choices(cx)
                        .iter()
                        .position(|v| *v == value)
                        .unwrap_or(0);
                    this.scroll.scroll_to_item(this.selected);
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
            let not_found = !self.value.is_empty()
                && super::typst_fonts(cx).is_some_and(|f| !f.contains(&self.value));
            let selected = self.selected;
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
                            .track_scroll(&self.scroll)
                            .when(!listed, |d| {
                                d.child(div().p(px(8.)).text_color(t.muted).child("Listing fonts…"))
                            })
                            .children(choices.into_iter().enumerate().map(|(i, v)| {
                                let f = font_of(&v);
                                let can = drawable.contains(&f);
                                let on = v == self.value;
                                let shown = if on && not_found {
                                    format!("{v} (not found)")
                                } else {
                                    label(&v, &self.inherited)
                                };
                                div()
                                    .id(("font", i))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .px(px(8.))
                                    .py(px(3.))
                                    .cursor_pointer()
                                    .when(on, |d| d.bg(t.active))
                                    .when(i == selected, |d| d.bg(t.hover))
                                    .on_mouse_move(cx.listener(
                                        move |this, e: &gpui::MouseMoveEvent, _, cx| {
                                            let moved =
                                                std::mem::replace(&mut this.pointer, e.position)
                                                    != e.position;
                                            if moved && this.selected != i {
                                                this.selected = i;
                                                cx.notify();
                                            }
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .when(can, |d| {
                                                d.font_family(SharedString::from(f.clone()))
                                            })
                                            .child(shown),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radio_keys_wrap_and_jump() {
        assert_eq!(radio_step(Some(2), 3, "right"), Some(0));
        assert_eq!(radio_step(Some(0), 3, "up"), Some(2));
        assert_eq!(radio_step(None, 3, "down"), Some(1));
        assert_eq!(radio_step(Some(1), 3, "home"), Some(0));
        assert_eq!(radio_step(Some(1), 3, "end"), Some(2));
        assert_eq!(radio_step(Some(1), 3, "a"), None);
        assert_eq!(radio_step(None, 0, "right"), None);
    }

    #[test]
    fn typed_numbers_are_clamped_and_nonsense_kept_out() {
        assert_eq!(typed_number(" 1.23456 ", (0., 3.)), Some(1.235));
        assert_eq!(typed_number("9", (0.25, 3.)), Some(3.));
        assert_eq!(typed_number("-1", (0.25, 3.)), Some(0.25));
        assert_eq!(typed_number("", (0., 3.)), None);
        assert_eq!(typed_number("abc", (0., 3.)), None);
        assert_eq!(typed_number("inf", (0., 3.)), None);
        assert_eq!(snap(1.07, (0.25, 3., 0.05)), 1.05);
    }

    #[test]
    fn short_hex_colors_are_doubled() {
        assert_eq!(typed_color("#abc").as_deref(), Some("AABBCC"));
        assert_eq!(typed_color("1a2B3c").as_deref(), Some("1A2B3C"));
        assert_eq!(typed_color("").as_deref(), Some(""));
        assert_eq!(typed_color("abcd"), None);
        assert_eq!(typed_color("xyz"), None);
    }
}
