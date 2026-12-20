//! Link (⌘K): the address and text of a link made of the selection, or of the link at the
//! cursor, which it can also remove.

use gpui::{Context, Entity, EventEmitter, Focusable, Subscription, Window, div, prelude::*, px};
use render::notes::{LinkAt, link_markdown};
use theme::UI_FONT;

use super::{DialogEvent, btn, field, footer, icon_btn, input};
use crate::text_field::{TextField, TextFieldEvent};
use crate::ui::modal;

pub struct LinkDialog {
    at: LinkAt,
    address: Entity<TextField>,
    text: Entity<TextField>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<DialogEvent> for LinkDialog {}

impl LinkDialog {
    /// `at`: from `render::notes::link_at(markdown, selection)`.
    pub fn new(at: LinkAt, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let address = cx.new(|cx| {
            let mut f = TextField::new("https://example.com", cx);
            f.set_text(&at.url, cx);
            f.set_selection(0..at.url.len(), cx);
            f
        });
        let text = cx.new(|cx| {
            let mut f = TextField::new("Leave empty to show the address", cx);
            f.set_text(&at.text, cx);
            f
        });
        let on = |this: &mut Self,
                  _: Entity<TextField>,
                  e: &TextFieldEvent,
                  cx: &mut Context<Self>| match e {
            TextFieldEvent::Submit { .. } => this.submit(cx),
            TextFieldEvent::Cancel => cx.emit(DialogEvent::Close),
            _ => {}
        };
        let _subs = vec![cx.subscribe(&address, on), cx.subscribe(&text, on)];
        address.focus_handle(cx).focus(window, cx);
        Self {
            at,
            address,
            text,
            _subs,
        }
    }

    /// Puts `md` in place of the link (or selection), the cursor after it.
    fn write(&self, md: String, cx: &mut Context<Self>) {
        let cursor = Some(self.at.range.start + md.len());
        cx.emit(DialogEvent::Apply {
            range: self.at.range.clone(),
            text: md,
            cursor,
        });
        cx.emit(DialogEvent::Close);
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let address = self.address.read(cx).text().to_string();
        let text = self.text.read(cx).text().to_string();
        match link_markdown(&address, &text) {
            Some(md) => self.write(md, cx),
            None => cx.emit(DialogEvent::Close),
        }
    }
}

impl Render for LinkDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_link = self.at.is_link;
        modal(
            "link-dialog",
            "Link",
            cx.listener(|_, _: &(), _, cx| cx.emit(DialogEvent::Close)),
            div()
                .w(px(460.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .font_family(UI_FONT)
                .child(field("Address", input(&self.address), None))
                .child(field("Text to show", input(&self.text), None))
                .child(footer(
                    is_link
                        .then(|| {
                            icon_btn("link-remove", "unlink", "Remove Link")
                                .tooltip(crate::ui::tooltip("Remove Link: keep the text"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let text = this.at.text.clone();
                                    this.write(text, cx)
                                }))
                                .into_any_element()
                        })
                        .into_iter()
                        .chain([
                            div().flex_1().into_any_element(),
                            btn("link-cancel", "Cancel", false)
                                .tooltip(crate::ui::tooltip("Cancel (Esc)"))
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                                .into_any_element(),
                            btn("link-ok", if is_link { "Change" } else { "Insert" }, true)
                                .tooltip(crate::ui::tooltip(if is_link {
                                    "Change the link (↩)"
                                } else {
                                    "Insert the link (↩)"
                                }))
                                .on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                                .into_any_element(),
                        ]),
                )),
        )
        .on_submit(cx.listener(|this, _: &(), _, cx| this.submit(cx)))
    }
}
