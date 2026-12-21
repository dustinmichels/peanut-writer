//! The References ribbon tab: the footnote, all notes, citation, reference, import and style
//! dialogs, the References pane, Zotero sync, and citations as the editor shows them.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;

use editor::{CiteAction, CiteInfo};
use gpui::{Context, Entity, Focusable, IntoElement, Subscription, Window, div, prelude::*, px};

use super::{Workspace, replace_changed};
use crate::citations::{
    self, CitationDialog, CitationEvent, ReferencesPane, ReferencesPaneEvent, StyleDialog,
    StyleEvent,
    refs::{self, Citation, Reference},
    zotero::{self, Status},
};
use crate::dialogs::{FootnoteDialog, FootnotesDialog};
use crate::document::{self, Stamp};
use crate::templates::{read_properties, set_properties};
use crate::ui::{big_button, group, row};

/// The References pane's width.
const PANE_W: f32 = 270.;

/// The document's references as the editor, ribbon and pane show them.
#[derive(Default)]
pub(super) struct Cites {
    /// The references in `Name.bib` as last read: None until read, or when it can't be.
    refs: Option<Vec<Reference>>,
    /// The file they were read from, and when it was last changed then.
    read_from: Option<(PathBuf, Stamp)>,
    /// What the editor was last given, to give it only changes.
    shown: (HashMap<String, String>, HashSet<String>),
    pane: Option<(Entity<ReferencesPane>, Subscription)>,
    /// Whether Zotero is open with Better BibTeX: None until asked.
    zotero: Option<Status>,
    /// Update from Zotero is running.
    updating: bool,
}

/// A property of the front matter, "" when unset.
fn property(text: &str, key: &str) -> String {
    read_properties(text)
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
        .unwrap_or_default()
}

/// How a citation reads in the editor: who and when for each source (its key when the
/// references lack it), with its locator, in parentheses, whatever the style (the preview has
/// it as the style writes it).
fn cite_text(c: &Citation, by_key: &HashMap<&str, &Reference>) -> String {
    let with = |s: String, l: &str| if l.is_empty() { s } else { format!("{s}, {l}") };
    if c.narrative {
        // "Smith & Doe (2021, p. 4)".
        let (k, l) = (&c.keys[0], &c.locators[0]);
        return match by_key.get(k.as_str()) {
            Some(r) => format!(
                "{} ({})",
                refs::authors_short(&r.authors),
                with(r.year.clone(), l)
            ),
            None => format!("@{k}"),
        };
    }
    let parts: Vec<String> = c
        .keys
        .iter()
        .zip(&c.locators)
        .zip(&c.year_only)
        .map(|((k, l), &year)| {
            let who = by_key.get(k.as_str()).map_or_else(
                || format!("@{k}"),
                |r| {
                    if year {
                        r.year.clone()
                    } else {
                        refs::who_when(r)
                    }
                },
            );
            with(who, l)
        })
        .collect();
    format!("({})", parts.join("; "))
}

