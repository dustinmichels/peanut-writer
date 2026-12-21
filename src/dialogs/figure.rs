//! Figure: a figure's (or picture grid's) caption, reference name, size, position, border and
//! picture files, with the sentences that refer to it; pictures can be added, replaced,
//! reordered, removed and cropped.

use std::cell::Cell;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    Bounds, Context, Entity, EventEmitter, ExternalPaths, Focusable, MouseButton, MouseDownEvent,
    MouseMoveEvent, ObjectFit, Pixels, SharedString, Subscription, Window, canvas, div, img,
    prelude::*, px, relative,
};
use render::items::{self, FigureSpec, Item, Picture};
use render::notes::Excerpt;
use theme::{UI_FONT, theme};

use super::picture::{add_files, choose};
use super::table::{add_event, caption_row};
use super::{
    DialogEvent, apply, btn, card, caret, check, disabled, excerpt, field, files, footer, icon_btn,
    input, seg, segs,
};
use crate::text_field::{TagClicked, TextField, TextFieldEvent};
use crate::ui::{icon, modal, tooltip};

/// The part of a picture to keep, as fractions of its width and height.
#[derive(Clone, Copy, PartialEq)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

const WHOLE: Rect = Rect {
    x: 0.,
    y: 0.,
    w: 1.,
    h: 1.,
};

enum Drag {
    /// Drawing a new crop from this corner.
    Anchor(f32, f32),
    /// Moving the crop, grabbed this far from its corner.
    Offset(f32, f32),
}

struct Crop {
    index: usize,
    path: PathBuf,
    /// The picture's own pixels.
    natural: (u32, u32),
    rect: Rect,
    drag: Option<Drag>,
    stage: Rc<Cell<Bounds<Pixels>>>,
}

impl Crop {
    fn point(&self, p: gpui::Point<Pixels>) -> (f32, f32) {
        let b = self.stage.get();
        let f = |v: Pixels, o: Pixels, s: Pixels| {
            (f32::from(v - o) / f32::from(s).max(1.)).clamp(0., 1.)
        };
        (
            f(p.x, b.origin.x, b.size.width),
            f(p.y, b.origin.y, b.size.height),
        )
    }

    /// The crop in the picture's pixels: x, y, width, height.
    fn pixels(&self) -> (u32, u32, u32, u32) {
        let (nw, nh) = (self.natural.0 as f32, self.natural.1 as f32);
        let r = self.rect;
        let (x, y) = ((r.x * nw).round(), (r.y * nh).round());
        let w = ((r.x + r.w) * nw).round() - x;
        let h = ((r.y + r.h) * nh).round() - y;
        (x as u32, y as u32, w.max(0.) as u32, h.max(0.) as u32)
    }
}

