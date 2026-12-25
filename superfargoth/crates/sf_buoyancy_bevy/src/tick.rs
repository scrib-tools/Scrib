//! One fixed tick of the floaters (`buoyancy.md` "The floaters system"): classify, rank by the
//! budget, then sample, compute and push. Plain code over a `PhysicsWorld` and a `WaterQuery`; the
//! plugin's system only gathers its inputs.

use std::ops::DerefMut;

use glam::Vec3;
use sf_coords::WorldPos;
use sf_physics::{BodyId, BodyKind, PhysicsWorld};
use sf_water::buoyancy::{HullDrag, PontoonInput, angular_factor, pontoon_impulse, submerged_share};
use sf_water::{WaterQuery, WaterSample};
use sf_world::WorldspaceId;

use crate::{BuoyancySettings, BuoyancyStats, FloatBody, Floater};

pub(crate) struct Cx<'a> {
    pub water: &'a dyn WaterQuery,
    pub ws: &'a WorldspaceId,
    pub settings: &'a BuoyancySettings,
    pub focus: Option<WorldPos>,
}

impl Cx<'_> {
    fn sample(&self, hull: bool, at: WorldPos) -> Option<WaterSample> {
        if hull { self.water.sample_round_hull(self.ws, at) } else { self.water.sample(self.ws, at) }
    }
}

/// A body in water, ranked by the budget.
struct Candidate {
    floater: usize,
    body: usize,
    dist2: f64,
    samples: u32,
}

/// A body whose submerged fraction rose from 0 this tick (the plugin writes it as `EnteredWater`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    /// Index into the tick's floaters.
    pub floater: usize,
    pub body: BodyId,
    /// On the surface, under the wet pontoons' volume-weighted centre.
    pub point: WorldPos,
    /// Downward speed relative to the water, m/s (before this tick's forces).
    pub speed: f32,
    /// Its own downward speed, m/s.
    pub fall: f32,
    pub mass: f32,
}

/// Buffers kept across ticks.
#[derive(Default)]
pub(crate) struct Scratch {
    /// This tick's water entries (cleared by `run`).
    pub entries: Vec<Entry>,
    candidates: Vec<Candidate>,
    points: Vec<WorldPos>,
    samples: Vec<Option<WaterSample>>,
    shares: Vec<(f32, f32)>,
    /// Ticks run so far (a body's `last` push is usable only from the tick before).
    tick: u64,
}

pub(crate) fn run<F: DerefMut<Target = Floater>>(world: &mut PhysicsWorld, cx: &Cx<'_>, floaters: &mut [F], scratch: &mut Scratch) -> BuoyancyStats {
    let mut stats = BuoyancyStats { floaters: u32::try_from(floaters.len()).unwrap_or(u32::MAX), ..BuoyancyStats::default() };
    let dt = world.params().dt();
    let g = -world.params().gravity.y;
    scratch.tick += 1;

    // 1. Bodies in water (dry ones cost a probe and are never ranked).
    scratch.entries.clear();
    scratch.candidates.clear();
    for (fi, f) in floaters.iter_mut().enumerate() {
        for (bi, b) in f.bodies.iter_mut().enumerate() {
            if let Some(dist2) = in_water(world, cx, b, &mut stats) {
                let samples = u32::try_from(b.pontoons.len()).unwrap_or(u32::MAX);
                scratch.candidates.push(Candidate { floater: fi, body: bi, dist2, samples });
            }
        }
    }

    // 2. The budget: nearest first; a frozen body wakes only below the hysteresis line.
    scratch.candidates.sort_by(|a, b| a.dist2.total_cmp(&b.dist2));
    let budget = cx.settings.pontoons_max;
    #[allow(clippy::cast_precision_loss)]
    let wake_line = budget as f32 * (1.0 - cx.settings.budget_hysteresis.clamp(0.0, 1.0));
    let mut used = 0_u32;
    let candidates = std::mem::take(&mut scratch.candidates);
    for c in &candidates {
        let b = &mut floaters[c.floater].bodies[c.body];
        #[allow(clippy::cast_precision_loss)]
        let fits = used.saturating_add(c.samples) <= budget && (!b.frozen || used as f32 <= wake_line);
        stats.in_water += 1;
        if !fits {
            if world.is_sleeping(b.id) == Some(false) {
                world.put_to_sleep(b.id);
            }
            b.frozen = true;
            stats.frozen += 1;
            continue;
        }
        used += c.samples;
        if b.frozen {
            b.frozen = false;
            world.wake(b.id);
        }
        stats.active += 1;
        let was_wet = b.wet;
        let id = b.id;
        if let Some(Wet { point, speed, fall, mass }) = float(world, cx, b, dt, g, scratch, &mut stats).filter(|_| !was_wet) {
            scratch.entries.push(Entry { floater: c.floater, body: id, point, speed, fall, mass });
        }
    }
    scratch.candidates = candidates;
    stats
}

