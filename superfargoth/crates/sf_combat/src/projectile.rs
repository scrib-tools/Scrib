//! Projectiles in flight (combat-delivery.md "C8a, first slice"): one straight segment per fixed tick against the
//! characters' hurt shapes and the world, the earliest hit ends the flight.
//!
//! - **State**: [`ProjectileSet`], host state, ids from its own counter, stepped in id order. A projectile keeps its
//!   [`ProjectileSpec`] by value (a later patch never changes one in the air) and an opaque `token` of the content (what
//!   lands), so combat never depends on effects.
//! - **One end each**: every launch that enters the set leaves it through exactly one [`Ended`] with its token, whatever
//!   ends it (hit, expiry, the cap, [`ProjectileSet::clear`]), so the content can keep its payloads by token.
//! - **Characters**: the segment runs in the target's own frame (`p0` moved by the target's step), so a fast target is
//!   not tunnelled either. The distance to a capsule's axis along a line is convex, so [`entry`] finds the closest
//!   approach, then bisects for the first touch: exact at any speed, caps included.
//! - **World**: a closure of the host (a sphere cast on its probe): how far, and what stopped it ([`WorldHit`]).
//! - **What is left of it** ([`Impacts`]): the spec says it for each surface by name; this module only carries it. Whoever launched
//!   the projectile knows what the thing is and does it.
//! - An evading target is passed through and stays passed; the owner is spared for `owner_grace_s`.
//!
//! Area bursts (C8c, [`crate::area`]) start from an [`Ended`]: its `at`, `normal` and `burst_m`.

use std::collections::BTreeMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};
use sf_action::CharacterId;
use sf_coords::WorldPos;
use sf_tunables::{Def, Net, Unit, def};
use smallvec::SmallVec;

use crate::shape::{HurtShape, closest_points};

/// Gravity on a projectile of `gravity_scale` 1, m/s².
// tunables: const (physical constant)
pub(crate) const GRAVITY: f32 = 9.81;
/// Halvings of the interval an entry point lies in.
// tunables: const (numerical method: 24 halvings are finer than f32 along a tick's segment)
const BISECTIONS: usize = 24;

/// The record kind of a [`ProjectileSpec`].
pub const PROJECTILE_KIND: &str = "sf.combat.projectile";

pub const MAX_LIVE: Def<u32> = def!(count "combat.delivery.projectile.max_live" = 256)
    .range(16, 1024)
    .unit(Unit::Count)
    .help("Projectiles in the air at once; past it the oldest expires")
    .net(Net::Gameplay);

/// What becomes of a projectile where the world stops it (content data).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Impact {
    /// It is gone, as light is.
    #[default]
    Vanish,
    /// It is a thing and goes to pieces: nothing to take.
    Break,
    /// It falls where it struck.
    Drop,
    /// It stays in the surface, `depth_m` deep.
    Stick { depth_m: f32 },
    /// The surface turns it away and it falls as a loose thing ([`crate::stuck::Flung`]): `off` and `along` are the shares (0..1) of
    /// its speed into and along the surface that it keeps, `spin` how fast it tumbles, rad/s for every m/s the hit changed.
    Bounce { off: f32, along: f32, spin: f32 },
}

/// [`Impact`] by surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Impacts {
    /// On a surface that `surfaces` does not name.
    #[serde(default)]
    pub default: Impact,
    /// By the surface's name, in any case.
    #[serde(default)]
    pub surfaces: BTreeMap<String, Impact>,
    /// Share of those that would stay whole (stick, drop or bounce) that do; the others break.
    #[serde(default = "all")]
    pub keep: f32,
    /// In a body that really took it.
    #[serde(default)]
    pub body: InBody,
}

/// What stays of a projectile in the body it struck (content data): left out, nothing ([`crate::lodge`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InBody {
    /// How deep its tip goes in, m; 0: it is gone.
    pub depth_m: f32,
}

fn all() -> f32 {
    1.0
}

impl Default for Impacts {
    fn default() -> Self {
        Self { default: Impact::default(), surfaces: BTreeMap::new(), keep: all(), body: InBody::default() }
    }
}