pub struct FigureDialog {
    markdown: String,
    item: Item,
    /// Its place among the document's items.
    index: usize,
    dir: Option<PathBuf>,
    /// The borders to offer: (id, name).
    borders: Vec<(String, String)>,
    pictures: Vec<Picture>,
    /// A grid's pictures to each row in turn, as `2, 1` (see `blocks::grid_columns`).
    columns: Entity<TextField>,
    caption: Entity<TextField>,
    label: Entity<TextField>,
    label_touched: bool,
    auto_width: bool,
    width: f64,
    position: String,
    wrap: bool,
    border: String,
    /// A field for each picture file's new name: (src, extension, field).
    names: Vec<(String, String, Entity<TextField>)>,
    mentions: Vec<(Range<usize>, Excerpt)>,
    crop: Option<Crop>,
    error: Option<String>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<DialogEvent> for FigureDialog {}

/// Layouts to offer `n` pictures, as each row's room: 1 to 4 to a row, and every split into
/// rows of up to 4 when there are at most 4 pictures.
fn layouts(n: usize) -> Vec<Vec<usize>> {
    fn split(n: usize, row: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if n == 0 {
            return out.push(row.clone());
        }
        for k in (1..=n.min(4)).rev() {
            row.push(k);
            split(n - k, row, out);
            row.pop();
        }
    }
    let mut out = Vec::new();
    if n <= 4 {
        split(n, &mut Vec::new(), &mut out);
    }
    for k in (1..=n.min(4)).rev() {
        let rows = blocks::grid_rows(&[k], n);
        if !out.contains(&rows) {
            out.push(rows);
        }
    }
    out
}

/// A layout as `columns` writes it: one number when every row is alike.
fn layout_text(rows: &[usize]) -> String {
    if rows.iter().all(|&r| r == rows[0]) {
        return rows[0].to_string();
    }
    rows.iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn split_name(src: &str) -> (String, String) {
    let name = src.rsplit('/').next().unwrap_or(src);
    match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

impl FigureDialog {
    /// Edits figure `item` of `markdown`; `dir` is the document's folder, `template_borders`
    /// the borders its template adds to the built-in ones: (id, name).
    pub fn new(
        markdown: String,
        item: Item,
        dir: Option<PathBuf>,
        template_borders: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let scan = items::scan(&markdown);
        let index = scan
            .items
            .iter()
            .position(|x| x.range.start == item.range.start)
            .unwrap_or(0);
        let mentions = items::mentions(&markdown, &scan, &item.label);
        // The built-in borders, then the template's own, then one the figure names that
        // neither has (from another template), kept as it is.
        let mut borders: Vec<(String, String)> = [
            ("line", "Line"),
            ("rounded", "Rounded"),
            ("shadow", "Shadow"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        for b in template_borders {
            if !borders.iter().any(|x| x.0 == b.0) {
                borders.push(b);
            }
        }
        if !item.border.is_empty() && !borders.iter().any(|x| x.0 == item.border) {
            borders.push((
                item.border.clone(),
                format!("{} (not in this template)", item.border),
            ));
        }
        let caption = cx.new(|cx| {
            let mut f = TextField::new("Describe the picture", cx)
                .multiline(false)
                .tags(super::caption_tags);
            f.set_text(&item.caption, cx);
            f
        });
        let label = cx.new(|cx| {
            let mut f = TextField::new("fig:name", cx);
            f.set_text(&item.label, cx);
            f
        });
        let n = item.pictures.len();
        let cols = match item.columns.as_slice() {
            [] => n.min(3).to_string(),
            c => c
                .iter()
                .map(|c| (*c).clamp(1, n.max(1)).to_string())
                .collect::<Vec<_>>()
                .join(", "),
        };
        let columns = cx.new(|cx| {
            let mut f = TextField::new("2, 1", cx);
            f.set_text(&cols, cx);
            f
        });
        let _subs = vec![
            cx.subscribe(&caption, |this, f, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Changed => {
                    if !this.label_touched {
                        let c = f.read(cx).text().to_string();
                        let items = items::scan(&this.markdown).items;
                        let l = if c.trim().is_empty() {
                            String::new()
                        } else {
                            items::unique_label("fig", &c, &items, &this.item.label)
                        };
                        this.label.update(cx, |f, cx| f.set_text(&l, cx));
                    }
                    cx.notify();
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
            cx.subscribe(&columns, |this, _, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Changed => cx.notify(),
                TextFieldEvent::Submit { .. } => this.submit(cx),
                TextFieldEvent::Cancel => cx.emit(DialogEvent::Close),
                _ => {}
            }),
        ];
        caption.focus_handle(cx).focus(window, cx);
        let pictures = item.pictures.clone();
        let mut this = Self {
            columns,
            label_touched: !item.label.is_empty(),
            auto_width: item.width == 0.,
            width: if item.width > 0. { item.width } else { 70. },
            position: item.position.clone(),
            wrap: item.wrap,
            border: item.border.clone(),
            markdown,
            index,
            dir,
            borders,
            pictures,
            caption,
            label,
            names: Vec::new(),
            mentions,
            crop: None,
            error: None,
            item,
            _subs,
        };
        this.sync_names(cx);
        this
    }

    fn path(&self, src: &str) -> Option<PathBuf> {
        render::doc::image_path(self.dir.as_deref()?, src)
    }

    /// A name field for each picture file shown, keeping those typed in.
    fn sync_names(&mut self, cx: &mut Context<Self>) {
        let mut old = std::mem::take(&mut self.names);
        let mut seen = Vec::new();
        for p in &self.pictures {
            if seen.contains(&p.src) {
                continue;
            }
            seen.push(p.src.clone());
            let entry = match old.iter().position(|n| n.0 == p.src) {
                Some(i) => old.remove(i),
                None => {
                    let (stem, ext) = split_name(&p.src);
                    let f = cx.new(|cx| {
                        let mut f = TextField::new("File name", cx);
                        f.set_text(&stem, cx);
                        f
                    });
                    (p.src.clone(), ext, f)
                }
            };
            self.names.push(entry);
        }
        cx.notify();
    }

    /// A figure becoming a grid gets up to 3 pictures to a row.
    fn pictures_changed(&mut self, was: usize, cx: &mut Context<Self>) {
        let n = self.pictures.len();
        if was == 1 && n > 1 {
            let c = n.min(3).to_string();
            self.columns.update(cx, |f, cx| f.set_text(&c, cx));
        }
        self.sync_names(cx);
    }

    /// The pictures to each row in turn, as typed; empty for the default.
    fn column_counts(&self, cx: &gpui::App) -> Vec<usize> {
        blocks::grid_columns(self.columns.read(cx).text())
    }

    fn add(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(dir) = self.dir.clone() else {
            self.error = Some("Save the document first: its pictures go in its folder.".into());
            return cx.notify();
        };
        match add_files(&dir, &paths) {
            Ok(srcs) => {
                let was = self.pictures.len();
                self.pictures.extend(srcs.into_iter().map(|src| Picture {
                    src,
                    alt: String::new(),
                }));
                self.pictures_changed(was, cx);
            }
            Err(e) => {
                self.error = Some(e);
                cx.notify();
            }
        }
    }

    fn replace(&mut self, i: usize, cx: &mut Context<Self>) {
        choose(false, cx, move |this, paths, cx| {
            let Some(dir) = this.dir.clone() else { return };
            match add_files(&dir, &paths) {
                Ok(srcs) => {
                    if let (Some(src), Some(p)) =
                        (srcs.into_iter().next(), this.pictures.get_mut(i))
                    {
                        p.src = src;
                    }
                    this.sync_names(cx);
                }
                Err(e) => {
                    this.error = Some(e);
                    cx.notify();
                }
            }
        });
    }

    fn can_crop(&self, src: &str) -> bool {
        let lower = src.to_lowercase();
        !lower.ends_with(".svg") && !lower.ends_with(".webp") && self.path(src).is_some()
    }

    fn start_crop(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(path) = self.pictures.get(index).and_then(|p| self.path(&p.src)) else {
            return;
        };
        match image::image_dimensions(&path) {
            Ok(natural) => {
                self.crop = Some(Crop {
                    index,
                    path,
                    natural,
                    rect: WHOLE,
                    drag: None,
                    stage: Rc::new(Cell::new(Bounds::default())),
                })
            }
            Err(e) => self.error = Some(format!("Can't crop this picture: {e}")),
        }
        cx.notify();
    }

    fn crop_down(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = &mut self.crop else { return };
        let (px_, py) = c.point(e.position);
        let r = c.rect;
        let inside = px_ > r.x && px_ < r.x + r.w && py > r.y && py < r.y + r.h;
        if inside && r != WHOLE {
            c.drag = Some(Drag::Offset(px_ - r.x, py - r.y));
        } else {
            c.rect = Rect {
                x: px_,
                y: py,
                w: 0.,
                h: 0.,
            };
            c.drag = Some(Drag::Anchor(px_, py));
        }
        cx.notify();
    }

    fn crop_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = &mut self.crop else { return };
        let (x, y) = c.point(e.position);
        match c.drag {
            Some(Drag::Anchor(ax, ay)) => {
                c.rect = Rect {
                    x: ax.min(x),
                    y: ay.min(y),
                    w: (x - ax).abs(),
                    h: (y - ay).abs(),
                }
            }
            Some(Drag::Offset(ox, oy)) => {
                let r = c.rect;
                c.rect.x = (x - ox).clamp(0., 1. - r.w);
                c.rect.y = (y - oy).clamp(0., 1. - r.h);
            }
            None => return,
        }
        cx.notify();
    }

    /// A click without a drag keeps the whole picture.
    fn crop_up(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = &mut self.crop {
            c.drag = None;
            if c.rect.w == 0. || c.rect.h == 0. {
                c.rect = WHOLE;
            }
            cx.notify();
        }
    }

    fn crop_done(&mut self, cx: &mut Context<Self>) {
        let (Some(c), Some(dir)) = (self.crop.take(), self.dir.clone()) else {
            return;
        };
        let src = self.pictures[c.index].src.clone();
        match files::crop_image(&dir, &src, c.pixels()) {
            Ok(new) => {
                self.pictures[c.index].src = new;
                self.sync_names(cx);
            }
            Err(e) => self.error = Some(format!("Couldn't crop the picture: {e}")),
        }
        cx.notify();
    }

    /// Renames picture files given new names, then the new Markdown; None (with the error
    /// shown) if they couldn't be renamed.
    fn write(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let names: Vec<(String, String)> = self
            .names
            .iter()
            .filter_map(|(src, ext, f)| {
                let n = f.read(cx).text().trim().to_string();
                (!n.is_empty() && n != split_name(src).0)
                    .then(|| (src.clone(), format!("{n}{ext}")))
            })
            .collect();
        let renamed = match (&self.dir, names.is_empty()) {
            (_, true) => Vec::new(),
            (Some(dir), false) => match files::rename_images(dir, &names) {
                Ok(r) => r,
                Err(e) => {
                    self.error = Some(format!("Couldn't rename the picture: {e}"));
                    cx.notify();
                    return None;
                }
            },
            (None, false) => Vec::new(),
        };
        for p in &mut self.pictures {
            if let Some((_, new)) = renamed.iter().find(|r| r.0 == p.src) {
                p.src = new.clone();
            }
        }
        let names = std::mem::take(&mut self.names);
        self.names = names
            .into_iter()
            .map(|(src, ext, f)| {
                let src = renamed
                    .iter()
                    .find(|r| r.0 == src)
                    .map_or(src, |r| r.1.clone());
                (src, ext, f)
            })
            .collect();
        let spec = FigureSpec {
            pictures: self.pictures.clone(),
            caption: self.caption.read(cx).text().trim().to_string(),
            label: self.label.read(cx).text().trim().to_string(),
            width: if self.auto_width { 0. } else { self.width },
            position: self.position.clone(),
            wrap: self.wrap,
            columns: self.column_counts(cx),
            border: self.border.clone(),
        };
        Some(items::set_figure(
            &self.markdown,
            &self.item,
            &spec,
            &renamed,
        ))
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if let Some(new) = self.write(cx) {
            cx.emit(apply(&self.markdown, &new, None));
            cx.emit(DialogEvent::Close);
        }
    }

    /// Writes the figure, the cursor in its caption where it is in the field, then sends `then`
    /// (to open the Footnote or Citation dialog there).
    fn open_in_caption(&mut self, then: DialogEvent, cx: &mut Context<Self>) {
        if self.caption.read(cx).text().trim().is_empty() {
            return;
        }
        let at = caret(self.caption.read(cx));
        let Some(new) = self.write(cx) else { return };
        let cursor = items::scan(&new)
            .items
            .get(self.index)
            .map(|x| x.range.start + items::figure_caret(&FigureSpec::from(x), at));
        let (range, text) = items::diff(&self.markdown, &new);
        cx.emit(DialogEvent::Apply {
            range,
            text,
            cursor,
        });
        cx.emit(then);
        cx.emit(DialogEvent::Close);
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        let new = items::delete_block(&self.markdown, self.item.range.clone());
        cx.emit(apply(&self.markdown, &new, None));
        cx.emit(DialogEvent::Close);
    }

    fn render_crop(&self, c: &Crop, cx: &mut Context<Self>) -> gpui::Div {
        let t = theme();
        let (nw, nh) = (c.natural.0.max(1) as f32, c.natural.1.max(1) as f32);
        let scale = (560. / nw).min(300. / nh).min(1.);
        let r = c.rect;
        let whole = r == WHOLE;
        let (_, _, pw, ph) = c.pixels();
        let stage = c.stage.clone();
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .id("crop-stage")
                    .relative()
                    .w(px(nw * scale))
                    .h(px(nh * scale))
                    .cursor_crosshair()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::crop_down))
                    .on_mouse_move(cx.listener(Self::crop_move))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.crop_up(cx)),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.crop_up(cx)),
                    )
                    .child(img(c.path.clone()).absolute().size_full())
                    .child(
                        canvas(move |bounds, _, _| stage.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(relative(r.x))
                            .top(relative(r.y))
                            .w(relative(r.w))
                            .h(relative(r.h))
                            .border_2()
                            .border_color(t.accent)
                            .when(!whole, |d| d.bg(t.accent.opacity(0.15))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .text_color(t.muted)
                            .child(if whole {
                                "Drag over the picture to choose the part to keep.".to_string()
                            } else {
                                format!("{pw} × {ph} px")
                            }),
                    )
                    .child(
                        disabled(btn("crop-reset", "Reset", false), whole)
                            .tooltip(tooltip("Reset: select the whole picture again"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(c) = &mut this.crop {
                                    c.rect = WHOLE;
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        btn("crop-cancel", "Cancel", false)
                            .tooltip(tooltip("Cancel: leave the picture as it is"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.crop = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        disabled(btn("crop-ok", "Crop", true), whole || pw < 1 || ph < 1)
                            .tooltip(tooltip("Crop: keep only the selected area"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !whole && pw > 0 && ph > 0 {
                                    this.crop_done(cx)
                                }
                            })),
                    ),
            )
    }

    /// Picture `i`; in a grid, one of a row with room for `room`.
    fn render_picture(
        &self,
        i: usize,
        p: &Picture,
        grid: bool,
        room: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let t = theme();
        let n = self.pictures.len();
        let shown = match self.path(&p.src) {
            Some(path) => img(path)
                .w_full()
                .max_h(px(if grid { 140. } else { 220. }))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .p(px(if grid { 16. } else { 30. }))
                .text_size(px(11.5))
                .text_color(t.muted)
                .child(format!(
                    "{}: {}",
                    if grid {
                        "Not found"
                    } else {
                        "Picture not found"
                    },
                    p.src
                ))
                .into_any_element(),
        };
        let cell_tool = |id: &'static str, name: &str, tip: &'static str, off: bool| {
            div()
                .id((id, i))
                .flex()
                .items_center()
                .justify_center()
                .size(px(22.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .when(off, |d| d.opacity(0.35).cursor_default())
                .child(icon(name).size(px(14.)))
                .tooltip(tooltip(tip))
        };
        let can_crop = self.can_crop(&p.src);
        div()
            .id(("figure-pic", i))
            .group("figure-cell")
            .relative()
            .when(grid, |d| {
                d.w(relative(1. / room as f32))
                    .p(px(4.))
                    .flex()
                    .justify_center()
            })
            .child(shown)
            .when(grid, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(4.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .invisible()
                        .group_hover("figure-cell", |s| s.visible())
                        .child(
                            div()
                                .flex()
                                .gap(px(1.))
                                .p(px(2.))
                                .rounded(px(8.))
                                .bg(t.surface)
                                .border_1()
                                .border_color(t.border)
                                .child(
                                    cell_tool(
                                        "pic-earlier",
                                        "chevron-left",
                                        "Move earlier",
                                        i == 0,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            if i > 0 {
                                                this.pictures.swap(i, i - 1);
                                                cx.notify();
                                            }
                                        },
                                    )),
                                )
                                .child(
                                    cell_tool(
                                        "pic-later",
                                        "chevron-right",
                                        "Move later",
                                        i + 1 == n,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            if i + 1 < this.pictures.len() {
                                                this.pictures.swap(i, i + 1);
                                                cx.notify();
                                            }
                                        },
                                    )),
                                )
                                .child(
                                    cell_tool("pic-replace", "image-up", "Replace picture", false)
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| this.replace(i, cx)),
                                        ),
                                )
                                .child(
                                    cell_tool("pic-crop", "crop", "Crop picture", !can_crop)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if can_crop {
                                                this.start_crop(i, cx)
                                            }
                                        })),
                                )
                                .child(
                                    cell_tool("pic-remove", "x", "Remove from the grid", false)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let was = this.pictures.len();
                                            this.pictures.remove(i);
                                            this.pictures_changed(was, cx);
                                        })),
                                ),
                        ),
                )
            })
    }
}

