//! Cites sources at the cursor (or changes a citation) from the document's references
//! (`Name.bib`), which it adds to (`ReferenceForm`), edits and imports into (`ImportDialog`),
//! and shows as BibTeX; or, in a document that syncs with Zotero, from the Zotero collection its
//! front matter names, through Better BibTeX, copied into those references when cited. It asks
//! which collection to sync with on turning syncing on, and until Zotero is open with Better
//! BibTeX, shows how to set them up.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, HighlightStyle,
    KeyDownEvent, ScrollHandle, SharedString, StyledText, Subscription, Window, div, prelude::*,
    px,
};
use regex::Regex;
use theme::{MONO_FONT, UI_FONT, theme};

use super::{
    ImportDialog, ImportEvent, ReferenceForm, ReferenceFormEvent, checkbox, hint, input, labelled,
    read,
    refs::{self, Citation, Reference},
    source_links, text_button,
    zotero::{self, Audit, Collection, Source, Status},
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
    /// Sync the document's sources with this Zotero collection (a path, "all"), or stop (""):
    /// the front matter's `zotero`.
    SetZotero(String),
    /// Something to tell the writer.
    Message(String),
    Close,
}

enum View {
    List,
    Form(Entity<ReferenceForm>),
    Import(Entity<ImportDialog>),
    /// The BibLaTeX file as it stands.
    Bib(String),
    /// How to set up Zotero and Better BibTeX.
    Setup,
    /// Which collection to sync with.
    Choose,
    /// The cited sources outside the collection synced with.
    Audit(Audit),
}

/// A source listed: from the document's references, or from Zotero.
struct Row<'a> {
    key: &'a str,
    who: String,
    year: &'a str,
    title: String,
    container: String,
    reference: Option<&'a Reference>,
}

