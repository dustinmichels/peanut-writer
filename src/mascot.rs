//! Peanut keeps you company from beside the ribbon tabs (frontend/src/peanut). Mostly he
//! perches on the ledge of the tab row with his legs dangling over the ribbon; now and then he
//! strolls left or right and comes back, shows off his back, or puts on a party hat or pulls a
//! cowboy hat out from behind his back. Less often he jams in his headphones, jumps for joy,
//! hangs from the top of the window, or goes up to the Commands button and knocks it crooked.
//! Busy (Settings), he's up to something every few seconds. He breathes and blinks, and says a
//! word of encouragement when you click him (or ask from the controller).
//!
//! The original is a three.js model. He's that model's frames, pre-rendered ([`sprites`]),
//! or (Settings' Peanut look: Flat) drawn flat ([`draw`]), every pose computed from the clock
//! each frame.

mod controller;
mod draw;
mod kraft;
mod sprites;

use std::{
    cell::Cell,
    f32::consts::PI,
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::Result;
use gpui::{
    AsyncApp, Bounds, Context, EventEmitter, Pixels, SharedString, Task, TextRun, WeakEntity,
    Window, canvas, div, font, point, prelude::*, px,
};
use theme::{UI_FONT, theme};

pub use controller::{ControllerEvent, PeanutController};
pub use draw::DROP;
use draw::{ABOVE, Hat, Pose, STAGE_TOP, STAGE_W};
pub use kraft::{SIZE as KRAFT_SIZE, kraft_texture};

const CHEERS: [&str; 10] = [
    "You can do it!",
    "Keep going, you're doing great!",
    "One word at a time.",
    "I believe in you!",
    "Shell yeah! Keep writing!",
    "You're on a roll!",
    "Tough nuts crack eventually. Keep at it!",
    "Peanut loves your work!",
    "Turns out you're a super star?",
    "Look at you go!",
];
/// From popping out of his mouth to faded away.
const SAY_S: f32 = 4.;
const WALK_PX_PER_S: f32 = 28.;
const CHILL_PAUSE_MS: (f32, f32) = (20_000., 50_000.);
const BUSY_PAUSE_MS: (f32, f32) = (1_500., 5_000.);
const JAM_MS: (f32, f32) = (8_000., 14_000.);
const BUSY_JAM_MS: (f32, f32) = (5_000., 8_000.);
/// Inspecting the Commands button: how far his stage's right edge goes past his strip's
/// (which ends at the button), and how crooked his poke leaves it.
const INSPECT_OVERLAP: f32 = 18.;
const CROOKED_DEG: f32 = 14.;
const MIN_STROLL_PX: f32 = 40.;
/// Share of the strip at each end he only strolls through.
const REST_INSET: f32 = 0.2;
const BUBBLE_GAP: f32 = 6.;
const BUBBLE_BOTTOM: f32 = 2.;
const BUBBLE_TEXT: f32 = 12.5;
/// Kept clear between the bubble and the window's edge.
const GAP: f32 = 10.;
const JUMP_MS: f32 = 1000.;
const POKE_MS: f32 = 1100.;
const POKE_TOUCH_MS: f32 = POKE_MS * 0.45;
const PULL_MS: f32 = 1800.;
const HANG_CROUCH_MS: f32 = 250.;
const HANG_LEAP_MS: f32 = 350.;
const HANG_FALL_MS: f32 = 350.;
const STAND_MS: f32 = 700.;
/// Walking, he turns most of the way to profile, keeping his face in view.
const WALK_HEADING: f32 = PI / 2. - 0.35;
const INSPECT_TURN: f32 = 0.45;
const STEP_HZ: f32 = 1.6;
const BEAT_HZ: f32 = 2.;

pub enum PeanutEvent {
    /// He pokes the Commands button: tilt it to `degrees` (0 is straight again) with a springy
    /// ease; after the second poke (0°) the parent may drop the transition.
    PokeCommands { degrees: f32 },
}

/// What the controller offers, in its order.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Trick {
    Stroll,
    SitStand,
    JumpForJoy,
    Jam,
    ShowBack,
    Hang,
    PokeButton,
    CowboyHat,
    PartyHat,
    HatOff,
    WalkLeft,
    WalkRight,
    SaySomething,
    /// Swapping hats on his own: off if he has one, else cowboy or party.
    ChangeHat,
}

pub const TRICKS: [Trick; 13] = [
    Trick::Stroll,
    Trick::SitStand,
    Trick::JumpForJoy,
    Trick::Jam,
    Trick::ShowBack,
    Trick::Hang,
    Trick::PokeButton,
    Trick::CowboyHat,
    Trick::PartyHat,
    Trick::HatOff,
    Trick::WalkLeft,
    Trick::WalkRight,
    Trick::SaySomething,
];

impl Trick {
    pub fn label(self) -> &'static str {
        match self {
            Trick::Stroll => "Stroll",
            Trick::SitStand => "Sit / stand",
            Trick::JumpForJoy => "Jump for joy",
            Trick::Jam => "Jam",
            Trick::ShowBack => "Show back",
            Trick::Hang => "Hang",
            Trick::PokeButton => "Poke button",
            Trick::CowboyHat => "Cowboy hat",
            Trick::PartyHat => "Party hat",
            Trick::HatOff => "Hat off",
            Trick::WalkLeft => "Walk left",
            Trick::WalkRight => "Walk right",
            Trick::SaySomething => "Say something",
            Trick::ChangeHat => "Change hat",
        }
    }
}

