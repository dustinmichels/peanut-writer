//! A little handheld for bossing Peanut around (PeanutPad.vue): pick a trick on the green
//! screen and press the action key (↑ ↓ and Enter work too). It floats over the window and
//! can be dragged by its case; Esc or × puts it away.

use std::{cell::Cell, rc::Rc, time::Instant};

use gpui::{
    App, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent,
    SharedString, Subscription, Window, canvas, div, prelude::*, px, rgb,
};
use theme::{MONO_FONT, UI_FONT, theme};

use super::{Peanut, TRICKS};
use crate::ui::icon;

pub enum ControllerEvent {
    Close,
}

/// Lines of the trick list the screen shows at once.
const LINES: usize = 5;

pub struct PeanutController {
    peanut: Entity<Peanut>,
    focus: FocusHandle,
    selected: usize,
    /// First list line shown.
    top: usize,
    /// Its top left once dragged; until then it sits bottom right.
    pos: Option<Point<Pixels>>,
    /// While dragging, where the case was grabbed, from its top left.
    grab: Option<Point<Pixels>>,
    case: Rc<Cell<Bounds<Pixels>>>,
    /// The key held, so its button looks pressed too.
    pressed: Option<&'static str>,
    /// The line just ordered and when, to blink it.
    flash: Option<(usize, Instant)>,
    wheeled: f32,
    _observe: Subscription,
}

impl EventEmitter<ControllerEvent> for PeanutController {}

impl Focusable for PeanutController {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn lcd() -> Hsla {
    rgb(0xc2d19a).into()
}
fn lcd_ink() -> Hsla {
    rgb(0x2a3d1c).into()
}
fn lcd_dim() -> Hsla {
    rgb(0x5f7a43).into()
}

impl PeanutController {
    /// Drives `peanut`; takes the focus so its keys work at once.
    pub fn new(peanut: Entity<Peanut>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            _observe: cx.observe(&peanut, |_, _, cx| cx.notify()),
            peanut,
            focus,
            selected: 0,
            top: 0,
            pos: None,
            grab: None,
            case: Rc::default(),
            pressed: None,
            flash: None,
            wheeled: 0.,
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = TRICKS.len() as isize;
        self.selected = (self.selected as isize + by).rem_euclid(n) as usize;
        if self.selected < self.top {
            self.top = self.selected;
        } else if self.selected >= self.top + LINES {
            self.top = self.selected + 1 - LINES;
        }
        cx.notify();
    }

    fn go(&mut self, cx: &mut Context<Self>) {
        let trick = TRICKS[self.selected];
        self.flash = Some((self.selected, Instant::now()));
        self.peanut.update(cx, |p, cx| p.order(trick, cx));
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let m = &e.keystroke.modifiers;
        if m.platform || m.control || m.alt {
            return;
        }
        self.pressed = match e.keystroke.key.as_str() {
            "up" => {
                self.step(-1, cx);
                Some("up")
            }
            "down" => {
                self.step(1, cx);
                Some("down")
            }
            "enter" => {
                self.go(cx);
                Some("go")
            }
            "escape" => {
                cx.emit(ControllerEvent::Close);
                None
            }
            _ => return,
        };
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for PeanutController {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let peanut = self.peanut.read(cx);
        let doing = peanut.doing();
        let next = peanut.next();
        let left = peanut.left();
        // Blink the chosen line twice (140 ms each).
        let flashing = self.flash.and_then(|(i, at)| {
            let ms = at.elapsed().as_millis();
            (ms < 560).then_some((i, ms / 140 % 2 == 0))
        });
        if flashing.is_some() {
            window.request_animation_frame();
        }
        // Blinking at 1 Hz; while he's busy the Peanut's frames redraw us.
        let blink_on = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .is_ok_and(|d| d.as_millis() / 500 % 2 == 0);
        let pressed = self.pressed;
        // A key on the case: stops its press from starting a drag.
        let key_button = |id: &'static str, down: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .cursor_pointer()
                .when(down, |d| d.mt(px(2.)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let arrow = |id: &'static str, name: &str, down: bool| {
            key_button(id, down)
                .w(px(34.))
                .h(px(24.))
                .bg(t.panel)
                .border_1()
                .border_color(t.border_strong)
                .when(!down, |d| d.border_b_2())
                .hover(|s| s.bg(t.hover))
                .child(icon(name).size(px(14.)).text_color(t.ink))
        };

        let list = (self.top..(self.top + LINES).min(TRICKS.len())).map(|i| {
            let on = i == self.selected;
            let white = flashing.is_some_and(|(f, w)| f == i && w);
            div()
                .id(("trick", i))
                .px(px(4.))
                .rounded(px(3.))
                .cursor_pointer()
                .when(on, |d| d.bg(lcd_ink()).text_color(lcd()))
                .when(white, |d| d.bg(gpui::white()).text_color(lcd_ink()))
                .child(TRICKS[i].label())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = i;
                    this.go(cx);
                }))
        });
        let more_up = self.top > 0;
        let more_down = self.top + LINES < TRICKS.len();

