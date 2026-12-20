//! The References pane: the document's references by author, with how often each is cited; a
//! click goes to the next citation of it.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{
    Context, Entity, EventEmitter, SharedString, Subscription, Window, div, prelude::*, px,
};
use theme::{MONO_FONT, UI_FONT, theme};

use super::{input, read, refs, refs::Reference};
use crate::{
    text_field::{TextField, TextFieldEvent},
    ui::{icon, tooltip},
};

pub enum ReferencesPaneEvent {
    /// Go to the next citation of this key after the cursor (round to the first from the last):
    /// see `citations::next_citation`.
    JumpToNextCitation(String),
    /// Open the reference form for a new reference.
    New,
    /// Open the import dialog.
    Import,
    /// Open the citation dialog's BibTeX view.
    BibTeX,
    /// Open the reference form for the reference of this key.
    Edit(String),
    /// Hide the pane.
    Close,
}

pub struct ReferencesPane {
    bib: PathBuf,
    /// By author and year, with the label they're sorted by.
    list: Vec<(Reference, String)>,
    counts: HashMap<String, usize>,
    error: Option<String>,
    filter: Entity<TextField>,
    /// The document syncs with Zotero: sources come from there, not New or Import.
    zotero: bool,
    _sub: Subscription,
}

impl EventEmitter<ReferencesPaneEvent> for ReferencesPane {}

impl ReferencesPane {
    /// The pane of the document whose BibLaTeX file is `bib` and whose text is `text`.
    pub fn new(bib: PathBuf, text: &str, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| TextField::new("Filter", cx));
        let sub = cx.subscribe(&filter, |_, f, e: &TextFieldEvent, cx| {
            if let TextFieldEvent::Cancel = e {
                f.update(cx, |f, cx| f.set_text("", cx));
            }
            cx.notify();
        });
        let mut this = Self {
            bib,
            list: Vec::new(),
            counts: refs::cite_counts(text),
            error: None,
            filter,
            zotero: false,
            _sub: sub,
        };
        this.reload(cx);
        this
    }

    /// Reads `Name.bib` again (after it changed).
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        match read(&self.bib) {
            Ok(b) => {
                self.error = None;
                self.list = refs::list(&b)
                    .into_iter()
                    .map(|r| {
                        let label = refs::who_when(&r);
                        (r, label)
                    })
                    .collect();
                self.list.sort_by_cached_key(|(_, l)| l.to_lowercase());
            }
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }

    /// Whether the document syncs with Zotero.
    pub fn set_zotero(&mut self, zotero: bool, cx: &mut Context<Self>) {
        if zotero != self.zotero {
            self.zotero = zotero;
            cx.notify();
        }
    }

    /// Counts the citations in the document's text again (after it changed).
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let counts = refs::cite_counts(text);
        if counts != self.counts {
            self.counts = counts;
            cx.notify();
        }
    }
}