/// What he gets up to on his own, weighted (chill, busy): busy, more often his tricks.
const ACTIVITIES: [(f32, f32, Trick); 8] = [
    (2., 1.5, Trick::ChangeHat),
    (4., 2.5, Trick::Stroll),
    (4., 1.5, Trick::SitStand),
    (0.7, 1.5, Trick::Jam),
    (0.6, 1.5, Trick::JumpForJoy),
    (0.5, 1.5, Trick::PokeButton),
    (1.2, 2., Trick::ShowBack),
    (0.6, 1.5, Trick::Hang),
];

/// xorshift64*: plenty for picking tricks and phrases.
struct Rng(u64);

impl Rng {
    fn seeded() -> Rng {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        Rng(nanos | 1)
    }
    /// In [0, 1).
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40) as f32 / (1u64 << 24) as f32
    }
    fn range(&mut self, (a, b): (f32, f32)) -> f32 {
        a + self.unit() * (b - a)
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.unit() * n as f32) as usize).min(n - 1)
    }
}

/// Deals out `n` phrases with no repeats until all are used, and never the same twice running
/// across a reshuffle.
struct Phrases {
    n: usize,
    left: Vec<usize>,
    last: Option<usize>,
}

impl Phrases {
    fn new(n: usize) -> Phrases {
        Phrases {
            n,
            left: Vec::new(),
            last: None,
        }
    }

    fn pick(&mut self, rng: &mut Rng) -> usize {
        if self.left.is_empty() {
            self.left = (0..self.n).collect();
        }
        let mut k = rng.below(self.left.len());
        if Some(self.left[k]) == self.last && self.left.len() > 1 {
            k = (k + 1) % self.left.len();
        }
        let i = self.left.swap_remove(k);
        self.last = Some(i);
        i
    }
}

#[derive(Clone, Copy)]
enum Ease {
    Linear,
    InOut,
    /// His leap's ease-out.
    Out,
    /// His fall's ease-in.
    In,
}

/// A value easing from one number to another over a stretch of the clock (seconds).
#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    at: f32,
    dur: f32,
    ease: Ease,
}

