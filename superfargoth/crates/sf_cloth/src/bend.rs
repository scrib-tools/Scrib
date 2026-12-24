//! CPU twin of `shaders/sf_cloth.wesl`: the same operations in the same order (`tests/wgsl_twin.rs`). How the shape comes about, and
//! where its laws are from, stands in the shader's header.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use crate::ClothParams;

const DOWN: Vec3 = Vec3::NEG_Y;
/// Steps of the sum along a thread, two samples in each (Gauss-Legendre).
const STEPS: u16 = 8; // tunables: const (precision of a sum)
const GAUSS: f32 = 0.211_324_87; // tunables: const (maths: 1/2 - 1/sqrt(12))
/// Step of the differences the normal is made of, in cloth space.
const NORMAL_STEP: f32 = 0.01; // tunables: const (precision of a difference)

/// How a cloth would hang as a flat sheet (WGSL `ClothFrame`): unit axes in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClothFrame {
    /// Along its width, `u`.
    pub across: Vec3,
    /// Along its drop, `v`.
    pub down: Vec3,
    /// Out of its front: `down × across`.
    pub normal: Vec3,
}

impl ClothFrame {
    /// Upright, its front towards the level direction at `yaw` radians around +Y from +Z.
    #[must_use]
    pub fn upright(yaw: f32) -> Self {
        let (sin, cos) = yaw.sin_cos();
        Self { across: Vec3::new(cos, 0.0, -sin), down: DOWN, normal: Vec3::new(sin, 0.0, cos) }
    }
}

/// The air a cloth is in (WGSL `ClothAir`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClothAir {
    /// The wind where it hangs, now (m/s, world).
    pub wind: Vec3,
    /// 1 = as in life, 0 = still, hanging.
    pub strength: f32,
    /// Seconds; may start again at 0 every [`crate::TIME_WRAP_S`].
    pub time_s: f32,
    /// 0-1: puts two cloths out of step.
    pub seed: f32,
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a * (1.0 - t) + b * t
}

