//! Shared UI pieces: icons, tooltips, buttons.

use std::{rc::Rc, sync::Arc};

use gpui::{
    AnyElement, AnyView, App, ClickEvent, Div, ElementId, FocusHandle, Image, ImageFormat, Img,
    KeyBinding, KeyDownEvent, MouseButton, SharedString, Stateful, Svg, Window, actions, div, img,
    prelude::*, px, svg,
};
use theme::{UI_FONT, theme};

pub fn icon(name: &str) -> Svg {
    svg()
        .path(SharedString::from(format!("icons/{name}.svg")))
        .size(px(16.))
        .flex_none()
        .text_color(theme().accent_ink)
}

pub fn peanut() -> Img {
    img(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        crate::assets::PEANUT_SVG.to_vec(),
    )))
}

struct Tooltip(SharedString);

/// A tip reads "Name (⇧⌘X)" or "Name: what it does (⇧⌘X)": (name, what it does, shortcut keys).
/// A trailing "(…)" is the shortcut only when it's modifiers and a key, or a lone special key.
fn tip_parts(text: &str) -> (&str, &str, Vec<String>) {
    const SPECIAL: [&str; 9] = ["Esc", "Space", "↩", "⇥", "⌫", "←", "→", "↑", "↓"];
    let mut t = text.trim();
    let mut keys = Vec::new();
    if let Some(inner) = t.strip_suffix(')')
        && let Some(open) = inner.rfind('(')
    {
        let shortcut = &inner[open + 1..];
        let key = shortcut.trim_start_matches(['⌃', '⌥', '⇧', '⌘']);
        let mods = &shortcut[..shortcut.len() - key.len()];
        let plain_key = (1..=2).contains(&key.chars().count())
            && !key.contains(|c: char| c.is_whitespace() || c == '(' || c == ')');
        if SPECIAL.contains(&key) || (!mods.is_empty() && plain_key) {
            keys = mods.chars().map(String::from).collect();
            keys.push(key.to_string());
            t = inner[..open].trim_end();
        }
    }
    match t.find(": ") {
        Some(i) if i > 0 && i < 40 => (&t[..i], &t[i + 2..], keys),
        _ => (t, "", keys),
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let t = theme();
        let (name, more, keys) = tip_parts(&self.0);
        div().pl(px(6.)).pt(px(8.)).child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .font_family(UI_FONT)
                .text_size(px(12.))
                .max_w(px(320.))
                .px(px(8.))
                .py(px(5.))
                .rounded(px(7.))
                .bg(t.ink)
                .text_color(t.surface)
                .shadow_md()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(name.to_string()),
                        )
                        .when(!keys.is_empty(), |d| {
                            d.child(div().flex().gap(px(2.)).children(keys.into_iter().map(|k| {
                                div()
                                    .px(px(4.))
                                    .rounded(px(3.))
                                    .border_1()
                                    .border_color(t.surface.opacity(0.35))
                                    .text_size(px(10.5))
                                    .child(k)
                            })))
                        }),
                )
                .when(!more.is_empty(), |d| {
                    d.child(div().opacity(0.8).child(more.to_string()))
                }),
        )
    }
}

pub fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tooltip(text.clone())).into()
}

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A small ribbon or title bar button: an icon, maybe a label.
pub fn button(id: impl Into<ElementId>, icon_name: &str) -> Stateful<Div> {
    let t = theme();
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(26.))
        .min_w(px(28.))
        .px(px(6.))
        .rounded(px(7.))
        .border_1()
        .border_color(gpui::transparent_black())
        .text_color(t.ink)
        .cursor_pointer()
        .hover(|s| s.bg(t.hover))
        .child(icon(icon_name))
}

pub fn ribbon_button(
    id: impl Into<ElementId>,
    icon_name: &str,
    tip: &str,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let t = theme();
    keyboard(button(id, icon_name))
        .when(active, |d| {
            d.bg(t.active).border_color(t.shell.opacity(0.5))
        })
        .tooltip(tooltip(tip.to_string()))
        .on_click(on_click)
}

