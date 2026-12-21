//! Tables: the size grid Insert → Table picks from, the Table dialog (cells, rows and columns,
//! alignment, caption, reference name) and Paste Table (cells copied from a spreadsheet).

use gpui::{
    Context, Entity, EventEmitter, Focusable, SharedString, Subscription, Window, div, prelude::*,
    px,
};
use render::items::{self, Item, Kind};
use render::tables::{Align, Table};
use theme::{UI_FONT, theme};

use super::{DialogEvent, apply, btn, caret, disabled, field, footer, icon_btn, input, segs};
use crate::text_field::{TagClicked, TextField, TextFieldEvent};
use crate::ui::{icon, modal, tooltip};

/// Insert → Table's grid: hover to size the table, click to pick it.
pub struct TableSizePicker {
    cols: usize,
    rows: usize,
}

/// A size picked: columns and rows (the header row counted).
pub struct TableSizePicked {
    pub cols: usize,
    pub rows: usize,
}

impl EventEmitter<TableSizePicked> for TableSizePicker {}

impl Default for TableSizePicker {
    fn default() -> Self {
        Self::new()
    }
}

impl TableSizePicker {
    const N: usize = 8;

    pub fn new() -> Self {
        Self { cols: 0, rows: 0 }
    }
}

impl Render for TableSizePicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let head = if self.cols > 0 && self.rows > 0 {
            format!("{} × {} table", self.cols, self.rows)
        } else {
            "Insert Table".into()
        };
        div()
            .id("table-size-picker")
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(px(10.))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .shadow_lg()
            .font_family(UI_FONT)
            .text_size(px(12.))
            .text_color(t.ink)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered {
                    (this.cols, this.rows) = (0, 0);
                    cx.notify();
                }
            }))
            .child(head)
            .children((1..=Self::N).map(|r| {
                let (cols, rows) = (self.cols, self.rows);
                div().flex().gap(px(2.)).children((1..=Self::N).map(|c| {
                    let on = c <= cols && r <= rows;
                    div()
                        .id(("size", r * 16 + c))
                        .size(px(16.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(if on { t.accent } else { t.border_strong })
                        .when(on, |d| d.bg(t.active))
                        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                            if *hovered {
                                (this.cols, this.rows) = (c, r);
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(TableSizePicked { cols: c, rows: r })
                        }))
                }))
            }))
    }
}

