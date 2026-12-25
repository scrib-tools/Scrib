//! Hit and hurt volumes (combat.md "Hit and hurt volumes"): the weapon is a segment and radius in
//! socket space, carried by the baked socket track; the hurt shape is a capsule from the mover's
//! capsule (radius x0.8) plus a head sphere. Sweeps test the weapon at [`SWEEP_STEPS`] sub-steps or
//! more between two ticks, as many as keep each blade end within its radius of the last sub-step,
//! then refined around the closest one (BG-124), segment against capsule axis.

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Fewest sub-steps per tick a weapon sweep tests (ends included); a fast blade gets more
/// ([`sweep_steps`]).
// tunables: const (numerical method: the sweep's floor; its precision is the blade radius, `sweep_steps`)
pub const SWEEP_STEPS: usize = 5;
/// Most sub-steps per tick a weapon sweep tests (a teleported or hitched blade stops here).
// tunables: const (capacity: bounds the sweep's work per row and tick, never reached by a swing)
pub const SWEEP_STEPS_CAPACITY: usize = 64;
/// Ternary-search iterations a sweep spends around a defender's closest sub-step when none touched
/// (each keeps 2/3 of the interval: 12 leave 0.8% of two sub-steps).
// tunables: const (numerical method: the refinement's precision, a fixed fraction of a sub-step)
pub const SWEEP_REFINE: usize = 12;

/// Sub-steps (ends included) for a blade whose end points travel `path` m over the tick (the
/// longer of the two ends' paths): enough that neither end moves more than the blade's `radius`
/// between two sub-steps, so a swept capsule leaves no gap a hurt shape could pass through.
/// [`SWEEP_STEPS`] at least, [`SWEEP_STEPS_CAPACITY`] at most.
#[must_use]
pub fn sweep_steps(path: f32, radius: f32) -> usize {
    if !(path.is_finite() && radius > 0.0) {
        return if path.is_finite() { SWEEP_STEPS } else { SWEEP_STEPS_CAPACITY };
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    let gaps = (path / radius).ceil().min(SWEEP_STEPS_CAPACITY as f32) as usize;
    (gaps + 1).clamp(SWEEP_STEPS, SWEEP_STEPS_CAPACITY)
}

/// Where `f` is least over `[s0, s1]`, assuming one minimum there: [`SWEEP_REFINE`] ternary-search
/// steps (the sweep's refinement around a defender's closest sub-step, BG-124).
pub fn refine_min(f: impl Fn(f32) -> f32, mut s0: f32, mut s1: f32) -> f32 {
    for _ in 0..SWEEP_REFINE {
        let (m0, m1) = (s0 + (s1 - s0) / 3.0, s1 - (s1 - s0) / 3.0);
        if f(m0) < f(m1) {
            s1 = m1;
        } else {
            s0 = m0;
        }
    }
    f32::midpoint(s0, s1)
}

/// The weapon's blade: a segment `a`-`b` in socket space, m, swept with `radius`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeaponShape {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
}

impl WeaponShape {
    /// This blade refitted to a held item (BG-136): `points` are the item model's vertices in the
    /// socket's frame (the content reads them from its mesh at load); the blade keeps its near end,
    /// axis and radius and ends where the swept sphere's far side meets the farthest vertex along
    /// the axis, so a short sword's hits stop at its tip and a greatsword's reach its own.
    /// `None`: no vertex reaches past the near end by more than two radii (a fist, a dagger's
    /// handle: keep the sheet's blade).
    #[must_use]
    pub fn fit(&self, points: impl IntoIterator<Item = Vec3>) -> Option<Self> {
        let axis = (self.b - self.a).normalize_or_zero();
        if axis == Vec3::ZERO {
            return None;
        }
        let near = self.a.dot(axis);
        let tip = points.into_iter().filter(|p| p.is_finite()).map(|p| p.dot(axis)).fold(f32::NEG_INFINITY, f32::max);
        let len = tip - self.radius - near;
        (len > self.radius).then(|| Self { b: self.a + axis * len, ..*self })
    }

