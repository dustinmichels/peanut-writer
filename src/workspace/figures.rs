//! Figures & Tables: the figure, picture, table, equation, cross-reference and link dialogs, and
//! the Figures & Tables ribbon tab.

use std::cell::RefCell;
use std::ops::Range;
use std::sync::Arc;

use gpui::{
    Context, Focusable, Image, ImageFormat, IntoElement, ObjectFit, PathPromptOptions, Window,
    anchored, deferred, div, img, prelude::*, px,
};
use render::items::{self, Item, Kind, RefAt};
use render::tables::Table;
use theme::theme;

use super::Workspace;
use crate::dialogs::{
    CrossRefDialog, DeleteBlockDialog, DialogEvent, EquationDialog, FigureDialog,
    InsertPictureDialog, LinkDialog, PasteTableDialog, TableDialog, TableSizePicked,
    TableSizePicker, add_files, new_figure,
};
use crate::ui::{group, row, tooltip};

/// The item of `kind` overlapping `range` (an editor block's lines, or a place in one).
fn item_in(md: &str, kind: Kind, range: &Range<usize>) -> Option<Item> {
    items::scan(md)
        .items
        .into_iter()
        .find(|x| x.kind == kind && x.range.start <= range.end && range.start <= x.range.end)
}

/// Draws the editor's equations with a Typst engine of its own, so drawing never waits on the
/// preview's.
pub(super) fn math_renderer() -> editor::MathRenderer {
    let engine = RefCell::new(None::<render::Engine>);
    Box::new(move |tex, display| {
        // shortcut: drawn on the UI thread, one formula at a time (the editor caches each);
        // batch them in the background if documents with many equations stall on opening.
        let png = engine
            .borrow_mut()
            .get_or_insert_with(render::Engine::new)
            .math_png(tex, display, 16., 2.)?;
        Some(Arc::new(Image::from_bytes(ImageFormat::Png, png)))
    })
}

impl Workspace {
    fn markdown(&self, cx: &Context<Self>) -> String {
        self.editor.read(cx).text().to_string()
    }

    // ── Ribbon ──────────────────────────────────────────────────────────

