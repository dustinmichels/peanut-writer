//! Backups and named versions: the Versions ribbon tab and pane (View → Versions).

use std::path::{Path, PathBuf};

use gpui::{Context, PromptLevel, Window, div, prelude::*, px};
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
}

/// The sidecars a version keeps beside the text: its settings and customized template.
fn version_sidecars(md: &Path) -> Vec<PathBuf> {
    ["settings.json", "template.json"]
        .iter()
        .map(|ext| document::sidecar(md, ext))
        .collect()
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
        self.history = match &self.path {
            Some(md) => History {
                versions: versions::list(md).unwrap_or_default(),
                backups: backup::list(md),
            },
            None => History::default(),
        };
        cx.notify();
    }

    pub(super) fn toggle_versions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_versions = !self.show_versions;
        if self.show_versions {
            self.refresh_history(cx);
            if self.version_name.is_none() {
                let field = cx.new(|cx| TextField::new("Version name", cx));
                let sub = cx.subscribe_in(&field, window, |this, _, e: &TextFieldEvent, w, cx| {
                    if let TextFieldEvent::Submit { .. } = e {
                        this.save_version(w, cx);
                    }
                });
                self.version_name = Some((field, sub));
            }
        }
        cx.notify();
    }

    /// New Version: saves, then copies the text, settings and template with Word and PDF copies
    /// into `versions/<name>/`.
    pub(super) fn save_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(md) = self.path.clone() else {
            self.flash("Save the document first: versions are kept beside it".into(), cx);
            self.save_as(window, cx);
            return;
        };
        if self.dirty && !self.write_to(&md, window, cx) {
            return;
        }
        let typed = self
            .version_name
            .as_ref()
            .map(|(f, _)| f.read(cx).text().trim().to_string())
            .unwrap_or_default();
        let base = if typed.is_empty() {
            chrono::Local::now().format("%Y-%m-%d").to_string()
        } else {
            document::safe_file_name(&typed)
        };
        let name = unique_name(&base, &versions::list(&md).unwrap_or_default());
        let engine = self.preview.read(cx).engine();
        let req = self.request(cx);
        self.flash(format!("Saving version “{name}”…"), cx);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn({
                    let name = name.clone();
                    async move {
                        let tmp = std::env::temp_dir().join(format!("pw-version-{}", std::process::id()));
                        std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
                        let (docx, pdf) = (tmp.join("v.docx"), tmp.join("v.pdf"));
                        {
                            let mut engine = engine.lock().unwrap();
                            engine.export_docx(&req, &docx)?;
                            engine.export_pdf(&req, &pdf)?;
                        }
                        let read = |p: &Path| std::fs::read(p).map_err(|e| e.to_string());
                        let saved = versions::save(&md, &name, &version_sidecars(&md), &read(&docx)?, &read(&pdf)?)
                            .map_err(|e| e.to_string());
                        std::fs::remove_dir_all(&tmp).ok();
                        saved
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        if let Some((f, _)) = &this.version_name {
                            f.update(cx, |f, cx| f.set_text("", cx));
                        }
                        this.flash(format!("Saved version “{name}”"), cx);
                    }
                    Err(e) => this.flash(format!("Couldn't save the version: {e}"), cx),
                }
                this.refresh_history(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Opens a version: its text, settings and template replace the document's (after asking;
    /// the replaced text is backed up first).
    pub(super) fn open_version(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(md) = self.path.clone() else { return };
        let rx = window.prompt(
            PromptLevel::Warning,
            &format!("Open the version “{name}”?"),
            Some("Its text, settings and template replace the document's. The current text goes to Backups first, and Undo brings it back."),
            &["Open Version", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if rx.await.ok() != Some(0) {
                return;
            }
            this.update_in(cx, |this, window, cx| {
                if this.dirty {
                    this.write_to(&md, window, cx);
                }
                this.backup_now(&md);
                match versions::restore(&md, &name, &version_sidecars(&md)) {
                    Ok(text) => {
                        this.load_text(&text, cx);
                        this.note_files();
                        this.typeset(window, cx);
                        this.flash(format!("Opened version “{name}”"), cx);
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
    pub(super) fn open_backup(&mut self, b: PathBuf, saved: i64, window: &mut Window, cx: &mut Context<Self>) {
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
                if this.dirty {
                    this.write_to(&md, window, cx);
                }
                this.backup_now(&md);
                let restored = backup::restore(&md, &b).and_then(|(text, bib)| {
                    let bib_path = document::sidecar(&md, "bib");
                    match bib {
                        Some(bib) => crate::atomicfile::write(&bib_path, &bib)?,
                        None => match std::fs::remove_file(&bib_path) {
                            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                            _ => {}
                        },
                    }
                    crate::atomicfile::write(&md, text.as_bytes())?;
                    Ok(text)
                });
                match restored {
                    Ok(text) => {
                        this.load_text(&text, cx);
                        this.note_files();
                        this.typeset(window, cx);
                        this.flash("Opened the backup".into(), cx);
                    }
                    Err(e) => this.flash(format!("Couldn't open the backup: {e}"), cx),
                }
                this.refresh_history(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Backs up the saved document now (before its text is replaced).
    fn backup_now(&mut self, md: &Path) {
        let Ok(text) = std::fs::read_to_string(md) else { return };
        let pictures = document::pictures(&text, md.parent().unwrap_or(md));
        if let Err(e) = backup::backup(md, &pictures, chrono::Local::now()) {
            eprintln!("pw: can't back up {}: {e}", md.display());
        }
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
                    .child(div().text_size(px(11.)).text_color(t.muted).child(when_ms(v.saved))),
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
            .tooltip(tooltip("Backup: open this autosaved copy"))
            .on_click(cx.listener(move |this, _, w, cx| this.open_backup(path.clone(), saved, w, cx)))
    }

    pub(super) fn render_versions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let saved = self.path.is_some();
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
                            .when(!saved, |d| d.opacity(0.5))
                            .child("Save Version")
                            .tooltip(tooltip("Save Version: saves, then keeps a named copy with Word and PDF copies"))
                            .on_click(cx.listener(|this, _, w, cx| this.save_version(w, cx))),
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
                            "No versions yet"
                        } else {
                            "Save the document to keep versions"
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
                    .tooltip(tooltip(format!("Open version “{}” ({})", v.name, when_ms(v.saved))))
                    .on_click(cx.listener(move |this, _, w, cx| this.open_version(name.clone(), w, cx)))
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
                    .on_click(cx.listener(move |this, _, w, cx| this.open_backup(path.clone(), saved, w, cx)))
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
                    .child(big_button(
                        "new-version",
                        "plus",
                        "New Version",
                        "New Version: save a named copy with Word and PDF copies",
                        false,
                        cx.listener(|this, _, w, cx| {
                            if !this.show_versions {
                                this.toggle_versions(w, cx);
                            }
                            this.save_version(w, cx)
                        }),
                    ))
                    .child(if versions.is_empty() {
                        empty("No versions yet").into_any_element()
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
                    empty("No backups yet").into_any_element()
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
