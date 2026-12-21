//! Preferences: the user's for every document (`settings.json` in the app's folder in
//! Application Support) and a document's own (`Name.settings.json`), which override them.
//! Both are read afresh each time, so edits made by hand count.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

// One mistyped setting must not invalidate the others.
fn setting<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(T::deserialize(Value::deserialize(d)?).ok())
}

/// `None` means not set.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default, deserialize_with = "setting")]
    pub auto_format: Option<bool>,
    /// "title" or "sentence"; anything else leaves headings as written.
    #[serde(default, deserialize_with = "setting")]
    pub heading_case: Option<String>,
    #[serde(default, deserialize_with = "setting")]
    pub top_level_h2: Option<bool>,
    /// A new document's author (global only); unset means the account's full name.
    #[serde(default, deserialize_with = "setting")]
    pub author: Option<String>,
    #[serde(default, deserialize_with = "setting")]
    pub sync_on_save: Option<bool>,
    #[serde(default, deserialize_with = "setting")]
    pub sync_on_quit: Option<bool>,
    /// "light", "dark", or anything else (unset too) to follow the system (global only).
    #[serde(default, deserialize_with = "setting")]
    pub appearance: Option<String>,
    /// How many heading levels the outline shows (remembered, global only).
    #[serde(default, deserialize_with = "setting")]
    pub outline_depth: Option<u8>,
    /// The window layout new windows open with (remembered, global only): the outline (unset
    /// means shown), preview (unset means shown), versions, Markdown, focus on section, the
    /// editor's share of the width beside the preview, and line numbers.
    #[serde(default, deserialize_with = "setting")]
    pub outline: Option<bool>,
    #[serde(default, deserialize_with = "setting")]
    pub preview: Option<bool>,
    #[serde(default, deserialize_with = "setting")]
    pub versions: Option<bool>,
    #[serde(default, deserialize_with = "setting")]
    pub show_markdown: Option<bool>,
    #[serde(default, deserialize_with = "setting")]
    pub focus_section: Option<bool>,
    #[serde(default, deserialize_with = "setting")]
    pub split: Option<f32>,
    #[serde(default, deserialize_with = "setting")]
    pub line_numbers: Option<bool>,
    /// Show Peanut beside the ribbon tabs; unset means yes.
    #[serde(default, deserialize_with = "setting")]
    pub peanut: Option<bool>,
    /// "busy" for a trick every few seconds; anything else (unset too) is chill.
    #[serde(default, deserialize_with = "setting")]
    pub peanut_activity: Option<String>,
    /// "flat" for the drawn Peanut; anything else (unset too) is the original's 3D plush.
    #[serde(default, deserialize_with = "setting")]
    pub peanut_look: Option<String>,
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

    pub fn peanut_flat(&self) -> bool {
        self.peanut_look.as_deref() == Some("flat")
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
            sync_on_save,
            sync_on_quit,
            peanut,
            peanut_activity,
            peanut_look
        );
        self
    }
}

/// The app's folder in Application Support ($PW_APP_DIR instead if set; a temporary folder in
/// tests, so pane toggles never rewrite the user's settings).
pub fn app_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("PW_APP_DIR") {
        return Some(dir.into());
    }
    if cfg!(test) {
        return Some(std::env::temp_dir().join("pw-test-app/Peanut Writer"));
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/Peanut Writer"))
}

/// Moves what 0.2.x kept in "Peanut Writer GPUI" into the app folder, once. Its files are newer
/// than the Go app's there; Go-era files they replace go to `replaced-by-0.2/`.
pub fn migrate_gpui_dir() {
    if std::env::var_os("PW_APP_DIR").is_some() {
        return;
    }
    let Some(dir) = app_dir() else { return };
    let gpui = dir.with_file_name("Peanut Writer GPUI");
    if gpui.is_dir()
        && let Err(e) = merge_into(&gpui, &dir, &dir.join("replaced-by-0.2"))
    {
        eprintln!("moving {} into {}: {e}", gpui.display(), dir.display());
    }
    if let Some(cache) =
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Caches/Peanut Writer GPUI"))
    {
        std::fs::remove_dir_all(cache).ok();
    }
}

/// Moves every entry of `from` into `to` (templates one by one), then removes `from`. An entry
/// it replaces is moved into `aside` first.
fn merge_into(from: &Path, to: &Path, aside: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let name = e.file_name();
        let dest = to.join(&name);
        if name == "templates" && dest.is_dir() {
            merge_into(&e.path(), &dest, &aside.join("templates"))?;
            continue;
        }
        if dest.exists() {
            std::fs::create_dir_all(aside)?;
            let old = aside.join(&name);
            if old.exists() {
                continue; // set aside by an interrupted earlier run: keep both rather than guess
            }
            std::fs::rename(&dest, &old)?;
        }
        std::fs::rename(e.path(), &dest)?;
    }
    std::fs::remove_dir(from)
}

