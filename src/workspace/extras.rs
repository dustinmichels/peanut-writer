//! Cleanup (unused pictures and sources), Peanut and the kraft decoration, and the updater.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, Bounds, Context, Corners, Entity, IntoElement, MouseButton, PathBuilder,
    Subscription, Transformation, Window, canvas, deferred, div, point, prelude::*, px, radians,
    size,
};
use theme::theme;

use super::Workspace;
use crate::{
    cleanup::{CleanupDialog, CleanupEvent, CleanupTab},
    mascot::{
        ControllerEvent, DROP, KRAFT_SIZE, Peanut, PeanutController, PeanutEvent, kraft_texture,
    },
    ui::{group, icon, row, tooltip},
    updater::{self, Status},
};

/// Peanut, the Commands button he pokes, and the updater's state.
pub(super) struct Extras {
    peanut: Option<(Entity<Peanut>, Subscription)>,
    /// How crooked Peanut's poke left the Commands button, degrees.
    tilt: f32,
    /// The Commands button's left edge (window x) as last painted: where Peanut's strip ends.
    commands_x: Rc<Cell<f32>>,
    _updates: Option<Subscription>,
}

/// Peanut's stage and the gaps either side, kept clear of tabs (Ribbon.vue's PEANUT_ROOM).
const PEANUT_ROOM: f32 = 92.;
/// The tab row's side padding.
const TABS_PAD: f32 = 18.;

impl Extras {
    pub(super) fn new(cx: &mut Context<Workspace>) -> Self {
        Extras {
            peanut: None,
            tilt: 0.,
            commands_x: Rc::default(),
            _updates: updater::updater(cx).map(|u| cx.observe(&u, |_, _, cx| cx.notify())),
        }
    }
}

/// The kraft grain tiled over its parent (which must be `relative`); put it first so it lies
/// under the parent's other children.
pub(super) fn grain() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |b, _, window, cx| {
            let Some(tile) = kraft_texture(theme::is_dark()).use_render_image(window, cx) else {
                return;
            };
            let side = px(KRAFT_SIZE as f32);
            let mut y = b.origin.y;
            while y < b.bottom() {
                let mut x = b.origin.x;
                while x < b.right() {
                    let at = Bounds::new(point(x, y), size(side, side));
                    window
                        .paint_image(b, at, Corners::default(), tile.clone(), 0, false)
                        .ok();
                    x += side;
                }
                y += side;
            }
        },
    )
    .absolute()
    .size_full()
}

/// A ribbon tab's folder card (controls.css `.folder-tab`): a card leaning back, 9 px wider
/// than its tab each side, the open one cream and running on into the panel.
pub(super) fn folder_tab(on: bool) -> impl IntoElement {
    let t = theme();
    let (fill, edge) = if on {
        (t.surface, t.border_strong)
    } else {
        (t.tab_back, t.border)
    };
    let card = move |b: Bounds<gpui::Pixels>, stroke: bool| {
        let (l, r, top, bottom) = (b.left(), b.right(), b.top(), b.bottom());
        // perspective(70px) rotateX(18deg): the top edge recedes ~15% of the height, ~11% narrower.
        let inset = (r - l) * 0.055;
        let top = top + (bottom - top) * 0.15;
        let rad = px(8.);
        let mut pb = if stroke {
            PathBuilder::stroke(px(1.))
        } else {
            PathBuilder::fill()
        };
        pb.move_to(point(l, bottom));
        pb.line_to(point(l + inset, top + rad));
        pb.curve_to(point(l + inset + rad, top), point(l + inset, top));
        pb.line_to(point(r - inset - rad, top));
        pb.curve_to(point(r - inset, top + rad), point(r - inset, top));
        pb.line_to(point(r, bottom));
        if !stroke {
            pb.close();
        }
        pb.build().ok()
    };
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            if let Some(p) = card(b, false) {
                window.paint_path(p, fill);
            }
            if let Some(p) = card(b, true) {
                window.paint_path(p, edge);
            }
        },
    )
    .absolute()
    .top_0()
    .left(px(-9.))
    .right(px(-9.))
    .bottom(px(if on { -1. } else { 0. }))
}

impl Workspace {
    // ── Peanut ──────────────────────────────────────────────────────────