/// Whether `b` is in water this tick and its squared distance to the focus. `None` for bodies that
/// are gone, not dynamic (held), asleep and never floated (placed items stay where authored), or
/// dry (a probe at the centre of mass more than its bounding radius above the surface).
fn in_water(world: &PhysicsWorld, cx: &Cx<'_>, b: &mut FloatBody, stats: &mut BuoyancyStats) -> Option<f64> {
    if !matches!(world.kind(b.id), Some(BodyKind::Dynamic { .. })) || b.pontoons.is_empty() {
        b.wet = false;
        return None;
    }
    if world.is_sleeping(b.id)? && !b.floated && !b.frozen {
        return None;
    }
    let pose = world.pose(b.id)?;
    let (com, radius) = world.mass_center(b.id)?;
    let centre = pose.pos.offset(pose.rotation * com);
    if !(b.wet || b.frozen) {
        stats.probes += 1;
        let near = cx.sample(b.hull, centre).is_some_and(|s| s.height - centre.to_f64().y >= -f64::from(radius));
        if !near {
            return None;
        }
    }
    Some(cx.focus.map_or(0.0, |f| f.delta(centre).length_squared()))
}

/// Where a body touches the water, its downward speed against it and its own, m/s, and its mass, kg.
struct Wet {
    point: WorldPos,
    speed: f32,
    fall: f32,
    mass: f32,
}

