//! Cites sources at the cursor (or changes a citation) from the document's references
//! (`Name.bib`), which it adds to (`ReferenceForm`), edits and imports into (`ImportDialog`),
//! and shows as BibTeX.

use std::path::PathBuf;
use std::sync::LazyLock;

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, HighlightStyle, KeyDownEvent,
    SharedString, StyledText, Subscription, Window, div, prelude::*, px,
};
use regex::Regex;
use theme::{MONO_FONT, UI_FONT, theme};

use super::{
    ImportDialog, ImportEvent, ReferenceForm, ReferenceFormEvent, hint, input, labelled, read,
    refs::{self, Citation, Reference},
    source_links, text_button,
};
use crate::{
    text_field::{TextField, TextFieldEvent},
    ui::{icon, modal, peanut, tooltip},
};

pub enum CitationEvent {
    /// Insert this citation (`[@a; @b, p. 4]`) at the cursor; `citations::spaced_citation` adds
    /// the space before it the text needs. Close the dialog after.
    Insert(String),
    /// Put this citation in place of the one the dialog was opened on. Close the dialog after.
    Replace(Citation, String),
    /// Delete the citation the dialog was opened on: `citations::removal_range` says what to
    /// delete. Close the dialog after.
    Remove(Citation),
    /// `Name.bib` was written (a reference saved, deleted or imported).
    ReferencesChanged,
    Close,
}

enum View {
    List,
    Form(Entity<ReferenceForm>),
    Import(Entity<ImportDialog>),
    /// The BibLaTeX file as it stands.
    Bib(String),
}

pub struct CitationDialog {
    focus: FocusHandle,
    bib: PathBuf,
    refs: Vec<Reference>,
    query: Entity<TextField>,
    locator: Entity<TextField>,
    /// The keys picked, in order.
    picked: Vec<String>,
    /// The highlighted row.
    cursor: usize,
    /// The citation in the text being changed, when opened from one.
    changing: Option<Citation>,
    view: View,
    error: Option<String>,
    _subs: Vec<Subscription>,
    _child_sub: Option<Subscription>,
}

impl EventEmitter<CitationEvent> for CitationDialog {}

