//! Updates. Releases are published on GitHub (`mise run release`). Release builds running from an
//! app bundle check there at launch and then daily, silently unless there is a newer release;
//! Check for Updates… (`check`) also says when there is none or the check failed. Nothing is
//! downloaded without asking: an alert (`announce`) and the status bar offer `Status::Available`
//! with Update, Later and Release Notes. Update (`update`) downloads the release's disk image, checks it against its
//! `checksums.txt`, and copies the app out of it beside this one: `Status::Ready` offers Restart &
//! Apply (`restart_and_apply`), which swaps the new app in for this one and reopens it. A copy that
//! can't replace itself (opened from the disk image, or in a folder the user can't change) opens
//! the disk image's download in the browser instead.

use std::{
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use gpui::{App, AppContext, Entity, Global, PromptLevel};

const RELEASE_REPO: &str = "dustinmichels/peanut-writer";
const DMG: &str = "Peanut-Writer.dmg";
const CHECKSUMS: &str = "checksums.txt";
const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Folders beside the app an update is staged in.
const STAGING_PREFIX: &str = ".pw-update-";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// "1.2.3".
    pub version: String,
    /// The release's page on GitHub.
    pub notes_url: String,
    /// Why this copy can't replace itself (Update then downloads the disk image in the browser).
    pub cant_replace: Option<String>,
    dmg_url: String,
    checksums_url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Idle,
    Checking,
    /// After Check for Updates…: this version is the newest.
    UpToDate {
        current: String,
    },
    Available(Release),
    Downloading(Release),
    /// Downloaded and staged: Restart & Apply.
    Ready(Release),
    /// After Check for Updates… or a download.
    Failed(String),
}

pub struct Updater {
    status: Status,
    /// The new app, staged beside this one, while `Ready`.
    staged: Option<PathBuf>,
}

struct GlobalUpdater(Entity<Updater>);
impl Global for GlobalUpdater {}

/// Sets the updater up; in a release build running from an app bundle, also checks now and daily.
pub fn init(cx: &mut App) {
    let e = cx.new(|_| Updater {
        status: Status::Idle,
        staged: None,
    });
    cx.set_global(GlobalUpdater(e));
    let Ok(bundle) = app_bundle() else { return };
    if cfg!(debug_assertions) {
        return;
    }
    remove_abandoned(&bundle);
    cx.spawn(async move |cx| {
        loop {
            cx.update(|cx| run_check(false, cx));
            cx.background_executor().timer(INTERVAL).await;
        }
    })
    .detach();
}

/// The updater, to observe for status changes (`cx.observe`). None before `init`.
pub fn updater(cx: &App) -> Option<Entity<Updater>> {
    cx.try_global::<GlobalUpdater>().map(|g| g.0.clone())
}

pub fn status(cx: &App) -> Status {
    updater(cx).map_or(Status::Idle, |u| u.read(cx).status.clone())
}

fn set(status: Status, staged: Option<PathBuf>, cx: &mut App) {
    if let Some(u) = updater(cx) {
        u.update(cx, |u, cx| {
            u.status = status.clone();
            u.staged = staged;
            cx.notify();
        });
    }
    // Deferred: a click in the status bar sets this while its window is leased.
    cx.defer(move |cx| announce(status, cx));
}

