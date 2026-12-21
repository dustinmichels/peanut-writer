//! Peanut drawn flat: the plush of `peanut/model.ts` seen from the front, built from filled
//! polygons in his own units (feet on the ledge at the origin, y up, about 3.2 tall) and
//! shaded with gradients and soft overlapping shapes. Turning is faked by sliding his face
//! round his body as on a cylinder.

use std::f32::consts::PI;

use gpui::{
    Background, Bounds, Hsla, PathBuilder, Pixels, Point, Window, linear_color_stop,
    linear_gradient, point, px, rgb,
};

/// His stage: wide enough for him and his arms, tall enough above the ledge for him standing
/// with a hat on, and `DROP` below it for his legs dangling while he perches.
pub const STAGE_W: f32 = 52.;
pub const ABOVE: f32 = 65.;
pub const DROP: f32 = 20.;
/// Pixels per unit of his.
const S: f32 = 17.;
/// Where the stage top sits, in his units above the ledge.
pub const STAGE_TOP: f32 = ABOVE / S;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hat {
    Cowboy,
    Birthday,
    Headphones,
}

/// Everything about how he looks this frame.
#[derive(Clone, Copy)]
pub struct Pose {
    /// Raise off the ledge (hops, jumps, hanging), units.
    pub lift: f32,
    /// 0 standing, 1 perched on the ledge with legs dangling.
    pub sit: f32,
    /// Vertical scale of his body (crouches, landings, breathing).
    pub squash: f32,
    /// Rotation of his body about his feet, radians, positive leaning to screen-right.
    pub lean: f32,
    /// Which way he faces: 0 the room, ±π/2 screen-right/left, π his back.
    pub heading: f32,
    /// 0 eyes open, 1 shut.
    pub blink: f32,
    /// 0..1 looking up (inspecting).
    pub look_up: f32,
    /// Leg swings about the hips (left, right), radians.
    pub legs: [f32; 2],
    /// Arms (left, right): angle from hanging straight down, positive outward and up, and
    /// stretch; `None` keeps them tucked away.
    pub arms: Option<[(f32, f32); 2]>,
    /// The right arm reaches behind his back.
    pub arm_behind: bool,
    pub hat: Option<Hat>,
    /// Hat offset from its rest on his head, units; tilt in radians; drawn behind him.
    pub hat_at: (f32, f32),
    pub hat_tilt: f32,
    pub hat_behind: bool,
    /// The party hat's knit.
    pub party: Hsla,
    /// How dark his shadow on the ledge is (1 on it, less while airborne).
    pub shadow: f32,
}

impl Default for Pose {
    fn default() -> Self {
        Pose {
            lift: 0.,
            sit: 0.,
            squash: 1.,
            lean: 0.,
            heading: 0.,
            blink: 0.,
            look_up: 0.,
            legs: [0.; 2],
            arms: None,
            arm_behind: false,
            hat: None,
            hat_at: (0., 0.),
            hat_tilt: 0.,
            hat_behind: false,
            party: hex(0x1f2f6b),
            shadow: 1.,
        }
    }
}

pub fn hex(h: u32) -> Hsla {
    rgb(h).into()
}

pub fn hexa(h: u32, a: f32) -> Hsla {
    let mut c = hex(h);
    c.a = a;
    c
}

/// A 2D affine map: (x, y) → (a·x + c·y + e, b·x + d·y + f).
#[derive(Clone, Copy)]
pub struct Xf([f32; 6]);

impl Xf {
    /// His units onto the window: feet at `origin`, y up.
    pub fn units(origin: Point<Pixels>, scale: f32) -> Xf {
        Xf([
            scale,
            0.,
            0.,
            -scale,
            f32::from(origin.x),
            f32::from(origin.y),
        ])
    }
    fn then(self, o: Xf) -> Xf {
        // self ∘ o: apply o first.
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = o.0;
        Xf([
            a * a2 + c * b2,
            b * a2 + d * b2,
            a * c2 + c * d2,
            b * c2 + d * d2,
            a * e2 + c * f2 + e,
            b * e2 + d * f2 + f,
        ])
    }
    pub fn translate(self, x: f32, y: f32) -> Xf {
        self.then(Xf([1., 0., 0., 1., x, y]))
    }
    /// Counterclockwise in his (y-up) units.
    pub fn rotate(self, about: (f32, f32), ang: f32) -> Xf {
        let (s, c) = ang.sin_cos();
        self.translate(about.0, about.1)
            .then(Xf([c, s, -s, c, 0., 0.]))
            .translate(-about.0, -about.1)
    }
    fn scale(self, about: (f32, f32), sx: f32, sy: f32) -> Xf {
        self.translate(about.0, about.1)
            .then(Xf([sx, 0., 0., sy, 0., 0.]))
            .translate(-about.0, -about.1)
    }
    pub fn p(&self, x: f32, y: f32) -> Point<Pixels> {
        let [a, b, c, d, e, f] = self.0;
        point(px(a * x + c * y + e), px(b * x + d * y + f))
    }
}

