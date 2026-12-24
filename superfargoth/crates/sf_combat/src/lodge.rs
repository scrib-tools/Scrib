//! What stays in a body that took a projectile (combat-delivery.md "Stick, in a body"): which part of it, where in that part
//! the tip sits, and what a rig offers as parts. Pure; the shell hangs the thing on the joint ([`crate::stuck::over_cap`] says
//! which go when there are too many).
//!
//! - **The part** ([`lodge`]): a flight is ended by the body's coarse capsule, so the parts of the drawn body are beside or behind
//!   the point of touch. The flight goes on as a line; the first part on it takes the tip, else the one it passes nearest to.
//! - **The place**: a line that passes a part, or only grazes it, is moved sideways until it is [`OFF_AXIS`] of the radius off the
//!   middle; its angle stays. The tip goes its depth in from the surface along it, never past where the line is nearest to the
//!   part's axis: it never comes out on the other side, and it is inside at every angle.
//! - **The parts** ([`limbs`]): the rig's hurt capsules, else a capsule between each pair of skinned joints.

use glam::{Affine3A, Vec3};
use sf_tunables::{Def, Net, Source, Unit, def};

use crate::projectile::{Touch, first_touch};
use crate::shape::HurtSet;

pub const MAX_LODGED: Def<u32> = def!(count "combat.delivery.projectile.max_lodged" = 128)
    .range(0, 1024)
    .unit(Unit::Count)
    .help("Projectiles that stay in bodies at once, all bodies together; past it the oldest go")
    .source(Source::Guess)
    .net(Net::Gameplay);

pub const MAX_LODGED_PER_BODY: Def<u32> = def!(count "combat.delivery.projectile.max_lodged_per_body" = 8)
    .range(0, 64)
    .unit(Unit::Count)
    .help("Projectiles that stay in one body at once; past it the oldest go")
    .source(Source::Guess)
    .net(Net::Gameplay);

pub const OFF_AXIS: Def<f32> = def!(float "combat.delivery.projectile.lodge_off_axis" = 0.5)
    .range(0.0, 0.9)
    .unit(Unit::Ratio)
    .help("How far off the middle of a limb a projectile may sit, as a share of the limb's radius: one that would pass or graze it is moved in")
    .source(Source::Guess)
    .net(Net::Presentation);

pub const FLESH_M: Def<f32> = def!(float "combat.delivery.projectile.lodge_flesh_m" = 0.05)
    .range(0.01, 0.5)
    .unit(Unit::Meters)
    .help("How thick a limb is taken to be around its bone where a rig has no hurt shapes")
    .source(Source::Guess)
    .net(Net::Presentation);

/// A part of a body something can stay in: a capsule that moves with one joint. All of a body's are in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limb<J> {
    pub joint: J,
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
}

/// Where a projectile stays, in the frame of the limbs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lodging<J> {
    pub joint: J,
    pub tip: Vec3,
    /// The way it points: its flight, unit.
    pub dir: Vec3,
}

/// The line of a flight past one limb.
struct Pass {
    /// Along the flight from the touch: where it is nearest to the limb's axis, and where it enters the limb (there too if it does not).
    nearest: f32,
    enters: f32,
    /// From the line to the axis, across the flight.
    off: Vec3,
}

impl Pass {
    fn of<J>(limb: &Limb<J>, at: Vec3, dir: Vec3) -> Option<Self> {
        if !(limb.a.is_finite() && limb.b.is_finite() && limb.radius.is_finite() && limb.radius > 0.0) {
            return None;
        }
        let across = |v: Vec3| v - dir * v.dot(dir);
        let axis = limb.b - limb.a;
        let (from, along) = (across(limb.a - at), across(axis));
        let flat = along.length_squared();
        // Along the flight every point of the axis is equally near: the first one.
        let share = if flat > axis.length_squared() * 1e-8 { (-from.dot(along) / flat).clamp(0.0, 1.0) } else { f32::from(u8::from(axis.dot(dir) < 0.0)) };
        let nearest = (limb.a + axis * share - at).dot(dir);
        let mut pass = Self { nearest, enters: nearest, off: from + along * share };
        pass.enters = pass.entry(limb, at, dir);
        Some(pass)
    }

