//! The outline pane: the document's headings, folded to a depth (remembered), the current
//! section highlighted; keyboard focus (⌥⌘O) with j/k; right-click changes a heading's level.

use gpui::{
    App, Context, Focusable, KeyBinding, MouseButton, MouseDownEvent, Pixels, Point, Window, actions,
    deferred, div, prelude::*, px,
};
use theme::{UI_FONT, theme};

use super::{BlockStyle, Workspace, line_start, menu, thousands};
use crate::ui::{ribbon_button, tooltip};

actions!(
    outline,
    [
        FocusOutline,
        FoldOutline,
        UnfoldOutline,
        OutlineNext,
        OutlinePrevious,
        OutlineNextTop,
        OutlinePreviousTop,
        OutlineFewer,
        OutlineMore,
        OutlineOpen,
        OutlineExit,
    ]
);

pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("alt-cmd-o", FocusOutline, Some("Workspace")),
        KeyBinding::new("alt-cmd-[", FoldOutline, Some("Workspace")),
        KeyBinding::new("alt-cmd-]", UnfoldOutline, Some("Workspace")),
    ]);
    let c = Some("Outline");
    cx.bind_keys([
        KeyBinding::new("j", OutlineNext, c),
        KeyBinding::new("down", OutlineNext, c),
        KeyBinding::new("k", OutlinePrevious, c),
        KeyBinding::new("up", OutlinePrevious, c),
        KeyBinding::new("cmd-shift-]", OutlineNextTop, c),
        KeyBinding::new("cmd-shift-[", OutlinePreviousTop, c),
        KeyBinding::new("left", OutlineFewer, c),
        KeyBinding::new("right", OutlineMore, c),
        KeyBinding::new("enter", OutlineOpen, c),
        KeyBinding::new("escape", OutlineExit, c),
    ]);
}

/// The outline's state beside the window's.
pub(super) struct OutlineState {
    pub focus: gpui::FocusHandle,
    /// Headings deeper than this are folded away.
    pub depth: u8,
    /// The heading picked with the keyboard while the outline has focus.
    pub picked: Option<usize>,
    /// Right-click menu: (heading, where).
    pub menu: Option<(usize, Point<Pixels>)>,
}

impl OutlineState {
    pub fn new(cx: &mut App) -> Self {
        Self {
            focus: cx.focus_handle(),
            depth: crate::settings::global().outline_depth.unwrap_or(6).clamp(1, 6),
            picked: None,
            menu: None,
        }
    }
}

impl Workspace {
    /// The headings shown (not folded away): indices into the preview's outline.
    fn shown_headings(&self, cx: &App) -> Vec<usize> {
        let depth = self.outline.depth;
        self.preview
            .read(cx)
            .outline
            .iter()
            .enumerate()
            .filter(|(_, h)| h.level <= depth)
            .map(|(i, _)| i)
            .collect()
    }

    /// The heading whose section holds the cursor.
    fn current_heading(&self, cx: &App) -> Option<usize> {
        let line = self.editor.read(cx).cursor_line() as u32 + 1;
        self.preview.read(cx).outline.iter().rposition(|h| h.line <= line)
    }

    /// Folds (`-1`) or unfolds (`+1`) a heading level; remembered for every document.
    pub(super) fn fold_outline(&mut self, delta: i8, cx: &mut Context<Self>) {
        self.outline.depth = (self.outline.depth as i8 + delta).clamp(1, 6) as u8;
        let mut g = crate::settings::global();
        g.outline_depth = Some(self.outline.depth);
        if let Some(f) = crate::settings::global_file()
            && let Err(e) = crate::settings::write(&f, &g)
        {
            self.flash(format!("Couldn't remember the outline's depth: {e}"), cx);
        }
        cx.notify();
    }

