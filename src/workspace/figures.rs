//! Figures & Tables: the figure, picture, table, equation, cross-reference and link dialogs, and
//! the Figures & Tables ribbon tab.

use std::ops::Range;

use gpui::{Context, IntoElement, Window, div};

use super::Workspace;

impl Workspace {
    pub(super) fn panel_figures(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }

    /// A figure or picture grid was clicked in the editor: its lines.
    pub(super) fn edit_figure(&mut self, _range: Range<usize>, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// A table was clicked: its lines with its caption.
    pub(super) fn edit_table(&mut self, _range: Range<usize>, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// An equation was double-clicked: display lines or inline `$…$`.
    pub(super) fn edit_equation(&mut self, _range: Range<usize>, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// A cross-reference pill was clicked: its `@label`.
    pub(super) fn edit_crossref(&mut self, _range: Range<usize>, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// A rendered link was clicked.
    pub(super) fn edit_link(&mut self, _range: Range<usize>, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// Opens the Table dialog to insert `table` (pasted cells, or a new one from the size picker).
    pub(super) fn open_table_dialog(&mut self, _table: render::tables::Table, _window: &mut Window, _cx: &mut Context<Self>) {}
}
