//! Preferences: the user's for every document (`settings.json` in the app's folder in
//! Application Support) and a document's own (`Name.settings.json`), which override them.
//! Both are read afresh each time, so edits made by hand count.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// `None` means not set.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_format: Option<bool>,
    /// "title" or "sentence"; anything else leaves headings as written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_case: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_level_h2: Option<bool>,
    /// A new document's author (global only); unset means the account's full name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_on_save: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_on_quit: Option<bool>,
    /// "light", "dark", or anything else (unset too) to follow the system (global only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appearance: Option<String>,
    /// How many heading levels the outline shows (remembered, global only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline_depth: Option<u8>,
    /// Show Peanut beside the ribbon tabs; unset means yes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peanut: Option<bool>,
    /// "busy" for a trick every few seconds; anything else (unset too) is chill.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peanut_activity: Option<String>,
}

/// What an unset setting comes to.
pub const AUTO_FORMAT: bool = true;

impl Settings {
    pub fn auto_format(&self) -> bool {
        self.auto_format.unwrap_or(AUTO_FORMAT)
    }

    pub fn peanut(&self) -> bool {
        self.peanut.unwrap_or(true)
    }

    pub fn peanut_busy(&self) -> bool {
        self.peanut_activity.as_deref() == Some("busy")
    }

    pub fn format_options(&self) -> render::mdfmt::Options {
        render::mdfmt::Options {
            heading_case: match self.heading_case.as_deref() {
                Some("title") => render::mdfmt::HeadingCase::Title,
                Some("sentence") => render::mdfmt::HeadingCase::Sentence,
                _ => render::mdfmt::HeadingCase::AsWritten,
            },
            top_level_h2: self.top_level_h2.unwrap_or(false),
        }
    }
}

impl Settings {
    /// `self` with every value `over` sets replaced.
    pub fn merged(mut self, over: Settings) -> Settings {
        macro_rules! take {
            ($($f:ident),*) => { $( if over.$f.is_some() { self.$f = over.$f; } )* };
        }
        take!(
            auto_format,
            heading_case,
            top_level_h2,
            author,
            sync_on_save,
            sync_on_quit,
            appearance,
            outline_depth,
            peanut,
            peanut_activity
        );
        self
    }
}

/// The app's folder in Application Support.
pub fn app_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/Peanut Writer GPUI"))
}

pub fn global_file() -> Option<PathBuf> {
    app_dir().map(|d| d.join("settings.json"))
}

fn read(p: &Path) -> Settings {
    std::fs::read(p)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn global() -> Settings {
    global_file().map_or_else(Settings::default, |f| read(&f))
}

pub fn document(md: &Path) -> Settings {
    read(&crate::document::sidecar(md, "settings.json"))
}

/// Writes `s` to `p`; a file with nothing set is removed.
pub fn write(p: &Path, s: &Settings) -> std::io::Result<()> {
    if *s == Settings::default() {
        return match std::fs::remove_file(p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut b = serde_json::to_vec_pretty(s).map_err(std::io::Error::other)?;
    b.push(b'\n');
    crate::atomicfile::write(p, &b)
}

/// The settings in effect for the document at `md` (untitled: the global ones).
pub fn effective(md: Option<&Path>) -> Settings {
    let g = global();
    match md {
        Some(md) => g.merged(read(&crate::document::sidecar(md, "settings.json"))),
        None => g,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_settings_override_global_ones() {
        let g: Settings =
            serde_json::from_str(r#"{"autoFormat":true,"author":"A","syncOnSave":true}"#).unwrap();
        let d: Settings = serde_json::from_str(r#"{"autoFormat":false}"#).unwrap();
        let m = g.merged(d);
        assert_eq!(m.auto_format, Some(false));
        assert_eq!(m.author.as_deref(), Some("A"));
        assert_eq!(m.sync_on_save, Some(true));
    }
}