/// "Smith & Doe 2021. The DNA of Peanuts. Nut Science 7."
fn describe(r: &Reference) -> String {
    let inside = [refs::plain(&r.container), r.volume.clone()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let title = refs::plain(&r.title);
    [
        refs::who_when(r),
        if title.is_empty() {
            "Untitled".into()
        } else {
            title
        },
        inside,
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .map(|s| {
        if s.ends_with(['.', '?', '!']) {
            s
        } else {
            s + "."
        }
    })
    .collect::<Vec<_>>()
    .join(" ")
}

impl Workspace {
    /// At opening: reads the references, and asks Zotero again whenever the window comes back
    /// to the front (after installing Better BibTeX, say).
    pub(super) fn init_cites(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_references(cx);
        self.check_zotero(cx);
        self._subs
            .push(cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.check_zotero(cx);
                }
            }));
    }

    /// The document's BibLaTeX file, `Name.bib` beside it (untitled: `Untitled.bib` in its
    /// scratch folder, carried over on first save).
    fn bib_path(&self) -> Option<PathBuf> {
        self.sidecar_md().map(|p| document::sidecar(p, "bib"))
    }

    /// The bib path, or (untitled) says why there's none and asks where to save.
    fn bib_or_save(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<PathBuf> {
        let p = self.bib_path();
        if p.is_none() {
            self.flash(
                "Save the document first: its references go in Name.bib beside it".into(),
                cx,
            );
            self.save_as(window, cx);
        }
        p
    }

    /// Reads `Name.bib` again when it isn't the one read, or changed since (saved elsewhere, a
    /// dialog wrote it, the document was saved under a new name).
    pub(super) fn sync_references(&mut self, cx: &mut Context<Self>) {
        let now = self.bib_path().map(|p| {
            let s = document::stamp(&p);
            (p, s)
        });
        if now == self.cites.read_from {
            return;
        }
        self.cites.refs = match &now {
            Some((p, _)) => citations::read(p).ok().map(|b| refs::list(&b)),
            None => Some(Vec::new()),
        };
        self.cites.read_from = now;
        if let Some((pane, _)) = &self.cites.pane {
            pane.update(cx, |p, cx| p.reload(cx));
        }
        self.show_citations(true, cx);
    }

    /// `Name.bib` was written here: read it again, and typeset.
    fn references_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cites.read_from = None;
        self.sync_references(cx);
        self.typeset(window, cx);
    }

    /// Gives the editor how citations read, the keys the references lack, and what hovering
    /// one shows; `refs_changed` also the references themselves (for `[@` completion).
    pub(super) fn show_citations(&mut self, refs_changed: bool, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).text();
        let zotero = !property(text, "zotero").is_empty();
        if let Some((pane, _)) = &self.cites.pane {
            let text = text.to_owned();
            pane.update(cx, |p, cx| {
                p.set_text(&text, cx);
                p.set_zotero(zotero, cx);
            });
        }
        let text = self.editor.read(cx).text();
        let list = self.cites.refs.as_deref().unwrap_or_default();
        let by_key: HashMap<&str, &Reference> = list.iter().map(|r| (r.key.as_str(), r)).collect();
        let mut texts = HashMap::new();
        let mut missing = HashSet::new();
        for c in refs::citations(text) {
            // Until the references are read, none is missing.
            if self.cites.refs.is_some() {
                missing.extend(
                    c.keys
                        .iter()
                        .filter(|k| !by_key.contains_key(k.as_str()))
                        .cloned(),
                );
            }
            texts.insert(text[c.from..c.to].to_string(), cite_text(&c, &by_key));
        }
        if refs_changed {
            let infos = list
                .iter()
                .map(|r| {
                    let info = CiteInfo {
                        text: describe(r),
                        origin: if r.zotero.is_empty() {
                            "Entered by hand".into()
                        } else {
                            format!("From Zotero ({})", r.zotero)
                        },
                        website: citations::website(r).is_some(),
                        file: !r.file.is_empty(),
                    };
                    (r.key.clone(), info)
                })
                .collect();
            let entries = list
                .iter()
                .map(|r| {
                    (
                        r.key.clone(),
                        refs::authors_short(&r.authors),
                        r.year.clone(),
                        refs::plain(&r.title),
                    )
                })
                .collect();
            self.editor.update(cx, |e, _| {
                e.set_reference_summaries(infos, zotero);
                e.set_bib_entries(entries);
            });
        } else {
            self.editor.update(cx, |e, _| e.set_cites_zotero(zotero));
        }
        if self.cites.shown.0 != texts || self.cites.shown.1 != missing {
            self.cites.shown = (texts.clone(), missing.clone());
            self.editor
                .update(cx, |e, cx| e.set_citation_texts(texts, missing, cx));
        }
    }

    // ── Footnotes ───────────────────────────────────────────────────────

    /// A footnote mark (or a note's head) was clicked: its `[^label]`.
    pub(super) fn edit_footnote(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = self.editor.read(cx).text()[range]
            .trim_start_matches("[^")
            .trim_end_matches(']')
            .to_string();
        self.open_note_dialog(label, window, cx);
    }

    /// A citation was clicked: its `[@…]`.
    pub(super) fn edit_citation(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let c = refs::citation_at(self.editor.read(cx).text(), range.start);
        self.citation_dialog(c, window, cx);
    }

    /// The Footnote dialog for a new note at the cursor.
    pub(super) fn open_footnote_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.footnote_dialog(None, window, cx);
    }

    /// The Footnote dialog on the note of mark `[^label]`.
    pub(super) fn open_note_dialog(
        &mut self,
        label: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.footnote_dialog(Some(label), window, cx);
    }

    fn footnote_dialog(
        &mut self,
        label: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let e = self.editor.read(cx);
        let (md, at) = (e.text().to_string(), e.selection().end);
        let d = cx.new(|cx| FootnoteDialog::new(md, at, label, window, cx));
        self.show_dialog(d, window, cx);
    }

    /// All Notes: every footnote beside the sentence it marks.
    pub(super) fn open_all_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let md = self.editor.read(cx).text().to_string();
        let d = cx.new(|_| FootnotesDialog::new(&md));
        self.show_dialog(d, window, cx);
    }

    // ── Citations ───────────────────────────────────────────────────────

    /// The Citation dialog for a new citation at the cursor.
    pub(super) fn open_citation_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.citation_dialog(None, window, cx);
    }

    /// Opens the Citation dialog (on `changing`, a citation in the text) and returns it.
    fn citation_dialog(
        &mut self,
        changing: Option<Citation>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<CitationDialog>> {
        let bib = self.bib_or_save(window, cx)?;
        let text = self.editor.read(cx).text().to_string();
        let sync = property(&text, "zotero");
        if self.editor.focus_handle(cx).is_focused(window) {
            self.focus.focus(window, cx);
        }
        let d = cx.new(|cx| {
            let mut d = CitationDialog::new(bib, changing, sync, window, cx);
            d.set_text(text);
            d
        });
        let sub = cx.subscribe_in(&d, window, Self::on_citation_event);
        self.set_modal(d.clone(), sub, cx);
        Some(d)
    }

    /// Opens the Citation dialog and then `f` on it (a form, the import, the setup…).
    fn citation_dialog_with(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut CitationDialog, &mut Window, &mut Context<CitationDialog>),
    ) {
        if let Some(d) = self.citation_dialog(None, window, cx) {
            d.update(cx, |d, cx| f(d, window, cx));
        }
    }

    fn on_citation_event(
        &mut self,
        dialog: &Entity<CitationDialog>,
        event: &CitationEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.editor.read(cx).text().to_string();
        let close = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            if this
                .modal
                .as_ref()
                .is_some_and(|(v, _)| v.entity_id() == dialog.entity_id())
            {
                this.close_modal(window, cx);
            }
        };
        match event {
            CitationEvent::Insert(md) => {
                let sel = self.editor.read(cx).selection();
                let r = sel.start.min(sel.end)..sel.start.max(sel.end);
                let md = refs::spaced_citation(&text, r.start, md);
                self.edit(cx, |e, cx| e.replace_range(r, &md, cx));
                close(self, window, cx);
            }
            CitationEvent::Replace(c, md) => {
                let md = md.clone();
                let r = c.from..c.to;
                self.edit(cx, |e, cx| e.replace_range(r, &md, cx));
                close(self, window, cx);
            }
            CitationEvent::Remove(c) => {
                let r = refs::removal_range(&text, c);
                self.edit(cx, |e, cx| e.replace_range(r, "", cx));
                close(self, window, cx);
            }
            CitationEvent::ReferencesChanged => self.references_changed(window, cx),
            CitationEvent::SetZotero(to) => self.set_zotero(to, cx),
            CitationEvent::Message(m) => self.flash(m.clone(), cx),
            CitationEvent::Close => close(self, window, cx),
        }
    }

    /// Sets which Zotero collection the document's sources sync with (a path, "all"), or stops
    /// (""): the front matter's `zotero`, an edit undo takes back.
    fn set_zotero(&mut self, to: &str, cx: &mut Context<Self>) {
        let old = self.editor.read(cx).text().to_string();
        let was = !property(&old, "zotero").is_empty();
        let new = set_properties(&old, &[("zotero".into(), to.into())]);
        replace_changed(&self.editor, &old, &new, cx);
        if to.is_empty() {
            self.flash(
                "Stopped syncing with Zotero. The document keeps its references.".into(),
                cx,
            );
        } else if !was {
            self.flash(
                "Syncing with Zotero: Citation adds sources from it.".into(),
                cx,
            );
        }
    }

    /// Style: the citation style, with a sample of each.
    pub(super) fn open_style_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = property(self.editor.read(cx).text(), "citation-style");
        if self.editor.focus_handle(cx).is_focused(window) {
            self.focus.focus(window, cx);
        }
        let d = cx.new(|cx| StyleDialog::new(&current, window, cx));
        let sub = cx.subscribe_in(&d, window, |this, _, e: &StyleEvent, window, cx| match e {
            StyleEvent::SetStyle(id) => {
                let old = this.editor.read(cx).text().to_string();
                let new = set_properties(&old, &[("citation-style".into(), id.clone())]);
                replace_changed(&this.editor, &old, &new, cx);
            }
            StyleEvent::Close => this.close_modal(window, cx),
        });
        self.set_modal(d, sub, cx);
    }

    /// Reference List: the list of works cited goes here.
    pub(super) fn insert_reference_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.insert_block("[References]", cx);
        self.editor.focus_handle(cx).focus(window, cx);
    }

    // ── The References pane ─────────────────────────────────────────────

    /// All Sources: the References pane beside the editor.
    pub(super) fn toggle_references(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cites.pane.take().is_none() {
            let Some(bib) = self.bib_or_save(window, cx) else {
                return;
            };
            let text = self.editor.read(cx).text().to_string();
            let pane = cx.new(|cx| ReferencesPane::new(bib, &text, cx));
            let sub = cx.subscribe_in(&pane, window, Self::on_references_event);
            self.cites.pane = Some((pane, sub));
            self.show_citations(false, cx);
        }
        cx.notify();
    }

    /// The width the References pane takes, 0 when hidden.
    pub(super) fn references_width(&self) -> f32 {
        if self.cites.pane.is_some() {
            PANE_W
        } else {
            0.
        }
    }

    pub(super) fn render_references(&self) -> Option<impl IntoElement + use<>> {
        let (pane, _) = self.cites.pane.as_ref()?;
        Some(div().flex_none().w(px(PANE_W)).h_full().child(pane.clone()))
    }

    fn on_references_event(
        &mut self,
        _: &Entity<ReferencesPane>,
        event: &ReferencesPaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ReferencesPaneEvent::JumpToNextCitation(key) => {
                let e = self.editor.read(cx);
                let after = e.selection().end;
                if let Some(at) = refs::next_citation(e.text(), key, after) {
                    self.edit(cx, |e, cx| e.select_range(at..at, cx));
                    self.editor.focus_handle(cx).focus(window, cx);
                }
            }
            ReferencesPaneEvent::New => {
                self.citation_dialog_with(window, cx, |d, w, cx| d.show_new("", w, cx))
            }
            ReferencesPaneEvent::Import => {
                self.citation_dialog_with(window, cx, |d, w, cx| d.show_import(w, cx))
            }
            ReferencesPaneEvent::BibTeX => {
                self.citation_dialog_with(window, cx, |d, w, cx| d.show_bibtex(w, cx))
            }
            ReferencesPaneEvent::Edit(k) => {
                let k = k.clone();
                self.citation_dialog_with(window, cx, move |d, w, cx| d.show_edit(&k, w, cx))
            }
            ReferencesPaneEvent::Close => {
                self.cites.pane = None;
                cx.notify();
            }
        }
    }

    /// A button on a citation's hover card.
    pub(super) fn cite_action(
        &mut self,
        key: String,
        locator: String,
        action: CiteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reference = self
            .cites
            .refs
            .as_deref()
            .unwrap_or_default()
            .iter()
            .find(|r| r.key == key)
            .cloned();
        match action {
            CiteAction::Edit => {
                self.citation_dialog_with(window, cx, move |d, w, cx| d.show_edit(&key, w, cx))
            }
            CiteAction::Add if self.syncs_zotero(cx) => self.open_citation_dialog(window, cx),
            CiteAction::Add => {
                self.citation_dialog_with(window, cx, move |d, w, cx| d.show_new(&key, w, cx))
            }
            CiteAction::Website => {
                if let Some(u) = reference.as_ref().and_then(citations::website) {
                    cx.open_url(u);
                }
            }
            CiteAction::File => {
                let (Some(r), Some(bib)) = (reference, self.bib_path()) else {
                    return;
                };
                if let Err(e) =
                    citations::open_source_file(&bib, &r, &zotero::locator_page(&locator), cx)
                {
                    self.flash(format!("Open file: {e}"), cx);
                }
            }
        }
    }

    // ── Zotero ──────────────────────────────────────────────────────────

    fn syncs_zotero(&self, cx: &Context<Self>) -> bool {
        !property(self.editor.read(cx).text(), "zotero").is_empty()
    }

    fn zotero_ready(&self) -> bool {
        self.cites.zotero.as_ref().is_some_and(|s| s.bbt)
    }

    /// Asks whether Zotero is open with Better BibTeX, for the ribbon.
    fn check_zotero(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let s = cx
                .background_executor()
                .spawn(async { zotero::status() })
                .await;
            this.update(cx, |this, cx| {
                if this.cites.zotero.as_ref() != Some(&s) {
                    this.cites.zotero = Some(s);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Sync Zotero: asks which collection to sync with, or stops syncing.
    pub(super) fn toggle_zotero_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.syncs_zotero(cx) {
            self.set_zotero("", cx);
        } else if self.zotero_ready() {
            self.citation_dialog_with(window, cx, |d, w, cx| d.show_choose(w, cx));
        } else {
            self.zotero_setup(window, cx);
        }
    }

    /// Set Up: how to set up Zotero and Better BibTeX.
    pub(super) fn zotero_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.citation_dialog_with(window, cx, |d, w, cx| d.show_setup(w, cx));
    }

    /// Update: fetches every cited source from Zotero afresh (the others stay as they are),
    /// then lists cited sources outside the collection.
    pub(super) fn update_sources(&mut self, cx: &mut Context<Self>) {
        let Some(bib) = self.bib_path() else { return };
        if self.cites.updating {
            return;
        }
        let text = self.editor.read(cx).text().to_string();
        let sync = property(&text, "zotero");
        if sync.is_empty() {
            self.flash("Update: turn on Sync Zotero first".into(), cx);
            return;
        }
        self.cites.updating = true;
        self.flash("Updating sources from Zotero…".into(), cx);
        cx.spawn(async move |this, cx| {
            let (b, t) = (bib.clone(), text.clone());
            let res = cx
                .background_executor()
                .spawn(async move {
                    let n = zotero::update_sources(&b, &t)?;
                    // Can't tell which are outside the collection: then nothing is listed.
                    Ok::<_, zotero::Error>((n, zotero::audit(&b, &t, &sync).ok()))
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.cites.updating = false;
                match res {
                    Ok((n, audit)) => {
                        this.references_changed(window, cx);
                        let s = if n == 1 { "source" } else { "sources" };
                        this.flash(format!("Updated {n} {s} from Zotero."), cx);
                        if let Some(a) = audit.filter(|a| !a.is_empty()) {
                            this.citation_dialog_with(window, cx, |d, w, cx| {
                                d.show_audit(a, w, cx)
                            });
                        }
                    }
                    Err(e) => this.flash(format!("Update sources: {e}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ── The ribbon ──────────────────────────────────────────────────────

    pub(super) fn panel_notes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let syncs = self.syncs_zotero(cx);
        let ready = self.zotero_ready();
        let sync = property(self.editor.read(cx).text(), "zotero");
        let off = |b: gpui::Stateful<gpui::Div>, off: bool| b.when(off, |b| b.opacity(0.4));
        div()
            .flex()
            .child(group(
                "Citations",
                row()
                    .gap(px(4.))
                    .child(self.big(
                        "cite",
                        "quote",
                        "Citation",
                        "Citation: cite a source, or add one to the document's references",
                        false,
                        |w, win, cx| w.open_citation_dialog(win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "sources",
                        "library",
                        "All Sources",
                        "All Sources: every reference beside the editor, with how often it's cited",
                        self.cites.pane.is_some(),
                        |w, win, cx| w.toggle_references(win, cx),
                        cx,
                    ))
                    .child(off(
                        big_button(
                            "import-refs",
                            "file-up",
                            "Import",
                            if syncs {
                                "Import: turn off Sync Zotero first; this document syncs with Zotero"
                            } else {
                                "Import: add references from BibTeX or RIS (another document, a reference manager)"
                            },
                            false,
                            cx.listener(move |w, _, win, cx| {
                                if !syncs {
                                    w.citation_dialog_with(win, cx, |d, w, cx| d.show_import(w, cx));
                                }
                            }),
                        ),
                        syncs,
                    ))
                    .child(self.big(
                        "style",
                        "settings-2",
                        "Style",
                        "Style: citation style (APA, Chicago, IEEE…) and where the reference list goes",
                        false,
                        |w, win, cx| w.open_style_dialog(win, cx),
                        cx,
                    )),
            ))
            .child(group(
                "Zotero",
                row()
                    .gap(px(4.))
                    .child(off(
                        big_button(
                            "zotero-sync",
                            "zap",
                            "Sync Zotero",
                            &if syncs {
                                format!("Sync Zotero: syncing with {sync}. Click to stop; the document keeps its references")
                            } else if !ready {
                                "Sync Zotero: needs Zotero open, with its free Better BibTeX add-on (see Set Up)".into()
                            } else {
                                "Sync Zotero: add sources from a Zotero collection, and keep them up to date".into()
                            },
                            syncs,
                            cx.listener(move |w, _, win, cx| {
                                if ready || syncs {
                                    w.toggle_zotero_sync(win, cx);
                                }
                            }),
                        ),
                        !ready && !syncs,
                    ))
                    .child(off(
                        big_button(
                            "zotero-update",
                            "refresh-cw",
                            "Update",
                            "Update: fetch the cited sources from Zotero again, with any changes made there",
                            self.cites.updating,
                            cx.listener(move |w, _, _, cx| {
                                if ready && syncs {
                                    w.update_sources(cx);
                                }
                            }),
                        ),
                        !ready || !syncs,
                    ))
                    .when(!ready, |d| {
                        d.child(self.big(
                            "zotero-setup",
                            "wrench",
                            "Set Up",
                            "Set Up: how to set up Zotero and Better BibTeX to cite from your library",
                            false,
                            |w, win, cx| w.zotero_setup(win, cx),
                            cx,
                        ))
                    }),
            ))
            .child(group(
                "Bibliography",
                row().child(self.big(
                    "ref-list",
                    "book-marked",
                    "Reference List",
                    "Reference List: put the list of works cited here (it's at the end otherwise)",
                    false,
                    |w, win, cx| w.insert_reference_list(win, cx),
                    cx,
                )),
            ))
            .child(group(
                "Footnotes",
                row()
                    .gap(px(4.))
                    .child(self.big(
                        "footnote",
                        "footprints",
                        "Footnote",
                        "Footnote: add a note at the cursor (⌥⌘F)",
                        false,
                        |w, win, cx| w.open_footnote_dialog(win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "all-notes",
                        "notebook-text",
                        "All Notes",
                        "All Notes: every footnote beside the sentence it marks",
                        false,
                        |w, win, cx| w.open_all_notes(win, cx),
                        cx,
                    )),
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn citations_read_as_who_and_when() {
        let r = Reference {
            key: "smith2021".into(),
            authors: vec!["Smith, Jo".into(), "Doe, Al".into()],
            year: "2021".into(),
            title: "The {DNA} of Peanuts".into(),
            container: "Nut Science".into(),
            volume: "7".into(),
            ..Default::default()
        };
        let by_key = HashMap::from([("smith2021", &r)]);
        let c = &refs::citations("See [@smith2021, p. 4; @lost].")[0];
        assert_eq!(cite_text(c, &by_key), "(Smith & Doe 2021, p. 4; @lost)");
        let cs = refs::citations("@smith2021 [p. 4] agreed [-@smith2021].");
        assert_eq!(cite_text(&cs[0], &by_key), "Smith & Doe (2021, p. 4)");
        assert_eq!(cite_text(&cs[1], &by_key), "(2021)");
        assert_eq!(
            describe(&r),
            "Smith & Doe 2021. The DNA of Peanuts. Nut Science 7."
        );
        assert_eq!(property("---\nzotero: all\n---\nHi", "zotero"), "all");
    }

    /// The Citation dialog's insert, change and remove each edit the Markdown as one undo step,
    /// and close it.
    #[gpui::test]
    fn citation_edits_are_one_undo_step(cx: &mut gpui::TestAppContext) {
        cx.update(crate::init);
        let dir = std::env::temp_dir().join(format!("pw-notes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = "As shown.\n";
        let (ws, cx) =
            cx.add_window_view(|window, cx| Workspace::new(text, None, None, "Doc", window, cx));
        let text_of = |cx: &mut gpui::VisualTestContext| {
            ws.read_with(cx, |ws, cx| ws.editor.read(cx).text().to_string())
        };
        let send = |e: CitationEvent, cx: &mut gpui::VisualTestContext| {
            ws.update_in(cx, |ws, window, cx| {
                ws.path = Some(dir.join("Doc.md"));
                let d = ws.citation_dialog(None, window, cx).unwrap();
                d.update(cx, |_, cx| cx.emit(e));
            });
            cx.run_until_parked();
        };
        let undo = |cx: &mut gpui::VisualTestContext| {
            ws.update(cx, |ws, cx| ws.edit(cx, |e, cx| e.undo(cx)));
        };
        ws.update(cx, |ws, cx| ws.edit(cx, |e, cx| e.select_range(8..8, cx)));
        send(CitationEvent::Insert("[@a, p. 4]".into()), cx);
        assert_eq!(text_of(cx), "As shown [@a, p. 4].\n");
        assert!(ws.read_with(cx, |ws, _| ws.modal.is_none()));
        let c = refs::citation_at(&text_of(cx), 9).unwrap();
        send(CitationEvent::Replace(c.clone(), "[@a; @b]".into()), cx);
        assert_eq!(text_of(cx), "As shown [@a; @b].\n");
        undo(cx);
        assert_eq!(text_of(cx), "As shown [@a, p. 4].\n");
        send(CitationEvent::Remove(c), cx);
        assert_eq!(text_of(cx), "As shown.\n");
        undo(cx);
        undo(cx);
        assert_eq!(text_of(cx), text);
        std::fs::remove_dir_all(&dir).ok();
    }
}
