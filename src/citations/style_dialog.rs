//! Picks the citation style (front matter's `citation-style`), showing how each writes a
//! citation and its reference list, as Typst writes them for the PDF.

use std::sync::OnceLock;

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontStyle, FontWeight, HighlightStyle,
    KeyDownEvent, SharedString, StyledText, Window, div, prelude::*, px,
};
use render::{Citations, doc};
use theme::{UI_FONT, WRITING_FONT, theme};

use super::hint;
use crate::ui::{icon, modal, tooltip};

pub enum StyleEvent {
    /// The style chosen: one of `render::doc::STYLES` ("apa" is the default).
    SetStyle(String),
    Close,
}

/// What a style (as `render::doc::STYLES` names it) is called.
pub fn style_name(id: &str) -> &str {
    match id {
        "apa" => "APA (7th edition)",
        "chicago-author-date" => "Chicago (author-date)",
        "harvard-cite-them-right" => "Harvard (Cite Them Right)",
        "ieee" => "IEEE",
        "mla" => "MLA (9th edition)",
        "nature" => "Nature",
        "vancouver" => "Vancouver",
        _ => id,
    }
}

type Samples = Vec<Result<Citations, String>>;

/// Each style's sample, in `doc::STYLES`' order, once written (Typst takes a moment).
static SAMPLES: OnceLock<Samples> = OnceLock::new();

pub struct StyleDialog {
    focus: FocusHandle,
    current: String,
}

impl EventEmitter<StyleEvent> for StyleDialog {}

impl Focusable for StyleDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl StyleDialog {
    /// `current`: the front matter's `citation-style` ("" for the default).
    pub fn new(current: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        if SAMPLES.get().is_none() {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .spawn(async move {
                        let mut engine = render::Engine::new();
                        let samples = doc::STYLES.iter().map(|s| engine.style_sample(s)).collect();
                        let _ = SAMPLES.set(samples);
                    })
                    .await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        let current = current.trim().to_lowercase();
        Self {
            focus,
            current: if current.is_empty() {
                doc::STYLES[0].into()
            } else {
                current
            },
        }
    }
}

/// `xs` as one run of text, italic and bold kept.
fn styled(
    xs: &[doc::Inline],
    out: &mut String,
    marks: &mut Vec<(std::ops::Range<usize>, HighlightStyle)>,
) {
    for x in xs {
        let start = out.len();
        out.push_str(&x.text);
        styled(&x.children, out, marks);
        let style = match x.ty {
            doc::EMPH => HighlightStyle {
                font_style: Some(FontStyle::Italic),
                ..Default::default()
            },
            doc::STRONG => HighlightStyle {
                font_weight: Some(FontWeight::BOLD),
                ..Default::default()
            },
            _ => continue,
        };
        if out.len() > start {
            marks.push((start..out.len(), style));
        }
    }
}

fn text(parts: &[&[doc::Inline]], between: &[&str]) -> StyledText {
    let (mut s, mut marks) = (String::new(), Vec::new());
    for (i, p) in parts.iter().enumerate() {
        s.push_str(between.get(i).copied().unwrap_or_default());
        styled(p, &mut s, &mut marks);
    }
    s.push_str(between.get(parts.len()).copied().unwrap_or_default());
    StyledText::new(s).with_highlights(marks)
}

impl Render for StyleDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let samples = SAMPLES.get();
        let rows = doc::STYLES.iter().enumerate().map(|(i, &id)| {
            let on = self.current == id;
            let sample = match samples.map(|s| &s[i]) {
                None => div().text_color(t.muted).child("Writing a sample…"),
                Some(Err(e)) => div().text_color(t.danger).child(e.clone()),
                Some(Ok(c)) => div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .font_family(WRITING_FONT)
                    .child(div().child(text(
                        &[
                            c.cites.first().map_or(&[][..], |x| x),
                            c.cites.get(1).map_or(&[][..], |x| x),
                        ],
                        &["As shown ", ", and before ", "."],
                    )))
                    .children(c.entries.iter().map(|e| {
                        div()
                            .pl(px(12.))
                            .text_size(px(12.))
                            .text_color(t.quote)
                            .child(text(&[e], &[]))
                    })),
            };
            div()
                .id(SharedString::from(format!("style-{id}")))
                .flex()
                .gap(px(10.))
                .p(px(10.))
                .rounded(px(8.))
                .border_1()
                .border_color(if on { t.accent } else { t.border })
                .when(on, |d| d.bg(t.active))
                .cursor_pointer()
                .hover(|s| s.bg(t.cream))
                .tooltip(tooltip(format!("Use {}", style_name(id))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.current = id.into();
                    cx.emit(StyleEvent::SetStyle(id.into()));
                }))
                .child(
                    div()
                        .w(px(18.))
                        .flex_none()
                        .when(on, |d| d.child(icon("check"))),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.roast)
                                .child(style_name(id).to_string()),
                        )
                        .child(sample),
                )
        });
        modal(
            "style-dialog",
            "Citation style",
            cx.listener(|_, _: &(), _, cx| cx.emit(StyleEvent::Close)),
            div()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                    if e.keystroke.key == "escape" {
                        cx.emit(StyleEvent::Close)
                    }
                }))
                .w(px(600.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .font_family(UI_FONT)
                .child(
                    div()
                        .id("style-list")
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .max_h(px(480.))
                        .overflow_y_scroll()
                        .children(rows),
                )
                .child(hint(
                    "Set as citation-style in the document's front matter. Citations read [@key] in the text; the reference list goes at the end, or where a line holds [References].",
                )),
        )
    }
}