/// Puts a check's result, an offer or a staged update in front of the user as an alert in the
/// front window; its buttons do what the status bar's do.
fn announce(shown: Status, cx: &mut App) {
    let (msg, detail, answers): (String, Option<String>, &[&str]) = match &shown {
        Status::UpToDate { current } => (
            format!("Peanut Writer {current} is the newest version."),
            None,
            &["OK"],
        ),
        Status::Failed(e) => (e.clone(), None, &["OK"]),
        Status::Available(rel) => (
            format!("Peanut Writer {} is available.", rel.version),
            Some(format!(
                "You have {}.{}",
                env!("CARGO_PKG_VERSION"),
                rel.cant_replace
                    .as_deref()
                    .map_or(String::new(), |why| format!(" {why}"))
            )),
            if rel.cant_replace.is_some() {
                &["Download", "Release Notes", "Later"]
            } else {
                &["Update", "Release Notes", "Later"]
            },
        ),
        Status::Ready(rel) => (
            format!("Peanut Writer {} is ready.", rel.version),
            Some("Restart Peanut Writer to finish updating.".into()),
            &["Restart & Apply", "Later"],
        ),
        Status::Idle | Status::Checking | Status::Downloading(_) => return,
    };
    let Some(w) = cx
        .active_window()
        .or_else(|| cx.windows().into_iter().next())
    else {
        return;
    };
    cx.update_window(w, |_, window, cx| {
        let level = if matches!(shown, Status::Failed(_)) {
            PromptLevel::Warning
        } else {
            PromptLevel::Info
        };
        let rx = window.prompt(level, &msg, detail.as_deref(), answers, cx);
        cx.spawn(async move |cx| {
            let Ok(answer) = rx.await else { return };
            cx.update(|cx| {
                // Already answered in the status bar, or another window's alert.
                if status(cx) != shown {
                    return;
                }
                match (&shown, answer) {
                    (Status::Available(_), 0) => update(cx),
                    (Status::Available(_), 1) => release_notes(cx),
                    (Status::Ready(_), 0) => restart_and_apply(cx),
                    // Later on a staged update keeps Restart & Apply in the status bar.
                    (Status::Ready(_), _) => {}
                    _ => dismiss(cx),
                }
            });
        })
        .detach();
    })
    .ok();
}

/// Check for Updates…: asks GitHub for a newer release, saying also when there is none or the
/// check failed.
pub fn check(cx: &mut App) {
    run_check(true, cx);
}

fn run_check(asked: bool, cx: &mut App) {
    match status(cx) {
        // Busy, or already offered: a daily check doesn't undo a staged update.
        Status::Checking | Status::Downloading(_) | Status::Ready(_) => return,
        Status::Available(_) if !asked => return,
        _ => {}
    }
    if asked {
        set(Status::Checking, None, cx);
    }
    let current = env!("CARGO_PKG_VERSION");
    let task = cx
        .background_executor()
        .spawn(async move { latest(current) });
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| {
            let status = match result {
                Ok(Some(rel)) => Status::Available(rel),
                Ok(None) if asked => Status::UpToDate {
                    current: current.into(),
                },
                Err(e) if asked => Status::Failed(format!("Couldn’t check for updates: {e}")),
                Err(e) => {
                    eprintln!("pw: checking for updates: {e}");
                    Status::Idle
                }
                Ok(None) => Status::Idle,
            };
            set(status, None, cx);
        });
    })
    .detach();
}

/// Later: hides the offer (or the check's result) until the next check.
pub fn dismiss(cx: &mut App) {
    if !matches!(status(cx), Status::Checking | Status::Downloading(_)) {
        set(Status::Idle, None, cx);
    }
}

/// Opens the offered release's notes in the browser.
pub fn release_notes(cx: &mut App) {
    if let Status::Available(r) | Status::Ready(r) = status(cx) {
        cx.open_url(&r.notes_url);
    }
}

/// Update (Download, for a copy that can't replace itself): downloads and stages the offered
/// release, then `Status::Ready`.
pub fn update(cx: &mut App) {
    let Status::Available(rel) = status(cx) else {
        return;
    };
    if rel.cant_replace.is_some() {
        cx.open_url(&format!(
            "https://github.com/{RELEASE_REPO}/releases/latest/download/{DMG}"
        ));
        set(Status::Idle, None, cx);
        return;
    }
    set(Status::Downloading(rel.clone()), None, cx);
    let task = cx.background_executor().spawn({
        let rel = rel.clone();
        async move { stage(&rel) }
    });
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| match result {
            Ok(app) => set(Status::Ready(rel), Some(app), cx),
            Err(e) => set(
                Status::Failed(format!("Couldn’t download the update: {e}")),
                None,
                cx,
            ),
        });
    })
    .detach();
}

