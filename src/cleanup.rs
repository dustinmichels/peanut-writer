//! Cleanup: pictures in the document's `images/` folder that nothing shows (moved to the Trash)
//! and sources in its `Name.bib` it doesn't cite (deleted), each picked in `CleanupDialog`.

use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
};

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, SharedString, Window, div,
    img, prelude::*, px,
};
use theme::{UI_FONT, theme};

use crate::ui::{icon, modal, tooltip};

const PICTURE_EXTS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "svg", "webp"];

/// The pictures in the `images/` folder beside `md` (sorted) that `text` (the editor's, maybe
/// unsaved) doesn't show, nor any other document in the folder, nor a named version (versions use
/// the same folder). Backups don't count: they keep their own copies.
pub fn unused_pictures(md: &Path, text: &str) -> io::Result<Vec<PathBuf>> {
    let Some(dir) = md.parent() else {
        return Ok(Vec::new());
    };
    let entries = match std::fs::read_dir(dir.join("images")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        r => r?,
    };
    let mut shown = crate::document::pictures(text, dir);
    let mut others = md_files(dir)?;
    if let Ok(vs) = std::fs::read_dir(dir.join(crate::versions::FOLDER)) {
        for v in vs.flatten() {
            others.extend(md_files(&v.path()).unwrap_or_default());
        }
    }
    let current = file_id(md);
    for p in others {
        if current.is_some() && file_id(&p) == current {
            continue; // `text` is what it holds now
        }
        shown.extend(crate::document::pictures(
            &std::fs::read_to_string(&p)?,
            dir,
        ));
    }
    // Compared as files: macOS ignores case in names, and a reference can go through a link.
    let used: HashSet<_> = shown.iter().filter_map(|p| file_id(p)).collect();
    let mut unused: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| PICTURE_EXTS.contains(&e.to_ascii_lowercase().as_str()))
                && p.is_file()
                && file_id(p).is_some_and(|id| !used.contains(&id))
        })
        .collect();
    unused.sort();
    Ok(unused)
}

fn md_files(dir: &Path) -> io::Result<Vec<PathBuf>> {
    Ok(std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "md") && p.is_file())
        .collect())
}

fn file_id(p: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()))
}

/// Moves `pictures` (as `unused_pictures` lists them for `md`) to the Trash, where they can be put
/// back from. Refuses any file outside the document's `images/` folder.
pub fn trash_pictures(md: &Path, pictures: &[PathBuf]) -> Result<(), String> {
    let images = md.parent().map(|d| d.join("images"));
    for p in pictures {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
        let inside = p.parent() == images.as_deref()
            && name.as_deref().is_some_and(|n| n != "." && n != "..");
        let name = name.unwrap_or_else(|| p.display().to_string());
        if !inside {
            return Err(format!("{name} isn't in the images folder"));
        }
        trash(p).map_err(|e| format!("moving {name} to the Trash: {e}"))?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn trash(p: &Path) -> Result<(), String> {
    use objc2_foundation::{NSFileManager, NSURL};
    let url = NSURL::from_file_path(p).ok_or("not a file path")?;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| e.localizedDescription().to_string())
}

#[cfg(not(target_os = "macos"))]
fn trash(_: &Path) -> Result<(), String> {
    Err("moving files to the Trash needs macOS".into())
}

/// The entries of `src` that `text` doesn't cite: key and title.
fn unused_entries(src: &[u8], text: &str) -> Vec<(String, String)> {
    let mut d = render::doc::parse(text, None);
    let mut cited = HashSet::new();
    render::doc::walk(&mut d.blocks, &mut |_| {}, &mut |x| {
        cited.extend(x.cites.iter().map(|c| c.key.clone()))
    });
    let mut out: Vec<(String, String)> = Vec::new();
    for (k, r) in render::doc::bib_entries(src) {
        if !cited.contains(&k) && !out.iter().any(|(o, _)| *o == k) {
            out.push((k, title(&String::from_utf8_lossy(&src[r]))));
        }
    }
    out
}

fn read_bib(bib: &Path) -> io::Result<Vec<u8>> {
    match std::fs::read(bib) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        r => r,
    }
}

