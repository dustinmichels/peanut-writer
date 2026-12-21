//! Manage Templates: the user's own templates (imported, saved, or folders added by hand): use,
//! rename and describe, show their files, share as a .zip, delete; import one, open the folder.

use std::path::PathBuf;

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, PathPromptOptions, PromptLevel,
    SharedString, Subscription, Window, div, prelude::*, px,
};
use render::templates::{self, Template};
use theme::{UI_FONT, theme};

use super::widgets::btn;
use crate::text_field::{TextField, TextFieldEvent};
use crate::ui::{button, modal, tooltip};

pub enum ManageEvent {
    /// Use this template for the document.
    Use(String),
    /// The user's templates changed (renamed, imported, deleted): list them again.
    Changed,
    /// This template was deleted: a document using it goes back to Classic.
    Deleted(String),
    Close,
}

pub struct ManageTemplates {
    focus: FocusHandle,
    current: String,
    mine: Vec<Template>,
    /// The template being renamed, with its new name and description.
    editing: Option<(String, Entity<TextField>, Entity<TextField>)>,
    /// What last happened (a share's file, an import), or what went wrong.
    note: Option<(String, bool)>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<ManageEvent> for ManageTemplates {}

impl Focusable for ManageTemplates {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn user_templates() -> Vec<Template> {
    templates::list()
        .into_iter()
        .filter(|t| !t.builtin)
        .collect()
}

impl ManageTemplates {
    /// `current` is the template the document uses.
    pub fn new(current: &str, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            current: current.into(),
            mine: user_templates(),
            editing: None,
            note: None,
            _subs: Vec::new(),
        }
    }

    /// The document now uses `id`.
    pub fn set_current(&mut self, id: &str, cx: &mut Context<Self>) {
        self.current = id.into();
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.mine = user_templates();
        cx.emit(ManageEvent::Changed);
        cx.notify();
    }

    fn report(&mut self, r: Result<String, String>, cx: &mut Context<Self>) {
        self.note = Some(match r {
            Ok(m) => (m, false),
            Err(e) => (e, true),
        });
        cx.notify();
    }

    fn edit(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.mine.iter().find(|t| t.id == id) else {
            return;
        };
        let name = cx.new(|cx| {
            let mut f = TextField::new("Name", cx);
            f.set_text(&t.name, cx);
            f
        });
        let description = cx.new(|cx| {
            let mut f = TextField::new("Description", cx).multiline(true);
            f.set_text(&t.description, cx);
            f
        });
        let on = |this: &mut Self,
                  _: Entity<TextField>,
                  e: &TextFieldEvent,
                  cx: &mut Context<Self>| match e {
            TextFieldEvent::Submit { .. } => this.save(cx),
            TextFieldEvent::Cancel => {
                this.editing = None;
                cx.notify();
            }
            _ => cx.notify(),
        };
        self._subs = vec![cx.subscribe(&name, on), cx.subscribe(&description, on)];
        name.focus_handle(cx).focus(window, cx);
        self.editing = Some((t.id.clone(), name, description));
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some((id, name, description)) = &self.editing else {
            return;
        };
        let (name, description) = (
            name.read(cx).text().to_string(),
            description.read(cx).text().to_string(),
        );
        if name.trim().is_empty() {
            return;
        }
        match templates::rename(id, &name, &description) {
            Ok(()) => {
                self.editing = None;
                self.refresh(cx);
            }
            Err(e) => self.report(Err(format!("Couldn't rename the template: {e}")), cx),
        }
    }