pub fn fill(w: &mut Window, pts: &[Point<Pixels>], bg: impl Into<Background>) {
    let mut b = PathBuilder::fill();
    b.add_polygon(pts, true);
    if let Ok(p) = b.build() {
        w.paint_path(p, bg);
    }
}

pub fn stroke(w: &mut Window, pts: &[Point<Pixels>], width: f32, color: Hsla) {
    let mut b = PathBuilder::stroke(px(width));
    b.add_polygon(pts, false);
    if let Ok(p) = b.build() {
        w.paint_path(p, color);
    }
}

pub fn ellipse(x: &Xf, c: (f32, f32), rx: f32, ry: f32, rot: f32) -> Vec<Point<Pixels>> {
    let (s, co) = rot.sin_cos();
    (0..28)
        .map(|i| {
            let t = i as f32 / 28. * 2. * PI;
            let (ex, ey) = (rx * t.cos(), ry * t.sin());
            x.p(c.0 + ex * co - ey * s, c.1 + ex * s + ey * co)
        })
        .collect()
}

/// A rounded bar from `a` to `b`, `r` thick either side.
fn capsule(x: &Xf, a: (f32, f32), b: (f32, f32), r: f32) -> Vec<Point<Pixels>> {
    let ang = (b.1 - a.1).atan2(b.0 - a.0);
    let mut pts = Vec::with_capacity(26);
    for (c, from) in [(b, ang - PI / 2.), (a, ang + PI / 2.)] {
        for i in 0..=12 {
            let t = from + i as f32 / 12. * PI;
            pts.push(x.p(c.0 + r * t.cos(), c.1 + r * t.sin()));
        }
    }
    pts
}

fn quad(x: &Xf, a: (f32, f32), ctrl: (f32, f32), b: (f32, f32)) -> Vec<Point<Pixels>> {
    (0..=10)
        .map(|i| {
            let t = i as f32 / 10.;
            let u = 1. - t;
            x.p(
                u * u * a.0 + 2. * u * t * ctrl.0 + t * t * b.0,
                u * u * a.1 + 2. * u * t * ctrl.1 + t * t * b.1,
            )
        })
        .collect()
}

// His body's profile from model.ts: [share of the height, radius], bottom to tuft.
const PROFILE: [(f32, f32); 10] = [
    (0.0, 0.0),
    (0.06, 0.58),
    (0.18, 0.82),
    (0.32, 0.88),
    (0.5, 0.7),
    (0.7, 0.82),
    (0.85, 0.65),
    (0.92, 0.35),
    (0.97, 0.22),
    (1.0, 0.0),
];
const BODY_BASE: f32 = 0.75;
const BODY_H: f32 = 2.45;
const PERCH_DROP: f32 = 0.71;
const SHOULDER: (f32, f32) = (0.76, 1.86);
const HIP: (f32, f32) = (0.2, 0.94);
const HEAD_TOP: f32 = 3.02;

/// His half-width `y` units up his (unsquashed) body; Catmull-Rom through the profile.
fn radius(y: f32) -> f32 {
    let v = (y - BODY_BASE) / BODY_H;
    if v <= 0. || v >= 1. {
        return 0.;
    }
    let n = PROFILE.len() - 1;
    let k = PROFILE
        .iter()
        .rposition(|c| c.0 <= v)
        .unwrap_or(0)
        .min(n - 1);
    let p = |i: usize| PROFILE[i.min(n)].1;
    let (p0, p1, p2, p3) = (p(k.saturating_sub(1)), p(k), p(k + 1), p(k + 2));
    let t = (v - PROFILE[k].0) / (PROFILE[k + 1].0 - PROFILE[k].0);
    let (t2, t3) = (t * t, t * t * t);
    (0.5 * (2. * p1
        + (p2 - p0) * t
        + (2. * p0 - 5. * p1 + 4. * p2 - p3) * t2
        + (3. * p1 - p0 - 3. * p2 + p3) * t3))
        .max(0.)
        * 0.96
}