    /// The blade's far end plus its radius along the blade: how far from the socket it reaches, m.
    #[must_use]
    pub fn tip(&self) -> f32 {
        self.b.length() + self.radius
    }
}

/// A character's hurt volume, in its root frame (feet at the origin, +Y up).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HurtShape {
    /// Body capsule axis, bottom and top (sphere centres).
    pub bottom: Vec3,
    pub top: Vec3,
    pub radius: f32,
    pub head: Vec3,
    pub head_radius: f32,
    /// How much larger the body is than its rig: a rig's limbs ([`HurtSet`]) grow by it about the feet. The capsule above is
    /// the body's own size already.
    pub rig_scale: f32,
}

impl HurtShape {
    /// Body radius as a share of the mover capsule's (hit and hurt sizes are tuned as a pair).
    pub const RADIUS_SCALE: f32 = 0.8;
    pub const HEAD_RADIUS: f32 = 0.12;
    /// Head centre height as a share of the character height.
    pub const HEAD_HEIGHT: f32 = 0.93;

    /// From the mover capsule (`radius`, total `height`, feet at 0).
    pub fn from_capsule(radius: f32, height: f32) -> Self {
        let r = radius * Self::RADIUS_SCALE;
        Self {
            bottom: Vec3::new(0.0, r, 0.0),
            top: Vec3::new(0.0, (height - r).max(r), 0.0),
            radius: r,
            head: Vec3::new(0.0, height * Self::HEAD_HEIGHT, 0.0),
            head_radius: Self::HEAD_RADIUS,
            rig_scale: 1.0,
        }
    }

    /// The surface gap from the blade `p`-`q` (world, swept by `blade_radius`) to this shape placed
    /// at `pos` facing `yaw`, m (<= 0: they touch, as [`Self::touch`] finds).
    #[must_use]
    pub fn gap(&self, pos: Vec3, yaw: f32, p: Vec3, q: Vec3, blade_radius: f32) -> f32 {
        let rot = Quat::from_rotation_y(yaw);
        let body = segment_distance(p, q, pos + rot * self.bottom, pos + rot * self.top) - blade_radius - self.radius;
        let h = pos + rot * self.head;
        let head = closest_on_segment(p, q, h).distance(h) - blade_radius - self.head_radius;
        body.min(head)
    }

    /// The middle of the body capsule's axis, placed at `pos` facing `yaw`.
    #[must_use]
    pub fn core(&self, pos: Vec3, yaw: f32) -> Vec3 {
        pos + Quat::from_rotation_y(yaw) * self.bottom.midpoint(self.top)
    }

    /// Where the blade `p`-`q` (world, swept by `blade_radius`) first touches this shape placed at
    /// `pos` facing `yaw`: the contact point, or `None`.
    pub fn touch(&self, pos: Vec3, yaw: f32, p: Vec3, q: Vec3, blade_radius: f32) -> Option<Vec3> {
        let rot = Quat::from_rotation_y(yaw);
        let (a, b) = (pos + rot * self.bottom, pos + rot * self.top);
        let (on_blade, on_body) = closest_points(p, q, a, b);
        if on_blade.distance(on_body) <= blade_radius + self.radius {
            return Some(on_body + (on_blade - on_body).normalize_or_zero() * self.radius);
        }
        let h = pos + rot * self.head;
        let on_blade = closest_on_segment(p, q, h);
        (on_blade.distance(h) <= blade_radius + self.head_radius).then(|| h + (on_blade - h).normalize_or_zero() * self.head_radius)
    }
}

/// A rig's hurt joints in root space, one per [`HurtSet::joints`] (`crate::hurt_pose`).
pub type HurtPose = smallvec::SmallVec<[sf_anim::Trs; 24]>;

/// Posed limbs: world segment ends and radius ([`HurtSet::pose`]).
pub type PosedLimbs = smallvec::SmallVec<[(Vec3, Vec3, f32); 24]>;

/// One limb's hurt capsule (character-shapes.md "Data model"): the segment `a`-`b` in its joint's
/// frame (root-space joint transforms come from [`HurtSet::joints`]' tracks), swept by `radius`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HurtLimb {
    /// Index into [`HurtSet::joints`].
    pub joint: u16,
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
    /// Index into [`HurtSet::regions`].
    pub region: u8,
}