/// Samples `b`'s pontoons, keeps it awake while the water moves, and pushes it if awake. `Some` when some
/// pontoon was submerged this tick (the caller keeps the ones that were dry the tick before).
fn float(world: &mut PhysicsWorld, cx: &Cx<'_>, b: &mut FloatBody, dt: f32, g: f32, scratch: &mut Scratch, stats: &mut BuoyancyStats) -> Option<Wet> {
    let (Some(pose), Some((com, _)), Some((lin, spin)), Some(mass)) = (world.pose(b.id), world.mass_center(b.id), world.velocity(b.id), world.mass(b.id)) else {
        return None;
    };
    scratch.points.clear();
    scratch.points.extend(b.pontoons.iter().map(|p| pose.pos.offset(pose.rotation * p.center)));
    scratch.samples.clear();
    scratch.samples.resize(b.pontoons.len(), None);
    if b.hull {
        for (at, sample) in scratch.points.iter().zip(&mut scratch.samples) {
            *sample = cx.sample(true, *at);
        }
    } else {
        cx.water.sample_many(cx.ws, &scratch.points, &mut scratch.samples);
    }
    stats.samples += u32::try_from(b.pontoons.len()).unwrap_or(u32::MAX);

    // The velocity it moved at over the last step. Rapier integrates gravity in substeps, so a body
    // these pre-step pushes hold at rest ends each step with ~g dt / 2 of downward velocity it never
    // moved at; drag on that phantom sink speed held a 1050 kg/m3 corpse at the surface (BY-7b).
    // The gap is at most one step of gravity; a larger one (teleport, contact pop) keeps `lin`.
    let world_com = pose.pos.offset(pose.rotation * com);
    let moved = b.last.filter(|(t, _)| *t + 1 == scratch.tick).map(|(_, c)| c.delta_f32(world_com) / dt);
    let lin = moved.filter(|m| (lin - *m).length() <= g * dt).unwrap_or(lin);

    // Sleep rule: wake (and so restart rapier's sleep timer) while the water moves.
    let moving = scratch.samples.iter().flatten().any(|s| s.velocity.length() > cx.settings.wake_water_speed_mps);
    b.hold = if moving { cx.settings.wake_hold_s } else { (b.hold - dt).max(0.0) };
    // A slow sinker (just denser than water) moves under rapier's sleep threshold: keep it awake.
    let sinking = -lin.y > cx.settings.wake_sink_speed_mps;
    if b.floated && (moving || b.hold > 0.0 || sinking) {
        world.wake(b.id);
    }
    if world.is_sleeping(b.id) != Some(false) {
        return None;
    }
    b.last = Some((scratch.tick, world_com));

    let volume: f32 = b.pontoons.iter().map(|p| p.volume).sum();
    if volume <= 0.0 || mass <= 0.0 {
        return None;
    }
    let density = b.density.unwrap_or(mass / volume);
    let hull = b.glide.and_then(|(ahead, across)| {
        let toward = (pose.rotation * Vec3::NEG_Z).with_y(0.0).try_normalize()?;
        Some(HullDrag { toward, ahead, across })
    });
    scratch.shares.clear();
    let (mut wet, mut pushed) = (false, false);
    // The wet pontoons' volume-weighted centre (offset from the COM), surface height and water vy.
    let (mut wet_volume, mut wet_arm, mut wet_height, mut wet_vy) = (0.0_f32, Vec3::ZERO, 0.0_f64, 0.0_f32);
    for ((p, at), sample) in b.pontoons.iter().zip(&scratch.points).zip(&scratch.samples) {
        let Some(sample) = sample else {
            scratch.shares.push((p.volume, 0.0));
            continue;
        };
        #[allow(clippy::cast_possible_truncation)]
        let depth = (sample.height - at.to_f64().y) as f32;
        let arm: Vec3 = world_com.delta_f32(*at);
        let v_rel = lin + spin.cross(arm) - sample.velocity;
        let input = PontoonInput { volume: p.volume, radius: p.radius, mass: mass * p.volume / volume, body_density: density, depth, v_rel, hull };
        let out = pontoon_impulse(&cx.settings.maths, &input, g, dt);
        scratch.shares.push((p.volume, out.fraction));
        if out.fraction > 0.0 {
            wet = true;
            wet_volume += p.volume;
            wet_arm += arm * p.volume;
            wet_height += sample.height * f64::from(p.volume);
            wet_vy += sample.velocity.y * p.volume;
            if world.push_at(b.id, out.impulse, *at) {
                pushed = true;
                stats.pushes += 1;
            }
        }
    }
    b.wet = wet;
    b.floated |= pushed;
    let share = submerged_share(scratch.shares.iter().copied());
    if share > 0.0 {
        world.damp_angular(b.id, angular_factor(&cx.settings.maths, share, dt));
    }
    if !wet || wet_volume <= 0.0 {
        return None;
    }
    let centre = world_com.offset(wet_arm / wet_volume);
    #[allow(clippy::cast_possible_truncation)]
    let up = (wet_height / f64::from(wet_volume) - centre.to_f64().y) as f32;
    // The real mass when the host gave a density (simulated masses are clamped).
    let real_mass = b.density.map_or(mass, |d| d * volume);
    Some(Wet { point: centre.offset(Vec3::Y * up), speed: (wet_vy / wet_volume - lin.y).max(0.0), fall: (-lin.y).max(0.0), mass: real_mass })
}
