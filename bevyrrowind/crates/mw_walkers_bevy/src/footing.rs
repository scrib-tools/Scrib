//! Where a walker's body can stand beside a slot: the spec's `EndPoseFree` capsule test for NPCs (superfargoth
//! `interaction.md` "Using a slot", 1 and 4). [`crate::slot_use`] asks it before it sends a body to an entrance and before
//! it puts one down at an exit.
//!
//! **Canonical technique:** UE Smart Objects validate a slot's entrance by navigation *and* by the user's capsule, for
//! the way out as for the way in; an entrance something stands in is not used.
//!
//! The navmesh alone cannot tell here. It is baked with the furniture where the content placed it: round a chair drawn out
//! from its table there is none, and the nearest of it (metres away) says nothing about the point itself. A body put
//! into a table stays there: the mover keeps what stands clear out of things, it does not free what starts inside one.
//!
//! - **Free** ([`Footing::free`]): the capsule the mover sweeps (above its step, its skin round it) overlaps nothing, and
//!   there is a floor within a step (the collision's, else the navmesh's).
//! - **Beside** ([`Footing::beside`]): the entrance itself, else the free place nearest to it that is no farther from the
//!   slot than the entrance is, with nothing between (never the far side of a wall or of the table), and from
//!   which there is a way on, when one is wanted (the stand spot the piece is pushed from).
//! - **The last steps** are walked on checked points, not on the corridor, when the place is off the navmesh or the piece is
//!   out: the corridor then goes to a place of the navmesh round the slot ([`ring`]) with a clear way on.

use bevy_math::{Quat, Vec3};
use sf_controller::{GroundProbe, MoverParams, ProbeQuery};
use sf_coords::WorldPos;
use sf_physics::{BodyId, PhysicsWorld};
use sf_physics_bevy::{GROUND_LAYERS, Physics};


/// The search's spacing, m.
// tunables: const (resolution of a search: finer finds the same place some centimetres nearer)
const GRID_M: f32 = 0.1;
/// The places looked at round a slot for one to go in from ([`ring`]).
// tunables: const (resolution of a search: every 22.5 degrees)
const RING: u8 = 16;
/// Two points nearer than this are one, m.
const SAME_EPS: f32 = 1e-3;

/// The walker's world and body for the tests (module docs). No physics: every place is free.
pub(crate) struct Footing<'a, F> {
    physics: Option<&'a Physics>,
    world: Option<&'a PhysicsWorld>,
    body: MoverParams,
    /// Whether the navmesh has a floor there.
    floor: F,
}

impl<'a, F: Fn(Vec3) -> bool> Footing<'a, F> {
    pub(crate) fn new(physics: Option<&'a Physics>, world: Option<&'a PhysicsWorld>, body: &MoverParams, floor: F) -> Self {
        Self { physics, world, body: *body, floor }
    }

    /// Whether the body can stand at `feet`.
    pub(crate) fn free(&self, feet: Vec3) -> bool {
        let Some(w) = self.world else { return true };
        let skin = MoverParams { radius: self.body.radius + self.body.skin, ..self.body };
        stands_free(w, feet, &skin, None) && ((self.floor)(feet) || self.ground(feet))
    }

    /// A walkable ground within a step of `feet`.
    fn ground(&self, feet: Vec3) -> bool {
        let m = &self.body;
        let q = ProbeQuery::down(WorldPos::from_f64((feet + Vec3::Y * m.step_up).as_dvec3()), m.step_up + m.step_down);
        self.physics.and_then(|p| p.probe_one(q)).is_some_and(|h| h.walkable(m.min_normal_y()))
    }

    /// Whether the body walks straight from `from` to `to` and can stand there, swept from either end (a body against its
    /// piece is stopped by it at once the one way, at the end of it the other).
    pub(crate) fn walks(&self, from: Vec3, to: Vec3) -> bool {
        let Some(w) = self.world else { return true };
        let to = to.with_y(from.y);
        let sweep = |a: Vec3, b: Vec3| swept(w, WorldPos::from_f64(a.as_dvec3()), b, &self.body, None).distance(b) <= self.body.skin + SAME_EPS;
        sweep(from, to) || sweep(to, from)
    }

    /// Nothing but `piece` between the two, at the height of the body's middle above its step (over a table, not through
    /// a wall).
    fn open(&self, from: Vec3, to: Vec3, piece: Option<BodyId>) -> bool {
        let (Some(w), off) = (self.world, to - from) else { return true };
        let up = Vec3::Y * (self.body.step_up + self.body.height) / 2.0;
        let probe = w.probe(GROUND_LAYERS);
        let probe = piece.map_or(probe, |b| probe.excluding(b));
        off.try_normalize().is_none_or(|dir| probe.cast(&ProbeQuery::ray(WorldPos::from_f64((from + up).as_dvec3()), dir, off.length())).is_none())
    }

