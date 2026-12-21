//! Pictures: read as they are when Word shows them (PNG, JPEG, GIF), drawn
//! as PNG otherwise, placed as inline drawings.

use std::io::Cursor;
use std::path::Path;

use image::{ImageFormat, ImageReader};

use crate::doc;

use super::inline::{RunProps, esc};
use super::{REL_IMAGE, Writer, emu};

/// An image Word shows (PNG, JPEG or GIF) and its pixel size. It goes into
/// word/media, as `name`, when first drawn.
pub(super) struct Pic {
    pub data: Vec<u8>,
    format: &'static str,
    pub px: u32,
    pub py: u32,
    pub name: String,
}

/// `data` as a pic, None when it isn't an image Word shows.
pub(super) fn decode_pic(data: Vec<u8>) -> Option<Pic> {
    let r = ImageReader::new(Cursor::new(&data))
        .with_guessed_format()
        .ok()?;
    let format = match r.format()? {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpeg",
        ImageFormat::Gif => "gif",
        _ => return None,
    };
    let (px, py) = r.into_dimensions().ok()?;
    if px == 0 || py == 0 {
        return None;
    }
    Some(Pic {
        data,
        format,
        px,
        py,
        name: String::new(),
    })
}

// The picture's outline in Word, as peanut.typ's _bordered draws it.
const FRAME_LINE: &str =
    r#"<a:ln w="9525"><a:solidFill><a:srgbClr val="969696"/></a:solidFill></a:ln>"#;
const FRAME_RECT: &str = r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#;

/// The shape properties after a picture's size: its geometry, outline and
/// shadow for the border (see doc::word_border).
fn sp_pr(border: &str) -> String {
    match doc::word_border(border) {
        "line" => format!("{FRAME_RECT}{FRAME_LINE}"),
        "rounded" => format!(
            r#"<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val 4000"/></a:avLst></a:prstGeom>{FRAME_LINE}"#
        ),
        "shadow" => format!(
            r#"{FRAME_RECT}<a:effectLst><a:outerShdw blurRad="63500" dist="31750" dir="3600000" algn="tl" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="35000"/></a:srgbClr></a:outerShdw></a:effectLst>"#
        ),
        _ => FRAME_RECT.into(),
    }
}

fn base_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

