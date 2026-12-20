//! Named versions of a document in `versions/<name>/` folders beside it: a
//! copy of its Markdown and of its sidecar files (its own template, settings
//! and references), with Word and PDF copies made from it.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::atomicfile;

/// The versions folder's name, inside the document's folder.
pub const FOLDER: &str = "versions";

/// One named version of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub name: String,
    /// When it was made, in Unix milliseconds.
    pub saved: i64,
    /// Its copy of the document's Markdown.
    pub path: PathBuf,
}

/// Makes the version `name` of the document at `doc`: copies of the document
/// and of those of its `sidecars` that exist, and `word`/`pdf` as its Word
/// and PDF copies. It appears whole or not at all. Documents in one folder
/// share its versions folder: another's version of the same name gets this
/// one's copies beside its own. A taken name fails with `AlreadyExists`.
pub fn save(doc: &Path, name: &str, sidecars: &[PathBuf], word: &[u8], pdf: &[u8]) -> io::Result<Version> {
    check_name(name)?;
    let root = dir(doc).join(FOLDER);
    let dest = root.join(name);
    let exists = || io::Error::new(ErrorKind::AlreadyExists, format!("there's already a version of that name: “{name}”"));
    let shared = match fs::metadata(&dest) {
        Ok(_) if fs::symlink_metadata(dest.join(file_name(doc))).is_ok() => return Err(exists()),
        Ok(_) => true,
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        Err(e) => return Err(e),
    };
    fs::create_dir_all(&root)?;
    // Written to a hidden folder first, which list skips, then renamed.
    let tmp = temp_dir(&root)?;
    let res = (|| {
        let mut names = Vec::new(); // the files written, the document's copy last
        let mut put = |n: String, b: &[u8]| {
            fs::write(tmp.join(&n), b)?;
            names.push(n);
            io::Result::Ok(())
        };
        for p in sidecars {
            match fs::read(p) {
                Ok(b) => put(file_name(p), &b)?,
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        let text = fs::read(doc)?;
        put(format!("{}.docx", stem(doc)), word)?;
        put(format!("{}.pdf", stem(doc)), pdf)?;
        put(file_name(doc), &text)?;
        if !shared {
            return fs::rename(&tmp, &dest);
        }
        // Moved in one at a time, the document's copy last, as list finds the
        // version by it; nothing of the other document's is replaced.
        if names.iter().any(|n| fs::symlink_metadata(dest.join(n)).is_ok()) {
            return Err(exists());
        }
        for (i, n) in names.iter().enumerate() {
            if let Err(e) = fs::rename(tmp.join(n), dest.join(n)) {
                for m in &names[..i] {
                    let _ = fs::remove_file(dest.join(m));
                }
                return Err(e);
            }
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp); // left only if the rename failed
    res?;
    read(doc, name)
}

/// The document's versions, newest first: the folders in its versions folder
/// holding a copy of it, so `notes.md` doesn't claim `notes-draft.md`'s.
pub fn list(doc: &Path) -> io::Result<Vec<Version>> {
    let entries = match fs::read_dir(dir(doc).join(FOLDER)) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        r => r?,
    };
    let mut vs = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !e.file_type().is_ok_and(|t| t.is_dir()) || name.starts_with('.') {
            continue;
        }
        if let Ok(v) = read(doc, &name) {
            vs.push(v);
        }
    }
    vs.sort_by(|a, b| b.saved.cmp(&a.saved).then_with(|| a.name.cmp(&b.name)));
    Ok(vs)
}

/// Puts the version `name`'s copies back as the document at `doc` and its
/// `sidecars` (a sidecar the version lacks is removed) and returns the
/// restored text. Everything is read first, and what was replaced is put
/// back if a later file fails, so a failure changes nothing.
pub fn restore(doc: &Path, name: &str, sidecars: &[PathBuf]) -> io::Result<String> {
    check_name(name)?;
    let v = read(doc, name)?;
    let vdir = dir(&v.path);
    let paths: Vec<&Path> = sidecars.iter().map(PathBuf::as_path).chain([doc]).collect();
    let mut restored = Vec::new();
    let mut was = Vec::new();
    for p in &paths {
        restored.push(read_file(&vdir.join(file_name(p)))?);
        was.push(read_file(p)?);
    }
    let Some(text) = restored.last().cloned().flatten() else {
        return Err(io::Error::new(ErrorKind::NotFound, format!("there's no version “{name}”")));
    };
    for (i, p) in paths.iter().enumerate() {
        if let Err(e) = put(p, &restored[i]) {
            for j in (0..i).rev() {
                let _ = put(paths[j], &was[j]);
            }
            return Err(e);
        }
    }
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// A file's content, or `None` if there's no file.
fn read_file(p: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Makes the file at `p` hold `f`: its content, or no file.
fn put(p: &Path, f: &Option<Vec<u8>>) -> io::Result<()> {
    match f {
        Some(b) => atomicfile::write(p, b),
        None => match fs::remove_file(p) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// Describes the version `name` of the document, which must hold a copy of it.
fn read(doc: &Path, name: &str) -> io::Result<Version> {
    let path = dir(doc).join(FOLDER).join(name).join(file_name(doc));
    let meta = fs::metadata(&path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => io::Error::new(ErrorKind::NotFound, format!("there's no version “{name}”")),
        _ => e,
    })?;
    Ok(Version { name: name.to_owned(), saved: millis(meta.modified()?), path })
}

/// Rejects names that aren't one visible folder.
fn check_name(name: &str) -> io::Result<()> {
    if name.trim().is_empty() {
        return Err(io::Error::new(ErrorKind::InvalidInput, "a version needs a name"));
    }
    if name.starts_with('.') || name.contains(['/', '\\']) {
        return Err(io::Error::new(ErrorKind::InvalidInput, format!("“{name}” can't be a version's name")));
    }
    Ok(())
}

fn temp_dir(root: &Path) -> io::Result<PathBuf> {
    for i in 0u32.. {
        let p = root.join(format!(".saving-{}-{i}", std::process::id()));
        match fs::create_dir(&p) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            r => return r.map(|_| p),
        }
    }
    unreachable!()
}

pub(crate) fn millis(t: std::time::SystemTime) -> i64 {
    match t.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => -(e.duration().as_millis() as i64),
    }
}

pub(crate) fn dir(p: &Path) -> &Path {
    p.parent().unwrap_or(Path::new("."))
}

pub(crate) fn file_name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

pub(crate) fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atomicfile::test_dir;

    #[test]
    fn versions_save_restore_round_trip() {
        let d = test_dir();
        let doc = d.join("notes.md");
        let tpl = d.join("notes.template.json");
        let set = d.join("notes.settings.json");
        let sidecars = [tpl.clone(), set.clone()];
        fs::write(&doc, "first").unwrap();
        fs::write(&tpl, r#"{"base":"classic"}"#).unwrap();

        let v = save(&doc, "Draft", &sidecars, b"word", b"pdf").unwrap();
        for n in ["notes.md", "notes.template.json", "notes.docx", "notes.pdf"] {
            assert!(d.join(FOLDER).join("Draft").join(n).exists(), "version lacks {n}");
        }
        assert!(!d.join(FOLDER).join("Draft/notes.settings.json").exists());
        assert_eq!(save(&doc, "Draft", &sidecars, b"", b"").unwrap_err().kind(), ErrorKind::AlreadyExists);

        fs::write(&doc, "second").unwrap();
        fs::write(&set, r#"{"autoFormat":true}"#).unwrap();
        fs::remove_file(&tpl).unwrap();

        assert_eq!(restore(&doc, &v.name, &sidecars).unwrap(), "first");
        assert_eq!(fs::read_to_string(&doc).unwrap(), "first");
        assert_eq!(fs::read_to_string(&tpl).unwrap(), r#"{"base":"classic"}"#);
        assert!(!set.exists());
    }

    #[test]
    fn versions_list_is_per_document() {
        let d = test_dir();
        let notes = d.join("notes.md");
        let draft = d.join("notes-draft.md");
        fs::write(&notes, "n").unwrap();
        fs::write(&draft, "d").unwrap();
        save(&notes, "A", &[], b"", b"").unwrap();
        save(&draft, "B", &[], b"", b"").unwrap();
        fs::create_dir_all(d.join(FOLDER).join(".saving-1")).unwrap();
        fs::write(d.join(FOLDER).join(".saving-1/notes.md"), "x").unwrap();
        let vs = list(&notes).unwrap();
        assert_eq!(vs.len(), 1);
        assert_eq!(vs[0].name, "A");
    }

    #[test]
    fn versions_bad_names() {
        let d = test_dir();
        let doc = d.join("notes.md");
        fs::write(&doc, "n").unwrap();
        for name in ["", " ", ".hidden", "..", "a/b"] {
            assert!(save(&doc, name, &[], b"", b"").is_err(), "save({name:?}) succeeded");
        }
    }

    #[test]
    fn versions_restore_failure_changes_nothing() {
        let d = test_dir();
        let doc = d.join("notes.md");
        let tpl = d.join("notes.template.json");
        let set = d.join("notes.settings.json");
        let sidecars = [tpl.clone(), set.clone()];
        fs::write(&doc, "first").unwrap();
        fs::write(&tpl, "version's").unwrap();
        save(&doc, "Draft", &sidecars, b"", b"").unwrap();
        fs::write(&doc, "second").unwrap();
        fs::write(&tpl, "current").unwrap();
        fs::write(&set, "current").unwrap();
        let chflags = |f: &str| std::process::Command::new("chflags").arg(f).arg(&doc).status();
        if !chflags("uchg").is_ok_and(|s| s.success()) {
            return; // can't lock a file here
        }
        let res = restore(&doc, "Draft", &sidecars);
        let _ = chflags("nouchg");
        assert!(res.is_err(), "restore replaced a locked document");
        for p in [&doc, &tpl, &set] {
            let b = fs::read_to_string(p).unwrap_or_default();
            assert!(b == "current" || b == "second", "{} holds {b:?}", p.display());
        }
    }
}
