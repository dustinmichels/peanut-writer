//! The `pw` command for apps installed from the disk image: a link in /usr/local/bin to the app's
//! own binary (what the Homebrew cask's `binary` does), so `pw file.md` and `pw .` work in Terminal.

use std::path::{Path, PathBuf};

const LINK: &str = "/usr/local/bin/pw";

/// Links `pw` to this app, asking for an administrator's password if /usr/local/bin needs one.
pub fn install() -> Result<String, String> {
    let exe = std::env::current_exe()
        .and_then(|e| e.canonicalize())
        .map_err(|e| e.to_string())?;
    if !exe.to_string_lossy().contains(".app/Contents/MacOS/") {
        return Err("Only the installed app can add the pw command; for a development build, run `mise run install`.".into());
    }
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
        std::os::unix::fs::symlink(&exe, link)
    });
    if linked.is_err() {
        as_admin(&format!(
            "mkdir -p /usr/local/bin && ln -sfn {} {LINK}",
            shell_quote(&exe.to_string_lossy())
        ))?;
    }
    Ok("Added the pw command: in Terminal, `pw file.md` opens a document and `pw .` the documents in a folder".into())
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

/// Where `link` points, if it's a link to a Peanut Writer app's binary.
fn ours(link: &Path) -> Option<PathBuf> {
    std::fs::read_link(link)
        .ok()
        .filter(|t| t.to_string_lossy().ends_with(".app/Contents/MacOS/pw"))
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
    fn quotes_paths_for_sh() {
        assert_eq!(
            shell_quote("/Applications/Peanut Writer's.app"),
            r"'/Applications/Peanut Writer'\''s.app'"
        );
    }
}