/// An entry's `title` field, without its braces or quotes ("" if it has none).
fn title(entry: &str) -> String {
    let lower = entry.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("title").map(|i| from + i) {
        from = i + 5;
        let before = lower[..i].chars().next_back();
        let rest = lower[from..].trim_start();
        if before.is_some_and(|c| c.is_alphanumeric()) || !rest.starts_with('=') {
            continue;
        }
        let value = entry[entry.len() - rest.len() + 1..].trim_start();
        let close = match value.chars().next() {
            Some('{') => '}',
            Some('"') => '"',
            _ => return String::new(),
        };
        let mut depth = 0;
        for (j, c) in value.char_indices().skip(1) {
            match c {
                '{' => depth += 1,
                '}' if depth > 0 => depth -= 1,
                c if c == close && depth == 0 => {
                    let words: Vec<&str> = value[1..j].split(['{', '}']).collect();
                    return words
                        .concat()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                }
                _ => {}
            }
        }
        return String::new();
    }
    String::new()
}

/// Deletes the entries of `keys` from `bib`, keeping every other byte as it was (and the blank
/// space after a deleted entry going with it).
pub fn remove_sources(bib: &Path, keys: &[String]) -> io::Result<()> {
    let src = read_bib(bib)?;
    let out = without_entries(&src, keys);
    if out != src {
        crate::atomicfile::write(bib, &out)?;
    }
    Ok(())
}

fn without_entries(src: &[u8], keys: &[String]) -> Vec<u8> {
    let mut out = Vec::with_capacity(src.len());
    let mut at = 0;
    for (k, r) in render::doc::bib_entries(src) {
        if !keys.contains(&k) {
            continue;
        }
        out.extend_from_slice(&src[at..r.start]);
        at = r.end;
        while src.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
    }
    if at == src.len() && at > 0 {
        // The last entry went: end at the one before it, as the file did.
        let end = out
            .iter()
            .rposition(|c| !c.is_ascii_whitespace())
            .map_or(0, |i| i + 1);
        out.truncate(end);
        if end > 0 && src.last() == Some(&b'\n') {
            out.push(b'\n');
        }
    } else {
        out.extend_from_slice(&src[at..]);
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
pub enum CleanupTab {
    Pictures,
    Sources,
}

pub enum CleanupEvent {
    /// Pictures were moved to the Trash or sources deleted from `Name.bib` (which then changed).
    Done {
        trashed: Vec<PathBuf>,
        removed_keys: Vec<String>,
    },
    Close,
}

pub struct CleanupDialog {
    focus: FocusHandle,
    md: PathBuf,
    tab: CleanupTab,
    /// Each unused picture, and whether it's picked.
    pictures: Vec<(PathBuf, bool)>,
    /// Each unused source: key, title, picked.
    sources: Vec<(String, String, bool)>,
    /// The row ↑↓ highlight, which Space checks or unchecks.
    row: usize,
    error: Option<String>,
}

impl EventEmitter<CleanupEvent> for CleanupDialog {}

impl Focusable for CleanupDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl CleanupDialog {
    /// Lists what nothing uses in the saved document `md`, given the editor's `text`, all picked.
    pub fn new(
        md: PathBuf,
        text: &str,
        tab: CleanupTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut error = None;
        let pictures = unused_pictures(&md, text)
            .map_err(|e| error = Some(format!("Unused pictures: {e}")))
            .unwrap_or_default();
        let sources = read_bib(&crate::document::sidecar(&md, "bib"))
            .map(|b| unused_entries(&b, text))
            .map_err(|e| error = Some(format!("Unused sources: {e}")))
            .unwrap_or_default();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            focus,
            md,
            tab,
            pictures: pictures.into_iter().map(|p| (p, true)).collect(),
            sources: sources.into_iter().map(|(k, t)| (k, t, true)).collect(),
            row: 0,
            error,
        }
    }

    fn picked(&self) -> usize {
        match self.tab {
            CleanupTab::Pictures => self.pictures.iter().filter(|p| p.1).count(),
            CleanupTab::Sources => self.sources.iter().filter(|s| s.2).count(),
        }
    }

    fn toggle(&mut self, i: usize, cx: &mut Context<Self>) {
        match self.tab {
            CleanupTab::Pictures => self.pictures[i].1 ^= true,
            CleanupTab::Sources => self.sources[i].2 ^= true,
        }
        self.row = i;
        cx.notify();
    }

    /// ↑↓ move among the rows, Space checks one, ⌘↩ removes the checked.
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let n = match self.tab {
            CleanupTab::Pictures => self.pictures.len(),
            CleanupTab::Sources => self.sources.len(),
        };
        match e.keystroke.key.as_str() {
            "enter" if e.keystroke.modifiers.platform => return self.remove(cx),
            "down" if n > 0 => self.row = (self.row + 1).min(n - 1),
            "up" => self.row = self.row.saturating_sub(1),
            "space" if self.row < n => return self.toggle(self.row, cx),
            _ => return,
        }
        cx.notify();
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        if self.picked() == 0 {
            return;
        }
        let (mut trashed, mut removed_keys) = (Vec::new(), Vec::new());
        let result = match self.tab {
            CleanupTab::Pictures => {
                trashed = self
                    .pictures
                    .iter()
                    .filter(|p| p.1)
                    .map(|p| p.0.clone())
                    .collect();
                trash_pictures(&self.md, &trashed).map_err(|e| format!("Unused pictures: {e}"))
            }
            CleanupTab::Sources => {
                removed_keys = self
                    .sources
                    .iter()
                    .filter(|s| s.2)
                    .map(|s| s.0.clone())
                    .collect();
                remove_sources(&crate::document::sidecar(&self.md, "bib"), &removed_keys)
                    .map_err(|e| format!("Unused sources: {e}"))
            }
        };
        match result {
            Ok(()) => cx.emit(CleanupEvent::Done {
                trashed,
                removed_keys,
            }),
            Err(e) => {
                self.error = Some(e);
                cx.notify();
            }
        }
    }
}

