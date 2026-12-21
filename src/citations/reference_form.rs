//! Adds a source to the document's references (`Name.bib`) or edits one. A new one can be filled
//! in from its DOI or ISBN.

use std::path::PathBuf;

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use theme::{UI_FONT, theme};

use super::{hint, input, labelled, lookup, read, refs, refs::Reference, text_button, write};
use crate::{
    text_field::{TextField, TextFieldEvent},
    ui::{modal, tooltip},
};

pub enum ReferenceFormEvent {
    /// Written to `Name.bib`, as saved (its key made up if it was new without one).
    Saved(Box<Reference>),
    /// The reference of this key was deleted from `Name.bib`.
    Deleted(String),
    Close,
}

const TYPES: &[(&str, &str)] = &[
    ("article", "Journal article"),
    ("book", "Book"),
    ("incollection", "Book chapter"),
    ("inproceedings", "Conference paper"),
    ("report", "Report"),
    ("thesis", "Thesis"),
    ("online", "Web page"),
    ("misc", "Other"),
];

#[derive(Clone, Copy, PartialEq)]
enum F {
    Key,
    Title,
    Year,
    Container,
    Publisher,
    Volume,
    Issue,
    Pages,
    Doi,
    Url,
}

const FIELDS: [F; 10] = [
    F::Key,
    F::Title,
    F::Year,
    F::Container,
    F::Publisher,
    F::Volume,
    F::Issue,
    F::Pages,
    F::Doi,
    F::Url,
];

fn slot(r: &mut Reference, f: F) -> &mut String {
    match f {
        F::Key => &mut r.key,
        F::Title => &mut r.title,
        F::Year => &mut r.year,
        F::Container => &mut r.container,
        F::Publisher => &mut r.publisher,
        F::Volume => &mut r.volume,
        F::Issue => &mut r.issue,
        F::Pages => &mut r.pages,
        F::Doi => &mut r.doi,
        F::Url => &mut r.url,
    }
}

fn placeholder(f: F) -> &'static str {
    match f {
        F::Key => "Made from the author, year and title",
        F::Year => "2020",
        F::Pages => "12-34",
        F::Doi => "10.1000/xyz123",
        F::Url => "https://",
        _ => "",
    }
}

/// The types a field shows for: on another it shows only when it holds something.
fn shows(f: F) -> &'static [&'static str] {
    match f {
        F::Container => &["article", "incollection", "inproceedings"],
        F::Publisher => &[
            "book",
            "incollection",
            "inproceedings",
            "report",
            "thesis",
            "misc",
        ],
        F::Volume => &["article", "book", "inproceedings"],
        F::Issue => &["article", "report"],
        F::Pages => &["article", "incollection", "inproceedings"],
        _ => &[],
    }
}

pub struct ReferenceForm {
    focus: FocusHandle,
    bib: PathBuf,
    /// The key of the reference edited; "" for a new one.
    old: String,
    /// As opened: what the form doesn't show (Zotero, file) is kept from it.
    reference: Reference,
    ty: String,
    fields: Vec<(F, Entity<TextField>)>,
    authors: Vec<Entity<TextField>>,
    lookup_id: Entity<TextField>,
    looking: bool,
    /// Delete was clicked once.
    sure: bool,
    /// Opened from the citation dialog: Back returns to it.
    back: bool,
    error: Option<String>,
    subs: Vec<Subscription>,
}

impl EventEmitter<ReferenceFormEvent> for ReferenceForm {}

impl Focusable for ReferenceForm {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ReferenceForm {
    /// The form for the reference of key `old` in the BibLaTeX file `bib`, or for a new one when
    /// `old` is None (`key` prefilled, e.g. from an unknown citation). `back`: opened from the
    /// citation dialog, its Close returns there.
    pub fn new(
        bib: PathBuf,
        old: Option<&str>,
        key: &str,
        back: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut error = None;
        let reference = match old {
            Some(k) => match read(&bib) {
                Ok(b) => refs::list(&b)
                    .into_iter()
                    .find(|r| r.key == k)
                    .unwrap_or_else(|| {
                        error = Some(format!("the references have no @{k} any more"));
                        Reference {
                            key: k.into(),
                            ..refs::blank()
                        }
                    }),
                Err(e) => {
                    error = Some(e);
                    refs::blank()
                }
            },
            None => Reference {
                key: key.into(),
                ..refs::blank()
            },
        };
        let lookup_id =
            cx.new(|cx| TextField::new("10.1038/s41588-019-0405-z or 978-0-14-044913-6", cx));
        let mut this = Self {
            focus: cx.focus_handle(),
            bib,
            old: old.unwrap_or_default().to_string(),
            ty: reference.ty.clone(),
            fields: Vec::new(),
            authors: Vec::new(),
            lookup_id: lookup_id.clone(),
            looking: false,
            sure: false,
            back,
            error,
            subs: Vec::new(),
            reference,
        };
        for f in FIELDS {
            let field = cx.new(|cx| TextField::new(placeholder(f), cx));
            this.subs.push(
                cx.subscribe(&field, |this, _, e: &TextFieldEvent, cx| match e {
                    TextFieldEvent::Submit { .. } => this.save(cx),
                    TextFieldEvent::Cancel => cx.emit(ReferenceFormEvent::Close),
                    _ => {}
                }),
            );
            this.fields.push((f, field));
        }
        this.subs.push(cx.subscribe_in(
            &lookup_id,
            window,
            |this, _, e: &TextFieldEvent, window, cx| match e {
                TextFieldEvent::Submit { .. } => this.lookup(window, cx),
                TextFieldEvent::Cancel => cx.emit(ReferenceFormEvent::Close),
                _ => cx.notify(),
            },
        ));
        let r = this.reference.clone();
        this.fill(&r, window, cx);
        if this.old.is_empty() {
            lookup_id.focus_handle(cx).focus(window, cx);
        } else if let Some(a) = this.authors.first() {
            a.focus_handle(cx).focus(window, cx);
        }
        this
    }

