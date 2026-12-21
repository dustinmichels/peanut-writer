//! Settings (⌘,): the user's for every document, or this document's own, which override them.
//! A value set in the pane shown has ↺ to unset it; the filter narrows the list.

use std::path::PathBuf;

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, Window, div,
    prelude::*, px,
};
use theme::{UI_FONT, theme};

use crate::{
    settings::{self, Settings},
    text_field::{TextField, TextFieldEvent},
    ui::{icon, modal, tooltip},
};

pub enum SettingsEvent {
    /// The settings changed (written to their files); with `reformat`, Auto format turned on
    /// or how it formats changed, so the document is formatted now to show it.
    Changed {
        reformat: bool,
    },
    Close,
}

#[derive(Clone, Copy, PartialEq)]
enum Key {
    AutoFormat,
    HeadingCase,
    TopLevelH2,
    SyncOnSave,
    SyncOnQuit,
    Appearance,
    Peanut,
    PeanutActivity,
    PeanutLook,
}

struct Field {
    key: Key,
    section: &'static str,
    label: &'static str,
    hint: &'static str,
    /// A choice among these (value, label); none means a checkbox.
    options: &'static [(&'static str, &'static str)],
    needs: Option<Key>,
    global_only: bool,
}

const FIELDS: &[Field] = &[
    Field {
        key: Key::AutoFormat,
        section: "Auto format",
        label: "Auto format on save",
        hint: "Saving (⌘S, Save As, Sync Files) tidies the Markdown with oxfmt: blank lines, list markers, table columns, trailing spaces. Autosaves don't.",
        options: &[],
        needs: None,
        global_only: false,
    },
    Field {
        key: Key::HeadingCase,
        section: "Auto format",
        label: "Auto format headings",
        hint: "When auto formatting. NASA, iPhone and code are left alone; sentence case keeps names like “London” unless the heading is in Title Case.",
        options: &[
            ("none", "None"),
            ("title", "Title Case"),
            ("sentence", "Sentence case"),
        ],
        needs: Some(Key::AutoFormat),
        global_only: false,
    },
    Field {
        key: Key::TopLevelH2,
        section: "Auto format",
        label: "Make ## the top-level heading",
        hint: "When auto formatting, if the document has a # heading, each heading gets one more #. The title belongs in the document's properties.",
        options: &[],
        needs: Some(Key::AutoFormat),
        global_only: false,
    },
    Field {
        key: Key::SyncOnSave,
        section: "Sync files",
        label: "Sync files on save",
        hint: "On ⌘S and Save As, writes the PDF and Word copies into peanOUT if the document changed since. Autosaves don't.",
        options: &[],
        needs: None,
        global_only: false,
    },
    Field {
        key: Key::SyncOnQuit,
        section: "Sync files",
        label: "Sync files on quit",
        hint: "On quitting or closing the window, if the document changed since the copies were last written.",
        options: &[],
        needs: None,
        global_only: false,
    },
    Field {
        key: Key::Appearance,
        section: "Appearance",
        label: "Appearance",
        hint: "Light or dark windows; pages stay white paper.",
        options: &[("system", "System"), ("light", "Light"), ("dark", "Dark")],
        needs: None,
        global_only: true,
    },
    Field {
        key: Key::Peanut,
        section: "Peanut",
        label: "Show Peanut",
        hint: "Peanut keeps you company beside the ribbon tabs.",
        options: &[],
        needs: None,
        global_only: false,
    },
    Field {
        key: Key::PeanutActivity,
        section: "Peanut",
        label: "Peanut's activity level",
        hint: "Chill: he gets up to something every half minute or so. Busy: every few seconds, and more often his tricks: jamming in his headphones, jumping for joy, inspecting the Commands button.",
        options: &[("chill", "Chill"), ("busy", "Busy")],
        needs: Some(Key::Peanut),
        global_only: false,
    },
    Field {
        key: Key::PeanutLook,
        section: "Peanut",
        label: "Peanut's look",
        hint: "3D: the original app's three.js plush, pre-rendered. Flat: drawn with shapes, lighter.",
        options: &[("3d", "3D"), ("flat", "Flat")],
        needs: Some(Key::Peanut),
        global_only: false,
    },
];

/// A setting's value: a checkbox's or a choice's.
#[derive(Clone, PartialEq, serde::Serialize)]
#[serde(untagged)]
enum Value {
    Bool(bool),
    Choice(String),
}

fn get(s: &Settings, k: Key) -> Option<Value> {
    match k {
        Key::AutoFormat => s.auto_format.map(Value::Bool),
        Key::HeadingCase => s.heading_case.clone().map(Value::Choice),
        Key::TopLevelH2 => s.top_level_h2.map(Value::Bool),
        Key::SyncOnSave => s.sync_on_save.map(Value::Bool),
        Key::SyncOnQuit => s.sync_on_quit.map(Value::Bool),
        Key::Appearance => s.appearance.clone().map(Value::Choice),
        Key::Peanut => s.peanut.map(Value::Bool),
        Key::PeanutActivity => s.peanut_activity.clone().map(Value::Choice),
        Key::PeanutLook => s.peanut_look.clone().map(Value::Choice),
    }
}