/// Restart & Apply: swaps the staged app in for this one, then quits (as ⌘Q does, asking about
/// unsaved documents) and reopens it.
pub fn restart_and_apply(cx: &mut App) {
    let Some(u) = updater(cx) else { return };
    let Some(new) = u.read(cx).staged.clone() else {
        return;
    };
    match apply(&new) {
        // shortcut: a cancelled quit leaves the new app swapped in, reopened whenever this one ends.
        Ok(()) => cx.dispatch_action(&crate::Quit),
        Err(e) => set(
            Status::Failed(format!("Couldn’t apply the update: {e}")),
            None,
            cx,
        ),
    }
}

/// The newest release if it's newer than `current`.
fn latest(current: &str) -> Result<Option<Release>, String> {
    let url = format!("https://api.github.com/repos/{RELEASE_REPO}/releases/latest");
    let body = match ureq::get(&url)
        .header("User-Agent", "Peanut Writer")
        .header("Accept", "application/vnd.github+json")
        .call()
    {
        Err(ureq::Error::StatusCode(404)) => return Ok(None), // no release yet
        r => r
            .map_err(|e| e.to_string())?
            .body_mut()
            .read_to_string()
            .map_err(|e| e.to_string())?,
    };
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().unwrap_or_default();
    let Some(version) = tag.strip_prefix('v').filter(|t| newer(t, current)) else {
        return Ok(None);
    };
    let asset = |name: &str| {
        v["assets"].as_array()?.iter().find(|a| a["name"] == name)?["browser_download_url"]
            .as_str()
            .map(String::from)
    };
    let dmg_url = asset(DMG).ok_or(format!("release {tag} has no {DMG}"))?;
    Ok(Some(Release {
        version: version.into(),
        notes_url: v["html_url"].as_str().map_or_else(
            || format!("https://github.com/{RELEASE_REPO}/releases/latest"),
            String::from,
        ),
        cant_replace: why_not_replaceable(),
        dmg_url,
        checksums_url: asset(CHECKSUMS).ok_or(format!("release {tag} has no {CHECKSUMS}"))?,
    }))
}

/// Whether version `a` ("1.2.3") is newer than `b`.
fn newer(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Option<Vec<u64>> { s.split('.').map(|n| n.parse().ok()).collect() };
    matches!((parse(a), parse(b)), (Some(a), Some(b)) if a > b)
}

/// The .app this runs from.
fn app_bundle() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let macos = exe
        .parent()
        .filter(|d| d.file_name().is_some_and(|n| n == "MacOS"));
    match macos.and_then(Path::parent).and_then(Path::parent) {
        Some(b) if b.extension().is_some_and(|e| e == "app") => Ok(b.to_path_buf()),
        _ => Err(io::Error::other("not in an app bundle")),
    }
}

/// Why this copy can't update in place, or None if it can: the update is staged in the app's
/// folder and swapped there, so the folder must be one the user can change. An app opened from
/// the disk image, or from Downloads before it was moved (macOS then runs it from a read-only
/// copy), is in one they can't.
fn why_not_replaceable() -> Option<String> {
    let Ok(bundle) = app_bundle() else {
        return Some("This copy can’t update itself.".into());
    };
    let probe = bundle.with_file_name(format!("{STAGING_PREFIX}probe-{}", std::process::id()));
    match std::fs::create_dir(&probe) {
        Ok(()) => {
            std::fs::remove_dir(&probe).ok();
            None
        }
        Err(_) => Some(
            "This copy can’t update itself where it is; it needs to be in Applications.".into(),
        ),
    }
}

/// Deletes updates staged beside the app but never applied, which would otherwise sit in
/// Applications as a hidden second copy.
fn remove_abandoned(bundle: &Path) {
    let Some(parent) = bundle.parent() else {
        return;
    };
    for e in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(STAGING_PREFIX)
            && let Err(err) = std::fs::remove_dir_all(e.path())
        {
            eprintln!("pw: removing an abandoned update: {err}");
        }
    }
}