/// Where a mark at angle `phi` round his body (0 facing the room) shows, `y` up: its x and
/// how squarely it faces us (negative is round the back).
fn round(phi: f32, y: f32, heading: f32) -> (f32, f32) {
    let a = phi + heading;
    (radius(y) * a.sin(), a.cos())
}

/// His body's frame: lifted, perched, leaning and breathing about his base.
fn body_xf(base: &Xf, pose: &Pose) -> Xf {
    base.translate(0., pose.lift - PERCH_DROP * pose.sit)
        .rotate((0., BODY_BASE), -pose.lean)
        .scale((0., BODY_BASE), 1. / pose.squash.sqrt(), pose.squash)
}

/// Where his smile is, in stage pixels from the stage's top left, for the speech bubble's tail.
pub fn mouth(pose: &Pose) -> (f32, f32) {
    let base = Xf::units(point(px(STAGE_W / 2.), px(ABOVE)), S);
    let (mx, _) = round(0., 2.28, pose.heading);
    let p = body_xf(&base, pose).p(mx, 2.28);
    (f32::from(p.x), f32::from(p.y))
}

/// Paint him in the stage whose top left is `origin`.
pub fn paint(w: &mut Window, origin: Point<Pixels>, pose: &Pose) {
    let base = Xf::units(point(origin.x + px(STAGE_W / 2.), origin.y + px(ABOVE)), S);
    let body = body_xf(&base, pose);

    // A soft contact shadow on the ledge.
    if pose.shadow > 0. {
        let y = if pose.sit > 0.5 { 0.02 } else { 0. };
        fill(
            w,
            &ellipse(&base, (0., y), 0.85, 0.12, 0.),
            hexa(0x000000, 0.12 * pose.shadow),
        );
    }

    if pose.hat_behind {
        paint_hat(w, &body, pose);
    }
    // The arm reaching behind his back.
    if pose.arm_behind
        && let Some([_, r]) = pose.arms
    {
        paint_arm(w, &body, 1., r, hex(0xb98a5c));
    }

    // Legs hang from his hips, behind his lower bulb; perched, they dangle over the ledge,
    // shorter (they point a little toward us) with the feet turned to us.
    let walk_profile = pose.heading.sin();
    for (i, side) in [-1f32, 1.].into_iter().enumerate() {
        let hip = (side * HIP.0, HIP.1);
        let leg = base
            .translate(0., pose.lift - PERCH_DROP * pose.sit)
            .rotate(hip, -pose.legs[i]);
        let len = 0.95 * (1. - 0.12 * pose.sit);
        let ankle = (hip.0, hip.1 - len + 0.1);
        fill(
            w,
            &capsule(&leg, hip, ankle, 0.14),
            linear_gradient(
                90.,
                linear_color_stop(hex(0xa57e60), 0.),
                linear_color_stop(hex(0x765240), 1.),
            ),
        );
        // A corduroy rib.
        stroke(
            w,
            &[
                leg.p(hip.0 + 0.02, hip.1 - 0.15),
                leg.p(ankle.0 + 0.02, ankle.1 + 0.05),
            ],
            0.8,
            hexa(0x5e3f2c, 0.35),
        );
        let toe = 0.12 * walk_profile;
        let (rx, ry) = (0.2 - 0.04 * pose.sit, 0.12 + 0.05 * pose.sit);
        fill(
            w,
            &ellipse(&leg, (ankle.0 + toe, ankle.1 - 0.06), rx, ry, 0.),
            linear_gradient(
                180.,
                linear_color_stop(hex(0xa87458), 0.),
                linear_color_stop(hex(0x7a5340), 1.),
            ),
        );
    }

    // The body: his profile, light from the upper left.
    let mut outline = Vec::with_capacity(84);
    for i in 0..=40 {
        let y = BODY_BASE + BODY_H * i as f32 / 40.;
        outline.push((radius(y), y));
    }
    let lean_tuft = 0.04;
    let pts: Vec<_> = outline
        .iter()
        .map(|&(r, y)| body.p(r + if y > 2.9 { lean_tuft } else { 0. }, y))
        .chain(
            outline
                .iter()
                .rev()
                .map(|&(r, y)| body.p(-r + if y > 2.9 { lean_tuft } else { 0. }, y)),
        )
        .collect();
    fill(
        w,
        &pts,
        linear_gradient(
            150.,
            linear_color_stop(hex(0xe8c48f), 0.),
            linear_color_stop(hex(0xb7864f), 1.),
        ),
    );
    // Soft fleece highlights on each bulb, and the shade of his waist.
    fill(
        w,
        &ellipse(&body, (-0.22, 2.68), 0.38, 0.3, -0.3),
        hexa(0xf6dcae, 0.45),
    );
    fill(
        w,
        &ellipse(&body, (-0.3, 1.45), 0.42, 0.36, -0.2),
        hexa(0xf6dcae, 0.3),
    );
    fill(
        w,
        &ellipse(&body, (0.05, 2.0), 0.62, 0.07, 0.),
        hexa(0x8a5a2e, 0.14),
    );
    // Fleece tufts round his body.
    for &(phi, y, r) in &[
        (-0.9f32, 1.4f32, 0.07f32),
        (-0.2, 1.2, 0.06),
        (0.6, 1.35, 0.065),
        (1.1, 1.75, 0.055),
        (-0.6, 1.0, 0.06),
        (0.25, 0.95, 0.05),
        (-1.0, 2.75, 0.045),
        (0.95, 2.82, 0.05),
        (2.2, 1.5, 0.06),
        (-2.4, 1.3, 0.06),
        (3.1, 2.5, 0.05),
        (2.8, 1.1, 0.06),
    ] {
        let (x, f) = round(phi, y, pose.heading);
        if f > 0.15 {
            fill(
                w,
                &ellipse(&body, (x, y), r * (0.5 + 0.5 * f), r, 0.),
                hexa(0xcfa176, 0.7),
            );
        }
    }
    stroke(w, &pts, 0.9, hexa(0x9c6d43, 0.55));

    // His back seam, when he turns round.
    let (_, sf) = round(PI, 2.0, pose.heading);
    if sf > 0.2 {
        let pts: Vec<_> = (0..=8)
            .map(|i| {
                let y = 1.0 + 1.9 * i as f32 / 8.;
                let (x, _) = round(PI, y, pose.heading);
                body.p(x, y)
            })
            .collect();
        stroke(w, &pts, 0.8, hexa(0x8a5a2e, 0.35 * sf));
    }

    // Face: bead eyes, cheeks, a stitched smile.
    let up = 0.07 * pose.look_up;
    for side in [-1f32, 1.] {
        let (cx, f) = round(side * 0.32, 2.3, pose.heading);
        if f > 0. {
            fill(
                w,
                &ellipse(&body, (cx, 2.3 - 0.02), 0.13 * f, 0.07, 0.),
                hexa(0xf08a7e, 0.35 * f),
            );
        }
        let (ex, f) = round(side * 0.3, 2.48 + up, pose.heading);
        if f > 0.05 {
            let open = (1. - pose.blink).max(0.12);
            fill(
                w,
                &ellipse(
                    &body,
                    (ex, 2.48 + up),
                    0.105 * (0.35 + 0.65 * f),
                    0.115 * open,
                    0.,
                ),
                hex(0x1e1611),
            );
            if pose.blink < 0.5 {
                fill(
                    w,
                    &ellipse(&body, (ex + 0.03, 2.52 + up), 0.03, 0.03, 0.),
                    hexa(0xffffff, 0.9),
                );
            }
        }
    }
    let smile = [(-0.17f32, 2.33f32), (0., 2.24), (0.17, 2.33)].map(|(phi, y)| {
        let phi = phi / radius(y);
        let (x, f) = round(phi, y + up, pose.heading);
        ((x, y + up), f)
    });
    if smile[1].1 > 0.1 {
        let ctrl = (smile[1].0.0, smile[1].0.1 - 0.09);
        stroke(
            w,
            &quad(&body, smile[0].0, ctrl, smile[2].0),
            1.2,
            hex(0x1e1611),
        );
    }

    if let Some([l, r]) = pose.arms {
        let arm = hex(0xd9b07c);
        paint_arm(w, &body, -1., l, arm);
        if !pose.arm_behind {
            paint_arm(w, &body, 1., r, arm);
        }
    }
    if !pose.hat_behind {
        paint_hat(w, &body, pose);
    }
}

