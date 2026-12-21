//! Customize (Design → Customize): the document's own fonts, colors and look over the template
//! it's based on, shown in place of the editor; and Save as Template, which adds them to the
//! user's templates.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString, Subscription, Window,
    div, prelude::*, px,
};
use render::templates::{self, Custom, Style, Template};
use theme::{UI_FONT, theme};

use super::widgets::{ColorEvent, ColorField, FontEvent, FontPicker, btn, chips, heading, row};
use crate::text_field::{TextField, TextFieldEvent};
use crate::ui::{icon, modal, tooltip};

pub enum CustomizeEvent {
    /// The document's own template changed (and is saved beside it): redraw with it.
    Changed(Custom),
    /// Done: back to the editor.
    Done,
    /// The customization was removed: the document uses this template (its base) again.
    Removed(String),
    /// Open Save as Template for the document's own template.
    SaveAsTemplate(Custom),
    /// Open Template Studio, starting from these changes.
    OpenStudio,
}

#[derive(Clone, Copy, PartialEq)]
enum FontKey {
    Body,
    Heading,
    Mono,
}

#[derive(Clone, Copy, PartialEq)]
enum ColorKey {
    Text,
    Heading,
    Title,
    Caption,
    Accent,
    TableHeader,
}

const COLORS: &[(ColorKey, &str)] = &[
    (ColorKey::Text, "Text"),
    (ColorKey::Heading, "Headings"),
    (ColorKey::Title, "Title"),
    (ColorKey::Caption, "Captions"),
    (ColorKey::Accent, "Accent (rules and borders)"),
    (ColorKey::TableHeader, "Table header"),
];

const SIZES: &[f64] = &[9., 9.5, 10., 10.5, 11., 11.5, 12., 13., 14., 16.];

fn font_mut(s: &mut Style, k: FontKey) -> &mut String {
    match k {
        FontKey::Body => &mut s.body_font,
        FontKey::Heading => &mut s.heading_font,
        FontKey::Mono => &mut s.mono_font,
    }
}

fn base_font(d: &render::style::DocxStyle, k: FontKey) -> &str {
    match k {
        FontKey::Body => &d.body_font,
        FontKey::Heading => &d.heading_font,
        FontKey::Mono => &d.mono_font,
    }
}

fn color_mut(s: &mut Style, k: ColorKey) -> &mut String {
    match k {
        ColorKey::Text => &mut s.text_color,
        ColorKey::Heading => &mut s.heading_color,
        ColorKey::Title => &mut s.title_color,
        ColorKey::Caption => &mut s.caption_color,
        ColorKey::Accent => &mut s.accent_color,
        ColorKey::TableHeader => &mut s.table_header_fill,
    }
}

fn base_color(d: &render::style::DocxStyle, k: ColorKey) -> &str {
    match k {
        ColorKey::Text => &d.text_color,
        ColorKey::Heading => &d.heading_color,
        ColorKey::Title => &d.title_color,
        ColorKey::Caption => &d.caption_color,
        ColorKey::Accent => &d.accent_color,
        ColorKey::TableHeader => &d.table_header_fill,
    }
}

