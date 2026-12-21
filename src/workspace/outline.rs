//! The outline pane: the document's headings, folded to a depth (remembered), the current
//! section highlighted; keyboard focus (⌥⌘O) with j/k; right-click changes a heading's level.

use gpui::{
    App, Context, Focusable, KeyBinding, MouseButton, MouseDownEvent, Pixels, Point, Window,
    actions, deferred, div, prelude::*, px,
};
use theme::{UI_FONT, theme};

use super::{BlockStyle, Workspace, line_start, menu};
use crate::ui::{icon, ribbon_button, tooltip};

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
        // macOS reports ⇧⌘] as cmd-} (shift folded into the character for non-letters).
        KeyBinding::new("cmd-}", OutlineNextTop, c),
        KeyBinding::new("cmd-{", OutlinePreviousTop, c),
        KeyBinding::new("left", OutlineFewer, c),
        KeyBinding::new("right", OutlineMore, c),
        KeyBinding::new("cmd-left", OutlineFewer, c),
        KeyBinding::new("cmd-right", OutlineMore, c),
        KeyBinding::new("enter", OutlineOpen, c),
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
            depth: crate::settings::global()
                .outline_depth
                .unwrap_or(6)
                .clamp(1, 6),
            picked: None,
            menu: None,
        }
    }
}

/// The document's top heading level, and how many levels there are from it down (0: no headings).
fn level_span(levels: impl Iterator<Item = u8> + Clone) -> (u8, u8) {
    match (levels.clone().min(), levels.max()) {
        (Some(top), Some(bottom)) => (top, bottom - top + 1),
        _ => (1, 0),
    }
}

/// How many hidden headings each shown one folds away, by outline index. Levels count from `top`;
/// `depth` of them show.
fn folded_counts(levels: &[u8], top: u8, depth: u8) -> Vec<usize> {
    let mut counts = vec![0; levels.len()];
    let mut last = None;
    for (i, &level) in levels.iter().enumerate() {
        if level - top < depth {
            last = Some(i);
        } else if let Some(l) = last {
            counts[l] += 1;
        }
    }
    counts
}

impl Workspace {
    fn outline_span(&self, cx: &App) -> (u8, u8) {
        level_span(self.preview.read(cx).outline.iter().map(|h| h.level))
    }

    /// The headings shown (not folded away): indices into the preview's outline.
    fn shown_headings(&self, cx: &App) -> Vec<usize> {
        let depth = self.outline.depth;
        let (top, _) = self.outline_span(cx);
        self.preview
            .read(cx)
            .outline
            .iter()
            .enumerate()
            .filter(|(_, h)| h.level - top < depth)
            .map(|(i, _)| i)
            .collect()
    }

    /// The heading picked in the focused outline, and the words in its section (its subsections'
    /// included), for the status bar.
    pub(super) fn picked_section_words(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<(String, usize)> {
        if !self.outline.focus.contains_focused(window, cx) {
            return None;
        }
        let ix = self.outline.picked?;
        let outline = &self.preview.read(cx).outline;
        let h = outline.get(ix)?;
        let line = h.line.saturating_sub(1) as usize;
        let end = outline[ix + 1..]
            .iter()
            .find(|n| n.level <= h.level)
            .map(|n| n.line.saturating_sub(1) as usize);
        let text = self.editor.read(cx).text();
        let (from, to) = (
            line_start(text, line),
            end.map_or(text.len(), |e| line_start(text, e)),
        );
        Some((h.title.clone(), render::word_count(&text[from..to])))
    }

    /// The heading whose section holds the cursor.
    fn current_heading(&self, cx: &App) -> Option<usize> {
        let line = self.editor.read(cx).cursor_line() as u32 + 1;
        self.preview
            .read(cx)
            .outline
            .iter()
            .rposition(|h| h.line <= line)
    }

    /// Folds (`-1`) or unfolds (`+1`) a heading level, never past the top one.
    pub(super) fn fold_outline(&mut self, delta: i8, cx: &mut Context<Self>) {
        let (_, levels) = self.outline_span(cx);
        self.set_outline_depth(self.outline.depth.min(levels) as i8 + delta, cx);
    }

    /// Shows the top `depth` levels of headings; remembered for every document. Every level is
    /// stored as 6, so deeper headings added later show too.
    fn set_outline_depth(&mut self, depth: i8, cx: &mut Context<Self>) {
        let (_, levels) = self.outline_span(cx);
        let depth = depth.max(1);
        self.outline.depth = if depth >= levels as i8 {
            6
        } else {
            depth as u8
        };
        if let Some(f) = crate::settings::global_file()
            && let Err(e) = crate::settings::write(&f, "outlineDepth", Some(self.outline.depth))
        {
            self.flash(format!("Couldn't remember the outline's depth: {e}"), cx);
        }
        cx.notify();
    }

    /// ⌥⌘O: focuses the outline, or from the outline goes back to the editor.
    pub(super) fn focus_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.outline.focus.is_focused(window) {
            self.editor.focus_handle(cx).focus(window, cx);
            cx.notify();
            return;
        }
        if !self.show_outline {
            self.toggle_outline(cx);
        }
        self.outline.picked = self.current_heading(cx).or(Some(0));
        self.outline.focus.focus(window, cx);
        cx.notify();
    }

