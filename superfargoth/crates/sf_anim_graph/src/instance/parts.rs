//! The first and the last step of a gait as states (foot-steps.md "Design of 3"): the parts of its clip around the loop, each a
//! distance-matched clip. A transition says where in its cycle the loop takes over (`TransitionSpec::at`), and whether the way
//! the body has left, or has gone, fits the part (`ConditionSpec::WayFits`). A body whose clip lacks the part lacks the state.

use sf_anim::Clip;

use super::{Cx, GraphInstance, NodeState, UpdateInputs, mapped};
use crate::compiled::{CompiledGraph, Condition, Machine, NodeKind};
use crate::distance::time_at;
use crate::sync::{loop_span, phase};

/// A part goes the body's way when its root goes this much of its own way along it: the cosine of 45 degrees, half of the
/// quarter turn between two directions a gait is authored for.
const ALONG: f32 = std::f32::consts::FRAC_1_SQRT_2; // tunables: const (geometry)

/// The nodes a transition entered (`from..to`) and the part of the cycle their looping players begin at.
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    from: usize,
    to: usize,
    at: f32,
}

impl Entry {
    pub(super) fn of(&self, node: usize) -> Option<f32> {
        (self.from..self.to).contains(&node).then_some(self.at)
    }
}

/// The state (`from..to`) whose loops fit their strides to a stop ahead, and the factor on their pace.
#[derive(Clone, Copy, Debug)]
pub(super) struct Fit {
    from: usize,
    to: usize,
    pace: f32,
}

impl Fit {
    pub(super) fn of(&self, node: usize) -> f32 {
        if (self.from..self.to).contains(&node) { self.pace } else { 1.0 }
    }
}

/// The factor on the pace of a cycle now at `now` that has `cycles` to go, so that it ends at `want`: 1 where `most` more or
/// less does not bring it `within` that (a stride is not changed for nothing).
fn fitting(now: f32, want: f32, within: f32, cycles: f32, most: f32) -> f32 {
    if cycles <= 0.0 {
        return 1.0;
    }
    let off = (want - now - cycles + 0.5).rem_euclid(1.0) - 0.5;
    if off.abs() - within > most * cycles { 1.0 } else { 1.0 + (off / cycles).clamp(-most, most) }
}

/// How far two parts of a cycle are apart, the short way round.
pub(super) fn apart(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(1.0);
    d.min(1.0 - d)
}

/// Whether the way `value` lies on `clip`'s distance curve, within the first `share` of its moving time, for a body going `along`.
fn fits(clip: &Clip, curve: usize, value: f32, share: f32, along: glam::Vec3) -> bool {
    let Some(values) = clip.curves.get(curve).map(|c| &c.values) else { return false };
    let (Some(&first), Some(&last)) = (values.first(), values.last()) else { return false };
    let at = |v: f32| time_at(values, clip.rate, clip.duration, v);
    let way = clip.root_delta(0.0, clip.duration).translation.with_y(0.0);
    (first..last).contains(&value) && at(value) <= share * at(last) && way.dot(along.with_y(0.0)) >= ALONG * way.length() * along.with_y(0.0).length()
}

impl GraphInstance {
    /// A transition goes to the state at `node`: its looping players begin `at`, those of a machine under it too, whichever of
    /// its states this update picks.
    pub(super) fn enter_at(&mut self, g: &CompiledGraph, node: u32, at: Option<f32>) {
        let (from, to) = (node as usize, g.nodes[node as usize].subtree_end as usize);
        match at {
            Some(at) => self.entry = Some(Entry { from, to, at }),
            // Another switch into the same nodes in this update.
            None if self.entry.is_some_and(|e| (e.from, e.to) == (from, to)) => self.entry = None,
            None => {}
        }
    }

    pub(super) fn way_fits(&self, cx: &Cx<'_>, node: u32, share: f32) -> bool {
        let NodeKind::Player(p) = &cx.g.nodes[node as usize].kind else { return false };
        p.distance.is_some_and(|d| fits(&cx.clips[usize::from(mapped(cx.map, p.lanes[0]))], usize::from(d.curve), self.params.value(d.value), share, self.going))
    }

    /// On the way to a stop ([`UpdateInputs::stop`]) a gait lengthens or shortens its strides a little, so that its feet are where
    /// the state of its last step wants them ([`Condition::PhaseNear`]) as the way left comes to that step's own.
    pub(super) fn fit_strides(&mut self, cx: &Cx<'_>, inputs: &UpdateInputs<'_>) {
        let before = self.fit.take();
        let (most, speed) = (inputs.steps.fit_pace, inputs.velocity.with_y(0.0).length());
        let Some((way, coast)) = inputs.stop.filter(|_| most > 0.0 && speed > 0.0) else { return };
        for n in 0..cx.g.nodes.len() {
            let (NodeKind::StateMachine(m), NodeState::Machine(ms)) = (&cx.g.nodes[n].kind, &self.nodes[n]) else { continue };
            let node = m.states[usize::from(ms.current)].node;
            let Some((want, within, length)) = self.last_step(cx, m, ms.current, ms.state_time) else { continue };
            let Some(k) = self.dominant(cx.g, node) else { continue };
            let (NodeKind::Player(def), NodeState::Player(st)) = (&cx.g.nodes[k].kind, &self.nodes[k]) else { continue };
            let lane = &st.lanes[st.leader];
            let clip = &cx.clips[usize::from(mapped(cx.map, def.lanes[st.leader]))];
            let (a, e) = loop_span(clip, def.looping);
            // Cycles a meter, as the last update played without its own factor.
            let rate = lane.speed / before.map_or(1.0, |f| f.of(k)) / (e - a).max(1e-6) / speed;
            let cycles = (way - coast.min(length)) * rate;
            let pace = fitting(phase(clip, def.looping, lane.time), want, within, cycles, most);
            self.fit = Some(Fit { from: node as usize, to: cx.g.nodes[node as usize].subtree_end as usize, pace });
            return;
        }
    }

    /// The last step the state `current` of `m` would take now if its feet and the way left were right: the point of the cycle it
    /// wants, within what, and its own way, meters.
    fn last_step(&self, cx: &Cx<'_>, m: &Machine, current: u16, time: f32) -> Option<(f32, f32, f32)> {
        m.transitions.iter().filter(|t| t.from == Some(current)).find_map(|t| {
            let near = t.when.iter().find_map(|c| if let Condition::PhaseNear(x, within) = *c { Some((x, within)) } else { None })?;
            let part = t.when.iter().find_map(|c| if let Condition::WayFits { node, .. } = *c { Some(node) } else { None })?;
            let NodeKind::Player(p) = &cx.g.nodes[part as usize].kind else { return None };
            let values = &cx.clips[usize::from(mapped(cx.map, p.lanes[0]))].curves.get(usize::from(p.distance?.curve))?.values;
            let node = m.states[usize::from(current)].node;
            let others = t.when.iter().filter(|c| !matches!(c, Condition::PhaseNear(..) | Condition::WayFits { .. }));
            let length = values.last()? - values.first()?;
            others.into_iter().all(|c| self.holds(cx, node, time, c)).then_some((near.0, near.1, length))
        })
    }
}