impl Impacts {
    /// What happens on `surface`, with `roll` in 0..1 for [`Self::keep`]. Nothing stays in what moves away from under it
    /// (`on_mover`: it moves, and the host cannot carry the thing along): there it falls. Off that it bounces as off anything.
    #[must_use]
    pub fn on(&self, surface: &str, on_mover: bool, roll: f32) -> Impact {
        let named = self.surfaces.iter().find(|(name, _)| name.eq_ignore_ascii_case(surface)).map(|(_, i)| *i);
        match named.unwrap_or(self.default) {
            Impact::Drop | Impact::Stick { .. } | Impact::Bounce { .. } if roll >= self.keep => Impact::Break,
            Impact::Stick { .. } if on_mover => Impact::Drop,
            impact => impact,
        }
    }
}

/// How a projectile flies (content data).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectileSpec {
    /// Radius of the flying sphere, m.
    pub radius: f32,
    /// Launch speed at strength 0 and 1, m/s. Left out (zero): the host's own rule gives it ([`Self::own_speed_at`]).
    #[serde(default)]
    pub speed: (f32, f32),
    /// Share of gravity that pulls it down (0: flies straight).
    #[serde(default)]
    pub gravity_scale: f32,
    /// Quadratic drag, 1/m.
    #[serde(default)]
    pub drag: f32,
    /// Time in the air before it expires, s.
    pub life_s: f32,
    /// Time after the launch during which it passes through whoever launched it, s.
    pub owner_grace_s: f32,
    /// What is left of it where the world stops it. Left out: nothing.
    #[serde(default)]
    pub impact: Impacts,
}

impl ProjectileSpec {
    /// Launch speed at `strength` (0..=1), m/s.
    #[must_use]
    pub fn speed_at(&self, strength: f32) -> f32 {
        self.speed.0 + (self.speed.1 - self.speed.0) * strength.clamp(0.0, 1.0)
    }

    /// [`Self::speed_at`] when the record names a speed, `None` when it leaves it to the host.
    #[must_use]
    pub fn own_speed_at(&self, strength: f32) -> Option<f32> {
        (self.speed != (0.0, 0.0)).then(|| self.speed_at(strength))
    }
}

/// A projectile's id, from the host's counter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProjectileId(pub u32);

/// One projectile in the air.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Projectile {
    pub token: u64,
    pub owner: CharacterId,
    pub spec: ProjectileSpec,
    pub pos: WorldPos,
    /// m/s.
    pub vel: Vec3,
    /// [`Launch::burst_m`].
    pub burst_m: f32,
    pub age_s: f32,
    /// Evaded it: passed through for good.
    passed: SmallVec<[CharacterId; 2]>,
}

/// A character a projectile can hit this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub id: CharacterId,
    pub feet: WorldPos,
    /// Feet at the last tick.
    pub prev_feet: WorldPos,
    pub yaw: f32,
    pub hurt: HurtShape,
    /// In i-frames: projectiles pass through.
    pub evading: bool,
}

/// Where a flight touches the world (the host's answer).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldHit {
    /// How far the sphere got, m.
    pub distance: f32,
    /// Off the surface, unit.
    pub normal: Vec3,
    /// The host's number of the surface (`sf_controller::SurfaceId`).
    pub surface: u16,
    /// It can move: a door, a loose thing.
    pub on_mover: bool,
    /// The host's name of what it hit, if it has one; carried, not read.
    pub body: Option<u64>,
}

/// What ended a flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum End {
    Character(CharacterId),
    World,
    /// Out of `life_s`, or the oldest at the cap.
    Expired,
    /// Dropped by the host ([`ProjectileSet::clear`]: another place, a load).
    Cleared,
}

/// How a flight struck a body, in that body's own frame at the moment of touch (its feet the origin, the way it faces undone,
/// +Y up): the body has moved on before its hit is accepted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    /// The sphere's centre.
    pub at: Vec3,
    /// Flight direction, unit.
    pub dir: Vec3,
    /// How deep the projectile stays there ([`Impacts::body`]); 0: it does not.
    pub depth_m: f32,
}

