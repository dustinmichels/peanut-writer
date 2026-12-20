//! Templates and design: the Design tab's gallery, the Templates dialog, Customize and Template
//! Studio in place of the editor, Save as Template, Manage Templates, Properties, the Indent
//! toggle, and live reload of the user's templates and the document's own one.

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, Context, Entity, Focusable, ObjectFit, PromptLevel, SharedString, Subscription,
    Window, div, img, prelude::*, px,
};
use render::templates::{self, CUSTOM_ID, Custom, DEFAULT, Template};
use theme::theme;

use super::{Workspace, replace_changed};
use crate::templates::{
    CustomizeEvent, CustomizePane, ManageEvent, ManageTemplates, PropertiesDialog, PropertiesEvent,
    SaveTemplateDialog, SaveTemplateEvent, StudioEvent, TemplateStudio, TemplatesDialog,
    TemplatesEvent, read_properties, set_properties,
};
use crate::ui::{group, icon, row, tooltip};

/// The Design tab has room for a few templates; the rest are under See More.
const ROOM: usize = 6;

enum Pane {
    Customize(Entity<CustomizePane>),
    Studio(Entity<TemplateStudio>),
}

enum DesignAction {
    Restore(Box<Custom>),
    Use(String),
}

fn studio_customization(base: &str, custom: Option<&Custom>, templates: &[Template]) -> bool {
    custom.is_some_and(|c| (base == CUSTOM_ID || base == c.base) && c.theme.is_some())
        || templates.iter().any(|t| t.id == base && t.theme.is_some())
}

pub(super) struct DesignState {
    /// Customize or Template Studio, shown in place of the editor.
    pane: Option<(Pane, Subscription)>,
    /// The template the Templates dialog shows the document in until Done (no edit of its own).
    trying: Option<String>,
    /// The document's own template (`Name.template.json`; an untitled one's only here).
    custom: Option<Custom>,
    /// The file `custom` belongs to: Save As of an untitled document writes it beside the new one.
    custom_for: Option<PathBuf>,
    /// [`templates::stamp`] when the user's templates were last listed.
    stamp: u64,
    action: Option<(SharedString, DesignAction)>,
    _thumbs: Subscription,
}

impl DesignState {
    pub(super) fn new(md: Option<&Path>, cx: &mut Context<Workspace>) -> Self {
        Self {
            pane: None,
            trying: None,
            custom: crate::templates::read_custom(md).ok().flatten(),
            custom_for: md.map(Path::to_path_buf),
            stamp: templates::stamp(),
            action: None,
            // The gallery's page previews are drawn in the background.
            _thumbs: cx.observe_global::<crate::templates::Thumbnails>(|_, cx| cx.notify()),
        }
    }

    pub(super) fn custom(&self) -> Option<&Custom> {
        self.custom.as_ref()
    }

    pub(super) fn trying(&self) -> Option<String> {
        self.trying.clone()
    }

    fn customizing(&self) -> bool {
        matches!(self.pane, Some((Pane::Customize(_), _)))
    }

    fn studio(&self) -> bool {
        matches!(self.pane, Some((Pane::Studio(_), _)))
    }

    /// Customize shows the preview beside it, whether or not the preview was shown.
    pub(super) fn wants_preview(&self) -> bool {
        self.customizing()
    }
}

impl Workspace {
    /// The template the document is drawn in, as the preview last used it.
    fn template_id(&self, cx: &gpui::App) -> String {
        self.preview.read(cx).template.clone()
    }

    fn template_info(&self, id: &str) -> Template {
        templates::resolve(id, self.design.custom.as_ref())
    }

    /// The figure borders the document's template adds (its own template's base's too): (id, name).
    pub(super) fn template_borders(&self, cx: &gpui::App) -> Vec<(String, String)> {
        let t = self.template_info(&self.template_id(cx));
        t.borders.into_iter().map(|b| (b.id, b.name)).collect()
    }

    /// The template's name for the status bar.
    pub(super) fn template_name(&self, cx: &gpui::App) -> String {
        let id = self.template_id(cx);
        self.templates
            .iter()
            .find(|t| t.id == id)
            .map_or_else(|| self.template_info(&id).name, |t| t.name.clone())
    }

    fn refresh_templates(&mut self, cx: &mut Context<Self>) {
        self.templates = render::templates();
        self.design.stamp = templates::stamp();
        cx.notify();
    }

