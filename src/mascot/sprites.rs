//! Peanut as the original's three.js plush: frames of its model pre-rendered into sprite sheets
//! (`tools/peanut3d`, `assets/peanut3d`), a clip for each of his moves. Each frame is picked
//! from the clock and the moves under way, the way [`Peanut::pose`] poses the flat drawing;
//! his hat is its own layer, laid over whichever frame.
//!
//! The clips are canned, so a move that's cut short or starts mid-move jumps to the next
//! clip's frame instead of easing over.

use std::{cell::RefCell, collections::HashMap, f32::consts::PI, sync::Arc, sync::LazyLock};

use gpui::{Bounds, Corners, Pixels, Point, RenderImage, Window, point, px, size};
use image::{Frame, ImageFormat, RgbaImage};
use serde::Deserialize;

use super::{Peanut, WALK_HEADING, draw::Hat};

include!("../../assets/peanut3d/files.rs");

#[derive(Deserialize)]
struct Manifest {
    /// The `turn` clip's headings, first frame to last (model radians).
    turn: [f32; 2],
    clips: HashMap<String, Clip>,
}

#[derive(Deserialize)]
struct Clip {
    fps: f32,
    /// Frames from here on repeat; otherwise the clip holds its last.
    #[serde(rename = "loop")]
    repeat: Option<usize>,
    /// Device pixels per stage pixel.
    scale: f32,
    layers: HashMap<String, Sheet>,
    /// His mouth in each frame, stage px from its top left.
    mouth: Vec<[f32; 2]>,
}

/// A layer's frames, cropped alike and laid out in a grid.
#[derive(Deserialize)]
struct Sheet {
    file: String,
    /// The cells' place on the stage and size, device px.
    x: f32,
    y: f32,
    w: u32,
    h: u32,
    cols: u32,
    count: usize,
}

static MANIFEST: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_slice(file("manifest.json")).expect("assets/peanut3d/manifest.json")
});

fn file(name: &str) -> &'static [u8] {
    FILES
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("assets/peanut3d/{name} is missing"))
        .1
}

/// Unused this long, a sheet's frames are let go.
const KEEP_S: f32 = 20.;

thread_local! {
    /// Decoded sheets by file, and when each was last drawn.
    static DECODED: RefCell<HashMap<&'static str, (Arc<RenderImage>, f32)>> =
        RefCell::default();
}

fn decode(sheet: &Sheet) -> Arc<RenderImage> {
    let img = image::load_from_memory_with_format(file(&sheet.file), ImageFormat::WebP)
        .expect("a peanut3d sheet")
        .into_rgba8();
    let frames: Vec<Frame> = (0..sheet.count as u32)
        .map(|i| {
            let (cx, cy) = ((i % sheet.cols) * sheet.w, (i / sheet.cols) * sheet.h);
            // gpui wants BGRA.
            let cell = RgbaImage::from_fn(sheet.w, sheet.h, |x, y| {
                let [r, g, b, a] = img.get_pixel(cx + x, cy + y).0;
                image::Rgba([b, g, r, a])
            });
            Frame::new(cell)
        })
        .collect();
    Arc::new(RenderImage::new(frames))
}

/// The clip and frame he's in, and his hat with how far above his head it is (popping on).
pub struct Shot {
    clip: &'static Clip,
    frame: usize,
    hat: Option<(&'static str, f32)>,
}

impl Shot {
    /// His mouth, stage px from its top left.
    pub fn mouth(&self) -> (f32, f32) {
        let [x, y] = self.clip.mouth[self.frame];
        (x, y)
    }