impl Tween {
    fn still(v: f32) -> Tween {
        Tween {
            from: v,
            to: v,
            at: 0.,
            dur: 0.,
            ease: Ease::Linear,
        }
    }
    fn get(&self, now: f32) -> f32 {
        let t = if self.dur <= 0. {
            1.
        } else {
            ((now - self.at) / self.dur).clamp(0., 1.)
        };
        let e = match self.ease {
            Ease::Linear => t,
            Ease::InOut => t * t * (3. - 2. * t),
            Ease::Out => 1. - (1. - t) * (1. - t),
            Ease::In => t * t,
        };
        self.from + (self.to - self.from) * e
    }
    fn go(&mut self, now: f32, to: f32, secs: f32, ease: Ease) {
        *self = Tween {
            from: self.get(now),
            to,
            at: now,
            dur: secs,
            ease,
        };
    }
    fn moving(&self, now: f32) -> bool {
        now < self.at + self.dur
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

async fn pause(cx: &AsyncApp, ms: f32) {
    cx.background_executor()
        .timer(Duration::from_secs_f32(ms.max(0.) / 1000.))
        .await;
}

/// Peanut on his strip of the ribbon ledge.
pub struct Peanut {
    epoch: Instant,
    rng: Rng,
    phrases: Phrases,
    busy: bool,
    /// Drawn flat rather than as the model's frames.
    flat: bool,
    /// The strip, as last painted (window coordinates).
    strip: Rc<Cell<Bounds<Pixels>>>,
    placed: bool,

    // How he looks: tweens and the moments one-shot moves began, on `now()`'s clock.
    x: Tween,
    walk_dir: f32,
    heading: Tween,
    away: bool,
    inspecting: Tween,
    sit: Tween,
    perched: bool,
    /// Stage raise toward the window top while hanging, px.
    lift: Tween,
    /// What's on his head, and since when (it pops on).
    worn: Option<Hat>,
    worn_at: f32,
    pull_at: Option<f32>,
    party: gpui::Hsla,
    jamming: bool,
    /// When he last started or stopped jamming.
    jam_at: f32,
    jump: Option<(f32, bool)>,
    poke_at: Option<f32>,
    hang_at: Option<f32>,
    fall_at: Option<f32>,
    blink_at: f32,
    bounce_at: f32,
    said: Option<(SharedString, f32)>,

    // What he's doing.
    /// The hat he wears when not jamming.
    hat: Option<Hat>,
    trick: Option<Task<()>>,
    doing: Option<&'static str>,
    queued: Option<Trick>,
    /// When the trick under way started and how long it takes (seconds), for the controller.
    span: Option<(f32, f32)>,
    airborne: bool,
    strolling: bool,
    visiting: bool,
    activity: Option<Task<()>>,
    /// Never the same thing twice running.
    last_activity: Option<Trick>,
    _loops: [Task<()>; 2],
}

impl EventEmitter<PeanutEvent> for Peanut {}

impl Peanut {
    /// `busy`: Settings' activity level is "busy"; `flat`: its Peanut look is "flat".
    pub fn new(busy: bool, flat: bool, cx: &mut Context<Self>) -> Self {
        let mut rng = Rng::seeded();
        // Usually a deep navy party hat, now and then another dark festive hue.
        let party = if rng.unit() < 0.25 {
            gpui::hsla(rng.unit(), 0.6, 0.3, 1.)
        } else {
            draw::hex(0x1f2f6b)
        };
        let frames = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let Ok(fast) = this.update(cx, |p, cx| {
                    cx.notify();
                    p.animating()
                }) else {
                    break;
                };
                // shortcut: idle breathing redraws at 10 fps; raise it if it looks steppy.
                pause(cx, if fast { 1000. / 30. } else { 100. }).await;
            }
        });
        let blinks = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let Ok(ms) = this.update(cx, |p, _| p.rng.range((2500., 6000.))) else {
                    break;
                };
                pause(cx, ms).await;
                let Ok(twice) = this.update(cx, |p, _| {
                    p.blink_at = p.now();
                    p.rng.unit() < 0.2
                }) else {
                    break;
                };
                if twice {
                    pause(cx, 260.).await;
                    this.update(cx, |p, _| p.blink_at = p.now()).ok();
                }
            }
        });
        let mut p = Peanut {
            epoch: Instant::now(),
            rng,
            phrases: Phrases::new(CHEERS.len()),
            busy,
            flat,
            strip: Rc::default(),
            placed: false,
            x: Tween::still(0.),
            walk_dir: 0.,
            heading: Tween::still(0.),
            away: false,
            inspecting: Tween::still(0.),
            sit: Tween::still(1.),
            perched: true,
            lift: Tween::still(0.),
            worn: None,
            worn_at: -10.,
            pull_at: None,
            party,
            jamming: false,
            jam_at: -10.,
            jump: None,
            poke_at: None,
            hang_at: None,
            fall_at: None,
            blink_at: -10.,
            bounce_at: -10.,
            said: None,
            hat: None,
            trick: None,
            doing: None,
            queued: None,
            span: None,
            airborne: false,
            strolling: false,
            visiting: false,
            activity: None,
            last_activity: None,
            _loops: [frames, blinks],
        };
        p.schedule(cx);
        p
    }

    fn now(&self) -> f32 {
        self.epoch.elapsed().as_secs_f32()
    }

    /// Switching between chill and busy restarts the wait, unless he's mid-trick.
    pub fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        if busy != self.busy {
            self.busy = busy;
            if self.doing.is_none() {
                self.schedule(cx);
            }
        }
    }

    pub fn set_flat(&mut self, flat: bool, cx: &mut Context<Self>) {
        if flat != self.flat {
            self.flat = flat;
            cx.notify();
        }
    }

    fn set_jamming(&mut self, on: bool) {
        if on != self.jamming {
            self.jamming = on;
            self.jam_at = self.now();
        }
    }

    /// The trick under way, for the controller's screen ("His own thing" when it's his idea).
    pub fn doing(&self) -> Option<&'static str> {
        self.doing
    }

    /// The trick ordered to follow, waiting for him to land.
    pub fn next(&self) -> Option<&'static str> {
        self.queued.map(Trick::label)
    }

    /// Share of the trick under way still to go, 1 → 0; `None` with no countdown.
    pub fn left(&self) -> Option<f32> {
        self.span
            .map(|(at, dur)| (1. - (self.now() - at) / dur).clamp(0., 1.))
    }

    /// Say something encouraging: a fresh line each time until he's said them all.
    pub fn cheer(&mut self, cx: &mut Context<Self>) {
        let i = self.phrases.pick(&mut self.rng);
        let now = self.now();
        self.said = Some((CHEERS[i].into(), now));
        self.bounce_at = now;
        cx.notify();
    }

    /// An order from the controller cuts short what he's doing and happens now; mid-hang it
    /// waits until he lands, and a newer order replaces one waiting.
    pub fn order(&mut self, trick: Trick, cx: &mut Context<Self>) {
        if self.airborne {
            self.queued = Some(trick);
            cx.notify();
            return;
        }
        self.activity = None;
        if self.doing.is_some() {
            self.cut_short(cx);
        }
        self.perform(trick.label(), trick, cx);
    }

    fn animating(&self) -> bool {
        let now = self.now();
        self.doing.is_some()
            || self.said.as_ref().is_some_and(|s| now - s.1 < SAY_S)
            || now - self.blink_at < 0.2
            || now - self.bounce_at < 0.4
            || now - self.worn_at < 0.3
            || [self.x, self.heading, self.sit, self.lift, self.inspecting]
                .iter()
                .any(|t| t.moving(now))
    }

    fn width(&self) -> f32 {
        f32::from(self.strip.get().size.width)
    }

    /// Where he may walk: anywhere along his strip.
    fn stroll_range(&self) -> (f32, f32) {
        (0., (self.width() - STAGE_W).max(0.))
    }

    fn rest_x(&mut self) -> f32 {
        let (min, max) = self.stroll_range();
        let inset = (max - min) * REST_INSET;
        self.rng.range((min + inset, max - inset))
    }

    fn walk_ms(&self, to: f32) -> f32 {
        (to - self.x.get(self.now())).abs() / WALK_PX_PER_S * 1000.
    }

    fn stand_ms(&self) -> f32 {
        if self.perched { STAND_MS } else { 0. }
    }

    fn plan(&mut self, ms: f32) {
        if ms > 0. {
            self.span = Some((self.now(), ms / 1000.));
        }
    }

    // Stage directions: his pose changes, animated by `pose`.

    fn perch(&mut self, sit: bool) {
        self.perched = sit;
        let now = self.now();
        self.sit
            .go(now, sit as u8 as f32, STAND_MS / 1000., Ease::InOut);
    }

    /// Turn to face where he's headed: away, walking, inspecting or the room.
    fn aim(&mut self, secs: f32) {
        let to = if self.away {
            PI
        } else if self.walk_dir != 0. {
            self.walk_dir * WALK_HEADING
        } else if self.inspecting.to > 0. {
            INSPECT_TURN
        } else {
            0.
        };
        let now = self.now();
        self.heading.go(now, to, secs, Ease::InOut);
    }

    fn walk(&mut self, dir: f32) {
        self.walk_dir = dir;
        self.aim(0.25);
    }

    /// Start walking to `to`; returns how long it takes, ms.
    fn walk_to(&mut self, to: f32) -> f32 {
        let ms = self.walk_ms(to);
        let now = self.now();
        let from = self.x.get(now);
        self.walk(if to < from { -1. } else { 1. });
        self.x.go(now, to, ms / 1000., Ease::Linear);
        ms
    }

    fn set_away(&mut self, away: bool) {
        self.away = away;
        self.aim(0.6);
    }

    fn set_inspecting(&mut self, on: bool) {
        let now = self.now();
        self.inspecting.go(now, on as u8 as f32, 0.4, Ease::InOut);
        self.aim(0.4);
    }

    fn set_hat(&mut self, hat: Option<Hat>) {
        self.worn = hat;
        self.worn_at = self.now();
        self.pull_at = None;
    }

    /// Put on `kind`: the cowboy hat comes out from behind his back; returns how long, ms.
    fn put_on(&mut self, kind: Option<Hat>) -> f32 {
        if kind == Some(Hat::Cowboy) {
            self.worn = kind;
            self.pull_at = Some(self.now());
            PULL_MS
        } else {
            self.set_hat(kind);
            0.
        }
    }

    fn hat_ms(kind: Option<Hat>) -> f32 {
        if kind == Some(Hat::Cowboy) {
            PULL_MS
        } else {
            0.
        }
    }

    fn pick_activity(&mut self) -> Trick {
        let busy = self.busy;
        let k = |a: &(f32, f32, Trick)| if busy { a.1 } else { a.0 };
        let last = self.last_activity;
        let options: Vec<_> = ACTIVITIES.iter().filter(|a| Some(a.2) != last).collect();
        let mut roll = self.rng.unit() * options.iter().map(|a| k(a)).sum::<f32>();
        let pick = options
            .iter()
            .find(|a| {
                roll -= k(a);
                roll < 0.
            })
            .unwrap_or(&options[0])
            .2;
        self.last_activity = Some(pick);
        pick
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        let ms = self.rng.range(if self.busy {
            BUSY_PAUSE_MS
        } else {
            CHILL_PAUSE_MS
        });
        self.activity = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                pause(cx, ms).await;
                this.update(cx, |p, cx| {
                    if let Some(t) = p.activity.take() {
                        t.detach();
                    }
                    let trick = p.pick_activity();
                    p.perform("His own thing", trick, cx);
                })
                .ok();
            }),
        );
    }

    fn perform(&mut self, label: &'static str, trick: Trick, cx: &mut Context<Self>) {
        self.doing = Some(label);
        self.trick = Some(
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                run(trick, &this, cx).await.ok();
                this.update(cx, |p, cx| p.finished(cx)).ok();
            }),
        );
        cx.notify();
    }

    fn finished(&mut self, cx: &mut Context<Self>) {
        // It's this very task that's finishing: let it run out rather than drop it mid-poll.
        if let Some(t) = self.trick.take() {
            t.detach();
        }
        self.doing = None;
        self.span = None;
        match self.queued.take() {
            Some(next) => self.perform(next.label(), next, cx),
            None => self.schedule(cx),
        }
        cx.notify();
    }

    /// Stop the trick under way and tidy up: he stays where he is, standing or sitting,
    /// facing the room, with his own hat.
    fn cut_short(&mut self, cx: &mut Context<Self>) {
        self.trick = None;
        let now = self.now();
        let (min, max) = self.stroll_range();
        self.x = Tween::still(self.x.get(now).clamp(min, max));
        self.away = false;
        self.walk(0.);
        self.set_jamming(false);
        self.set_hat(self.hat);
        if self.visiting {
            self.visiting = false;
            self.set_inspecting(false);
            cx.emit(PeanutEvent::PokeCommands { degrees: 0. });
        }
        self.strolling = false;
        self.span = None;
    }

    /// His pose at `now`.
    fn pose(&self, now: f32) -> Pose {
        let mut p = Pose {
            sit: self.sit.get(now),
            heading: self.heading.get(now),
            squash: 1. + 0.012 * (2. * PI * now / 3.2).sin(),
            hat: self.worn,
            party: self.party,
            look_up: self.inspecting.get(now),
            ..Pose::default()
        };
        let blink = (now - self.blink_at) / 0.18;
        if (0. ..1.).contains(&blink) {
            p.blink = (PI * blink).sin();
        }
        if self.walk_dir != 0. {
            let phase = 2. * PI * STEP_HZ * now;
            let swing = 0.45 * phase.sin() * p.heading.sin().abs();
            p.legs = [swing, -swing];
            p.lift += 0.05 * phase.sin().abs();
        } else if p.sit > 0.5 {
            // Perched, his legs kick gently, out of step.
            p.legs = [0.1 * (1.3 * now).sin(), 0.1 * (1.3 * now + 2.).sin()];
        }
        if self.jamming {
            let beat = 2. * PI * BEAT_HZ * now;
            p.lean = 0.06 * (beat / 2.).sin();
            p.squash *= 1. - 0.025 * beat.sin().abs();
            p.arms = Some([(0.15, 1.), (2.95, 0.95)]);
        }
        if p.look_up > 0.3 {
            // Hand on chin.
            p.arms = Some([(-2.05, 1.15), (0.15, 1.)]);
        }
        let bounce = (now - self.bounce_at) / 0.35;
        if (0. ..1.).contains(&bounce) {
            p.lift += 0.22 * (PI * bounce).sin();
            p.squash *= 1. + 0.05 * (PI * bounce).sin();
        }
        let pop = (now - self.worn_at) / 0.24;
        if (0. ..1.).contains(&pop) {
            // Springy drop onto his head (easeOutBack).
            let c = 1.70158;
            let e = 1. + (c + 1.) * (pop - 1.).powi(3) + c * (pop - 1.).powi(2);
            p.hat_at.1 = 0.52 * (1. - e);
        }
        if let Some(at) = self.pull_at {
            let t = (now - at) * 1000. / PULL_MS;
            if t < 0.3 {
                p.hat = None;
                p.arms = Some([(0.15, 1.), (lerp(0.2, 0.8, t / 0.3), 1.)]);
                p.arm_behind = true;
            } else if t < 0.7 {
                let a = smooth((t - 0.3) / 0.4);
                p.hat_at = (lerp(0.8, 0.35, a), lerp(-1.4, 0.8, a));
                p.hat_tilt = 0.4 * (1. - a);
                p.hat_behind = a < 0.6;
                p.arm_behind = a < 0.6;
                p.arms = Some([(0.15, 1.), (lerp(0.8, 2.8, a), 1.1)]);
            } else if t < 1. {
                let a = smooth((t - 0.7) / 0.3);
                p.hat_at = (lerp(0.35, 0., a), lerp(0.8, 0., a));
                p.arms = Some([(0.15, 1.), (lerp(2.8, 2.3, a), 1.)]);
            }
        }
        if let Some((at, twirl)) = self.jump {
            let t = (now - at) * 1000. / JUMP_MS;
            if t < 0.18 {
                p.squash *= 1. - t;
            } else if t < 0.8 {
                let a = (t - 0.18) / 0.62;
                p.lift += 0.7 * 4. * a * (1. - a);
                p.squash *= 1.05;
                p.arms = Some([(2.5, 1.), (2.5, 1.)]);
                p.shadow = 1. - 0.6 * (PI * a).sin();
                if twirl {
                    p.heading += 2. * PI * smooth(a);
                }
            } else if t < 1. {
                p.squash *= 1. - 0.15 * (PI * (t - 0.8) / 0.2).sin();
                p.arms = Some([(2.5 * (1. - t) * 5., 1.), (2.5 * (1. - t) * 5., 1.)]);
            }
        }
        if let Some(at) = self.poke_at {
            let t = (now - at) * 1000. / POKE_MS;
            if t < 1. {
                let a = smooth(if t < 0.45 {
                    t / 0.45
                } else {
                    1. - (t - 0.45) / 0.55
                });
                p.lift += 0.35 * a;
                p.arms = Some([(0.15, 1.), (0.3 + 2.2 * a, 1.1)]);
            }
        }
        if let Some(at) = self.hang_at {
            let t = (now - at) * 1000.;
            if t < HANG_CROUCH_MS {
                p.squash *= 1. - 0.15 * t / HANG_CROUCH_MS;
            } else {
                // Gripping the stage top: hands there, body below, feet kicking.
                let (splay, stretch) = (PI - 0.2, 2.2);
                p.arms = Some([(splay, stretch), (splay, stretch)]);
                p.lift = STAGE_TOP - (1.86 + 0.62 * stretch * 0.2f32.cos());
                p.sit = 0.;
                let kick = 0.3 * (9. * now).sin();
                p.legs = [kick, -kick];
                p.shadow = 0.;
            }
        }
        if let Some(at) = self.fall_at {
            let t = (now - at) * 1000.;
            if t < HANG_FALL_MS {
                p.arms = Some([(PI - 0.4, 1.), (PI - 0.4, 1.)]);
                p.shadow = t / HANG_FALL_MS;
            } else if t < HANG_FALL_MS + 250. {
                p.squash *= 1. - 0.15 * (PI * (t - HANG_FALL_MS) / 250.).sin();
            }
        }
        p
    }
}

