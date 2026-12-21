//! Cross-reference: every figure, table and labelled equation with its current number, to
//! refer to at the cursor (or to point a reference at instead, or unlink it).

use std::ops::Range;

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseMoveEvent, Pixels,
    Point, ScrollHandle, Window, div, prelude::*, px,
};
use render::items::{self, Item, Kind, RefAt};
use render::notes::plain;
use theme::{MONO_FONT, UI_FONT, theme};

use super::{DialogEvent, apply, btn, disabled, footer, icon_btn, seg, segs};
use crate::ui::{icon, modal, tooltip};

pub struct CrossRefDialog {
    focus: FocusHandle,
    markdown: String,
    /// The selection a new reference replaces.
    selection: Range<usize>,
    /// The reference being changed, and what it reads as now ("" when broken).
    at: Option<(RefAt, String)>,
    items: Vec<Item>,
    kind: Option<Kind>,
    picked: usize,
    scroll: ScrollHandle,
    /// Where the pointer last moved: a list scrolling under a resting pointer doesn't pick.
    pointer: Point<Pixels>,
}

impl EventEmitter<DialogEvent> for CrossRefDialog {}

impl Focusable for CrossRefDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl CrossRefDialog {
    /// With `at` (a reference in `markdown`), changes that reference instead of inserting one
    /// in place of `selection`.
    pub fn new(
        markdown: String,
        selection: Range<usize>,
        at: Option<RefAt>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let scan = items::scan(&markdown);
        let at = at.map(|r| {
            let text = scan.ref_text(&r.label);
            (r, text)
        });
        let picked = at
            .as_ref()
            .and_then(|(r, _)| scan.items.iter().position(|x| x.label == r.label))
            .unwrap_or(0);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(picked);
        Self {
            focus,
            markdown,
            selection,
            at,
            items: scan.items,
            kind: None,
            picked,
            scroll,
            pointer: Point::default(),
        }
    }

    fn list(&self) -> Vec<&Item> {
        self.items
            .iter()
            .filter(|x| self.kind.is_none_or(|k| x.kind == k))
            .collect()
    }

    fn insert(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(item) = self.list().get(i).map(|x| (*x).clone()) else {
            return;
        };
        let (range, changing) = match &self.at {
            Some((r, _)) => (r.range.clone(), true),
            None => (self.selection.clone(), false),
        };
        let (new, cursor) = items::insert_cross_ref(&self.markdown, &item, range, changing);
        cx.emit(apply(&self.markdown, &new, Some(cursor)));
        cx.emit(DialogEvent::Close);
    }

    /// The reference becomes the plain text it reads as; a broken one goes.
    fn unlink(&mut self, cx: &mut Context<Self>) {
        if let Some((r, text)) = &self.at {
            cx.emit(DialogEvent::Apply {
                range: r.range.clone(),
                text: text.clone(),
                cursor: Some(r.range.start + text.len()),
            });
        }
        cx.emit(DialogEvent::Close);
    }

    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let n = self.list().len();
        match e.keystroke.key.as_str() {
            "down" => self.picked = (self.picked + 1).min(n.saturating_sub(1)),
            "up" => self.picked = self.picked.saturating_sub(1),
            _ => return,
        }
        self.scroll.scroll_to_item(self.picked);
        cx.notify();
    }
}

