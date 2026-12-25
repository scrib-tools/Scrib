//! Start on the right foot (foot-steps.md "Design of 2"): a gait entered from standing begins at the point of its cycle whose
//! feet are nearest to where the feet are, so the foot that carries the body stays and the other one swings.
//!
//! The measure is the foot distance of motion matching (Holden's `Motion-Matching`, commit 57b7250, `database.h`), over the one
//! cycle that plays. A foot in the air counts less: it moves anyway, one on the ground slides. Past the middle of its swing a
//! foot that stands now has less and less time for its step, so it counts more and more by how far off it lands.
//!
//! A foot that leaves the ground in the middle of the cycle's swing has none of the swing's rise behind it and would skim to its
//! place: it is lifted over its way, as a settle step is ([`crate::foot_steps`]).
//!
//! The cycle is sampled once at the switch, [`SAMPLES`] poses; no search after it.

use glam::Vec3;
use sf_anim::LocalPose;

use super::{Binding, Cx, GraphInstance, GraphOutput, NodeState, UpdateInputs, argmax, joint_in_model, mapped, write_curves};
use crate::compiled::{CompiledGraph, NodeKind, PlayerNode};
use crate::foot_steps::StepTuning;
use crate::sync::{loop_span, sync_time};

/// Poses the cycle is sampled at; the start is looked for at twice as many points, about 2 cm of a walk apart.
const SAMPLES: u8 = 32; // tunables: const (resolution of the search, bounds its cost)
/// Two points this near (m², all feet) are the same: the first one found stays, so a crowd's variety holds.
const SAME: f32 = 1e-5; // tunables: const (numerical tie)

/// The lift of a foot's first swing.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lift {
    leg: usize,
    /// The gait's player: the lift goes by its pace while it plays.
    player: usize,
    /// The clip's seconds since the switch, and until the foot lands.
    t: f32,
    time: f32,
    height: f32,
}

/// A foot of the pose drawn last: character space of that update, and whether it carried the body.
#[derive(Clone, Copy, Debug)]
pub(super) struct Foot {
    at: Vec3,
    down: bool,
}

/// The legs that walk and say when they are down.
fn legs(g: &CompiledGraph) -> impl Iterator<Item = (u16, u16)> + '_ {
    legs_of(g).map(|(_, joint, contact)| (joint, contact))
}

/// The same with their index in the graph.
fn legs_of(g: &CompiledGraph) -> impl Iterator<Item = (usize, u16, u16)> + '_ {
    g.legs.iter().enumerate().filter(|(_, l)| l.support).filter_map(|(i, l)| Some((i, l.effector(), l.contact?)))
}

/// Each foot's height over the lowest: none for one that is down, whatever ground it is on.
fn on_level(feet: &mut [Foot]) {
    let low = feet.iter().map(|f| f.at.y).fold(f32::INFINITY, f32::min);
    for f in feet {
        f.at.y = if f.down { 0.0 } else { (f.at.y - low).max(0.0) };
    }
}

impl GraphInstance {
    /// Remembers where this update drew the feet.
    pub(super) fn note_feet(&mut self, g: &CompiledGraph, out: &GraphOutput, on: bool) {
        self.feet.clear();
        if on {
            let foot = |(j, c): (u16, u16)| Foot { at: out.model.translation(usize::from(j)), down: out.curves.get(usize::from(c)).is_some_and(|&c| c > 0.5) };
            self.feet.extend(legs(g).map(foot));
        }
    }

    /// How much each leg's foot is lifted in this update (empty: none).
    pub(super) fn start_lifts(&mut self, legs: usize, dt: f32) -> Vec<f32> {
        if self.lifts.is_empty() {
            return Vec::new();
        }
        let mut by_leg = vec![0.0; legs];
        for l in &mut self.lifts {
            let pace = match &self.nodes[l.player] {
                NodeState::Player(p) if p.weight > 0.0 => p.lanes[p.leader].speed.abs(),
                _ => 1.0,
            };
            l.t += dt * pace;
            let s = (l.t / l.time).min(1.0);
            by_leg[l.leg] = l.height * 4.0 * s * (1.0 - s);
        }
        self.lifts.retain(|l| l.t < l.time);
        by_leg
    }