pub fn global_file() -> Option<PathBuf> {
    app_dir().map(|d| d.join("settings.json"))
}

fn contents(p: &Path) -> std::io::Result<Vec<u8>> {
    Ok(crate::atomicfile::read_optional(p)?.unwrap_or_default())
}

fn read(p: &Path) -> Settings {
    contents(p)
        .ok()
        .and_then(|b| serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).ok())
        .unwrap_or_default()
}

/// Why the global or the document's settings file can't be read (old settingsKeys reported it):
/// `None` when both are fine or absent.
pub fn problem(md: Option<&Path>) -> Option<String> {
    let doc = md.map(|m| crate::document::sidecar(m, "settings.json"));
    global_file().into_iter().chain(doc).find_map(|p| {
        let bytes = match contents(&p) {
            Ok(b) => b,
            Err(e) => return Some(format!("Can't read the settings in {}: {e}", p.display())),
        };
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return None;
        }
        serde_json::from_slice::<Value>(bytes).err().map(|e| {
            format!(
                "The settings in {} are broken, so they're ignored: {e}",
                p.display()
            )
        })
    })
}

pub fn global() -> Settings {
    global_file().map_or_else(Settings::default, |f| read(&f))
}

pub fn document(md: &Path) -> Settings {
    read(&crate::document::sidecar(md, "settings.json"))
}

/// Re-read immediately before changing one key: preserve hand edits, including unknown keys.
pub fn write(p: &Path, key: &str, value: Option<impl Serialize>) -> std::io::Result<Settings> {
    let bytes = contents(p)?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let mut keys = if bytes.iter().all(u8::is_ascii_whitespace) {
        Default::default()
    } else {
        match serde_json::from_slice(bytes)
            .map_err(|e| std::io::Error::other(format!("{}: {e}", p.display())))?
        {
            Value::Object(keys) => keys,
            _ => Default::default(),
        }
    };
    if let Some(value) = value {
        keys.insert(
            key.into(),
            serde_json::to_value(value).map_err(std::io::Error::other)?,
        );
    } else {
        keys.remove(key);
    }
    // An empty global file still overrides preferences imported from Peanut Writer.
    if keys.is_empty() && global_file().as_deref() != Some(p) {
        if let Err(e) = std::fs::remove_file(p)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e);
        }
        return Ok(Settings::default());
    }
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut b = serde_json::to_vec_pretty(&keys).map_err(std::io::Error::other)?;
    b.push(b'\n');
    let settings = serde_json::from_value(Value::Object(keys)).map_err(std::io::Error::other)?;
    crate::atomicfile::write(p, &b)?;
    Ok(settings)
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
    fn gpui_folder_merges_over_the_go_apps() {
        let root = crate::atomicfile::test_dir();
        let (gpui, app, aside) = (root.join("gpui"), root.join("app"), root.join("app/aside"));
        for (p, s) in [
            ("gpui/settings.json", "new"),
            ("gpui/state.json", "recent"),
            ("gpui/templates/mine/template.typ", "new mine"),
            ("gpui/templates/fresh/template.typ", "fresh"),
            ("app/settings.json", "go"),
            ("app/templates/mine/template.typ", "go mine"),
            ("app/templates/kept/template.typ", "kept"),
        ] {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        }
        merge_into(&gpui, &app, &aside).unwrap();
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        assert!(!gpui.exists());
        assert_eq!(read("app/settings.json"), "new");
        assert_eq!(read("app/state.json"), "recent");
        assert_eq!(read("app/templates/mine/template.typ"), "new mine");
        assert_eq!(read("app/templates/fresh/template.typ"), "fresh");
        assert_eq!(read("app/templates/kept/template.typ"), "kept");
        assert_eq!(read("app/aside/settings.json"), "go");
        assert_eq!(read("app/aside/templates/mine/template.typ"), "go mine");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn changing_one_setting_preserves_hand_edits() {
        let p = crate::atomicfile::test_dir().join("Draft.settings.json");
        std::fs::write(
            &p,
            "\u{feff}{\"autoFormat\":\"wrong\", \"topLevelH2\":true, \"other\":42}",
        )
        .unwrap();
        assert_eq!(read(&p).top_level_h2, Some(true));
        write(&p, "syncOnSave", Some(true)).unwrap();
        write(&p, "topLevelH2", None::<bool>).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(v["autoFormat"], "wrong");
        assert_eq!(v["other"], 42);
        assert_eq!(v["syncOnSave"], true);
        assert!(v.get("topLevelH2").is_none());

        std::fs::write(&p, "{broken").unwrap();
        assert!(write(&p, "syncOnSave", Some(false)).is_err());
        assert_eq!(std::fs::read_to_string(p).unwrap(), "{broken");
    }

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
