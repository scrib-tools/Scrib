//! The first and the last step of a gait as states (foot-steps.md "Design of 3"): the parts of its clip around the loop, each a
//! distance-matched clip. A transition says where in its cycle the loop takes over (`TransitionSpec::at`), and whether the way
//! the body has left, or has gone, fits the part (`ConditionSpec::WayFits`). A body whose clip lacks the part lacks the state.

use sf_anim::Clip;

use super::{Cx, GraphInstance, mapped};
use crate::compiled::{CompiledGraph, NodeKind};
use crate::distance::time_at;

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
}
