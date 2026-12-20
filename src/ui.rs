//! Shared UI pieces: icons, tooltips, buttons.

use std::sync::Arc;

use gpui::{
    AnyView, App, ClickEvent, Div, ElementId, Image, ImageFormat, Img, SharedString, Stateful, Svg,
    Window, div, img, prelude::*, px, svg,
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

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let t = theme();
        div().pl(px(6.)).pt(px(8.)).child(
            div()
                .font_family(UI_FONT)
                .text_size(px(12.))
                .max_w(px(320.))
                .px(px(8.))
                .py(px(5.))
                .rounded(px(7.))
                .bg(t.ink)
                .text_color(t.surface)
                .shadow_md()
                .child(self.0.clone()),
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
    button(id, icon_name)
        .when(active, |d| {
            d.bg(t.active).border_color(t.shell.opacity(0.5))
        })
        .tooltip(tooltip(tip.to_string()))
        .on_click(on_click)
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
    div()
        .id(id)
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

/// A dialog over the window: a title bar with ×, and `content`. Clicks outside it do nothing.
pub fn modal(
    id: &'static str,
    title: &str,
    on_close: impl Fn(&(), &mut Window, &mut App) + 'static,
    content: impl IntoElement,
) -> Stateful<Div> {
    let t = theme();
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
        .child(
            div()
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
                                .child(title.to_string()),
                        )
                        .child(ribbon_button(
                            SharedString::from(format!("{id}-close")),
                            "x",
                            "Close",
                            false,
                            move |_, w, cx| on_close(&(), w, cx),
                        )),
                )
                .child(div().p(px(16.)).child(content)),
        )
}

pub fn row() -> Div {
    div().flex().items_center().gap(px(2.))
}

pub fn stack() -> Div {
    div().flex().flex_col().gap(px(4.))
}