    /// Puts `r` in the fields (the key typed stays when looking up).
    fn fill(&mut self, r: &Reference, window: &mut Window, cx: &mut Context<Self>) {
        self.ty = r.ty.clone();
        let mut r = r.clone();
        for (f, field) in &self.fields {
            let v = slot(&mut r, *f).clone();
            field.update(cx, |field, cx| field.set_text(&v, cx));
        }
        self.authors.clear();
        for a in r
            .authors
            .iter()
            .map(String::as_str)
            .chain(r.authors.is_empty().then_some(""))
        {
            let field = self.author_field(a, window, cx);
            self.authors.push(field);
        }
        cx.notify();
    }

    /// A field of the authors list: ↩ adds one after it, ↑↓ move between them.
    fn author_field(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextField> {
        let field = cx.new(|cx| {
            let mut f = TextField::new("Smith, Jane", cx);
            f.set_text(text, cx);
            f
        });
        self.subs.push(cx.subscribe_in(
            &field,
            window,
            |this, f, e: &TextFieldEvent, window, cx| {
                let Some(i) = this.authors.iter().position(|a| a == f) else {
                    return;
                };
                let to = match e {
                    TextFieldEvent::Submit { .. } => {
                        let new = this.author_field("", window, cx);
                        this.authors.insert(i + 1, new);
                        i + 1
                    }
                    TextFieldEvent::Up => i.saturating_sub(1),
                    TextFieldEvent::Down => (i + 1).min(this.authors.len() - 1),
                    TextFieldEvent::Cancel => return cx.emit(ReferenceFormEvent::Close),
                    TextFieldEvent::Changed => return,
                };
                this.authors[to].focus_handle(cx).focus(window, cx);
                cx.notify();
            },
        ));
        field
    }

    fn text(&self, f: F, cx: &App) -> String {
        self.fields
            .iter()
            .find(|(g, _)| *g == f)
            .map(|(_, field)| field.read(cx).text().to_string())
            .unwrap_or_default()
    }

    /// The reference as the form has it.
    fn reference(&self, cx: &App) -> Reference {
        let mut r = Reference {
            ty: self.ty.clone(),
            authors: self
                .authors
                .iter()
                .map(|a| a.read(cx).text().to_string())
                .collect(),
            zotero: self.reference.zotero.clone(),
            file: self.reference.file.clone(),
            ..Default::default()
        };
        for f in FIELDS {
            *slot(&mut r, f) = self.text(f, cx);
        }
        r
    }

    fn lookup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.lookup_id.read(cx).text().trim().to_string();
        if id.is_empty() || self.looking {
            return;
        }
        self.looking = true;
        self.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { lookup::lookup(&id) })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.looking = false;
                match found {
                    Ok(mut r) => {
                        // The key typed stays; an empty one is made on saving.
                        r.key = this.text(F::Key, cx);
                        this.fill(&r, window, cx);
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let r = self.reference(cx);
        let result = read(&self.bib)
            .and_then(|b| refs::save(&b, &self.old, r))
            .and_then(|(b, saved)| write(&self.bib, &b).map(|_| saved));
        match result {
            Ok(saved) => cx.emit(ReferenceFormEvent::Saved(Box::new(saved))),
            Err(e) => {
                self.error = Some(e);
                cx.notify();
            }
        }
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        if !self.sure {
            self.sure = true;
            return cx.notify();
        }
        match read(&self.bib).and_then(|b| write(&self.bib, &refs::delete(&b, &[&self.old]))) {
            Ok(()) => cx.emit(ReferenceFormEvent::Deleted(self.old.clone())),
            Err(e) => {
                self.error = Some(e);
                cx.notify();
            }
        }
    }
}

impl Render for ReferenceForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let editing = !self.old.is_empty();
        let ty = self.ty.clone();
        let mut types: Vec<(String, String)> = TYPES
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        if !TYPES.iter().any(|(k, _)| *k == ty) {
            types.push((ty.clone(), ty.clone()));
        }
        let type_chips = div()
            .flex()
            .flex_wrap()
            .gap(px(4.))
            .children(types.into_iter().map(|(k, label)| {
                let on = k == ty;
                div()
                    .id(SharedString::from(format!("ref-type-{k}")))
                    .px(px(9.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if on { t.accent } else { t.border })
                    .when(on, |d| d.bg(t.active).text_color(t.roast))
                    .cursor_pointer()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.ty = k.clone();
                        cx.notify();
                    }))
            }));
        let field = |f: F| {
            self.fields
                .iter()
                .find(|(g, _)| *g == f)
                .map(|(_, e)| e.clone())
                .unwrap()
        };
        let label = |f: F| -> String {
            match f {
                F::Container => match ty.as_str() {
                    "article" => "Journal",
                    "incollection" => "Book title",
                    "inproceedings" => "Proceedings",
                    _ => "In",
                },
                F::Publisher if ty == "report" || ty == "thesis" => "Institution",
                F::Publisher => "Publisher",
                F::Volume => "Volume",
                F::Issue if ty == "report" => "Number",
                F::Issue => "Issue",
                F::Pages => "Pages",
                F::Year => "Year",
                F::Doi => "DOI",
                F::Url => "URL",
                F::Title => "Title",
                F::Key => "Key",
            }
            .into()
        };
        let has = |f: F| shows(f).contains(&ty.as_str()) || !self.text(f, cx).is_empty();
        let half = |f: F| {
            div()
                .w(px(262.))
                .child(labelled(label(f), input(&field(f))))
        };
        let key_box = if editing {
            div()
                .id("ref-key")
                .w(px(262.))
                .child(labelled(
                    "Key",
                    div()
                        .h(px(28.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(t.border)
                        .text_color(t.muted)
                        .child(self.old.clone()),
                ))
                .tooltip(tooltip("Citations use the key, so it stays as it is"))
                .into_any_element()
        } else {
            half(F::Key).into_any_element()
        };
        let lookup_box = (!editing).then(|| {
            let can = !self.lookup_id.read(cx).text().trim().is_empty() && !self.looking;
            div()
                .flex()
                .items_end()
                .gap(px(10.))
                .pb(px(12.))
                .border_b_1()
                .border_color(t.border)
                .child(div().flex_1().child(labelled(
                    "Fill in from a DOI or ISBN",
                    input(&self.lookup_id),
                )))
                .child(
                    text_button(
                        "ref-lookup",
                        Some("search"),
                        if self.looking {
                            "Looking up…"
                        } else {
                            "Look up"
                        },
                        false,
                        can,
                    )
                    .tooltip(tooltip("Look up: fill in the details from the DOI or ISBN"))
                    .on_click(cx.listener(|this, _, window, cx| this.lookup(window, cx))),
                )
        });
        let authors = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Authors"),
                    )
                    .child(
                        div()
                            .text_color(t.muted)
                            .child("one per line, “Last, First” (↩ adds one)"),
                    ),
            )
            .children(self.authors.iter().map(input));
        let grid = div()
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .child(half(F::Year))
            .children(
                [F::Container, F::Publisher, F::Volume, F::Issue, F::Pages]
                    .into_iter()
                    .filter(|f| has(*f))
                    .map(half),
            )
            .child(half(F::Doi))
            .child(half(F::Url));
        let title = if editing {
            "Edit reference"
        } else {
            "New reference"
        };
        let sure = self.sure;
        modal(
            "reference-form",
            title,
            cx.listener(|_, _: &(), _, cx| cx.emit(ReferenceFormEvent::Close)),
            div()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| match e.keystroke.key.as_str() {
                    "escape" => cx.emit(ReferenceFormEvent::Close),
                    "enter" if e.keystroke.modifiers.platform => this.save(cx),
                    _ => {}
                }))
                .w(px(560.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .font_family(UI_FONT)
                .children(lookup_box)
                .child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .child(div().flex_1().child(labelled("Type", type_chips)))
                        .child(key_box),
                )
                .child(authors)
                .child(labelled("Title", input(&field(F::Title))))
                .child(grid)
                .when_some(self.error.clone(), |d, e| d.child(div().text_color(t.danger).child(e)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().flex_1().child(hint(
                            "Kept in the document's references file (Name.bib), with any other fields it has.",
                        )))
                        .when(editing, |d| {
                            d.child(
                                text_button(
                                    "ref-delete",
                                    Some("trash-2"),
                                    if sure { "Delete it: citations of it go missing" } else { "Delete reference" },
                                    false,
                                    true,
                                )
                                .text_color(t.danger)
                                .tooltip(tooltip(if sure { "Click again to delete" } else { "Delete reference" }))
                                .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                            )
                        })
                        .child(
                            text_button("ref-back", None, if self.back { "Back" } else { "Cancel" }, false, true)
                                .tooltip(tooltip(if self.back { "Back to the list" } else { "Cancel (Esc)" }))
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(ReferenceFormEvent::Close))),
                        )
                        .child(
                            text_button("ref-save", None, "Save", true, true)
                                .tooltip(tooltip("Save the reference (⌘↩)"))
                                .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                        ),
                ),
        )
    }
}