    /// The Table button, with its size grid below while open.
    pub(super) fn table_button(
        &self,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .child(self.big(
                id,
                "table",
                "Table",
                "Table: pick its size from a grid",
                self.table_picker.is_some(),
                |w, win, cx| w.toggle_table_picker(win, cx),
                cx,
            ))
            .children(self.table_picker.as_ref().map(|(picker, _)| {
                deferred(
                    anchored()
                        .offset(gpui::point(px(0.), px(64.)))
                        .snap_to_window_with_margin(px(8.))
                        .child(
                            div()
                                .id("table-picker-pop")
                                .occlude()
                                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                    if !hovered {
                                        this.table_picker = None;
                                        cx.notify();
                                    }
                                }))
                                .child(picker.clone()),
                        ),
                )
                .with_priority(1)
            }))
    }

    fn toggle_table_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.table_picker.take().is_none() {
            let picker = cx.new(|_| TableSizePicker::new());
            let sub = cx.subscribe_in(
                &picker,
                window,
                |this, _, e: &TableSizePicked, window, cx| {
                    this.table_picker = None;
                    this.new_table(e.cols, e.rows, window, cx);
                },
            );
            self.table_picker = Some((picker, sub));
        }
        cx.notify();
    }

    pub(super) fn panel_figures(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        // shortcut: scanned on each draw of this tab; keep the scan with the text if it shows up.
        let all: Vec<Item> = items::scan(self.editor.read(cx).text())
            .items
            .into_iter()
            .filter(|x| x.kind != Kind::Equation)
            .collect();
        let figures = all.iter().filter(|x| x.kind == Kind::Figure).count();
        let tables = all.len() - figures;
        let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let mut previews = Vec::with_capacity(all.len());
        for (i, x) in all.iter().enumerate() {
            previews.push(self.thumb(i, x, cx));
        }
        let thumbs = div()
            .id("figure-thumbs")
            .flex()
            .gap(px(4.))
            .max_w(px(480.))
            .h(px(62.))
            .items_center()
            .overflow_x_scroll()
            .when(all.is_empty(), |d| {
                d.child(
                    div()
                        .max_w(px(220.))
                        .text_size(px(11.))
                        .text_color(t.muted)
                        .child("Figures and tables you add show here. Numbers update as you move things around."),
                )
            })
            .children(previews);
        div()
            .flex()
            .child(group(
                "Insert",
                row()
                    .gap(px(4.))
                    .child(self.big(
                        "fig-pic",
                        "image",
                        "Picture",
                        "Picture: insert one, or drag one in",
                        false,
                        |w, win, cx| w.choose_pictures(false, win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "fig-grid",
                        "layout-grid",
                        "Picture Grid",
                        "Picture Grid: insert several pictures side by side, sharing one caption",
                        false,
                        |w, win, cx| w.choose_pictures(true, win, cx),
                        cx,
                    ))
                    .child(self.table_button("fig-tbl", cx))
                    .child(self.big(
                        "fig-eq",
                        "sigma",
                        "Equation",
                        "Equation: insert one; selected text becomes inline math",
                        false,
                        |w, win, cx| w.new_equation(win, cx),
                        cx,
                    )),
            ))
            .child(group(
                "Refer",
                row().child(self.big(
                    "fig-xref",
                    "at-sign",
                    "Cross-reference",
                    "Cross-reference: refer to a figure, table or equation by its number",
                    false,
                    |w, win, cx| w.open_crossref_dialog(win, cx),
                    cx,
                )),
            ))
            .child(group(
                &format!(
                    "{} · {}",
                    plural(figures, "figure"),
                    plural(tables, "table")
                ),
                thumbs,
            ))
    }

    /// A figure's or table's preview: a click opens it (in a list or quote, goes to it).
    fn thumb(&self, i: usize, x: &Item, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let t = theme();
        let name = format!("{} {}", x.kind.name(), x.number);
        let caption = render::notes::plain(&x.caption);
        let title = if caption.trim().is_empty() {
            name
        } else {
            format!("{name}: {}", caption.trim())
        };
        let tag = format!(
            "{} {}",
            if x.kind == Kind::Figure {
                "Fig."
            } else {
                "Tbl."
            },
            x.number
        );
        let picture = x
            .pictures
            .first()
            .zip(self.base_dir.as_ref())
            .map(|(p, dir)| dir.join(&p.src));
        let body = match (x.kind, picture) {
            (Kind::Figure, Some(path)) => img(path)
                .size_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            (Kind::Table, _) => {
                let tb = Table::parse(&self.editor.read(cx).text()[x.table.clone()]);
                let cell = |s: &str, head: bool| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(2.))
                        .truncate()
                        .border_r_1()
                        .border_b_1()
                        .border_color(t.border)
                        .when(head, |d| d.bg(t.panel))
                        .child(render::notes::plain(s))
                };
                div()
                    .size_full()
                    .text_size(px(7.))
                    .text_color(t.ink)
                    .children(
                        std::iter::once(&tb.header)
                            .chain(tb.rows.iter().take(3))
                            .enumerate()
                            .map(|(r, cells)| {
                                div()
                                    .flex()
                                    .children(cells.iter().take(3).map(|c| cell(c, r == 0)))
                            }),
                    )
                    .into_any_element()
            }
            _ => div()
                .m_auto()
                .text_color(t.muted)
                .child("?")
                .into_any_element(),
        };
        let (kind, range, inline) = (x.kind, x.range.clone(), !x.prefix.is_empty());
        div()
            .id(("figure-thumb", i))
            .relative()
            .flex()
            .flex_none()
            .w(px(76.))
            .h(px(58.))
            .overflow_hidden()
            .rounded(px(8.))
            .border_1()
            .border_color(t.border)
            .bg(t.surface)
            .cursor_pointer()
            .hover(|s| s.border_color(t.accent))
            .tooltip(tooltip(title))
            .on_click(cx.listener(move |this, _, window, cx| {
                if inline {
                    let at = range.start;
                    this.edit(cx, |e, cx| e.select_range(at..at, cx));
                    this.editor.focus_handle(cx).focus(window, cx);
                } else if kind == Kind::Figure {
                    this.edit_figure(range.clone(), window, cx);
                } else {
                    this.edit_table(range.clone(), window, cx);
                }
            }))
            .child(body)
            .child(
                div()
                    .absolute()
                    .left(px(3.))
                    .bottom(px(3.))
                    .px(px(4.))
                    .rounded(px(4.))
                    .bg(t.surface.opacity(0.9))
                    .text_size(px(9.))
                    .text_color(t.ink)
                    .child(tag),
            )
    }

    // ── Pictures ────────────────────────────────────────────────────────

    /// Insert → Picture… (palette, menu, `/`): the dialog to drop or choose pictures; the new
    /// figure then opens for its caption.
    pub(super) fn open_picture_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|_| InsertPictureDialog::new(self.base_dir.clone()));
        let sub = cx.subscribe_in(
            &view,
            window,
            |this, view, e: &DialogEvent, window, cx| match e {
                DialogEvent::Insert { text, .. } => {
                    let at = this.insert_block(text, cx);
                    this.edit_figure(at..at, window, cx);
                }
                e => this.on_dialog_event(view, e, window, cx),
            },
        );
        self.focus.focus(window, cx);
        self.set_modal(view, sub, cx);
    }

    /// Picture / Picture Grid (ribbon, `/`): chooses picture files, puts them in the document's
    /// `images/` as a new figure (two or more as a grid) and opens it for its caption.
    pub(super) fn choose_pictures(
        &mut self,
        grid: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.base_dir.clone() else {
            self.flash(
                "Save the document first: pictures go in its images folder".into(),
                cx,
            );
            return self.save_as(window, cx);
        };
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: grid,
            prompt: Some(
                if grid {
                    "Insert Pictures"
                } else {
                    "Insert Picture"
                }
                .into(),
            ),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            this.update_in(cx, |this, window, cx| match add_files(&dir, &paths) {
                Ok(srcs) if !srcs.is_empty() => {
                    let at = this.insert_block(&new_figure(&srcs), cx);
                    this.edit_figure(at..at, window, cx);
                }
                Ok(_) => {}
                Err(e) => this.flash(format!("Couldn't add the picture: {e}"), cx),
            })
            .ok();
        })
        .detach();
    }

    /// A figure or picture grid was clicked in the editor: its lines.
    pub(super) fn edit_figure(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let md = self.markdown(cx);
        let Some(item) = item_in(&md, Kind::Figure, &range) else {
            return;
        };
        let borders = self.template_borders(cx);
        let dir = self.base_dir.clone();
        let view = cx.new(|cx| FigureDialog::new(md, item, dir, borders, window, cx));
        self.show_dialog(view, window, cx);
    }

    // ── Tables ──────────────────────────────────────────────────────────

    /// A table was clicked: its lines with its caption.
    pub(super) fn edit_table(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let md = self.markdown(cx);
        let Some(item) = item_in(&md, Kind::Table, &range) else {
            return;
        };
        let view = cx.new(|cx| TableDialog::new(md, Some(item), Table::default(), window, cx));
        self.show_dialog(view, window, cx);
    }

    /// Opens the Table dialog to insert `table` (pasted cells, or a new one from the size picker).
    pub(super) fn open_table_dialog(
        &mut self,
        table: Table,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let md = self.markdown(cx);
        let view = cx.new(|cx| TableDialog::new(md, None, table, window, cx));
        self.show_dialog(view, window, cx);
    }

    /// A new table of `cols` columns and `rows` rows, the header row counted.
    pub(super) fn new_table(
        &mut self,
        cols: usize,
        rows: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_table_dialog(
            Table::empty(cols, rows.saturating_sub(1).max(1)),
            window,
            cx,
        );
    }

    /// Paste Table: cells copied from a spreadsheet or CSV text, then the Table dialog.
    pub(super) fn open_paste_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(PasteTableDialog::new);
        self.show_dialog(view, window, cx);
    }

    // ── Equations ───────────────────────────────────────────────────────

    /// Insert → Equation: text selected within a line becomes inline math; otherwise the
    /// Equation dialog, for the selected lines or a new equation at the cursor.
    pub(super) fn new_equation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let md = self.markdown(cx);
        let sel = self.editor.read(cx).selection();
        let picked = &md[sel.clone()];
        if !picked.trim().is_empty() && !picked.contains('\n') {
            self.edit(cx, |e, cx| e.make_inline_math(cx));
            return self.editor.focus_handle(cx).focus(window, cx);
        }
        let tex = picked.trim().to_string();
        let replace = (!tex.is_empty()).then_some(sel);
        let engine = self.preview.read(cx).engine();
        let view = cx.new(|cx| EquationDialog::new(md, None, tex, replace, engine, window, cx));
        self.show_dialog(view, window, cx);
    }

    /// An equation was double-clicked: display lines or inline `$…$`.
    pub(super) fn edit_equation(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let md = self.markdown(cx);
        let display = items::scan(&md)
            .equations
            .iter()
            .any(|e| e.range.start == range.start);
        if !display {
            // Inline math is edited in place: its TeX, selected, shows while the cursor's in it.
            let tex = range.start + 1..range.end.saturating_sub(1).max(range.start + 1);
            self.edit(cx, |e, cx| e.select_range(tex, cx));
            return self.editor.focus_handle(cx).focus(window, cx);
        }
        let engine = self.preview.read(cx).engine();
        let view = cx.new(|cx| {
            EquationDialog::new(md, Some(range), String::new(), None, engine, window, cx)
        });
        self.show_dialog(view, window, cx);
    }

    // ── Cross-references and links ──────────────────────────────────────

    /// Insert → Cross-reference: a reference to a figure, table or equation at the cursor.
    pub(super) fn open_crossref_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let md = self.markdown(cx);
        let sel = self.editor.read(cx).selection();
        let view = cx.new(|cx| CrossRefDialog::new(md, sel, None, window, cx));
        self.show_dialog(view, window, cx);
    }

    /// A cross-reference pill was clicked: its `@label`.
    pub(super) fn edit_crossref(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let md = self.markdown(cx);
        let Some(label) = md.get(range.start + 1..range.end).map(str::to_string) else {
            return;
        };
        let at = RefAt {
            range: range.clone(),
            label,
        };
        let view = cx.new(|cx| CrossRefDialog::new(md, range, Some(at), window, cx));
        self.show_dialog(view, window, cx);
    }

    /// ⌘K: a link for the selection, or the link the cursor's in.
    pub(super) fn open_link_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sel = self.editor.read(cx).selection();
        self.edit_link(sel, window, cx);
    }

    /// A rendered link was clicked.
    pub(super) fn edit_link(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = render::notes::link_at(self.editor.read(cx).text(), range);
        let view = cx.new(|cx| LinkDialog::new(at, window, cx));
        self.show_dialog(view, window, cx);
    }

    // ── Deleting ────────────────────────────────────────────────────────

    /// ⌘⌫ on a code block, quote or callout holding labels other text refers to (`broken`):
    /// asks first, listing the references that would break.
    pub(super) fn confirm_delete_block(
        &mut self,
        range: Range<usize>,
        broken: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let md = self.markdown(cx);
        let start = md[range.clone()].trim_start();
        let name =
            if start.starts_with("```") || start.starts_with("~~~") || start.starts_with("    ") {
                "this code block"
            } else if start.starts_with("> [!") {
                "this callout"
            } else {
                "this quote"
            };
        let view = cx.new(|_| DeleteBlockDialog::new(md, range, name.into(), &broken));
        self.show_dialog(view, window, cx);
    }
}