/// A rig's per-limb hurt shapes (character-shapes.md S1, S5): capsules on skeleton joints, posed
/// from the playing slot's baked joint tracks (S2), behind an upright bounding capsule that holds
/// every limb in every pose the tracks reach (the sweep's broad phase).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HurtSet {
    /// The skeleton joints the limbs ride, in the tracks' order.
    pub joints: Vec<u16>,
    pub limbs: Vec<HurtLimb>,
    /// Region names (`"core"`, `"head"`, limbs ...), by [`HurtLimb::region`].
    pub regions: Vec<String>,
    /// The joints' root-space pose while no slot with a track plays (locomotion): the content's
    /// stance pose.
    pub rest: Vec<sf_anim::Trs>,
    /// The broad phase: an upright capsule around the root (bottom and top of its axis, radius).
    pub bound: (f32, f32, f32),
}

impl HurtSet {
    /// Capsules from a shape set's data: per shape its skeleton joint, frame in that joint
    /// (translation, rotation), radius, half length along the frame's Y and region; `rest` the
    /// root-space pose of every skeleton joint (indexed by skeleton joint). The bound holds the
    /// rest pose; [`Self::grow_bound`] widens it for each track.
    #[must_use]
    pub fn from_capsules(shapes: impl IntoIterator<Item = (u16, (Vec3, Quat), f32, f32, u8)>, regions: Vec<String>, rest: &[sf_anim::Trs]) -> Self {
        let mut joints: Vec<u16> = Vec::new();
        let mut limbs = Vec::new();
        for (joint, (at, rot), radius, half, region) in shapes {
            if usize::from(joint) >= rest.len() {
                continue;
            }
            let slot = joints.iter().position(|&j| j == joint).unwrap_or_else(|| {
                joints.push(joint);
                joints.len() - 1
            });
            let axis = rot * Vec3::Y * half;
            limbs.push(HurtLimb { joint: u16::try_from(slot).unwrap_or(u16::MAX), a: at - axis, b: at + axis, radius, region });
        }
        let rest = joints.iter().map(|&j| rest[usize::from(j)]).collect();
        let mut set = Self { joints, limbs, regions, rest, bound: (0.0, 0.0, 0.0) };
        set.bound = set.extent(&set.rest, None);
        set
    }

    /// Widens the bound to hold every frame of `tracks` (one per [`Self::joints`]).
    pub fn grow_bound(&mut self, tracks: &sf_anim::JointTracks) {
        if tracks.joints != self.joints.len() {
            return;
        }
        for i in 0..tracks.frame_count() {
            self.bound = self.extent(tracks.frame(i), Some(self.bound));
        }
    }

    fn extent(&self, pose: &[sf_anim::Trs], from: Option<(f32, f32, f32)>) -> (f32, f32, f32) {
        // Every limb's end spheres: height, distance from the axis, radius.
        let ends: smallvec::SmallVec<[(f32, f32, f32); 64]> = self
            .limbs
            .iter()
            .filter_map(|l| Self::posed_ends(l, pose).map(|(p, q)| [p, q].map(|e| (e.y, e.x.hypot(e.z), l.radius))))
            .flatten()
            .collect();
        if ends.is_empty() {
            return from.unwrap_or_default();
        }
        let r = ends.iter().map(|&(_, out, radius)| out + radius).fold(from.map_or(0.0, |f| f.2), f32::max);
        // An end sphere is inside when the axis comes within `r` less its radius of its centre: so far below and above it at
        // most. A limb far out near the ground pulls the axis down to its own height, where a bound that only rested on the
        // lowest point would round it off.
        let (mut a, mut b) = from.map_or((f32::INFINITY, f32::NEG_INFINITY), |(a, b, _)| (a, b));
        for (y, out, radius) in ends {
            let play = ((r - radius).powi(2) - out * out).max(0.0).sqrt();
            a = a.min(y + play);
            b = b.max(y - play);
        }
        // One point does for all (a body lower than it is wide): a sphere.
        if a > b { (a.midpoint(b), a.midpoint(b), r) } else { (a, b, r) }
    }

