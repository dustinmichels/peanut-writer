//! File → Open Recent: the documents last opened or saved, newest first, kept in a plain list
//! (one path a line) in the app's folder in Application Support.

use std::path::{Path, PathBuf};

use gpui::App;

/// How many documents the list keeps, and how many the menu shows.
const KEPT: usize = 30;
pub const SHOWN: usize = 8;

fn file() -> Option<PathBuf> {
    crate::settings::app_dir().map(|d| d.join("recent"))
}

/// Every remembered document, newest first.
pub fn load() -> Vec<PathBuf> {
    file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map_or_else(Vec::new, |s| s.lines().map(PathBuf::from).collect())
}

fn store(list: &[PathBuf], cx: &mut App) {
    if let Some(f) = file() {
        let text: String = list
            .iter()
            .map(|p| format!("{}\n", p.display()))
            .collect();
        let saved = f
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&f, text));
        if let Err(e) = saved {
            eprintln!("pw: can't save the recent documents to {}: {e}", f.display());
        }
    }
    crate::set_menus(cx);
}

/// Puts `path` at the top of the list (and of the Dock's recent documents).
pub fn remember(path: &Path, cx: &mut App) {
    let mut list = load();
    list.retain(|p| p != path);
    list.insert(0, path.to_path_buf());
    list.truncate(KEPT);
    store(&list, cx);
    cx.add_recent_document(path);
}

pub fn clear(cx: &mut App) {
    store(&[], cx);
}

/// Drops `path` from the list (Browse Recent Documents' ×, or a document that's gone).
pub fn forget(path: &Path, cx: &mut App) {
    let mut list = load();
    list.retain(|p| p != path);
    store(&list, cx);
}

/// The menu's documents that are still there: (label, path). A name shown twice gets its folder.
pub fn shown() -> Vec<(String, PathBuf)> {
    let list: Vec<PathBuf> = load()
        .into_iter()
        .filter(|p| p.exists())
        .take(SHOWN)
        .collect();
    labels(&list, std::env::var("HOME").ok().as_deref())
}

fn labels(list: &[PathBuf], home: Option<&str>) -> Vec<(String, PathBuf)> {
    let name = |p: &Path| {
        p.file_stem()
            .map_or(String::new(), |s| s.to_string_lossy().into_owned())
    };
    list.iter()
        .map(|p| {
            let mut label = name(p);
            if list.iter().filter(|q| name(q) == label).count() > 1 {
                let folder = p
                    .parent()
                    .map_or(String::new(), |d| d.display().to_string());
                let folder = match home.and_then(|h| folder.strip_prefix(h)) {
                    Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
                    _ => folder,
                };
                label = format!("{label} — {folder}");
            }
            (label, p.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_shown_twice_get_their_folder() {
        let list = [
            PathBuf::from("/Users/me/a/Notes.md"),
            PathBuf::from("/Users/me/Essay.md"),
            PathBuf::from("/Volumes/x/Notes.md"),
        ];
        let got: Vec<String> = labels(&list, Some("/Users/me"))
            .into_iter()
            .map(|(l, _)| l)
            .collect();
        assert_eq!(got, ["Notes — ~/a", "Essay", "Notes — /Volumes/x"]);
    }
}