impl Focusable for CitationDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl CitationDialog {
    /// The dialog of the document whose BibLaTeX file is `bib`: to insert a citation, or to
    /// change `changing` (see `citations::citation_at`), whose sources start picked.
    pub fn new(bib: PathBuf, changing: Option<Citation>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| TextField::new("An author, a title or a year", cx));
        let locator = cx.new(|cx| {
            let mut f = TextField::new("e.g. p. 4", cx);
            if let Some(l) = changing.as_ref().and_then(|c| c.locators.last()) {
                f.set_text(l, cx);
            }
            f
        });
        let subs = vec![
            cx.subscribe(&query, |this, _, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Changed => {
                    this.cursor = 0;
                    cx.notify();
                }
                TextFieldEvent::Up => {
                    this.cursor = this.cursor.saturating_sub(1);
                    cx.notify();
                }
                TextFieldEvent::Down => {
                    this.cursor = (this.cursor + 1).min(this.rows(cx).len().saturating_sub(1));
                    cx.notify();
                }
                // Enter picks the highlighted source; ⌘↩ inserts.
                TextFieldEvent::Submit { .. } => {
                    if let Some(k) = this.rows(cx).get(this.cursor).map(|r| r.key.clone()) {
                        this.toggle(k, cx);
                    }
                }
                TextFieldEvent::Cancel => cx.emit(CitationEvent::Close),
            }),
            cx.subscribe(&locator, |this, _, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Submit { .. } => this.submit(cx),
                TextFieldEvent::Cancel => cx.emit(CitationEvent::Close),
                _ => {}
            }),
        ];
        let mut this = Self {
            focus: cx.focus_handle(),
            bib,
            refs: Vec::new(),
            query: query.clone(),
            locator,
            picked: changing.as_ref().map(|c| c.keys.clone()).unwrap_or_default(),
            cursor: 0,
            changing,
            view: View::List,
            error: None,
            _subs: subs,
            _child_sub: None,
        };
        this.reload();
        query.focus_handle(cx).focus(window, cx);
        this
    }

    fn reload(&mut self) {
        match read(&self.bib) {
            Ok(b) => {
                self.refs = refs::list(&b);
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// The references matching every word of the search.
    fn rows(&self, cx: &App) -> Vec<&Reference> {
        let q = self.query.read(cx).text().to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        self.refs
            .iter()
            .filter(|r| {
                let text = format!("{} {} {} {} {}", r.key, r.authors.join(" "), r.year, refs::plain(&r.title), refs::plain(&r.container))
                    .to_lowercase();
                words.iter().all(|w| text.contains(w))
            })
            .collect()
    }

    fn toggle(&mut self, key: String, cx: &mut Context<Self>) {
        match self.picked.iter().position(|k| *k == key) {
            Some(i) => {
                self.picked.remove(i);
            }
            None => self.picked.push(key),
        }
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.view, View::List) {
            if let View::Bib(_) = self.view {
                self.view = View::List;
                cx.notify();
            }
            return;
        }
        if self.picked.is_empty() {
            let Some(k) = self.rows(cx).get(self.cursor).map(|r| r.key.clone()) else {
                return;
            };
            self.picked.push(k);
        }
        // A key kept keeps its locator; the field's is the last one's.
        let locator = self.locator.read(cx).text().to_string();
        let n = self.picked.len();
        let locators: Vec<String> = self
            .picked
            .iter()
            .enumerate()
            .map(|(i, k)| {
                if i == n - 1 {
                    return locator.clone();
                }
                self.changing
                    .as_ref()
                    .and_then(|c| c.keys.iter().position(|x| x == k).map(|j| c.locators[j].clone()))
                    .unwrap_or_default()
            })
            .collect();
        let md = refs::citation_markdown(&self.picked, &locators);
        cx.emit(match &self.changing {
            Some(c) => CitationEvent::Replace(c.clone(), md),
            None => CitationEvent::Insert(md),
        });
    }

    /// Back to the list from a form, the import or the BibTeX.
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.view = View::List;
        self._child_sub = None;
        self.query.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Shows the form for a new reference (`key` prefilled, maybe "").
    pub fn show_new(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.show_form(None, key, window, cx);
    }

    /// Shows the form for the reference of `key`.
    pub fn show_edit(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.show_form(Some(key), "", window, cx);
    }

    fn show_form(&mut self, old: Option<&str>, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let bib = self.bib.clone();
        let form = cx.new(|cx| ReferenceForm::new(bib, old, key, true, window, cx));
        self._child_sub = Some(cx.subscribe_in(&form, window, |this, _, e: &ReferenceFormEvent, window, cx| {
            match e {
                ReferenceFormEvent::Saved(r) => {
                    let fresh = !this.refs.iter().any(|x| x.key == r.key);
                    if fresh && !this.picked.contains(&r.key) {
                        this.picked.push(r.key.clone());
                    }
                    this.reload();
                    cx.emit(CitationEvent::ReferencesChanged);
                }
                ReferenceFormEvent::Deleted(k) => {
                    this.picked.retain(|p| p != k);
                    this.reload();
                    cx.emit(CitationEvent::ReferencesChanged);
                }
                ReferenceFormEvent::Close => {}
            }
            this.back(window, cx);
        }));
        self.view = View::Form(form);
        cx.notify();
    }

    /// Shows the import.
    pub fn show_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bib = self.bib.clone();
        let import = cx.new(|cx| ImportDialog::new(bib, true, window, cx));
        self._child_sub = Some(cx.subscribe_in(&import, window, |this, _, e: &ImportEvent, window, cx| {
            if let ImportEvent::Imported(_) = e {
                this.reload();
                cx.emit(CitationEvent::ReferencesChanged);
            }
            this.back(window, cx);
        }));
        self.view = View::Import(import);
        cx.notify();
    }

    /// Shows the references as BibTeX (read only).
    pub fn show_bibtex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match read(&self.bib) {
            Ok(b) => {
                self.view = View::Bib(b);
                self.focus.focus(window, cx);
            }
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }
}

static BIB_PARTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)(@\w+)(\s*\{\s*)([^,\s]*)|^(\s*)([\w:.-]+)(\s*=)|(%.*)$").unwrap()
});