pub struct TableDialog {
    markdown: String,
    item: Option<Item>,
    number: u32,
    table: Table,
    /// The cells' fields, the header row first.
    cells: Vec<Vec<Entity<TextField>>>,
    /// The cell with focus: (row, the header 0; column).
    cur: (usize, usize),
    caption: Entity<TextField>,
    label: Entity<TextField>,
    /// A new table's name follows its caption until it's edited by hand.
    label_touched: bool,
    cell_subs: Vec<Subscription>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<DialogEvent> for TableDialog {}

impl TableDialog {
    /// Edits table `item` of `markdown`, or inserts `table` (with `None`): a new one is
    /// `Table::empty(cols, rows - 1)` from the size picker, or pasted cells.
    pub fn new(
        markdown: String,
        item: Option<Item>,
        table: Table,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let table = match &item {
            Some(x) => Table::parse(&markdown[x.table.clone()]),
            None => table,
        };
        let number = item.as_ref().map_or_else(
            || {
                items::scan(&markdown)
                    .items
                    .iter()
                    .filter(|x| x.kind == Kind::Table)
                    .count() as u32
                    + 1
            },
            |x| x.number,
        );
        let caption = cx.new(|cx| {
            let mut f = TextField::new("What the table shows", cx)
                .multiline(false)
                .tags(super::caption_tags);
            f.set_text(item.as_ref().map_or("", |x| &x.caption), cx);
            f
        });
        let label = cx.new(|cx| {
            let mut f = TextField::new("tbl:name", cx);
            f.set_text(item.as_ref().map_or("", |x| &x.label), cx);
            f
        });
        let _subs = vec![
            cx.subscribe(&caption, |this, f, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Changed => {
                    if !this.label_touched {
                        let c = f.read(cx).text().to_string();
                        let except = this.item.as_ref().map_or("", |x| &x.label).to_string();
                        let items = items::scan(&this.markdown).items;
                        let l = if c.trim().is_empty() {
                            String::new()
                        } else {
                            items::unique_label("tbl", &c, &items, &except)
                        };
                        this.label.update(cx, |f, cx| f.set_text(&l, cx));
                    }
                }
                TextFieldEvent::Submit { .. } => this.submit(cx),
                TextFieldEvent::Cancel => cx.emit(DialogEvent::Close),
                _ => {}
            }),
            cx.subscribe(&caption, |this, _, _: &TagClicked, cx| {
                this.open_in_caption(DialogEvent::EditCitation, cx)
            }),
            cx.subscribe(&label, |this, _, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Changed => this.label_touched = true,
                TextFieldEvent::Submit { .. } => this.submit(cx),
                TextFieldEvent::Cancel => cx.emit(DialogEvent::Close),
                _ => {}
            }),
        ];
        let mut this = Self {
            label_touched: item.as_ref().is_some_and(|x| !x.label.is_empty()),
            markdown,
            item,
            number,
            table,
            cells: Vec::new(),
            cur: (0, 0),
            caption,
            label,
            cell_subs: Vec::new(),
            _subs,
        };
        this.rebuild((0, 0), window, cx);
        this
    }

    /// The table as the cells have it.
    fn sync(&mut self, cx: &Context<Self>) {
        for (r, row) in self.cells.iter().enumerate() {
            for (c, f) in row.iter().enumerate() {
                let text = f.read(cx).text().to_string();
                match r {
                    0 => self.table.header[c] = text,
                    _ => self.table.rows[r - 1][c] = text,
                }
            }
        }
    }

    /// Fields for the table's cells, focusing `(row, col)`.
    fn rebuild(&mut self, focus: (usize, usize), window: &mut Window, cx: &mut Context<Self>) {
        let rows: Vec<Vec<String>> = std::iter::once(self.table.header.clone())
            .chain(self.table.rows.iter().cloned())
            .collect();
        self.cell_subs.clear();
        self.cells = rows
            .iter()
            .enumerate()
            .map(|(r, row)| {
                row.iter()
                    .enumerate()
                    .map(|(c, text)| {
                        let f = cx.new(|cx| {
                            let mut f = TextField::new(if r == 0 { "Heading" } else { "" }, cx);
                            f.set_text(text, cx);
                            f
                        });
                        self.cell_subs.push(cx.subscribe_in(
                            &f,
                            window,
                            move |this, _, e: &TextFieldEvent, window, cx| match e {
                                TextFieldEvent::Submit { .. } => this.enter(r, c, window, cx),
                                TextFieldEvent::Cancel => cx.emit(DialogEvent::Close),
                                _ => {}
                            },
                        ));
                        f
                    })
                    .collect()
            })
            .collect();
        let r = focus.0.min(self.cells.len() - 1);
        let c = focus.1.min(self.table.cols() - 1);
        self.cur = (r, c);
        self.cells[r][c].focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Return moves down a row (from the header too), adding one at the bottom.
    fn enter(&mut self, r: usize, c: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.sync(cx);
        if r == self.table.rows.len() {
            self.table.insert_row(r);
        }
        self.rebuild((r + 1, c), window, cx);
    }

    fn edit(
        &mut self,
        f: impl FnOnce(&mut Table, (usize, usize)) -> (usize, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync(cx);
        let focus = f(&mut self.table, self.cur);
        self.rebuild(focus, window, cx);
    }

    /// The new Markdown and where the caption starts in it (for a new table, in its block).
    fn write(&mut self, cx: &mut Context<Self>) -> DialogEvent {
        self.sync(cx);
        let caption = self.caption.read(cx).text().trim().to_string();
        let label = self.label.read(cx).text().trim().to_string();
        match &self.item {
            Some(x) => {
                let new = items::set_table(&self.markdown, x, &self.table, &caption, &label);
                apply(&self.markdown, &new, None)
            }
            None => {
                let items = items::scan(&self.markdown).items;
                let id = items::table_label(&label, &caption, &items, "");
                let (md, _) = items::table_markdown(&self.table, &caption, &id);
                DialogEvent::Insert {
                    text: md,
                    cursor: None,
                }
            }
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let e = self.write(cx);
        cx.emit(e);
        cx.emit(DialogEvent::Close);
    }

    /// Writes the table, the cursor in its caption where it is in the field, then sends `then`
    /// (to open the Footnote or Citation dialog there).
    fn open_in_caption(&mut self, then: DialogEvent, cx: &mut Context<Self>) {
        if self.caption.read(cx).text().trim().is_empty() {
            return;
        }
        let at = caret(self.caption.read(cx));
        let e = match self.write(cx) {
            DialogEvent::Apply { range, text, .. } => {
                let index = self.item.as_ref().map_or(0, |x| {
                    items::scan(&self.markdown)
                        .items
                        .iter()
                        .position(|y| y.range.start == x.range.start)
                        .unwrap_or(0)
                });
                let new = items::apply_edits(&self.markdown, vec![(range.clone(), text.clone())]);
                let cursor = items::scan(&new)
                    .items
                    .get(index)
                    .and_then(|x| x.caption_range.clone())
                    .map(|r| r.start + "Table: ".len() + at);
                DialogEvent::Apply {
                    range,
                    text,
                    cursor,
                }
            }
            DialogEvent::Insert { text, .. } => {
                let start = text.find("\n\nTable: ").map(|i| i + "\n\nTable: ".len());
                DialogEvent::Insert {
                    cursor: start.map(|s| s + at),
                    text,
                }
            }
            e => e,
        };
        cx.emit(e);
        cx.emit(then);
        cx.emit(DialogEvent::Close);
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        if let Some(x) = &self.item {
            let new = items::delete_block(&self.markdown, x.range.clone());
            cx.emit(apply(&self.markdown, &new, None));
        }
        cx.emit(DialogEvent::Close);
    }
}

/// A small button in a tool group.
fn tool(
    id: &'static str,
    icon_name: &str,
    tip: &'static str,
    on: bool,
    off: bool,
) -> gpui::Stateful<gpui::Div> {
    let t = theme();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(28.))
        .h(px(26.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|s| s.bg(t.hover))
        .when(on, |d| d.bg(t.active))
        .when(off, |d| d.opacity(0.35).cursor_default())
        .child(icon(icon_name).size(px(15.)))
        .tooltip(tooltip(tip))
}

/// What the caption's Citation… (`citation`) or Footnote… button sends.
pub(super) fn add_event(citation: bool) -> DialogEvent {
    if citation {
        DialogEvent::NewCitation
    } else {
        DialogEvent::NewFootnote
    }
}

/// The caption field with Footnote… and Citation… buttons.
pub(super) fn caption_row(
    caption: &Entity<TextField>,
    empty: bool,
    on_add: impl Fn(bool, &mut gpui::Window, &mut gpui::App) + Clone + 'static,
) -> gpui::Div {
    let add = on_add.clone();
    div()
        .flex()
        .items_start()
        .gap(px(6.))
        .child(super::area(caption).flex_1())
        .child(
            disabled(
                super::icon_btn("caption-footnote", "footprints", "Footnote…"),
                empty,
            )
            .tooltip(tooltip("Add a footnote to the caption, at the cursor"))
            .on_click(move |_, w, cx| add(false, w, cx)),
        )
        .child(
            disabled(super::icon_btn("caption-cite", "quote", "Citation…"), empty)
                .tooltip(tooltip("Cite a source in the caption, at the cursor"))
                .on_click(move |_, w, cx| on_add(true, w, cx)),
        )
}

impl Render for TableDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        for (r, row) in self.cells.iter().enumerate() {
            for (c, f) in row.iter().enumerate() {
                if f.focus_handle(cx).is_focused(window) {
                    self.cur = (r, c);
                }
            }
        }
        let (cr, cc) = self.cur;
        let n_rows = self.table.rows.len();
        let n_cols = self.table.cols();
        let align = self.table.align.get(cc).copied().unwrap_or_default();
        let set_align = |a: Align| {
            cx.listener(move |this: &mut Self, _, _, cx| {
                let c = this.cur.1;
                this.table.align[c] = if this.table.align[c] == a {
                    Align::None
                } else {
                    a
                };
                cx.notify();
            })
        };
        let tools = div()
            .flex()
            .gap(px(8.))
            .child(
                segs()
                    .child(div().px(px(4.)).child(icon("rows-3").size(px(14.))))
                    .child(
                        tool(
                            "row-above",
                            "arrow-up-to-line",
                            "Insert row above",
                            false,
                            cr == 0,
                        )
                        .on_click(cx.listener(|this, _, w, cx| {
                            if this.cur.0 > 0 {
                                this.edit(
                                    |t, (r, c)| {
                                        t.insert_row(r - 1);
                                        (r, c)
                                    },
                                    w,
                                    cx,
                                )
                            }
                        })),
                    )
                    .child(
                        tool(
                            "row-below",
                            "arrow-down-to-line",
                            "Insert row below",
                            false,
                            false,
                        )
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.edit(
                                |t, (r, c)| {
                                    t.insert_row(r);
                                    (r + 1, c)
                                },
                                w,
                                cx,
                            )
                        })),
                    )
                    .child(
                        tool(
                            "row-delete",
                            "trash-2",
                            "Delete row",
                            false,
                            cr == 0 || n_rows <= 1,
                        )
                        .on_click(cx.listener(|this, _, w, cx| {
                            if this.cur.0 > 0 && this.table.rows.len() > 1 {
                                this.edit(
                                    |t, (r, c)| {
                                        t.delete_row(r - 1);
                                        (r.min(t.rows.len()), c)
                                    },
                                    w,
                                    cx,
                                )
                            }
                        })),
                    ),
            )
            .child(
                segs()
                    .child(div().px(px(4.)).child(icon("columns-3").size(px(14.))))
                    .child(
                        tool(
                            "col-left",
                            "arrow-left-to-line",
                            "Insert column left",
                            false,
                            false,
                        )
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.edit(
                                |t, (r, c)| {
                                    t.insert_col(c);
                                    (r, c)
                                },
                                w,
                                cx,
                            )
                        })),
                    )
                    .child(
                        tool(
                            "col-right",
                            "arrow-right-to-line",
                            "Insert column right",
                            false,
                            false,
                        )
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.edit(
                                |t, (r, c)| {
                                    t.insert_col(c + 1);
                                    (r, c + 1)
                                },
                                w,
                                cx,
                            )
                        })),
                    )
                    .child(
                        tool("col-delete", "trash-2", "Delete column", false, n_cols <= 1)
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.edit(
                                    |t, (r, c)| {
                                        t.delete_col(c);
                                        (r, c)
                                    },
                                    w,
                                    cx,
                                )
                            })),
                    ),
            )
            .child(
                segs()
                    .child(
                        tool(
                            "align-left",
                            "align-left",
                            "Align left",
                            align == Align::Left,
                            false,
                        )
                        .on_click(set_align(Align::Left)),
                    )
                    .child(
                        tool(
                            "align-center",
                            "align-center",
                            "Center",
                            align == Align::Center,
                            false,
                        )
                        .on_click(set_align(Align::Center)),
                    )
                    .child(
                        tool(
                            "align-right",
                            "align-right",
                            "Align right",
                            align == Align::Right,
                            false,
                        )
                        .on_click(set_align(Align::Right)),
                    ),
            );
        let grid = div()
            .id("table-grid")
            .max_h(px(320.))
            .overflow_scroll()
            .border_1()
            .border_color(t.border)
            .rounded(px(8.))
            .children(self.cells.iter().enumerate().map(|(r, row)| {
                div().flex().children(row.iter().enumerate().map(|(c, f)| {
                    div()
                        .w(px(130.))
                        .h(px(30.))
                        .px(px(6.))
                        .flex()
                        .flex_none()
                        .items_center()
                        .border_r_1()
                        .border_b_1()
                        .border_color(t.border)
                        .when(r == 0, |d| {
                            d.bg(t.panel).font_weight(gpui::FontWeight::SEMIBOLD)
                        })
                        .when(c == cc, |d| d.bg(t.active.opacity(0.5)))
                        .child(f.clone())
                }))
            }));
        let editing = self.item.is_some();
        let title: SharedString = if editing {
            format!("Table {}", self.number).into()
        } else {
            "Insert Table".into()
        };
        let empty = self.caption.read(cx).text().trim().is_empty();
        let this = cx.entity().downgrade();
        let on_add = move |citation: bool, _: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |this, cx| this.open_in_caption(add_event(citation), cx))
                .ok();
        };
        modal(
            "table-dialog",
            &title,
            cx.listener(|_, _: &(), _, cx| cx.emit(DialogEvent::Close)),
            div()
                .w(px(680.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .font_family(UI_FONT)
                .child(field(
                    "Caption",
                    caption_row(&self.caption, empty, on_add),
                    Some(format!("Shown above the table as “Table {}: …”.", self.number).into()),
                ))
                .child(tools)
                .child(grid)
                .child(field(
                    "Reference name",
                    input(&self.label).w(px(240.)),
                    None,
                ))
                .child(footer(
                    editing
                        .then(|| {
                            icon_btn("table-delete", "trash-2", "Delete table")
                                .text_color(t.danger)
                                .tooltip(tooltip("Delete table"))
                                .on_click(cx.listener(|this, _, _, cx| this.remove(cx)))
                                .into_any_element()
                        })
                        .into_iter()
                        .chain([
                            div().flex_1().into_any_element(),
                            btn("table-cancel", "Cancel", false)
                                .tooltip(tooltip("Cancel (Esc)"))
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                                .into_any_element(),
                            btn("table-ok", if editing { "Done" } else { "Insert" }, true)
                                .tooltip(tooltip(if editing {
                                    "Done (⌘↩)"
                                } else {
                                    "Insert the table (⌘↩)"
                                }))
                                .on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                                .into_any_element(),
                        ]),
                )),
        )
        .on_submit(cx.listener(|this, _: &(), _, cx| this.submit(cx)))
    }
}

