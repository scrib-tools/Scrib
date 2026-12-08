//! The body over its feet (locomotion.md "Hips, lean and spring"): how far the hips follow the feet
//! ([`OpSpec::FootPlacement`](crate::asset::OpSpec::FootPlacement) `keep_length`, `stretch`).
//!
//! After Overgrowth (Apache-2.0, commit 245fe48, `Source/Objects/movementobject.cpp` `DoHipIK`): the hips go where each leg has
//! the length its animation gives it, on average. Ours stays within what the planted legs reach and the graph's own limits,
//! and only ever raises the hips from where the lowest foot would pull them.

use glam::Vec3;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};

/// `anim.body.hips`: [`BodyTuning::hips`]. Off by default: walking uphill the body bobs a few mm more per step with
/// it (measured, locomotion.md "Hips, lean and spring").
pub const BODY_HIPS: Def<bool> = def!(bool "anim.body.hips" = false)
    .help("On uneven ground the hips go where the legs keep their animated length (off: down to the lowest foot)")
    .source(Source::Reference("Overgrowth 245fe48 DoHipIK; locomotion.md \"Hips, lean and spring\""))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The body's live tunables (`anim.body.*`).
pub const BODY_TUNABLES: &[&dyn AnyDef] = &[&BODY_HIPS];

/// [`BODY_TUNABLES`] as set now, over every graph's own numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyTuning {
    /// `keep_length` of every graph counts (off: 0).
    pub hips: bool,
}

impl Default for BodyTuning {
    fn default() -> Self {
        Self { hips: BODY_HIPS.default_value() }
    }
}

/// How far a limb's root at `hip` has to rise for the limb to be `length` long to `target`; as far as it gets when the
/// target is further than that to the side.
pub(crate) fn rise_to_length(hip: Vec3, target: Vec3, length: f32) -> f32 {
    let d = Vec3::new(target.x - hip.x, 0.0, target.z - hip.z).length();
    target.y - hip.y + if d < length { (length * length - d * d).sqrt() } else { 0.0 }
}

/// What the hips make of a girdle's legs: gathered leg by leg ([`LegLengths::add`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LegLengths {
    sum: f32,
    count: f32,
    /// The highest rise at which every leg that carries the body keeps to its share of stretch, and to its reach.
    stretched: f32,
    reached: f32,
}

impl Default for LegLengths {
    fn default() -> Self {
        Self { sum: 0.0, count: 0.0, stretched: f32::INFINITY, reached: f32::INFINITY }
    }
}

impl LegLengths {
    /// A leg from `hip` whose animated foot is at `foot` and goes to `target`; `reach` is its longest. `carries` is how much
    /// of the body it has (1 planted, 0 in mid-swing): a swinging leg holds the hips `slack` lower only, so that its limit
    /// comes back as the foot comes down and not in the frame it lands.
    pub(crate) fn add(&mut self, hip: Vec3, foot: Vec3, target: Vec3, reach: f32, (carries, slack): (f32, f32), stretch: f32) {
        let length = hip.distance(foot).min(reach);
        self.sum += rise_to_length(hip, target, length);
        self.count += 1.0;
        let free = (1.0 - carries) * slack;
        self.stretched = self.stretched.min(rise_to_length(hip, target, length + stretch * (reach - length)) + free);
        self.reached = self.reached.min(rise_to_length(hip, target, reach) + free);
    }

    /// The girdle's goal and the bound of its spring, `keep` of the way from the lowest foot's (`goal`, `cap`): never under them.
    pub(crate) fn fit(&self, keep: f32, goal: f32, cap: f32) -> (f32, f32) {
        if keep <= 0.0 || self.count == 0.0 {
            return (goal, cap);
        }
        let mean = (self.sum / self.count).min(self.stretched);
        let to = |from: f32, to: f32| if to > from { if keep >= 1.0 { to } else { from + keep * (to - from) } } else { from };
        (to(goal, mean), to(cap, self.reached))
    }
}

/// How much of the body a foot `height` over where it stands is about to carry, 0-1: all of it on the ground, none from `land` on.
pub(crate) fn landing_share(height: f32, land: f32) -> f32 {
    let x = if land > 0.0 { (height / land).clamp(0.0, 1.0) } else { f32::from(height > 0.0) };
    1.0 - x * x * (3.0 - 2.0 * x)
}
