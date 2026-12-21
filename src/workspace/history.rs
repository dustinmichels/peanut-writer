//! Backups and named versions: the Versions ribbon tab and pane (View → Versions).

use std::path::{Path, PathBuf};

use gpui::{Context, Entity, Focusable, PromptLevel, Subscription, Window, div, prelude::*, px};
use theme::theme;

use super::{Tab, Workspace, when_ms};
use crate::{
    backup::{self, Backup},
    document,
    text_field::{TextField, TextFieldEvent},
    ui::{big_button, group, icon, ribbon_button, row, stack, tooltip},
    versions::{self, Version},
};

/// The document's versions and backups, read when the tab or pane opens and after changes.
#[derive(Default)]
pub(super) struct History {
    pub versions: Vec<Version>,
    pub backups: Vec<Backup>,
    /// The Versions tab's New Version name field, kept while other tabs show; open or not.
    draft: Option<(Entity<TextField>, Subscription)>,
    naming: bool,
    /// A version is being saved.
    saving: bool,
}

/// A version name field: Return saves under its name, Esc closes the ribbon's.
fn name_field(
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> (Entity<TextField>, Subscription) {
    let field = cx.new(|cx| TextField::new("Name this version", cx));
    let sub = cx.subscribe_in(
        &field,
        window,
        |this, field, e: &TextFieldEvent, w, cx| match e {
            TextFieldEvent::Submit { .. } => this.save_version(field.clone(), w, cx),
            TextFieldEvent::Cancel => {
                this.history.naming = false;
                this.editor.focus_handle(cx).focus(w, cx);
                cx.notify();
            }
            _ => cx.notify(),
        },
    );
    (field, sub)
}

/// `name`, or `name 2`, `name 3`… if a version has it already.
fn unique_name(name: &str, taken: &[Version]) -> String {
    let free = |n: &str| !taken.iter().any(|v| v.name.eq_ignore_ascii_case(n));
    if free(name) {
        return name.to_string();
    }
    (2..)
        .map(|i| format!("{name} {i}"))
        .find(|n| free(n))
        .unwrap()
}

impl Workspace {
    pub(super) fn refresh_history(&mut self, cx: &mut Context<Self>) {
        (self.history.versions, self.history.backups) = match &self.path {
            Some(md) => (versions::list(md).unwrap_or_default(), backup::list(md)),
            None => Default::default(),
        };
        cx.notify();
    }

    pub(super) fn toggle_versions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_versions_shown(!self.show_versions, window, cx);
        self.remember("versions", Some(self.show_versions), cx);
    }

    pub(super) fn set_versions_shown(
        &mut self,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_versions = on;
        if self.show_versions {
            self.refresh_history(cx);
            if self.version_name.is_none() {
                self.version_name = Some(name_field(window, cx));
            }
        }
        cx.notify();
    }

    /// New Version (the palette): the Versions tab, its name field open.
    pub(super) fn start_new_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = Tab::Versions;
        self.collapsed = false;
        self.refresh_history(cx);
        self.history.naming = false;
        self.toggle_naming(window, cx);
    }

    /// Versions → New Version: opens or closes the name field under the button.
    fn toggle_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.history.naming = !self.history.naming;
        if self.history.naming {
            let (field, _) = self
                .history
                .draft
                .get_or_insert_with(|| name_field(window, cx));
            field.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    /// Saves, then copies the text, settings and template with Word and PDF copies into
    /// `versions/<name>/`, named as typed in `field`.
    pub(super) fn save_version(
        &mut self,
        field: Entity<TextField>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = field.read(cx).text().trim().to_string();
        if typed.is_empty() || self.history.saving {
            return;
        }
        let Some(md) = self.path.clone() else {
            self.flash(
                "Save the document first: versions are kept beside it".into(),
                cx,
            );
            self.save_as(window, cx);
            return;
        };
        if self.dirty && !self.write_to(&md, window, cx) {
            return;
        }
        let name = unique_name(
            &document::safe_file_name(&typed),
            &versions::list(&md).unwrap_or_default(),
        );
        let engine = self.preview.read(cx).engine();
        // Focus on Section affects only the preview, never the saved version.
        let text = self.editor.read(cx).text().to_string();
        self.history.saving = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn({
                    let name = name.clone();
                    async move {
                        versions::save(&md, &name, text, |staged, markdown| {
                            let req = render::Request {
                                markdown,
                                base_dir: md.parent().map(Path::to_path_buf),
                                bibliography: Some(staged.with_extension("bib")),
                                custom: crate::templates::read_custom(Some(staged))
                                    .map_err(std::io::Error::other)?,
                                template: None,
                            };
                            let mut engine = engine.lock().unwrap();
                            engine
                                .export_docx(&req, &staged.with_extension("docx"))
                                .map_err(std::io::Error::other)?;
                            engine
                                .export_pdf(&req, &staged.with_extension("pdf"))
                                .map_err(std::io::Error::other)
                        })
                        .map_err(|e| e.to_string())
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                this.history.saving = false;
                match result {
                    Ok(v) => {
                        field.update(cx, |f, cx| f.set_text("", cx));
                        this.history.naming = false;
                        this.toast(
                            format!("Saved the version “{name}”."),
                            super::Tone::Success,
                            vec![super::toast_action("Show in Finder", move |_, _, cx| {
                                cx.reveal_path(&v.path)
                            })],
                            cx,
                        );
                    }
                    Err(e) => this.toast(
                        format!("Couldn't save the version: {e}"),
                        super::Tone::Error,
                        Vec::new(),
                        cx,
                    ),
                }
                this.refresh_history(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Opens a version: its text, settings and template replace the document's (after asking;
    /// the replaced text is backed up first).
    pub(super) fn open_version(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(md) = self.path.clone() else { return };
        let rx = window.prompt(
            PromptLevel::Warning,
            &format!("Open the version “{name}”?"),
            Some("Its text, references, settings and template replace the document's. The current text and references go to Backups first."),
            &["Open Version", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if rx.await.ok() != Some(0) {
                return;
            }
            this.update_in(cx, |this, window, cx| {
                if this.path.as_ref() != Some(&md)
                    || (this.dirty && !this.write_to(&md, window, cx))
                {
                    return;
                }
                if let Err(e) = backup::backup(&md, chrono::Local::now()) {
                    this.flash(format!("Couldn't back up the current document: {e}"), cx);
                    return;
                }
                match versions::restore(&md, &name) {
                    Ok(text) => {
                        this.load_text(text.trim_start_matches('\u{feff}'), cx);
                        this.refresh_settings(cx);
                        this.note_files();
                        this.typeset(window, cx);
                        this.toast(
                            format!(
                                "Opened the version “{name}”. The text it replaced is in backups."
                            ),
                            super::Tone::Success,
                            Vec::new(),
                            cx,
                        );
                    }
                    Err(e) => this.flash(format!("Couldn't open the version: {e}"), cx),
                }
                this.refresh_history(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Opens a backup: its text and references replace the document's, and pictures it shows that
    /// are missing come back (after asking; the replaced text is backed up first).
    pub(super) fn open_backup(
        &mut self,
        b: PathBuf,
        saved: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(md) = self.path.clone() else { return };
        let rx = window.prompt(
            PromptLevel::Warning,
            &format!("Open the backup from {}?", when_ms(saved)),
            Some("Its text and references replace the document's. The current text goes to Backups first, and Undo brings it back."),
            &["Open Backup", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if rx.await.ok() != Some(0) {
                return;
            }
            this.update_in(cx, |this, window, cx| {
                if this.path.as_ref() != Some(&md)
                    || (this.dirty && !this.write_to(&md, window, cx))
                {
                    return;
                }
                match backup::open(&md, &b) {
                    Ok(text) => {
                        this.load_text(text.trim_start_matches('\u{feff}'), cx);
                        this.note_files();
                        this.typeset(window, cx);
                        this.toast(
                            "Opened the backup. The text it replaced is in backups.".into(),
                            super::Tone::Success,
                            Vec::new(),
                            cx,
                        );
                    }
                    Err(e) => this.flash(format!("Couldn't open the backup: {e}"), cx),
                }
                this.refresh_history(cx);
            })
            .ok();
        })
        .detach();
    }

    fn version_row(&self, v: &Version, ix: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let name = v.name.clone();
        let dir = v.path.parent().map(Path::to_path_buf).unwrap_or_default();
        div()
            .id(("version", ix))
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .py(px(5.))
            .rounded(px(6.))
            .hover(|d| d.bg(t.hover))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_color(t.ink).child(v.name.clone()))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.muted)
                            .child(when_ms(v.saved)),
                    ),
            )
            .child(ribbon_button(
                ("version-open", ix),
                "file-clock",
                "Open this version: its text, settings and template replace the document's",
                false,
                cx.listener(move |this, _, w, cx| this.open_version(name.clone(), w, cx)),
            ))
            .child(ribbon_button(
                ("version-files", ix),
                "folder",
                "Show its files: the text with its Word and PDF copies",
                false,
                move |_, _, cx| cx.reveal_path(&dir),
            ))
    }

    fn backup_row(&self, b: &Backup, ix: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let (path, saved) = (b.path.clone(), b.saved);
        let shown = b.path.clone();
        div()
            .id(("backup", ix))
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|d| d.bg(t.hover))
            .child(icon("file-clock").size(px(13.)).text_color(t.muted))
            .child(div().flex_1().truncate().child(when_ms(b.saved)))
            .child(
                ribbon_button(
                    ("backup-files", ix),
                    "folder-search",
                    "Show in Finder: reveal this backup",
                    false,
                    move |_, _, cx| {
                        cx.stop_propagation();
                        cx.reveal_path(&shown)
                    },
                )
                .h(px(22.)),
            )
            .tooltip(tooltip("Backup: open this autosaved copy"))
            .on_click(
                cx.listener(move |this, _, w, cx| this.open_backup(path.clone(), saved, w, cx)),
            )
    }

    pub(super) fn render_versions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let saved = self.path.is_some();
        let field = self.version_name.as_ref().map(|(f, _)| f.clone());
        let named = field
            .as_ref()
            .is_some_and(|f| !f.read(cx).text().trim().is_empty());
        let can_save = named && !self.history.saving;
        let heading = |s: &str| {
            div()
                .mt(px(10.))
                .mb(px(2.))
                .px(px(8.))
                .text_size(px(11.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(t.quote)
                .child(s.to_uppercase())
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(270.))
            .h_full()
            .bg(t.surface)
            .border_r_1()
            .border_color(t.border_strong)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(32.))
                    .px(px(12.))
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.accent)
                            .child("Versions"),
                    )
                    .child(ribbon_button(
                        "close-versions",
                        "panel-left-close",
                        "Hide the versions",
                        false,
                        cx.listener(|this, _, w, cx| this.toggle_versions(w, cx)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .p(px(8.))
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .flex_1()
                            .h(px(28.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(t.border)
                            .bg(t.field)
                            .children(self.version_name.as_ref().map(|(f, _)| f.clone())),
                    )
                    .child(
                        div()
                            .id("save-version")
                            .flex()
                            .items_center()
                            .px(px(10.))
                            .rounded(px(6.))
                            .bg(t.accent)
                            .text_color(gpui::white())
                            .cursor_pointer()
                            .when(!can_save, |d| d.opacity(0.5))
                            .child(if self.history.saving { "Saving…" } else { "Save Version" })
                            .tooltip(tooltip("Save Version: keep a named copy of this document"))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if let Some(f) = field.clone() {
                                    this.save_version(f, w, cx)
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .id("versions-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .p(px(4.))
                    .child(heading("Versions"))
                    .when(self.history.versions.is_empty(), |d| {
                        d.child(div().px(px(8.)).text_color(t.muted).child(if saved {
                            "Name the document as it is now to keep it, with Word and PDF copies, and come back to it later."
                        } else {
                            "Saving a version saves the document first."
                        }))
                    })
                    .children(
                        self.history
                            .versions
                            .iter()
                            .enumerate()
                            .map(|(i, v)| self.version_row(v, i, cx).into_any_element())
                            .collect::<Vec<_>>(),
                    )
                    .child(heading("Backups"))
                    .when(self.history.backups.is_empty(), |d| {
                        d.child(div().px(px(8.)).text_color(t.muted).child("No backups yet"))
                    })
                    .children(
                        self.history
                            .backups
                            .iter()
                            .enumerate()
                            .map(|(i, b)| self.backup_row(b, i, cx).into_any_element())
                            .collect::<Vec<_>>(),
                    ),
            )
    }

    /// New Version, and under it while naming, the name field with Save.
    fn new_version_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let naming = self.history.naming;
        let draft = self.history.draft.as_ref().map(|(f, _)| f.clone());
        let saving = self.history.saving;
        div()
            .relative()
            .child(big_button(
                "new-version",
                "milestone",
                "New Version",
                "New Version: keep the document as it is now as a named version, with Word and PDF copies",
                naming,
                cx.listener(|this, _, w, cx| this.toggle_naming(w, cx)),
            ))
            .when_some(draft.filter(|_| naming), |d, field| {
                let can_save = !saving && !field.read(cx).text().trim().is_empty();
                d.child(
                    gpui::deferred(
                        div()
                            .absolute()
                            .top(px(64.))
                            .left_0()
                            .flex()
                            .gap(px(6.))
                            .w(px(280.))
                            .p(px(8.))
                            .rounded(px(10.))
                            .bg(t.surface)
                            .border_1()
                            .border_color(t.border)
                            .shadow_lg()
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(28.))
                                    .px(px(8.))
                                    .flex()
                                    .items_center()
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(t.border)
                                    .bg(t.field)
                                    .child(field.clone()),
                            )
                            .child(
                                div()
                                    .id("save-draft-version")
                                    .flex()
                                    .items_center()
                                    .px(px(10.))
                                    .rounded(px(6.))
                                    .bg(t.accent)
                                    .text_color(gpui::white())
                                    .cursor_pointer()
                                    .when(!can_save, |d| d.opacity(0.5))
                                    .child(if saving { "Saving…" } else { "Save" })
                                    .tooltip(tooltip("Save Version: keep it under this name"))
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        this.save_version(field.clone(), w, cx)
                                    })),
                            ),
                    )
                    .with_priority(1),
                )
            })
    }

    /// The Versions ribbon tab: the newest versions and backups, New Version, All Versions, Word Stats.
    pub(super) fn panel_versions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let small = |id: (&'static str, usize), label: String| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(5.))
                .w(px(150.))
                .px(px(6.))
                .py(px(1.))
                .rounded(px(5.))
                .cursor_pointer()
                .hover(|d| d.bg(t.hover))
                .child(icon("file-clock").size(px(13.)).text_color(t.muted))
                .child(div().truncate().child(label))
        };
        let columns = |items: Vec<gpui::AnyElement>| {
            let mut cols = row().gap(px(6.)).items_start();
            let mut items = items.into_iter().peekable();
            while items.peek().is_some() {
                cols = cols.child(stack().gap(px(1.)).children(items.by_ref().take(3)));
            }
            cols
        };
        let versions: Vec<gpui::AnyElement> = self
            .history
            .versions
            .iter()
            .take(5)
            .enumerate()
            .map(|(i, v)| {
                let name = v.name.clone();
                small(("rv", i), v.name.clone())
                    .tooltip(tooltip(format!(
                        "Open version “{}” ({})",
                        v.name,
                        when_ms(v.saved)
                    )))
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.open_version(name.clone(), w, cx)),
                    )
                    .into_any_element()
            })
            .collect();
        let backups: Vec<gpui::AnyElement> = self
            .history
            .backups
            .iter()
            .take(5)
            .enumerate()
            .map(|(i, b)| {
                let (path, saved) = (b.path.clone(), b.saved);
                small(("rb", i), when_ms(b.saved))
                    .tooltip(tooltip("Backup: open this autosaved copy"))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.open_backup(path.clone(), saved, w, cx)
                    }))
                    .into_any_element()
            })
            .collect();
        let empty = |s: &'static str| div().w(px(150.)).text_color(t.muted).child(s);
        div()
            .flex()
            .child(group(
                "Versions",
                row()
                    .gap(px(6.))
                    .child(self.new_version_button(cx))
                    .child(if versions.is_empty() {
                        empty(if self.path.is_some() {
                            "No named versions yet"
                        } else {
                            "Save the document to keep versions"
                        })
                        .into_any_element()
                    } else {
                        columns(versions).into_any_element()
                    })
                    .child(big_button(
                        "all-versions",
                        "file-clock",
                        "All Versions",
                        "All Versions: the Versions pane (View → Versions)",
                        self.show_versions,
                        cx.listener(|this, _, w, cx| this.toggle_versions(w, cx)),
                    )),
            ))
            .child(group(
                "Backups",
                if backups.is_empty() {
                    empty(if self.path.is_some() {
                        "No backups yet"
                    } else {
                        "Backups start once it's saved"
                    })
                    .into_any_element()
                } else {
                    columns(backups).into_any_element()
                },
            ))
            .child(group(
                "Statistics",
                big_button(
                    "word-stats",
                    "sigma",
                    "Word Stats",
                    "Word Stats: words, sections and growth across backups",
                    self.stats.is_some(),
                    cx.listener(|this, _, w, cx| this.open_stats(w, cx)),
                ),
            ))
    }
}

/// Selecting the Versions tab reads the versions and backups afresh.
pub(super) fn on_tab(ws: &mut Workspace, tab: Tab, cx: &mut Context<Workspace>) {
    ws.history.naming = false;
    if tab == Tab::Versions {
        ws.refresh_history(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_names_are_made_unique() {
        let v = |n: &str| Version {
            name: n.into(),
            saved: 0,
            path: PathBuf::new(),
        };
        assert_eq!(unique_name("Draft", &[]), "Draft");
        assert_eq!(unique_name("Draft", &[v("draft"), v("Draft 2")]), "Draft 3");
    }
}