    fn delete(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.mine.iter().find(|t| t.id == id) else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Delete the template “{}”?", t.name),
            Some("Its folder is deleted from your templates folder; this can't be undone. Documents that use it look Classic."),
            &["Delete", "Cancel"],
            cx,
        );
        let id = t.id.clone();
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            this.update(cx, |this, cx| match templates::delete(&id) {
                Ok(()) => {
                    if this.editing.as_ref().is_some_and(|e| e.0 == id) {
                        this.editing = None;
                    }
                    if this.current == id {
                        this.current = templates::DEFAULT.into();
                    }
                    this.refresh(cx);
                    cx.emit(ManageEvent::Deleted(id));
                }
                Err(e) => this.report(Err(format!("Couldn't delete the template: {e}")), cx),
            })
            .ok();
        })
        .detach();
    }

    fn share(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(t) = self.mine.iter().find(|t| t.id == id) else {
            return;
        };
        let dir = std::env::var_os("HOME")
            .map_or_else(std::env::temp_dir, |h| PathBuf::from(h).join("Desktop"));
        let name = format!("{}.zip", crate::document::safe_file_name(&t.name));
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        let id = t.id.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            // Written whole, so a failure doesn't cost the zip it was to replace.
            let r = templates::export(&id)
                .and_then(|zip| crate::atomicfile::write(&p, &zip).map_err(|e| e.to_string()));
            this.update(cx, |this, cx| {
                let r = r.map(|()| {
                    super::reveal(&p);
                    format!(
                        "Saved {}. Send it on; it's added with Design → Manage Templates → Import.",
                        p.file_name().unwrap_or_default().to_string_lossy()
                    )
                });
                this.report(
                    r.map_err(|e| format!("Couldn't share the template: {e}")),
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    pub fn import(&mut self, cx: &mut Context<Self>) {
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
            this.update(cx, |this, cx| {
                let r = templates::import(&p).map(|dir| {
                    let id = dir
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    format!("Added the template “{}”.", templates::get(&id).name)
                });
                this.refresh(cx);
                this.report(
                    r.map_err(|e| format!("Couldn't import the template: {e}")),
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    fn open_folder(&mut self, cx: &mut Context<Self>) {
        let r = templates::user_dir()
            .ok_or_else(|| "there's no templates folder".to_string())
            .and_then(|d| super::open_folder(&d));
        if let Err(e) = r {
            self.report(Err(format!("Couldn't open the templates folder: {e}")), cx);
        }
        // Folders added by hand show when it's listed again.
        self.refresh(cx);
    }
}

impl Render for ManageTemplates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let field = |f: Entity<TextField>| {
            div()
                .h(px(28.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .border_1()
                .border_color(t.border)
                .bg(t.field)
                .child(f)
        };
        let mut list = div().flex().flex_col().gap(px(6.));
        for tpl in &self.mine {
            let editing = self.editing.as_ref().filter(|e| e.0 == tpl.id).cloned();
            let item = div()
                .p(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(t.border);
            let id = tpl.id.clone();
            list = list.child(if let Some((_, name, description)) = editing {
                let typ = tpl.dir().map(|d| d.join("template.typ"));
                item.flex()
                    .flex_col()
                    .gap(px(6.))
                    .child("Name")
                    .child(field(name))
                    .child("Description")
                    .child(field(description).h_auto().py(px(5.)).items_start())
                    .child(div().text_size(px(12.)).text_color(t.muted).child("Shown when you point at the template in the Design tab."))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                btn(format!("files-{id}"), "Edit Files…", false)
                                    .tooltip(tooltip("Show template.typ (the PDF look) and template.json (the Word look) in Finder"))
                                    .on_click(move |_, _, _| {
                                        if let Some(p) = &typ {
                                            super::reveal(p);
                                        }
                                    }),
                            )
                            .child(div().flex_1())
                            .child(btn(format!("edit-cancel-{id}"), "Cancel", false).on_click(cx.listener(|this, _, _, cx| {
                                this.editing = None;
                                cx.notify();
                            })))
                            .child(btn(format!("edit-save-{id}"), "Save", true).tooltip(tooltip("Save (⌘↩)")).on_click(cx.listener(|this, _, _, cx| this.save(cx)))),
                    )
            } else {
                let in_use = tpl.id == self.current;
                let (e, s, d) = (id.clone(), id.clone(), id.clone());
                item.flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(tpl.name.clone())
                                    .when(in_use, |d| d.child(div().text_color(t.muted).child("In use"))),
                            )
                            .child(div().text_size(px(12.)).text_color(t.muted).child(if tpl.description.is_empty() { tpl.id.clone() } else { tpl.description.clone() })),
                    )
                    .when(!in_use, |d| {
                        d.child(
                            btn(format!("use-{id}"), "Use", false)
                                .tooltip(tooltip("Use this template for the document"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.current = id.clone();
                                    cx.emit(ManageEvent::Use(id.clone()));
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        button(SharedString::from(format!("rename-{}", tpl.id)), "pencil")
                            .tooltip(tooltip("Edit: rename or describe"))
                            .on_click(cx.listener(move |this, _, window, cx| this.edit(&e, window, cx))),
                    )
                    .child(
                        button(SharedString::from(format!("share-{}", tpl.id)), "share")
                            .tooltip(tooltip("Share: save it as a .zip to send"))
                            .on_click(cx.listener(move |this, _, _, cx| this.share(&s, cx))),
                    )
                    .child(
                        button(SharedString::from(format!("delete-{}", tpl.id)), "trash-2")
                            .tooltip(tooltip("Delete template"))
                            .on_click(cx.listener(move |this, _, window, cx| this.delete(&d, window, cx))),
                    )
            });
        }
        if self.mine.is_empty() {
            list = list.child(div().text_color(t.muted).child(
                "No templates of your own yet. Import one someone shared with you, or add a template folder to your templates folder. (Customize in the Design tab changes one document's fonts and colors.)",
            ));
        }
        modal(
            "manage-templates",
            "Manage Templates",
            cx.listener(|_, _: &(), _, cx| cx.emit(ManageEvent::Close)),
            div()
                .w(px(620.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .font_family(UI_FONT)
                .child(
                    div()
                        .id("manage-list")
                        .max_h(px(440.))
                        .overflow_y_scroll()
                        .child(list),
                )
                .when_some(self.note.clone(), |d, (m, bad)| {
                    d.child(
                        div()
                            .text_color(if bad { t.danger } else { t.muted })
                            .child(m),
                    )
                })
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            btn("manage-folder", "Open Folder", false)
                                .tooltip(tooltip("Show your templates folder"))
                                .on_click(cx.listener(|this, _, _, cx| this.open_folder(cx))),
                        )
                        .child(
                            btn("manage-import", "Import…", false)
                                .tooltip(tooltip("Add a template someone shared with you (.zip)"))
                                .on_click(cx.listener(|this, _, _, cx| this.import(cx))),
                        )
                        .child(div().flex_1())
                        .child(
                            btn("manage-done", "Done", true)
                                .tooltip(tooltip("Done (Esc)"))
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(ManageEvent::Close))),
                        ),
                ),
        )
        // ⌘↩ saves the template being edited, else is Done.
        .on_submit(cx.listener(|this, _: &(), _, cx| {
            if this.editing.is_some() {
                this.save(cx)
            } else {
                cx.emit(ManageEvent::Close)
            }
        }))
    }
}