fn paint_arm(w: &mut Window, body: &Xf, side: f32, (ang, stretch): (f32, f32), color: Hsla) {
    let sh = (side * SHOULDER.0 * 0.92, SHOULDER.1);
    let len = 0.62 * stretch;
    let hand = (sh.0 + side * ang.sin() * len, sh.1 - ang.cos() * len);
    fill(w, &capsule(body, sh, hand, 0.11), color);
    fill(w, &ellipse(body, hand, 0.15, 0.15, 0.), hex(0xcfa176));
}

fn paint_hat(w: &mut Window, body: &Xf, pose: &Pose) {
    let Some(hat) = pose.hat else { return };
    let (dx, dy) = pose.hat_at;
    let x = body
        .translate(dx, dy)
        .rotate((0., HEAD_TOP), -pose.hat_tilt);
    let y = HEAD_TOP;
    match hat {
        Hat::Cowboy => {
            let felt = linear_gradient(
                160.,
                linear_color_stop(hex(0x9a5a2c), 0.),
                linear_color_stop(hex(0x5e3014), 1.),
            );
            // Brim with upturned curls, then the creased crown and its band.
            let brim: Vec<_> = (0..=24)
                .map(|i| {
                    let t = i as f32 / 24. * 2. * PI;
                    let (c, s) = (t.cos(), t.sin());
                    let curl = 0.1 * c.abs().powi(4);
                    x.p(1.0 * c, y + 0.03 + 0.17 * s + curl)
                })
                .collect();
            fill(w, &brim, felt);
            let crown = [
                (-0.5, y + 0.08),
                (-0.44, y + 0.55),
                (-0.25, y + 0.62),
                (0., y + 0.52),
                (0.25, y + 0.62),
                (0.44, y + 0.55),
                (0.5, y + 0.08),
            ]
            .map(|(a, b)| x.p(a, b));
            fill(
                w,
                &crown,
                linear_gradient(
                    150.,
                    linear_color_stop(hex(0x9a5a2c), 0.),
                    linear_color_stop(hex(0x6b3818), 1.),
                ),
            );
            let band = [
                (-0.5, y + 0.1),
                (-0.49, y + 0.22),
                (0.49, y + 0.22),
                (0.5, y + 0.1),
            ]
            .map(|(a, b)| x.p(a, b));
            fill(w, &band, hex(0x241309));
            fill(
                w,
                &ellipse(&x, (0.3, y + 0.16), 0.06, 0.06, 0.),
                hex(0xdeb841),
            );
            stroke(w, &brim, 0.7, hexa(0x3c1e0b, 0.6));
        }
        Hat::Birthday => {
            let cone =
                [(-0.42, y - 0.05), (0.08, y + 0.95), (0.42, y - 0.05)].map(|(a, b)| x.p(a, b));
            let mut light = pose.party;
            light.l = (light.l + 0.12).min(0.9);
            fill(
                w,
                &cone,
                linear_gradient(
                    120.,
                    linear_color_stop(light, 0.),
                    linear_color_stop(pose.party, 1.),
                ),
            );
            for (i, &(a, b)) in [
                (-0.15, 0.2),
                (0.15, 0.35),
                (-0.02, 0.55),
                (0.12, 0.72),
                (0.2, 0.12),
            ]
            .iter()
            .enumerate()
            {
                let dots = [0xff4081, 0x00c49f, 0xffc300, 0x9d4edd, 0x00b4d8];
                fill(w, &ellipse(&x, (a, y + b), 0.05, 0.05, 0.), hex(dots[i]));
            }
            fill(
                w,
                &ellipse(&x, (0., y - 0.04), 0.46, 0.1, 0.),
                hex(0x00a8e8),
            );
            fill(
                w,
                &ellipse(&x, (0.08, y + 0.98), 0.13, 0.13, 0.),
                hex(0x8a5ff2),
            );
        }
        Hat::Headphones => {
            let shell = hex(0xd8473f);
            let cup_y = 2.45;
            let (lx, lf) = round(-PI / 2. - 0.05, cup_y, pose.heading);
            let (rx, rf) = round(PI / 2. + 0.05, cup_y, pose.heading);
            let band = quad(
                body,
                (lx * 1.12, cup_y + 0.15),
                ((lx + rx) * 0.5, HEAD_TOP + 0.55),
                (rx * 1.12, cup_y + 0.15),
            );
            stroke(w, &band, 2.2, shell);
            for (cx, f) in [(lx, lf), (rx, rf)] {
                let cx = cx * 1.12;
                let rx = 0.09 + 0.1 * f.abs();
                fill(w, &ellipse(body, (cx, cup_y), rx, 0.24, 0.), shell);
                if f.abs() > 0.3 {
                    fill(
                        w,
                        &ellipse(body, (cx, cup_y), rx * 0.5, 0.13, 0.),
                        hexa(0x2b2522, 0.6),
                    );
                }
            }
        }
    }
}