/// The trick's script: its stage directions and the pauses between them. Dropping the task
/// (cutting it short) stops it at whichever pause it's in.
async fn run(trick: Trick, this: &WeakEntity<Peanut>, cx: &mut AsyncApp) -> Result<()> {
    // Stand up if perched; returns whether he was.
    async fn stand(this: &WeakEntity<Peanut>, cx: &mut AsyncApp) -> Result<bool> {
        let was = this.update(cx, |p, _| {
            let was = p.perched;
            p.perch(false);
            was
        })?;
        if was {
            pause(cx, STAND_MS).await;
        }
        Ok(was)
    }
    async fn walk_to(this: &WeakEntity<Peanut>, cx: &mut AsyncApp, to: f32) -> Result<()> {
        let ms = this.update(cx, |p, _| p.walk_to(to))?;
        pause(cx, ms).await;
        this.update(cx, |p, _| p.walk(0.))
    }
    async fn sit_back(this: &WeakEntity<Peanut>, cx: &mut AsyncApp, sit: bool) -> Result<()> {
        if sit {
            this.update(cx, |p, _| p.perch(true))?;
        }
        Ok(())
    }
    async fn prod(this: &WeakEntity<Peanut>, cx: &mut AsyncApp, degrees: f32) -> Result<()> {
        this.update(cx, |p, _| p.poke_at = Some(p.now()))?;
        pause(cx, POKE_TOUCH_MS).await;
        this.update(cx, |_, cx| cx.emit(PeanutEvent::PokeCommands { degrees }))?;
        pause(cx, POKE_MS - POKE_TOUCH_MS).await;
        Ok(())
    }

    match trick {
        Trick::SaySomething => this.update(cx, |p, cx| p.cheer(cx))?,
        Trick::SitStand => this.update(cx, |p, _| p.perch(!p.perched))?,
        Trick::CowboyHat | Trick::PartyHat | Trick::HatOff | Trick::ChangeHat => {
            let ms = this.update(cx, |p, _| {
                let kind = match trick {
                    Trick::CowboyHat => Some(Hat::Cowboy),
                    Trick::PartyHat => Some(Hat::Birthday),
                    Trick::ChangeHat if p.hat.is_none() => Some(if p.rng.unit() < 0.5 {
                        Hat::Cowboy
                    } else {
                        Hat::Birthday
                    }),
                    _ => None,
                };
                p.hat = kind;
                p.plan(Peanut::hat_ms(kind));
                p.put_on(kind)
            })?;
            pause(cx, ms).await;
        }
        Trick::Stroll => {
            // Out somewhere at least MIN_STROLL_PX away, a look around, back to rest.
            let Some((to, linger, back)) = this.update(cx, |p, _| {
                let (min, max) = p.stroll_range();
                let x = p.x.get(p.now());
                let left = (x - MIN_STROLL_PX - min).max(0.);
                let right = (max - x - MIN_STROLL_PX).max(0.);
                if left + right <= 0. {
                    return None;
                }
                let roll = p.rng.unit() * (left + right);
                let to = if roll < left {
                    min + roll
                } else {
                    x + MIN_STROLL_PX + roll - left
                };
                let linger = p.rng.range((1500., 4000.));
                let back = p.rest_x();
                p.plan(
                    p.stand_ms()
                        + p.walk_ms(to)
                        + linger
                        + (to - back).abs() / WALK_PX_PER_S * 1000.
                        + 600.,
                );
                p.strolling = true;
                Some((to, linger, back))
            })?
            else {
                return Ok(());
            };
            stand(this, cx).await?;
            walk_to(this, cx, to).await?;
            pause(cx, linger).await;
            walk_to(this, cx, back).await?;
            this.update(cx, |p, _| p.strolling = false)?;
            pause(cx, 600.).await;
            sit_back(this, cx, true).await?;
        }
        Trick::WalkLeft | Trick::WalkRight => {
            let dir = if trick == Trick::WalkLeft { -1. } else { 1. };
            let Some(to) = this.update(cx, |p, _| {
                let (min, max) = p.stroll_range();
                let x = p.x.get(p.now());
                let to = (x + dir * MIN_STROLL_PX).clamp(min, max);
                ((to - x).abs() >= 1.).then(|| {
                    p.plan(p.stand_ms() + p.walk_ms(to));
                    to
                })
            })?
            else {
                return Ok(());
            };
            stand(this, cx).await?;
            walk_to(this, cx, to).await?;
        }
        Trick::JumpForJoy => {
            this.update(cx, |p, _| p.plan(p.stand_ms() + 2. * JUMP_MS + 950.))?;
            let was = stand(this, cx).await?;
            this.update(cx, |p, _| p.jump = Some((p.now(), false)))?;
            pause(cx, JUMP_MS + 150.).await;
            this.update(cx, |p, _| p.jump = Some((p.now(), true)))?;
            pause(cx, JUMP_MS + 800.).await;
            sit_back(this, cx, was).await?;
        }
        Trick::Jam => {
            // Headphones on (swapping out any hat), a jam, then the hat back.
            let (jam, hat_ms) = this.update(cx, |p, _| {
                let jam = p.rng.range(if p.busy { BUSY_JAM_MS } else { JAM_MS });
                let hat_ms = Peanut::hat_ms(p.hat);
                p.plan(1000. + jam + hat_ms);
                p.set_hat(Some(Hat::Headphones));
                (jam, hat_ms)
            })?;
            pause(cx, 500.).await;
            this.update(cx, |p, _| p.set_jamming(true))?;
            pause(cx, jam).await;
            this.update(cx, |p, _| p.set_jamming(false))?;
            pause(cx, 500.).await;
            this.update(cx, |p, _| p.put_on(p.hat))?;
            pause(cx, hat_ms).await;
        }
        Trick::ShowBack => {
            // A few steps toward the roomier side, his back to the room a moment, then back.
            let Some((start, to, turned)) = this.update(cx, |p, _| {
                let (min, max) = p.stroll_range();
                let start = p.x.get(p.now());
                let dir = if start - min > max - start { -1. } else { 1. };
                let to = (start + dir * p.rng.range((25., 50.))).clamp(min, max);
                if (to - start).abs() < 15. {
                    return None;
                }
                let turned = p.rng.range((2000., 3500.));
                p.plan(p.stand_ms() + 2. * p.walk_ms(to) + 400. + turned + 1400.);
                p.strolling = true;
                Some((start, to, turned))
            })?
            else {
                return Ok(());
            };
            let was = stand(this, cx).await?;
            walk_to(this, cx, to).await?;
            pause(cx, 400.).await;
            this.update(cx, |p, _| p.set_away(true))?;
            pause(cx, turned).await;
            this.update(cx, |p, _| p.set_away(false))?;
            pause(cx, 900.).await;
            walk_to(this, cx, start).await?;
            this.update(cx, |p, _| p.strolling = false)?;
            pause(cx, 500.).await;
            sit_back(this, cx, was).await?;
        }
        Trick::Hang => {
            // His back to the room, a leap to grab the top of the window, a dangle, a drop.
            let dangle = this.update(cx, |p, _| {
                let dangle = p.rng.range((3000., 5000.));
                p.plan(
                    p.stand_ms()
                        + 1100.
                        + HANG_CROUCH_MS
                        + HANG_LEAP_MS
                        + dangle
                        + HANG_FALL_MS
                        + 1400.,
                );
                dangle
            })?;
            let was = stand(this, cx).await?;
            this.update(cx, |p, _| p.set_away(true))?;
            pause(cx, 1100.).await;
            this.update(cx, |p, _| {
                p.airborne = true;
                p.hang_at = Some(p.now());
            })?;
            pause(cx, HANG_CROUCH_MS).await;
            this.update(cx, |p, _| {
                // Raise his stage until its top meets the window's.
                let to = f32::from(p.strip.get().origin.y);
                let now = p.now();
                p.lift.go(now, to, HANG_LEAP_MS / 1000., Ease::Out);
            })?;
            pause(cx, HANG_LEAP_MS + dangle).await;
            this.update(cx, |p, _| {
                let now = p.now();
                p.hang_at = None;
                p.fall_at = Some(now);
                p.lift.go(now, 0., HANG_FALL_MS / 1000., Ease::In);
            })?;
            pause(cx, HANG_FALL_MS).await;
            this.update(cx, |p, _| p.airborne = false)?;
            pause(cx, 500.).await;
            this.update(cx, |p, _| p.set_away(false))?;
            pause(cx, 900.).await;
            sit_back(this, cx, was).await?;
        }
        Trick::PokeButton => {
            // Up to the Commands button: a poke knocks it crooked, he starts, has another
            // look, pokes it straight, and back to his spot.
            let (to, back) = this.update(cx, |p, _| {
                let to = p.width() + INSPECT_OVERLAP - STAGE_W;
                let back = p.rest_x();
                p.plan(
                    p.stand_ms()
                        + p.walk_ms(to)
                        + 1500.
                        + 2. * POKE_MS
                        + 2700.
                        + (to - back).abs() / WALK_PX_PER_S * 1000.
                        + 600.,
                );
                p.strolling = true;
                (to, back)
            })?;
            stand(this, cx).await?;
            walk_to(this, cx, to).await?;
            this.update(cx, |p, _| {
                p.visiting = true;
                p.set_inspecting(true);
            })?;
            pause(cx, 1500.).await;
            prod(this, cx, CROOKED_DEG).await?;
            this.update(cx, |p, _| p.bounce_at = p.now())?;
            pause(cx, 1800.).await;
            prod(this, cx, 0.).await?;
            pause(cx, 900.).await;
            this.update(cx, |p, _| {
                p.visiting = false;
                p.set_inspecting(false);
            })?;
            walk_to(this, cx, back).await?;
            this.update(cx, |p, _| p.strolling = false)?;
            pause(cx, 600.).await;
            sit_back(this, cx, true).await?;
        }
    }
    Ok(())
}