/// The BibTeX with entry types, keys, field names and comments colored.
fn bibtex(text: &str) -> StyledText {
    let t = theme();
    let mut marks = Vec::new();
    for m in BIB_PARTS.captures_iter(text) {
        for (g, color) in [(1, t.accent_ink), (3, t.roast), (5, t.quote), (7, t.muted)] {
            if let Some(x) = m.get(g).filter(|x| !x.is_empty()) {
                marks.push((x.range(), HighlightStyle { color: Some(color), ..Default::default() }));
            }
        }
    }
    StyledText::new(text.to_string()).with_highlights(marks)
}

impl Render for CitationDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.view {
            View::Form(f) => return f.clone().into_any_element(),
            View::Import(i) => return i.clone().into_any_element(),
            _ => {}
        }
        let t = theme();
        let weak = cx.entity().downgrade();
        let on_error = move |e: String, cx: &mut App| {
            weak.update(cx, |this, cx| {
                this.error = Some(e);
                cx.notify();
            })
            .ok();
        };
        let footer = div().flex().items_center().gap(px(8.));
        let (title, body, footer) = if let View::Bib(b) = &self.view {
            let body = div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(if b.is_empty() {
                    hint("No references yet.").into_any_element()
                } else {
                    div()
                        .id("bibtex")
                        .max_h(px(420.))
                        .overflow_y_scroll()
                        .p(px(10.))
                        .rounded(px(8.))
                        .bg(t.code_bg)
                        .font_family(MONO_FONT)
                        .text_size(px(12.))
                        .child(bibtex(b))
                        .into_any_element()
                })
                .child(hint(
                    "The document's references as kept in Name.bib beside it (BibLaTeX). Change them with New reference, Import, or a reference's edit button.",
                ));
            let footer = footer.child(div().flex_1()).child(
                text_button("cite-back", None, "Back", false, true)
                    .tooltip(tooltip("Back to the list"))
                    .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
            );
            ("BibTeX", body, footer)
        } else {
            let rows = self.rows(cx);
            let cursor = self.cursor.min(rows.len().saturating_sub(1));
            let cited = self.changing.as_ref().map(|c| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().text_size(px(12.)).font_weight(gpui::FontWeight::SEMIBOLD).child("Cites"))
                    .children(c.keys.iter().map(|k| match self.refs.iter().find(|r| &r.key == k) {
                        Some(r) => div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().text_color(t.roast).font_weight(gpui::FontWeight::SEMIBOLD).child(refs::who_when(r)))
                            .child(div().flex_1().truncate().child(non_empty(refs::plain(&r.title), "Untitled")))
                            .child(source_links(r, &self.bib, on_error.clone())),
                        None => div()
                            .text_color(t.danger)
                            .child(format!("@{k} isn't in this document's references")),
                    }))
            });
            let list = if let Some(e) = &self.error {
                empty(e.clone(), true)
            } else if rows.is_empty() {
                empty(
                    if self.refs.is_empty() {
                        "No references yet: add one with New reference, or Import some."
                    } else {
                        "None of the document's references match."
                    }
                    .into(),
                    false,
                )
            } else {
                div()
                    .id("cite-list")
                    .flex()
                    .flex_col()
                    .max_h(px(300.))
                    .overflow_y_scroll()
                    .p(px(4.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(t.border)
                    .children(rows.iter().enumerate().map(|(i, r)| {
                        let picked = self.picked.contains(&r.key);
                        let (k1, k2) = (r.key.clone(), r.key.clone());
                        let who = refs::authors_short(&r.authors);
                        let who = if r.year.is_empty() {
                            non_empty(who, "No author")
                        } else {
                            format!("{} · {}", non_empty(who, "No author"), r.year)
                        };
                        let container = refs::plain(&r.container);
                        div()
                            .id(("cite-row", i))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .px(px(10.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .when(i == cursor, |d| d.bg(t.cream))
                            .when(picked, |d| d.bg(t.active))
                            .tooltip(tooltip(if picked { "Unpick this source (↩)" } else { "Pick this source to cite (↩)" }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.cursor = i;
                                this.toggle(k1.clone(), cx);
                            }))
                            .child(if picked {
                                icon("check").text_color(t.accent)
                            } else {
                                icon("book-open")
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().truncate().text_color(t.roast).font_weight(gpui::FontWeight::SEMIBOLD).child(who))
                                    .child(div().truncate().child(non_empty(refs::plain(&r.title), "Untitled")))
                                    .when(!container.is_empty(), |d| {
                                        d.child(div().truncate().text_size(px(12.)).text_color(t.muted).child(container))
                                    }),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .font_family(MONO_FONT)
                                    .text_size(px(11.))
                                    .text_color(t.muted)
                                    .child(format!("@{}", r.key)),
                            )
                            .child(source_links(r, &self.bib, on_error.clone()))
                            .child(
                                div()
                                    .id(SharedString::from(format!("cite-edit-{}", r.key)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(22.))
                                    .rounded(px(5.))
                                    .hover(|s| s.bg(t.hover))
                                    .tooltip(tooltip("Edit reference"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.show_edit(&k2, window, cx);
                                    }))
                                    .child(icon("pencil").size(px(14.))),
                            )
                    }))
                    .into_any_element()
            };
            let locator_label = match self.picked.last() {
                Some(k) => format!("Page or section, for @{k}"),
                None => "Page or section".into(),
            };
            let body = div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .children(cited)
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(8.))
                        .child(div().flex_1().child(labelled("Search the document's references", input(&self.query))))
                        .child(
                            text_button("cite-new", Some("plus"), "New reference", false, true)
                                .tooltip(tooltip("New reference: enter a source by hand"))
                                .on_click(cx.listener(|this, _, window, cx| this.show_new("", window, cx))),
                        )
                        .child(
                            text_button("cite-import", Some("file-up"), "Import…", false, true)
                                .tooltip(tooltip("Add BibTeX or RIS"))
                                .on_click(cx.listener(|this, _, window, cx| this.show_import(window, cx))),
                        )
                        .child(
                            text_button("cite-bibtex", Some("braces"), "BibTeX", false, true)
                                .tooltip(tooltip("See the references as BibTeX"))
                                .on_click(cx.listener(|this, _, window, cx| this.show_bibtex(window, cx))),
                        ),
                )
                .child(list)
                .child(
                    div()
                        .when(self.picked.is_empty(), |d| d.opacity(0.5))
                        .child(labelled(locator_label, input(&self.locator))),
                )
                .child(hint(
                    "Enter picks a source; pick several to cite them together. Citations read [@key] in the text, and the reference list goes at the end, or where a line holds [References]. The citation style (APA, Chicago…) is under Style on the ribbon.",
                ));
            let can = !self.picked.is_empty() || !rows.is_empty();
            let changing = self.changing.is_some();
            let footer = footer
                .when(changing, |d| {
                    d.child(
                        text_button("cite-remove", Some("trash-2"), "Remove", false, true)
                            .tooltip(tooltip("Remove the citation"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(c) = this.changing.clone() {
                                    cx.emit(CitationEvent::Remove(c));
                                }
                            })),
                    )
                })
                .when(!self.picked.is_empty(), |d| {
                    d.child(div().text_color(t.muted).child(format!("{} picked", self.picked.len())))
                })
                .child(div().flex_1())
                .child(
                    text_button("cite-cancel", None, "Cancel", false, true)
                        .tooltip(tooltip("Cancel (Esc)"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(CitationEvent::Close))),
                )
                .child(
                    text_button("cite-insert", None, if changing { "Change" } else { "Insert" }, true, can)
                        .tooltip(tooltip(if changing { "Change the citation (⌘↩)" } else { "Insert the citation (⌘↩)" }))
                        .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                );
            (if changing { "Change citation" } else { "Citation" }, body, footer)
        };
        modal(
            "citation-dialog",
            title,
            cx.listener(|_, _: &(), _, cx| cx.emit(CitationEvent::Close)),
            div()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| match e.keystroke.key.as_str() {
                    "escape" if matches!(this.view, View::Bib(_)) => this.back(window, cx),
                    "escape" => cx.emit(CitationEvent::Close),
                    "enter" if e.keystroke.modifiers.platform => this.submit(cx),
                    _ => {}
                }))
                .w(px(640.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .font_family(UI_FONT)
                .child(body)
                .child(footer),
        )
        .into_any_element()
    }
}

fn non_empty(s: String, or: &str) -> String {
    if s.is_empty() { or.into() } else { s }
}

/// The list's place when it has nothing to show, or an error.
fn empty(text: String, error: bool) -> gpui::AnyElement {
    let t = theme();
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .p(px(18.))
        .rounded(px(12.))
        .bg(t.panel)
        .when(error, |d| d.text_color(t.danger))
        .child(peanut().size(px(22.)))
        .child(text)
        .into_any_element()
}