impl Writer<'_> {
    /// Caches a pic under `key`, returning its index.
    fn keep(&mut self, key: String, p: Option<Pic>) -> Option<usize> {
        let i = p.map(|p| {
            self.pics.push(p);
            self.pics.len() - 1
        });
        self.cache.insert(key, i);
        i
    }

    /// A PNG, JPEG or GIF image as it is (a JPEG turned upright, see
    /// upright); None for anything else (or a file that can't be read).
    pub(super) fn native(&mut self, path: &str) -> Option<usize> {
        if let Some(&i) = self.cache.get(path) {
            return i;
        }
        let p = std::fs::read(path)
            .ok()
            .and_then(|d| decode_pic(upright(d)));
        self.keep(path.to_string(), p)
    }

    /// An image Word can't show, drawn `width_pt` points wide; None when it
    /// can't be.
    fn raster(&mut self, path: &str, width_pt: f64) -> Option<usize> {
        if width_pt <= 0.0 {
            return None;
        }
        let key = format!("{path}\0{width_pt:.1}");
        if let Some(&i) = self.cache.get(&key) {
            return i;
        }
        let p = self.draw.rasterize(path, width_pt).and_then(decode_pic);
        self.keep(key, p)
    }

    /// A figure's image as a run: `width_pt` wide (0 for its natural size at
    /// 96 dpi), shrunk to fit the width there is (see avail_w) and most of
    /// the page height, with the figure's border.
    pub(super) fn picture(
        &mut self,
        path: &str,
        mut width_pt: f64,
        alt: &str,
        border: &str,
    ) -> String {
        let (max_w, max_h) = (self.avail_w() as f64 / 20.0, self.text_height_pt() * 0.85);
        let p = match self.native(path) {
            Some(p) => {
                if width_pt <= 0.0 {
                    width_pt = self.pics[p].px as f64 * 0.75;
                }
                p
            }
            None => {
                if width_pt <= 0.0 {
                    width_pt = svg_size(path).map_or(max_w, |s| s.0);
                }
                width_pt = width_pt.min(max_w);
                match self.raster(path, width_pt) {
                    Some(p) => p,
                    None => return self.image_placeholder(path, RunProps::default()),
                }
            }
        };
        width_pt = width_pt.min(max_w);
        let mut height_pt = width_pt * self.pics[p].py as f64 / self.pics[p].px as f64;
        if height_pt > max_h {
            (width_pt, height_pt) = (width_pt * max_h / height_pt, max_h);
        }
        self.drawing_run(p, width_pt, height_pt, alt, RunProps::default(), border)
    }

    /// An image in a line of text, about as tall as the text.
    pub(super) fn inline_image(&mut self, path: &str, mut rp: RunProps) -> String {
        if path.is_empty() {
            rp.i = true;
            return self.run("[missing image]", rp);
        }
        let h = 1.2 * self.st.font_size;
        let p = match self.native(path) {
            Some(p) => p,
            None => {
                let guess = svg_size(path).map_or(h, |(sw, sh)| h * sw / sh);
                let Some(mut p) = self.raster(path, guess) else {
                    return self.image_placeholder(path, rp);
                };
                // Draw it again at the width it will have, if the guess was off.
                let want = h * self.pics[p].px as f64 / self.pics[p].py as f64;
                if (want - guess).abs() > 0.1 * guess
                    && let Some(q) = self.raster(path, want)
                {
                    p = q;
                }
                p
            }
        };
        let w = h * self.pics[p].px as f64 / self.pics[p].py as f64;
        self.drawing_run(p, w, h, &base_name(path), rp, "")
    }

    fn image_placeholder(&self, path: &str, mut rp: RunProps) -> String {
        rp.i = true;
        self.run(&format!("[image: {}]", base_name(path)), rp)
    }

    /// A run holding an inline picture.
    pub(super) fn drawing_run(
        &mut self,
        p: usize,
        width_pt: f64,
        height_pt: f64,
        alt: &str,
        mut rp: RunProps,
        border: &str,
    ) -> String {
        if self.pics[p].name.is_empty() {
            self.media.push(p);
            self.pics[p].name = format!("image{}.{}", self.media.len(), self.pics[p].format);
        }
        let target = format!("media/{}", self.pics[p].name);
        let rid = self.part().add(REL_IMAGE, &target, false);
        self.drawing += 1;
        let id = self.drawing;
        let (cx, cy) = (emu(width_pt), emu(height_pt));
        rp.code = false;
        format!(
            concat!(
                r#"<w:r>{rpr}<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0">"#,
                r#"<wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>"#,
                r#"<wp:docPr id="{id}" name="Picture {id}" descr="{alt}"/>"#,
                r#"<wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr>"#,
                r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic>"#,
                r#"<pic:nvPicPr><pic:cNvPr id="{id}" name="{name}"/><pic:cNvPicPr/></pic:nvPicPr>"#,
                r#"<pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
                r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>{sp}</pic:spPr>"#,
                r#"</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
            ),
            rpr = self.r_pr(rp),
            alt = esc(alt),
            name = esc(&self.pics[p].name),
            sp = sp_pr(border),
            cx = cx,
            cy = cy,
            id = id,
            rid = rid,
        )
    }
}

/// An SVG file's natural size in points from its root element's width and
/// height (or viewBox, as pixels).
pub(super) fn svg_size(path: &str) -> Option<(f64, f64)> {
    let p = Path::new(path);
    if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        return None;
    }
    let text = std::fs::read_to_string(p).ok()?;
    let doc = roxmltree::Document::parse_with_options(
        &text,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .ok()?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" {
        return None;
    }
    let (mut w, mut h) = (0.0, 0.0);
    let (mut vb_w, mut vb_h) = (0.0, 0.0);
    for a in root.attributes() {
        match a.name() {
            "width" => w = svg_length(a.value()),
            "height" => h = svg_length(a.value()),
            "viewBox" => {
                let f: Vec<&str> = a
                    .value()
                    .split([' ', ','])
                    .filter(|s| !s.is_empty())
                    .collect();
                if f.len() == 4 {
                    vb_w = f[2].parse().unwrap_or(0.0);
                    vb_h = f[3].parse().unwrap_or(0.0);
                }
            }
            _ => {}
        }
    }
    let vb = vb_w > 0.0 && vb_h > 0.0;
    if w > 0.0 && h > 0.0 {
    } else if vb && w > 0.0 {
        h = w * vb_h / vb_w;
    } else if vb && h > 0.0 {
        w = h * vb_w / vb_h;
    } else if vb {
        (w, h) = (vb_w * 0.75, vb_h * 0.75);
    } else {
        return None;
    }
    Some((w, h))
}