impl Render for ReferencesPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let query = self.filter.read(cx).text().to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let shown: Vec<&(Reference, String)> = self
            .list
            .iter()
            .filter(|(r, _)| {
                let text = format!(
                    "{} {} {} {}",
                    r.key,
                    r.authors.join(" "),
                    refs::plain(&r.title),
                    r.year
                )
                .to_lowercase();
                words.iter().all(|w| text.contains(w))
            })
            .collect();
        let tool = |id: &'static str, name: &str, label: &'static str, tip: &'static str| {
            div()
                .id(id)
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(5.))
                .h(px(28.))
                .rounded(px(7.))
                .border_1()
                .border_color(t.border_strong)
                .bg(t.surface)
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .tooltip(tooltip(tip))
                .child(icon(name).size(px(14.)))
                .child(label)
        };
        let empty = |s: &'static str| {
            div()
                .p(px(12.))
                .text_size(px(12.))
                .text_color(t.muted)
                .child(s)
        };
        let list = if let Some(e) = &self.error {
            div()
                .p(px(12.))
                .text_size(px(12.))
                .text_color(t.danger)
                .child(e.clone())
        } else if self.list.is_empty() {
            empty("No references yet. New and Import add them, to cite with [@key].")
        } else if shown.is_empty() {
            empty("No references match.")
        } else {
            div()
                .flex()
                .flex_col()
                .children(shown.into_iter().map(|(r, label)| {
                    let n = self.counts.get(&r.key).copied().unwrap_or(0);
                    let cited = match n {
                        0 => "Not cited".to_string(),
                        1 => "Cited once".to_string(),
                        n => format!("Cited {n} times"),
                    };
                    let title = refs::plain(&r.title);
                    let (k1, k2) = (r.key.clone(), r.key.clone());
                    div()
                        .flex()
                        .items_start()
                        .gap(px(2.))
                        .px(px(6.))
                        .child(
                            div()
                                .id(SharedString::from(format!("ref-row-{}", r.key)))
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .px(px(6.))
                                .py(px(5.))
                                .rounded(px(5.))
                                .when(n == 0, |d| d.opacity(0.6))
                                .when(n > 0, |d| {
                                    d.cursor_pointer()
                                        .hover(|s| s.bg(t.hover))
                                        .tooltip(tooltip("Go to its next citation"))
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.emit(ReferencesPaneEvent::JumpToNextCitation(
                                                k1.clone(),
                                            ))
                                        }))
                                })
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.roast)
                                        .child(label.clone()),
                                )
                                .child(div().truncate().child(if title.is_empty() {
                                    "Untitled".into()
                                } else {
                                    title
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(8.))
                                        .text_size(px(11.))
                                        .text_color(t.muted)
                                        .child(
                                            div()
                                                .truncate()
                                                .font_family(MONO_FONT)
                                                .child(format!("@{}", r.key)),
                                        )
                                        .child(div().flex_none().child(cited)),
                                ),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("ref-edit-{}", r.key)))
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .mt(px(5.))
                                .size(px(22.))
                                .rounded(px(5.))
                                .cursor_pointer()
                                .hover(|s| s.bg(t.hover))
                                .tooltip(tooltip("Edit reference"))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(ReferencesPaneEvent::Edit(k2.clone()))
                                }))
                                .child(icon("pencil").size(px(13.))),
                        )
                }))
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .bg(t.panel)
            .border_r_1()
            .border_color(t.border)
            .font_family(UI_FONT)
            .text_size(px(13.))
            .text_color(t.ink)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .h(px(30.))
                    .pl(px(12.))
                    .pr(px(6.))
                    .border_b_1()
                    .border_color(t.border)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(t.roast)
                    .child("References")
                    .child(
                        div()
                            .id("refs-hide")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(22.))
                            .rounded(px(5.))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.hover))
                            .tooltip(tooltip("Hide references"))
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(ReferencesPaneEvent::Close)),
                            )
                            .child(icon("panel-left-close").size(px(14.))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .flex_col()
                    .gap(px(6.))
                    .p(px(10.))
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .when(!self.zotero, |d| {
                                d.child(
                                    tool("refs-new", "plus", "New", "Add a reference").on_click(
                                        cx.listener(|_, _, _, cx| {
                                            cx.emit(ReferencesPaneEvent::New)
                                        }),
                                    ),
                                )
                                .child(
                                    tool("refs-import", "import", "Import", "Import references")
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.emit(ReferencesPaneEvent::Import)
                                        })),
                                )
                            })
                            .child(
                                tool(
                                    "refs-bibtex",
                                    "braces",
                                    "BibTeX",
                                    "See the references as BibTeX",
                                )
                                .on_click(
                                    cx.listener(|_, _, _, cx| cx.emit(ReferencesPaneEvent::BibTeX)),
                                ),
                            ),
                    )
                    .when(!self.list.is_empty(), |d| d.child(input(&self.filter))),
            )
            .child(
                div()
                    .id("refs-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py(px(4.))
                    .child(list),
            )
    }
}
