//! The dialogs for figures, tables, equations, cross-references, links and footnotes (the
//! original's components/dialogs). Each is opened on the document's Markdown and emits
//! [`DialogEvent`]s: the Markdown to write, where to go, which dialog to open next.

mod crossref;
mod delete;
mod equation;
mod figure;
mod files;
mod footnote;
mod link;
mod picture;
mod table;

use std::ops::Range;

use gpui::{AnyElement, Div, ElementId, Entity, SharedString, Stateful, div, prelude::*, px};
use theme::theme;

pub use crossref::CrossRefDialog;
pub use delete::DeleteBlockDialog;
pub use equation::EquationDialog;
pub use figure::FigureDialog;
pub use footnote::{FootnoteDialog, FootnotesDialog};
pub use link::LinkDialog;
pub use picture::{InsertPictureDialog, add_files, new_figure};
pub use table::{PasteTableDialog, TableDialog, TableSizePicked, TableSizePicker};

use crate::text_field::TextField;

pub enum DialogEvent {
    /// Replace `range` of the Markdown the dialog was opened on with `text`, as one undoable
    /// edit; the cursor goes to `cursor` (an offset in the new Markdown) when given.
    Apply {
        range: Range<usize>,
        text: String,
        cursor: Option<usize>,
    },
    /// Insert a block (a figure, table, equation) at the cursor, on lines of its own; the
    /// cursor then goes to `cursor` (an offset in `text`) when given.
    Insert {
        text: String,
        cursor: Option<usize>,
    },
    /// Put the cursor at this offset of the Markdown and show it.
    GoTo(usize),
    /// Open the Footnote dialog to add a footnote at the cursor (sent after an `Apply` that put
    /// the cursor in a caption).
    NewFootnote,
    /// Open the Citation dialog at the cursor (likewise).
    NewCitation,
    /// Open the Citation dialog on the citation at the cursor (likewise).
    EditCitation,
    /// Open the Footnote dialog on this mark's note.
    EditNote(String),
    /// Open the Table dialog on these cells (pasted ones), to insert them.
    EditTable(render::tables::Table),
    Close,
}

/// The `Apply` making `old` into `new`.
fn apply(old: &str, new: &str, cursor: Option<usize>) -> DialogEvent {
    let (range, text) = render::items::diff(old, new);
    DialogEvent::Apply {
        range,
        text,
        cursor,
    }
}

/// A labelled form field: its label, its control, a hint under it.
fn field(
    label: impl Into<SharedString>,
    control: impl IntoElement,
    hint: Option<SharedString>,
) -> Div {
    let t = theme();
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(12.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(t.quote)
                .child(label.into()),
        )
        .child(control)
        .when_some(hint, |d, h| {
            d.child(div().text_size(px(12.)).text_color(t.muted).child(h))
        })
}

/// A text field in its box.
fn input(f: &Entity<TextField>) -> Div {
    let t = theme();
    div()
        .h(px(30.))
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .border_1()
        .border_color(t.border)
        .bg(t.field)
        .child(f.clone())
}

/// A multiline text field in its box, growing with its text.
fn area(f: &Entity<TextField>) -> Div {
    let t = theme();
    div()
        .px(px(8.))
        .py(px(5.))
        .flex()
        .rounded(px(6.))
        .border_1()
        .border_color(t.border)
        .bg(t.field)
        .child(f.clone())
}

/// A footer button; `primary` is the dialog's default.
fn btn(id: impl Into<ElementId>, label: impl Into<SharedString>, primary: bool) -> Stateful<Div> {
    let t = theme();
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .h(px(30.))
        .px(px(12.))
        .rounded(px(7.))
        .border_1()
        .cursor_pointer()
        .map(|d| {
            if primary {
                d.bg(t.accent)
                    .border_color(t.accent)
                    .text_color(gpui::white())
            } else {
                d.border_color(t.border)
                    .text_color(t.ink)
                    .hover(|s| s.bg(t.hover))
            }
        })
        .child(label.into())
}

/// A button with an icon first.
fn icon_btn(id: impl Into<ElementId>, icon: &str, label: impl Into<SharedString>) -> Stateful<Div> {
    btn(id, label, false)
        .child(crate::ui::icon(icon).size(px(14.)))
        .flex_row_reverse()
}

/// A dimmed button that does nothing.
fn disabled(d: Stateful<Div>, off: bool) -> Stateful<Div> {
    d.when(off, |d| d.opacity(0.4).cursor_default())
}

/// A segmented choice's button.
fn seg(id: impl Into<ElementId>, label: impl IntoElement, on: bool) -> Stateful<Div> {
    let t = theme();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .min_w(px(28.))
        .h(px(26.))
        .px(px(8.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|s| s.bg(t.hover))
        .when(on, |d| d.bg(t.active).text_color(t.roast))
        .child(label)
}

/// Segmented buttons in their frame.
fn segs() -> Div {
    let t = theme();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(1.))
        .p(px(2.))
        .rounded(px(9.))
        .bg(t.panel)
        .border_1()
        .border_color(t.border)
}

/// A checkbox and its label.
fn check(id: impl Into<ElementId>, label: &str, on: bool) -> Stateful<Div> {
    let t = theme();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(16.))
                .rounded(px(4.))
                .border_1()
                .border_color(if on { t.accent } else { t.border_strong })
                .when(on, |d| {
                    d.bg(t.accent).child(
                        crate::ui::icon("check")
                            .size(px(12.))
                            .text_color(gpui::white()),
                    )
                }),
        )
        .child(label.to_string())
}

/// The dialog's buttons, right-aligned unless a spacer (`div().flex_1()`) comes first.
fn footer(children: impl IntoIterator<Item = AnyElement>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .pt(px(12.))
        .children(children)
}

/// A sentence quoted around a place in it, the place shown as `mid`.
fn excerpt(e: &render::notes::Excerpt, mid: impl IntoElement) -> Div {
    let t = theme();
    div()
        .flex()
        .flex_wrap()
        .text_size(px(12.5))
        .text_color(t.muted)
        .child(e.before.clone())
        .child(
            div()
                .px(px(3.))
                .rounded(px(4.))
                .bg(t.active)
                .text_color(t.roast)
                .child(mid),
        )
        .child(e.after.clone())
}

/// A row of a list one can click.
fn card(id: impl Into<ElementId>) -> Stateful<Div> {
    let t = theme();
    div()
        .id(id)
        .px(px(10.))
        .py(px(8.))
        .rounded(px(10.))
        .border_1()
        .border_color(t.border)
        .bg(t.field)
        .cursor_pointer()
        .hover(|s| s.border_color(t.shell))
}

/// A caption's citations, which its field shows as tags.
fn caption_tags(text: &str) -> Vec<Range<usize>> {
    crate::citations::refs::citations(text)
        .into_iter()
        .map(|c| c.from..c.to)
        .collect()
}

/// Where the cursor is in a caption field's trimmed text.
fn caret(f: &TextField) -> usize {
    let text = f.text();
    let lead = text.len() - text.trim_start().len();
    f.selection()
        .start
        .saturating_sub(lead)
        .min(text.trim().len())
}