    /// Shows, hides or calms Peanut as Settings say.
    pub(super) fn sync_peanut(&mut self, cx: &mut Context<Self>) {
        let s = crate::settings::effective(self.sidecar_md());
        match (&self.extras.peanut, s.peanut()) {
            (Some((p, _)), true) => p.update(cx, |p, cx| {
                p.set_busy(s.peanut_busy(), cx);
                p.set_flat(s.peanut_flat(), cx);
            }),
            (None, true) => {
                let (busy, flat) = (s.peanut_busy(), s.peanut_flat());
                let p = cx.new(|cx| Peanut::new(busy, flat, cx));
                let sub = cx.subscribe(&p, |this, _, e: &PeanutEvent, cx| match e {
                    PeanutEvent::PokeCommands { degrees } => {
                        this.extras.tilt = *degrees;
                        cx.notify();
                    }
                });
                self.extras.peanut = Some((p, sub));
            }
            (_, false) => {
                self.extras.peanut = None;
                self.extras.tilt = 0.;
            }
        }
        cx.notify();
    }

    /// How wide the tab row's tabs may get: up to Peanut's room left of the Commands button.
    pub(super) fn tab_room(&self) -> f32 {
        let cmd = self.extras.commands_x.get();
        if self.extras.peanut.is_some() && cmd > 0. {
            cmd - TABS_PAD - PEANUT_ROOM
        } else {
            self.width - 2. * TABS_PAD
        }
    }

