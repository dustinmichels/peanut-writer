//! Cleanup (unused pictures and sources), Peanut, and the updater.

use gpui::{Context, IntoElement, div};

use super::Workspace;

impl Workspace {
    pub(super) fn panel_cleanup(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
