//! Document Properties (Design → Properties): the front matter's title, subtitle, author, date,
//! topic, header and abstract, each with an eye toggle that hides it in the document (`hide:`),
//! and the template.

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString, Subscription, Window,
    div, prelude::*, px,
};
use render::templates::{self, Template};
use theme::{UI_FONT, theme};

use super::widgets::btn;
use crate::text_field::{TextField, TextFieldEvent};
use crate::ui::{icon, modal, tooltip};

pub enum PropertiesEvent {
    /// Done: the front matter's new values, by key ("" removes one). Apply them with
    /// [`set_properties`] as one edit.
    Done(Vec<(String, String)>),
    Close,
}

/// The properties the document can show, with their labels and hints; `hide` names those it
/// doesn't.
const SHOWABLE: &[(&str, &str, &str, &str)] = &[
    ("title", "Title", "Shown at the top of the first page", ""),
    ("subtitle", "Subtitle", "", ""),
    ("author", "Author", "", ""),
    ("date", "Date", "e.g. March 3, 2026", ""),
    (
        "topic",
        "Topic",
        "e.g. Essay 2: The French Revolution (optional)",
        "Templates show it beside the author and date.",
    ),
    (
        "header",
        "Header/footer",
        "e.g. HIST 101, Acme Corp., Project Atlas",
        "A class, team, project or company. Templates show it in the page header or footer.",
    ),
    (
        "abstract",
        "Abstract",
        "A short summary (optional)",
        "One paragraph.",
    ),
];