        let case = self.case.clone();
        let screen = div()
            // 6 top + 20 status + 4 rule + 5 × 17 lines + 4 bottom.
            .h(px(119.))
            .flex()
            .flex_col()
            .pt(px(6.))
            .px(px(4.))
            .pb(px(4.))
            .bg(lcd())
            .rounded(px(6.))
            .rounded_br(px(16.))
            .font_family(MONO_FONT)
            .text_size(px(11.))
            .line_height(px(17.))
            .text_color(lcd_ink())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(4.))
                    .pb(px(3.))
                    .text_size(px(10.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(
                        div()
                            .flex_none()
                            .size(px(5.))
                            .rounded_full()
                            .bg(lcd_dim())
                            .opacity(if doing.is_none() {
                                0.4
                            } else if blink_on {
                                1.
                            } else {
                                0.
                            }),
                    )
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::BOLD)
                            .child(doing.unwrap_or("Ready")),
                    )
                    .when_some(next, |d, n| {
                        d.child(
                            div()
                                .text_color(lcd_dim())
                                .child(SharedString::from(format!("then {n}"))),
                        )
                    }),
            )
            .child(
                // The countdown runs out along the rule under the status line.
                div()
                    .h(px(2.))
                    .mx(px(4.))
                    .mb(px(2.))
                    .bg(lcd_ink().opacity(0.25))
                    .when_some(left, |d, l| {
                        d.child(div().h_full().w(gpui::relative(l)).bg(lcd_ink()))
                    }),
            )
            .child(
                div()
                    .id("tricks")
                    .relative()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                        // A line per notch; a trackpad's small deltas add up to one.
                        this.wheeled += f32::from(e.delta.pixel_delta(px(20.)).y);
                        if this.wheeled.abs() >= 30. {
                            this.step(if this.wheeled > 0. { -1 } else { 1 }, cx);
                            this.wheeled = 0.;
                        }
                    }))
                    .children(list)
                    .when(more_up && blink_on, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(1.))
                                .right(px(3.))
                                .text_size(px(7.))
                                .text_color(lcd_dim())
                                .child("▲"),
                        )
                    })
                    .when(more_down && blink_on, |d| {
                        d.child(
                            div()
                                .absolute()
                                .bottom(px(1.))
                                .right(px(3.))
                                .text_size(px(7.))
                                .text_color(lcd_dim())
                                .child("▼"),
                        )
                    }),
            );

        let mut pad = div()
            .id("peanut-controller")
            .track_focus(&self.focus)
            .absolute()
            .w(px(240.))
            .pt(px(6.))
            .px(px(12.))
            .pb(px(14.))
            .bg(t.surface)
            .border_1()
            .border_color(t.border_strong)
            .rounded(px(14.))
            .rounded_br(px(34.))
            .shadow_lg()
            .text_color(t.muted)
            .font_family(UI_FONT)
            .cursor_grab()
            .occlude()
            .on_key_down(cx.listener(|this, e, _, cx| this.key(e, cx)))
            .on_key_up(cx.listener(|this, _, _, cx| {
                this.pressed = None;
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    this.grab = Some(e.position - this.case.get().origin);
                    cx.notify();
                }),
            )
            .child(
                canvas(move |b, _, _| case.set(b), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(20.))
                    .mb(px(4.))
                    // The grip: a few dots.
                    .child(
                        div().flex().gap(px(2.)).children(
                            (0..3).map(|_| div().size(px(2.)).rounded_full().bg(t.marks)),
                        ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.))
                            .font_weight(gpui::FontWeight::BOLD)
                            .child("Peanut"),
                    )
                    .child(
                        div()
                            .id("controller-close")
                            .w(px(16.))
                            .flex()
                            .justify_center()
                            .text_size(px(15.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.hover).text_color(t.ink))
                            .tooltip(crate::ui::tooltip("Put away (Esc)"))
                            .child("×")
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ControllerEvent::Close))),
                    ),
            )
            .child(screen)
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .mt(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                arrow("controller-up", "chevron-up", pressed == Some("up"))
                                    .tooltip(crate::ui::tooltip("Previous trick (↑)"))
                                    .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
                            )
                            .child(
                                arrow("controller-down", "chevron-down", pressed == Some("down"))
                                    .tooltip(crate::ui::tooltip("Next trick (↓)"))
                                    .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
                            ),
                    )
                    .child(
                        key_button("controller-go", pressed == Some("go"))
                            .flex_1()
                            .h(px(52.))
                            .rounded_br(px(22.))
                            .bg(t.accent)
                            .when(pressed != Some("go"), |d| {
                                d.border_b_2().border_color(gpui::black().opacity(0.18))
                            })
                            .hover(|s| s.opacity(0.92))
                            .tooltip(crate::ui::tooltip("Do the trick (Enter)"))
                            .text_size(px(18.))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.surface)
                            .child("↵")
                            .on_click(cx.listener(|this, _, _, cx| this.go(cx))),
                    ),
            );
        pad = match self.pos {
            Some(p) => pad.left(p.x).top(p.y),
            None => pad.right(px(28.)).bottom(px(44.)),
        };
        if self.grab.is_some() {
            // Dragging: follow the mouse anywhere in the window, kept inside it.
            let this = cx.entity().downgrade();
            pad = pad.child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let moving = this.clone();
                        window.on_mouse_event(move |e: &MouseMoveEvent, _, window, cx| {
                            let view = window.viewport_size();
                            moving
                                .update(cx, |c, cx| {
                                    let (Some(grab), size) = (c.grab, c.case.get().size) else {
                                        return;
                                    };
                                    if e.pressed_button != Some(MouseButton::Left) {
                                        c.grab = None;
                                    } else {
                                        let p = e.position - grab;
                                        c.pos = Some(gpui::point(
                                            p.x.clamp(
                                                px(0.),
                                                (view.width - size.width).max(px(0.)),
                                            ),
                                            p.y.clamp(
                                                px(0.),
                                                (view.height - size.height).max(px(0.)),
                                            ),
                                        ));
                                    }
                                    cx.notify();
                                })
                                .ok();
                        });
                        let up = this.clone();
                        window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                            up.update(cx, |c, cx| {
                                c.grab = None;
                                cx.notify();
                            })
                            .ok();
                        });
                    },
                )
                .absolute()
                .size_0(),
            );
        }
        pad
    }
}
