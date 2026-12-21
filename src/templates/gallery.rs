//! The Templates dialog: every template beside the document, filtered by tag or a search across
//! names, descriptions and tags. Clicking one shows the document in it; Done keeps it, Cancel
//! goes back to the one it had.

use gpui::{
    AnyView, App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, ObjectFit,
    PromptLevel, SharedString, Subscription, Window, div, img, prelude::*, px,
};
use render::templates::{self, Custom, Template};
use theme::{UI_FONT, theme};

use super::widgets::btn;
use crate::text_field::{TextField, TextFieldEvent};
use crate::ui::{button, modal, tooltip};

pub enum TemplatesEvent {
    /// Show the document in this template, as no edit of its own (undo skips it).
    Pick(String),
    /// Done: the document uses this template (one undo step from the one it had).
    Choose(String),
    /// Cancel: discard the temporary preview without editing the document.
    Cancel,
    /// Keep the picked template and open Customize on it.
    Customize(String),
    /// Keep the picked template and build a new one from it in Template Studio.
    CreateNew(String),
    /// A user template was deleted: a document using it goes back to Classic.
    Deleted(String),
}

pub struct TemplatesDialog {
    focus: FocusHandle,
    scroll: gpui::ScrollHandle,
    list: Vec<Template>,
    custom: Option<Custom>,
    picked: String,
    tag: String,
    /// ↑↓ move through the tags (else the templates); ←→ or h/l switch.
    in_tags: bool,
    search: Entity<TextField>,
    /// The document's pages, as the parent shows them.
    pages: Option<AnyView>,
    error: Option<String>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<TemplatesEvent> for TemplatesDialog {}

impl Focusable for TemplatesDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TemplatesDialog {
    /// `current` is the template the document uses; `custom` its own one, if it has one.
    pub fn new(
        current: &str,
        custom: Option<Custom>,
        pages: Option<AnyView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| TextField::new("Search", cx));
        let subs = vec![
            cx.subscribe(&search, |this, _, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Cancel => this.cancel(cx),
                TextFieldEvent::Submit { .. } => this.done(cx),
                TextFieldEvent::Up => {
                    this.in_tags = false;
                    this.step(-1, cx)
                }
                TextFieldEvent::Down => {
                    this.in_tags = false;
                    this.step(1, cx)
                }
                TextFieldEvent::Changed => {
                    // Typing searches All: a tag picked earlier would hide matches.
                    this.tag.clear();
                    this.step(0, cx);
                }
            }),
            cx.observe_global::<super::Thumbnails>(|_, cx| cx.notify()),
        ];
        search.focus_handle(cx).focus(window, cx);
        Self {
            focus: cx.focus_handle(),
            scroll: gpui::ScrollHandle::new(),
            list: Self::all(custom.as_ref()),
            custom,
            picked: current.to_string(),
            tag: String::new(),
            in_tags: false,
            search,
            pages,
            error: None,
            _subs: subs,
        }
    }

    /// Keyboard navigation follows the displayed order: built-ins, then the document's and user's.
    fn all(custom: Option<&Custom>) -> Vec<Template> {
        let mut list = templates::list();
        if let Some(c) = custom {
            let at = list.partition_point(|t| t.builtin);
            list.insert(at, c.template());
        }
        list
    }

    /// The tags with how many templates have each, by name; "" (All) first.
    fn tags(&self) -> Vec<(String, usize)> {
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for t in &self.list {
            let mut seen: Vec<&String> = t.tags.iter().filter(|s| !s.is_empty()).collect();
            seen.sort_unstable();
            seen.dedup();
            for s in seen {
                *counts.entry(s.clone()).or_default() += 1;
            }
        }
        std::iter::once((String::new(), self.list.len()))
            .chain(counts)
            .collect()
    }

    /// The templates shown: of the tag picked, with every word searched for in its name,
    /// description or tags.
    fn shown(&self, cx: &App) -> Vec<&Template> {
        let q = self.search.read(cx).text().to_lowercase();
        self.list
            .iter()
            .filter(|t| self.tag.is_empty() || t.tags.contains(&self.tag))
            .filter(|t| {
                if q.is_empty() {
                    return true;
                }
                let text =
                    format!("{} {} {} {}", t.name, t.id, t.description, t.tags.join(" "))
                        .to_lowercase();
                q.split_whitespace().all(|w| text.contains(w))
            })
            .collect()
    }

    fn pick(&mut self, id: &str, cx: &mut Context<Self>) {
        if id != self.picked {
            self.picked = id.to_string();
            cx.emit(TemplatesEvent::Pick(id.to_string()));
        }
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        if shown.is_empty() {
            cx.notify();
            return;
        }
        let at = shown.iter().position(|t| t.id == self.picked);
        let next = at.map_or(0, |i| i.saturating_add_signed(by).min(shown.len() - 1));
        let builtin = |t: &Template| t.builtin && t.id != templates::CUSTOM_ID;
        let headers = 1 + usize::from(builtin(shown[0]) && !builtin(shown[next]));
        self.scroll.scroll_to_item(next + headers);
        let id = shown[next].id.clone();
        self.pick(&id, cx);
    }

    /// The keys outside the search field (old `DesignsDialog.vue` nav).
    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = &e.keystroke.modifiers;
        if m.platform || m.control || m.alt || self.search.focus_handle(cx).is_focused(window) {
            return;
        }
        let step = match e.keystroke.key.as_str() {
            "left" | "h" => {
                self.in_tags = true;
                return cx.notify();
            }
            "right" | "l" => {
                self.in_tags = false;
                return cx.notify();
            }
            "down" | "j" => 1,
            "up" | "k" => -1,
            _ => return,
        };
        cx.stop_propagation();
        if self.in_tags {
            let tags = self.tags();
            let at = tags.iter().position(|(n, _)| *n == self.tag).unwrap_or(0);
            let next = at.saturating_add_signed(step).min(tags.len() - 1);
            self.tag = tags[next].0.clone();
            cx.notify();
        } else {
            self.step(step, cx);
        }
    }

    fn done(&mut self, cx: &mut Context<Self>) {
        cx.emit(TemplatesEvent::Choose(self.picked.clone()));
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(TemplatesEvent::Cancel);
    }

    fn delete(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.list.iter().find(|t| t.id == id) else {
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
            this.update(cx, |this, cx| {
                match templates::delete(&id) {
                    Ok(()) => {
                        this.list = Self::all(this.custom.as_ref());
                        if this.picked == id {
                            this.picked = templates::DEFAULT.into();
                        }
                        cx.emit(TemplatesEvent::Deleted(id));
                    }
                    Err(e) => this.error = Some(format!("Couldn't delete the template: {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn card(&self, t: &Template, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let th = theme();
        let on = t.id == self.picked;
        let thumb = super::thumbnail(t, self.custom.as_ref(), cx);
        let id = t.id.clone();
        let mine = t.is_user();
        let (reveal_dir, del) = (t.dir().map(|d| d.join("template.typ")), t.id.clone());
        div()
            .id(SharedString::from(format!("tpl-{}", t.id)))
            .flex_none()
            .flex()
            .gap(px(10.))
            .p(px(6.))
            .rounded(px(8.))
            .border_1()
            .border_color(if on {
                th.accent
            } else {
                gpui::transparent_black()
            })
            .when(on, |d| d.bg(th.active))
            .hover(|s| s.bg(th.hover))
            .cursor_pointer()
            .tooltip(tooltip(if t.description.is_empty() {
                t.name.clone()
            } else {
                t.description.clone()
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.pick(&id, cx)))
            .child(
                div()
                    .flex_none()
                    .w(px(78.))
                    .h(px(101.))
                    .bg(gpui::white())
                    .border_1()
                    .border_color(th.border)
                    .when_some(thumb, |d, i| {
                        d.child(img(i).size_full().object_fit(ObjectFit::Contain))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(t.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(th.muted)
                            .child(t.description.clone()),
                    ),
            )
            .when(mine, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            button(
                                SharedString::from(format!("reveal-{}", t.id)),
                                "folder-open",
                            )
                            .tooltip(tooltip("Show in Finder: open the template's files"))
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                if let Some(p) = &reveal_dir {
                                    super::reveal(p);
                                }
                            }),
                        )
                        .child(
                            button(SharedString::from(format!("delete-{}", t.id)), "trash-2")
                                .tooltip(tooltip("Delete template"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.delete(&del, window, cx);
                                })),
                        ),
                )
            })
    }
}

impl Render for TemplatesDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let tags = self.tags();
        // Deleting the last template with a tag returns the list to All.
        if !tags.iter().any(|(n, _)| *n == self.tag) {
            self.tag.clear();
        }
        let shown = self.shown(cx);
        let (builtin, custom) =
            shown.split_at(shown.partition_point(|t| t.builtin && t.id != templates::CUSTOM_ID));
        let mut list = div()
            .id("template-list")
            .w(px(380.))
            .flex_none()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap(px(4.));
        if shown.is_empty() {
            let q = self.search.read(cx).text().trim().to_string();
            list = list.child(
                div()
                    .p(px(12.))
                    .text_color(t.muted)
                    .child(format!("No templates match “{q}”.")),
            );
        }
        for (label, group) in [("Built-in", builtin), ("Custom", custom)] {
            if group.is_empty() {
                continue;
            }
            list = list.child(super::widgets::heading(label));
            for tpl in group {
                list = list.child(self.card(tpl, cx));
            }
        }
        let tag_list = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(tags.into_iter().map(|(name, count)| {
                let on = name == self.tag;
                let label = if name.is_empty() {
                    "All".to_string()
                } else {
                    name.clone()
                };
                div()
                    .id(SharedString::from(format!("tag-{name}")))
                    .flex()
                    .justify_between()
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(t.active).text_color(t.roast))
                    .hover(|s| s.bg(t.hover))
                    .child(label)
                    .child(div().text_color(t.muted).child(count.to_string()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tag = name.clone();
                        cx.notify();
                    }))
            }));
        let picked = self.picked.clone();
        let in_tags = self.in_tags;
        modal(
            "templates",
            "Templates",
            cx.listener(|this, _: &(), _, cx| this.cancel(cx)),
            div()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::key))
                .w(px(1040.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .font_family(UI_FONT)
                .child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .h(px(560.))
                        .child(
                            div()
                                .w(px(180.))
                                .flex_none()
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .h(px(28.))
                                        .px(px(8.))
                                        .flex()
                                        .items_center()
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(t.border)
                                        .bg(t.field)
                                        .child(self.search.clone()),
                                )
                                .child(
                                    super::widgets::heading("Tags")
                                        .when(in_tags, |d| d.text_color(t.accent)),
                                )
                                .child(div().id("tags").flex_1().overflow_y_scroll().child(tag_list)),
                        )
                        .child(list)
                        .child(
                            div()
                                .id("template-pages")
                                .flex_1()
                                .min_w_0()
                                .rounded(px(8.))
                                .bg(t.canvas)
                                .overflow_hidden()
                                .when_some(self.pages.clone(), |d, p| d.child(p)),
                        ),
                )
                .when_some(self.error.clone(), |d, e| d.child(div().text_color(t.danger).child(e)))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            btn("tpl-customize", "Customize", false)
                                .tooltip(tooltip("Customize: keep the picked template and change its fonts, colors and spacing for this document"))
                                .on_click({
                                    let id = picked.clone();
                                    cx.listener(move |_, _, _, cx| cx.emit(TemplatesEvent::Customize(id.clone())))
                                }),
                        )
                        .child(
                            btn("tpl-new", "Create New", false)
                                .tooltip(tooltip("Create New: keep the picked template and build your own from it in Template Studio"))
                                .on_click(cx.listener(move |_, _, _, cx| cx.emit(TemplatesEvent::CreateNew(picked.clone())))),
                        )
                        .child(div().flex_1())
                        .child(
                            btn("tpl-cancel", "Cancel", false)
                                .tooltip(tooltip("Cancel: undo the template changes (Esc)"))
                                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                        )
                        .child(
                            btn("tpl-done", "Done", true)
                                .tooltip(tooltip("Done (↩)"))
                                .on_click(cx.listener(|this, _, _, cx| this.done(cx))),
                        ),
                ),
        )
        .on_submit(cx.listener(|this, _: &(), _, cx| this.done(cx)))
    }
}