/// A ribbon button is a tab stop that ↩ and Space press, but a mouse click leaves the
/// keyboard where it was (the editor), as the old app's `@mousedown.prevent` did.
pub fn keyboard(d: Stateful<Div>) -> Stateful<Div> {
    let t = theme();
    d.tab_index(0)
        .focus_visible(|s| s.border_color(t.accent))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

/// Greys out a button made by [`ribbon_button`] or [`big_button`]: no hover, no pointer, no
/// click, no tab stop. A cover over it takes the pointer (gpui allows only one hover style).
pub trait Disable {
    fn disabled(self, disabled: bool) -> Self;
}

impl Disable for Stateful<Div> {
    fn disabled(self, disabled: bool) -> Self {
        self.when(disabled, |d| {
            d.opacity(0.4)
                .tab_stop(false)
                .relative()
                .child(div().absolute().inset_0().occlude().cursor_default())
        })
    }
}

/// A big ribbon button: icon above a label.
pub fn big_button(
    id: impl Into<ElementId>,
    icon_name: &str,
    label: &str,
    tip: &str,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let t = theme();
    let on_click: OnClick = Box::new(on_click);
    keyboard(div().id(id))
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .h(px(62.))
        .min_w(px(58.))
        .px(px(8.))
        .rounded(px(7.))
        .border_1()
        .border_color(gpui::transparent_black())
        .text_size(px(11.5))
        .text_color(t.ink)
        .cursor_pointer()
        .hover(|s| s.bg(t.hover))
        .when(active, |d| {
            d.bg(t.active).border_color(t.shell.opacity(0.5))
        })
        .child(icon(icon_name).size(px(24.)))
        .child(label.to_string())
        .tooltip(tooltip(tip.to_string()))
        .on_click(move |e, w, cx| on_click(e, w, cx))
}

/// A ribbon group: its buttons, with a small caption underneath and a rule on the right.
pub fn group(label: &str, content: impl IntoElement) -> Div {
    let t = theme();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .h_full()
        .px(px(10.))
        .border_r_1()
        .border_color(t.border)
        .child(div().flex().flex_1().items_center().child(content))
        .child(
            div()
                .flex()
                .justify_center()
                .pb(px(5.))
                .text_size(px(11.))
                .text_color(t.muted)
                .child(label.to_string()),
        )
}

actions!(modal, [Close, Submit, FocusNext, FocusPrevious]);

pub fn init(cx: &mut App) {
    let c = Some("Modal");
    cx.bind_keys([
        // ⇥ walks the ribbon's buttons (and on to the window's other tab stops).
        KeyBinding::new("tab", FocusNext, Some("Ribbon")),
        KeyBinding::new("shift-tab", FocusPrevious, Some("Ribbon")),
        KeyBinding::new("escape", Close, c),
        // A field's own ↩ (submit, new line) wins over plain ↩ here.
        KeyBinding::new("enter", Submit, c),
        KeyBinding::new("cmd-enter", Submit, c),
        KeyBinding::new("tab", FocusNext, c),
        KeyBinding::new("shift-tab", FocusPrevious, c),
    ]);
}

type Handler = Rc<dyn Fn(&(), &mut Window, &mut App)>;
type KeyHandler = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

/// A dialog over the window: a title bar with ×, and `content`. Esc, × and a click outside it
/// close it; ⌘↩ (and ↩ with no field focused) runs [`Modal::on_submit`]; Tab and ⇧Tab go
/// round its fields. It takes the keyboard when it opens unless a field of it already has it,
/// and gives it back on closing.
pub fn modal(
    id: &'static str,
    title: &str,
    on_close: impl Fn(&(), &mut Window, &mut App) + 'static,
    content: impl IntoElement,
) -> Modal {
    Modal {
        id,
        title: title.to_string().into(),
        on_close: Rc::new(on_close),
        on_submit: None,
        on_key: None,
        content: content.into_any_element(),
    }
}

#[derive(IntoElement)]
pub struct Modal {
    id: &'static str,
    title: SharedString,
    on_close: Handler,
    on_submit: Option<Handler>,
    on_key: Option<KeyHandler>,
    content: AnyElement,
}

impl Modal {
    /// What ⌘↩ (or ↩ outside a field) does: the dialog's default button.
    pub fn on_submit(mut self, f: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }

    /// Keys anywhere in the dialog its own actions don't take (↑↓ over a list, say).
    pub fn on_key_down(
        mut self,
        f: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_key = Some(Rc::new(f));
        self
    }
}

/// The dialog's own focus, and what had the focus before it took it.
struct ModalFocus {
    focus: FocusHandle,
    before: Option<FocusHandle>,
}

/// Moves the focus to the next (or previous) tab stop inside `panel`, wrapping round.
fn cycle_focus(panel: &FocusHandle, forward: bool, window: &mut Window, cx: &mut App) {
    let start = window.focused(cx);
    // Tab stops are the window's: skip those outside the dialog (find bar, …).
    for _ in 0..64 {
        if forward {
            window.focus_next(cx)
        } else {
            window.focus_prev(cx)
        }
        let now = window.focused(cx);
        if now
            .as_ref()
            .is_some_and(|f| f != panel && panel.contains(f, window))
        {
            return;
        }
        if now == start {
            break;
        }
    }
    if let Some(start) = start {
        start.focus(window, cx)
    }
}

impl RenderOnce for Modal {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = theme();
        let id = self.id;
        let state = window.use_keyed_state(SharedString::from(format!("{id}-focus")), cx, {
            |window, cx| {
                let this: gpui::WeakEntity<ModalFocus> = cx.weak_entity();
                // After this frame, when the dialog's fields are known.
                window.defer(cx, move |window, cx| {
                    let Some(this) = this.upgrade() else { return };
                    let focus = this.read(cx).focus.clone();
                    if !focus.contains_focused(window, cx) {
                        let before = window.focused(cx);
                        focus.focus(window, cx);
                        this.update(cx, |s, _| s.before = before);
                    }
                });
                let win = window.window_handle();
                cx.on_release(move |s: &mut ModalFocus, cx| {
                    let (Some(before), focus) = (s.before.take(), s.focus.clone()) else {
                        return;
                    };
                    cx.defer(move |cx| {
                        win.update(cx, |_, window, cx| {
                            if window.focused(cx).is_none_or(|f| f == focus) {
                                before.focus(window, cx)
                            }
                        })
                        .ok();
                    });
                })
                .detach();
                ModalFocus {
                    focus: cx.focus_handle(),
                    before: None,
                }
            }
        });
        let focus = state.read(cx).focus.clone();
        let on_close = self.on_close;
        let panel = div()
            .track_focus(&focus)
            .key_context("Modal")
            .on_action({
                let on_close = on_close.clone();
                move |_: &Close, w, cx| on_close(&(), w, cx)
            })
            .on_action({
                let focus = focus.clone();
                move |_: &FocusNext, w, cx| cycle_focus(&focus, true, w, cx)
            })
            .on_action({
                let focus = focus.clone();
                move |_: &FocusPrevious, w, cx| cycle_focus(&focus, false, w, cx)
            })
            .when_some(self.on_submit, |d, f| {
                d.on_action(move |_: &Submit, w, cx| f(&(), w, cx))
            })
            .when_some(self.on_key, |d, f| {
                d.on_key_down(move |e, w, cx| f(e, w, cx))
            });
        div()
            .id(id)
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(90.))
            .bg(t.overlay)
            .occlude()
            .on_mouse_down(MouseButton::Left, {
                let on_close = on_close.clone();
                move |_, w, cx| on_close(&(), w, cx)
            })
            .child(
                panel
                    .occlude()
                    .flex()
                    .flex_col()
                    .min_w(px(520.))
                    .rounded(px(12.))
                    .bg(t.surface)
                    .border_1()
                    .border_color(t.border)
                    .shadow_lg()
                    .text_size(px(14.))
                    .text_color(t.ink)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(px(44.))
                            .px(px(16.))
                            .border_b_1()
                            .border_color(t.border)
                            .child(
                                div()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.roast)
                                    .child(self.title),
                            )
                            .child(
                                ribbon_button(
                                    SharedString::from(format!("{id}-close")),
                                    "x",
                                    "Close (Esc)",
                                    false,
                                    move |_, w, cx| on_close(&(), w, cx),
                                )
                                // Esc closes; Tab goes round the dialog's fields only.
                                .tab_stop(false),
                            ),
                    )
                    .child(div().p(px(16.)).child(self.content)),
            )
    }
}