fn key_name(k: Key) -> &'static str {
    match k {
        Key::AutoFormat => "autoFormat",
        Key::HeadingCase => "headingCase",
        Key::TopLevelH2 => "topLevelH2",
        Key::SyncOnSave => "syncOnSave",
        Key::SyncOnQuit => "syncOnQuit",
        Key::Appearance => "appearance",
        Key::Peanut => "peanut",
        Key::PeanutActivity => "peanutActivity",
        Key::PeanutLook => "peanutLook",
    }
}

fn default(k: Key) -> Value {
    match k {
        Key::AutoFormat => Value::Bool(settings::AUTO_FORMAT),
        Key::HeadingCase => Value::Choice("none".into()),
        Key::Appearance => Value::Choice("system".into()),
        Key::Peanut => Value::Bool(true),
        Key::PeanutActivity => Value::Choice("chill".into()),
        Key::PeanutLook => Value::Choice("3d".into()),
        _ => Value::Bool(false),
    }
}

pub struct SettingsDialog {
    focus: FocusHandle,
    /// The open document's file; `None` while untitled (no This Document pane).
    md: Option<PathBuf>,
    global: Settings,
    doc: Settings,
    document_pane: bool,
    filter: Entity<TextField>,
    author: Entity<TextField>,
    error: Option<String>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<SettingsEvent> for SettingsDialog {}

impl Focusable for SettingsDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SettingsDialog {
    pub fn new(md: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let global = settings::global();
        let doc = md.as_deref().map(settings::document).unwrap_or_default();
        let filter = cx.new(|cx| TextField::new("Filter settings", cx));
        let author = cx.new(|cx| {
            let mut f = TextField::new("Your full name", cx);
            f.set_text(
                global
                    .author
                    .as_deref()
                    .unwrap_or_else(|| crate::document::account_name()),
                cx,
            );
            f
        });
        let subs = vec![
            cx.subscribe(&filter, |_, _, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Cancel => cx.emit(SettingsEvent::Close),
                _ => cx.notify(),
            }),
            cx.subscribe(&author, |this, f, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Changed => {
                    let a = f.read(cx).text().trim().to_string();
                    this.write(false, "author", Some(Value::Choice(a)), cx);
                }
                TextFieldEvent::Cancel => cx.emit(SettingsEvent::Close),
                _ => {}
            }),
        ];
        filter.focus_handle(cx).focus(window, cx);
        Self {
            focus: cx.focus_handle(),
            md,
            global,
            doc,
            document_pane: false,
            filter,
            author,
            error: None,
            _subs: subs,
        }
    }

    fn write(&mut self, document: bool, key: &str, value: Option<Value>, cx: &mut Context<Self>) {
        let path = if document {
            self.md
                .as_deref()
                .map(|md| crate::document::sidecar(md, "settings.json"))
        } else {
            settings::global_file()
        };
        let before = settings::effective(self.md.as_deref());
        let result = path
            .ok_or_else(|| std::io::Error::other("No settings folder"))
            .and_then(|p| settings::write(&p, key, value));
        match result {
            Ok(updated) => {
                self.error = None;
                if document {
                    self.doc = updated;
                } else {
                    self.global = updated;
                }
                let after = settings::effective(self.md.as_deref());
                let (b, a) = (before.format_options(), after.format_options());
                let reformat = after.auto_format()
                    && (!before.auto_format()
                        || a.heading_case != b.heading_case
                        || a.top_level_h2 != b.top_level_h2);
                cx.emit(SettingsEvent::Changed { reformat });
            }
            Err(e) => self.error = Some(format!("Couldn't save the settings: {e}")),
        }
        cx.notify();
    }

    /// The value shown for `k` in the pane, and whether the pane itself sets it.
    fn value(&self, k: Key) -> (Value, bool) {
        let g = get(&self.global, k);
        if self.document_pane {
            if let Some(v) = get(&self.doc, k) {
                return (v, true);
            }
            return (g.unwrap_or_else(|| default(k)), false);
        }
        let set = g.is_some();
        (g.unwrap_or_else(|| default(k)), set)
    }

    fn change(&mut self, k: Key, v: Option<Value>, cx: &mut Context<Self>) {
        self.write(self.document_pane, key_name(k), v, cx);
    }
}

