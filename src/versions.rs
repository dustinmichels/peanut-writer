//! Named versions of a document in `versions/<name>/` folders beside it: a
//! copy of its Markdown and of its sidecar files (its own template, settings
//! and references), with Word and PDF copies made from it.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::{atomicfile, document};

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

/// Stages the complete document, then exports that snapshot in the same
/// private directory. It appears whole or not at all. Documents in one folder
/// share its versions folder: another's version of the same name gets this
/// one's copies beside its own. A taken name fails with `AlreadyExists`.
pub fn save(
    doc: &Path,
    name: &str,
    text: String,
    export: impl FnOnce(&Path, String) -> io::Result<()>,
) -> io::Result<Version> {
    check_name(name)?;
    let root = dir(doc).join(FOLDER);
    let dest = root.join(name);
    let exists = || {
        io::Error::new(
            ErrorKind::AlreadyExists,
            format!("there's already a version of that name: “{name}”"),
        )
    };
    let shared = match fs::symlink_metadata(&dest) {
        Ok(meta) if !meta.is_dir() => return Err(exists()),
        Ok(_) if fs::symlink_metadata(dest.join(file_name(doc))).is_ok() => return Err(exists()),
        Ok(_) => true,
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        Err(e) => return Err(e),
    };
    fs::create_dir_all(&root)?;
    // Written to a hidden folder first, which list skips, then renamed.
    let tmp = temp_dir(&root)?;
    let res = (|| {
        let staged = tmp.join(file_name(doc));
        let mut names = Vec::new();
        for ext in document::CARRIED {
            let p = document::sidecar(doc, ext);
            if let Some(bytes) = atomicfile::read_optional(&p)? {
                fs::write(staged.with_extension(ext), bytes)?;
                names.push(file_name(&p));
            }
        }
        fs::write(&staged, &text)?;
        export(&staged, text)?;
        names.push(format!("{}.docx", stem(doc)));
        names.push(format!("{}.pdf", stem(doc)));
        names.push(file_name(doc));
        if !shared {
            return fs::rename(&tmp, &dest);
        }
        // Moved in one at a time, the document's copy last, as list finds the
        // version by it; nothing of the other document's is replaced.
        if names
            .iter()
            .any(|n| fs::symlink_metadata(dest.join(n)).is_ok())
        {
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

/// Restore a version's files together, removing sidecars absent from the snapshot.
pub fn restore(doc: &Path, name: &str) -> io::Result<String> {
    check_name(name)?;
    let v = read(doc, name)?;
    let text = fs::read_to_string(&v.path)?;
    let mut sidecars = Vec::new();
    for ext in document::CARRIED {
        let bytes = atomicfile::read_optional(&document::sidecar(&v.path, ext))?;
        sidecars.push((document::sidecar(doc, ext), bytes));
    }
    atomicfile::replace_document(doc, &text, &sidecars)?;
    Ok(text)
}

/// Describes the version `name` of the document, which must hold a copy of it.
fn read(doc: &Path, name: &str) -> io::Result<Version> {
    let path = dir(doc).join(FOLDER).join(name).join(file_name(doc));
    let meta = fs::metadata(&path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => {
            io::Error::new(ErrorKind::NotFound, format!("there's no version “{name}”"))
        }
        _ => e,
    })?;
    Ok(Version {
        name: name.to_owned(),
        saved: millis(meta.modified()?),
        path,
    })
}

/// Rejects names that aren't one visible folder.
fn check_name(name: &str) -> io::Result<()> {
    if name.trim().is_empty() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "a version needs a name",
        ));
    }
    if name.starts_with('.') || name.contains(['/', '\\']) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!("“{name}” can't be a version's name"),
        ));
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
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn stem(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atomicfile::test_dir;

    fn save_draft(doc: &Path, name: &str) -> io::Result<Version> {
        save(doc, name, fs::read_to_string(doc)?, |md, _| {
            fs::write(md.with_extension("docx"), b"word")?;
            fs::write(md.with_extension("pdf"), b"pdf")
        })
    }

    #[test]
    fn failed_export_does_not_publish_a_partial_version() {
        let doc = test_dir().join("notes.md");
        let result = save(&doc, "Draft", "first".into(), |md, _| {
            fs::write(md.with_extension("docx"), "word")?;
            Err(io::Error::other("PDF failed"))
        });
        assert!(result.is_err());
        assert!(list(&doc).unwrap().is_empty());
        assert_eq!(fs::read_dir(dir(&doc).join(FOLDER)).unwrap().count(), 0);
    }

    #[test]
    fn versions_save_restore_round_trip() {
        let d = test_dir();
        let doc = d.join("notes.md");
        let tpl = d.join("notes.template.json");
        let set = d.join("notes.settings.json");
        let bib = d.join("notes.bib");
        fs::write(&bib, "@book{original,}").unwrap();
        fs::write(&doc, "first").unwrap();
        fs::write(&tpl, r#"{"base":"classic"}"#).unwrap();

        let v = save_draft(&doc, "Draft").unwrap();
        fs::write(&bib, "@book{newer,}").unwrap();
        for n in ["notes.md", "notes.template.json", "notes.docx", "notes.pdf"] {
            assert!(
                d.join(FOLDER).join("Draft").join(n).exists(),
                "version lacks {n}"
            );
        }
        assert!(!d.join(FOLDER).join("Draft/notes.settings.json").exists());
        assert_eq!(
            save_draft(&doc, "Draft").unwrap_err().kind(),
            ErrorKind::AlreadyExists
        );

        fs::write(&doc, "second").unwrap();
        fs::write(&set, r#"{"autoFormat":true}"#).unwrap();
        fs::remove_file(&tpl).unwrap();

        assert_eq!(restore(&doc, &v.name).unwrap(), "first");
        assert_eq!(fs::read_to_string(&bib).unwrap(), "@book{original,}");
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
        save_draft(&notes, "A").unwrap();
        save_draft(&draft, "B").unwrap();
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
            assert!(save_draft(&doc, name).is_err(), "save({name:?}) succeeded");
        }
    }

    #[test]
    fn versions_restore_failure_changes_nothing() {
        let d = test_dir();
        let doc = d.join("notes.md");
        let tpl = d.join("notes.template.json");
        let set = d.join("notes.settings.json");
        let bib = d.join("notes.bib");
        fs::write(&bib, "@book{original,}").unwrap();
        fs::write(&doc, "first").unwrap();
        fs::write(&tpl, "version's").unwrap();
        save_draft(&doc, "Draft").unwrap();
        fs::write(&doc, "second").unwrap();
        fs::write(&tpl, "current").unwrap();
        fs::write(&set, "current").unwrap();
        let chflags = |f: &str| {
            std::process::Command::new("chflags")
                .arg(f)
                .arg(&doc)
                .status()
        };
        if !chflags("uchg").is_ok_and(|s| s.success()) {
            return; // can't lock a file here
        }
        let res = restore(&doc, "Draft");
        let _ = chflags("nouchg");
        assert!(res.is_err(), "restore replaced a locked document");
        for p in [&doc, &tpl, &set] {
            let b = fs::read_to_string(p).unwrap_or_default();
            assert!(
                b == "current" || b == "second",
                "{} holds {b:?}",
                p.display()
            );
        }
    }
}