pub struct PropertiesDialog {
    focus: FocusHandle,
    fields: Vec<(&'static str, Entity<TextField>)>,
    hidden: Vec<&'static str>,
    /// `hide:` names this dialog doesn't know, kept as they are.
    other_hidden: Vec<String>,
    template: String,
    templates: Vec<Template>,
    templates_open: bool,
    _subs: Vec<Subscription>,
}

impl EventEmitter<PropertiesEvent> for PropertiesDialog {}

impl Focusable for PropertiesDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PropertiesDialog {
    /// For the document `text`; `has_custom` offers its own template.
    pub fn new(text: &str, has_custom: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let props = read_properties(text);
        let get = |k: &str| {
            props
                .iter()
                .find(|(key, _)| key == k)
                .map_or("", |(_, v)| v.as_str())
                .to_string()
        };
        let mut subs = Vec::new();
        let fields: Vec<(&'static str, Entity<TextField>)> = SHOWABLE
            .iter()
            .map(|&(k, _, placeholder, _)| {
                let value = get(k);
                let f = cx.new(|cx| {
                    let f = TextField::new(placeholder, cx);
                    // The abstract's box takes several lines, like the original's text area.
                    let mut f = if k == "abstract" {
                        f.multiline(true)
                    } else {
                        f
                    };
                    f.set_text(&value, cx);
                    f
                });
                subs.push(cx.subscribe(&f, |this, _, e: &TextFieldEvent, cx| match e {
                    TextFieldEvent::Submit { .. } => this.done(cx),
                    TextFieldEvent::Cancel => cx.emit(PropertiesEvent::Close),
                    _ => {}
                }));
                (k, f)
            })
            .collect();
        let names: Vec<String> = get("hide")
            .split(',')
            .map(|k| k.trim().to_lowercase())
            .filter(|k| !k.is_empty())
            .collect();
        let hidden = SHOWABLE
            .iter()
            .map(|s| s.0)
            .filter(|k| names.iter().any(|n| n == k))
            .collect();
        let other_hidden = names
            .into_iter()
            .filter(|n| !SHOWABLE.iter().any(|s| s.0 == n))
            .collect();
        fields[0].1.focus_handle(cx).focus(window, cx);
        let mut template = get("template");
        if template.is_empty() {
            template = templates::DEFAULT.into();
        }
        let mut list = templates::list();
        if has_custom {
            let mut own = Template::default();
            own.id = templates::CUSTOM_ID.into();
            own.name = "Custom (this document's own)".into();
            list.insert(0, own);
        }
        Self {
            focus: cx.focus_handle(),
            fields,
            hidden,
            other_hidden,
            template,
            templates: list,
            templates_open: false,
            _subs: subs,
        }
    }

    fn toggle(&mut self, k: &'static str, cx: &mut Context<Self>) {
        match self.hidden.iter().position(|h| *h == k) {
            Some(i) => {
                self.hidden.remove(i);
            }
            None => self.hidden.push(k),
        }
        cx.notify();
    }

    fn done(&mut self, cx: &mut Context<Self>) {
        let mut out: Vec<(String, String)> = self
            .fields
            .iter()
            .map(|(k, f)| (k.to_string(), f.read(cx).text().to_string()))
            .collect();
        let template = if self.template == templates::DEFAULT {
            String::new()
        } else {
            self.template.clone()
        };
        out.push(("template".into(), template));
        let hide: Vec<String> = SHOWABLE
            .iter()
            .filter(|s| self.hidden.contains(&s.0))
            .map(|s| s.0.to_string())
            .chain(self.other_hidden.iter().cloned())
            .collect();
        out.push(("hide".into(), hide.join(", ")));
        cx.emit(PropertiesEvent::Done(out));
    }
}

impl Render for PropertiesDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let mut form = div().flex().flex_col().gap(px(8.));
        for (i, &(k, label, _, hint)) in SHOWABLE.iter().enumerate() {
            let hidden = self.hidden.contains(&k);
            let field = self.fields[i].1.clone();
            form = form.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .when(hidden, |d| d.opacity(0.55))
                    .child(label)
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex_1()
                                    .map(|d| {
                                        if k == "abstract" {
                                            d.py(px(5.)).items_start()
                                        } else {
                                            d.h(px(28.)).items_center()
                                        }
                                    })
                                    .px(px(8.))
                                    .flex()
                                    .gap(px(6.))
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(t.border)
                                    .bg(t.field)
                                    .child(div().flex_1().child(field))
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("eye-{k}")))
                                            .cursor_pointer()
                                            .child(
                                                icon(if hidden { "eye-off" } else { "eye" })
                                                    .size(px(14.))
                                                    .text_color(t.muted),
                                            )
                                            .tooltip(tooltip(if hidden {
                                                "Hidden: click to show it in the document"
                                            } else {
                                                "Shown: click to hide it in the document"
                                            }))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.toggle(k, cx)
                                            })),
                                    ),
                            )
                            .when(k == "date", |d| {
                                let f = self.fields[i].1.clone();
                                d.child(
                                    btn("date-today", "Today", false)
                                        .tooltip(tooltip("Today: always show the current date"))
                                        .on_click(move |_, _, cx| {
                                            f.update(cx, |f, cx| f.set_text("today", cx))
                                        }),
                                )
                            }),
                    )
                    .when(!hint.is_empty(), |d| {
                        d.child(div().text_size(px(12.)).text_color(t.muted).child(hint))
                    }),
            );
        }
        let current = self
            .templates
            .iter()
            .find(|tp| tp.id == self.template)
            .map_or(self.template.clone(), |tp| tp.name.clone());
        form = form.child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child("Template")
                .child(
                    div()
                        .id("props-template")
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
                        .child(current)
                        .child(icon("chevron-down"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.templates_open = !this.templates_open;
                            cx.notify();
                        })),
                )
                .when(self.templates_open, |d| {
                    d.child(
                        div()
                            .id("props-template-list")
                            .max_h(px(200.))
                            .overflow_y_scroll()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(t.border)
                            .children(self.templates.iter().map(|tp| {
                                let id = tp.id.clone();
                                div()
                                    .id(SharedString::from(format!("props-tpl-{id}")))
                                    .px(px(8.))
                                    .py(px(3.))
                                    .cursor_pointer()
                                    .when(tp.id == self.template, |d| d.bg(t.active))
                                    .hover(|s| s.bg(t.hover))
                                    .child(tp.name.clone())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.template = id.clone();
                                        this.templates_open = false;
                                        cx.notify();
                                    }))
                            })),
                    )
                }),
        );
        modal(
            "properties",
            "Document Properties",
            cx.listener(|_, _: &(), _, cx| cx.emit(PropertiesEvent::Close)),
            div()
                .w(px(520.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .font_family(UI_FONT)
                .child(
                    div()
                        .id("props-form")
                        .max_h(px(560.))
                        .overflow_y_scroll()
                        .child(form),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            btn("props-cancel", "Cancel", false)
                                .tooltip(tooltip("Cancel (Esc)"))
                                .on_click(
                                    cx.listener(|_, _, _, cx| cx.emit(PropertiesEvent::Close)),
                                ),
                        )
                        .child(
                            btn("props-done", "Done", true)
                                .tooltip(tooltip("Done (⌘↩)"))
                                .on_click(cx.listener(|this, _, _, cx| this.done(cx))),
                        ),
                ),
        )
        .on_submit(cx.listener(|this, _: &(), _, cx| this.done(cx)))
    }
}

// --- Front matter ---------------------------------------------------------------------------

/// The front matter's lines and the byte range of its block (`---` to `---` or `...`, and the
/// line break after); None when the text has none.
fn front_matter(text: &str) -> Option<(Vec<&str>, usize)> {
    let rest = text.strip_prefix("---\n")?;
    let mut lines = Vec::new();
    let mut at = 4;
    for line in rest.split_inclusive('\n') {
        at += line.len();
        let l = line.trim_end_matches('\n').trim_end_matches('\r');
        if l.trim() == "---" || l.trim() == "..." {
            return Some((lines, at));
        }
        lines.push(l);
    }
    None
}

