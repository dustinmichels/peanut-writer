//! Asks before deleting a block (from its × in the editor), listing the cross-references that
//! would be left pointing nowhere.

use std::ops::Range;

use gpui::{Context, EventEmitter, Window, div, prelude::*, px};
use render::items;
use render::notes::Excerpt;
use theme::{UI_FONT, theme};

use super::{DialogEvent, apply, btn, card, excerpt, footer};
use crate::ui::{modal, tooltip};

pub struct DeleteBlockDialog {
    markdown: String,
    range: Range<usize>,
    /// What it is: "Figure 2", "this code block".
    name: String,
    /// It has labels (its own, or its figures').
    labelled: bool,
    /// References from outside it: where, the sentence, what they read as.
    mentions: Vec<(Range<usize>, Excerpt, String)>,
}

impl EventEmitter<DialogEvent> for DeleteBlockDialog {}

impl DeleteBlockDialog {
    /// The block at `range` of `markdown`, named `name`, with the labels in it.
    pub fn new(markdown: String, range: Range<usize>, name: String, labels: &[String]) -> Self {
        let scan = items::scan(&markdown);
        let mentions = labels
            .iter()
            .flat_map(|l| {
                let text = scan.ref_text(l);
                items::mentions(&markdown, &scan, l)
                    .into_iter()
                    .filter(|(r, _)| r.end <= range.start || r.start >= range.end)
                    .map(move |(r, e)| (r, e, text.clone()))
            })
            .collect();
        Self {
            markdown,
            range,
            name,
            labelled: !labels.is_empty(),
            mentions,
        }
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        let new = items::delete_block(&self.markdown, self.range.clone());
        cx.emit(apply(&self.markdown, &new, None));
        cx.emit(DialogEvent::Close);
    }
}

impl Render for DeleteBlockDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let mut lead = self.name.clone();
        if let Some(c) = lead.get(..1) {
            lead.replace_range(..1, &c.to_uppercase());
        }
        let n = self.mentions.len();
        let mut body = div()
            .w(px(460.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .font_family(UI_FONT)
            .child(format!("{lead} will be removed from the document."));
        if n > 0 {
            body = body.child(div().text_color(t.danger).child(format!(
                "The text refers to it {}. {} will point to nothing:",
                if n == 1 {
                    "once".to_string()
                } else {
                    format!("{n} times")
                },
                if n == 1 {
                    "That reference"
                } else {
                    "Those references"
                }
            )));
            for (i, (r, e, text)) in self.mentions.iter().enumerate() {
                let at = r.start;
                body = body.child(
                    card(("delete-mention", i))
                        .tooltip(tooltip("Go to this reference"))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(DialogEvent::GoTo(at));
                            cx.emit(DialogEvent::Close);
                        }))
                        .child(excerpt(e, text.clone())),
                );
            }
        } else if self.labelled {
            body = body.child(
                div()
                    .text_color(t.muted)
                    .child("Nothing in the text refers to it."),
            );
        }
        modal(
            "delete-block-dialog",
            &format!("Delete {}?", self.name),
            cx.listener(|_, _: &(), _, cx| cx.emit(DialogEvent::Close)),
            body.child(footer([
                div().flex_1().into_any_element(),
                btn("delete-cancel", "Cancel", false)
                    .tooltip(tooltip("Cancel (Esc)"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                    .into_any_element(),
                btn("delete-ok", "Delete", true)
                    .bg(t.danger)
                    .border_color(t.danger)
                    .tooltip(tooltip("Delete (↩)"))
                    .on_click(cx.listener(|this, _, _, cx| this.remove(cx)))
                    .into_any_element(),
            ])),
        )
        .on_submit(cx.listener(|this, _: &(), _, cx| this.remove(cx)))
    }
}