/// Downloads `rel`'s disk image beside the app, checks it, and copies its app out: the new app.
fn stage(rel: &Release) -> Result<PathBuf, String> {
    let bundle = app_bundle().map_err(|e| e.to_string())?;
    let dir = bundle.with_file_name(format!("{STAGING_PREFIX}{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let result = stage_in(rel, &bundle, &dir);
    if result.is_err() {
        std::fs::remove_dir_all(&dir).ok();
    }
    result
}

fn stage_in(rel: &Release, bundle: &Path, dir: &Path) -> Result<PathBuf, String> {
    let dmg = dir.join(DMG);
    let mut res = ureq::get(&rel.dmg_url)
        .header("User-Agent", "Peanut Writer")
        .call()
        .map_err(|e| e.to_string())?;
    let mut file = std::fs::File::create(&dmg).map_err(|e| e.to_string())?;
    io::copy(&mut res.body_mut().as_reader(), &mut file).map_err(|e| e.to_string())?;
    drop(file);

    {
        let sums = ureq::get(&rel.checksums_url)
            .header("User-Agent", "Peanut Writer")
            .call()
            .and_then(|mut r| r.body_mut().read_to_string())
            .map_err(|e| e.to_string())?;
        let want = sums
            .lines()
            .find_map(|l| {
                l.strip_suffix(DMG)
                    .map(|h| h.trim().trim_end_matches('*').trim().to_string())
            })
            .ok_or(format!("{CHECKSUMS} doesn't list {DMG}"))?;
        let got = run(Command::new("shasum").args(["-a", "256"]).arg(&dmg))?;
        if got.split_whitespace().next() != Some(want.as_str()) {
            return Err(format!("{DMG} doesn't match its checksum"));
        }
    }

    let mnt = dir.join("mnt");
    run(Command::new("hdiutil")
        .args([
            "attach",
            "-nobrowse",
            "-readonly",
            "-noautoopen",
            "-quiet",
            "-mountpoint",
        ])
        .arg(&mnt)
        .arg(&dmg))?;
    let copied = (|| {
        let app = mnt.join("Peanut Writer.app");
        let new = dir.join(bundle.file_name().unwrap_or(app.as_os_str()));
        run(Command::new("ditto").arg(&app).arg(&new))?;
        Ok::<_, String>(new)
    })();
    run(Command::new("hdiutil").args(["detach", "-quiet"]).arg(&mnt)).ok();
    let new = copied?;
    std::fs::remove_file(&dmg).ok();
    run(Command::new("codesign").args([
        "--verify", "--deep", "--strict",
        "-R=anchor apple generic and identifier \"com.dustinmichels.peanutwriter\" and certificate leaf[subject.OU] = \"LLM5F36KYW\"",
    ]).arg(&new))
        .map_err(|e| format!("the new app's signature is broken: {e}"))?;
    Ok(new)
}

/// Swaps `new` in for the running app and starts a helper that reopens it once this process ends.
fn apply(new: &Path) -> Result<(), String> {
    let bundle = app_bundle().map_err(|e| e.to_string())?;
    let dir = new.parent().ok_or("no staging folder")?;
    let old = dir.join("old.app");
    std::fs::rename(&bundle, &old).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(new, &bundle) {
        std::fs::rename(&old, &bundle).ok();
        return Err(e.to_string());
    }
    Command::new("/bin/sh")
        .args([
            "-c",
            r#"while kill -0 "$0" 2>/dev/null; do sleep 0.2; done; rm -rf "$2"; open "$1""#,
        ])
        .arg(std::process::id().to_string())
        .arg(&bundle)
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Runs `cmd`, its stdout, or its stderr as the error.
fn run(cmd: &mut Command) -> Result<String, String> {
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updater_compares_versions() {
        assert!(newer("1.2.10", "1.2.9"));
        assert!(newer("2.0.0", "1.9.9"));
        assert!(!newer("1.2.3", "1.2.3"));
        assert!(!newer("1.2.3", "1.10.0"));
        assert!(!newer("dev", "1.0.0"));
    }
}