/// Paste Table: cells copied from Excel, Google Sheets or CSV text (read from the clipboard),
/// previewed, to open in the Table dialog.
pub struct PasteTableDialog {
    table: Option<Table>,
}

impl EventEmitter<DialogEvent> for PasteTableDialog {}

impl PasteTableDialog {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self { table: None };
        this.paste(cx);
        this
    }

    /// Reads the clipboard: tab- or comma-separated cells, or an HTML table.
    fn paste(&mut self, cx: &mut Context<Self>) {
        let text = cx
            .read_from_clipboard()
            .and_then(|c| c.text())
            .unwrap_or_default();
        self.table = if text.contains("<table") || text.contains("<TABLE") {
            editor::paste_table_from(&text).map(|md| Table::parse(&md))
        } else {
            Table::parse_delimited(&text)
        };
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        match self.table.take() {
            Some(t) => cx.emit(DialogEvent::EditTable(t)),
            None => cx.emit(DialogEvent::Close),
        }
    }
}

impl Render for PasteTableDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let preview = match &self.table {
            Some(tb) => div()
                .id("paste-preview")
                .max_h(px(260.))
                .overflow_scroll()
                .border_1()
                .border_color(t.border)
                .rounded(px(8.))
                .children(
                    std::iter::once(&tb.header)
                        .chain(tb.rows.iter().take(50))
                        .enumerate()
                        .map(|(r, row)| {
                            div().flex().children(row.iter().map(move |cell| {
                                div()
                                    .w(px(120.))
                                    .flex_none()
                                    .px(px(6.))
                                    .py(px(4.))
                                    .truncate()
                                    .border_r_1()
                                    .border_b_1()
                                    .border_color(t.border)
                                    .when(r == 0, |d| {
                                        d.bg(t.panel).font_weight(gpui::FontWeight::SEMIBOLD)
                                    })
                                    .child(cell.clone())
                            }))
                        }),
                ),
            None => div()
                .id("paste-preview")
                .p(px(20.))
                .rounded(px(8.))
                .border_1()
                .border_color(t.border)
                .text_color(t.muted)
                .child("Copy cells from Excel or Google Sheets, or CSV text, then Paste."),
        };
        let hint = match &self.table {
            Some(tb) => format!(
                "{} columns × {} rows. The first row becomes the heading.",
                tb.cols(),
                tb.rows.len() + 1
            ),
            None => "The first row becomes the heading.".into(),
        };
        let none = self.table.is_none();
        modal(
            "paste-table-dialog",
            "Paste Table",
            cx.listener(|_, _: &(), _, cx| cx.emit(DialogEvent::Close)),
            div()
                .w(px(640.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .font_family(UI_FONT)
                .child(field("Cells", preview, Some(hint.into())))
                .child(footer([
                    btn("paste-again", "Paste", false)
                        .tooltip(tooltip("Read the cells on the clipboard again"))
                        .on_click(cx.listener(|this, _, _, cx| this.paste(cx)))
                        .into_any_element(),
                    div().flex_1().into_any_element(),
                    btn("paste-cancel", "Cancel", false)
                        .tooltip(tooltip("Cancel (Esc)"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                        .into_any_element(),
                    disabled(btn("paste-ok", "Continue", true), none)
                        .tooltip(tooltip("Continue: edit the pasted table (⌘↩)"))
                        .on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                        .into_any_element(),
                ])),
        )
        .on_submit(cx.listener(move |this, _: &(), _, cx| {
            if !none {
                this.submit(cx)
            }
        }))
    }
}
