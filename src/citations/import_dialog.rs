//! Adds references in bulk: BibTeX or RIS pasted (⌘V) or read from a file (another document's
//! `Name.bib`, a reference manager's export). It lists what it found first, with those the
//! document has already unticked.

use std::path::PathBuf;

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, PathPromptOptions,
    SharedString, Window, div, prelude::*, px,
};
use theme::{MONO_FONT, UI_FONT, theme};

use super::{checkbox, hint, read, refs, text_button, write};
use crate::ui::{modal, peanut, tooltip};

pub enum ImportEvent {
    /// This many references were added to `Name.bib`.
    Imported(usize),
    Close,
}

pub struct ImportDialog {
    focus: FocusHandle,
    bib: PathBuf,
    text: String,
    found: Vec<refs::Candidate>,
    pick: Vec<bool>,
    error: Option<String>,
    /// Opened from the citation dialog: Back returns to it.
    back: bool,
}

impl EventEmitter<ImportEvent> for ImportDialog {}

impl Focusable for ImportDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ImportDialog {
    pub fn new(bib: PathBuf, back: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            focus,
            bib,
            text: String::new(),
            found: Vec::new(),
            pick: Vec::new(),
            error: None,
            back,
        }
    }

    /// Reads `text` for references to list.
    fn set_text(&mut self, text: String, cx: &mut Context<Self>) {
        self.text = text;
        self.found.clear();
        self.pick.clear();
        self.error = None;
        match read(&self.bib).and_then(|b| refs::preview(&b, &self.text)) {
            Ok(cs) => {
                self.pick = cs.iter().map(|c| c.duplicate.is_empty()).collect();
                self.found = cs;
            }
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
            self.set_text(t, cx);
        }
    }

    fn choose(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(p) = paths.into_iter().next() else {
                return;
            };
            let text = std::fs::read(&p).map(|b| String::from_utf8_lossy(&b).into_owned());
            this.update(cx, |this, cx| match text {
                Ok(t) => this.set_text(t, cx),
                Err(e) => {
                    this.error = Some(format!("Couldn't read {}: {e}", p.display()));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let at: Vec<usize> = (0..self.pick.len()).filter(|&i| self.pick[i]).collect();
        if at.is_empty() {
            return;
        }
        match read(&self.bib)
            .and_then(|b| refs::import(&b, &self.text, &at))
            .and_then(|b| write(&self.bib, &b))
        {
            Ok(()) => cx.emit(ImportEvent::Imported(at.len())),
            Err(e) => {
                self.error = Some(e);
                cx.notify();
            }
        }
    }
}

impl Render for ImportDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let count = self.pick.iter().filter(|p| **p).count();
        let sample: String = self.text.lines().take(6).collect::<Vec<_>>().join("\n");
        let pasted = div()
            .id("import-text")
            .flex_1()
            .min_w_0()
            .h(px(110.))
            .p(px(8.))
            .rounded(px(6.))
            .border_1()
            .border_color(t.border_strong)
            .bg(t.field)
            .overflow_y_scroll()
            .font_family(MONO_FONT)
            .text_size(px(12.))
            .when(self.text.is_empty(), |d| {
                d.text_color(t.muted)
                    .child("Paste (⌘V) BibTeX or RIS:  @article{smith2020, …}   or   TY  - JOUR …")
            })
            .when(!self.text.is_empty(), |d| d.child(sample));
        let list = div()
            .id("import-list")
            .flex()
            .flex_col()
            .max_h(px(260.))
            .overflow_y_scroll()
            .p(px(4.))
            .rounded(px(12.))
            .border_1()
            .border_color(t.border)
            .children(self.found.iter().enumerate().map(|(i, c)| {
                let r = &c.reference;
                let title = refs::plain(&r.title);
                div()
                    .id(("import-row", i))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.cream))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pick[i] = !this.pick[i];
                        cx.notify();
                    }))
                    .child(checkbox(self.pick[i]))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_color(t.roast)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(refs::who_when(r)),
                            )
                            .child(div().truncate().child(if title.is_empty() {
                                "Untitled".into()
                            } else {
                                title
                            }))
                            .when(!c.duplicate.is_empty(), |d| {
                                d.child(
                                    div().text_size(px(12.)).italic().text_color(t.muted).child(
                                        format!("Already in the references as @{}", c.duplicate),
                                    ),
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
            }));
        let back = self.back;
        modal(
            "import-dialog",
            "Import references",
            cx.listener(|_, _: &(), _, cx| cx.emit(ImportEvent::Close)),
            div()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                    let cmd = e.keystroke.modifiers.platform;
                    match e.keystroke.key.as_str() {
                        "escape" => cx.emit(ImportEvent::Close),
                        "enter" if cmd => this.submit(cx),
                        "v" if cmd => this.paste(cx),
                        _ => {}
                    }
                }))
                .w(px(600.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .font_family(UI_FONT)
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(10.))
                        .child(pasted)
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .flex_col()
                                .gap(px(6.))
                                .child(
                                    text_button("import-paste", None, "Paste", false, true)
                                        .tooltip(tooltip("Paste BibTeX or RIS (⌘V)"))
                                        .on_click(cx.listener(|this, _, _, cx| this.paste(cx))),
                                )
                                .child(
                                    text_button("import-file", Some("file-up"), "Choose file…", false, true)
                                        .tooltip(tooltip("Choose a .bib or .ris file"))
                                        .on_click(cx.listener(|this, _, _, cx| this.choose(cx))),
                                ),
                        ),
                )
                .when_some(self.error.clone(), |d, e| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .p(px(18.))
                            .rounded(px(12.))
                            .bg(t.panel)
                            .text_color(t.danger)
                            .child(peanut().size(px(22.)))
                            .child(e),
                    )
                })
                .when(!self.found.is_empty(), |d| d.child(list))
                .child(hint(
                    "Export from Zotero, Mendeley, EndNote or Google Scholar as BibTeX or RIS, or pick another document's .bib. A key already taken gets a new one.",
                ))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            text_button("import-back", None, if back { "Back" } else { "Cancel" }, false, true)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(ImportEvent::Close))),
                        )
                        .child(
                            text_button(
                                "import-go",
                                Some("import"),
                                SharedString::from(if count == 0 {
                                    "Import".to_string()
                                } else {
                                    format!("Import {count}")
                                }),
                                true,
                                count > 0,
                            )
                            .tooltip(tooltip("Add the ticked references (⌘↩)"))
                            .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                        ),
                ),
        )
    }
}
