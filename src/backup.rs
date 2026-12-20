//! Timestamped copies of a document in `backups/<datetime>/` folders beside
//! it: its text, its references (`Name.bib`) and the pictures it shows, in
//! `images/` as beside the document.

use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, Local, NaiveDateTime, TimeDelta, TimeZone};

use crate::atomicfile;
use crate::versions::{dir, file_name, millis, stem};

/// The backups kept of each document: the newest `RECENT`, and of older ones
/// the newest of each day, for `DAYS` days.
pub const RECENT: usize = 4;
pub const DAYS: usize = 3;

/// The backups folder's name, inside the document's folder.
pub const FOLDER: &str = "backups";

/// Folders are named in local time with its UTC offset, so the repeated hour
/// when clocks go back still sorts in order. Older ones (`OLD_STAMP`) are
/// local time alone.
const STAMP: &str = "%Y-%m-%dT%H-%M-%S%z";
const OLD_STAMP: &str = "%Y-%m-%dT%H-%M-%S";

/// One backup of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    /// When it was made, in Unix milliseconds.
    pub saved: i64,
    /// Its Markdown copy.
    pub path: PathBuf,
}

/// What a backup keeps of a document.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub text: String,
    /// Its references; `None` if it has none.
    pub bib: Option<Vec<u8>>,
    /// Absolute paths of the pictures it shows, in its folder.
    pub pictures: Vec<PathBuf>,
}

/// Backs up the document at `md` (its text, sibling `Name.bib`, and
/// `pictures`, absolute paths of those it shows) if its text or references
/// changed since its newest backup. Returns whether a backup was made.
pub fn backup(md: &Path, pictures: &[PathBuf], now: DateTime<Local>) -> io::Result<bool> {
    let bib = match fs::read(dir(md).join(format!("{}.bib", stem(md)))) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let snap = Snapshot { text: fs::read_to_string(md)?, bib, pictures: pictures.to_vec() };
    if !changed(md, &snap) {
        return Ok(false);
    }
    write(md, &snap, now.fixed_offset())?;
    Ok(true)
}

/// The document's backups, newest first.
pub fn list(doc: &Path) -> Vec<Backup> {
    stamps(doc).into_iter().rev().map(|s| Backup { saved: s.saved, path: s.path }).collect()
}

/// Whether `snap`'s text or references differ from the newest backup of the
/// document (true if it has none).
pub fn changed(doc: &Path, snap: &Snapshot) -> bool {
    let Some(newest) = stamps(doc).pop() else { return true };
    if fs::read(&newest.path).ok().as_deref() != Some(snap.text.as_bytes()) {
        return true;
    }
    let bib = match fs::read(stamp_dir(doc, &newest.name).join(format!("{}.bib", stem(doc)))) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
        Err(_) => return true,
    };
    bib != snap.bib.as_deref().unwrap_or_default()
}

/// Saves `snap` as a backup of the document in a folder stamped with `at`,
/// or just after its newest backup if that's later, then prunes its backups
/// to those kept. A backup that can't be pruned is left.
pub fn write(doc: &Path, snap: &Snapshot, mut at: DateTime<FixedOffset>) -> io::Result<()> {
    // Always the newest: one listed before others would be pruned as soon as
    // it's made, once the clock has gone back past them. One in the same
    // second as the last takes the next rather than replace it.
    let mut prev = None;
    if let Some(last) = stamps(doc).pop() {
        prev = Some(stamp_dir(doc, &last.name));
        let next = last.at + TimeDelta::seconds(1);
        if at < next {
            at = next.with_timezone(at.offset());
        }
    }
    let sdir = stamp_dir(doc, &at.format(STAMP).to_string());
    let fresh = !sdir.exists(); // else another document's backup shares it
    fs::create_dir_all(&sdir)?;
    // The text goes last, whole or not at all: it's what lists the backup.
    let mut written = Vec::new();
    let res = (|| {
        let base = dir(doc);
        for p in &snap.pictures {
            let Ok(rel) = p.strip_prefix(base) else { continue };
            if rel.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
                continue;
            }
            let dst = sdir.join(rel);
            if fs::symlink_metadata(&dst).is_ok() {
                continue; // shown twice, or a backup sharing the folder has it
            }
            fs::create_dir_all(dir(&dst))?;
            keep_picture(p, &dst, prev.as_deref(), rel)?;
            written.push(dst);
        }
        if let Some(bib) = &snap.bib {
            let p = sdir.join(format!("{}.bib", stem(doc)));
            atomicfile::write(&p, bib)?;
            written.push(p);
        }
        atomicfile::write(&sdir.join(file_name(doc)), snap.text.as_bytes())
    })();
    if let Err(e) = res {
        if fresh {
            let _ = fs::remove_dir_all(&sdir);
        }
        for p in &written {
            let _ = fs::remove_file(p);
        }
        return Err(e);
    }
    for old in stale(&stamps(doc)) {
        remove(doc, old);
    }
    Ok(())
}

