//! Inertialization (Bollo, *Inertialization: High-Performance Animation
//! Transitions in Gears of War*, GDC 2018), as a post-process on the
//! graph's output pose.
//!
//! At a switch, the offset between where the previous output was heading
//! and the new source decays to zero over the blend time along a quintic
//! with matched initial value and velocity and zero value, velocity and
//! acceleration at the end. Only the new source is evaluated afterwards.
//!
//! Two refinements over the talk's formulation (as UE implements it):
//! - **Target velocity.** The talk's initial offset velocity is the source's
//!   velocity alone, so the output's velocity right after the switch is
//!   off by the target's own velocity. Here the offset velocity is source
//!   minus target (Holden, *Spring-It-On*, 2021, "Inertialization"), with
//!   the target's velocity taken from one extra evaluation of the new
//!   source a frame ahead, on the switch frame only.
//! - **Vector offsets.** The talk decays each bone's offset along one fixed
//!   axis, which drops the velocity component across that axis. Here each
//!   channel's offset is a 3-vector (translation, rotation as a scaled
//!   axis, scale) with a quintic per component, so pose and velocity are
//!   both continuous. The talk's overshoot guards stay, measured along the
//!   offset direction: the blend shortens to `-5·x0/v0` when the offset
//!   closes fast, and the initial acceleration never points toward zero.
//!
//! The output on the switch frame is the previous output extrapolated by
//! its velocity, so there is no one-frame stall. An interrupting switch
//! starts again from the last two outputs, which already include the old
//! offset. The speed the old offset had at that moment is the old blend's,
//! not the character's: it comes to rest in the time the old blend had left,
//! and only the rest of the motion takes the new blend's time. Otherwise a
//! short blend cut at its fastest by a longer one swings on past both poses
//! (BG-263: a foot 30 cm). Holden's spring inertializer does the same by
//! construction: `inertialize_transition` adds the old offset and its
//! velocity to the new ones and they go on decaying as before
//! (*Spring-It-On*, theorangeduck.com/page/spring-roll-call, read 2026-12-08).

use glam::{Quat, Vec3};
use sf_anim::{LocalPose, Trs};

/// A quintic from an offset, its velocity and acceleration to none of the three after `t1` seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Quintic {
    x0: Vec3,
    v0: Vec3,
    a0: Vec3,
    t1: f32,
}

impl Quintic {
    /// The polynomial's coefficients of `t^5`, `t^4` and `t^3`.
    fn coefficients(&self) -> (Vec3, Vec3, Vec3) {
        let (x0, v0, a0, t1) = (self.x0, self.v0, self.a0, self.t1);
        let t1_2 = t1 * t1;
        (
            -(a0 * t1_2 + 6.0 * t1 * v0 + 12.0 * x0) / (2.0 * t1_2 * t1_2 * t1),
            (3.0 * t1_2 * a0 + 16.0 * t1 * v0 + 30.0 * x0) / (2.0 * t1_2 * t1_2),
            -(3.0 * t1_2 * a0 + 12.0 * t1 * v0 + 20.0 * x0) / (2.0 * t1_2 * t1),
        )
    }

    /// Nothing is left of it `t` seconds in (nor is there of none at all, at any time).
    fn over(&self, t: f32) -> bool {
        t >= self.t1 || self.t1 <= 0.0
    }

    /// The offset `t` seconds in.
    fn at(&self, t: f32) -> Vec3 {
        if self.over(t) {
            return Vec3::ZERO;
        }
        let (a, b, c) = self.coefficients();
        (((((a * t + b) * t + c) * t + self.a0 * 0.5) * t + self.v0) * t) + self.x0
    }

    /// Its velocity and acceleration `t` seconds in.
    fn motion(&self, t: f32) -> (Vec3, Vec3) {
        if self.over(t) {
            return (Vec3::ZERO, Vec3::ZERO);
        }
        let (a, b, c) = self.coefficients();
        ((((5.0 * a * t + 4.0 * b) * t + 3.0 * c) * t + self.a0) * t + self.v0, ((20.0 * a * t + 12.0 * b) * t + 6.0 * c) * t + self.a0)
    }
}

/// What a blend cut short still does to a channel: its velocity and acceleration, and the time it had left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Momentum {
    v: Vec3,
    a: Vec3,
    left: f32,
}

/// Offset of one channel of one joint.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Channel {
    join: Quintic,
    /// The motion of the blend this one cut short, brought to rest in the time that blend had left.
    carry: Quintic,
}