    pub(super) fn focus_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_outline = true;
        self.outline.picked = self.current_heading(cx).or(Some(0));
        self.outline.focus.focus(window, cx);
        cx.notify();
    }

    /// Moves the keyboard pick among the shown headings: `step` of them, or to the next/previous
    /// top-level one (`top`).
    fn pick(&mut self, step: isize, top: bool, cx: &mut Context<Self>) {
        let shown = self.shown_headings(cx);
        if shown.is_empty() {
            return;
        }
        let at = self
            .outline
            .picked
            .and_then(|p| shown.iter().position(|&i| i == p))
            .unwrap_or(0) as isize;
        let next = if top {
            let outline = &self.preview.read(cx).outline;
            let top_level = shown.iter().map(|&i| outline[i].level).min().unwrap_or(1);
            let mut i = at + step;
            while (0..shown.len() as isize).contains(&i) && outline[shown[i as usize]].level != top_level {
                i += step;
            }
            i.clamp(0, shown.len() as isize - 1)
        } else {
            (at + step).clamp(0, shown.len() as isize - 1)
        };
        self.outline.picked = Some(shown[next as usize]);
        cx.notify();
    }

    /// Goes to heading `ix` and says how many words its section has.
    fn open_heading(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let outline = &self.preview.read(cx).outline;
        let Some(h) = outline.get(ix) else { return };
        let (line, level, title) = (h.line.saturating_sub(1) as usize, h.level, h.title.clone());
        let end = outline[ix + 1..]
            .iter()
            .find(|n| n.level <= level)
            .map(|n| n.line.saturating_sub(1) as usize);
        let text = self.editor.read(cx).text();
        let (from, to) = (line_start(text, line), end.map_or(text.len(), |e| line_start(text, e)));
        let words = render::word_count(&text[from..to]);
        self.outline.picked = None;
        self.goto_line(line, window, cx);
        self.flash(format!("{title}: {} {}", thousands(words), if words == 1 { "word" } else { "words" }), cx);
    }

    /// Right-click → Heading 1–4 / Text: changes heading `ix`'s level.
    fn set_heading_style(&mut self, ix: usize, style: BlockStyle, cx: &mut Context<Self>) {
        self.outline.menu = None;
        let Some(line) = self.preview.read(cx).outline.get(ix).map(|h| h.line.saturating_sub(1) as usize) else {
            return;
        };
        let at = line_start(self.editor.read(cx).text(), line);
        self.edit(cx, |e, cx| {
            let sel = e.selection();
            e.select_range(at..at, cx);
            e.set_block_style(style, cx);
            e.select_range(sel, cx);
        });
    }

    pub(super) fn render_outline(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let current = self.current_heading(cx);
        let picked = self.outline.picked;
        let focused = self.outline.focus.contains_focused(window, cx);
        let preview = self.preview.read(cx);
        let rows: Vec<_> = self
            .shown_headings(cx)
            .into_iter()
            .map(|ix| (ix, preview.outline[ix].level, preview.outline[ix].title.clone()))
            .collect();
        let depth = self.outline.depth;
        div()
            .id("outline")
            .key_context("Outline")
            .track_focus(&self.outline.focus)
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(250.))
            .h_full()
            .bg(t.surface)
            .border_r_1()
            .border_color(t.border_strong)
            .font_family(UI_FONT)
            .on_action(cx.listener(|this, _: &OutlineNext, _, cx| this.pick(1, false, cx)))
            .on_action(cx.listener(|this, _: &OutlinePrevious, _, cx| this.pick(-1, false, cx)))
            .on_action(cx.listener(|this, _: &OutlineNextTop, _, cx| this.pick(1, true, cx)))
            .on_action(cx.listener(|this, _: &OutlinePreviousTop, _, cx| this.pick(-1, true, cx)))
            .on_action(cx.listener(|this, _: &OutlineFewer, _, cx| this.fold_outline(-1, cx)))
            .on_action(cx.listener(|this, _: &OutlineMore, _, cx| this.fold_outline(1, cx)))
            .on_action(cx.listener(|this, _: &OutlineOpen, w, cx| {
                if let Some(ix) = this.outline.picked {
                    this.open_heading(ix, w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OutlineExit, w, cx| {
                this.outline.picked = None;
                this.editor.focus_handle(cx).focus(w, cx);
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(32.))
                    .px(px(12.))
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.accent)
                            .child("Outline"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .child(
                                ribbon_button(
                                    "outline-fold",
                                    "chevron-up",
                                    &format!("Fold a heading level (⌥⌘[): showing {depth}"),
                                    false,
                                    cx.listener(|this, _, _, cx| this.fold_outline(-1, cx)),
                                )
                                .when(depth == 1, |d| d.opacity(0.4)),
                            )
                            .child(
                                ribbon_button(
                                    "outline-unfold",
                                    "chevron-down",
                                    &format!("Unfold a heading level (⌥⌘]): showing {depth}"),
                                    false,
                                    cx.listener(|this, _, _, cx| this.fold_outline(1, cx)),
                                )
                                .when(depth == 6, |d| d.opacity(0.4)),
                            )
                            .child(ribbon_button(
                                "close-outline",
                                "panel-left-close",
                                "Hide the outline (⇧⌘B)",
                                false,
                                cx.listener(|this, _, _, cx| this.toggle_outline(cx)),
                            )),
                    ),
            )
            .child(
                div()
                    .id("outline-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .py(px(8.))
                    .px(px(4.))
                    .children(rows.into_iter().map(|(ix, level, title)| {
                        let on = Some(ix) == current;
                        let is_picked = focused && Some(ix) == picked;
                        div()
                            .id(("outline", ix))
                            .px(px(7.))
                            .pl(px(7. + 14. * (level.saturating_sub(1)) as f32))
                            .py(px(4.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(if is_picked { t.focus } else { gpui::transparent_black() })
                            .text_size(px(13.5))
                            .font_weight(if level == 1 {
                                gpui::FontWeight::MEDIUM
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if on { t.roast } else { t.ink })
                            .when(on, |d| d.bg(t.active))
                            .hover(|d| d.bg(t.hover))
                            .cursor_pointer()
                            .truncate()
                            .child(title)
                            .tooltip(tooltip("Go to this heading; right-click to change its level"))
                            .on_click(cx.listener(move |this, _, window, cx| this.open_heading(ix, window, cx)))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                    this.outline.menu = Some((ix, e.position));
                                    cx.notify();
                                }),
                            )
                    })),
            )
            .when_some(self.outline.menu, |d, (ix, at)| {
                let item = |id: &'static str, label: &'static str, style: BlockStyle| {
                    div()
                        .id(id)
                        .px(px(10.))
                        .py(px(5.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|d| d.bg(t.hover))
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| this.set_heading_style(ix, style, cx)))
                };
                d.child(deferred(
                    gpui::anchored().position(at).child(
                        menu()
                            .w(px(150.))
                            .text_size(px(13.))
                            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                this.outline.menu = None;
                                cx.notify();
                            }))
                            .child(item("lvl-1", "Heading 1", BlockStyle::Heading(1)))
                            .child(item("lvl-2", "Heading 2", BlockStyle::Heading(2)))
                            .child(item("lvl-3", "Heading 3", BlockStyle::Heading(3)))
                            .child(item("lvl-4", "Heading 4", BlockStyle::Heading(4)))
                            .child(item("lvl-0", "Text", BlockStyle::Normal)),
                    ),
                ))
            })
    }
}
