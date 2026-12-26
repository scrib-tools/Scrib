//! Rain on the screen (`screen-rain.md`): how wet the rain makes the lens, and the drops' motion, the CPU twin of
//! `water_lens.wesl` `rain_run` / `rain_film` / `rain_edge`. Bevy-free.
//!
//! - **How wet:** [`goal`] = how heavy the rain is, times how much of it hits a lens looking that way, times the open sky over it.
//!   [`crate::lens::LensWetness::step_rain`] moves towards it: up over `fill_s`, down over the drying time the lens has, fast
//!   while the player aims or fights. Under water it is 0.
//! - **The drops:** one event per column and time slot ([`run`]): a drop lands, holds, lets go and runs down on a bent path,
//!   losing water; it leaves a film that thins ([`film`]). That drops hold by their size and leave a draining film is how Skyrim's
//!   Community Shaders move rain on walls (the spec's comparison); the maths here is our own.
//! - **Where:** [`edge`] keeps the middle of the picture clear (the owner, 2026-12-25: at the edges, only outside, fading while
//!   aiming and fighting).
//!
//! spec: superfargoth/docs/specs/screen-rain.md

use glam::{Vec2, Vec3};
use sf_tunables::{Def, Group, Lifetime, Scope, Source, Unit, def};

const fn look(d: Def<f32>) -> Def<f32> {
    d.scope(Scope::Dev).lifetime(Lifetime::Live).group(Group::Water)
}

/// `water.lens.rain.strength`: [`LensRainSettings::strength`].
pub const STRENGTH: Def<f32> = look(
    def!(float "water.lens.rain.strength" = 1.0)
        .range(0.0, 1.0)
        .unit(Unit::Ratio)
        .help("Rain on the screen: how many drops the heaviest rain leaves (0 = none)")
        .source(Source::Guess),
);

/// `water.lens.rain.from`: [`LensRainSettings::from`].
pub const FROM: Def<f32> = look(
    def!(float "water.lens.rain.from" = 0.5)
        .range(0.0, 1.0)
        .unit(Unit::Ratio)
        .help("Rain on the screen: rain weaker than this leaves the screen dry (1 = a storm)")
        .source(Source::Guess),
);

/// `water.lens.rain.full`: [`LensRainSettings::full`].
pub const FULL: Def<f32> = look(
    def!(float "water.lens.rain.full" = 1.0)
        .range(0.05, 1.0)
        .unit(Unit::Ratio)
        .help("Rain on the screen: rain this strong wets it fully (1 = a storm)")
        .source(Source::Guess),
);

/// `water.lens.rain.side_share`: [`LensRainSettings::side_share`].
pub const SIDE_SHARE: Def<f32> = look(
    def!(float "water.lens.rain.side_share" = 0.35)
        .range(0.0, 1.0)
        .unit(Unit::Ratio)
        .help("Rain on the screen: how much of the rain hits a level view, against one that looks up into it")
        .source(Source::Guess),
);

/// `water.lens.rain.fill_s`: [`LensRainSettings::fill_s`].
pub const FILL_S: Def<f32> = look(
    def!(float "water.lens.rain.fill_s" = 4.0)
        .range(0.1, 20.0)
        .unit(Unit::Seconds)
        .help("Rain on the screen: seconds from dry to fully wet")
        .source(Source::Guess),
);

/// `water.lens.rain.busy_fade_s`: [`LensRainSettings::busy_fade_s`].
pub const BUSY_FADE_S: Def<f32> = look(
    def!(float "water.lens.rain.busy_fade_s" = 0.6)
        .range(0.05, 5.0)
        .unit(Unit::Seconds)
        .help("Rain on the screen: seconds in which the drops go when the player aims or fights")
        .source(Source::Guess),
);