/// A flight that ended this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ended {
    pub id: ProjectileId,
    pub token: u64,
    pub owner: CharacterId,
    /// The sphere's centre when it touched.
    pub at: WorldPos,
    /// Flight direction, unit.
    pub dir: Vec3,
    /// How fast it was at the touch, m/s.
    pub speed: f32,
    /// Off what ended it, unit: the world's surface, else back along the flight.
    pub normal: Vec3,
    /// How far a burst reaches around `at`, m; 0 where nothing was struck (expired, cleared).
    pub burst_m: f32,
    pub end: End,
    /// [`WorldHit::surface`]; 0 when the world did not end it.
    pub surface: u16,
    /// [`WorldHit::on_mover`].
    pub on_mover: bool,
    /// [`WorldHit::body`].
    pub body: Option<u64>,
    /// For [`End::Character`].
    pub touch: Option<Touch>,
}

/// A launch.
#[derive(Clone, Debug, PartialEq)]
pub struct Launch {
    pub token: u64,
    pub owner: CharacterId,
    pub spec: ProjectileSpec,
    pub from: WorldPos,
    /// m/s, direction included.
    pub vel: Vec3,
    /// Where it strikes, it reaches everyone within this, m (0: only the body it hits).
    pub burst_m: f32,
}

/// Every projectile in the air (host state).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectileSet {
    next: u32,
    live: BTreeMap<ProjectileId, Projectile>,
}

impl ProjectileSet {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// In id order.
    pub fn iter(&self) -> impl Iterator<Item = (ProjectileId, &Projectile)> {
        self.live.iter().map(|(id, p)| (*id, p))
    }

    /// Puts a projectile in the air; past `max_live` the oldest expire into `out`. A launch that goes nowhere (no
    /// speed, not finite) ends at once.
    pub fn launch(&mut self, l: Launch, max_live: usize, out: &mut Vec<Ended>) -> ProjectileId {
        let id = ProjectileId(self.next);
        self.next = self.next.wrapping_add(1);
        let p = Projectile { token: l.token, owner: l.owner, spec: l.spec, pos: l.from, vel: l.vel, burst_m: l.burst_m, age_s: 0.0, passed: SmallVec::new() };
        if !p.vel.is_finite() || p.vel.length_squared() <= f32::EPSILON {
            out.push(ended(id, &p, End::Expired, None));
            return id;
        }
        self.live.insert(id, p);
        while self.live.len() > max_live.max(1) {
            if let Some((id, p)) = self.live.pop_first() {
                out.push(ended(id, &p, End::Expired, None));
            }
        }
        id
    }

    /// Ends every flight without a hit.
    pub fn clear(&mut self, out: &mut Vec<Ended>) {
        out.extend(std::mem::take(&mut self.live).iter().map(|(id, p)| ended(*id, p, End::Cleared, None)));
    }