impl Render for Peanut {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let now = self.now();
        let strip = self.strip.get();
        let width = f32::from(strip.size.width);
        if !self.placed && width > 0. {
            self.placed = true;
            self.x = Tween::still(self.rest_x());
        }
        // A resized window: keep him on his strip, or beside the button he's visiting.
        let (min, max) = self.stroll_range();
        if self.visiting {
            self.x = Tween::still(width + INSPECT_OVERLAP - STAGE_W);
        } else if !self.x.moving(now) && self.placed {
            self.x = Tween::still(self.x.get(now).clamp(min, max));
        }
        let x = self.x.get(now);
        let lift = self.lift.get(now);
        let pose = self.pose(now);
        let shot = (!self.flat).then(|| sprites::shot(self, now));
        let (mx, my) = match &shot {
            Some(s) => s.mouth(),
            None => draw::mouth(&pose),
        };

        // The bubble goes to his right, clear of the tabs, when it fits there on one line;
        // else to whichever side has more room to the window's edge, over the tabs if need be:
        // squeezed into the strip it wrapped tall and ran off the window's top.
        let bubble = self.said.as_ref().and_then(|(text, at)| {
            let age = now - at;
            (age < SAY_S).then(|| {
                let left_room = f32::from(strip.origin.x) + x - GAP - BUBBLE_GAP;
                let right_room = f32::from(window.viewport_size().width)
                    - (f32::from(strip.origin.x) + x + STAGE_W)
                    - GAP
                    - BUBBLE_GAP;
                let alpha =
                    (age / 0.15).min(1.) * (1. - ((age - 2.8) / (SAY_S - 2.8)).clamp(0., 1.));
                // An absolute box anchored on one side only shrinks to its strip, not the
                // window, so give it the text's one-line width (padding, border, 1px slack).
                let run = TextRun {
                    len: text.len(),
                    font: font(UI_FONT),
                    color: t.ink,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let natural = f32::from(
                    window
                        .text_system()
                        .shape_line(text.clone(), px(BUBBLE_TEXT), &[run], None)
                        .width,
                ) + 2. * 9.
                    + 2.
                    + 1.;
                let left = natural.min(300.) > right_room && left_room > right_room;
                (
                    text.clone(),
                    left,
                    natural.min(left_room.max(right_room).clamp(60., 300.)),
                    alpha,
                )
            })
        });
        // The tail curls from inside the bubble's inner edge to just short of his mouth.
        let tail = bubble.as_ref().map(|&(_, left, _, alpha)| {
            let dir = if left { -1. } else { 1. };
            let edge = if left {
                x - BUBBLE_GAP
            } else {
                x + STAGE_W + BUBBLE_GAP
            };
            let base_x = edge + dir * 10.;
            let (lo, hi) = (BUBBLE_BOTTOM + 6., BUBBLE_BOTTOM + 22.);
            let tip_x = x + mx + dir * 3.;
            let mouth_up = ABOVE - my + lift;
            let mid_x = lerp(edge, tip_x, 0.55);
            let mid = (lo + hi) / 2.;
            let bow = |b: f32| lerp(lerp(b, mid, 0.4), mouth_up, 0.35);
            // In strip pixels, y down from its top; the ledge is at ABOVE.
            let pts = [
                (base_x, ABOVE - hi),
                (mid_x, ABOVE - bow(hi)),
                (tip_x, ABOVE - mouth_up),
                (mid_x, ABOVE - bow(lo)),
                (base_x, ABOVE - lo),
            ];
            (pts, alpha)
        });
        let tail_path = move |b: Bounds<Pixels>, pts: [(f32, f32); 5], stroke: bool| {
            let p = |(x, y): (f32, f32)| point(b.origin.x + px(x), b.origin.y + px(y));
            let mut pb = if stroke {
                gpui::PathBuilder::stroke(px(2.))
            } else {
                gpui::PathBuilder::fill()
            };
            pb.move_to(p(pts[0]));
            pb.curve_to(p(pts[2]), p(pts[1]));
            pb.curve_to(p(pts[4]), p(pts[3]));
            pb.close();
            pb.build().ok()
        };

        let strip_cell = self.strip.clone();
        let jamming = self.jamming;
        let mut root = div()
            .relative()
            .w_full()
            .h(px(ABOVE + DROP))
            .font_family(UI_FONT)
            .child(
                canvas(
                    move |b, _, _| strip_cell.set(b),
                    move |b, _, w, _| {
                        if let Some((pts, a)) = tail {
                            let mut c = t.border_strong;
                            c.a *= a;
                            if let Some(path) = tail_path(b, pts, true) {
                                w.paint_path(path, c);
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            );
        if let Some((text, left, max_w, alpha)) = bubble {
            let b = div()
                .absolute()
                .bottom(px(DROP + BUBBLE_BOTTOM))
                .w(px(max_w))
                .px(px(9.))
                .py(px(4.))
                .rounded(px(10.))
                .bg(t.surface)
                .border_1()
                .border_color(t.border_strong)
                .shadow_sm()
                .text_size(px(BUBBLE_TEXT))
                .text_color(t.ink)
                .opacity(alpha)
                .child(text);
            root = root.child(if left {
                b.right(px(width - x + BUBBLE_GAP))
            } else {
                b.left(px(x + STAGE_W + BUBBLE_GAP))
            });
        }
        root = root.child(
            canvas(
                |_, _, _| {},
                move |b, _, w, _| {
                    if let Some((pts, a)) = tail {
                        let mut c = t.surface;
                        c.a *= a;
                        if let Some(path) = tail_path(b, pts, false) {
                            w.paint_path(path, c);
                        }
                    }
                    let origin = point(b.origin.x + px(x), b.origin.y - px(lift));
                    match &shot {
                        Some(s) => s.paint(w, origin, now),
                        None => draw::paint(w, origin, &pose),
                    }
                },
            )
            .absolute()
            .size_full(),
        );
        if jamming {
            // Music notes float up beside his head.
            for i in 0..3 {
                let phase = (now * 0.6 + i as f32 / 3.).fract();
                root = root.child(
                    div()
                        .absolute()
                        .left(px(x + mx + 10. + 5. * i as f32 + 3. * (phase * 6.).sin()))
                        .top(px(my - 14. - 18. * phase - lift))
                        .text_size(px(11.))
                        .text_color(t.roast)
                        .opacity((PI * phase).sin())
                        .child(if i == 1 { "♫" } else { "♪" }),
                );
            }
        }
        root.child(
            div()
                .id("peanut")
                .absolute()
                .left(px(x))
                .top(px(-lift))
                .w(px(STAGE_W))
                .h(px(ABOVE + DROP * pose.sit))
                .on_click(cx.listener(|this, _, _, cx| this.cheer(cx))),
        )
    }
}

/// The title bar logo, swaying as the original's does (5 s, ease-in-out, -6° then 5°).
pub fn animated_logo() -> impl IntoElement {
    use gpui::{Animation, AnimationExt};
    div().w(px(18.)).h(px(26.)).flex_none().with_animation(
        "peanut-logo",
        Animation::new(Duration::from_secs(5)).repeat(),
        |d, t| {
            let ease = |a: f32, b: f32, s: f32| lerp(a, b, smooth(s));
            let deg = if t < 0.3 {
                ease(0., -6., t / 0.3)
            } else if t < 0.6 {
                ease(-6., 5., (t - 0.3) / 0.3)
            } else {
                ease(5., 0., (t - 0.6) / 0.4)
            };
            d.child(canvas(|_, _, _| {}, move |b, _, w, _| draw::paint_logo(w, b, deg)).size_full())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_never_repeat_until_all_are_said() {
        let mut rng = Rng(0x1234_5678_9abc_def1);
        let mut p = Phrases::new(CHEERS.len());
        let mut last = None;
        for _ in 0..20 {
            let mut seen = [false; CHEERS.len()];
            for _ in 0..CHEERS.len() {
                let i = p.pick(&mut rng);
                assert!(!seen[i], "{i} again before all were said");
                assert_ne!(Some(i), last, "the same line twice running");
                seen[i] = true;
                last = Some(i);
            }
        }
    }
}