/// `water.lens.rain.centre_clear`: [`LensRainSettings::centre_clear`].
pub const CENTRE_CLEAR: Def<f32> = look(
    def!(float "water.lens.rain.centre_clear" = 0.75)
        .range(0.0, 1.0)
        .unit(Unit::Ratio)
        .help("Rain on the screen: how much of the middle stays clear (0 = drops all over, 1 = only at the rim)")
        .source(Source::Guess),
);

/// `water.lens.rain.run_speed`: [`LensRainSettings::run_speed`].
pub const RUN_SPEED: Def<f32> = look(
    def!(float "water.lens.rain.run_speed" = 0.3)
        .range(0.0, 2.0)
        .unit(Unit::Ratio)
        .help("Rain on the screen: speed of a middling drop once it runs, screen heights per second")
        .source(Source::Guess),
);

/// `water.lens.rain.film_s`: [`LensRainSettings::film_s`].
pub const FILM_S: Def<f32> = look(
    def!(float "water.lens.rain.film_s" = 1.2)
        .range(0.05, 10.0)
        .unit(Unit::Seconds)
        .help("Rain on the screen: seconds in which the trail behind a drop thins to a third")
        .source(Source::Guess),
);

/// The rain's lens tunables (the switch `water.lens.rain.enabled` is a feature switch in `sf_water_bevy`).
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] =
    &[&STRENGTH, &FROM, &FULL, &SIDE_SHARE, &FILL_S, &BUSY_FADE_S, &CENTRE_CLEAR, &RUN_SPEED, &FILM_S];

/// The rule's and the drops' settings (bound live from [`TUNABLES`] by the host).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensRainSettings {
    /// The switch `water.lens.rain.enabled`: off = rain never wets the lens.
    pub enabled: bool,
    /// Share of the drops, 0-1 ([`STRENGTH`]).
    pub strength: f32,
    /// Rain that starts to wet the lens, 0-1 ([`FROM`]).
    pub from: f32,
    /// Rain that wets it fully, 0-1 ([`FULL`]).
    pub full: f32,
    /// What hits a level lens in rain that falls straight, 0-1 ([`SIDE_SHARE`]).
    pub side_share: f32,
    /// Dry to fully wet, s ([`FILL_S`]).
    pub fill_s: f32,
    /// Fully wet to dry while the player aims or fights, s ([`BUSY_FADE_S`]).
    pub busy_fade_s: f32,
    /// How much of the middle stays clear, 0-1 ([`CENTRE_CLEAR`]).
    pub centre_clear: f32,
    /// A middling drop's speed, screen heights per s ([`RUN_SPEED`]).
    pub run_speed: f32,
    /// The film's thinning time, s ([`FILM_S`]).
    pub film_s: f32,
}

impl Default for LensRainSettings {
    fn default() -> Self {
        Self {
            enabled: false, // tunables: const (the switch is sf_water_bevy's feature switch; the host binds it)
            strength: STRENGTH.default_value(),
            from: FROM.default_value(),
            full: FULL.default_value(),
            side_share: SIDE_SHARE.default_value(),
            fill_s: FILL_S.default_value(),
            busy_fade_s: BUSY_FADE_S.default_value(),
            centre_clear: CENTRE_CLEAR.default_value(),
            run_speed: RUN_SPEED.default_value(),
            film_s: FILM_S.default_value(),
        }
    }
}

/// The rain at the camera this frame, told by the host.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensSky {
    /// The rain that wets the ground, 0 (dry, or indoors) to 1 (a storm). Never snow or ash.
    pub intensity: f32,
    /// Where the drops fall to, any length.
    pub fall: Vec3,
    /// The share of open sky over the camera, 0 (under a roof) to 1 ([`SkyCheck`]).
    pub open: f32,
    /// The player aims or fights: the drops go.
    pub busy: bool,
}