    fn posed_ends(l: &HurtLimb, pose: &[sf_anim::Trs]) -> Option<(Vec3, Vec3)> {
        let t = pose.get(usize::from(l.joint))?;
        let at = |v: Vec3| t.translation + t.rotation * (t.scale * v);
        Some((at(l.a), at(l.b)))
    }

    /// Every limb's segment in world space for the root-space `pose` placed at `pos` facing
    /// `yaw`, with its radius (character-shapes.md "Posing", `pose_shapes`).
    pub fn pose(&self, pose: &[sf_anim::Trs], pos: Vec3, yaw: f32, out: &mut PosedLimbs) {
        out.clear();
        let rot = Quat::from_rotation_y(yaw);
        for l in &self.limbs {
            let (p, q) = Self::posed_ends(l, pose).unwrap_or((Vec3::ZERO, Vec3::ZERO));
            out.push((pos + rot * p, pos + rot * q, l.radius));
        }
    }

    /// The bound's surface gap to the blade `p`-`q` (radius `r`) with the root at `pos`, m.
    #[must_use]
    pub fn bound_gap(&self, pos: Vec3, p: Vec3, q: Vec3, r: f32) -> f32 {
        let (a, b, radius) = self.bound;
        segment_distance(p, q, pos + Vec3::Y * a, pos + Vec3::Y * b) - r - radius
    }

    /// The nearest posed limb (`limbs` from [`Self::pose`]) to the blade: its surface gap (m,
    /// <= 0 touches), its index and the contact point on its surface.
    #[must_use]
    pub fn nearest(limbs: &[(Vec3, Vec3, f32)], p: Vec3, q: Vec3, r: f32) -> Option<(f32, u16, Vec3)> {
        let mut best: Option<(f32, u16, Vec3)> = None;
        for (i, &(a, b, radius)) in limbs.iter().enumerate() {
            let (on_blade, on_limb) = closest_points(p, q, a, b);
            let gap = on_blade.distance(on_limb) - r - radius;
            if best.is_none_or(|(g, ..)| gap < g) {
                let point = on_limb + (on_blade - on_limb).normalize_or_zero() * radius;
                best = Some((gap, u16::try_from(i).unwrap_or(u16::MAX), point));
            }
        }
        best
    }
}

/// The point of segment `a`-`b` closest to `p`.
pub fn closest_on_segment(a: Vec3, b: Vec3, p: Vec3) -> Vec3 {
    let d = b - a;
    let len2 = d.length_squared();
    if len2 <= f32::EPSILON {
        return a;
    }
    a + d * ((p - a).dot(d) / len2).clamp(0.0, 1.0)
}

