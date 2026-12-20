//! Citations & Footnotes: the footnote, all notes, citation, reference, import and style dialogs,
//! the References pane, and the Citations & Footnotes ribbon tab.

use std::ops::Range;

use gpui::{Context, IntoElement, Window, div};

use super::Workspace;

impl Workspace {
    pub(super) fn panel_notes(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }

    /// A footnote mark (or a note's head) was clicked: its `[^label]`.
    pub(super) fn edit_footnote(&mut self, _range: Range<usize>, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// A citation was clicked: its `[@…]`.
    pub(super) fn edit_citation(&mut self, _range: Range<usize>, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// The Footnote dialog for a new note at the cursor.
    pub(super) fn open_footnote_dialog(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// The Footnote dialog on the note of mark `[^label]`.
    pub(super) fn open_note_dialog(&mut self, _label: String, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// The Citation dialog for a new citation at the cursor.
    pub(super) fn open_citation_dialog(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}
}