fn balance(load: f32) -> f32 {
    2.0 * load / (1.0 + (1.0 + 4.0 * load * load).sqrt())
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn weight_left(p: &ClothParams, wind: Vec3, speed: f32) -> f32 {
    let up = p.force.x * speed * wind.y;
    if up > 0.0 { 1.0 / (1.0 + up) } else { 1.0 - up }
}

fn shares(p: &ClothParams, speed: f32) -> Vec3 {
    let middling = smooth(p.bands.x, p.bands.y, speed);
    let strong = smooth(p.bands.y, p.bands.z, speed);
    Vec3::new(1.0 - middling, middling * (1.0 - strong), strong)
}

/// Where the three waves are now, in turns.
pub(crate) fn phases(p: &ClothParams, air: &ClothAir) -> Vec3 {
    let fract = |x: f32| x - x.floor();
    Vec3::new(
        air.seed - fract(p.hertz.x * air.time_s),
        air.seed * 5.0 + 0.37 - fract(p.hertz.y * air.time_s),
        air.seed * 11.0 + 0.71 - fract(p.hertz.z * air.time_s),
    )
}

fn sines(p: &ClothParams, phases: Vec3, way: f32) -> Vec3 {
    ((p.waves.truncate() * way + phases) * TAU).map(f32::sin)
}

fn wave_angle(p: &ClothParams, shares: Vec3, phases: Vec3, x: f32, y: f32) -> f32 {
    let grown = x * (2.0 - x);
    p.waves.w * grown * shares.dot(sines(p, phases, x * p.crest.x + y * p.crest.y))
}

/// How far each of the three waves turns the cloth in this air where it is grown (rad); what the near simulation is shaken with.
pub(crate) fn wave_turns(p: &ClothParams, air: &ClothAir) -> Vec3 {
    let wind = air.wind * air.strength;
    let speed = wind.length();
    let load = p.force.x * speed / weight_left(p, wind, speed);
    let lift = if p.size.z < 0.5 {
        let push = load * Vec2::new(wind.x, wind.z).length();
        push / (1.0 + push * push).sqrt()
    } else if p.size.z < 1.5 {
        balance(load * speed)
    } else {
        balance(p.force.x * speed * speed) * p.force.w
    };
    shares(p, speed) * (lift * p.waves.w)
}

/// How far along the waves a place of the cloth is (as a share of the length they are counted on), and how much of a wave is grown there.
pub(crate) fn wave_way(p: &ClothParams, uv: Vec2) -> (f32, f32) {
    if p.size.z > 1.5 {
        return (uv.x * p.crest.x + uv.y * p.crest.y, 1.0);
    }
    let (x, y) = if p.size.z < 0.5 { (mix(uv.x, 1.0 - uv.x, p.size.w), uv.y) } else { (uv.y, uv.x) };
    (x * p.crest.x + y * p.crest.y, x * (2.0 - x))
}

fn carried(side: Vec3, lean: Vec3) -> Vec3 {
    side - (DOWN + lean) * (side.dot(lean) / (1.0 + DOWN.dot(lean)))
}

fn level(v: Vec3, instead: Vec3) -> Vec3 {
    let level = Vec3::new(v.x, 0.0, v.z);
    let size = level.length();
    if size < 1e-3 { instead } else { level / size }
}

/// The samples of a sum along a thread up to `step * STEPS`.
fn samples(step: f32) -> impl Iterator<Item = f32> {
    (0..2 * STEPS).map(move |i| {
        let within = mix(GAUSS, 1.0 - GAUSS, f32::from(i % 2));
        (f32::from(i / 2) + within) * step
    })
}

fn from_side(p: &ClothParams, uv: Vec2, frame: &ClothFrame, air: &ClothAir) -> Vec3 {
    let wind = air.wind * air.strength;
    let speed = wind.length();
    let level_wind = Vec3::new(wind.x, 0.0, wind.z);
    let push = level_wind * (p.force.x * speed / weight_left(p, wind, speed));
    let flat = 1.0 / (1.0 + push.dot(push)).sqrt();
    let lean = (DOWN + push) * flat;
    let lift = push.length() * flat;
    let level_speed = level_wind.length().max(1e-6);
    let wave_side = Vec3::new(level_wind.z, 0.0, -level_wind.x) / level_speed;
    let outward = mix(1.0, -1.0, p.size.w);
    let front = level(frame.normal, Vec3::X);
    let out = Vec3::new(front.z, 0.0, -front.x) * outward;
    let fold_out = carried(out, lean);
    let fold_front = carried(front, lean);
    let fold = p.force.y * (1.0 - lift) * (1.0 - lift);
    let shares = shares(p, speed) * lift;
    let phases = phases(p, air);

    let x = mix(uv.x, 1.0 - uv.x, p.size.w);
    let step = x / f32::from(STEPS);
    let mut sum = Vec3::ZERO;
    for at in samples(step) {
        let turn = p.bands.w * ((p.hertz.w * at + air.seed * 3.0) * TAU).sin();
        let wave = wave_angle(p, shares, phases, at, uv.y).sin();
        let aside = (fold_out * turn.cos() + fold_front * turn.sin()) * fold + wave_side * wave;
        sum += lean * (1.0 - aside.dot(aside)).max(0.0).sqrt() + aside;
    }
    let held = frame.across * (p.size.w * p.size.x) + frame.down * (uv.y * p.size.y);
    held + sum * (0.5 * step * p.size.x)
}

fn from_top(p: &ClothParams, uv: Vec2, frame: &ClothFrame, air: &ClothAir) -> Vec3 {
    let wind = air.wind * air.strength;
    let speed = wind.length();
    let weight = weight_left(p, wind, speed);
    let front = level(DOWN.cross(frame.across), level(frame.normal, Vec3::Z));
    let through = wind.dot(front);
    let swing = balance(p.force.x * through * through.abs() / weight);
    let hang = (1.0 - swing * swing).max(0.0).sqrt();
    let shares = shares(p, speed) * balance(p.force.x * speed * speed / weight);
    let phases = phases(p, air);
    let along = p.crest.w * p.force.x * speed / weight;
    let pull = Vec2::new((hang + along * through * swing).max(1e-6), along * wind.dot(frame.across));
    let slope = pull / pull.length();

    let step = uv.y / f32::from(STEPS);
    let mut sum = Vec3::ZERO;
    for at in samples(step) {
        let wave = wave_angle(p, shares, phases, at, uv.x);
        let down = DOWN * (hang * wave.cos() - swing * wave.sin()) + front * (swing * wave.cos() + hang * wave.sin());
        sum += down * slope.x + frame.across * slope.y;
    }
    frame.across * (uv.x * p.size.x) + sum * (0.5 * step * p.size.y)
}

/// How far a tight cloth's hold leaves it free at a point: 0 at what holds it. Not yet scaled to 1 at most.
pub(crate) fn held_back(p: &ClothParams, uv: Vec2) -> f32 {
    let left = mix(1.0, uv.x * mix(2.0 - uv.x, 1.0, p.edges.y), p.edges.x);
    let right = mix(1.0, (1.0 - uv.x) * mix(1.0 + uv.x, 1.0, p.edges.x), p.edges.y);
    let top = mix(1.0, uv.y * mix(2.0 - uv.y, 1.0, p.edges.w), p.edges.z);
    let bottom = mix(1.0, (1.0 - uv.y) * mix(1.0 + uv.y, 1.0, p.edges.z), p.edges.w);
    let mut free = left * right * top * bottom;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a small count")]
    for i in 0..p.tight.x as usize {
        let pair = p.points[i / 2];
        let held = if i % 2 == 0 { Vec2::new(pair.x, pair.y) } else { Vec2::new(pair.z, pair.w) };
        let away = (uv - held) * Vec2::new(p.size.x, p.size.y);
        let d2 = away.dot(away);
        free *= d2 / (d2 + p.tight.z);
    }
    free
}

fn tight(p: &ClothParams, uv: Vec2, frame: &ClothFrame, air: &ClothAir) -> Vec3 {
    let wind = air.wind * air.strength;
    let speed = wind.length();
    let through = wind.dot(frame.normal);
    let load = p.force.x * through * through.abs() + DOWN.dot(frame.normal);
    let sines = sines(p, phases(p, air), uv.x * p.crest.x + uv.y * p.crest.y);
    let heights = p.waves.w * p.force.w * p.crest.z / (p.waves.truncate() * TAU);
    let shiver = balance(p.force.x * speed * speed) * (shares(p, speed) * heights).dot(sines);
    let out = (p.force.z * balance(load) + shiver) * held_back(p, uv) * p.tight.y;
    frame.across * (uv.x * p.size.x) + frame.down * (uv.y * p.size.y) + frame.normal * out
}

/// Where the sheet is at `uv`: metres from where its corner (0, 0) hangs, world axes (WGSL `cloth_bend`).
#[must_use]
pub fn bend(params: &ClothParams, uv: Vec2, frame: &ClothFrame, air: &ClothAir) -> Vec3 {
    if params.size.z < 0.5 {
        from_side(params, uv, frame, air)
    } else if params.size.z < 1.5 {
        from_top(params, uv, frame, air)
    } else {
        tight(params, uv, frame, air)
    }
}

/// [`bend()`] at a vertex' cloth coordinates `(u, v, metres off the sheet towards its front)`, and the sheet's normal there (WGSL
/// `cloth_surface`).
#[must_use]
pub fn surface(params: &ClothParams, at: Vec3, frame: &ClothFrame, air: &ClothAir) -> (Vec3, Vec3) {
    let uv = at.truncate();
    let here = bend(params, uv, frame, air);
    let across = bend(params, uv + Vec2::new(NORMAL_STEP, 0.0), frame, air) - here;
    let down = bend(params, uv + Vec2::new(0.0, NORMAL_STEP), frame, air) - here;
    let up = down.cross(across);
    let size = up.length();
    let normal = if size > 1e-12 { up / size } else { frame.normal };
    (here + normal * at.z, normal)
}