/// Copies the picture at `src` to `dst` at the least cost in space: a hard
/// link to the previous backup's copy if unchanged since, else a clone where
/// the disk can make one (APFS, via `fs::copy`), else a copy.
fn keep_picture(src: &Path, dst: &Path, prev: Option<&Path>, rel: &Path) -> io::Result<()> {
    let info = fs::metadata(src)?;
    if let Some(prev) = prev {
        let old = prev.join(rel);
        if let Ok(o) = fs::symlink_metadata(&old)
            && o.is_file()
            && o.len() == info.len()
            && o.modified().ok() == info.modified().ok()
            && fs::hard_link(&old, dst).is_ok()
        {
            return Ok(());
        }
    }
    copy_file(src, dst, info.modified()?)
}

/// Copies `src` to the new file `dst`, keeping its modification time (which
/// `keep_picture` compares). On macOS `fs::copy` clones on APFS.
fn copy_file(src: &Path, dst: &Path, modified: std::time::SystemTime) -> io::Result<()> {
    if fs::symlink_metadata(dst).is_ok() {
        return Err(io::Error::from(ErrorKind::AlreadyExists));
    }
    let res = fs::copy(src, dst).and_then(|_| fs::File::options().write(true).open(dst)?.set_modified(modified));
    if res.is_err() {
        let _ = fs::remove_file(dst);
    }
    res
}

/// The backups of `stamps` (oldest first) not kept: all but the newest
/// `RECENT` and, before them, the newest of each of `DAYS` days.
fn stale(stamps: &[Stamp]) -> Vec<&Stamp> {
    let day = |s: &Stamp| s.at.with_timezone(&Local).date_naive();
    let mut old = Vec::new();
    let mut days = 0;
    for i in (0..stamps.len().saturating_sub(RECENT)).rev() {
        if day(&stamps[i]) != day(&stamps[i + 1]) && days < DAYS {
            days += 1;
            continue;
        }
        old.push(&stamps[i]);
    }
    old
}

/// Deletes the backup `old` of the document, and its folder unless another
/// document's backup shares it.
fn remove(doc: &Path, old: &Stamp) {
    let sdir = stamp_dir(doc, &old.name);
    let _ = fs::remove_file(&old.path);
    let _ = fs::remove_file(sdir.join(format!("{}.bib", stem(doc))));
    if file_name(&old.path) == format!("{}.md", stem(doc)) {
        // Older backups also hold a Word copy.
        let _ = fs::remove_file(sdir.join(format!("{}.docx", stem(doc))));
    }
    if let Ok(entries) = fs::read_dir(&sdir) {
        let names: Vec<_> = entries.flatten().map(|e| e.file_name()).collect();
        if names.is_empty() || names.len() == 1 && names[0] == "images" {
            let _ = fs::remove_dir_all(&sdir);
        }
    }
}

/// Puts back the pictures of the backup at `path` (a `Backup`'s path) that
/// the document's folder lacks, and returns the backup's text and references
/// (`None` if it holds none).
pub fn restore(doc: &Path, path: &Path) -> io::Result<(String, Option<Vec<u8>>)> {
    let text = fs::read_to_string(path)?;
    let bdir = dir(path);
    let bib = match fs::read(bdir.join(format!("{}.bib", stem(doc)))) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    match put_back(&bdir.join("images"), bdir, dir(doc)) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e), // NotFound: no pictures
        _ => Ok((text, bib)),
    }
}

/// Copies the files under `d` (in `from`) to the same place in `to`, never
/// over one that's there.
fn put_back(d: &Path, from: &Path, to: &Path) -> io::Result<()> {
    for e in fs::read_dir(d)? {
        let e = e?;
        let (p, t) = (e.path(), e.file_type()?);
        if t.is_dir() {
            put_back(&p, from, to)?;
        } else if t.is_file() {
            let dst = to.join(p.strip_prefix(from).expect("under from"));
            if fs::symlink_metadata(&dst).is_ok() {
                continue;
            }
            fs::create_dir_all(dir(&dst))?;
            copy_file(&p, &dst, e.metadata()?.modified()?)?;
        }
    }
    Ok(())
}

fn stamp_dir(doc: &Path, stamp: &str) -> PathBuf {
    dir(doc).join(FOLDER).join(stamp)
}