/// An SVG length in points; 0 for none or a percentage.
fn svg_length(s: &str) -> f64 {
    let s = s.trim();
    let units = [
        ("px", 0.75),
        ("pt", 1.0),
        ("pc", 12.0),
        ("in", 72.0),
        ("cm", 72.0 / 2.54),
        ("mm", 72.0 / 25.4),
    ];
    let (num, scale) = units
        .iter()
        .find_map(|&(u, k)| s.strip_suffix(u).filter(|_| s.len() > 2).map(|n| (n, k)))
        .unwrap_or((s, 0.75));
    match num.trim().parse::<f64>() {
        Ok(v) if v > 0.0 => v * scale,
        _ => 0.0,
    }
}

/// The most pixels upright turns (a 108 MP phone photo fits): a tiny file
/// can claim a huge size.
const MAX_UPRIGHT_PIXELS: u64 = 1 << 27;

/// A JPEG turned the way its EXIF orientation says it's seen. Word lays a
/// picture out by its stored pixels, so a phone photo stored on its side
/// would come out stretched. The turned copy has no EXIF, so nothing turns
/// it again. `data` itself when it's stored upright (or can't be read, or is
/// too big to turn).
pub(super) fn upright(data: Vec<u8>) -> Vec<u8> {
    let o = jpeg_orientation(&data);
    if o == 1 {
        return data;
    }
    let turned = || -> Option<Vec<u8>> {
        let r = ImageReader::with_format(Cursor::new(&data), ImageFormat::Jpeg);
        let (w, h) = r.into_dimensions().ok()?;
        if u64::from(w) * u64::from(h) > MAX_UPRIGHT_PIXELS {
            return None;
        }
        let mut img = image::load_from_memory_with_format(&data, ImageFormat::Jpeg).ok()?;
        img.apply_orientation(image::metadata::Orientation::from_exif(o)?);
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92)
            .encode_image(&img)
            .ok()?;
        Some(out)
    };
    turned().unwrap_or(data)
}

/// A JPEG's EXIF orientation, 1 to 8; 1 (as stored) when it has none or
/// isn't a JPEG.
pub(super) fn jpeg_orientation(data: &[u8]) -> u8 {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return 1;
    }
    let mut i = 2;
    while i + 4 <= data.len() {
        if data[i] != 0xFF {
            return 1;
        }
        let marker = data[i + 1];
        match marker {
            0xFF => {
                // fill
                i += 1;
                continue;
            }
            0x01 | 0xD0..=0xD7 => {
                // no length
                i += 2;
                continue;
            }
            0xDA | 0xD9 => return 1, // the image data: EXIF comes before it
            _ => {}
        }
        let n = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if n < 2 || i + 2 + n > data.len() {
            return 1;
        }
        let seg = &data[i + 4..i + 2 + n];
        if marker == 0xE1
            && let Some(tiff) = seg.strip_prefix(b"Exif\0\0")
        {
            return tiff_orientation(tiff);
        }
        i += 2 + n;
    }
    1
}

/// The Orientation tag (0x0112) of an EXIF block's first image directory; 1
/// when there's none.
fn tiff_orientation(t: &[u8]) -> u8 {
    if t.len() < 8 {
        return 1;
    }
    let le = match &t[..2] {
        b"II" => true,
        b"MM" => false,
        _ => return 1,
    };
    let u16_at = |i: usize| {
        let b = [t[i], t[i + 1]];
        if le {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        }
    };
    let b = [t[4], t[5], t[6], t[7]];
    let ifd = if le {
        u32::from_le_bytes(b)
    } else {
        u32::from_be_bytes(b)
    } as usize;
    if ifd < 8 || ifd + 2 > t.len() {
        return 1;
    }
    for k in 0..u16_at(ifd) as usize {
        let e = ifd + 2 + 12 * k;
        if e + 12 > t.len() {
            return 1;
        }
        if u16_at(e) == 0x0112 {
            let o = u16_at(e + 8);
            return if (1..=8).contains(&o) { o as u8 } else { 1 };
        }
    }
    1
}