/// Closest points between segments `p1`-`q1` and `p2`-`q2` (Ericson, Real-Time Collision
/// Detection 5.1.9), returned as (on the first, on the second).
pub fn closest_points(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (Vec3, Vec3) {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    let eps = f32::EPSILON;
    if a <= eps && e <= eps {
        return (p1, p2);
    }
    let (s, t) = if a <= eps {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= eps {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom > eps { ((b * f - c * e) / denom).clamp(0.0, 1.0) } else { 0.0 };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    (p1 + d1 * s, p2 + d2 * t)
}

/// Segment-to-segment distance.
pub fn segment_distance(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> f32 {
    let (a, b) = closest_points(p1, q1, p2, q2);
    a.distance(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BG-136: the sheet's blade refitted to an item's vertices keeps its near end, axis and radius and ends a radius
    /// short of the farthest vertex along the axis; a stub reaching no further is no fit.
    #[test]
    fn a_blade_fits_its_items_reach() {
        let sheet = WeaponShape { a: Vec3::new(0.0, 0.0, -0.08), b: Vec3::new(0.0, 0.0, -0.77), radius: 0.08 };
        // A short sword: tip 0.6 m down -Z, a guard 0.1 m wide, a pommel behind the hand.
        let short = [Vec3::new(0.0, 0.0, -0.6), Vec3::new(0.1, 0.0, -0.05), Vec3::new(-0.1, 0.0, -0.05), Vec3::new(0.0, 0.0, 0.1)];
        let fit = sheet.fit(short).expect("a blade");
        assert_eq!((fit.a, fit.radius), (sheet.a, sheet.radius));
        assert!((fit.b - Vec3::new(0.0, 0.0, -0.52)).length() < 1e-6, "{:?}", fit.b);
        assert!((fit.tip() - 0.6).abs() < 1e-6);
        // A claymore reaches further; a sideways vertex counts only by its projection.
        let long = sheet.fit([Vec3::new(0.0, 0.05, -1.3), Vec3::new(0.5, 0.0, -0.1)]).unwrap();
        assert!((long.b.z + 1.22).abs() < 1e-6);
        // Fists, a handle: nothing past two radii beyond the near end.
        assert_eq!(sheet.fit([Vec3::new(0.0, 0.0, -0.2)]), None);
        assert_eq!(sheet.fit([]), None);
        assert_eq!(WeaponShape { b: sheet.a, ..sheet }.fit(short), None);
    }

    /// S1/S5: capsules on joints, posed under a joint transform, the bound holding the rest pose and every frame of
    /// a track, the nearest limb with its gap and contact point. Exact numbers.
    #[test]
    fn hurt_limbs_pose_and_bound() {
        use sf_anim::{JointTracks, Trs};
        let at = |x: f32, y: f32, z: f32| Trs { translation: Vec3::new(x, y, z), ..Trs::IDENTITY };
        // Skeleton joints 0 (pelvis at 1 m) and 2 (a hand 0.6 m out on +X); joint 1 carries no shape.
        let rest = [at(0.0, 1.0, 0.0), at(0.0, 1.4, 0.0), at(0.6, 1.3, 0.0)];
        let shapes = [(0, (Vec3::ZERO, Quat::IDENTITY), 0.15, 0.3, 0), (2, (Vec3::ZERO, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)), 0.05, 0.1, 1)];
        let mut set = HurtSet::from_capsules(shapes, vec!["core".into(), "arm_r".into()], &rest);
        assert_eq!(set.joints, [0, 2]);
        // The hand's capsule lies along X (Y turned 90 deg about Z): x 0.5..0.7, radius 0.05.
        let mut limbs = PosedLimbs::new();
        set.pose(&set.rest.clone(), Vec3::new(10.0, 0.0, 0.0), 0.0, &mut limbs);
        assert!((limbs[1].0 - Vec3::new(10.7, 1.3, 0.0)).length() < 1e-6 && (limbs[1].1 - Vec3::new(10.5, 1.3, 0.0)).length() < 1e-6);
        // Bound: reach 0.7 + 0.05; heights 0.55 (the pelvis capsule's bottom) to 1.45 are narrower than it is wide,
        // so a sphere at 0.55 + 0.75.
        let (a, b, r) = set.bound;
        assert!((r - 0.75).abs() < 1e-6 && (a - 1.3).abs() < 1e-6 && (b - 1.3).abs() < 1e-6, "{:?}", set.bound);
        // A track reaching the hand 1.0 m out widens the bound.
        set.grow_bound(&JointTracks { duration: 0.1, joints: 2, frames: vec![rest[0], rest[2], rest[0], at(1.0, 1.3, 0.0)] });
        assert!((set.bound.2 - 1.15).abs() < 1e-6);
        // A vertical blade 0.3 m beyond the hand's tip (rest pose), radius 0.05: the hand is nearest, 0.2 m off.
        set.pose(&set.rest.clone(), Vec3::ZERO, 0.0, &mut limbs);
        let (p, q) = (Vec3::new(1.0, 1.0, 0.0), Vec3::new(1.0, 1.6, 0.0));
        let (gap, i, point) = HurtSet::nearest(&limbs, p, q, 0.05).unwrap();
        assert_eq!(i, 1);
        assert!((gap - 0.2).abs() < 1e-6 && (point - Vec3::new(0.75, 1.3, 0.0)).length() < 1e-6, "{gap} {point}");
        // Through the arm: touches; the bound's gap is never above a limb's.
        let (gap, i, _) = HurtSet::nearest(&limbs, Vec3::new(0.6, 1.0, 0.0), Vec3::new(0.6, 1.6, 0.0), 0.05).unwrap();
        assert!(gap < 0.0 && i == 1);
        assert!(set.bound_gap(Vec3::ZERO, p, q, 0.05) <= 0.2);
    }

    /// The bound holds every limb whatever the body's build: long and low, long and high, wide at the ground, flat, before and
    /// after a track widens it.
    #[test]
    fn the_bound_holds_every_limb() {
        use sf_anim::{JointTracks, Trs};
        let limb = |(a, b, r): (Vec3, Vec3, f32)| (0, (a.midpoint(b), Quat::from_rotation_arc(Vec3::Y, (b - a).normalize())), r, a.distance(b) * 0.5, 0);
        let v = Vec3::new;
        let bodies = [
            ("long and low", vec![(v(0.0, 0.28, -0.25), v(0.0, 0.3, 0.2), 0.13), (v(0.0, 0.2, 0.3), v(0.0, 0.1, 0.6), 0.05)]),
            ("tall, a hand out low", vec![(v(0.0, 0.2, 0.0), v(0.0, 1.7, 0.0), 0.15), (v(0.2, 0.2, 0.0), v(0.9, 0.05, 0.0), 0.05)]),
            ("tall, a hand out high", vec![(v(0.0, 0.2, 0.0), v(0.0, 1.7, 0.0), 0.15), (v(0.2, 1.5, 0.0), v(0.9, 1.9, 0.0), 0.05)]),
            ("flat", vec![(v(-0.8, 0.05, 0.0), v(0.8, 0.05, 0.0), 0.05)]),
        ];
        for (name, parts) in bodies {
            let mut set = HurtSet::from_capsules(parts.into_iter().map(limb), vec!["core".into()], &[Trs::IDENTITY]);
            let moved = Trs { translation: v(0.1, 0.3, 0.2), ..Trs::IDENTITY };
            for frames in [vec![Trs::IDENTITY], vec![Trs::IDENTITY, moved]] {
                set.grow_bound(&JointTracks { duration: 0.1, joints: 1, frames: frames.clone() });
                for pose in &frames {
                    let mut limbs = PosedLimbs::new();
                    set.pose(std::slice::from_ref(pose), Vec3::ZERO, 0.0, &mut limbs);
                    for (a, b, r) in limbs {
                        for end in [a, b] {
                            // A point at the end sphere's centre is at least that sphere's radius inside.
                            let gap = set.bound_gap(Vec3::ZERO, end, end, 0.0);
                            assert!(gap <= -r + 1e-5, "{name}: {end} sticks out {} m of {:?}", gap + r, set.bound);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn segment_distances() {
        let d = segment_distance(Vec3::new(-1.0, 1.0, 0.5), Vec3::new(1.0, 1.0, 0.5), Vec3::ZERO, Vec3::Y * 2.0);
        assert!((d - 0.5).abs() < 1e-6);
        // Parallel, offset.
        assert!((segment_distance(Vec3::ZERO, Vec3::Y, Vec3::X, Vec3::X + Vec3::Y) - 1.0).abs() < 1e-6);
        // Past the end.
        assert!((segment_distance(Vec3::new(0.0, 3.0, 0.0), Vec3::new(0.0, 4.0, 0.0), Vec3::ZERO, Vec3::Y) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn hurt_capsule_and_head() {
        let h = HurtShape::from_capsule(0.3, 1.8);
        assert!((h.radius - 0.24).abs() < 1e-6 && (h.head.y - 1.674).abs() < 1e-4);
        let blade = |z: f32| (Vec3::new(-1.0, 1.0, z), Vec3::new(1.0, 1.0, z));
        let (p, q) = blade(0.3);
        assert!(h.touch(Vec3::ZERO, 0.0, p, q, 0.08).is_some());
        let (p, q) = blade(0.33);
        assert!(h.touch(Vec3::ZERO, 0.0, p, q, 0.08).is_none());
        // Head height.
        let (p, q) = (Vec3::new(-1.0, 1.7, 0.15), Vec3::new(1.0, 1.7, 0.15));
        assert!(h.touch(Vec3::ZERO, 0.0, p, q, 0.08).is_some());
    }

    /// BG-124: a slow blade keeps the floor, a fast one gets a sub-step per radius of its path, a
    /// runaway one stops at the capacity.
    #[test]
    fn sweep_sub_steps_follow_the_blade_path() {
        assert_eq!(sweep_steps(0.0, 0.08), SWEEP_STEPS);
        assert_eq!(sweep_steps(0.2, 0.08), SWEEP_STEPS);
        assert_eq!(sweep_steps(1.0, 0.08), 14, "ceil(1.0 / 0.08) = 13 gaps");
        assert_eq!(sweep_steps(100.0, 0.08), SWEEP_STEPS_CAPACITY);
        assert_eq!(sweep_steps(f32::NAN, 0.08), SWEEP_STEPS_CAPACITY);
        assert_eq!(sweep_steps(1.0, 0.0), SWEEP_STEPS);
    }

    /// BG-124: a body the blade end crosses between two floor sub-steps (a 6 mm graze at the
    /// tip) is touched by the adaptive sub-steps: a tip sweeping 1.2 m across the front of a
    /// capsule, 6 mm inside it, at the floor's 5 sub-steps and at `sweep_steps`.
    #[test]
    fn a_fast_graze_between_floor_sub_steps_is_caught() {
        let h = HurtShape::from_capsule(0.3, 1.8);
        let r = 0.08;
        // The blade points along -Z (towards the capsule at the origin), its tip 6 mm inside the
        // body's surface on the capsule's axis line; the sweep runs in x over [-0.75, 0.45].
        let reach = h.radius + r - 0.006;
        let blade = |x: f32| (Vec3::new(x, 1.0, reach + 0.69), Vec3::new(x, 1.0, reach));
        let (x0, x1) = (-0.75f32, 0.45f32);
        #[allow(clippy::cast_precision_loss)]
        let hits = |n: usize| (0..n).any(|k| {
            let (p, q) = blade(x0 + (x1 - x0) * k as f32 / (n - 1) as f32);
            h.touch(Vec3::ZERO, 0.0, p, q, r).is_some()
        });
        assert!(!hits(SWEEP_STEPS), "the floor's sub-steps straddle the graze");
        assert!(hits(sweep_steps(x1 - x0, r)), "the adaptive sub-steps catch it");
    }

    /// BG-124: a tip that reaches 6 mm into a body and draws back between two sub-steps (a swing at
    /// the edge of its reach) is missed by the samples and found by the refinement; `gap` <= 0
    /// exactly where `touch` touches.
    #[test]
    fn a_shallow_dip_between_sub_steps_is_found_by_the_refinement() {
        let h = HurtShape::from_capsule(0.3, 1.8);
        let r = 0.08;
        // The tip on the capsule's axis line, its gap to the body 0.1 m outside s = 0.27..0.47, -6 mm at 0.37.
        let surface = h.radius + r;
        let blade = |s: f32| {
            let z = surface + 0.1 - 0.106 * (1.0 - ((s - 0.37) / 0.1).powi(2)).max(0.0);
            (Vec3::new(0.0, 1.0, z + 0.69), Vec3::new(0.0, 1.0, z))
        };
        let gap = |s: f32| {
            let (p, q) = blade(s);
            h.gap(Vec3::ZERO, 0.0, p, q, r)
        };
        #[allow(clippy::cast_precision_loss)]
        let sampled = (0..SWEEP_STEPS).map(|k| gap(k as f32 / (SWEEP_STEPS - 1) as f32)).fold(f32::INFINITY, f32::min);
        assert!(sampled > 0.0, "the five samples miss the dip ({sampled} m)");
        let s = refine_min(gap, 0.25, 0.75);
        assert!((gap(s) + 0.006).abs() < 1e-3, "{s}: {} m", gap(s));
        let (p, q) = blade(s);
        assert!(h.touch(Vec3::ZERO, 0.0, p, q, r).is_some());
        let (p, q) = blade(0.0);
        assert!(h.touch(Vec3::ZERO, 0.0, p, q, r).is_none() && (h.gap(Vec3::ZERO, 0.0, p, q, r) - 0.1).abs() < 1e-5);
    }
}