impl Render for SettingsDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let query = self.filter.read(cx).text().to_lowercase();
        let matches = |text: &str| {
            let text = text.to_lowercase();
            query.split_whitespace().all(|w| text.contains(w))
        };
        let pane = |id: &'static str, label: &str, on: bool, enabled: bool| {
            div()
                .id(id)
                .px(px(14.))
                .py(px(5.))
                .rounded(px(7.))
                .cursor_pointer()
                .when(on, |d| d.bg(t.active).text_color(t.roast))
                .when(!enabled, |d| d.opacity(0.4))
                .child(label.to_string())
        };
        let mut list = div().flex().flex_col().gap(px(4.));
        let mut section = "";
        for f in FIELDS {
            if (self.document_pane && f.global_only)
                || !matches(&format!(
                    "{} {} {} {}",
                    f.section,
                    f.label,
                    f.hint,
                    f.options.iter().map(|o| o.1).collect::<Vec<_>>().join(" ")
                ))
            {
                continue;
            }
            if f.section != section {
                section = f.section;
                list = list.child(
                    div()
                        .mt(px(8.))
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(t.quote)
                        .child(section.to_uppercase()),
                );
            }
            let (value, own) = self.value(f.key);
            let dimmed = f
                .needs
                .is_some_and(|n| self.value(n).0 == Value::Bool(false));
            let key = f.key;
            let control = match &value {
                Value::Bool(on) => {
                    let on = *on;
                    div()
                        .flex()
                        .child(
                            div()
                                .id(f.label)
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(18.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(if on { t.accent } else { t.border_strong })
                                .when(on, |d| d.bg(t.accent))
                                .cursor_pointer()
                                .when(on, |d| {
                                    d.child(icon("check").size(px(13.)).text_color(gpui::white()))
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.change(key, Some(Value::Bool(!on)), cx)
                                })),
                        )
                        .into_any_element()
                }
                Value::Choice(current) => div()
                    .flex()
                    .gap(px(4.))
                    .children(f.options.iter().map(|&(v, label)| {
                        let on = current == v;
                        div()
                            .id(gpui::SharedString::from(format!("{}-{v}", f.label)))
                            .px(px(10.))
                            .py(px(3.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(if on { t.accent } else { t.border })
                            .when(on, |d| d.bg(t.active).text_color(t.roast))
                            .cursor_pointer()
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change(key, Some(Value::Choice(v.into())), cx)
                            }))
                    }))
                    .into_any_element(),
            };
            list =
                list.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(12.))
                        .py(px(6.))
                        .when(dimmed, |d| d.opacity(0.5))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_color(t.ink).child(f.label))
                                .child(div().text_size(px(12.)).text_color(t.muted).child(f.hint)),
                        )
                        .child(div().flex_none().child(control))
                        .child(
                            div()
                                .id(gpui::SharedString::from(format!("{}-reset", f.label)))
                                .w(px(18.))
                                .flex_none()
                                .text_color(t.muted)
                                .cursor_pointer()
                                .when(own, |d| {
                                    d.child("↺")
                                        .tooltip(tooltip(if self.document_pane {
                                            "Use the global setting"
                                        } else {
                                            "Reset to the default"
                                        }))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.change(key, None, cx)
                                        }))
                                }),
                        ),
                );
        }
        if !self.document_pane && matches("other default author new document full name") {
            list = list
                .child(
                    div()
                        .mt(px(8.))
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(t.quote)
                        .child("OTHER"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .py(px(6.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child("Default author")
                                .child(
                                    div().text_size(px(12.)).text_color(t.muted).child(
                                        "A new document's author. Leave empty for no author.",
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .w(px(200.))
                                .flex_none()
                                .h(px(28.))
                                .px(px(8.))
                                .flex()
                                .items_center()
                                .rounded(px(6.))
                                .border_1()
                                .border_color(t.border)
                                .bg(t.field)
                                .child(self.author.clone()),
                        ),
                );
        }
        let has_doc = self.md.is_some();
        modal(
            "settings",
            "Settings",
            cx.listener(|_, _: &(), _, cx| cx.emit(SettingsEvent::Close)),
            div()
                .w(px(600.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .font_family(UI_FONT)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            pane("pane-global", "Global", !self.document_pane, true)
                                .tooltip(tooltip("Global: every document's settings"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.document_pane = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            pane("pane-doc", "This Document", self.document_pane, has_doc)
                                .tooltip(tooltip(if has_doc {
                                    "This Document: its own settings, which override the global ones"
                                } else {
                                    "Save the document to give it settings of its own"
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.document_pane = has_doc;
                                    cx.notify();
                                })),
                        )
                        .child(div().flex_1())
                        .child(
                            div()
                                .w(px(200.))
                                .h(px(28.))
                                .px(px(8.))
                                .flex()
                                .items_center()
                                .rounded(px(6.))
                                .border_1()
                                .border_color(t.border)
                                .bg(t.field)
                                .child(self.filter.clone()),
                        ),
                )
                .child(div().id("settings-list").max_h(px(460.)).overflow_y_scroll().child(list))
                .when_some(self.error.clone(), |d, e| d.child(div().text_color(t.danger).child(e))),
        )
    }
}