    /// Peanut's strip of the tab row's ledge, from the last tab to under the Commands button;
    /// he's drawn over the title bar and the ribbon panel his legs dangle into.
    pub(super) fn peanut_strip(&self) -> Option<AnyElement> {
        let (p, _) = self.extras.peanut.as_ref()?;
        let right = (self.width - TABS_PAD - self.extras.commands_x.get()).max(0.);
        // Drawn over everything (his legs over the ribbon panel), except a dialog's backdrop:
        // keep this list in step with the overlays at the end of the workspace's render.
        let dimmed = self.start
            || self.palette.is_some()
            || self.recent.is_some()
            || self.help.is_some()
            || self.settings.is_some()
            || self.stats.is_some()
            || self
                .modal
                .as_ref()
                .is_some_and(|(v, _)| v.clone().downcast::<PeanutController>().is_err());
        let stage = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(-DROP))
            .child(p.clone());
        Some(
            div()
                .relative()
                .flex_1()
                .min_w(px(60.))
                .h_full()
                .mr(px(right))
                .map(|d| {
                    if dimmed {
                        d.child(stage)
                    } else {
                        d.child(deferred(stage).with_priority(1))
                    }
                })
                .into_any_element(),
        )
    }

    /// The title bar's Commands button, which Peanut pokes crooked; it also tells his strip
    /// where to end.
    pub(super) fn commands_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let x = self.extras.commands_x.clone();
        div()
            .id("palette")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(26.))
            .w(px(28.))
            .rounded(px(7.))
            .cursor_pointer()
            .hover(|s| s.bg(t.hover))
            .child(
                canvas(move |b, _, _| x.set(f32::from(b.origin.x)), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(
                icon("command").with_transformation(Transformation::rotate(radians(
                    self.extras.tilt.to_radians(),
                ))),
            )
            .tooltip(tooltip("Command Palette: search every command (⇧⌘P)"))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, w, cx| this.open_palette(w, cx)))
    }

    /// Peanut Controller (command palette): the handheld for ordering tricks.
    pub(super) fn open_peanut_controller(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((p, _)) = &self.extras.peanut else {
            self.flash(
                "Peanut is hidden: turn on Show Peanut in Settings (⌘,)".into(),
                cx,
            );
            return;
        };
        let p = p.clone();
        let view = cx.new(|cx| PeanutController::new(p, window, cx));
        let sub = cx.subscribe_in(
            &view,
            window,
            |this, _, e: &ControllerEvent, window, cx| match e {
                ControllerEvent::Close => this.close_modal(window, cx),
            },
        );
        self.set_modal(view, sub, cx);
    }

    // ── Cleanup ─────────────────────────────────────────────────────────

    pub(super) fn panel_cleanup(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .child(group(
                "Pictures",
                row().child(self.big(
                    "unused-pictures",
                    "image-off",
                    "Unused Pictures",
                    "Unused Pictures: find pictures in the images folder that nothing shows, to move them to the Trash",
                    false,
                    |w, win, cx| w.open_cleanup(CleanupTab::Pictures, win, cx),
                    cx,
                )),
            ))
            .child(group(
                "Citations",
                row().child(self.big(
                    "unused-sources",
                    "book-x",
                    "Unused Sources",
                    "Unused Sources: find references the document doesn't cite, to delete them",
                    false,
                    |w, win, cx| w.open_cleanup(CleanupTab::Sources, win, cx),
                    cx,
                )),
            ))
    }

    /// The Cleanup dialog on `tab`, for a saved document (it looks in the document's folder).
    pub(super) fn open_cleanup(
        &mut self,
        tab: CleanupTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(md) = self.path.clone() else {
            self.flash(
                "Save the document first: Cleanup looks in its folder".into(),
                cx,
            );
            return;
        };
        let text = self.editor.read(cx).text().to_string();
        let view = cx.new(|cx| CleanupDialog::new(md, &text, tab, window, cx));
        let sub = cx.subscribe_in(&view, window, |this, _, e: &CleanupEvent, window, cx| {
            if let CleanupEvent::Done {
                trashed,
                removed_keys,
            } = e
            {
                let (n, what) = if trashed.is_empty() {
                    (removed_keys.len(), "from the references")
                } else {
                    (trashed.len(), "to the Trash")
                };
                let noun = match (trashed.is_empty(), n == 1) {
                    (false, true) => "picture",
                    (false, false) => "pictures",
                    (true, true) => "source",
                    (true, false) => "sources",
                };
                let verb = if trashed.is_empty() {
                    "Deleted"
                } else {
                    "Moved"
                };
                this.flash(format!("{verb} {n} {noun} {what}"), cx);
                if !removed_keys.is_empty() {
                    this.typeset(window, cx);
                }
            }
            this.close_modal(window, cx);
        });
        self.set_modal(view, sub, cx);
    }

    // ── Updates ─────────────────────────────────────────────────────────

    /// The status bar's word from the updater: an offer (Update, or Download for a copy that
    /// can't replace itself), progress, Restart & Apply, or a check's result.
    pub(super) fn update_banner(&self, cx: &gpui::App) -> Option<AnyElement> {
        let t = theme();
        let link = |id: &'static str, label: &'static str, run: fn(&mut gpui::App)| {
            div()
                .id(id)
                .px(px(6.))
                .rounded(px(4.))
                .border_1()
                .border_color(t.border_strong)
                .cursor_pointer()
                .hover(|d| d.bg(t.hover))
                .child(label)
                .on_click(move |_, _, cx| run(cx))
        };
        let bar = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_color(t.accent_ink);
        let bar = match updater::status(cx) {
            Status::Idle => return None,
            Status::Checking => bar.child("Checking for updates…"),
            Status::UpToDate { current } => bar
                .child(format!("Peanut Writer {current} is the newest version"))
                .child(link("update-ok", "OK", updater::dismiss)),
            Status::Available(rel) => {
                let mut bar = bar
                    .child(format!("Peanut Writer {} is available", rel.version))
                    .child(link(
                        "update-notes",
                        "Release Notes",
                        updater::release_notes,
                    ))
                    .child(link("update-later", "Later", updater::dismiss));
                if let Some(why) = rel.cant_replace.clone() {
                    bar = bar.child(
                        link("update-go", "Download", updater::update).tooltip(tooltip(why)),
                    );
                } else {
                    bar = bar.child(link("update-go", "Update", updater::update));
                }
                bar
            }
            Status::Downloading(rel) => {
                bar.child(format!("Downloading Peanut Writer {}…", rel.version))
            }
            Status::Ready(rel) => bar
                .child(format!("Peanut Writer {} is ready", rel.version))
                .child(link(
                    "update-apply",
                    "Restart & Apply",
                    updater::restart_and_apply,
                )),
            Status::Failed(e) => bar.child(div().text_color(t.danger).child(e)).child(link(
                "update-ok",
                "OK",
                updater::dismiss,
            )),
        };
        Some(bar.into_any_element())
    }
}