pub fn row() -> Div {
    div().flex().items_center().gap(px(2.))
}

pub fn stack() -> Div {
    div().flex().flex_col().gap(px(4.))
}

#[cfg(test)]
mod tests {
    use super::tip_parts;

    /// A dialog with a field, counting closes and submits.
    struct Dialog {
        field: gpui::Entity<crate::text_field::TextField>,
        closed: usize,
        submitted: usize,
    }

    impl gpui::Render for Dialog {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            super::modal(
                "test",
                "Test",
                cx.listener(|this, _: &(), _, _| this.closed += 1),
                self.field.clone(),
            )
            .on_submit(cx.listener(|this, _: &(), _, _| this.submitted += 1))
        }
    }

    fn open(
        focus_field: bool,
        cx: &mut gpui::TestAppContext,
    ) -> (gpui::Entity<Dialog>, &mut gpui::VisualTestContext) {
        use gpui::{AppContext, Focusable};
        cx.update(|cx| {
            crate::text_field::init(cx);
            super::init(cx);
        });
        let (d, cx) = cx.add_window_view(|window, cx| {
            let field = cx.new(|cx| crate::text_field::TextField::new("", cx));
            if focus_field {
                field.focus_handle(cx).focus(window, cx);
            }
            Dialog {
                field,
                closed: 0,
                submitted: 0,
            }
        });
        cx.run_until_parked();
        (d, cx)
    }

    fn counts(d: &gpui::Entity<Dialog>, cx: &mut gpui::VisualTestContext) -> (usize, usize) {
        d.read_with(cx, |d, _| (d.closed, d.submitted))
    }

    #[gpui::test]
    fn modal_keys_in_a_field(cx: &mut gpui::TestAppContext) {
        use gpui::Focusable;
        let (d, cx) = open(true, cx);
        // ↩ is the field's; ⌘↩ submits the dialog; Tab round one field stays in it.
        cx.simulate_keystrokes("enter");
        assert_eq!(counts(&d, cx), (0, 0));
        cx.simulate_keystrokes("cmd-enter");
        assert_eq!(counts(&d, cx), (0, 1));
        cx.simulate_keystrokes("tab");
        let field = d.read_with(cx, |d, _| d.field.clone());
        assert!(cx.update(|window, cx| field.focus_handle(cx).is_focused(window)));
    }

    #[gpui::test]
    fn modal_takes_the_keyboard(cx: &mut gpui::TestAppContext) {
        let (d, cx) = open(false, cx);
        // Nothing focused in it: the dialog has the keys, ↩ submits, Esc closes.
        cx.simulate_keystrokes("enter");
        assert_eq!(counts(&d, cx), (0, 1));
        cx.simulate_keystrokes("escape");
        assert_eq!(counts(&d, cx), (1, 1));
    }

    #[test]
    fn tooltip_splits_name_description_and_keys() {
        let keys = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            tip_parts("Sync Files: save, then copy (⇧⌘Y)"),
            ("Sync Files", "save, then copy", keys(&["⇧", "⌘", "Y"]))
        );
        assert_eq!(tip_parts("Cancel (Esc)"), ("Cancel", "", keys(&["Esc"])));
        assert_eq!(tip_parts("Save (⌘S)"), ("Save", "", keys(&["⌘", "S"])));
        // Words in parentheses stay text.
        assert_eq!(
            tip_parts("Open version “A” (May 3)"),
            ("Open version “A” (May 3)", "", vec![])
        );
        assert_eq!(
            tip_parts("Zoom in (⌘=)"),
            ("Zoom in", "", keys(&["⌘", "="]))
        );
    }
}
