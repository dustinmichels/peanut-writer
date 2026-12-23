//! The `pw` command for apps installed from the disk image: a link in /usr/local/bin to the app's
//! Contents/Resources/pw script (what the Homebrew cask's `binary` does), so `pw file.md` and
//! `pw .` open in the running app from Terminal.

use std::path::{Path, PathBuf};

use crate::document;

const LINK: &str = "/usr/local/bin/pw";

/// Links `pw` to this app, asking for an administrator's password if /usr/local/bin needs one.
pub fn install() -> Result<String, String> {
    let exe = std::env::current_exe()
        .and_then(|e| e.canonicalize())
        .map_err(|e| e.to_string())?;
    let script = exe
        .parent()
        .and_then(Path::parent)
        .map(|contents| contents.join("Resources/pw"))
        .filter(|s| exe.to_string_lossy().contains(".app/Contents/MacOS/") && s.is_file())
        .ok_or("Only the installed app can add the pw command; for a development build, run `mise run install`.")?;
    let link = Path::new(LINK);
    match std::fs::symlink_metadata(link) {
        Ok(m) if !m.file_type().is_symlink() => {
            return Err(format!(
                "{LINK} is already another program; remove it first"
            ));
        }
        Ok(_) if ours(link).is_none() => {
            return Err(format!(
                "{LINK} already links to another program; remove it first"
            ));
        }
        _ => {}
    }
    let linked = std::fs::create_dir_all("/usr/local/bin").and_then(|_| {
        std::fs::remove_file(link).ok();
        std::os::unix::fs::symlink(&script, link)
    });
    if linked.is_err() {
        as_admin(&format!(
            "mkdir -p /usr/local/bin && ln -sfn {} {LINK}",
            shell_quote(&script.to_string_lossy())
        ))?;
    }
    Ok("Added the pw command: in Terminal, `pw file.md` opens a document and `pw .` the documents in a folder".into())
}

/// `pw --convert a.md …`: makes `a.peanut` beside each Markdown file, bringing its sidecars and
/// pictures along as Save As does; the Markdown file stays. The exit code: 0, 1 if any failed, 2
/// for none given.
pub fn convert(paths: &[std::ffi::OsString]) -> i32 {
    if paths.is_empty() {
        eprintln!("usage: pw --convert FILE.md…");
        return 2;
    }
    let mut code = 0;
    for p in paths {
        let p = Path::new(p);
        match convert_one(p) {
            Ok(pkg) => println!("{}", pkg.display()),
            Err(e) => {
                eprintln!("pw: {}: {e}", p.display());
                code = 1;
            }
        }
    }
    code
}

/// The package made from the Markdown file `p`.
fn convert_one(p: &Path) -> Result<PathBuf, String> {
    if !p
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("md") || x.eq_ignore_ascii_case("markdown"))
    {
        return Err("not a Markdown file".into());
    }
    let md = std::fs::canonicalize(p).map_err(|e| e.to_string())?;
    if document::in_package(&md) {
        return Err("already in a package".into());
    }
    let text = String::from_utf8(std::fs::read(&md).map_err(|e| e.to_string())?)
        .map_err(|_| "isn't UTF-8 text")?;
    let to = document::package_for(&md);
    let pkg = document::shown_path(&to).to_path_buf();
    if std::fs::symlink_metadata(&pkg).is_ok() {
        return Err(format!("{} already exists", pkg.display()));
    }
    let text = document::stamp_version(
        &document::fill_properties(
            text.strip_prefix('\u{feff}').unwrap_or(&text),
            &document::name(&to),
            &document::default_author(),
            &document::today(),
        ),
        env!("CARGO_PKG_VERSION"),
    );
    document::save_as(Some(&md), md.parent(), &to, &text).map_err(|e| e.to_string())?;
    Ok(pkg)
}

/// Removes the link `install` made (not a `pw` someone else put there).
pub fn uninstall() -> Result<String, String> {
    let link = Path::new(LINK);
    if ours(link).is_none() {
        return Err(format!("{LINK} isn't Peanut Writer's, so it stays"));
    }
    if std::fs::remove_file(link).is_err() {
        as_admin(&format!("rm -f {LINK}"))?;
    }
    Ok("Removed the pw command".into())
}

/// Where `link` points, if it's a link to a Peanut Writer app's `pw` script (or its binary, which
/// older versions linked).
fn ours(link: &Path) -> Option<PathBuf> {
    std::fs::read_link(link).ok().filter(|t| {
        let t = t.to_string_lossy();
        t.ends_with(".app/Contents/Resources/pw") || t.ends_with(".app/Contents/MacOS/pw")
    })
}

/// Runs `script` in sh with administrator privileges: macOS asks for a password.
fn as_admin(script: &str) -> Result<(), String> {
    let out = std::process::Command::new("osascript")
        .arg("-e")
        .arg(format!(
            "do shell script \"{}\" with administrator privileges",
            script.replace('\\', "\\\\").replace('"', "\\\"")
        ))
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    Err(if err.contains("-128") {
        "Cancelled".into()
    } else {
        format!("Couldn't change {LINK}: {}", err.trim())
    })
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_markdown_to_a_package_with_its_pictures() {
        let dir = std::env::temp_dir().join(format!("pw-cli-convert-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("images/a.svg"), "<svg/>").unwrap();
        std::fs::write(dir.join("My Notes.bib"), "@misc{x}").unwrap();
        std::fs::write(dir.join("My Notes.md"), "# Hi\n\n![A](images/a.svg)\n").unwrap();

        let pkg = convert_one(&dir.join("My Notes.md")).unwrap();
        let pkg_md = std::fs::read_to_string(pkg.join("My Notes.md")).unwrap();
        assert!(
            pkg_md.contains("title: My Notes") && pkg_md.ends_with("# Hi\n\n![A](images/a.svg)\n")
        );
        assert!(pkg.join("images/a.svg").is_file() && pkg.join("My Notes.bib").is_file());
        assert!(dir.join("My Notes.md").is_file(), "the original stays");
        assert!(
            convert_one(&dir.join("My Notes.md"))
                .unwrap_err()
                .contains("already exists")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn quotes_paths_for_sh() {
        assert_eq!(
            shell_quote("/Applications/Peanut Writer's.app"),
            r"'/Applications/Peanut Writer'\''s.app'"
        );
    }
}