    /// Redirect open panes immediately: their next edit must never write to the old document.
    pub(super) fn design_saved_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone() else {
            return;
        };
        self.design.action = None;
        match &self.design.pane {
            Some((Pane::Customize(p), _)) => p.update(cx, |p, cx| p.saved_as(path, cx)),
            Some((Pane::Studio(p), _)) => {
                let text = self.editor.read(cx).text().to_string();
                p.update(cx, |p, cx| p.saved_as(path, text, window, cx));
            }
            None => {}
        }
        if self.design.custom_for.is_none()
            && let Some(c) = &mut self.design.custom
            && let Err(e) = crate::templates::write_custom(self.path.as_deref(), c)
        {
            self.flash(format!("Couldn't save this document's template: {e}"), cx);
            return;
        }
        self.design.custom_for = self.path.clone();
    }

    /// Once a second: a user template edited on disk, or the document's own template changed
    /// (a version opened, another app), redraws the document.
    pub(super) fn check_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut changed = false;
        let stamp = templates::stamp();
        if stamp != self.design.stamp {
            self.refresh_templates(cx);
            changed = true;
        }
        if self.path.is_some()
            && self.path == self.design.custom_for
            && let Ok(disk) = crate::templates::read_custom(self.path.as_deref())
            && disk != self.design.custom
        {
            self.design.custom = disk;
            self.design.pane = None;
            self.design.action = None;
            changed = true;
        }
        if changed {
            self.typeset(window, cx);
        }
    }

    /// Shows a design dialog over the window, keys going to it rather than the editor.
    fn design_modal(
        &mut self,
        view: impl Into<gpui::AnyView>,
        sub: Subscription,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.focus_handle(cx).is_focused(window) {
            self.focus.focus(window, cx);
        }
        self.set_modal(view, sub, cx);
    }

    /// A template was deleted: a document using it goes back to Classic.
    fn template_deleted(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_templates(cx);
        if self.design.trying.as_deref() == Some(id) {
            self.design.trying = Some(DEFAULT.into());
        }
        if read_properties(self.editor.read(cx).text())
            .into_iter()
            .any(|(k, v)| k == "template" && v == id)
        {
            self.set_template(DEFAULT, cx);
        }
        self.typeset(window, cx);
    }

    // --- Templates dialog (See More, Change Template, the status bar) ----------------------

    pub(super) fn open_templates_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.template_id(cx);
        let (custom, pages) = (
            self.design.custom.clone(),
            Some(self.preview.clone().into()),
        );
        let view = cx.new(|cx| TemplatesDialog::new(&current, custom, pages, window, cx));
        let sub = cx.subscribe_in(&view, window, Self::on_templates_event);
        self.design_modal(view, sub, window, cx);
    }

    fn on_templates_event(
        &mut self,
        _: &Entity<TemplatesDialog>,
        e: &TemplatesEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match e {
            TemplatesEvent::Pick(id) => {
                self.design.trying = Some(id.clone());
                self.typeset(window, cx);
            }
            TemplatesEvent::Choose(_) | TemplatesEvent::Cancel => {
                self.design.trying = None;
                self.close_modal(window, cx);
                if let TemplatesEvent::Choose(id) = e {
                    self.set_template(id, cx);
                }
                self.typeset(window, cx);
            }
            TemplatesEvent::Customize(id) | TemplatesEvent::CreateNew(id) => {
                let (id, studio) = (id.clone(), matches!(e, TemplatesEvent::CreateNew(_)));
                self.design.trying = None;
                self.close_modal(window, cx);
                self.set_template(&id, cx);
                if studio {
                    self.open_studio(&id, window, cx);
                } else {
                    self.open_customize(&id, window, cx);
                }
            }
            TemplatesEvent::Deleted(id) => self.template_deleted(&id.clone(), window, cx),
        }
    }

    // --- Customize and Template Studio --------------------------------------------------------

    pub(super) fn toggle_customize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let base = self.template_id(cx);
        if self.design.customizing()
            || (self.design.studio()
                && studio_customization(&base, self.design.custom.as_ref(), &self.templates))
        {
            self.close_design_pane(window, cx);
        } else {
            self.open_customize(&base, window, cx);
        }
    }

    pub(super) fn toggle_studio(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.design.studio() {
            self.close_design_pane(window, cx);
        } else {
            let base = self.template_id(cx);
            self.open_studio(&base, window, cx);
        }
    }

    fn open_customize(&mut self, base: &str, window: &mut Window, cx: &mut Context<Self>) {
        if studio_customization(base, self.design.custom.as_ref(), &self.templates) {
            return self.open_studio(base, window, cx);
        }
        let (md, existing) = (self.path.clone(), self.design.custom.clone());
        let pane = cx.new(|cx| CustomizePane::new(md, base, existing, cx));
        let sub = cx.subscribe_in(&pane, window, Self::on_customize_event);
        self.design.custom = Some(pane.read(cx).custom().clone());
        self.design.pane = Some((Pane::Customize(pane), sub));
        self.use_custom(window, cx);
    }

    fn open_studio(&mut self, base: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (md, existing) = (self.path.clone(), self.design.custom.clone());
        let (text, dir) = (
            self.editor.read(cx).text().to_string(),
            self.base_dir.clone(),
        );
        let pane = cx.new(|cx| TemplateStudio::new(md, base, existing, text, dir, window, cx));
        let sub = cx.subscribe_in(&pane, window, Self::on_studio_event);
        self.design.custom = Some(pane.read(cx).custom().clone());
        self.design.pane = Some((Pane::Studio(pane), sub));
        self.use_custom(window, cx);
    }

    /// The document names its own template and is drawn in it.
    fn use_custom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let named = read_properties(self.editor.read(cx).text())
            .into_iter()
            .any(|(k, v)| k == "template" && v == CUSTOM_ID);
        if !named {
            self.set_template(CUSTOM_ID, cx);
        }
        self.typeset(window, cx);
        cx.notify();
    }

    fn close_design_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.design.pane = None;
        self.editor.focus_handle(cx).focus(window, cx);
        self.typeset(window, cx);
        cx.notify();
    }

    /// The document's own template went: it uses `base` again.
    fn custom_removed(&mut self, base: &str, window: &mut Window, cx: &mut Context<Self>) {
        let old = self.design.custom.take();
        self.set_template(base, cx);
        self.close_design_pane(window, cx);
        if let Some(custom) = old {
            let name = templates::get(base).name;
            self.design_message(
                format!("Removed this document's changes to {name}."),
                DesignAction::Restore(Box::new(custom)),
                cx,
            );
        }
    }

    fn design_message(&mut self, message: String, action: DesignAction, cx: &mut Context<Self>) {
        self.design.action = Some((message.clone().into(), action));
        self.toast(message, None, cx);
    }

    pub(super) fn design_toast_action(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (text, action) = self.design.action.as_ref()?;
        if self.message.as_ref()? != text {
            return None;
        }
        let label = match action {
            DesignAction::Restore(_) if self.design.custom.is_none() => "Undo",
            DesignAction::Restore(_) => return None,
            DesignAction::Use(_) => "Use It",
        };
        Some(
            div()
                .id("design-toast-action")
                .px(px(6.))
                .rounded(px(4.))
                .border_1()
                .border_color(theme().border_strong)
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(|this, _, window, cx| {
                    let Some((_, action)) = this.design.action.take() else {
                        return;
                    };
                    this.message = None;
                    match action {
                        DesignAction::Restore(mut c) => {
                            if this.design.custom.is_some() {
                                return;
                            }
                            if let Err(e) =
                                crate::templates::write_custom(this.path.as_deref(), &mut c)
                            {
                                this.flash(format!("Couldn't restore the customization: {e}"), cx);
                                return;
                            }
                            this.design.custom = Some(*c);
                            this.use_custom(window, cx);
                        }
                        DesignAction::Use(id) => {
                            this.set_template(&id, cx);
                            this.close_design_pane(window, cx);
                        }
                    }
                }))
                .into_any_element(),
        )
    }

    fn custom_changed(&mut self, c: &Custom, window: &mut Window, cx: &mut Context<Self>) {
        self.design.custom = Some(c.clone());
        self.design.custom_for = self.path.clone();
        self.typeset(window, cx);
        cx.notify();
    }

    fn on_customize_event(
        &mut self,
        _: &Entity<CustomizePane>,
        e: &CustomizeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match e {
            CustomizeEvent::Changed(c) => self.custom_changed(c, window, cx),
            CustomizeEvent::Done => self.close_design_pane(window, cx),
            CustomizeEvent::Removed(base) => self.custom_removed(&base.clone(), window, cx),
            CustomizeEvent::SaveAsTemplate(c) => self.open_save_template(c.clone(), window, cx),
            CustomizeEvent::OpenStudio => self.open_studio(CUSTOM_ID, window, cx),
        }
    }

    fn on_studio_event(
        &mut self,
        _: &Entity<TemplateStudio>,
        e: &StudioEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match e {
            StudioEvent::Changed(c) => self.custom_changed(c, window, cx),
            StudioEvent::Done => self.close_design_pane(window, cx),
            StudioEvent::Removed(base) => self.custom_removed(&base.clone(), window, cx),
            StudioEvent::SaveAsTemplate(c) => self.open_save_template(c.clone(), window, cx),
            StudioEvent::Updated(id) => {
                self.refresh_templates(cx);
                let name = templates::get(id).name;
                self.flash(format!("Updated the template “{name}”."), cx);
            }
        }
    }

    /// Customize in place of the editor (the preview beside it).
    pub(super) fn render_customize(&self) -> Option<AnyElement> {
        let Some((Pane::Customize(p), _)) = &self.design.pane else {
            return None;
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .bg(theme().surface)
                .child(p.clone())
                .into_any_element(),
        )
    }

    /// Template Studio in place of the editor and preview: it draws the pages itself.
    pub(super) fn render_studio(&self) -> Option<AnyElement> {
        let Some((Pane::Studio(p), _)) = &self.design.pane else {
            return None;
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .bg(theme().surface)
                .child(p.clone())
                .into_any_element(),
        )
    }

    /// Removes the document's own template (the gallery's × on it); it uses its base again.
    fn remove_customization(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let base = self
            .design
            .custom
            .as_ref()
            .map_or(DEFAULT.into(), |c| templates::get(&c.base).id);
        match crate::templates::remove_custom(self.path.as_deref()) {
            Ok(()) => self.custom_removed(&base, window, cx),
            Err(e) => self.flash(format!("Couldn't remove the customization: {e}"), cx),
        }
    }

    // --- Save as Template, Manage Templates ----------------------------------------------------

    pub(super) fn save_as_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.design.custom.clone() {
            Some(c) => self.open_save_template(c, window, cx),
            None => self.flash(
                "Customize the template first: Save as Template keeps this document's changes."
                    .into(),
                cx,
            ),
        }
    }

    fn open_save_template(&mut self, c: Custom, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| SaveTemplateDialog::new(c, window, cx));
        let sub = cx.subscribe_in(
            &view,
            window,
            |this, _, e: &SaveTemplateEvent, window, cx| {
                if let SaveTemplateEvent::Saved(id) = e {
                    this.refresh_templates(cx);
                    let name = templates::get(id).name;
                    this.design_message(
                        format!("Saved the template “{name}”."),
                        DesignAction::Use(id.clone()),
                        cx,
                    );
                }
                this.close_modal(window, cx);
            },
        );
        self.design_modal(view, sub, window, cx);
    }

    pub(super) fn open_manage_templates(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ManageTemplates> {
        let current = self.template_id(cx);
        let view = cx.new(|cx| ManageTemplates::new(&current, cx));
        let sub = cx.subscribe_in(
            &view,
            window,
            |this, view, e: &ManageEvent, window, cx| match e {
                ManageEvent::Use(id) => {
                    this.set_template(id, cx);
                    view.update(cx, |m, cx| m.set_current(id, cx));
                }
                ManageEvent::Changed => {
                    this.refresh_templates(cx);
                    this.typeset(window, cx);
                }
                ManageEvent::Deleted(id) => this.template_deleted(&id.clone(), window, cx),
                ManageEvent::Close => this.close_modal(window, cx),
            },
        );
        self.design_modal(view.clone(), sub, window, cx);
        view
    }

    pub(super) fn import_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.open_manage_templates(window, cx);
        view.update(cx, |m, cx| m.import(cx));
    }

    pub(super) fn open_templates_folder(&mut self, cx: &mut Context<Self>) {
        let r = templates::user_dir()
            .ok_or_else(|| "there's no templates folder".to_string())
            .and_then(|d| crate::templates::open_folder(&d));
        if let Err(e) = r {
            self.flash(format!("Couldn't open the templates folder: {e}"), cx);
        }
    }

    fn delete_template(&mut self, t: &Template, window: &mut Window, cx: &mut Context<Self>) {
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Delete the template “{}”?", t.name),
            Some("Its folder is deleted from your templates folder; this can't be undone. Documents that use it look Classic."),
            &["Delete", "Cancel"],
            cx,
        );
        let id = t.id.clone();
        cx.spawn_in(window, async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            this.update_in(cx, |this, window, cx| match templates::delete(&id) {
                Ok(()) => this.template_deleted(&id, window, cx),
                Err(e) => this.flash(format!("Couldn't delete the template: {e}"), cx),
            })
            .ok();
        })
        .detach();
    }

    // --- Properties, Indent ---------------------------------------------------------------------

    pub(super) fn open_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).text().to_string();
        let has_custom = self.design.custom.is_some();
        let view = cx.new(|cx| PropertiesDialog::new(&text, has_custom, window, cx));
        let sub = cx.subscribe_in(&view, window, |this, _, e: &PropertiesEvent, window, cx| {
            if let PropertiesEvent::Done(props) = e {
                this.set_properties(props, cx);
            }
            this.close_modal(window, cx);
        });
        self.design_modal(view, sub, window, cx);
    }

    /// Sets front matter properties ("" removes one) as one undoable edit.
    fn set_properties(&mut self, props: &[(String, String)], cx: &mut Context<Self>) {
        let old = self.editor.read(cx).text().to_string();
        let new = set_properties(&old, props);
        replace_changed(&self.editor, &old, &new, cx);
    }

    /// Uses template `id` (front matter `template:`; Classic is the default, left out).
    pub(super) fn set_template(&mut self, id: &str, cx: &mut Context<Self>) {
        if id != CUSTOM_ID {
            self.design.pane = None;
        }
        let value = if id == DEFAULT { "" } else { id };
        self.set_properties(&[("template".into(), value.into())], cx);
    }

    /// Paragraphs start with an indented first line (else a gap): as front matter's
    /// `paragraphs:` asks, else as the template does. Also whether the template indents.
    pub(super) fn paragraphs_indented(&self, cx: &gpui::App) -> (bool, bool) {
        let template = self
            .template_info(&self.template_id(cx))
            .docx
            .first_line_indent
            > 0.0;
        let p = read_properties(self.editor.read(cx).text())
            .into_iter()
            .find(|(k, _)| k == "paragraphs")
            .map(|(_, v)| v.trim().to_lowercase())
            .unwrap_or_default();
        (p == "indented" || (p != "spaced" && template), template)
    }

    /// Home → Indent: switches between indented and spaced paragraphs, naming it in front matter
    /// only when it differs from the template's.
    pub(super) fn toggle_indent(&mut self, cx: &mut Context<Self>) {
        let (on, template) = self.paragraphs_indented(cx);
        let value = match !on {
            want if want == template => "",
            true => "indented",
            false => "spaced",
        };
        self.set_properties(&[("paragraphs".into(), value.into())], cx);
    }

    // --- The Design tab ---------------------------------------------------------------------------

    pub(super) fn panel_design(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.template_id(cx);
        let custom = self.design.custom.as_ref();
        let own = custom.map(Custom::template);
        let all = own.iter().chain(&self.templates);
        let mut shown: Vec<&Template> = all.clone().take(ROOM).collect();
        // The one in use is always shown, in place of the last.
        if !shown.iter().any(|t| t.id == current)
            && let (Some(used), Some(last)) =
                (all.into_iter().find(|t| t.id == current), shown.last_mut())
        {
            *last = used;
        }
        let mut gallery = row().gap(px(6.));
        for tpl in shown {
            gallery = gallery.child(self.gallery_card(tpl, tpl.id == current, custom, cx));
            if tpl.id == CUSTOM_ID {
                gallery = gallery.child(
                    div()
                        .flex_none()
                        .w(px(1.))
                        .h(px(48.))
                        .mx(px(2.))
                        .bg(theme().border),
                );
            }
        }
        gallery = gallery.child(
            card(
                "tpl-more",
                "See More",
                "See All Templates: every template, with your document in it",
                false,
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(theme().surface)
                    .child(icon("layout-grid").size(px(20.))),
            )
            .on_click(cx.listener(|this, _, w, cx| this.open_templates_dialog(w, cx))),
        );
        let has_custom = custom.is_some();
        let look = row()
            .gap(px(4.))
            .child(self.big(
                "customize",
                "palette",
                "Customize",
                "Customize: change this document's fonts, colors, spacing, bullets and heading icons",
                self.design.customizing(),
                |w, win, cx| w.toggle_customize(win, cx),
                cx,
            ))
            .child(self.big(
                "studio",
                "swatch-book",
                "Template Studio",
                "Template Studio: design every part of this document's look (page, headings, title, lists, tables, code, captions) and save it as a template",
                self.design.studio(),
                |w, win, cx| w.toggle_studio(win, cx),
                cx,
            ))
            .when(has_custom, |d| {
                d.child(self.big(
                    "save-template",
                    "bookmark-plus",
                    "Save as Template",
                    "Save as Template: add this document's fonts and colors to your templates, for any document to use",
                    false,
                    |w, win, cx| w.save_as_template(win, cx),
                    cx,
                ))
            })
            .child(self.big(
                "manage-templates",
                "folder-cog",
                "Manage Templates",
                "Manage Templates: rename, edit, share, delete and import your templates",
                false,
                |w, win, cx| {
                    w.open_manage_templates(win, cx);
                },
                cx,
            ));
        div()
            .flex()
            .child(group("Templates", gallery))
            .child(group("Look", look))
            .child(group(
                "Document",
                self.big(
                    "design-properties",
                    "settings-2",
                    "Properties",
                    "Properties: title, author, date and other document details, and which the document shows",
                    false,
                    |w, win, cx| w.open_properties(win, cx),
                    cx,
                ),
            ))
    }

    /// A gallery card: the template's sample page and name; a user template (or the document's
    /// own) has a × to delete it.
    fn gallery_card(
        &self,
        tpl: &Template,
        on: bool,
        custom: Option<&Custom>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme();
        let thumb = crate::templates::thumbnail(tpl, custom, cx);
        let tip = if tpl.description.is_empty() {
            tpl.name.clone()
        } else {
            format!("{}: {}", tpl.name, tpl.description)
        };
        let group_id = SharedString::from(format!("tpl-slot-{}", tpl.id));
        let id = tpl.id.clone();
        let page = div()
            .size_full()
            .bg(gpui::white())
            .when_some(thumb, |d, i| {
                d.child(img(i).w(px(34.)).h(px(44.)).object_fit(ObjectFit::Cover))
            });
        let deletable = tpl.id == CUSTOM_ID || !tpl.builtin;
        let del = tpl.clone();
        div()
            .relative()
            .group(group_id.clone())
            .child(
                card(
                    SharedString::from(format!("tpl-{}", tpl.id)),
                    &tpl.name,
                    &tip,
                    on,
                    page,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_template(&id, cx))),
            )
            .when(deletable, |d| {
                let tip = if del.id == CUSTOM_ID {
                    "Reset to Template".to_string()
                } else {
                    format!("Delete template “{}”", del.name)
                };
                d.child(
                    div()
                        .id(SharedString::from(format!("tpl-del-{}", del.id)))
                        .absolute()
                        .top(px(-2.))
                        .right(px(-4.))
                        .size(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(t.danger)
                        .cursor_pointer()
                        .opacity(0.)
                        .group_hover(group_id, |s| s.opacity(1.))
                        .child(icon("x").size(px(10.)).text_color(gpui::white()))
                        .tooltip(tooltip(tip))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            if del.id == CUSTOM_ID {
                                this.remove_customization(window, cx);
                            } else {
                                this.delete_template(&del, window, cx);
                            }
                        })),
                )
            })
    }
}