    /// Where to stand for the entrance at `approach` of the slot at `seat` on `piece` (module docs); `None`: nowhere. `way`:
    /// whether the body gets on from a place; a place with no way on is the last choice.
    pub(crate) fn beside(&self, seat: Vec3, approach: Vec3, piece: Option<BodyId>, way: impl Fn(Vec3) -> bool) -> Option<Vec3> {
        let mut dead_end = None;
        for p in around(seat, approach) {
            if !(self.free(p) && self.open(seat.with_y(approach.y), p, piece)) {
                continue;
            }
            if way(p) {
                return Some(p);
            }
            dead_end = dead_end.or(Some(p));
        }
        dead_end
    }
}

/// The places round `seat`, `by` farther from it than `place` is, the nearest to `feet` first.
pub(crate) fn ring(seat: Vec3, place: Vec3, by: f32, feet: Vec3) -> Vec<Vec3> {
    let out = (place - seat).with_y(0.0);
    let arm = out.normalize_or(Vec3::Z) * (out.length() + by);
    let turn = std::f32::consts::TAU / f32::from(RING);
    let mut places: Vec<Vec3> = (0..RING).map(|i| seat.with_y(place.y) + Quat::from_rotation_y(turn * f32::from(i)) * arm).collect();
    places.sort_by(|a, b| a.distance_squared(feet).total_cmp(&b.distance_squared(feet)));
    places
}

/// `approach`, then the places at its height no farther from `seat` than it is, the nearest to it first.
fn around(seat: Vec3, approach: Vec3) -> Vec<Vec3> {
    let out = (approach - seat).with_y(0.0);
    let (ahead, most) = (out.normalize_or_zero(), out.length());
    let aside = Vec3::Y.cross(ahead);
    #[allow(clippy::cast_possible_truncation, reason = "a few tens of cells")]
    let n = (most / GRID_M).ceil() as i16;
    // From the entrance back, so that straight back from it is on the grid.
    let cells = (0..=2 * n).flat_map(|z| (-n..=n).map(move |x| (f32::from(x) * GRID_M, f32::from(z) * GRID_M)));
    let mut places: Vec<(f32, Vec3)> = cells
        .filter(|(x, z)| x.hypot(most - z) <= most + SAME_EPS)
        .map(|(x, z)| (x.hypot(z), approach + aside * x - ahead * z))
        .collect();
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    places.into_iter().map(|(_, p)| p).collect()
}

/// The feet a body of capsule `m` at `at` reaches moving straight toward `want` (horizontally): as far as its capsule
/// sweeps clear above its step (the static world, terrain and props; `exclude`: the prop itself). The link's
/// `stand` and the errand's approach (`npc_hold::stand_feet`) share it.
pub(crate) fn swept(w: &PhysicsWorld, at: WorldPos, want: Vec3, m: &MoverParams, exclude: Option<BodyId>) -> Vec3 {
    let feet = at.to_f64().as_vec3();
    let off = (want - feet).with_y(0.0);
    let lift = m.step_up + m.skin;
    let half = ((m.height - lift) / 2.0 - m.radius).max(0.0);
    let free = match off.try_normalize() {
        Some(dir) => {
            let origin = at.offset(Vec3::Y * (lift + half + m.radius));
            let q = ProbeQuery::capsule(origin, dir, off.length(), m.radius, half);
            probe_without(w, exclude).cast(&q).map_or(off.length(), |(_, hit)| (hit.distance - m.skin).max(0.0))
        }
        None => 0.0,
    };
    feet + off.normalize_or_zero() * free
}

/// What a mover's casts see, without `exclude`.
fn probe_without(w: &PhysicsWorld, exclude: Option<BodyId>) -> sf_physics::PhysicsProbe<'_> {
    let probe = w.probe(GROUND_LAYERS);
    exclude.map_or(probe, |b| probe.excluding(b))
}

/// Whether the capsule of `m` stands free at `feet` above its step.
pub(crate) fn stands_free(w: &PhysicsWorld, feet: Vec3, m: &MoverParams, exclude: Option<BodyId>) -> bool {
    let lift = m.step_up + m.skin;
    let half = ((m.height - lift) / 2.0 - m.radius).max(0.0);
    let centre = WorldPos::ORIGIN.offset(feet + Vec3::Y * (lift + half + m.radius));
    !probe_without(w, exclude).capsule_overlaps(centre, m.radius, half)
}