pub struct CustomizePane {
    md: Option<PathBuf>,
    custom: Custom,
    /// The template it's based on, whose look every unchanged value keeps.
    base: Template,
    templates: Vec<Template>,
    base_open: bool,
    fonts: Vec<(FontKey, &'static str, Entity<FontPicker>)>,
    colors: Vec<(ColorKey, &'static str, Entity<ColorField>)>,
    error: Option<String>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<CustomizeEvent> for CustomizePane {}

impl CustomizePane {
    /// Gives the document at `md` (None while untitled) its own template based on `base`, the
    /// one it uses, with nothing changed yet, or keeps `existing` when `base` is it (`custom`)
    /// or its base. Read [`Self::custom`] after: the document should name `custom`.
    pub fn new(
        md: Option<PathBuf>,
        base: &str,
        existing: Option<Custom>,
        cx: &mut Context<Self>,
    ) -> Self {
        let keep =
            existing.filter(|c| base == templates::CUSTOM_ID || templates::get(base).id == c.base);
        let fresh = keep.is_none();
        let mut custom = keep.unwrap_or_else(|| Custom::new(base));
        let error = if fresh {
            super::write_custom(md.as_deref(), &mut custom).err()
        } else {
            None
        };
        let base_t = templates::get(&custom.base);
        let mut subs = Vec::new();
        let mut fonts = Vec::new();
        for (k, label) in [
            (FontKey::Body, "Body"),
            (FontKey::Heading, "Headings and title"),
            (FontKey::Mono, "Code"),
        ] {
            let value = font_mut(&mut custom.style, k);
            let picker = cx.new(|cx| FontPicker::new(value, base_font(&base_t.docx, k), cx));
            subs.push(cx.subscribe(&picker, move |this, _, e: &FontEvent, cx| {
                let FontEvent::Picked(v) = e;
                let v = v.clone();
                this.change(move |s| *font_mut(s, k) = v, cx);
            }));
            fonts.push((k, label, picker));
        }
        let mut colors = Vec::new();
        for &(k, label) in COLORS {
            let value = color_mut(&mut custom.style, k);
            let field = cx.new(|cx| ColorField::new(value, base_color(&base_t.docx, k), cx));
            subs.push(cx.subscribe(&field, move |this, _, e: &ColorEvent, cx| {
                let ColorEvent::Changed(v) = e;
                let v = v.clone();
                this.change(move |s| *color_mut(s, k) = v, cx);
            }));
            colors.push((k, label, field));
        }
        Self {
            md,
            custom,
            base: base_t,
            templates: templates::list(),
            base_open: false,
            fonts,
            colors,
            error,
            _subs: subs,
        }
    }

    /// The document's own template.
    pub fn custom(&self) -> &Custom {
        &self.custom
    }

    pub(crate) fn saved_as(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.md = Some(path);
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        match super::write_custom(self.md.as_deref(), &mut self.custom) {
            Ok(()) => {
                self.error = None;
                cx.emit(CustomizeEvent::Changed(self.custom.clone()));
            }
            Err(e) => self.error = Some(format!("Couldn't save the changes: {e}")),
        }
        cx.notify();
    }

    fn change(&mut self, f: impl FnOnce(&mut Style), cx: &mut Context<Self>) {
        f(&mut self.custom.style);
        self.save(cx);
    }

    fn set_base(&mut self, id: &str, cx: &mut Context<Self>) {
        self.base = templates::get(id);
        self.custom.base = self.base.id.clone();
        self.base_open = false;
        let d = &self.base.docx;
        for (k, _, p) in &self.fonts {
            let v = font_mut(&mut self.custom.style, *k);
            p.update(cx, |p, cx| p.set(v, base_font(d, *k), cx));
        }
        for (k, _, f) in &self.colors {
            let v = color_mut(&mut self.custom.style, *k);
            f.update(cx, |f, cx| f.set(v, base_color(d, *k), cx));
        }
        self.save(cx);
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        match super::remove_custom(self.md.as_deref()) {
            Ok(()) => cx.emit(CustomizeEvent::Removed(
                templates::get(&self.custom.base).id,
            )),
            Err(e) => {
                self.error = Some(format!("Couldn't remove the customization: {e}"));
                cx.notify();
            }
        }
    }

    /// A choice that keeps the base's look when it's the base's own value.
    fn look(
        &self,
        id: &str,
        options: Vec<(String, String)>,
        current: String,
        set: fn(&mut Style, String),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        chips(
            id,
            options,
            &current,
            Rc::new(move |v, _, cx| {
                let v = v.to_string();
                view.update(cx, |this, cx| this.change(|s| set(s, v), cx))
                    .ok();
            }),
        )
    }
}

impl Render for CustomizePane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let d = &self.base.docx;
        let s = &self.custom.style;
        let opts = |base: String, list: Vec<(String, String)>| {
            std::iter::once((String::new(), format!("Template's ({base})")))
                .chain(list)
                .collect::<Vec<_>>()
        };
        let sizes = opts(
            format!("{} pt", d.font_size),
            SIZES
                .iter()
                .map(|v| (v.to_string(), format!("{v} pt")))
                .collect(),
        );
        let spacing = opts(
            if d.line_spacing == 0.0 {
                "1".into()
            } else {
                d.line_spacing.to_string()
            },
            vec![
                ("1".into(), "Single".into()),
                ("1.5".into(), "1.5".into()),
                ("2".into(), "Double".into()),
            ],
        );
        let base_bullet = d.bullet.clone();
        let bullets = opts(
            if base_bullet.is_empty() {
                "• ◦ ▪".into()
            } else {
                base_bullet.clone()
            },
            templates::BULLETS
                .iter()
                .filter(|b| **b != base_bullet)
                .map(|b| (b.to_string(), b.to_string()))
                .collect(),
        );
        let base_icon = if d.heading_icon.is_empty() {
            "none".to_string()
        } else {
            d.heading_icon.clone()
        };
        let icon_label = |i: &str| match i {
            "none" => "None".to_string(),
            "peanut" => "🥜 Peanut".to_string(),
            i => i.to_string(),
        };
        let icons = opts(
            icon_label(&base_icon),
            templates::HEADING_ICONS
                .iter()
                .filter(|i| **i != base_icon)
                .map(|i| (i.to_string(), icon_label(i)))
                .collect(),
        );
        let numberings = opts(
            if d.numbered_headings {
                "1, 1.1, 1.1.1".into()
            } else {
                "none".into()
            },
            vec![
                ("none".into(), "None".into()),
                ("1.1".into(), "1, 1.1, 1.1.1".into()),
                ("I.1".into(), "I, I.1, I.1.1".into()),
                ("I.A.1".into(), "I, I.A, I.A.1".into()),
                ("A.1".into(), "A, A.1, A.1.1".into()),
            ],
        );
        let footers = opts(
            if d.page_numbers {
                "page number".into()
            } else {
                "none".into()
            },
            vec![
                ("page".into(), "Page number".into()),
                ("none".into(), "None".into()),
            ],
        );
        let num = |v: f64| {
            if v == 0.0 {
                String::new()
            } else {
                v.to_string()
            }
        };
        let same = |v: &str, base: &str| {
            if v == base {
                String::new()
            } else {
                v.to_string()
            }
        };

        let mut body = div().flex().flex_col().gap(px(2.));
        body = body.child(heading("Template")).child(row(
            "Based on",
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .id("based-on")
                        .flex()
                        .items_center()
                        .justify_between()
                        .h(px(28.))
                        .px(px(8.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(t.border)
                        .bg(t.field)
                        .cursor_pointer()
                        .child(self.base.name.clone())
                        .child(icon("chevron-down"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.base_open = !this.base_open;
                            cx.notify();
                        })),
                )
                .when(self.base_open, |d| {
                    // A theme's template is changed in Template Studio.
                    d.child(
                        div()
                            .id("based-on-list")
                            .max_h(px(220.))
                            .overflow_y_scroll()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(t.border)
                            .children(self.templates.iter().filter(|tp| tp.theme.is_none()).map(
                                |tp| {
                                    let id = tp.id.clone();
                                    div()
                                        .id(SharedString::from(format!("base-{id}")))
                                        .px(px(8.))
                                        .py(px(3.))
                                        .cursor_pointer()
                                        .when(tp.id == self.custom.base, |d| d.bg(t.active))
                                        .hover(|s| s.bg(t.hover))
                                        .child(tp.name.clone())
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.set_base(&id, cx)
                                            }),
                                        )
                                },
                            )),
                    )
                }),
        ));
        body = body.child(heading("Fonts"));
        for (_, label, picker) in &self.fonts {
            body = body.child(row(label, picker.clone()));
        }
        body = body
            .child(row(
                "Body size",
                self.look(
                    "size",
                    sizes,
                    num(s.font_size),
                    |s, v| s.font_size = v.parse().unwrap_or(0.0),
                    cx,
                ),
            ))
            .child(heading("Layout"))
            .child(row(
                "Line spacing",
                self.look(
                    "spacing",
                    spacing,
                    num(s.line_spacing),
                    |s, v| s.line_spacing = v.parse().unwrap_or(0.0),
                    cx,
                ),
            ))
            .child(row(
                "Bullets",
                self.look(
                    "bullet",
                    bullets,
                    same(&s.bullet, &base_bullet),
                    |s, v| s.bullet = v,
                    cx,
                ),
            ))
            .child(row(
                "Heading icon",
                self.look(
                    "icon",
                    icons,
                    same(&s.heading_icon, &base_icon),
                    |s, v| s.heading_icon = v,
                    cx,
                ),
            ))
            .child(row(
                "Heading numbers",
                self.look(
                    "numbers",
                    numberings,
                    s.heading_numbers.clone(),
                    |s, v| s.heading_numbers = v,
                    cx,
                ),
            ))
            .child(row(
                "Footer",
                self.look("footer", footers, s.footer.clone(), |s, v| s.footer = v, cx),
            ))
            .child(heading("Colors"));
        for (_, label, field) in &self.colors {
            body = body.child(row(label, field.clone()));
        }
        let hint = match &self.md {
            Some(md) => format!(
                "Changes are for this document only. Kept beside the document, in {}.template.json.",
                crate::document::name(md)
            ),
            None => {
                "Changes are for this document only. Kept with the document once it's saved.".into()
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .font_family(UI_FONT)
            .text_size(px(13.))
            .text_color(t.ink)
            .bg(t.surface)
            .child(
                div()
                    .relative()
                    .px(px(18.))
                    .pt(px(14.))
                    .pb(px(8.))
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        crate::ui::ribbon_button("customize-close", "x", "Close Customize", false, cx.listener(|_, _, _, cx| {
                            cx.emit(CustomizeEvent::Done)
                        }))
                        .absolute()
                        .top(px(10.))
                        .right(px(12.)),
                    )
                    .child(div().text_size(px(17.)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(t.roast).child(format!("Customize {}", self.base.name)))
                    .child(div().text_size(px(12.)).text_color(t.muted).child(hint)),
            )
            .child(div().id("customize-body").flex_1().overflow_y_scroll().px(px(18.)).pb(px(12.)).child(body))
            .when_some(self.error.clone(), |d, e| d.child(div().px(px(18.)).text_color(t.danger).child(e)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .px(px(18.))
                    .py(px(10.))
                    .border_t_1()
                    .border_color(t.border)
                    .child(
                        btn("customize-remove", "Remove Customization", false)
                            .text_color(t.danger)
                            .tooltip(tooltip("Remove Customization: go back to the template's look"))
                            .on_click(cx.listener(|this, _, _, cx| this.remove(cx))),
                    )
                    .child(div().flex_1())
                    .child(
                        btn("customize-studio", "More in Template Studio…", false)
                            .tooltip(tooltip("Template Studio: set every part of the look, starting from these changes"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(CustomizeEvent::OpenStudio))),
                    )
                    .child(
                        btn("customize-save", "Save as Template", false)
                            .tooltip(tooltip("Save as Template: reuse this look in other documents"))
                            .on_click(cx.listener(|this, _, _, cx| cx.emit(CustomizeEvent::SaveAsTemplate(this.custom.clone())))),
                    )
                    .child(
                        btn("customize-done", "Done", true)
                            .tooltip(tooltip("Done: keep the changes and return to the editor"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(CustomizeEvent::Done))),
                    ),
            )
    }
}

// --- Save as Template -----------------------------------------------------------------------

pub enum SaveTemplateEvent {
    /// Saved as the user's template with this id.
    Saved(String),
    Close,
}

/// Adds the document's own template (Customize or Template Studio) to the user's templates under
/// a name, for any document to use.
pub struct SaveTemplateDialog {
    focus: FocusHandle,
    custom: Custom,
    name: Entity<TextField>,
    description: Entity<TextField>,
    error: Option<String>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<SaveTemplateEvent> for SaveTemplateDialog {}

impl Focusable for SaveTemplateDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SaveTemplateDialog {
    pub fn new(custom: Custom, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let base = templates::get(&custom.base).name;
        let name = cx.new(|cx| TextField::new(&format!("My {base}"), cx));
        let description = cx.new(|cx| TextField::new("Optional", cx));
        let on = |this: &mut Self,
                  _: Entity<TextField>,
                  e: &TextFieldEvent,
                  cx: &mut Context<Self>| match e {
            TextFieldEvent::Submit { .. } => this.submit(cx),
            TextFieldEvent::Cancel => cx.emit(SaveTemplateEvent::Close),
            _ => cx.notify(),
        };
        let subs = vec![cx.subscribe(&name, on), cx.subscribe(&description, on)];
        name.focus_handle(cx).focus(window, cx);
        Self {
            focus: cx.focus_handle(),
            custom,
            name,
            description,
            error: None,
            _subs: subs,
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let name = self.name.read(cx).text().to_string();
        if name.trim().is_empty() {
            return;
        }
        match templates::save(&self.custom, &name, self.description.read(cx).text()) {
            Ok(id) => cx.emit(SaveTemplateEvent::Saved(id)),
            Err(e) => {
                self.error = Some(format!("Couldn't save the template: {e}"));
                cx.notify();
            }
        }
    }
}

impl Render for SaveTemplateDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let field = |label: &str, f: Entity<TextField>| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(label.to_string())
                .child(
                    div()
                        .h(px(30.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(t.border)
                        .bg(t.field)
                        .child(f),
                )
        };
        let can = !self.name.read(cx).text().trim().is_empty();
        modal(
            "save-template",
            "Save as Template",
            cx.listener(|_, _: &(), _, cx| cx.emit(SaveTemplateEvent::Close)),
            div()
                .w(px(440.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .font_family(UI_FONT)
                .child(div().text_size(px(12.)).text_color(t.muted).child("Adds this document's fonts and colors to your templates, for any document to use."))
                .child(field("Name", self.name.clone()))
                .child(field("Description", self.description.clone()))
                .when_some(self.error.clone(), |d, e| d.child(div().text_color(t.danger).child(e)))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(btn("save-cancel", "Cancel", false).on_click(cx.listener(|_, _, _, cx| cx.emit(SaveTemplateEvent::Close))))
                        .child(
                            btn("save-ok", "Save", true)
                                .when(!can, |d| d.opacity(0.5))
                                .tooltip(tooltip("Save the template (↩)"))
                                .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                        ),
                ),
        )
        .on_submit(cx.listener(|this, _: &(), _, cx| this.submit(cx)))
    }
}