/// A backup: its folder's name, the time that stands for, its copy of the
/// document and when the copy was made (Unix ms).
struct Stamp {
    name: String,
    at: DateTime<FixedOffset>,
    path: PathBuf,
    saved: i64,
}

/// Reads a backup folder's name (`\d{4}-\d{2}-\d{2}T\d{2}-\d{2}-\d{2}([+-]\d{4})?`).
fn parse_stamp(name: &str) -> Option<DateTime<FixedOffset>> {
    let shape = |s: &str, p: &str| {
        s.len() == p.len() && s.bytes().zip(p.bytes()).all(|(c, q)| if q == b'9' { c.is_ascii_digit() } else { c == q })
    };
    const OLD: &str = "9999-99-99T99-99-99";
    if shape(name, OLD) {
        let t = NaiveDateTime::parse_from_str(name, OLD_STAMP).ok()?;
        return Local.from_local_datetime(&t).earliest().map(|t| t.fixed_offset());
    }
    let (head, off) = name.split_at_checked(OLD.len())?;
    if !shape(head, OLD) || !(shape(off, "+9999") || shape(off, "-9999")) {
        return None;
    }
    DateTime::parse_from_str(name, STAMP).ok()
}

/// The document's backups, oldest first: the stamped folders holding a copy
/// of it, so `notes.md` doesn't claim `notes-draft.md`'s. Copies were once
/// all named `Name.md`: such a copy counts as `notes.txt`'s only while
/// there's no `notes.md` beside it.
fn stamps(doc: &Path) -> Vec<Stamp> {
    let Ok(entries) = fs::read_dir(dir(doc).join(FOLDER)) else { return Vec::new() };
    let mut names = vec![file_name(doc)];
    let legacy = format!("{}.md", stem(doc));
    if legacy != names[0] && !owns_legacy(doc, &dir(doc).join(&legacy)) {
        names.push(legacy);
    }
    let mut out = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Some(at) = parse_stamp(&name) else { continue };
        for n in &names {
            let p = stamp_dir(doc, &name).join(n);
            if let Ok(m) = fs::metadata(&p) {
                // The folder's time, unless the copy was made before it: a
                // backup stamped after future-dated ones shows when it was made.
                let saved = m.modified().map_or(i64::MAX, millis).min(at.timestamp_millis());
                out.push(Stamp { name, at, path: p, saved });
                break;
            }
        }
    }
    out.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.name.cmp(&b.name)));
    out
}