    /// One fixed tick of `dt` s. `world(from, dir, len, radius)` is where a sphere touches the world, `None` when it doesn't
    /// within `len`.
    pub fn step(&mut self, dt: f32, targets: &[Target], mut world: impl FnMut(WorldPos, Vec3, f32, f32) -> Option<WorldHit>, out: &mut Vec<Ended>) {
        self.live.retain(|id, p| {
            p.vel = pull(p.vel, GRAVITY * p.spec.gravity_scale, p.spec.drag, dt);
            let step = p.vel * dt;
            let len = step.length();
            let mut first: Option<(f32, CharacterId, Touch)> = None;
            for t in targets {
                if (t.id == p.owner && p.age_s < p.spec.owner_grace_s) || p.passed.contains(&t.id) {
                    continue;
                }
                let p1 = t.feet.delta_f32(p.pos) + step;
                let p0 = t.prev_feet.delta_f32(p.pos);
                let Some(s) = entry(&t.hurt, t.yaw, p0, p1, p.spec.radius) else { continue };
                if t.evading {
                    p.passed.push(t.id);
                } else if first.is_none_or(|(at, id, _)| s < at || (s <= at && t.id < id)) {
                    let facing = glam::Quat::from_rotation_y(-t.yaw);
                    let dir = facing * p.vel.normalize_or_zero();
                    first = Some((s, t.id, Touch { at: facing * p0.lerp(p1, s), dir, depth_m: p.spec.impact.body.depth_m }));
                }
            }
            let wall = (len > 0.0).then(|| world(p.pos, step / len, len, p.spec.radius)).flatten().map(|h| ((h.distance / len).clamp(0.0, 1.0), h));
            let hit = match (first, wall) {
                (Some((s, id, touch)), wall) if wall.is_none_or(|(w, _)| s <= w) => Some((s, End::Character(id), None, Some(touch))),
                (_, Some((w, h))) => Some((w, End::World, Some(h), None)),
                _ => None,
            };
            p.pos = p.pos.offset(step * hit.map_or(1.0, |(s, ..)| s));
            p.age_s += dt;
            let end = hit.map(|(_, e, ..)| e).or((p.age_s >= p.spec.life_s).then_some(End::Expired));
            if let Some(end) = end {
                let (world, touch) = hit.map_or((None, None), |(.., world, touch)| (world, touch));
                out.push(Ended { touch, ..ended(*id, p, end, world) });
            }
            end.is_none()
        });
    }
}

/// The velocity after one tick: `gravity` m/s² down and quadratic `drag`, then the flight moves by it ([`crate::lead`] aims with this).
pub(crate) fn pull(vel: Vec3, gravity: f32, drag: f32, dt: f32) -> Vec3 {
    vel + (Vec3::NEG_Y * gravity - vel * drag * vel.length()) * dt
}

fn ended(id: ProjectileId, p: &Projectile, end: End, world: Option<WorldHit>) -> Ended {
    let dir = p.vel.normalize_or_zero();
    let burst_m = if matches!(end, End::Character(_) | End::World) { p.burst_m } else { 0.0 };
    let normal = world.and_then(|h| h.normal.try_normalize()).unwrap_or(-dir);
    let (surface, on_mover, body) = world.map_or((0, false, None), |h| (h.surface, h.on_mover, h.body));
    Ended { id, token: p.token, owner: p.owner, at: p.pos, dir, speed: p.vel.length(), normal, burst_m, end, surface, on_mover, body, touch: None }
}

/// The share of the way from `p0` to `p1` (relative to the feet) at which a sphere of `radius` first touches `hurt`
/// facing `yaw`; 0 when it starts inside.
#[must_use]
pub fn entry(hurt: &HurtShape, yaw: f32, p0: Vec3, p1: Vec3, radius: f32) -> Option<f32> {
    let rot = glam::Quat::from_rotation_y(yaw);
    let head = rot * hurt.head;
    let body = first_touch(p0, p1, rot * hurt.bottom, rot * hurt.top, hurt.radius + radius);
    let head = first_touch(p0, p1, head, head, hurt.head_radius + radius);
    body.into_iter().chain(head).min_by(f32::total_cmp)
}

/// Where the way `p0`-`p1` first comes within `reach` of the segment `a`-`b`, as a share of it.
pub(crate) fn first_touch(p0: Vec3, p1: Vec3, a: Vec3, b: Vec3, reach: f32) -> Option<f32> {
    let gap = |s: f32| crate::shape::closest_on_segment(a, b, p0.lerp(p1, s)).distance(p0.lerp(p1, s));
    if gap(0.0) <= reach {
        return Some(0.0);
    }
    let (on_way, on_axis) = closest_points(p0, p1, a, b);
    if on_way.distance(on_axis) > reach {
        return None;
    }
    let (mut out, mut inside) = (0.0, (on_way.distance(p0) / p1.distance(p0)).min(1.0));
    for _ in 0..BISECTIONS {
        let mid = f32::midpoint(out, inside);
        if gap(mid) <= reach { inside = mid } else { out = mid }
    }
    Some(inside)
}

#[cfg(test)]
#[path = "projectile_tests.rs"]
mod tests;
