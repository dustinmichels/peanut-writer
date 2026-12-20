//! File → Open Recent: the documents last opened or saved, newest first, in `state.json`.

use std::path::{Path, PathBuf};

use gpui::App;

/// How many documents the list keeps, and how many the menu shows.
const KEPT: usize = 30;
pub const SHOWN: usize = 8;

#[derive(serde::Deserialize, serde::Serialize)]
struct State {
    recent: Option<Vec<PathBuf>>,
}

fn read_state(file: &Path) -> Option<Vec<PathBuf>> {
    let bytes = std::fs::read(file).ok()?;
    let state: State = serde_json::from_slice(&bytes).ok()?;
    Some(state.recent.unwrap_or_default())
}

/// Keep PW's existing history, otherwise start from Peanut Writer's. A cleared list stays empty.
pub fn load() -> Vec<PathBuf> {
    let Some(dir) = crate::settings::app_dir() else {
        return Vec::new();
    };
    read_state(&dir.join("state.json"))
        .or_else(|| {
            std::fs::read_to_string(dir.join("recent"))
                .ok()
                .map(|s| s.lines().map(PathBuf::from).collect())
        })
        .or_else(|| read_state(&crate::settings::original_dir()?.join("state.json")))
        .unwrap_or_default()
}

fn store(list: Vec<PathBuf>, cx: &mut App) {
    if let Some(dir) = crate::settings::app_dir() {
        let f = dir.join("state.json");
        let saved = serde_json::to_vec_pretty(&State { recent: Some(list) })
            .map_err(std::io::Error::other)
            .and_then(|data| {
                std::fs::create_dir_all(&dir)?;
                crate::atomicfile::write(&f, &data)
            });
        if let Err(e) = saved {
            eprintln!(
                "pw: can't save the recent documents to {}: {e}",
                f.display()
            );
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
    store(list, cx);
    cx.add_recent_document(crate::document::shown_path(path));
}

pub fn clear(cx: &mut App) {
    store(Vec::new(), cx);
}

/// Drops `path` from the list (Browse Recent Documents' ×, or a document that's gone).
pub fn forget(path: &Path, cx: &mut App) {
    let mut list = load();
    list.retain(|p| p != path);
    store(list, cx);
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
                let folder = crate::document::shown_path(p)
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
    fn reads_peanut_writer_state_including_cleared_history() {
        let file = crate::atomicfile::test_dir().join("state.json");
        std::fs::write(
            &file,
            r#"{"recent":["/d/Book.peanut/Book.md","/d/Other.md"]}"#,
        )
        .unwrap();
        assert_eq!(
            read_state(&file).unwrap(),
            [
                PathBuf::from("/d/Book.peanut/Book.md"),
                PathBuf::from("/d/Other.md")
            ]
        );
        std::fs::write(&file, r#"{"recent":null}"#).unwrap();
        assert_eq!(read_state(&file), Some(Vec::new()));
    }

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
