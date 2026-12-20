//! The fine tooth of kraft card (tokens.css's `--grain`): fractal noise at 0.8 cycles a pixel,
//! three octaves, stitched to tile every `SIZE` pixels, laid over a surface as specks of
//! roast brown (light) or cream (dark) whose opacity follows the noise.

use std::{
    io::Cursor,
    sync::{Arc, LazyLock},
};

use gpui::{Image, ImageFormat};

/// The tile's side, as in the original.
pub const SIZE: u32 = 160;

/// Value noise on a lattice of `period` cells that wraps, so the tile does too.
fn noise(x: f32, y: f32, period: u32, seed: u32) -> f32 {
    let lattice = |i: i64, j: i64| {
        let (i, j) = (
            i.rem_euclid(period as i64) as u32,
            j.rem_euclid(period as i64) as u32,
        );
        let mut h = i.wrapping_mul(0x8da6_b343)
            ^ j.wrapping_mul(0xd816_3841)
            ^ seed.wrapping_mul(0xcb1a_b31f);
        h ^= h >> 13;
        h = h.wrapping_mul(0x5bd1_e995);
        h ^= h >> 15;
        h as f32 / u32::MAX as f32 * 2. - 1.
    };
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (sx, sy) = (fx * fx * (3. - 2. * fx), fy * fy * (3. - 2. * fy));
    let (i, j) = (x0 as i64, y0 as i64);
    let top = lattice(i, j) + (lattice(i + 1, j) - lattice(i, j)) * sx;
    let bottom = lattice(i, j + 1) + (lattice(i + 1, j + 1) - lattice(i, j + 1)) * sx;
    top + (bottom - top) * sy
}

/// The grain's PNG, RGBA.
fn png(dark: bool) -> Vec<u8> {
    let mut px = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let (rgb, strength) = if dark {
        ([240u8, 222, 196], 0.6)
    } else {
        ([92u8, 56, 26], 1.)
    };
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (mut sum, mut amp, mut freq) = (0., 1., 0.8);
            for octave in 0..3 {
                // 0.8 × 160 = 128 cells across the tile, doubling each octave.
                let period = 128 << octave;
                sum += amp * noise(x as f32 * freq, y as f32 * freq, period, octave);
                amp *= 0.5;
                freq *= 2.;
            }
            // Value noise swings wider than Perlin's; halve it to match feTurbulence's look.
            let n = (sum / 1.75 * 0.5 + 1.) / 2.;
            let a = ((0.26 * n - 0.1) * strength).clamp(0., 1.);
            px.extend_from_slice(&[rgb[0], rgb[1], rgb[2], (a * 255.).round() as u8]);
        }
    }
    let img = image::RgbaImage::from_raw(SIZE, SIZE, px).expect("SIZE² RGBA pixels");
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .expect("encoding a PNG in memory");
    out.into_inner()
}

/// The kraft grain as a `SIZE`-pixel PNG tile, generated once per variant.
pub fn kraft_texture(dark: bool) -> Arc<Image> {
    static LIGHT: LazyLock<Arc<Image>> =
        LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Png, png(false))));
    static DARK: LazyLock<Arc<Image>> =
        LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Png, png(true))));
    if dark { DARK.clone() } else { LIGHT.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grain_tiles_seamlessly() {
        // Opposite edges continue each other: sampling one period on equals the start.
        for o in 0..3u32 {
            let p = 128 << o;
            let f = 0.8 * (1 << o) as f32;
            for y in [0., 17., 93.] {
                let a = noise(0., y * f, p, o);
                let b = noise(SIZE as f32 * f, y * f, p, o);
                assert!((a - b).abs() < 1e-4, "octave {o}: {a} vs {b}");
            }
        }
    }
}