/// A gallery card: a 34×44 page with the name under it.
fn card(
    id: impl Into<SharedString>,
    name: &str,
    tip: &str,
    on: bool,
    page: impl IntoElement,
) -> gpui::Stateful<gpui::Div> {
    let t = theme();
    div()
        .id(gpui::ElementId::Name(id.into()))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(2.))
        .justify_center()
        .h(px(62.))
        .px(px(6.))
        .rounded(px(9.))
        .border_1()
        .border_color(if on {
            t.shell.opacity(0.5)
        } else {
            gpui::transparent_black()
        })
        .when(on, |d| d.bg(t.active))
        .hover(|s| s.bg(t.hover))
        .cursor_pointer()
        .text_size(px(11.))
        .child(
            div()
                .w(px(34.))
                .h(px(44.))
                .overflow_hidden()
                .rounded(px(3.))
                .border_1()
                .border_color(t.border)
                .shadow_sm()
                .child(page),
        )
        .child(div().max_w(px(90.)).truncate().child(name.to_string()))
        .tooltip(tooltip(tip.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn customize_edits_the_active_theme_in_studio_but_not_an_unrelated_template() {
        let custom = Custom {
            base: "classic".into(),
            theme: Some(Default::default()),
            ..Custom::default()
        };
        let mut saved = Template::default();
        saved.id = "saved".into();
        saved.theme = custom.theme.clone();
        assert!(studio_customization("saved", None, &[saved]));
        assert!(studio_customization(CUSTOM_ID, Some(&custom), &[]));
        assert!(studio_customization("classic", Some(&custom), &[]));
        assert!(!studio_customization("academic", Some(&custom), &[]));
    }
}
