//! Footnote: asks for a note, then adds its mark at the cursor (or writes the note of a mark
//! already there). Footnotes: every note beside the sentence its mark is in.

use gpui::{
    Context, Entity, EventEmitter, Focusable, SharedString, Subscription, Window, div, prelude::*,
    px,
};
use render::notes::{self, NoteRow};
use theme::{UI_FONT, theme};

use super::{DialogEvent, apply, area, btn, card, disabled, excerpt, field, footer, icon_btn};
use crate::text_field::{TextField, TextFieldEvent};
use crate::ui::{modal, tooltip};

pub struct FootnoteDialog {
    markdown: String,
    cursor: usize,
    /// The mark whose note this writes; none adds a footnote at the cursor.
    label: Option<String>,
    existing: bool,
    note: Entity<TextField>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<DialogEvent> for FootnoteDialog {}

impl FootnoteDialog {
    pub fn new(
        markdown: String,
        cursor: usize,
        label: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let existing = label
            .as_deref()
            .map(|l| notes::note_text(&markdown, l))
            .unwrap_or_default();
        // ↩ saves; ⇧↩ starts a new line.
        let note = cx.new(|cx| {
            let mut f = TextField::new("The footnote's text", cx).multiline(false);
            f.set_text(&existing, cx);
            f
        });
        let _subs = vec![
            cx.subscribe(&note, |this, _, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Submit { .. } => this.submit(cx),
                TextFieldEvent::Cancel => cx.emit(DialogEvent::Close),
                _ => cx.notify(),
            }),
        ];
        note.focus_handle(cx).focus(window, cx);
        Self {
            markdown,
            cursor,
            label,
            existing: !existing.is_empty(),
            note,
            _subs,
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let note = self.note.read(cx).text().to_string();
        if !note.trim().is_empty() {
            let md = &self.markdown;
            match &self.label {
                Some(l) => cx.emit(apply(md, &notes::write_note(md, l, &note), None)),
                None => {
                    let (new, cursor) = notes::insert_footnote(md, self.cursor, &note);
                    cx.emit(apply(md, &new, Some(cursor)));
                }
            }
        }
        cx.emit(DialogEvent::Close);
    }
}

impl Render for FootnoteDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.note.read(cx).text().trim().is_empty();
        let label = if self.existing {
            "Save"
        } else if self.label.is_some() {
            "Add Note"
        } else {
            "Insert"
        };
        modal(
            "footnote-dialog",
            "Footnote",
            cx.listener(|_, _: &(), _, cx| cx.emit(DialogEvent::Close)),
            div()
                .w(px(460.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .font_family(UI_FONT)
                .child(field(
                    "Note",
                    area(&self.note),
                    Some("It goes at the foot of the page. ⇧↩ starts a new line.".into()),
                ))
                .child(footer([
                    div().flex_1().into_any_element(),
                    btn("fn-cancel", "Cancel", false)
                        .tooltip(tooltip("Cancel (Esc)"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                        .into_any_element(),
                    disabled(btn("fn-ok", label, true), empty)
                        .tooltip(tooltip(if self.existing {
                            "Save the footnote (↩)"
                        } else {
                            "Add the footnote (↩)"
                        }))
                        .on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                        .into_any_element(),
                ])),
        )
        .on_submit(cx.listener(|this, _: &(), _, cx| this.submit(cx)))
    }
}

/// All Notes: each footnote as printed, its mark in its sentence beside its note.
pub struct FootnotesDialog {
    rows: Vec<NoteRow>,
}

impl EventEmitter<DialogEvent> for FootnotesDialog {}

impl FootnotesDialog {
    pub fn new(markdown: &str) -> Self {
        Self {
            rows: notes::notes_list(markdown),
        }
    }
}

impl Render for FootnotesDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let head = |s: &'static str| {
            div()
                .text_size(px(12.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(t.muted)
                .child(s)
        };
        let mut grid = div().flex().flex_col().gap(px(6.));
        if !self.rows.is_empty() {
            grid = grid.child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(head("In the text").flex_1())
                    .child(head("Footnote").flex_1()),
            );
        }
        for (i, r) in self.rows.iter().enumerate() {
            let number: SharedString = if r.mark.number > 0 {
                r.mark.number.to_string().into()
            } else {
                "?".into()
            };
            let mark_end = r.mark.range.end;
            let in_text = card(("fn-mark", i))
                .flex_1()
                .tooltip(tooltip("Go to the footnote's mark"))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(DialogEvent::GoTo(mark_end));
                    cx.emit(DialogEvent::Close);
                }))
                .child(excerpt(
                    &r.excerpt,
                    div().text_size(px(10.)).child(number.clone()),
                ));
            let note = match &r.note {
                Some(n) => {
                    let at = n.text_from;
                    card(("fn-note", i))
                        .flex_1()
                        .flex()
                        .gap(px(6.))
                        .tooltip(tooltip("Go to the footnote"))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(DialogEvent::GoTo(at));
                            cx.emit(DialogEvent::Close);
                        }))
                        .child(div().text_color(t.roast).child(number))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .child(n.text.split_whitespace().collect::<Vec<_>>().join(" ")),
                        )
                }
                None => {
                    let label = r.mark.label.clone();
                    card(("fn-note", i))
                        .flex_1()
                        .text_color(t.danger)
                        .tooltip(tooltip("This mark has no footnote: write one"))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(DialogEvent::EditNote(label.clone()))
                        }))
                        .child("No footnote yet. Write one…")
                }
            };
            grid = grid.child(div().flex().gap(px(10.)).child(in_text).child(note));
        }
        if self.rows.is_empty() {
            grid = grid.child(
                div()
                    .text_color(t.muted)
                    .child("No footnotes yet. Add one at the cursor with References → Footnote."),
            );
        }
        modal(
            "footnotes-dialog",
            "Footnotes",
            cx.listener(|_, _: &(), _, cx| cx.emit(DialogEvent::Close)),
            div()
                .w(px(720.))
                .flex()
                .flex_col()
                .font_family(UI_FONT)
                .child(
                    div()
                        .id("fn-list")
                        .max_h(px(460.))
                        .overflow_y_scroll()
                        .child(grid),
                )
                .child(footer([
                    icon_btn("fn-new", "footprints", "New footnote…")
                        .tooltip(tooltip("Add a footnote at the cursor"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::NewFootnote)))
                        .into_any_element(),
                    div().flex_1().into_any_element(),
                    btn("fn-done", "Done", true)
                        .tooltip(tooltip("Done (↩)"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                        .into_any_element(),
                ])),
        )
        .on_submit(cx.listener(|_, _: &(), _, cx| cx.emit(DialogEvent::Close)))
    }
}