pub struct CitationDialog {
    focus: FocusHandle,
    bib: PathBuf,
    refs: Vec<Reference>,
    query: Entity<TextField>,
    locator: Entity<TextField>,
    /// The keys picked, in order.
    picked: Vec<String>,
    /// The picked ones from Zotero, copied into the references on inserting.
    from_zotero: HashMap<String, Source>,
    /// The highlighted row.
    cursor: usize,
    scroll: ScrollHandle,
    /// The citation in the text being changed, when opened from one.
    changing: Option<Citation>,
    view: View,
    error: Option<String>,
    /// The front matter's `zotero`: the collection synced with ("all"), or "".
    sync: String,
    /// Whether Zotero is open with Better BibTeX: None until asked.
    status: Option<Status>,
    checking: bool,
    collections: Vec<Collection>,
    collections_loaded: bool,
    /// The collection chosen to sync with.
    choice: String,
    /// The collection list under "Synced with", open.
    picker: bool,
    results: Vec<Source>,
    searching: bool,
    /// Counts searches: only the latest one's answer is shown.
    asked: usize,
    busy: bool,
    /// The document's text, to check which sources it cites against Zotero.
    text: String,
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
    /// change `changing` (see `citations::citation_at`), whose sources start picked. `sync` is
    /// the front matter's `zotero` ("" when the document doesn't sync with Zotero).
    pub fn new(
        bib: PathBuf,
        changing: Option<Citation>,
        sync: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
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
                    this.scroll.scroll_to_item(0);
                    this.find(cx);
                    cx.notify();
                }
                TextFieldEvent::Up => {
                    this.cursor = this.cursor.saturating_sub(1);
                    this.scroll.scroll_to_item(this.cursor);
                    cx.notify();
                }
                TextFieldEvent::Down => {
                    this.cursor = (this.cursor + 1).min(this.row_count(cx).saturating_sub(1));
                    this.scroll.scroll_to_item(this.cursor);
                    cx.notify();
                }
                // Enter picks the highlighted source; ⌘↩ inserts.
                TextFieldEvent::Submit { .. } => this.toggle_at_cursor(cx),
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
            picked: changing
                .as_ref()
                .map(|c| c.keys.clone())
                .unwrap_or_default(),
            from_zotero: HashMap::new(),
            cursor: 0,
            scroll: ScrollHandle::new(),
            changing,
            view: View::List,
            error: None,
            sync,
            status: None,
            checking: false,
            collections: Vec::new(),
            collections_loaded: false,
            choice: "all".into(),
            picker: false,
            results: Vec::new(),
            searching: false,
            asked: 0,
            busy: false,
            text: String::new(),
            _subs: subs,
            _child_sub: None,
        };
        this.reload();
        if this.syncs() {
            this.check(cx);
        }
        query.focus_handle(cx).focus(window, cx);
        this
    }

    fn reload(&mut self) {
        match read(&self.bib) {
            Ok(b) => {
                self.refs = refs::list(&b);
                self.cursor = 0;
                self.scroll.scroll_to_item(0);
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn syncs(&self) -> bool {
        !self.sync.is_empty()
    }

    fn syncs_all(&self) -> bool {
        self.sync.eq_ignore_ascii_case("all")
    }

    fn ready(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.bbt)
    }

    /// The setup shows in place of the rest until Zotero is ready.
    fn setting_up(&self) -> bool {
        matches!(self.view, View::Setup)
            || ((self.syncs() || matches!(self.view, View::Choose)) && !self.ready())
    }

    /// The collection the document syncs with; None for the whole library, or while it isn't
    /// found.
    fn sync_collection(&self) -> Option<&Collection> {
        (!self.syncs_all())
            .then(|| self.collections.iter().find(|c| c.path == self.sync))
            .flatten()
    }

    /// Syncing with a collection Zotero doesn't have.
    fn collection_missing(&self) -> bool {
        self.syncs()
            && !self.syncs_all()
            && self.collections_loaded
            && self.sync_collection().is_none()
    }

    fn collection_label(&self, c: &Collection) -> String {
        let many = self.collections.iter().any(|x| x.library != c.library);
        if many {
            format!("{} › {}", c.library, c.name)
        } else {
            c.name.clone()
        }
    }

    /// Asks whether Zotero is open with Better BibTeX; then, syncing or choosing, reads its
    /// collections and searches.
    fn check(&mut self, cx: &mut Context<Self>) {
        self.check_status(true, cx);
    }

    fn check_status(&mut self, reload: bool, cx: &mut Context<Self>) {
        self.checking = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let status = cx
                .background_executor()
                .spawn(async { zotero::status() })
                .await;
            this.update(cx, |this, cx| {
                this.checking = false;
                this.status = Some(status);
                if reload
                    && this.ready()
                    && !matches!(this.view, View::Setup)
                    && (this.syncs() || matches!(this.view, View::Choose))
                {
                    this.error = None;
                    this.load_collections(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_collections(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_executor()
                .spawn(async { zotero::collections() })
                .await;
            this.update(cx, |this, cx| {
                match got {
                    Ok(c) => {
                        this.collections = c;
                        this.collections_loaded = true;
                    }
                    Err(e) => this.error = Some(e.to_string()),
                }
                this.find(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Searches Zotero once typing pauses. With a collection, an empty search lists all of it.
    fn find(&mut self, cx: &mut Context<Self>) {
        if !self.syncs() || self.setting_up() || !matches!(self.view, View::List) {
            return;
        }
        self.asked += 1;
        let n = self.asked;
        let q = self.query.read(cx).text().trim().to_string();
        let inside = self.sync_collection().cloned();
        // Don't let Enter pick a result from the previous query or collection.
        self.results.clear();
        if (q.is_empty() && inside.is_none()) || (!self.syncs_all() && inside.is_none()) {
            self.searching = false;
            return;
        }
        self.searching = true;
        cx.spawn(async move |this, cx| {
            if !q.is_empty() {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
            }
            if this
                .read_with(cx, |this, _| this.asked != n)
                .unwrap_or(true)
            {
                return;
            }
            let found = cx
                .background_executor()
                .spawn(async move { zotero::search(&q, inside.as_ref()) })
                .await;
            this.update(cx, |this, cx| {
                if this.asked != n {
                    return;
                }
                this.searching = false;
                match found {
                    Ok(r) => {
                        this.results = r;
                        this.cursor = 0;
                        this.scroll.scroll_to_item(0);
                        this.error = None;
                    }
                    Err(e) => {
                        this.error = Some(e.to_string());
                        // Reloading collections here would retry a failed search forever.
                        this.check_status(false, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn matching(&self, cx: &App) -> impl Iterator<Item = &Reference> {
        let q = self.query.read(cx).text().trim().to_lowercase();
        self.refs.iter().filter(move |r| {
            if q.is_empty() {
                return true;
            }
            let text = format!(
                "{} {} {} {} {}",
                r.key,
                r.authors.join(" "),
                r.year,
                refs::plain(&r.title),
                refs::plain(&r.container)
            )
            .to_lowercase();
            q.split_whitespace().all(|w| text.contains(w))
        })
    }

    fn row_count(&self, cx: &App) -> usize {
        if self.syncs() {
            self.results.len()
        } else {
            self.matching(cx).count()
        }
    }

    fn rows(&self, cx: &App) -> Vec<Row<'_>> {
        if self.syncs() {
            return self
                .results
                .iter()
                .map(|s| Row {
                    key: &s.key,
                    who: s.authors.clone(),
                    year: &s.year,
                    title: s.title.clone(),
                    container: s.container.clone(),
                    reference: None,
                })
                .collect();
        }
        self.matching(cx)
            .map(|r| Row {
                key: &r.key,
                who: refs::authors_short(&r.authors),
                year: &r.year,
                title: refs::plain(&r.title),
                container: refs::plain(&r.container),
                reference: Some(r),
            })
            .collect()
    }

    fn toggle_at_cursor(&mut self, cx: &mut Context<Self>) {
        let key = if self.syncs() {
            self.results.get(self.cursor).map(|s| s.key.clone())
        } else {
            self.matching(cx).nth(self.cursor).map(|r| r.key.clone())
        };
        if let Some(key) = key {
            self.toggle(&key, cx);
        }
    }

    fn toggle(&mut self, key: &str, cx: &mut Context<Self>) {
        match self.picked.iter().position(|k| k == key) {
            Some(i) => {
                self.picked.remove(i);
                self.from_zotero.remove(key);
            }
            None => {
                if self.syncs() {
                    let Some(s) = self.results.get(self.cursor).filter(|s| s.key == key) else {
                        return;
                    };
                    self.from_zotero.insert(key.to_owned(), s.clone());
                }
                self.picked.push(key.to_owned());
            }
        }
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        match &self.view {
            View::Bib(_) => {
                self.view = View::List;
                cx.notify();
                return;
            }
            View::Audit(a) => {
                if a.hand_entered.is_empty() {
                    cx.emit(CitationEvent::Close);
                } else {
                    self.import_to_zotero(a.hand_entered.clone(), cx);
                }
                return;
            }
            View::Form(_) | View::Import(_) => return,
            _ if self.setting_up() => {
                if self.ready() {
                    self.view = View::Choose;
                }
                self.check(cx);
                return;
            }
            View::Choose => return self.confirm_sync(cx),
            _ => {}
        }
        if self.picked.is_empty() {
            self.toggle_at_cursor(cx);
            if self.picked.is_empty() {
                return;
            }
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
                    .and_then(|c| {
                        c.keys
                            .iter()
                            .position(|x| x == k)
                            .map(|j| c.locators[j].clone())
                    })
                    .unwrap_or_default()
            })
            .collect();
        // A key kept keeps its `-`; a citation in a sentence stays one while it cites one source.
        let year_only: Vec<bool> = self
            .picked
            .iter()
            .map(|k| {
                self.changing.as_ref().is_some_and(|c| {
                    c.keys
                        .iter()
                        .position(|x| x == k)
                        .is_some_and(|j| c.year_only[j])
                })
            })
            .collect();
        let md = match &self.changing {
            Some(c) if c.narrative && n == 1 => refs::narrative_markdown(&self.picked[0], &locator),
            _ => refs::citation_markdown(&self.picked, &locators, &year_only),
        };
        let event = match &self.changing {
            Some(c) => CitationEvent::Replace(c.clone(), md),
            None => CitationEvent::Insert(md),
        };
        let sources: Vec<Source> = self
            .picked
            .iter()
            .filter_map(|k| self.from_zotero.get(k).cloned())
            .collect();
        if sources.is_empty() {
            cx.emit(event);
            return;
        }
        // Sources from Zotero are copied into the references first.
        self.busy = true;
        cx.notify();
        let bib = self.bib.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { zotero::add_sources(&bib, &sources) })
                .await;
            this.update(cx, |this, cx| {
                this.busy = false;
                match res {
                    Ok(()) => {
                        cx.emit(CitationEvent::ReferencesChanged);
                        cx.emit(event);
                    }
                    Err(e) => {
                        this.error = Some(e.to_string());
                        this.check_status(false, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Turning syncing on warns of cited sources outside the collection.
    fn confirm_sync(&mut self, cx: &mut Context<Self>) {
        let choice = self.choice.clone();
        cx.emit(CitationEvent::SetZotero(choice.clone()));
        self.sync = choice.clone();
        self.view = View::List;
        self.find(cx);
        let (bib, text) = (self.bib.clone(), self.text.clone());
        cx.spawn(async move |this, cx| {
            let a = cx
                .background_executor()
                .spawn(async move { zotero::audit(&bib, &text, &choice) })
                .await;
            this.update(cx, |this, cx| {
                match a {
                    Ok(a) if !a.is_empty() => this.view = View::Audit(a),
                    Ok(_) => {}
                    Err(e) => cx.emit(CitationEvent::Message(format!("Zotero: {e}"))),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Adds the hand-entered sources to Zotero, in the collection synced with.
    fn import_to_zotero(&mut self, keys: Vec<String>, cx: &mut Context<Self>) {
        self.busy = true;
        cx.notify();
        let (bib, sync) = (self.bib.clone(), self.sync.clone());
        cx.spawn(async move |this, cx| {
            let n = keys.len();
            let res = cx
                .background_executor()
                .spawn(async move { zotero::import_to_zotero(&bib, &keys, &sync) })
                .await;
            this.update(cx, |this, cx| {
                this.busy = false;
                match res {
                    Ok((imported, rekeyed)) => {
                        cx.emit(CitationEvent::ReferencesChanged);
                        cx.emit(CitationEvent::Message(if rekeyed.is_empty() {
                            format!("Imported {imported} into Zotero.")
                        } else {
                            let keys: Vec<String> = rekeyed.iter().map(|k| format!("@{k}")).collect();
                            format!(
                                "Imported {n} into Zotero, but it gave {} other keys: those stay as entered here.",
                                keys.join(", ")
                            )
                        }));
                        cx.emit(CitationEvent::Close);
                    }
                    Err(e) => this.error = Some(e.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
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

    fn show_form(
        &mut self,
        old: Option<&str>,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bib = self.bib.clone();
        let form = cx.new(|cx| ReferenceForm::new(bib, old, key, true, window, cx));
        self._child_sub = Some(cx.subscribe_in(
            &form,
            window,
            |this, _, e: &ReferenceFormEvent, window, cx| {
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
            },
        ));
        self.view = View::Form(form);
        cx.notify();
    }

    /// Shows the import.
    pub fn show_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bib = self.bib.clone();
        let import = cx.new(|cx| ImportDialog::new(bib, true, window, cx));
        self._child_sub =
            Some(
                cx.subscribe_in(&import, window, |this, _, e: &ImportEvent, window, cx| {
                    if let ImportEvent::Imported(n) = e {
                        this.reload();
                        cx.emit(CitationEvent::ReferencesChanged);
                        let s = if *n == 1 { "reference" } else { "references" };
                        cx.emit(CitationEvent::Message(format!("Imported {n} {s}.")));
                    }
                    this.back(window, cx);
                }),
            );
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

    /// Shows how to set up Zotero and Better BibTeX (Set Up on the ribbon).
    pub fn show_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.view = View::Setup;
        self.focus.focus(window, cx);
        self.check(cx);
    }

    /// Asks which collection to sync with (turning Sync Zotero on).
    pub fn show_choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.view = View::Choose;
        self.focus.focus(window, cx);
        self.check(cx);
    }

    /// Lists the cited sources outside the collection synced with (after Update).
    pub fn show_audit(&mut self, audit: Audit, window: &mut Window, cx: &mut Context<Self>) {
        self.view = View::Audit(audit);
        self.focus.focus(window, cx);
        self.load_collections(cx);
    }

    /// The document's text, for checking which sources it cites against Zotero.
    pub fn set_text(&mut self, text: String) {
        self.text = text;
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
                marks.push((
                    x.range(),
                    HighlightStyle {
                        color: Some(color),
                        ..Default::default()
                    },
                ));
            }
        }
    }
    StyledText::new(text.to_string()).with_highlights(marks)
}

const ZOTERO_URL: &str = "https://www.zotero.org/download/";
const BBT_URL: &str = "https://github.com/retorquere/zotero-better-bibtex/releases/latest";
const BBT_HELP: &str = "https://retorque.re/zotero-better-bibtex/installation/";

/// A link opening a web page.
fn web_link(id: &'static str, label: &'static str, url: &'static str) -> impl IntoElement {
    let t = theme();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(3.))
        .text_color(t.accent_ink)
        .cursor_pointer()
        .hover(|s| s.underline())
        .on_click(move |_, _, cx| cx.open_url(url))
        .child(label)
        .child(icon("external-link").size(px(11.)).text_color(t.accent_ink))
}

/// A step of the setup, ticked when done.
fn step(done: bool, title: &str, body: AnyElement) -> Div {
    let t = theme();
    div()
        .flex()
        .gap(px(10.))
        .child(if done {
            icon("circle-check").size(px(18.)).text_color(t.accent)
        } else {
            icon("circle").size(px(18.)).text_color(t.muted)
        })
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(4.))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(title.to_string()),
                )
                .child(body),
        )
}

impl CitationDialog {
    fn setup_body(&self, cx: &mut Context<Self>) -> (Div, Div) {
        let t = theme();
        let footer = div().flex().items_center().gap(px(8.));
        let Some(s) = &self.status else {
            return (
                div().child(empty("Looking for Zotero…".into(), false)),
                footer.child(div().flex_1()).child(cancel(cx)),
            );
        };
        let ok = |s: String| div().text_color(t.accent_ink).child(s).into_any_element();
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().text_color(t.quote).child(
                "Peanut Writer finds your sources in Zotero, the free reference manager, through Better BibTeX, a free Zotero add-on. Better BibTeX gives each source a short citation key, like smith2020, and lets other apps search your library and copy the sources you cite. Zotero alone doesn't. Set them up once:",
            ))
            .child(step(
                s.zotero,
                "Open Zotero",
                if s.zotero {
                    ok("Zotero is open.".into())
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child("Install Zotero 7 if you haven't, and open it. Peanut Writer reaches it while it runs.")
                        .child(web_link("z-dl", "Download Zotero", ZOTERO_URL))
                        .into_any_element()
                },
            ))
            .child(step(
                s.bbt,
                "Add Better BibTeX to Zotero",
                if s.bbt {
                    ok(format!("Better BibTeX {} is ready.", s.version))
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .flex()
                                .gap(px(4.))
                                .child("1. Download the .xpi file of the latest release:")
                                .child(web_link("z-bbt", "Better BibTeX releases", BBT_URL)),
                        )
                        .child("2. In Zotero, choose Tools → Plugins.")
                        .child("3. Drag the .xpi file onto that window, or use its gear menu → Install Plugin From File…")
                        .child("4. Restart Zotero when it asks, then let it finish setting up keys.")
                        .child(web_link("z-help", "Better BibTeX's install guide", BBT_HELP))
                        .into_any_element()
                },
            ))
            .when(!s.error.is_empty(), |d| d.child(div().text_color(t.danger).child(s.error.clone())));
        let footer = footer
            .child(
                text_button(
                    "z-check",
                    Some("refresh-cw"),
                    if self.checking {
                        "Checking…"
                    } else {
                        "Check again"
                    },
                    false,
                    !self.checking,
                )
                .tooltip(tooltip("Check again: look for Zotero and Better BibTeX"))
                .on_click(cx.listener(|this, _, _, cx| this.check(cx))),
            )
            .child(div().flex_1())
            .child(cancel(cx))
            .when(self.ready(), |d| {
                d.child(
                    text_button("z-continue", None, "Continue", true, true)
                        .tooltip(tooltip("Continue (⌘↩)"))
                        .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                )
            });
        (body, footer)
    }

    /// The collections to pick from: All of Zotero first; `on` is the one chosen.
    fn collection_list(
        &self,
        on: &str,
        pick: fn(&mut Self, String, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = theme();
        let mut items: Vec<(String, String)> = vec![("all".into(), "All of Zotero".into())];
        if self.collection_missing() && on == self.sync {
            items.push((self.sync.clone(), format!("{} (not found)", self.sync)));
        }
        items.extend(
            self.collections
                .iter()
                .map(|c| (c.path.clone(), self.collection_label(c))),
        );
        div()
            .id("z-collections")
            .flex()
            .flex_col()
            .max_h(px(240.))
            .overflow_y_scroll()
            .p(px(4.))
            .rounded(px(10.))
            .border_1()
            .border_color(t.border)
            .children(items.into_iter().enumerate().map(|(i, (path, label))| {
                let chosen = path.eq_ignore_ascii_case(on);
                div()
                    .id(("z-col", i))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(8.))
                    .py(px(5.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .when(chosen, |d| d.bg(t.active))
                    .on_click(cx.listener(move |this, _, _, cx| pick(this, path.clone(), cx)))
                    .child(checkbox(chosen))
                    .child(label)
            }))
    }

    fn choose_body(&self, cx: &mut Context<Self>) -> (Div, Div) {
        let t = theme();
        let body = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("Sync this document's sources with"))
            .child(self.collection_list(&self.choice.clone(), |this, p, cx| {
                this.choice = p;
                cx.notify();
            }, cx))
            .when_some(self.error.clone(), |d, e| d.child(div().text_color(t.danger).child(e)))
            .child(hint(
                "Citation then searches it, and copies each source you cite into the document's references (Name.bib); Update fetches them from Zotero again. The choice is kept in the front matter, as zotero:.",
            ));
        let footer = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1())
            .child(cancel(cx))
            .child(
                text_button("z-sync", None, "Sync", true, true)
                    .tooltip(tooltip("Sync with the chosen collection (⌘↩)"))
                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
            );
        (body, footer)
    }

    fn audit_body(&self, a: &Audit, cx: &mut Context<Self>) -> (Div, Div) {
        let t = theme();
        let place = if self.syncs_all() {
            "your Zotero library".to_string()
        } else {
            self.sync_collection()
                .map(|c| c.name.clone())
                .unwrap_or_else(|| self.sync.clone())
        };
        let label = |k: &String| match self.refs.iter().find(|r| &r.key == k) {
            Some(r) => format!(
                "@{k}  {}. {}",
                refs::who_when(r),
                non_empty(refs::plain(&r.title), "Untitled")
            ),
            None => format!("@{k}"),
        };
        let section = |head: String, keys: &[String], note: String| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(head))
                .children(
                    keys.iter()
                        .map(|k| div().pl(px(10.)).truncate().child(label(k))),
                )
                .child(hint(note))
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(format!("Some sources this document cites aren't in {place}."))
            .when(!a.hand_entered.is_empty(), |d| {
                d.child(section(
                    "Entered by hand: Zotero doesn't have them".into(),
                    &a.hand_entered,
                    format!(
                        "Import adds them to Zotero as new items, in {}, and makes these references copies of them.",
                        if self.syncs_all() { "the collection selected in Zotero's window" } else { &place }
                    ),
                ))
            })
            .when(!a.elsewhere.is_empty(), |d| {
                d.child(section(
                    format!("In Zotero, but not in {place}"),
                    &a.elsewhere,
                    "They still cite fine. To keep the collection complete, add them to it in Zotero.".into(),
                ))
            })
            .when(!a.missing.is_empty(), |d| {
                d.child(section(
                    "Not in the document's references".into(),
                    &a.missing,
                    "Their citations show as missing: cite them from Zotero again, or remove them.".into(),
                ))
            })
            .when_some(self.error.clone(), |d, e| d.child(div().text_color(t.danger).child(e)));
        let n = a.hand_entered.len();
        let footer = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1())
            .child(
                text_button("z-keep", None, "Keep as they are", false, true)
                    .tooltip(tooltip("Keep as they are: leave them out of Zotero (Esc)"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CitationEvent::Close))),
            )
            .when(n > 0, |d| {
                d.child(
                    text_button(
                        "z-import",
                        None,
                        if self.busy {
                            "Importing…".to_string()
                        } else {
                            format!("Import {n} into Zotero")
                        },
                        true,
                        !self.busy,
                    )
                    .tooltip(tooltip("Add them to your Zotero library (⌘↩)"))
                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                )
            });
        (body, footer)
    }

    fn bib_body(&self, b: &str, cx: &mut Context<Self>) -> (Div, Div) {
        let t = theme();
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
            .child(hint(if self.syncs() {
                "The document's references as kept in Name.bib beside it (BibLaTeX). Cite a source to add it; Update fetches them from Zotero again."
            } else {
                "The document's references as kept in Name.bib beside it (BibLaTeX). Change them with New reference, Import, or a reference's edit button."
            }));
        let footer = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1())
            .child(
                text_button("cite-back", None, "Back", false, true)
                    .tooltip(tooltip("Back to the list"))
                    .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
            );
        (body, footer)
    }

    fn list_body(&self, cx: &mut Context<Self>) -> (Div, Div) {
        let t = theme();
        let weak = cx.entity().downgrade();
        let on_error = move |e: String, cx: &mut App| {
            weak.update(cx, |this, cx| {
                this.error = Some(e);
                cx.notify();
            })
            .ok();
        };
        let rows = self.rows(cx);
        let can = !self.busy && (!self.picked.is_empty() || !rows.is_empty());
        let cursor = self.cursor.min(rows.len().saturating_sub(1));
        let cited = self.changing.as_ref().map(|c| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child("Cites"),
                )
                .children(c.keys.iter().zip(&c.locators).map(|(k, locator)| {
                    match self.refs.iter().find(|r| &r.key == k) {
                        Some(r) => div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_color(t.roast)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(refs::who_when(r)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .child(non_empty(refs::plain(&r.title), "Untitled")),
                            )
                            .child(source_links(r, &self.bib, locator, on_error.clone())),
                        None => div()
                            .text_color(t.danger)
                            .child(format!("@{k} isn't in this document's references")),
                    }
                }))
        });
        let list = if self.collection_missing() {
            empty(
                format!(
                    "Zotero has no collection “{}”: choose another to sync with.",
                    self.sync
                ),
                true,
            )
        } else if let Some(e) = &self.error {
            empty(e.clone(), true)
        } else if rows.is_empty() {
            let q = !self.query.read(cx).text().trim().is_empty();
            let inside = self.sync_collection().is_some();
            empty(
                match (self.syncs(), self.searching, q, inside) {
                    (true, true, ..) => "Searching…",
                    (true, _, true, true) => "Nothing in this collection matches.",
                    (true, _, true, false) => "Nothing in your Zotero library matches.",
                    (true, _, false, true) => "This collection has no sources with a citation key.",
                    (true, ..) => "Type to search your Zotero library.",
                    _ if self.refs.is_empty() => {
                        "No references yet: add one with New reference, or Import some."
                    }
                    _ => "None of the document's references match.",
                }
                .into(),
                false,
            )
        } else {
            div()
                .id("cite-list")
                .track_scroll(&self.scroll)
                .flex()
                .flex_col()
                .max_h(px(300.))
                .overflow_y_scroll()
                .p(px(4.))
                .rounded(px(12.))
                .border_1()
                .border_color(t.border)
                .children(rows.into_iter().enumerate().map(|(i, r)| {
                    let picked = self.picked.iter().any(|k| k == r.key);
                    let who = non_empty(r.who, "No author");
                    let who = if r.year.is_empty() {
                        who
                    } else {
                        format!("{who} · {}", r.year)
                    };
                    let key = r.key.to_owned();
                    let edit = r.reference.map(|reference| {
                        let k = r.key.to_owned();
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .child(source_links(reference, &self.bib, "", on_error.clone()))
                            .child(
                                div()
                                    .id(SharedString::from(format!("cite-edit-{k}")))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(22.))
                                    .rounded(px(5.))
                                    .hover(|s| s.bg(t.hover))
                                    .tooltip(tooltip("Edit reference"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.show_edit(&k, window, cx);
                                    }))
                                    .child(icon("pencil").size(px(14.))),
                            )
                    });
                    let (title, container) = (r.title, r.container);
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
                        .tooltip(tooltip(if picked {
                            "Unpick this source (↩)"
                        } else {
                            "Pick this source to cite (↩)"
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cursor = i;
                            this.toggle(&key, cx);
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
                                .child(
                                    div()
                                        .truncate()
                                        .text_color(t.roast)
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .child(who),
                                )
                                .child(div().truncate().child(non_empty(title, "Untitled")))
                                .when(!container.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .truncate()
                                            .text_size(px(12.))
                                            .text_color(t.muted)
                                            .child(container),
                                    )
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
                        .children(edit)
                }))
                .into_any_element()
        };
        let locator_label = match self.picked.last() {
            Some(k) => format!("Page or section, for @{k}"),
            None => "Page or section".into(),
        };
        let search_label = if !self.syncs() {
            "Search the document's references".to_string()
        } else if let Some(c) = self.sync_collection() {
            format!("Search {}", c.name)
        } else {
            "Search Zotero".into()
        };
        let synced_label = if self.syncs_all() {
            "All of Zotero".to_string()
        } else {
            self.sync_collection()
                .map(|c| self.collection_label(c))
                .unwrap_or_else(|| self.sync.clone())
        };
        let tools = if self.syncs() {
            div().w(px(220.)).child(labelled(
                "Synced with",
                text_button("z-synced", Some("chevron-down"), synced_label, false, true)
                    .tooltip(tooltip(
                        "The Zotero collection the document's sources sync with",
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.picker = !this.picker;
                        cx.notify();
                    })),
            ))
        } else {
            div()
                .flex()
                .gap(px(8.))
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
                    .child(div().flex_1().child(labelled(search_label, input(&self.query))))
                    .child(tools)
                    .child(
                        text_button("cite-bibtex", Some("braces"), "BibTeX", false, true)
                            .tooltip(tooltip("See the references as BibTeX"))
                            .on_click(cx.listener(|this, _, window, cx| this.show_bibtex(window, cx))),
                    ),
            )
            .when(self.picker, |d| {
                d.child(self.collection_list(&self.sync.clone(), |this, p, cx| {
                    this.picker = false;
                    cx.emit(CitationEvent::SetZotero(p.clone()));
                    this.sync = p;
                    this.find(cx);
                    cx.notify();
                }, cx))
            })
            .child(list)
            .child(
                div()
                    .when(self.picked.is_empty(), |d| d.opacity(0.5))
                    .child(labelled(locator_label, input(&self.locator))),
            )
            .child(hint(format!(
                "Enter picks a source; pick several to cite them together. Citations read [@key] in the text, and the reference list goes at the end, or where a line holds [References]. The citation style (APA, Chicago…) is under Style on the ribbon.{}",
                if self.syncs() { "" } else { " To add sources from Zotero instead, turn on Sync Zotero on the ribbon." }
            )));
        let changing = self.changing.is_some();
        let footer = div()
            .flex()
            .items_center()
            .gap(px(8.))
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
                d.child(
                    div()
                        .text_color(t.muted)
                        .child(format!("{} picked", self.picked.len())),
                )
            })
            .child(div().flex_1())
            .child(cancel(cx))
            .child(
                text_button(
                    "cite-insert",
                    None,
                    if changing { "Change" } else { "Insert" },
                    true,
                    can,
                )
                .tooltip(tooltip(if changing {
                    "Change the citation (⌘↩)"
                } else {
                    "Insert the citation (⌘↩)"
                }))
                .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
            );
        (body, footer)
    }
}

fn cancel(cx: &mut Context<CitationDialog>) -> impl IntoElement {
    text_button("cite-cancel", None, "Cancel", false, true)
        .tooltip(tooltip("Cancel (Esc)"))
        .on_click(cx.listener(|_, _, _, cx| cx.emit(CitationEvent::Close)))
}

impl Render for CitationDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, (body, footer)) = match &self.view {
            View::Form(f) => return f.clone().into_any_element(),
            View::Import(i) => return i.clone().into_any_element(),
            View::Bib(b) => ("BibTeX", self.bib_body(&b.clone(), cx)),
            View::Audit(a) => ("Sources outside Zotero", self.audit_body(&a.clone(), cx)),
            _ if self.setting_up() => (
                if self.status.is_some() {
                    "Set up Zotero"
                } else {
                    "Zotero"
                },
                self.setup_body(cx),
            ),
            View::Choose => ("Sync with Zotero", self.choose_body(cx)),
            _ => (
                if self.changing.is_some() {
                    "Change citation"
                } else {
                    "Citation"
                },
                self.list_body(cx),
            ),
        };
        modal(
            "citation-dialog",
            title,
            cx.listener(|_, _: &(), _, cx| cx.emit(CitationEvent::Close)),
            div()
                .track_focus(&self.focus)
                // Esc is the modal's (it closes); in a source's form it goes back first.
                .on_action(cx.listener(|this, _: &crate::ui::Close, window, cx| {
                    if matches!(this.view, View::Bib(_)) {
                        this.back(window, cx)
                    } else {
                        cx.emit(CitationEvent::Close)
                    }
                }))
                .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                    if e.keystroke.key == "enter" && e.keystroke.modifiers.platform {
                        this.submit(cx)
                    }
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
fn empty(text: String, error: bool) -> AnyElement {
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