impl Default for LensSky {
    fn default() -> Self {
        Self { intensity: 0.0, fall: Vec3::NEG_Y, open: 1.0, busy: false } // tunables: const (nothing told yet: a dry open sky)
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a).max(1e-4)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How wet the rain wants a lens that looks along `forward`, 0-1.
#[must_use]
pub fn goal(sky: &LensSky, forward: Vec3, s: &LensRainSettings) -> f32 {
    if !s.enabled || sky.busy || !sky.intensity.is_finite() || sky.intensity <= 0.0 {
        return 0.0;
    }
    let heavy = smoothstep(s.from, s.full, sky.intensity);
    let into = -sky.fall.normalize_or(Vec3::NEG_Y).dot(forward.normalize_or(Vec3::NEG_Z));
    let side = s.side_share.clamp(0.0, 1.0) * (1.0 + into.min(0.0));
    let hit = side + (1.0 - side) * into.max(0.0);
    (heavy * hit * sky.open.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

/// One step of the rain's wetness towards `goal`.
#[must_use]
pub fn step(rain: f32, goal: f32, busy: bool, dt: f32, dry_s: f32, s: &LensRainSettings) -> f32 {
    let dt = dt.max(0.0);
    if goal > rain {
        (rain + dt / s.fill_s.max(1e-3)).min(goal)
    } else {
        let over = if busy { s.busy_fade_s.min(dry_s) } else { dry_s };
        (rain - dt / over.max(1e-3)).max(goal)
    }
}

/// Seconds between two looks for a roof over the camera.
const SKY_EVERY_S: f32 = 0.2; // tunables: const (cadence far under the lens's own seconds; five rays each)
/// The points a look is made from, meters round the camera: under an eave some are open, so the drops fade.
pub const SKY_POINTS: [Vec3; 5] = // tunables: const (sample layout: the camera and half a metre each side)
    [Vec3::ZERO, Vec3::new(0.5, 0.0, 0.0), Vec3::new(-0.5, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.0, 0.0, -0.5)];
/// How far up a roof still keeps the rain off, meters.
pub const ROOF_REACH_M: f32 = 60.0; // tunables: const (reach: over the highest hall)

/// When to look for a roof, and what was seen last. Asks for nothing while no rain could wet the lens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyCheck {
    wait: f32,
    open: f32,
}

impl Default for SkyCheck {
    fn default() -> Self {
        Self { wait: 0.0, open: 1.0 }
    }
}

impl SkyCheck {
    /// The open share this frame. `covered` (is there a roof over this offset from the camera?) is asked for every one of
    /// [`SKY_POINTS`] a few times a second, only while `wanted`; the first time at once.
    pub fn open(&mut self, wanted: bool, dt: f32, mut covered: impl FnMut(Vec3) -> bool) -> f32 {
        if !wanted {
            *self = Self::default();
            return self.open;
        }
        self.wait -= dt.max(0.0);
        if self.wait <= 0.0 {
            self.wait = SKY_EVERY_S;
            #[allow(clippy::cast_precision_loss)] // five points
            let share = SKY_POINTS.iter().filter(|p| !covered(**p)).count() as f32 / SKY_POINTS.len() as f32;
            self.open = share;
        }
        self.open
    }
}

// The drops' shape and rhythm, twins of the shader's constants (a cell is a column, `RUN_SCALE` of a drop cell).
pub const PERIOD_S: f32 = 10.0; // tunables: const (format: procedural pattern, one event per column and slot)
pub const HOLD_MIN_S: f32 = 0.6; // tunables: const (format: procedural pattern shape)
pub const HOLD_MAX_S: f32 = 3.0; // tunables: const (format: procedural pattern shape)
pub const START_S: f32 = 0.8; // tunables: const (format: procedural pattern shape, how gently a drop lets go)
pub const START_ROWS: f32 = 0.6; // tunables: const (format: procedural pattern shape, drops that run land above this share)
pub const DROP_MIN_R: f32 = 0.1; // tunables: const (format: procedural pattern shape, size set by water.lens.density)
pub const DROP_MAX_R: f32 = 0.2; // tunables: const (format: procedural pattern shape, size set by water.lens.density)
pub const LOSS: f32 = 0.6; // tunables: const (format: procedural pattern shape, share of its radius a drop leaves on one screen height)
pub const SPEED_MIN: f32 = 0.6; // tunables: const (format: procedural pattern shape)
pub const SPEED_MAX: f32 = 1.4; // tunables: const (format: procedural pattern shape)
pub const APPEAR: f32 = 0.15; // tunables: const (format: hash band over which a drop grows in as the lens gets wetter)
pub const EDGE_IN: f32 = 0.3; // tunables: const (format: width of the fade towards the clear middle)
pub const EDGE_OUT: f32 = 0.1; // tunables: const (format: width of the fade towards the rim)

/// Dave Hoskins, "Hash without Sine" (MIT), as the shader's `hash12`.
fn hash12(p: Vec2) -> f32 {
    let mut p3 = (Vec3::new(p.x, p.y, p.x) * 0.1031).fract_gl();
    p3 += p3.dot(Vec3::new(p3.y, p3.z, p3.x) + 33.33);
    ((p3.x + p3.y) * p3.z).rem_euclid(1.0)
}

/// The share of drops at `m` = how far out a place lies (0 the middle, 1 the rim of the picture).
#[must_use]
pub fn edge(m: f32, centre_clear: f32) -> f32 {
    if centre_clear <= 0.0 { 1.0 } else { smoothstep(centre_clear - EDGE_IN, centre_clear + EDGE_OUT, m) }
}

/// One column's drop at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    /// Where it landed, rows from the top.
    pub start: f32,
    /// Where it is now, rows from the top.
    pub head: f32,
    /// Its radius now, columns.
    pub radius: f32,
    /// Seconds since it let go (0: it still holds).
    pub running: f32,
    /// Its full speed, rows per s.
    pub speed: f32,
}

/// The drop of `column` at `t` seconds on a lens `rows` columns high, `wet` 0-1 there; `None`: none this time.
#[must_use]
pub fn run(column: f32, t: f32, rows: f32, wet: f32, run_speed: f32) -> Option<Run> {
    let u = t / PERIOD_S + hash12(Vec2::new(column, 19.0));
    let slot = u.floor();
    let age = (u - slot) * PERIOD_S;
    let there = ((hash12(Vec2::new(column, slot + 31.0)) - (1.0 - wet)) / APPEAR).clamp(0.0, 1.0);
    if there <= 0.0 {
        return None;
    }
    let size = hash12(Vec2::new(column, slot + 1031.0));
    let start = hash12(Vec2::new(column, slot + 2063.0)) * START_ROWS * rows;
    let hold = HOLD_MAX_S + (HOLD_MIN_S - HOLD_MAX_S) * size;
    let speed = run_speed * rows * (SPEED_MIN + (SPEED_MAX - SPEED_MIN) * size);
    let running = (age - hold).max(0.0);
    let way = speed * running * running / (running + START_S);
    let life = smoothstep(0.0, 0.15, age) * (1.0 - smoothstep(PERIOD_S - 1.0, PERIOD_S, age));
    let radius = (DROP_MIN_R + (DROP_MAX_R - DROP_MIN_R) * size) * there * life * (1.0 - LOSS * way / rows).max(0.0);
    Some(Run { start, head: start + way, radius, running, speed })
}

/// How thick the film behind a drop is at `y` rows, 0-1: 1 where the drop just was, thinning since; 0 off its way.
#[must_use]
pub fn film(run: &Run, y: f32, film_s: f32) -> f32 {
    let d = y - run.start;
    if d < 0.0 || y > run.head || run.speed <= 0.0 {
        return 0.0;
    }
    // When the drop passed here: `way` solved for its time.
    let passed = (d + (d * d + 4.0 * run.speed * START_S * d).sqrt()) / (2.0 * run.speed);
    (-(run.running - passed).max(0.0) / film_s.max(1e-3)).exp()
}