impl Render for CrossRefDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let kinds: [(Option<Kind>, &str); 4] = [
            (None, "Everything"),
            (Some(Kind::Figure), "Figures"),
            (Some(Kind::Table), "Tables"),
            (Some(Kind::Equation), "Equations"),
        ];
        let current = self.at.as_ref().map(|(r, _)| r.label.clone());
        let list = self.list();
        let empty = list.is_empty();
        let rows = list.iter().enumerate().map(|(i, x)| {
            let is_current = current.as_deref() == Some(x.label.as_str());
            let name = format!("{} {}", x.kind.name(), x.number);
            div()
                .id(("xref-row", i))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(8.))
                .cursor_pointer()
                // The current target keeps an accent outline while the pointer picks others.
                .border_1()
                .border_color(if is_current {
                    t.accent
                } else {
                    gpui::transparent_black()
                })
                .when(is_current, |d| d.bg(t.accent.opacity(0.1)))
                .when(i == self.picked, |d| d.bg(t.active))
                .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                    let moved = std::mem::replace(&mut this.pointer, e.position) != e.position;
                    if moved && this.picked != i {
                        this.picked = i;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| this.insert(i, cx)))
                .tooltip(tooltip(format!("Refer to {name} (↩)")))
                .child(icon(match x.kind {
                    Kind::Figure => "image",
                    Kind::Table => "table",
                    Kind::Equation => "sigma",
                }))
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(name))
                .child(match x.kind {
                    Kind::Equation => div()
                        .flex_1()
                        .truncate()
                        .font_family(MONO_FONT)
                        .text_size(px(12.))
                        .child(x.caption.clone()),
                    _ => {
                        let cap = plain(&x.caption);
                        div()
                            .flex_1()
                            .truncate()
                            .text_color(t.muted)
                            .child(if cap.is_empty() {
                                "No caption".into()
                            } else {
                                cap
                            })
                    }
                })
                .when(!x.label.is_empty(), |d| {
                    d.child(
                        div()
                            .font_family(MONO_FONT)
                            .text_size(px(11.5))
                            .text_color(t.muted)
                            .child(format!("@{}", x.label)),
                    )
                })
                .when(is_current, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .text_size(px(11.))
                            .text_color(t.accent)
                            .child(icon("check").size(px(12.)))
                            .child("Current"),
                    )
                })
        });
        let hint = match &self.at {
            Some((_, text)) if !text.is_empty() => format!(
                "Pick what this reference points to. Unlink leaves the words “{text}” as plain text, which won't keep up when things move."
            ),
            Some(_) => "Pick what this reference points to. It points to nothing, so Remove takes it out.".into(),
            None => "The reference reads like “Figure 2” and keeps up when things move. You can also type @ in the text.".into(),
        };
        let changing = self.at.is_some();
        let unlink_label = match &self.at {
            Some((_, text)) if text.is_empty() => "Remove",
            _ => "Unlink",
        };
        modal(
            "xref-dialog",
            if changing { "Change cross-reference" } else { "Cross-reference" },
            cx.listener(|_, _: &(), _, cx| cx.emit(DialogEvent::Close)),
            div()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::key))
                .w(px(560.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .font_family(UI_FONT)
                .child(segs().children(kinds.into_iter().map(|(k, label)| {
                    seg(label, label, self.kind == k)
                        .tooltip(tooltip(format!("Show {}", label.to_lowercase())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.kind = k;
                            this.picked = 0;
                            cx.notify();
                        }))
                })))
                .map(|d| {
                    if empty {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .py(px(20.))
                                .text_color(t.muted)
                                .child(crate::ui::peanut().size(px(40.)))
                                .child("Nothing to refer to yet. Add a picture, a table or a labelled equation first."),
                        )
                    } else {
                        d.child(
                            div()
                                .id("xref-list")
                                .max_h(px(360.))
                                .overflow_y_scroll()
                                .track_scroll(&self.scroll)
                                .children(rows),
                        )
                    }
                })
                .child(div().text_size(px(12.)).text_color(t.muted).child(hint))
                .child(footer(
                    changing
                        .then(|| {
                            icon_btn("xref-unlink", "unlink", unlink_label)
                                .tooltip(tooltip(if unlink_label == "Unlink" {
                                    "Unlink: keep the text, drop the reference"
                                } else {
                                    "Remove the cross-reference"
                                }))
                                .on_click(cx.listener(|this, _, _, cx| this.unlink(cx)))
                                .into_any_element()
                        })
                        .into_iter()
                        .chain([
                            div().flex_1().into_any_element(),
                            btn("xref-cancel", "Cancel", false)
                                .tooltip(tooltip("Cancel (Esc)"))
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                                .into_any_element(),
                            disabled(btn("xref-ok", if changing { "Change" } else { "Insert" }, true), empty)
                                .tooltip(tooltip(if changing {
                                    "Change the cross-reference (↩)"
                                } else {
                                    "Insert the cross-reference (↩)"
                                }))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let i = this.picked;
                                    this.insert(i, cx)
                                }))
                                .into_any_element(),
                        ]),
                )),
        )
        .on_submit(cx.listener(|this, _: &(), _, cx| {
            let i = this.picked;
            this.insert(i, cx)
        }))
    }
}
