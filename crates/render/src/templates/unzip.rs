//! Reads a zip archive's entries (stored or deflated): enough for a shared template.

use std::io::Read;

pub struct Entry {
    pub name: String,
    method: u16,
    packed: usize,
    offset: usize,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// The archive's entries in the central directory's order; None if it isn't a zip.
pub fn entries(b: &[u8]) -> Option<Vec<Entry>> {
    // The end record is last, after a comment of at most 64 KiB.
    let from = b.len().saturating_sub(22 + 0xFFFF);
    let end = (from..=b.len().checked_sub(22)?)
        .rev()
        .find(|&i| u32_at(b, i) == Some(0x06054b50))?;
    let count = u16_at(b, end + 10)? as usize;
    let mut at = u32_at(b, end + 16)? as usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if u32_at(b, at)? != 0x02014b50 {
            return None;
        }
        let name_len = u16_at(b, at + 28)? as usize;
        let skip = name_len + u16_at(b, at + 30)? as usize + u16_at(b, at + 32)? as usize;
        out.push(Entry {
            name: String::from_utf8_lossy(b.get(at + 46..at + 46 + name_len)?).into_owned(),
            method: u16_at(b, at + 10)?,
            packed: u32_at(b, at + 20)? as usize,
            offset: u32_at(b, at + 42)? as usize,
        });
        at += 46 + skip;
    }
    Some(out)
}

/// An entry's contents, at most `max` bytes; Err when it can't be read or is bigger.
pub fn read(b: &[u8], e: &Entry, max: usize) -> Result<Vec<u8>, String> {
    let bad = || format!("{} can't be read from the zip", e.name);
    let at = e.offset;
    if u32_at(b, at) != Some(0x04034b50) {
        return Err(bad());
    }
    let start = at
        + 30
        + u16_at(b, at + 26).ok_or_else(bad)? as usize
        + u16_at(b, at + 28).ok_or_else(bad)? as usize;
    let packed = b.get(start..start + e.packed).ok_or_else(bad)?;
    let mut out = Vec::new();
    match e.method {
        0 => out.extend_from_slice(&packed[..packed.len().min(max + 1)]),
        8 => {
            flate2::read::DeflateDecoder::new(packed)
                .take(max as u64 + 1)
                .read_to_end(&mut out)
                .map_err(|_| bad())?;
        }
        _ => return Err(bad()),
    }
    if out.len() > max {
        let name = e.name.rsplit('/').next().unwrap_or(&e.name);
        return Err(format!("{name} is too big for a template"));
    }
    Ok(out)
}