/// Whether `md`, the `Name.md` beside the document, is another document,
/// which `Name.md` backup copies belong to.
fn owns_legacy(doc: &Path, md: &Path) -> bool {
    let Ok(a) = fs::metadata(md) else { return false };
    fs::metadata(doc).map_or(true, |b| (a.dev(), a.ino()) != (b.dev(), b.ino()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atomicfile::test_dir;

    fn snap(text: &str) -> Snapshot {
        Snapshot { text: text.into(), ..Default::default() }
    }

    fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<FixedOffset> {
        FixedOffset::east_opt(0).unwrap().with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap()
    }

    fn local(y: i32, mo: u32, d: u32, h: u32) -> DateTime<FixedOffset> {
        Local.with_ymd_and_hms(y, mo, d, h, 0, 0).unwrap().fixed_offset()
    }

    fn texts(doc: &Path) -> Vec<String> {
        list(doc).iter().map(|b| fs::read_to_string(&b.path).unwrap()).collect()
    }

    #[test]
    fn backup_keeps_newest_per_document() {
        let d = test_dir();
        let notes = d.join("notes.md");
        let draft = d.join("notes-draft.md");
        let start = utc(2026, 11, 10, 9, 0);
        write(&draft, &snap("draft"), start).unwrap();
        for i in 0..RECENT + 2 {
            write(&notes, &snap("v"), start + TimeDelta::minutes(i as i64)).unwrap();
        }
        let got = stamps(&notes);
        assert_eq!(got.len(), RECENT);
        assert_eq!(got[0].name, "2026-11-10T09-02-00+0000");
        assert!(!stamp_dir(&notes, "2026-11-10T09-01-00+0000").exists());
        let dr = stamps(&draft);
        assert_eq!(dr.len(), 1);
        assert_eq!(dr[0].name, "2026-11-10T09-00-00+0000");
    }

    #[test]
    fn backup_list_orders_by_instant() {
        let notes = test_dir().join("notes.md");
        let legacy = Local.with_ymd_and_hms(2026, 10, 31, 12, 0, 0).unwrap();
        let ldir = stamp_dir(&notes, &legacy.format(OLD_STAMP).to_string());
        fs::create_dir_all(&ldir).unwrap();
        fs::write(ldir.join("notes.md"), "legacy").unwrap();
        let edt = utc(2026, 11, 1, 5, 30).with_timezone(&FixedOffset::west_opt(4 * 3600).unwrap()); // 1:30 EDT
        let est = utc(2026, 11, 1, 6, 10).with_timezone(&FixedOffset::west_opt(5 * 3600).unwrap()); // 1:10 EST
        write(&notes, &snap("first"), edt).unwrap();
        write(&notes, &snap("second"), est).unwrap();
        assert_eq!(texts(&notes), ["second", "first", "legacy"]);
        assert!(!changed(&notes, &snap("second")));
    }

    #[test]
    fn backup_keeps_backups_of_the_same_second() {
        let notes = test_dir().join("notes.md");
        let at = local(2026, 11, 10, 9);
        write(&notes, &snap("first"), at).unwrap();
        write(&notes, &snap("second"), at + TimeDelta::milliseconds(100)).unwrap();
        assert_eq!(texts(&notes), ["second", "first"]);
    }

    #[test]
    fn backup_kept_after_clock_goes_back() {
        let notes = test_dir().join("notes.md");
        let now = local(2026, 11, 10, 9);
        for i in 0..RECENT + DAYS {
            write(&notes, &snap("from the future"), local(2126, 11, 10 + i as u32, 9)).unwrap();
        }
        write(&notes, &snap("now"), now).unwrap();
        let bs = list(&notes);
        assert_eq!(bs.len(), RECENT + DAYS);
        assert!(!changed(&notes, &snap("now")));
        assert!(bs[0].saved <= chrono::Utc::now().timestamp_millis());
    }

    #[test]
    fn backup_list_keeps_documents_of_one_name_apart() {
        let d = test_dir();
        let (md, txt) = (d.join("notes.md"), d.join("notes.txt"));
        let at = utc(2026, 11, 10, 9, 0);
        let old = stamp_dir(&txt, &at.format(STAMP).to_string());
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("notes.md"), "old txt").unwrap();
        fs::write(&txt, "").unwrap();
        write(&txt, &snap("txt"), at + TimeDelta::minutes(1)).unwrap();
        assert_eq!(texts(&txt), ["txt", "old txt"]);
        fs::write(&md, "").unwrap();
        write(&md, &snap("md"), at + TimeDelta::minutes(1)).unwrap();
        assert_eq!(texts(&txt), ["txt"]);
        assert_eq!(texts(&md), ["md", "old txt"]);
    }

    #[test]
    fn backup_keeps_references_and_pictures() {
        let d = test_dir();
        let notes = d.join("notes.md");
        let pic = d.join("images/a.png");
        fs::create_dir_all(dir(&pic)).unwrap();
        fs::write(&pic, "picture").unwrap();
        let at = local(2026, 11, 10, 9);
        let mut s = Snapshot { text: "![](images/a.png)".into(), bib: Some(b"@book{a,}".to_vec()), pictures: vec![pic.clone()] };
        write(&notes, &s, at).unwrap();
        assert!(!changed(&notes, &s) && changed(&notes, &snap(&s.text)), "changed doesn't compare references");
        s.text.push_str("\nmore");
        write(&notes, &s, at + TimeDelta::minutes(1)).unwrap();
        let bs = list(&notes);
        let first = fs::metadata(dir(&bs[1].path).join("images/a.png")).unwrap();
        let second = fs::metadata(dir(&bs[0].path).join("images/a.png")).unwrap();
        assert_eq!(first.ino(), second.ino(), "unchanged picture copied again");

        fs::remove_file(&pic).unwrap();
        let (text, bib) = restore(&notes, &bs[1].path).unwrap();
        assert_eq!(text, "![](images/a.png)");
        assert_eq!(bib.as_deref(), Some(&b"@book{a,}"[..]));
        assert_eq!(fs::read_to_string(&pic).unwrap(), "picture");
    }

    #[test]
    fn backup_keeps_one_per_earlier_day() {
        let notes = test_dir().join("notes.md");
        for day in 0..DAYS as u32 + 2 {
            for i in 0..3 {
                let at = local(2026, 11, 1 + day, 9 + i);
                write(&notes, &snap(&at.to_string()), at).unwrap();
            }
        }
        let got: Vec<_> = stamps(&notes).iter().map(|s| s.at.with_timezone(&Local).format("%d %H").to_string()).collect();
        assert_eq!(got, ["01 11", "02 11", "03 11", "04 11", "05 09", "05 10", "05 11"]);
    }
}