impl Render for FigureDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let grid = self.pictures.len() > 1;
        let number = self.item.number;
        let cropping = self.crop.is_some();
        // The picture, or the grid, as placed.
        let frame = div()
            .when(!self.auto_width, |d| {
                d.w(relative(self.width as f32 / 100.))
            })
            .when(self.auto_width && grid, |d| d.w_full())
            .when(!self.border.is_empty(), |d| {
                let d = d.p(px(2.));
                match self.border.as_str() {
                    "rounded" => d.border_1().border_color(t.border_strong).rounded(px(8.)),
                    "shadow" => d.shadow_md(),
                    _ => d.border_1().border_color(t.border_strong),
                }
            })
            .map(|d| {
                if grid {
                    let pictures = self.pictures.clone();
                    let rows = blocks::grid_rows(&self.column_counts(cx), pictures.len());
                    let mut i = 0;
                    d.flex().flex_col().children(rows.into_iter().map(|room| {
                        let start = i;
                        i = (i + room).min(pictures.len());
                        div().flex().items_center().children(
                            pictures[start..i]
                                .iter()
                                .enumerate()
                                .map(|(j, p)| self.render_picture(start + j, p, true, room, cx)),
                        )
                    }))
                } else {
                    let p = self.pictures.first().cloned().unwrap_or_default();
                    d.child(self.render_picture(0, &p, false, 1, cx))
                }
            });
        let pic = div()
            .id("figure-drop")
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(12.))
            .rounded(px(12.))
            .bg(t.panel)
            .border_1()
            .border_color(t.border)
            .map(|d| match self.position.as_str() {
                "left" => d.items_start(),
                "right" => d.items_end(),
                _ => d.items_center(),
            })
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.border_color(t.accent))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.add(paths.paths().to_vec(), cx)
            }))
            .map(|d| match &self.crop {
                Some(c) => d.child(self.render_crop(c, cx)),
                None => d.child(frame).child(
                    div()
                        .self_center()
                        .text_size(px(11.5))
                        .text_color(t.muted)
                        .child("Drag pictures here to add them to the figure"),
                ),
            });

        let names =
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .children(self.names.iter().enumerate().map(|(i, (src, ext, f))| {
                    let path = self.path(src).filter(|p| p.exists());
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(input(f).flex_1())
                        .child(div().text_color(t.muted).child(ext.clone()))
                        .child(
                            disabled(icon_btn(("fig-reveal", i), "folder", ""), path.is_none())
                                .tooltip(tooltip("Show in Finder"))
                                .on_click(move |_, _, cx| {
                                    if let Some(p) = &path {
                                        cx.reveal_path(p);
                                    }
                                }),
                        )
                }));
        let n_mentions = self.mentions.len();
        let label_hint: SharedString = match n_mentions {
            0 => "Used by cross-references.".into(),
            1 => "Referenced 1 time; renaming updates them.".into(),
            n => format!("Referenced {n} times; renaming updates them.").into(),
        };
        let size = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(30.))
            .child(
                check(
                    "fig-auto-width",
                    if grid { "Full width" } else { "Natural" },
                    self.auto_width,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.auto_width = !this.auto_width;
                    cx.notify();
                })),
            )
            .child(
                segs()
                    .when(self.auto_width, |d| d.opacity(0.4))
                    .child(
                        seg("fig-narrower", "−", false)
                            .tooltip(tooltip("Narrower"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.auto_width = false;
                                this.width = (this.width - 5.).max(10.);
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .w(px(44.))
                            .flex()
                            .justify_center()
                            .child(if self.auto_width {
                                String::new()
                            } else {
                                format!("{}%", self.width.round())
                            }),
                    )
                    .child(
                        seg("fig-wider", "+", false)
                            .tooltip(tooltip("Wider"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.auto_width = false;
                                this.width = (this.width + 5.).min(100.);
                                cx.notify();
                            })),
                    ),
            );
        let position = |id: &'static str, value: &'static str, name: &str, tip: &'static str| {
            seg(id, icon(name).size(px(15.)), self.position == value)
                .tooltip(tooltip(tip))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.position = value.into();
                    if value.is_empty() {
                        this.wrap = false;
                    }
                    cx.notify();
                }))
        };
        let positions = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                segs()
                    .child(position("fig-left", "left", "align-left", "Position: left"))
                    .child(position(
                        "fig-center",
                        "",
                        "align-center",
                        "Position: centered",
                    ))
                    .child(position(
                        "fig-right",
                        "right",
                        "align-right",
                        "Position: right",
                    )),
            )
            .child(
                check("fig-wrap", "Wrap text around it", self.wrap).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.wrap = !this.wrap;
                        if this.wrap && this.position.is_empty() {
                            this.position = "left".into();
                        }
                        cx.notify();
                    },
                )),
            );
        let borders = segs()
            .flex_wrap()
            .child(
                seg("fig-border-none", "None", self.border.is_empty()).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.border.clear();
                        cx.notify();
                    },
                )),
            )
            .children(self.borders.iter().enumerate().map(|(i, (id, name))| {
                let id = id.clone();
                seg(("fig-border", i), name.clone(), self.border == id).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.border = id.clone();
                        cx.notify();
                    },
                ))
            }));
        let bad_columns =
            !self.columns.read(cx).text().trim().is_empty() && self.column_counts(cx).is_empty();
        let n = self.pictures.len();
        let current = blocks::grid_rows(&self.column_counts(cx), n);
        let layout = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                segs()
                    .flex_wrap()
                    .children(layouts(n).into_iter().enumerate().map(|(i, rows)| {
                        let on = rows == current;
                        let text = layout_text(&rows);
                        let mut left = n;
                        // A thumbnail: a box for each picture, room left in a row kept empty.
                        let thumb = div()
                            .w(px(30.))
                            .h(px(22.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .children(rows.iter().map(|&room| {
                                let filled = room.min(left);
                                left -= filled;
                                div().flex_1().flex().gap(px(2.)).children((0..room).map(
                                    move |k| {
                                        div().flex_1().rounded(px(2.)).when(k < filled, |d| {
                                            d.bg(if on { t.accent } else { t.border_strong })
                                        })
                                    },
                                ))
                            }));
                        seg(("fig-layout", i), thumb, on)
                            .h(px(30.))
                            .tooltip(tooltip(format!("Pictures per row: {text}")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.columns.update(cx, |f, cx| f.set_text(&text, cx));
                                cx.notify();
                            }))
                    })),
            )
            .child(input(&self.columns).w(px(90.)));
        let empty_caption = self.caption.read(cx).text().trim().is_empty();
        let this = cx.entity().downgrade();
        let on_add = move |citation: bool, _: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |this, cx| this.open_in_caption(add_event(citation), cx))
                .ok();
        };
        let main = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(pic)
            .when(grid && !cropping, |d| {
                d.child(field(
                    "Layout",
                    layout,
                    Some(if bad_columns {
                        "Use whole numbers apart by commas, like 2, 1.".into()
                    } else {
                        "Or type the pictures per row in turn; the last repeats. 2, 1 puts two side by side, then one full width.".into()
                    }),
                ))
            })
            .child(field(
                "Caption",
                caption_row(&self.caption, empty_caption, on_add),
                Some(format!(
                    "Shown under the {} as “Figure {number}: …”. *Italic* and **bold** work here.",
                    if grid { "pictures" } else { "picture" }
                ).into()),
            ))
            .child(field(
                if self.names.len() > 1 { "File names" } else { "File name" },
                names,
                Some("Renames the file in the document's folder, wherever it's shown.".into()),
            ))
            .child(
                div()
                    .flex()
                    .gap(px(14.))
                    .child(field("Reference name", input(&self.label), Some(label_hint)).flex_1())
                    .child(
                        field(
                            "Size",
                            size,
                            Some(format!(
                                "Of the text width. You can also drag the {} corner in the editor.",
                                if grid { "grid's" } else { "picture's" }
                            ).into()),
                        )
                        .flex_1(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(14.))
                    .child(
                        field(
                            "Position",
                            positions,
                            Some(if self.position.is_empty() {
                                "Turning on wrap moves it to the left.".into()
                            } else {
                                "The paragraphs after it flow beside it, then on below.".into()
                            }),
                        )
                        .flex_1(),
                    )
                    .child(
                        field("Border", borders, Some("Around each picture. Some templates add their own.".into()))
                            .flex_1(),
                    ),
            )
            .when_some(self.error.clone(), |d, e| d.child(div().text_color(t.danger).child(e)));

        let label_now = self.item.label.clone();
        let aside = div()
            .id("figure-mentions")
            .w(px(250.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.))
            .max_h(px(560.))
            .overflow_y_scroll()
            .pl(px(18.))
            .border_l_1()
            .border_color(t.border)
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(t.muted)
                    .child("Referenced in the text"),
            )
            .children(self.mentions.iter().enumerate().map(|(i, (r, e))| {
                let at = r.start;
                card(("figure-mention", i))
                    .tooltip(tooltip("Go to this reference"))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(DialogEvent::GoTo(at));
                        cx.emit(DialogEvent::Close);
                    }))
                    .child(excerpt(e, format!("Figure {number}")))
            }))
            .when(self.mentions.is_empty(), |d| {
                d.child(div().text_size(px(12.)).text_color(t.muted).child(if label_now.is_empty() {
                    "Give the figure a reference name, then add cross-references to it (Figures & Tables → Cross-reference).".to_string()
                } else {
                    format!("Nothing in the text refers to Figure {number} yet.")
                }))
            });

        let crop_off = self.pictures.first().is_none_or(|p| !self.can_crop(&p.src)) || cropping;
        let start = self.item.range.start;
        let mut buttons = vec![
            icon_btn("fig-delete", "trash-2", "")
                .text_color(t.danger)
                .tooltip(tooltip("Delete figure"))
                .on_click(cx.listener(|this, _, _, cx| this.remove(cx)))
                .into_any_element(),
        ];
        if !grid {
            buttons.push(
                disabled(icon_btn("fig-replace", "image-up", "Replace…"), cropping)
                    .tooltip(tooltip("Replace picture"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !cropping {
                            this.replace(0, cx)
                        }
                    }))
                    .into_any_element(),
            );
            buttons.push(
                disabled(icon_btn("fig-crop", "crop", "Crop…"), crop_off)
                    .tooltip(tooltip("Crop picture"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !crop_off {
                            this.start_crop(0, cx)
                        }
                    }))
                    .into_any_element(),
            );
        }
        buttons.extend([
            disabled(icon_btn("fig-add", "image-plus", "Add more…"), cropping)
                .tooltip(tooltip(if grid {
                    "Add pictures to the grid"
                } else {
                    "Add pictures beside this one, as a grid"
                }))
                .on_click(cx.listener(move |_, _, _, cx| {
                    if !cropping {
                        choose(true, cx, |this, paths, cx| this.add(paths, cx))
                    }
                }))
                .into_any_element(),
            icon_btn("fig-goto", "locate-fixed", "Go to")
                .tooltip(tooltip("Go to the figure in the text"))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(DialogEvent::GoTo(start));
                    cx.emit(DialogEvent::Close);
                }))
                .into_any_element(),
            div().flex_1().into_any_element(),
            btn("fig-cancel", "Cancel", false)
                .tooltip(tooltip("Cancel (Esc)"))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                .into_any_element(),
            btn("fig-done", "Done", true)
                .tooltip(tooltip("Done (↩)"))
                .on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                .into_any_element(),
        ]);

        modal(
            "figure-dialog",
            &format!("Figure {number}"),
            cx.listener(|_, _: &(), _, cx| cx.emit(DialogEvent::Close)),
            div()
                .w(px(900.))
                .flex()
                .flex_col()
                .font_family(UI_FONT)
                // The row inside the scroller: a flex row scrolled itself stretches its
                // children to its own height, so nothing ever overflows it.
                .child(
                    div()
                        .id("figure-body")
                        .max_h(px(600.))
                        .overflow_y_scroll()
                        .child(div().flex().gap(px(18.)).child(main).child(aside)),
                )
                .child(footer(buttons)),
        )
        .on_submit(cx.listener(|this, _: &(), _, cx| this.submit(cx)))
    }
}