    /// Where the line through `at` comes into the limb.
    fn entry<J>(&self, limb: &Limb<J>, at: Vec3, dir: Vec3) -> f32 {
        // From outside, whatever the angle.
        let back = limb.a.distance(limb.b) + 3.0 * limb.radius;
        let inmost = at + dir * self.nearest;
        first_touch(inmost - dir * back, inmost, limb.a, limb.b, limb.radius).map_or(self.nearest, |s| self.nearest - back * (1.0 - s))
    }

    /// How far beside the limb's surface the line passes; 0 when it goes through.
    fn gap(&self, radius: f32) -> f32 {
        (self.off.length() - radius).max(0.0)
    }
}

/// Where the projectile of `touch` stays among `limbs`, in the touch's frame. `off_axis`: [`OFF_AXIS`]. `None`: no limb, or a
/// number that is none.
#[must_use]
pub fn lodge<J: Copy>(limbs: &[Limb<J>], touch: &Touch, off_axis: f32) -> Option<Lodging<J>> {
    let dir = touch.dir.try_normalize()?;
    if !(touch.at.is_finite() && touch.depth_m.is_finite()) {
        return None;
    }
    let (limb, pass) = limbs
        .iter()
        .filter_map(|l| Pass::of(l, touch.at, dir).map(|p| (l, p)))
        .min_by(|(l, p), (m, q)| p.gap(l.radius).total_cmp(&q.gap(m.radius)).then(p.enters.total_cmp(&q.enters)))?;
    let (off, most) = (pass.off.length(), limb.radius * off_axis.clamp(0.0, 1.0));
    let aside = if off > most { pass.off * (1.0 - most / off) } else { Vec3::ZERO };
    // Moved straight at the axis: it is nearest to it at the same place along the flight.
    let at = touch.at + aside;
    let tip = at + dir * (pass.entry(limb, at, dir) + touch.depth_m.max(0.0)).min(pass.nearest);
    tip.is_finite().then_some(Lodging { joint: limb.joint, tip, dir })
}

/// One joint of a drawn skeleton.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyJoint<J> {
    pub joint: J,
    /// In the body's frame; `None`: not known, nothing stays there.
    pub pose: Option<Affine3A>,
    /// Its place in the same list; `None`: the root.
    pub parent: Option<usize>,
    /// The body's skin hangs on it: no helper joint, no cloth.
    pub flesh: bool,
}

/// The limbs of a body as it stands: the capsules of its `hurt` set, whose joints are places in `joints` (the skeleton's order),
/// `scale` x as thick; without any, a capsule of `flesh_m` from each skinned joint to the next, and a ball where a chain ends.
/// The root is no part of the body.
#[must_use]
pub fn limbs<J: Copy>(joints: &[BodyJoint<J>], hurt: Option<&HurtSet>, scale: f32, flesh_m: f32) -> Vec<Limb<J>> {
    let of_rig: Vec<_> = hurt
        .into_iter()
        .flat_map(|set| set.limbs.iter().filter_map(|l| Some((l, joints.get(usize::from(*set.joints.get(usize::from(l.joint))?))?))))
        .filter_map(|(l, j)| j.pose.map(|p| Limb { joint: j.joint, a: p.transform_point3(l.a), b: p.transform_point3(l.b), radius: l.radius * scale }))
        .collect();
    if !of_rig.is_empty() {
        return of_rig;
    }
    let fleshy = |i: usize| joints.get(i).filter(|j| j.flesh && j.parent.is_some()).and_then(|j| j.pose).map(|p| Vec3::from(p.translation));
    // The nearest joint above that has flesh; a list is no deeper than it is long.
    let above = |i: usize| std::iter::successors(joints[i].parent, |&p| joints.get(p).and_then(|j| j.parent)).take(joints.len()).find(|&p| fleshy(p).is_some());
    let mut ends = vec![true; joints.len()];
    let mut out = Vec::new();
    for i in 0..joints.len() {
        let Some(b) = fleshy(i) else { continue };
        if let Some((p, a)) = above(i).and_then(|p| Some((p, fleshy(p)?))) {
            ends[p] = false;
            out.push(Limb { joint: joints[p].joint, a, b, radius: flesh_m });
        }
    }
    out.extend((0..joints.len()).filter(|&i| ends[i]).filter_map(|i| fleshy(i).map(|at| Limb { joint: joints[i].joint, a: at, b: at, radius: flesh_m })));
    out
}

#[cfg(test)]
#[path = "lodge_tests.rs"]
mod tests;