/// The title bar logo (public/peanut.svg, 120×170) drawn into `b`, rotated `deg` about its
/// middle as the CSS `idle` animation does.
pub fn paint_logo(w: &mut Window, b: Bounds<Pixels>, deg: f32) {
    let k = f32::from(b.size.height) / 170.;
    let c = b.center();
    // SVG units to pixels: y down, centred on (60, 85).
    let x = Xf([k, 0., 0., k, f32::from(c.x), f32::from(c.y)])
        // y runs down here, so a positive angle turns clockwise as CSS's does.
        .rotate((0., 0.), deg.to_radians())
        .translate(-60., -85.);
    let e = |cx: f32, cy: f32, rx: f32, ry: f32| ellipse(&x, (cx, cy), rx, ry, 0.);
    fill(w, &e(60., 163., 40., 5.), hexa(0x000000, 0.08));
    for lx in [47., 73.] {
        fill(w, &capsule(&x, (lx, 138.), (lx, 152.), 4.5), hex(0x9a6b4f));
    }
    fill(w, &e(42., 156., 11., 7.), hex(0xa87458));
    fill(w, &e(78., 156., 11., 7.), hex(0xa87458));
    fill(w, &e(60., 13., 8., 8.), hex(0xddb287));
    let mut body = PathBuilder::fill();
    let p = |a: f32, b: f32| x.p(a, b);
    body.move_to(p(60., 12.));
    let curves: [[f32; 6]; 8] = [
        [82., 12., 96., 28., 96., 48.],
        [96., 62., 88., 70., 86., 78.],
        [84., 86., 100., 92., 100., 108.],
        [100., 132., 82., 146., 60., 146.],
        [38., 146., 20., 132., 20., 108.],
        [20., 92., 36., 86., 34., 78.],
        [32., 70., 24., 62., 24., 48.],
        [24., 28., 38., 12., 60., 12.],
    ];
    for c in curves {
        body.cubic_bezier_to(p(c[4], c[5]), p(c[0], c[1]), p(c[2], c[3]));
    }
    body.close();
    if let Ok(path) = body.build() {
        w.paint_path(path, hex(0xe2ba90));
    }
    let mut rim = PathBuilder::stroke(px(3. * k));
    rim.move_to(p(60., 12.));
    for c in &curves[..4] {
        rim.cubic_bezier_to(p(c[4], c[5]), p(c[0], c[1]), p(c[2], c[3]));
    }
    if let Ok(path) = rim.build() {
        w.paint_path(path, hexa(0xc99a6e, 0.6));
    }
    for (cx, cy, r) in [
        (40., 96., 3.),
        (54., 104., 2.4),
        (74., 98., 2.8),
        (82., 116., 2.4),
        (46., 122., 2.6),
        (64., 128., 2.2),
        (36., 36., 2.),
        (80., 32., 2.2),
    ] {
        fill(w, &e(cx, cy, r, r), hexa(0xcfa176, 0.7));
    }
    for ex in [47., 73.] {
        fill(w, &e(ex, 50., 4., 4.), hex(0x1e1611));
        fill(w, &e(ex + 1.3, 48.6, 1.2, 1.2), hex(0xffffff));
    }
    stroke(
        w,
        &quad(&x, (51., 62.), (60., 70.), (69., 62.)),
        (2.4 * k).max(0.8),
        hex(0x1e1611),
    );
    fill(w, &e(38., 62., 5., 2.6), hexa(0xf08a7e, 0.35));
    fill(w, &e(82., 62., 5., 2.6), hexa(0xf08a7e, 0.35));
}