    /// Whether player `n`, about to play its first update, is a gait that begins under a body that stood.
    fn starts_gait(&self, cx: &Cx<'_>, n: usize) -> bool {
        let (NodeKind::Player(def), NodeState::Player(st)) = (&cx.g.nodes[n].kind, &self.nodes[n]) else {
            return false;
        };
        // A mirror above would swap the feet found here.
        let mirrored = |(k, node): (usize, &crate::compiled::Node)| matches!(node.kind, NodeKind::Mirror { .. }) && node.subtree_end as usize > n && k < n;
        st.fresh
            && !st.placed
            && def.looping
            && !self.strode
            && self.feet.iter().any(|f| f.down)
            && def.lanes.iter().any(|&c| cx.clips[usize::from(mapped(cx.map, c))].meta.stride_velocity().with_y(0.0).length() > 1e-3)
            && !cx.g.nodes.iter().enumerate().take(n).any(mirrored)
    }

    /// Places fresh player `n` at the point of its cycle nearest to the drawn feet, when it starts a gait from standing.
    pub(super) fn start_phase(&mut self, b: &Binding<'_>, cx: &Cx<'_>, n: usize, inputs: &UpdateInputs<'_>) {
        if !inputs.steps.start_phase || !self.starts_gait(cx, n) {
            return;
        }
        let NodeKind::Player(def) = &cx.g.nodes[n].kind else { return };
        let back = inputs.moved.rotation().inverse();
        let mut drawn: Vec<Foot> = self.feet.iter().map(|f| Foot { at: back * (f.at - inputs.moved.translation), ..*f }).collect();
        on_level(&mut drawn);
        let mut pose = std::mem::replace(&mut self.lookahead, LocalPose::new(0));
        let st = self.player_mut(n);
        let lead = argmax(st.lanes.iter().map(|l| l.weight));
        let clip = &cx.clips[usize::from(mapped(cx.map, def.lanes[lead]))];
        let (a, e) = loop_span(clip, true);
        let first = st.lanes[lead].time;
        let at = |phase: f32| a + (first - a + phase * (e - a)).rem_euclid((e - a).max(1e-6));
        let cycle = Cycle::sample(b, cx, def, st, (lead, at), &mut pose);
        let mut best = (f32::INFINITY, 0.0);
        for k in 0..2 * SAMPLES {
            let phase = f32::from(k) / f32::from(2 * SAMPLES);
            let way = cycle.off(&drawn, phase, inputs.steps.start_swing);
            if way < best.0 - SAME {
                best = (way, phase);
            }
        }
        let time = at(best.1);
        self.lookahead = pose;
        self.lifts = cycle.lifts(&drawn, best.1, &inputs.steps).into_iter().map(|(k, time, height)| Lift { leg: legs_of(cx.g).nth(k).map_or(0, |l| l.0), player: n, t: 0.0, time, height }).collect();
        place(cx, def, self.player_mut(n), lead, time);
    }
}

/// The feet over one cycle.
struct Cycle {
    /// Per sample: each foot, its height over the ground.
    feet: Vec<Vec<Foot>>,
    /// How fast the ground goes by, m/s, and the cycle's seconds.
    velocity: Vec3,
    seconds: f32,
}

impl Cycle {
    fn sample(b: &Binding<'_>, cx: &Cx<'_>, def: &PlayerNode, st: &super::PlayerState, (lead, at): (usize, impl Fn(f32) -> f32), pose: &mut LocalPose) -> Self {
        let clip_of = |k: usize| usize::from(mapped(cx.map, def.lanes[k]));
        let clip = &cx.clips[clip_of(lead)];
        let lanes: Vec<usize> = (0..st.lanes.len()).filter(|&k| k == lead || st.lanes[k].weight > 0.0).collect();
        let total: f32 = lanes.iter().map(|&k| st.lanes[k].weight).sum::<f32>().max(1e-6);
        let mut curves = vec![0.0; cx.g.curves.len()];
        let mut feet = Vec::with_capacity(usize::from(SAMPLES));
        for i in 0..SAMPLES {
            let time = at(f32::from(i) / f32::from(SAMPLES));
            let mut now: Vec<Foot> = legs(cx.g).map(|_| Foot { at: Vec3::ZERO, down: false }).collect();
            for &k in &lanes {
                let (slot, c) = (clip_of(k), &cx.clips[clip_of(k)]);
                let time = if k == lead { time } else { sync_time(c, true, st.lanes[k].time, clip, true, time) };
                c.sample(time, pose, None);
                write_curves(&cx.g.clip_curves[slot], c, time, &mut curves);
                for (f, (joint, contact)) in now.iter_mut().zip(legs(cx.g)) {
                    f.at += joint_in_model(b.skeleton, pose, joint).0 * (st.lanes[k].weight / total);
                    // The leader says which foot is down.
                    f.down = if k == lead { curves[usize::from(contact)] > 0.5 } else { f.down };
                }
            }
            on_level(&mut now);
            feet.push(now);
        }
        let velocity = lanes.iter().map(|&k| cx.clips[clip_of(k)].meta.stride_velocity().with_y(0.0) * (st.lanes[k].weight / total)).sum();
        let (a, e) = loop_span(clip, true);
        Self { feet, velocity, seconds: (e - a).max(1e-3) }
    }