impl Channel {
    fn new(mut x0: Vec3, mut v0: Vec3, duration: f32, cut: Momentum) -> Self {
        let mut carry = Quintic::default();
        // With as much time left as the new join takes, one quintic does both.
        if cut.left > 1e-4 && cut.left < duration && cut.v != Vec3::ZERO {
            // The way a quintic that ends without jerk has left at this velocity and acceleration: for a blend
            // the guards below left alone, all it had left.
            let way = -(8.0 * cut.left * cut.v + cut.left * cut.left * cut.a) / 20.0;
            carry = Quintic { x0: way, v0: cut.v, a0: cut.a, t1: cut.left };
            x0 -= way;
            v0 -= cut.v;
        }
        let len = x0.length();
        let mut t1 = duration.max(1e-4);
        let dir = if len > 1e-9 { x0 / len } else { Vec3::ZERO };
        let closing = v0.dot(dir);
        if closing < 0.0 {
            t1 = t1.min(-5.0 * len / closing).max(1e-4);
        }
        let mut a0 = (-8.0 * t1 * v0 - 20.0 * x0) / (t1 * t1);
        a0 -= dir * a0.dot(dir).min(0.0);
        Self { join: Quintic { x0, v0, a0, t1 }, carry }
    }

    /// The offset `t` seconds after the switch.
    fn at(&self, t: f32) -> Vec3 {
        self.join.at(t) + self.carry.at(t)
    }

    /// When the offset is gone.
    fn end(&self) -> f32 {
        self.join.t1.max(self.carry.t1)
    }