impl Render for CleanupDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let tab_button = |id: &'static str, label: &str, tab: CleanupTab, on: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(14.))
                .py(px(5.))
                .rounded(px(7.))
                .cursor_pointer()
                .when(on, |d| d.bg(t.active).text_color(t.roast))
                .child(icon(if tab == CleanupTab::Pictures {
                    "image-off"
                } else {
                    "book-x"
                }))
                .child(label.to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tab = tab;
                    this.row = 0;
                    cx.notify();
                }))
        };
        let (lead, empty, confirm, tip) = match self.tab {
            CleanupTab::Pictures => (
                "Neither this document nor any other document or version in its folder shows these pictures. They'll go to the Trash, where you can put them back from.",
                "Every picture in the images folder is in use.",
                "Move to Trash",
                "Move the checked pictures to the Trash (⌘↩)",
            ),
            CleanupTab::Sources => (
                "The document doesn't cite these sources. Deleting them takes them out of its references (its .bib file).",
                "The document cites every source in its references.",
                "Delete",
                "Delete the checked sources (⌘↩)",
            ),
        };
        let items: Vec<(SharedString, SharedString, Option<PathBuf>, bool)> = match self.tab {
            CleanupTab::Pictures => self
                .pictures
                .iter()
                .map(|(p, on)| {
                    let name = p
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    (name.into(), SharedString::default(), Some(p.clone()), *on)
                })
                .collect(),
            CleanupTab::Sources => self
                .sources
                .iter()
                .map(|(k, title, on)| (format!("@{k}").into(), title.clone().into(), None, *on))
                .collect(),
        };
        let picked = self.picked();
        let row = self.row;
        let list = div()
            .id("cleanup-items")
            .flex()
            .flex_col()
            .gap(px(4.))
            .max_h(px(340.))
            .overflow_y_scroll()
            .children(
                items
                    .into_iter()
                    .enumerate()
                    .map(|(i, (label, detail, thumb, on))| {
                        div()
                            .id(("cleanup-item", i))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .px(px(10.))
                            .py(px(6.))
                            .rounded(px(10.))
                            .border_1()
                            .border_color(if i == row { t.accent } else { t.border })
                            .bg(t.field)
                            .text_size(px(13.))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle(i, cx)))
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .justify_center()
                                    .size(px(18.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(if on { t.accent } else { t.border_strong })
                                    .when(on, |d| {
                                        d.bg(t.accent).child(
                                            icon("check").size(px(13.)).text_color(gpui::white()),
                                        )
                                    }),
                            )
                            .when_some(thumb, |d, p| {
                                d.child(img(p).w(px(48.)).h(px(36.)).flex_none())
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(
                                        div().font_weight(gpui::FontWeight::SEMIBOLD).child(label),
                                    )
                                    .when(!detail.is_empty(), |d| {
                                        d.child(div().text_color(t.muted).child(detail))
                                    }),
                            )
                    }),
            );
        let empty_list = picked == 0
            && match self.tab {
                CleanupTab::Pictures => self.pictures.is_empty(),
                CleanupTab::Sources => self.sources.is_empty(),
            };
        modal(
            "cleanup",
            "Cleanup",
            cx.listener(|_, _: &(), _, cx| cx.emit(CleanupEvent::Close)),
            div()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::key))
                .w(px(560.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .font_family(UI_FONT)
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(tab_button(
                            "cleanup-pictures",
                            "Unused Pictures",
                            CleanupTab::Pictures,
                            self.tab == CleanupTab::Pictures,
                        ))
                        .child(tab_button(
                            "cleanup-sources",
                            "Unused Sources",
                            CleanupTab::Sources,
                            self.tab == CleanupTab::Sources,
                        )),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(t.muted)
                        .child(if empty_list { empty } else { lead }),
                )
                .child(list)
                .when_some(self.error.clone(), |d, e| {
                    d.child(div().text_color(t.danger).child(e))
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            div()
                                .id("cleanup-cancel")
                                .px(px(12.))
                                .py(px(5.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(t.border)
                                .cursor_pointer()
                                .hover(|s| s.bg(t.hover))
                                .child("Cancel")
                                .tooltip(tooltip("Cancel (Esc)"))
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(CleanupEvent::Close))),
                        )
                        .child(
                            div()
                                .id("cleanup-remove")
                                .px(px(12.))
                                .py(px(5.))
                                .rounded(px(6.))
                                .bg(t.danger)
                                .text_color(gpui::white())
                                .when(picked == 0, |d| d.opacity(0.5))
                                .when(picked > 0, |d| d.cursor_pointer())
                                .child(format!("{confirm} ({picked})"))
                                .tooltip(tooltip(tip))
                                .on_click(cx.listener(|this, _, _, cx| this.remove(cx))),
                        ),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, p: &str, s: &str) {
        let p = dir.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pw-cleanup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    // A picture counts as used if the editor's (unsaved) text, another document or a version
    // shows it; a backup alone doesn't keep it.
    #[test]
    fn cleanup_unused_pictures() {
        let dir = temp("pictures");
        for f in [
            "shown.png",
            "case.png",
            "saved-only.png",
            "other.png",
            "version.png",
            "backup.png",
            "orphan.png",
            "orphan.svg",
        ] {
            write(&dir, &format!("images/{f}"), "x");
        }
        write(&dir, "images/notes.txt", "not a picture");
        write(&dir, "Doc.md", "![](images/saved-only.png)\n");
        write(&dir, "Other.md", "![](images/other.png)\n");
        write(&dir, "versions/Sent/Doc.md", "![](images/version.png)\n");
        write(
            &dir,
            "backups/2026-01-01/Doc.md",
            "![](images/backup.png)\n",
        );
        let md = dir.join("Doc.md");
        let got = unused_pictures(&md, "![](images/shown.png)\n\n![](images/CASE.png)\n").unwrap();
        let names: Vec<_> = got
            .iter()
            .map(|p| p.strip_prefix(&dir).unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "images/backup.png",
                "images/orphan.png",
                "images/orphan.svg",
                "images/saved-only.png"
            ]
        );
        assert!(
            trash_pictures(&md, std::slice::from_ref(&md)).is_err(),
            "took a file outside the images folder"
        );
        assert!(trash_pictures(&md, &[dir.join("images/../Doc.md")]).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cleanup_no_images_folder() {
        let dir = temp("none");
        assert!(unused_pictures(&dir.join("Doc.md"), "").unwrap().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    const BIB: &str = "% my sources\n@book{a,\n  title = {The {A} Book},\n}\n\n@article{b, title=\"Bee\"}\n\n@misc{c,\n  note = {subtitle = x}\n}\n";

    #[test]
    fn cleanup_unused_sources_in_order() {
        let got = unused_entries(BIB.as_bytes(), "As [@b] says.");
        assert_eq!(
            got,
            [
                ("a".to_string(), "The A Book".to_string()),
                ("c".to_string(), String::new())
            ]
        );
        let dir = temp("sources");
        assert!(unused_entries(&read_bib(&dir.join("Doc.bib")).unwrap(), "").is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cleanup_remove_sources_keeps_the_rest() {
        let keys = |ks: &[&str]| ks.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        let out =
            |ks: &[&str]| String::from_utf8(without_entries(BIB.as_bytes(), &keys(ks))).unwrap();
        assert_eq!(
            out(&["b"]),
            "% my sources\n@book{a,\n  title = {The {A} Book},\n}\n\n@misc{c,\n  note = {subtitle = x}\n}\n"
        );
        assert_eq!(
            out(&["c"]),
            "% my sources\n@book{a,\n  title = {The {A} Book},\n}\n\n@article{b, title=\"Bee\"}\n"
        );
        assert_eq!(out(&["a", "b", "c"]), "% my sources\n");
        assert_eq!(out(&["zzz"]), BIB);

        let dir = temp("remove");
        let bib = dir.join("Doc.bib");
        std::fs::write(&bib, BIB).unwrap();
        remove_sources(&bib, &keys(&["a"])).unwrap();
        assert_eq!(
            std::fs::read_to_string(&bib).unwrap(),
            "% my sources\n@article{b, title=\"Bee\"}\n\n@misc{c,\n  note = {subtitle = x}\n}\n"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