fn key_of(line: &str) -> Option<String> {
    let (k, _) = line.split_once(':')?;
    let k = k.trim();
    (!k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphabetic() || c == '_' || c == '-'))
    .then(|| k.to_lowercase())
}

/// A front matter value as read: one in quotes loses them (double quotes take their escapes).
fn unquote(v: &str) -> String {
    let b = v.as_bytes();
    if b.len() < 2
        || !((b[0] == b'"' && b[b.len() - 1] == b'"') || (b[0] == b'\'' && b[b.len() - 1] == b'\''))
    {
        return v.to_string();
    }
    let inner = &v[1..v.len() - 1];
    if b[0] == b'\'' {
        return inner.replace("''", "'");
    }
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(c) => out.push(c),
            None => {}
        }
    }
    out
}

/// A value as front matter writes it: quoted when YAML would read it otherwise.
fn quote(v: &str) -> String {
    let needs = v.starts_with(|c: char| " \"'[{>|*&!%@`#-".contains(c))
        || v.contains(": ")
        || v.ends_with(' ')
        || v.contains('#')
        || v.chars().any(char::is_control);
    if !needs {
        return v.to_string();
    }
    let mut out = String::from("\"");
    for c in v.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\x{:02X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The front matter's properties as written (`date: today` stays "today"), by key.
pub fn read_properties(text: &str) -> Vec<(String, String)> {
    let Some((lines, _)) = front_matter(text) else {
        return Vec::new();
    };
    lines
        .iter()
        .filter_map(|l| Some((key_of(l)?, unquote(l.split_once(':')?.1.trim()))))
        .collect()
}

/// `text` with its front matter's properties set: each key's line replaced, added, or removed
/// when its value is "" (on one line, quoted as needed). Other lines stay; a front matter left
/// empty goes.
pub fn set_properties(text: &str, props: &[(String, String)]) -> String {
    let (lines, end) = front_matter(text).unwrap_or_default();
    let body = &text[end..];
    let value = |v: &str| v.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: Vec<String> = Vec::new();
    for line in &lines {
        match key_of(line).and_then(|k| props.iter().find(|(p, _)| *p == k)) {
            Some((k, v)) if !value(v).is_empty() => out.push(format!("{k}: {}", quote(&value(v)))),
            Some(_) => {}
            None => out.push(line.to_string()),
        }
    }
    for (k, v) in props {
        if !value(v).is_empty() && !lines.iter().any(|l| key_of(l).as_deref() == Some(k)) {
            out.push(format!("{k}: {}", quote(&value(v))));
        }
    }
    if out.iter().all(|l| l.trim().is_empty()) {
        return if end > 0 {
            body.strip_prefix('\n').unwrap_or(body).to_string()
        } else {
            text.to_string()
        };
    }
    // A blank line between the properties and a new block's text.
    let gap = if end == 0 && !body.is_empty() && !body.starts_with('\n') {
        "\n"
    } else {
        ""
    };
    format!("---\n{}\n---\n{gap}{body}", out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(kv: &[(&str, &str)]) -> Vec<(String, String)> {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn templates_properties_set_add_and_remove() {
        let text = "---\ntitle: Old\nauthor: Ann\nzotero: x\n---\n\nBody\n";
        let got = set_properties(
            text,
            &props(&[
                ("title", "New: a story"),
                ("author", ""),
                ("hide", "date, title"),
            ]),
        );
        assert_eq!(
            got,
            "---\ntitle: \"New: a story\"\nzotero: x\nhide: date, title\n---\n\nBody\n"
        );
        assert_eq!(
            read_properties(&got)[0],
            ("title".into(), "New: a story".into())
        );
        assert_eq!(
            set_properties("Body\n", &props(&[("title", "T")])),
            "---\ntitle: T\n---\n\nBody\n"
        );
        assert_eq!(
            set_properties("---\ntitle: T\n---\n\nBody\n", &props(&[("title", "")])),
            "Body\n"
        );
        assert_eq!(
            set_properties("Body\n", &props(&[("title", "  ")])),
            "Body\n"
        );
    }

    #[test]
    fn templates_properties_read_as_written() {
        let text = "---\ndate: today\nsubtitle: \"Say \\\"hi\\\"\"\nhide: Title\n---\nBody";
        let p = read_properties(text);
        assert!(p.contains(&("date".into(), "today".into())));
        assert!(p.contains(&("subtitle".into(), "Say \"hi\"".into())));
        assert_eq!(quote("#1 \"best\""), "\"#1 \\\"best\\\"\"");
        assert!(read_properties("no front matter").is_empty());
    }
}