    /// What a switch `t` seconds in cuts short.
    fn cut(&self, t: f32) -> Momentum {
        let mut out = Momentum::default();
        let mut fastest = 0.0;
        for q in [self.join, self.carry].iter().filter(|q| !q.over(t)) {
            let (v, a) = q.motion(t);
            out.v += v;
            out.a += a;
            // One rest for both: the faster one's.
            if v.length() >= fastest {
                (fastest, out.left) = (v.length(), q.t1 - t);
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct JointOffset {
    translation: Channel,
    rotation: Channel,
    scale: Channel,
}

impl JointOffset {
    /// `p` with the offset of `t` seconds in, `ahead` seconds on at the speed it has then.
    fn add(&self, p: Trs, t: f32, ahead: f32) -> Trs {
        let at = |c: &Channel| if ahead > 0.0 { c.at(t) + c.cut(t).v * ahead } else { c.at(t) };
        Trs {
            translation: p.translation + at(&self.translation),
            rotation: (Quat::from_scaled_axis(at(&self.rotation)) * p.rotation).normalize(),
            scale: p.scale + at(&self.scale),
        }
    }

    /// `p` without the offset of `t` seconds in.
    fn take(&self, p: Trs, t: f32) -> Trs {
        Trs {
            translation: p.translation - self.translation.at(t),
            rotation: (Quat::from_scaled_axis(-self.rotation.at(t)) * p.rotation).normalize(),
            scale: p.scale - self.scale.at(t),
        }
    }
}

/// `log(a · b⁻¹)` as a scaled axis, short arc.
fn rot_diff(a: Quat, b: Quat) -> Vec3 {
    let mut d = a * b.conjugate();
    if d.w < 0.0 {
        d = -d;
    }
    d.normalize().to_scaled_axis()
}

/// Source state extrapolated `s` seconds by velocity `(v_t, ω, v_s)`.
fn extrapolate(p: Trs, vel: (Vec3, Vec3, Vec3), s: f32) -> Trs {
    Trs { translation: p.translation + vel.0 * s, rotation: (Quat::from_scaled_axis(vel.1 * s) * p.rotation).normalize(), scale: p.scale + vel.2 * s }
}

/// `p ⊖ t` per channel.
fn offset(p: Trs, t: Trs) -> (Vec3, Vec3, Vec3) {
    (p.translation - t.translation, rot_diff(p.rotation, t.rotation), p.scale - t.scale)
}

/// The decaying pose offset of one graph instance.
#[derive(Clone, Debug, Default)]
pub struct Inertializer {
    joints: Vec<JointOffset>,
    elapsed: f32,
    active: bool,
}

impl Inertializer {
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Starts (or restarts) a blend of `duration` seconds.
    ///
    /// `prev` and `prev2` are the last two outputs, `prev_dt` the time
    /// between them; `target` is the new source now and `ahead` the new
    /// source `dt` seconds later.
    #[allow(clippy::too_many_arguments)]
    pub fn start(&mut self, prev: &LocalPose, prev2: &LocalPose, prev_dt: f32, target: &LocalPose, ahead: &LocalPose, dt: f32, duration: f32) {
        let n = target.len();
        self.joints.resize(n, JointOffset::default());
        let inv_prev = if prev_dt > 1e-6 { 1.0 / prev_dt } else { 0.0 };
        let h = dt.max(1e-4);
        // A blend that made both outputs is known beyond them: only its clips' part is extrapolated.
        let now = self.elapsed;
        let (t1, t2) = (now - dt, now - dt - prev_dt);
        let cuts = self.active && t2 > -1e-5;
        for j in 0..n {
            let old = if cuts { self.joints[j] } else { JointOffset::default() };
            let (p1, p2) = (old.take(prev.get(j), t1), old.take(prev2.get(j), t2.max(0.0)));
            let (dt_, dr, ds) = offset(p1, p2);
            let vel = (dt_ * inv_prev, dr * inv_prev, ds * inv_prev);
            // Where the previous motion is now, and a frame later.
            let c0 = extrapolate(p1, vel, dt);
            let (s0, s1) = (old.add(c0, now, 0.0), old.add(extrapolate(c0, vel, h), now, h));
            let x0 = offset(s0, target.get(j));
            let x1 = offset(s1, ahead.get(j));
            let v = ((x1.0 - x0.0) / h, (x1.1 - x0.1) / h, (x1.2 - x0.2) / h);
            self.joints[j] = JointOffset {
                translation: Channel::new(x0.0, v.0, duration, old.translation.cut(now)),
                rotation: Channel::new(x0.1, v.1, duration, old.rotation.cut(now)),
                scale: Channel::new(x0.2, v.2, duration, old.scale.cut(now)),
            };
        }
        self.elapsed = 0.0;
        self.active = true;
    }

    /// Advances the blend clock (call once per update, before [`Self::apply`]).
    pub fn advance(&mut self, dt: f32) {
        if self.active {
            self.elapsed += dt;
            let longest = self.joints.iter().map(|j| j.translation.end().max(j.rotation.end()).max(j.scale.end())).fold(0.0, f32::max);
            if self.elapsed >= longest {
                self.active = false;
            }
        }
    }

    /// Adds the current offset to `pose`.
    pub fn apply(&self, pose: &mut LocalPose) {
        if !self.active {
            return;
        }
        let t = self.elapsed;
        for (j, o) in self.joints.iter().enumerate().take(pose.len()) {
            pose.set(j, o.add(pose.get(j), t, 0.0));
        }
    }

    /// Takes the current offset back out of `pose` (what [`Self::apply`] added).
    pub fn remove(&self, pose: &mut LocalPose) {
        if !self.active {
            return;
        }
        let t = self.elapsed;
        for (j, o) in self.joints.iter().enumerate().take(pose.len()) {
            pose.set(j, o.take(pose.get(j), t));
        }
    }

    pub fn cancel(&mut self) {
        self.active = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quintic_meets_its_boundary_conditions() {
        let c = Channel::new(Vec3::new(0.3, -0.2, 0.1), Vec3::new(-0.5, 1.0, 0.0), 0.4, Momentum::default());
        let h = 1e-3;
        assert!(c.at(0.0).distance(c.join.x0) < 1e-6);
        let v = (c.at(h) - c.at(0.0)) / h;
        assert!(v.distance(c.join.v0) < 1e-2, "{v} vs {}", c.join.v0);
        assert!(c.at(c.join.t1 - 1e-4).length() < 1e-4);
        assert_eq!(c.at(c.join.t1), Vec3::ZERO);
        // A fast-closing offset shortens the blend instead of overshooting.
        let fast = Channel::new(Vec3::X, Vec3::NEG_X * 50.0, 1.0, Momentum::default());
        assert!((fast.join.t1 - 0.1).abs() < 1e-6);
        for k in 0..100u8 {
            assert!(fast.at(f32::from(k) * 0.001).x > -1e-3);
        }
    }
    /// One joint that stands at `at` (a rotation about x and a place along it), as a clip has it.
    fn still(at: f32) -> LocalPose {
        LocalPose::from_trs(&[Trs { translation: Vec3::X * at, rotation: Quat::from_rotation_x(at), scale: Vec3::ONE }])
    }

    /// BG-263: a 0.15 s blend across 1 (a foot brought under a body that stops) cut short at any moment by one of 0.35 s
    /// whose pose is next to the first one's. The joint goes there as the first blend would have, and no further: the speed
    /// of a short blend is never carried on for the time of a long one.
    #[test]
    fn a_blend_cut_short_does_not_swing_past_both_poses() {
        const DT: f32 = 1.0 / 60.0;
        let (stand, next) = (still(1.0), still(1.02));
        for cut in 1..9u8 {
            let mut inertial = Inertializer::default();
            let (mut prev, mut prev2) = (still(0.0), still(0.0));
            let (mut far, mut fastest) = (0.0f32, 0.0f32);
            for f in 0..40u8 {
                inertial.advance(DT);
                let source = if f < cut { &stand } else { &next };
                if f == 0 {
                    inertial.start(&prev, &prev2, DT, &stand, &stand, DT, 0.15);
                } else if f == cut {
                    inertial.start(&prev, &prev2, DT, &next, &next, DT, 0.35);
                }
                let mut out = source.clone();
                inertial.apply(&mut out);
                let (x, was) = (out.get(0), prev.get(0));
                far = far.max(x.translation.x).max(x.rotation.to_scaled_axis().x);
                fastest = fastest.max((x.translation.x - was.translation.x) / DT);
                (prev2, prev) = (prev, out);
            }
            assert!(far < 1.06, "cut at frame {cut}: went to {far}");
            // A minimum-jerk blend's top speed is 1.875 times its mean.
            assert!(fastest < 1.9 / 0.15, "cut at frame {cut}: {fastest}/s");
            assert!(!inertial.is_active() && (prev.get(0).translation.x - 1.02).abs() < 1e-4);
        }
    }
}