    /// Foot `leg` at `phase` (from the first sample, any number of cycles).
    fn foot(&self, leg: usize, phase: f32) -> Foot {
        let x = phase.rem_euclid(1.0) * f32::from(SAMPLES);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let i = x as usize % self.feet.len();
        let (a, b) = (self.feet[i][leg], self.feet[(i + 1) % self.feet.len()][leg]);
        Foot { at: a.at.lerp(b.at, x.fract()), down: a.down }
    }

    /// How much of the cycle is left from `phase` until foot `leg` is down, and how much it was in the air before (0: it is down).
    fn air(&self, leg: usize, phase: f32) -> (f32, f32) {
        let until = |sign: f32| (0..SAMPLES).map(|k| f32::from(k) / f32::from(SAMPLES)).find(|k| self.foot(leg, phase + sign * k).down).unwrap_or(1.0);
        (until(1.0), until(-1.0))
    }

    /// Where foot `leg` comes down when the body goes on from `phase`, `left` of the cycle later.
    fn landing(&self, leg: usize, phase: f32, left: f32) -> Vec3 {
        self.foot(leg, phase + left).at + self.velocity * (left * self.seconds)
    }

    /// How far the cycle at `phase` has the feet off where they are `drawn`, m² (module docs).
    fn off(&self, drawn: &[Foot], phase: f32, swing: f32) -> f32 {
        let off = |(l, d): (usize, &Foot)| {
            let now = self.foot(l, phase);
            let off = now.at.distance_squared(d.at);
            if now.down {
                return off;
            }
            let (left, gone) = self.air(l, phase);
            let time = if d.down { (2.0 * left / (left + gone)).min(1.0) } else { 1.0 };
            let lands = (self.landing(l, phase, left) - d.at).with_y(0.0).length_squared();
            off * swing * time + lands * (1.0 - time)
        };
        drawn.iter().enumerate().map(off).sum()
    }

    /// The feet on the ground that the cycle has in the air at `phase`: their index, the clip's seconds until they land and how
    /// much their way there lacks of a step's height.
    fn lifts(&self, drawn: &[Foot], phase: f32, tuning: &StepTuning) -> Vec<(usize, f32, f32)> {
        let lift = |(l, d): (usize, &Foot)| {
            let left = self.air(l, phase).0;
            let way = (self.landing(l, phase, left) - d.at).with_y(0.0).length();
            let height = (tuning.height * way).min(tuning.height_max) - self.foot(l, phase + 0.5 * left).at.y;
            // Over at the last sample in the air: none is left when the foot is down.
            let time = (left - 1.0 / f32::from(SAMPLES)) * self.seconds;
            (d.down && time > 0.0 && height > 0.0).then_some((l, time, height))
        };
        drawn.iter().enumerate().filter_map(lift).collect()
    }
}

/// Puts the leader lane at `time` and the others where they belong to it.
fn place(cx: &Cx<'_>, def: &PlayerNode, st: &mut super::PlayerState, lead: usize, time: f32) {
    let clip = &cx.clips[usize::from(mapped(cx.map, def.lanes[lead]))];
    for (k, (lane, &c)) in st.lanes.iter_mut().zip(&def.lanes).enumerate() {
        let t = if k == lead { time } else { sync_time(&cx.clips[usize::from(mapped(cx.map, c))], true, lane.time, clip, true, time) };
        (lane.time, lane.prev) = (t, t);
    }
}
