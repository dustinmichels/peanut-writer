//! Writes files whole or not at all.

use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, Write as _};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Writes `data` to the file at `p` by renaming a new file in its folder over
/// it, so `p` never holds part of `data`, and a symlink at `p` is replaced
/// rather than written through. A file already at `p` keeps its permissions;
/// a new one is 0o644. An error names `p`, not the hidden temporary file.
pub fn write(p: &Path, data: &[u8]) -> io::Result<()> {
    let mode = match fs::symlink_metadata(p) {
        Ok(m) if m.is_file() => m.permissions().mode() & 0o777,
        _ => 0o644,
    };
    let dir = p.parent().unwrap_or(Path::new("."));
    let base = p.file_name().unwrap_or_default().to_string_lossy();
    let (tmp, mut f) = loop {
        let tmp = dir.join(format!(".{base}.{}", unique()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
        {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(failed(p, e)),
        }
    };
    let res = f
        .write_all(data)
        .and_then(|_| f.set_permissions(Permissions::from_mode(mode)))
        // On disk before it replaces p, so a crash can't leave p empty.
        .and_then(|_| f.sync_all())
        .and_then(|_| {
            drop(f);
            fs::rename(&tmp, p)
        });
    res.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        failed(p, e)
    })
}

/// Missing sidecars are distinct from empty ones.
pub(crate) fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn put(path: &Path, contents: Option<&[u8]>) -> io::Result<()> {
    match contents {
        Some(bytes) => write(path, bytes),
        None => fs::remove_file(path),
    }
}

/// Commit the Markdown last. If any write fails, roll back the changed sidecars.
pub(crate) fn replace_document(
    md: &Path,
    text: &str,
    sidecars: &[(PathBuf, Option<Vec<u8>>)],
) -> io::Result<()> {
    let mut changed = Vec::new();
    let result = (|| {
        for (path, bytes) in sidecars {
            let before = read_optional(path)?;
            if &before != bytes {
                put(path, bytes.as_deref())?;
                changed.push((path, before));
            }
        }
        write(md, text.as_bytes())
    })();
    if let Err(error) = result {
        let mut failure = error;
        for (path, before) in changed.into_iter().rev() {
            if let Err(e) = put(path, before.as_deref()) {
                failure = io::Error::other(format!(
                    "{failure}; couldn't restore {}: {e}",
                    path.display()
                ));
            }
        }
        return Err(failure);
    }
    Ok(())
}

fn unique() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    format!(
        "{}{}{}",
        std::process::id(),
        nanos,
        N.fetch_add(1, Ordering::Relaxed)
    )
}

fn failed(p: &Path, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("write {}: {e}", p.display()))
}

/// A fresh empty folder for a test.
#[cfg(test)]
pub(crate) fn test_dir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("pw-test-{}", unique()));
    fs::create_dir_all(&d).unwrap();
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomicfile_replaces_and_keeps_mode() {
        let d = test_dir();
        let p = d.join("a.txt");
        write(&p, b"one").unwrap();
        fs::set_permissions(&p, Permissions::from_mode(0o600)).unwrap();
        write(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "temp file left");
        // A symlink is replaced, not written through.
        let target = d.join("target");
        fs::write(&target, b"t").unwrap();
        let link = d.join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        write(&link, b"new").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"t");
        assert!(fs::symlink_metadata(&link).unwrap().is_file());
        let err = write(&d.join("missing/x"), b"").unwrap_err();
        assert!(err.to_string().contains("missing/x"));
    }
}