    /// Moves the keyboard pick among the shown headings: `step` of them, or to the next/previous
    /// top-level one (`top`); the editor follows at once, the outline keeps the keyboard.
    fn pick(&mut self, step: isize, top: bool, window: &mut Window, cx: &mut Context<Self>) {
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
            while (0..shown.len() as isize).contains(&i)
                && outline[shown[i as usize]].level != top_level
            {
                i += step;
            }
            i.clamp(0, shown.len() as isize - 1)
        } else {
            (at + step).clamp(0, shown.len() as isize - 1)
        };
        self.open_heading(shown[next as usize], window, cx);
    }

    /// The 0-based line of heading `ix`.
    fn heading_line(&self, ix: usize, cx: &App) -> Option<usize> {
        let h = self.preview.read(cx).outline.get(ix)?;
        Some(h.line.saturating_sub(1) as usize)
    }

    /// Shows heading `ix`; the outline keeps the keyboard with it picked, and the status bar
    /// counts its section's words.
    fn open_heading(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(line) = self.heading_line(ix, cx) else {
            return;
        };
        // Both panes show it: scrolling links again.
        self.sync_scroll = true;
        self.goto_line(line, window, cx);
        self.outline.picked = Some(ix);
        self.outline.focus.focus(window, cx);
        cx.notify();
    }

    /// Enter: edits below heading `ix` (the editor takes the keyboard).
    fn edit_heading(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(line) = self.heading_line(ix, cx) else {
            return;
        };
        self.outline.picked = None;
        self.goto_line(line + 1, window, cx);
        cx.notify();
    }

    /// Right-click → Heading 1–4 / Text: changes heading `ix`'s level.
    fn set_heading_style(&mut self, ix: usize, style: BlockStyle, cx: &mut Context<Self>) {
        self.outline.menu = None;
        let Some(line) = self
            .preview
            .read(cx)
            .outline
            .get(ix)
            .map(|h| h.line.saturating_sub(1) as usize)
        else {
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

    pub(super) fn render_outline(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = theme();
        let current = self.current_heading(cx);
        let picked = self.outline.picked;
        let focused = self.outline.focus.contains_focused(window, cx);
        let section = self.editor.read(cx).focused_lines();
        let preview = self.preview.read(cx);
        let rows: Vec<_> = self
            .shown_headings(cx)
            .into_iter()
            .map(|ix| {
                let h = &preview.outline[ix];
                let inside = section
                    .as_ref()
                    .map(|s| s.contains(&(h.line.saturating_sub(1) as usize)));
                (ix, h.level, h.title.clone(), inside)
            })
            .collect();
        let has_rows = !rows.is_empty();
        let focusing = section.is_some();
        let all_levels: Vec<u8> = preview.outline.iter().map(|h| h.level).collect();
        let (top, levels) = level_span(all_levels.iter().copied());
        let depth = self.outline.depth.min(levels);
        let folded = folded_counts(&all_levels, top, depth);
        // Focused with no heading lit (above the first one): a ring, so the focus still shows.
        let lost = focused && !rows.iter().any(|r| Some(r.0) == picked.or(current));
        let kbd = |k: &'static str| {
            div()
                .px(px(3.))
                .rounded(px(3.))
                .border_1()
                .border_color(t.border_strong)
                .font_family(theme::MONO_FONT)
                .text_size(px(10.))
                .child(k)
        };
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
            .child(super::extras::grain())
            .on_action(cx.listener(|this, _: &OutlineNext, w, cx| this.pick(1, false, w, cx)))
            .on_action(cx.listener(|this, _: &OutlinePrevious, w, cx| this.pick(-1, false, w, cx)))
            .on_action(cx.listener(|this, _: &OutlineNextTop, w, cx| this.pick(1, true, w, cx)))
            .on_action(
                cx.listener(|this, _: &OutlinePreviousTop, w, cx| this.pick(-1, true, w, cx)),
            )
            .on_action(cx.listener(|this, _: &OutlineFewer, _, cx| this.fold_outline(-1, cx)))
            .on_action(cx.listener(|this, _: &OutlineMore, _, cx| this.fold_outline(1, cx)))
            .on_action(cx.listener(|this, _: &OutlineOpen, w, cx| {
                if let Some(ix) = this.outline.picked {
                    this.edit_heading(ix, w, cx);
                }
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
                            .gap(px(4.))
                            .when(levels > 1, |d| {
                                // The levels shown, as a segmented bar filled up to the depth.
                                d.child(
                                    div()
                                        .id("outline-levels")
                                        .flex()
                                        .rounded(px(5.))
                                        .border_1()
                                        .border_color(t.border)
                                        .overflow_hidden()
                                        .text_size(px(10.5))
                                        .tooltip(tooltip(
                                            "Heading levels shown: ⌘← fewer, ⌘→ more (⌥⌘[ / ⌥⌘])",
                                        ))
                                        .children((1..=levels).map(|k| {
                                            div()
                                                .id(("outline-level", k as usize))
                                                .h(px(18.))
                                                .px(px(4.))
                                                .flex()
                                                .items_center()
                                                .cursor_pointer()
                                                .text_color(if k <= depth {
                                                    t.roast
                                                } else {
                                                    t.muted
                                                })
                                                .when(k <= depth, |d| d.bg(t.active))
                                                .hover(|d| d.bg(t.hover))
                                                .child(format!("H{}", top + k - 1))
                                                .tooltip(tooltip(format!(
                                                    "Show headings down to H{}",
                                                    top + k - 1
                                                )))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.set_outline_depth(k as i8, cx)
                                                }))
                                        })),
                                )
                            })
                            .child(ribbon_button(
                                "close-outline",
                                "panel-left-close",
                                "Hide Outline (⇧⌘B)",
                                false,
                                cx.listener(|this, _, _, cx| this.toggle_outline(cx)),
                            )),
                    ),
            )
            .when(has_rows, |d| {
                d.child(
                    div()
                        .id("focus-pill")
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .mx(px(6.))
                        .mt(px(6.))
                        .px(px(8.))
                        .py(px(5.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(if focusing { t.focus } else { t.border })
                        .text_size(px(12.5))
                        .text_color(if focusing { t.roast } else { t.quote })
                        .when(focusing, |d| d.bg(t.active))
                        .cursor_pointer()
                        .hover(|d| d.bg(t.hover))
                        .child(icon("focus").size(px(14.)))
                        .child(div().flex_1().child("Focus on section"))
                        .child(div().text_color(t.muted).child("⇧⌘F"))
                        .tooltip(tooltip(
                            "Focus on Section: show only the section you're in (⇧⌘F)",
                        ))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_focus(cx))),
                )
            })
            .child({
                // Focused on a section, its headings are boxed and the others faded.
                let (mut before, mut inside, mut after) = (Vec::new(), Vec::new(), Vec::new());
                for (ix, level, title, in_section) in rows {
                    let on = Some(ix) == current;
                    let is_picked = focused && Some(ix) == picked;
                    let hidden = folded[ix];
                    let row =
                        div()
                            .id(("outline", ix))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .px(px(7.))
                            .pl(px(7. + 14. * (level - top) as f32))
                            .py(px(4.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(if is_picked {
                                t.focus
                            } else {
                                gpui::transparent_black()
                            })
                            .text_size(px(13.5))
                            .font_weight(if level == top {
                                gpui::FontWeight::MEDIUM
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if on { t.roast } else { t.ink })
                            .when(on, |d| d.bg(t.active))
                            .hover(|d| d.bg(t.hover))
                            .cursor_pointer()
                            .child(div().flex_1().min_w_0().truncate().child(title))
                            .when(hidden > 0, |d| {
                                d.child(
                                    div()
                                        .id(("outline-folded", ix))
                                        .flex_none()
                                        .px(px(5.))
                                        .rounded_full()
                                        .bg(t.hover)
                                        .text_size(px(10.5))
                                        .text_color(t.muted)
                                        .child(hidden.to_string())
                                        .tooltip(tooltip(format!(
                                            "{hidden} heading{} folded inside",
                                            if hidden > 1 { "s" } else { "" }
                                        ))),
                                )
                            })
                            .tooltip(tooltip(
                                "Go to this heading; right-click to change its level",
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_heading(ix, window, cx)
                            }))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                    this.outline.menu = Some((ix, e.position));
                                    cx.notify();
                                }),
                            );
                    match in_section {
                        Some(true) => inside.push(row),
                        Some(false) => before.push(row.opacity(0.4)),
                        None => before.push(row),
                    }
                    if in_section == Some(false) && !inside.is_empty() {
                        after.push(before.pop().expect("just pushed"));
                    }
                }
                div()
                    .id("outline-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .py(px(8.))
                    .px(px(4.))
                    .when(!has_rows, |d| {
                        d.child(
                            div()
                                .px(px(8.))
                                .text_size(px(12.5))
                                .text_color(t.muted)
                                .child("Headings show up here. Start a line with # to add one."),
                        )
                    })
                    .children(before)
                    .when(!inside.is_empty(), |d| {
                        d.child(
                            div()
                                .my(px(2.))
                                .p(px(2.))
                                .rounded(px(8.))
                                .border_1()
                                .border_color(t.focus)
                                .children(inside),
                        )
                    })
                    .children(after)
            })
            // While the outline has focus: the keys it takes.
            .when(focused, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(3.))
                        .px(px(12.))
                        .py(px(4.))
                        .border_t_1()
                        .border_color(t.border)
                        .text_size(px(11.))
                        .text_color(t.muted)
                        .child(kbd("↑"))
                        .child(kbd("↓"))
                        .child("move ·")
                        .child(kbd("⇧⌘["))
                        .child(kbd("⇧⌘]"))
                        .child("section ·")
                        .child(kbd("⌘←"))
                        .child(kbd("⌘→"))
                        .child("levels ·")
                        .child(kbd("⏎"))
                        .child("edit"),
                )
            })
            .when(lost, |d| {
                d.child(div().absolute().inset_0().border_2().border_color(t.danger))
            })
            .when_some(self.outline.menu, |d, (ix, at)| {
                let item =
                    |id: &'static str, label: &'static str, style: BlockStyle| {
                        div()
                            .id(id)
                            .px(px(10.))
                            .py(px(5.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .hover(|d| d.bg(t.hover))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_heading_style(ix, style, cx)
                            }))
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

impl Workspace {
    /// What the preview typesets: the text, or focused on a section, that section alone.
    pub(super) fn preview_text(&self, cx: &App) -> String {
        let e = self.editor.read(cx);
        match e.focused_lines() {
            Some(section) => section_text(e.text(), section),
            None => e.text().to_string(),
        }
    }
}

/// `text` with every line outside `section` (0-based lines) blanked, so line numbers still match
/// the editor's; front matter and footnote definitions stay, as the section needs them.
fn section_text(text: &str, section: std::ops::Range<usize>) -> String {
    let mut front = text.starts_with("---\n") || text.starts_with("---\r\n");
    let mut out = String::with_capacity(text.len());
    for (i, line) in text.split_inclusive('\n').enumerate() {
        if front || section.contains(&i) || line.starts_with("[^") {
            out.push_str(line);
        } else if line.ends_with('\n') {
            out.push('\n');
        }
        if front && i > 0 && line.trim_end() == "---" {
            front = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{folded_counts, level_span, section_text};

    #[test]
    fn levels_count_from_the_top_heading_and_fold_into_the_shown_one() {
        let levels = [2, 3, 4, 3, 2, 4];
        assert_eq!(level_span(levels.iter().copied()), (2, 3));
        assert_eq!(level_span([].iter().copied()), (1, 0));
        // Showing H2 and H3: the H4s fold into the H3 and H2 above them.
        assert_eq!(folded_counts(&levels, 2, 2), vec![0, 1, 0, 0, 1, 0]);
        assert_eq!(folded_counts(&levels, 2, 1), vec![3, 0, 0, 0, 1, 0]);
    }

    #[test]
    fn section_alone_keeps_front_matter_notes_and_line_numbers() {
        let text = "---\ntitle: T\n---\n# A\na[^1]\n# B\nb\n[^1]: note\n";
        assert_eq!(
            section_text(text, 3..5),
            "---\ntitle: T\n---\n# A\na[^1]\n\n\n[^1]: note\n"
        );
        assert_eq!(section_text("# A\na\n# B\nb", 2..4), "\n\n# B\nb");
    }
}
