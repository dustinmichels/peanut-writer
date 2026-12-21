//! Insert Picture: pictures dropped or chosen go into the document's `images/` folder as a new
//! figure; two or more make a grid.

use std::path::{Path, PathBuf};

use gpui::{Context, EventEmitter, ExternalPaths, PathPromptOptions, Window, div, prelude::*, px};
use render::items::{FigureSpec, Picture, figure_markdown};
use theme::{UI_FONT, theme};

use super::{DialogEvent, btn, files, footer};
use crate::ui::{icon, modal, tooltip};

/// A new figure's Markdown for pictures already in the document's folder.
pub fn new_figure(srcs: &[String]) -> String {
    let grid = srcs.len() > 1;
    figure_markdown(&FigureSpec {
        pictures: srcs
            .iter()
            .map(|src| Picture {
                src: src.clone(),
                alt: String::new(),
            })
            .collect(),
        width: if grid { 0. } else { 70. },
        columns: srcs.len().min(3),
        ..Default::default()
    })
}

/// Copies picture files into `dir`'s `images/`: their srcs, or the first error.
pub fn add_files(dir: &Path, paths: &[PathBuf]) -> Result<Vec<String>, String> {
    paths
        .iter()
        .map(|p| files::add_image_file(dir, p).map_err(|e| e.to_string()))
        .collect()
}

/// Asks for picture files; `then` gets them (not called when cancelled).
pub(super) fn choose<T: 'static>(
    multiple: bool,
    cx: &mut Context<T>,
    then: impl FnOnce(&mut T, Vec<PathBuf>, &mut Context<T>) + 'static,
) {
    let rx = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple,
        prompt: Some(
            if multiple {
                "Insert Pictures"
            } else {
                "Insert Picture"
            }
            .into(),
        ),
    });
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(Some(paths))) = rx.await {
            this.update(cx, |this, cx| then(this, paths, cx)).ok();
        }
    })
    .detach();
}

pub struct InsertPictureDialog {
    /// The document's folder; none while untitled.
    dir: Option<PathBuf>,
    error: Option<String>,
}

impl EventEmitter<DialogEvent> for InsertPictureDialog {}

impl InsertPictureDialog {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir, error: None }
    }

    fn insert(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(dir) = &self.dir else {
            self.error = Some("Save the document first: its pictures go in its folder.".into());
            return cx.notify();
        };
        match add_files(dir, &paths) {
            Ok(srcs) if !srcs.is_empty() => {
                cx.emit(DialogEvent::Insert {
                    text: new_figure(&srcs),
                    cursor: None,
                });
                cx.emit(DialogEvent::Close);
            }
            Ok(_) => {}
            Err(e) => {
                self.error = Some(e);
                cx.notify();
            }
        }
    }
}

impl Render for InsertPictureDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        modal(
            "picture-dialog",
            "Insert Picture",
            cx.listener(|_, _: &(), _, cx| cx.emit(DialogEvent::Close)),
            div()
                .w(px(460.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .font_family(UI_FONT)
                .child(
                    div()
                        .id("figure-drop")
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(8.))
                        .p(px(28.))
                        .rounded(px(12.))
                        .border_1()
                        .border_dashed()
                        .border_color(t.border_strong)
                        .bg(t.panel)
                        .drag_over::<ExternalPaths>(move |s, _, _, _| s.border_color(t.accent))
                        .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                            this.insert(paths.paths().to_vec(), cx)
                        }))
                        .child(icon("image-plus").size(px(32.)))
                        .child("Drag pictures here, or choose them from a folder.")
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(t.muted)
                                .child("Two or more make a grid."),
                        ),
                )
                .when_some(self.error.clone(), |d, e| {
                    d.child(div().text_color(t.danger).child(e))
                })
                .child(footer([
                    div().flex_1().into_any_element(),
                    btn("picture-cancel", "Cancel", false)
                        .tooltip(tooltip("Cancel (Esc)"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                        .into_any_element(),
                    btn("picture-choose", "Choose…", true)
                        .tooltip(tooltip("Choose pictures (↩)"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            choose(true, cx, |this, paths, cx| this.insert(paths, cx))
                        }))
                        .into_any_element(),
                ])),
        )
        .on_submit(cx.listener(|_, _: &(), _, cx| {
            choose(true, cx, |this, paths, cx| this.insert(paths, cx))
        }))
    }
}
