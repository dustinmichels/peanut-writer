//! Where a document's files are: `Name.peanut/` packages holding `Name.md` and its sidecars
//! (`Name.bib`, `Name.settings.json`, `Name.template.json`, `images/`, `backups/`, `versions/`),
//! or a plain `Name.md` with the same sidecars beside it.

use std::{
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const PACKAGE_EXT: &str = "peanut";

/// The document's name: its Markdown file's stem.
pub fn name(md: &Path) -> String {
    md.file_stem()
        .map_or("Untitled".into(), |s| s.to_string_lossy().into_owned())
}

/// Whether `md` is the Markdown file inside a `.peanut` package.
pub fn in_package(md: &Path) -> bool {
    md.parent()
        .and_then(Path::extension)
        .is_some_and(|e| e.eq_ignore_ascii_case(PACKAGE_EXT))
}

/// The document as Finder shows it: its package, or the Markdown file itself.
pub fn shown_path(md: &Path) -> &Path {
    match md.parent() {
        Some(dir) if in_package(md) => dir,
        _ => md,
    }
}

/// `Name.<ext>` beside `Name.md`: "bib", "settings.json", "template.json".
pub fn sidecar(md: &Path, ext: &str) -> PathBuf {
    md.with_extension(ext)
}

/// The Markdown file of the document at `p`: `p` itself (through a link), or for a package, the
/// `Name.md` inside it (or its only `.md` if the package was renamed). A package's Markdown file
/// mustn't be a link, which could otherwise show and save over any file.
pub fn doc_file(p: &Path) -> io::Result<PathBuf> {
    let p = std::fs::canonicalize(p)?;
    if !p.is_dir() {
        return Ok(p);
    }
    let mut md = p.join(format!("{}.md", name(&p)));
    if std::fs::symlink_metadata(&md).is_err() {
        let found: Vec<String> = std::fs::read_dir(&p)?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.') && n.ends_with(".md"))
            .collect();
        let pkg = file_name(&p);
        md = match found.as_slice() {
            [one] => p.join(one),
            [] => return Err(io::Error::other(format!("{pkg} holds no document"))),
            many => {
                return Err(io::Error::other(format!(
                    "{pkg} holds {} documents ({}) and none is named {}.md: rename the package after the one to open",
                    many.len(),
                    many.join(", "),
                    name(&p)
                )));
            }
        };
    }
    if std::fs::symlink_metadata(&md)?.file_type().is_symlink() {
        return Err(io::Error::other(format!(
            "{} isn't opened: its {} is a link to another file",
            file_name(&p),
            file_name(&md)
        )));
    }
    Ok(md)
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map_or(String::new(), |s| s.to_string_lossy().into_owned())
}

/// A name safe for a file: no `/\:*?"<>|`, at most 80 characters and 200 bytes.
pub fn safe_file_name(s: &str) -> String {
    let s = s
        .split(|c| "/\\:*?\"<>|".contains(c))
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let s = s.trim();
    let mut end = 0;
    for (n, (i, c)) in s.char_indices().enumerate() {
        if n >= 80 || i + c.len_utf8() > 200 {
            break;
        }
        end = i + c.len_utf8();
    }
    match s[..end].trim() {
        "" => "Untitled".into(),
        t => t.into(),
    }
}

/// The package Save As makes for the path the save panel returned: `Dir/Name.peanut/Name.md`.
pub fn package_for(chosen: &Path) -> PathBuf {
    let base = file_name(chosen);
    let lower = base.to_lowercase();
    let base = [".md", ".markdown", ".peanut"]
        .iter()
        .find_map(|ext| {
            lower
                .ends_with(ext)
                .then(|| &base[..base.len() - ext.len()])
        })
        .unwrap_or(&base);
    let name = safe_file_name(base);
    chosen
        .with_file_name(format!("{name}.{PACKAGE_EXT}"))
        .join(format!("{name}.md"))
}

/// Where Save As starts: beside the document's package (or file), not inside it.
pub fn save_dir(md: &Path) -> Option<PathBuf> {
    shown_path(md).parent().map(Path::to_path_buf)
}

/// The absolute paths of the pictures `markdown` shows (found in `dir`).
pub fn pictures(markdown: &str, dir: &Path) -> Vec<PathBuf> {
    let mut d = render::doc::parse(markdown, Some(dir));
    let srcs = std::cell::RefCell::new(Vec::new());
    render::doc::walk(
        &mut d.blocks,
        &mut |b| {
            let mut srcs = srcs.borrow_mut();
            srcs.push(std::mem::take(&mut b.src));
            srcs.extend(b.pictures.iter_mut().map(|p| std::mem::take(&mut p.src)));
        },
        &mut |x| srcs.borrow_mut().push(std::mem::take(&mut x.src)),
    );
    srcs.into_inner()
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Copies the pictures `markdown` shows from folder `from` to the same place under `to`, keeping
/// any already there.
pub(crate) fn copy_pictures(markdown: &str, from: &Path, to: &Path) -> io::Result<()> {
    if from == to {
        return Ok(());
    }
    for src in pictures(markdown, from) {
        let Ok(rel) = src.strip_prefix(from) else {
            continue;
        };
        if rel
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            continue;
        }
        let dst = to.join(rel);
        if std::fs::symlink_metadata(&dst).is_ok() {
            continue;
        }
        // Never write through a linked subfolder in a package being restored or replaced.
        let mut parent = to.to_path_buf();
        for part in rel.parent().into_iter().flat_map(Path::components) {
            parent.push(part);
            match std::fs::symlink_metadata(&parent) {
                Ok(m) if m.is_dir() => {}
                Ok(_) => {
                    return Err(io::Error::other(format!(
                        "{} isn't a folder",
                        parent.display()
                    )));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => std::fs::create_dir(&parent)?,
                Err(e) => return Err(e),
            }
        }
        crate::backup::copy_file(&src, &dst, std::fs::metadata(&src)?.modified()?)?;
    }
    Ok(())
}

/// The sidecars Save As brings along to the new document (a replaced document's are removed).
pub const CARRIED: [&str; 3] = ["bib", "settings.json", "template.json"];

pub fn save_as(
    from: Option<&Path>,
    base_dir: Option<&Path>,
    to: &Path,
    text: &str,
) -> io::Result<()> {
    let dir = to.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let mut sidecars = Vec::new();
    for ext in CARRIED {
        let bytes = match from {
            Some(md) => crate::atomicfile::read_optional(&sidecar(md, ext))?,
            None => None,
        };
        sidecars.push((sidecar(to, ext), bytes));
    }
    if let Some(base) = base_dir {
        copy_pictures(text, base, dir)?;
    }
    crate::atomicfile::replace_document(to, text, &sidecars)
}

/// Gives `content` the core properties it lacks: a title (the document's name in title case),
/// `author` and `today`. One already given, even hidden, is kept.
pub fn fill_properties(content: &str, name: &str, author: &str, today: &str) -> String {
    let title = render::mdfmt::title_case(name);
    set_properties(
        content,
        &[
            ("title", title.as_str(), false),
            ("author", author, false),
            ("date", today, false),
        ],
    )
}

/// Records the app's version as `peanut-version` in the front matter (old saving.ts stampVersion).
pub fn stamp_version(content: &str, version: &str) -> String {
    set_properties(content, &[("peanut-version", version, true)])
}

/// Sets front matter `(key, value, overwrite)`s: a key already given is kept unless `overwrite`.
fn set_properties(content: &str, props: &[(&str, &str, bool)]) -> String {
    let nl = if content.starts_with("---\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    // Stop at the closing fence: autosave shouldn't split and rejoin the entire body.
    let mut lines = Vec::new();
    let mut tail = None;
    if let Some(mut rest) = content.strip_prefix("---").and_then(|s| s.strip_prefix(nl)) {
        for line in rest.split_inclusive('\n') {
            if matches!(line.trim(), "---" | "...") {
                tail = Some(rest);
                break;
            }
            lines.push(line.trim_end_matches(['\r', '\n']).to_owned());
            rest = &rest[line.len()..];
        }
        if tail.is_none() {
            lines.clear();
        }
    }
    let key_at = |lines: &[String], key: &str| -> (Option<usize>, bool) {
        for (i, l) in lines.iter().enumerate() {
            if let Some((k, v)) = l.split_once(':')
                && k.trim().eq_ignore_ascii_case(key)
            {
                let v = v.trim();
                return (Some(i), !matches!(v, "" | "\"\"" | "''"));
            }
        }
        (None, false)
    };
    let mut changed = false;
    for &(key, value, overwrite) in props {
        let (at, set) = key_at(&lines, key);
        let value = value.trim();
        if (set && !overwrite) || value.is_empty() {
            continue;
        }
        let line = format!("{key}: {}", yaml_value(value));
        if let Some(i) = at {
            if lines[i] != line {
                lines[i] = line;
                changed = true;
            }
            continue;
        }
        changed = true;
        if !["title", "author", "date"].contains(&key) {
            lines.push(line);
            continue;
        }
        // The properties card's order: title, subtitle, author, topic, then the rest.
        let mut pos = 0;
        for k in ["title", "subtitle", "author", "topic"] {
            if k == key {
                break;
            }
            if let (Some(j), _) = key_at(&lines, k)
                && j >= pos
            {
                pos = j + 1;
            }
        }
        lines.insert(pos, line);
    }
    if !changed {
        return content.to_string();
    }
    let mut result = String::with_capacity(content.len() + 128);
    result.push_str("---");
    result.push_str(nl);
    for line in lines {
        result.push_str(&line);
        result.push_str(nl);
    }
    if let Some(tail) = tail {
        result.push_str(tail);
    } else {
        result.push_str("---");
        result.push_str(nl);
        if !content.is_empty() && !content.starts_with(nl) {
            result.push_str(nl);
        }
        result.push_str(content);
    }
    result
}

/// A front matter value, quoted when YAML would read it as something else.
fn yaml_value(v: &str) -> String {
    let plain = !v.starts_with(|c: char| "!&*-?[]{}|>'\"%@`#,".contains(c))
        && !v.contains(": ")
        && !v.contains(" #")
        && !v.ends_with(':');
    if plain {
        v.into()
    } else {
        format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

/// Today as "January 2, 2006".
pub fn today() -> String {
    chrono::Local::now().format("%B %-d, %Y").to_string()
}

/// The author a new document gets: the Default author setting, else the account's full name.
pub fn default_author() -> String {
    if let Some(a) = crate::settings::global().author {
        return a.trim().to_string();
    }
    account_name().to_string()
}

/// Avoid launching a subprocess on every autosave.
pub(crate) fn account_name() -> &'static str {
    static NAME: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        std::process::Command::new("id")
            .arg("-F")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    });
    &NAME
}

/// A file's version as (size, modified), to notice outside edits without reading it.
pub type Stamp = Option<(u64, SystemTime)>;

pub fn stamp(p: &Path) -> Stamp {
    let m = std::fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_the_version_last_and_updates_it() {
        assert_eq!(
            stamp_version("---\ntitle: A\n---\nBody\n", "1.2.0"),
            "---\ntitle: A\npeanut-version: 1.2.0\n---\nBody\n"
        );
        assert_eq!(
            stamp_version("---\npeanut-version: 1.0.0\ntitle: A\n---\n", "1.2.0"),
            "---\npeanut-version: 1.2.0\ntitle: A\n---\n"
        );
        let same = "---\npeanut-version: 1.2.0\n---\nBody\n";
        assert_eq!(stamp_version(same, "1.2.0"), same);
    }

    #[test]
    fn fills_only_missing_properties_in_card_order() {
        assert_eq!(
            fill_properties("Body", "my essay", "Ann", "May 1, 2026"),
            "---\ntitle: My Essay\nauthor: Ann\ndate: May 1, 2026\n---\n\nBody"
        );
        assert_eq!(
            fill_properties(
                "---\nsubtitle: S\ntitle: \"\"\ndate: x\n---\nB",
                "n",
                "",
                "today"
            ),
            "---\nsubtitle: S\ntitle: N\ndate: x\n---\nB"
        );
        let full = "---\ntitle: T\nauthor: A\ndate: D\n---\n";
        assert_eq!(fill_properties(full, "n", "B", "E"), full);
        assert_eq!(
            fill_properties("---\r\ntitle: T\r\n---\r\nBody", "n", "A", "D"),
            "---\r\ntitle: T\r\nauthor: A\r\ndate: D\r\n---\r\nBody"
        );
        assert_eq!(
            fill_properties("", "a: b", "", ""),
            "---\ntitle: \"A: B\"\n---\n"
        );
    }

    #[test]
    fn failed_save_as_restores_replaced_sidecars() {
        let dir = crate::atomicfile::test_dir();
        let from = dir.join("Draft.md");
        let to = dir.join("Book.peanut/Book.md");
        std::fs::create_dir_all(&to).unwrap(); // the final Markdown write must fail
        let bib = sidecar(&to, "bib");
        let settings = sidecar(&to, "settings.json");
        std::fs::write(&bib, "old references").unwrap();
        std::fs::write(&settings, "{}").unwrap();
        std::fs::write(sidecar(&from, "bib"), "new references").unwrap();
        std::fs::write(sidecar(&from, "template.json"), "{}").unwrap();
        assert!(save_as(Some(&from), None, &to, "new").is_err());
        assert_eq!(std::fs::read_to_string(bib).unwrap(), "old references");
        assert_eq!(std::fs::read_to_string(settings).unwrap(), "{}");
        assert!(!sidecar(&to, "template.json").exists());
    }

    #[test]
    fn packages_and_names() {
        assert_eq!(
            package_for(Path::new("/d/My Essay.md")),
            Path::new("/d/My Essay.peanut/My Essay.md")
        );
        assert_eq!(
            package_for(Path::new("/d/x.peanut")),
            Path::new("/d/x.peanut/x.md")
        );
        assert_eq!(safe_file_name(" a/b:c "), "a-b-c");
        assert_eq!(safe_file_name("///"), "Untitled");
        let md = Path::new("/d/N.peanut/N.md");
        assert_eq!(shown_path(md), Path::new("/d/N.peanut"));
        assert_eq!(save_dir(md).unwrap(), Path::new("/d"));
        assert_eq!(shown_path(Path::new("/d/N.md")), Path::new("/d/N.md"));
    }

    #[test]
    fn opens_a_package_by_its_markdown() {
        let dir = std::env::temp_dir().join(format!("pw-doc-test-{}", std::process::id()));
        let pkg = dir.join("Essay.peanut");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("Old.md"), "x").unwrap();
        assert_eq!(doc_file(&pkg).unwrap().file_name().unwrap(), "Old.md");
        std::fs::write(pkg.join("Essay.md"), "x").unwrap();
        assert_eq!(doc_file(&pkg).unwrap().file_name().unwrap(), "Essay.md");
        std::fs::remove_file(pkg.join("Essay.md")).unwrap();
        std::fs::write(pkg.join("Other.md"), "x").unwrap();
        assert!(doc_file(&pkg).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
