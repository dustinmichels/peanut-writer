//! Picture files in the document's folder: storing, renaming and cropping them (the original's
//! DocService image calls).

use std::io;
use std::path::Path;

/// Picture files Peanut Writer can use.
fn is_image_name(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase());
    matches!(
        ext.as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "svg" | "webp")
    )
}

fn hash(bytes: &[u8]) -> u32 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish() as u32
}

/// Stores a picture as `<dir>/images/<name>`, under a new name unless the same picture is there
/// already; returns its src, `images/<file>`.
// shortcut: same as the editor crate's private store_image; share one when the editor exports it.
pub fn store_image(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<String> {
    use std::io::Write;
    if !is_image_name(name) {
        return Err(io::Error::other(format!(
            "{name} isn't a picture Peanut Writer can use (PNG, JPEG, GIF, SVG or WebP)"
        )));
    }
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let ext = ext.to_ascii_lowercase();
    let mut base = String::new();
    for c in stem.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            base.push(c);
        } else if !base.ends_with('-') {
            base.push('-');
        }
    }
    let mut base = base.trim_matches('-').to_string();
    if base.is_empty() || base.eq_ignore_ascii_case("image") {
        base = format!("image-{:08x}", hash(bytes));
    }
    let images = dir.join("images");
    std::fs::create_dir_all(&images)?;
    for i in 1.. {
        let file = if i > 1 {
            format!("{base}-{i}.{ext}")
        } else {
            format!("{base}.{ext}")
        };
        let p = images.join(&file);
        if let Ok(existing) = std::fs::read(&p) {
            if existing == bytes {
                return Ok(format!("images/{file}"));
            }
            continue;
        }
        match std::fs::File::create_new(&p) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(bytes) {
                    std::fs::remove_file(&p).ok();
                    return Err(e);
                }
                return Ok(format!("images/{file}"));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// Copies the picture file at `path` (chosen or dropped) into `<dir>/images/`: its src.
pub fn add_image_file(dir: &Path, path: &Path) -> io::Result<String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !is_image_name(&name) {
        return Err(io::Error::other(format!(
            "{name} isn't a picture Peanut Writer can use (PNG, JPEG, GIF, SVG or WebP)"
        )));
    }
    store_image(dir, &name, &std::fs::read(path)?)
}

/// Renames picture files of the document in `dir` — (src, new file name; its extension is
/// kept) — checking them all before renaming any: (old src, new src) for each renamed.
pub fn rename_images(dir: &Path, names: &[(String, String)]) -> io::Result<Vec<(String, String)>> {
    let mut moves = Vec::new();
    let mut refs = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for (src, name) in names {
        let p = render::doc::image_path(dir, src).ok_or_else(|| {
            io::Error::other(format!("can't find {src} in the document's folder"))
        })?;
        let mut name = name.trim().to_string();
        if name.is_empty() || name.contains(['/', '\\', ':']) || name.starts_with('.') {
            return Err(io::Error::other(format!("“{name}” can't be a file name")));
        }
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        let has = Path::new(&name)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase());
        if !ext.is_empty() && has.as_deref() != Some(&ext.to_lowercase()) {
            name = format!("{name}.{ext}");
        }
        let to = p.with_file_name(&name);
        if to == p {
            continue;
        }
        // Case-insensitive, as on macOS: a change of case only is the same file.
        let key = to.to_string_lossy().to_lowercase();
        if !taken.insert(key) {
            return Err(io::Error::other(format!(
                "two pictures can't both be named {name}"
            )));
        }
        let same = to
            .to_string_lossy()
            .eq_ignore_ascii_case(&p.to_string_lossy());
        if !same && std::fs::symlink_metadata(&to).is_ok() {
            return Err(io::Error::other(format!(
                "there's already a file named {name}"
            )));
        }
        moves.push((p, to));
        let dir_part = src.rfind('/').map_or("", |i| &src[..=i]);
        refs.push((src.clone(), format!("{dir_part}{name}")));
    }
    for (from, to) in moves {
        std::fs::rename(from, to)?;
    }
    Ok(refs)
}

/// Stores the part `rect` (x, y, width, height in pixels) of the picture at `src` as a new file
/// (`images/photo-cropped.jpg`), leaving the original for other figures: its src.
pub fn crop_image(dir: &Path, src: &str, rect: (u32, u32, u32, u32)) -> io::Result<String> {
    let path = render::doc::image_path(dir, src)
        .ok_or_else(|| io::Error::other(format!("can't find {src}")))?;
    let format = image::ImageFormat::from_path(&path).map_err(io::Error::other)?;
    let img = image::open(&path).map_err(io::Error::other)?;
    let (x, y, w, h) = rect;
    let part = img.crop_imm(x, y, w, h);
    // JPEG stays JPEG; the rest become PNG.
    let (part, format, ext) = match format {
        image::ImageFormat::Jpeg => (
            image::DynamicImage::ImageRgb8(part.to_rgb8()),
            format,
            "jpg",
        ),
        _ => (part, image::ImageFormat::Png, "png"),
    };
    let mut bytes = Vec::new();
    part.write_to(&mut io::Cursor::new(&mut bytes), format)
        .map_err(io::Error::other)?;
    let file = src.rsplit('/').next().unwrap_or(src);
    let stem = file.rsplit_once('.').map_or(file, |x| x.0);
    let stem = match stem.rfind("-cropped") {
        Some(i)
            if stem[i + 8..]
                .trim_start_matches('-')
                .bytes()
                .all(|b| b.is_ascii_digit()) =>
        {
            &stem[..i]
        }
        _ => stem,
    };
    store_image(dir, &format!("{stem}-cropped.{ext}"), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_crops_and_stores() {
        let dir = std::env::temp_dir().join(format!("pw-dialog-files-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let png = {
            let mut b = Vec::new();
            image::RgbaImage::new(4, 3)
                .write_to(&mut io::Cursor::new(&mut b), image::ImageFormat::Png)
                .unwrap();
            b
        };
        assert_eq!(
            store_image(&dir, "My Photo.PNG", &png).unwrap(),
            "images/My-Photo.png"
        );
        assert_eq!(
            store_image(&dir, "My Photo.PNG", &png).unwrap(),
            "images/My-Photo.png"
        );
        assert!(store_image(&dir, "notes.txt", b"x").is_err());
        let src = crop_image(&dir, "images/My-Photo.png", (1, 1, 2, 2)).unwrap();
        assert_eq!(src, "images/My-Photo-cropped.png");
        assert_eq!(image::image_dimensions(dir.join(&src)).unwrap(), (2, 2));
        assert!(
            rename_images(
                &dir,
                &[("images/My-Photo.png".into(), "My-Photo-cropped".into())]
            )
            .is_err()
        );
        let r = rename_images(&dir, &[("images/My-Photo.png".into(), "sunset".into())]).unwrap();
        assert_eq!(
            r,
            [(
                "images/My-Photo.png".to_string(),
                "images/sunset.png".to_string()
            )]
        );
        assert!(dir.join("images/sunset.png").exists());
        std::fs::remove_dir_all(&dir).ok();
    }
}