    /// Paint him with his stage's top left at `origin`, letting go of sheets long unused.
    pub fn paint(&self, w: &mut Window, origin: Point<Pixels>, now: f32) {
        let layers = std::iter::once(("body", 0.)).chain(self.hat);
        for (layer, drop) in layers {
            let Some(sheet) = self.clip.layers.get(layer) else {
                continue;
            };
            let image = DECODED.with_borrow_mut(|d| {
                let e = d.entry(&sheet.file).or_insert_with(|| (decode(sheet), now));
                e.1 = now;
                e.0.clone()
            });
            let s = self.clip.scale;
            let at = Bounds::new(
                point(
                    origin.x + px(sheet.x / s),
                    origin.y + px(sheet.y / s - drop),
                ),
                size(px(sheet.w as f32 / s), px(sheet.h as f32 / s)),
            );
            w.paint_image(at, at, Corners::default(), image, self.frame, false)
                .ok();
        }
        DECODED.with_borrow_mut(|d| {
            d.retain(|_, (image, used)| {
                let keep = now - *used < KEEP_S;
                if !keep {
                    w.drop_image(image.clone()).ok();
                }
                keep
            })
        });
    }
}

fn clip(name: &str) -> (&'static str, &'static Clip) {
    let (k, c) = MANIFEST
        .clips
        .get_key_value(name)
        .unwrap_or_else(|| panic!("no peanut3d clip {name}"));
    (k.as_str(), c)
}

/// The frame `t` seconds into a clip: looping, or holding the last.
fn frame_at(c: &Clip, t: f32) -> usize {
    let n = c.mouth.len();
    let i = (t.max(0.) * c.fps) as usize;
    match c.repeat {
        _ if i < n => i,
        Some(l) => l + (i - l) % (n - l),
        None => n - 1,
    }
}

// Clip lengths past the moves' own, as the model lets his arms linger and tuck away.
const JUMP_CLIP_S: f32 = 1.6;
const PULL_CLIP_S: f32 = 2.4;
const FALL_CLIP_S: f32 = 1.0;
const JAM_OUT_S: f32 = 1.0;
const BOUNCE_S: f32 = 0.75;
/// When the Commands button visit (the `inspect` clip) looks away, and how long after.
const INSPECT_OFF_S: f32 = 6.4;
const INSPECT_OUT_S: f32 = 1.0;
const CAMERA_YAW: f32 = 0.37;

/// The model's heading for the flat one's: 0 faces the room either way, but the model's
/// walking and back-turned headings are a three-quarter view's.
fn model_heading(h: f32) -> f32 {
    if h < 0. {
        h * (WALK_HEADING - CAMERA_YAW) / WALK_HEADING
    } else if h < WALK_HEADING {
        h * (WALK_HEADING + CAMERA_YAW) / WALK_HEADING
    } else {
        h + CAMERA_YAW
    }
}

/// What he looks like at `now`.
pub fn shot(p: &Peanut, now: f32) -> Shot {
    let sit = p.sit.get(now);
    let pose = if sit > 0.5 { "p" } else { "s" };
    let since = |at: f32| now - at;
    let (name, t): (String, f32) = if let Some(at) = p.hang_at {
        ("hang".into(), since(at))
    } else if let Some(at) = p.fall_at.filter(|&at| since(at) < FALL_CLIP_S) {
        ("fall".into(), since(at))
    } else if let Some((at, twirl)) = p.jump.filter(|j| since(j.0) < JUMP_CLIP_S) {
        let name = if twirl { "jump_twirl" } else { "jump" };
        (name.into(), since(at))
    } else if let Some(at) = p.pull_at.filter(|&at| since(at) < PULL_CLIP_S) {
        (format!("pull_{pose}"), since(at))
    } else if p.inspecting.to > 0. {
        ("inspect".into(), since(p.inspecting.at).min(INSPECT_OFF_S))
    } else if p.inspecting.from > 0. && since(p.inspecting.at) < INSPECT_OUT_S {
        ("inspect".into(), INSPECT_OFF_S + since(p.inspecting.at))
    } else if p.jamming {
        (format!("jam_{pose}"), since(p.jam_at))
    } else if since(p.jam_at) < JAM_OUT_S {
        (format!("jam_out_{pose}"), since(p.jam_at))
    } else if p.walk_dir != 0. && !p.heading.moving(now) {
        let name = if p.walk_dir < 0. { "walk_l" } else { "walk_r" };
        (name.into(), since(p.heading.at + p.heading.dur))
    } else if p.heading.moving(now) || p.heading.get(now).abs() > 1e-3 {
        let (_, c) = clip("turn");
        let [from, to] = MANIFEST.turn;
        let k = (model_heading(p.heading.get(now)) - from) / (to - from);
        let i = (k * (c.mouth.len() - 1) as f32).round();
        ("turn".into(), i / c.fps)
    } else if p.sit.moving(now) {
        let (_, c) = clip("sit");
        (
            "sit".into(),
            (sit * (c.mouth.len() - 1) as f32).round() / c.fps,
        )
    } else if since(p.bounce_at) < BOUNCE_S {
        (format!("bounce_{pose}"), since(p.bounce_at))
    } else {
        // Idle loops run off the clock; a blink shuts his eyes in the nearest frame it has.
        let (_, idle) = clip(&format!("idle_{pose}"));
        let i = frame_at(idle, now);
        let blink = since(p.blink_at) / 0.18;
        if (0. ..1.).contains(&blink) && (PI * blink).sin() > 0.5 {
            let (_, b) = clip(&format!("blink_{pose}"));
            let n = b.mouth.len();
            let j = (i * n + idle.mouth.len() / 2) / idle.mouth.len() % n;
            (format!("blink_{pose}"), j as f32 / b.fps)
        } else {
            (format!("idle_{pose}"), i as f32 / idle.fps)
        }
    };
    let (_, c) = clip(&name);
    // A hat put on drops onto his head with a springy overshoot (easeOutBack).
    let pop = since(p.worn_at) / 0.24;
    let drop = if (0. ..1.).contains(&pop) {
        let k = 1.70158;
        let e = 1. + (k + 1.) * (pop - 1.).powi(3) + k * (pop - 1.).powi(2);
        9. * (1. - e)
    } else {
        0.
    };
    let hat = p.worn.map(|h| match h {
        Hat::Cowboy => "cowboy",
        Hat::Birthday => "birthday",
        Hat::Headphones => "headphones",
    });
    Shot {
        clip: c,
        frame: frame_at(c, t + 0.5 / c.fps),
        hat: hat.map(|h| (h, drop)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_clip_has_its_sheets_and_a_mouth_per_frame() {
        for (name, c) in &MANIFEST.clips {
            let body = &c.layers["body"];
            assert_eq!(body.count, c.mouth.len(), "{name}");
            for s in c.layers.values() {
                assert_eq!(s.count, body.count, "{name}");
                file(&s.file);
            }
            if let Some(l) = c.repeat {
                assert!(l < body.count, "{name}");
                assert_eq!(
                    frame_at(c, (body.count + 1) as f32 / c.fps),
                    l + 1,
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn walking_and_back_turned_headings_land_on_the_turn_clip() {
        let [from, to] = MANIFEST.turn;
        assert!((model_heading(-WALK_HEADING) - from).abs() < 1e-4);
        assert!((model_heading(PI) - to).abs() < 1e-4);
        assert_eq!(model_heading(0.), 0.);
    }
}
