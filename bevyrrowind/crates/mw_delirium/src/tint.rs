//! A physics tint on Delirium's partial ragdoll (`superfargoth/docs/specs/physics-tint.md`, `AN40b`): the legs and
//! pelvis play the clip exactly (keyframed, root motion and all), the upper body is Delirium's, held toward the clip
//! and pushed by hits; strength 1 is upstream's partial hold (`Hold ub=14`, `Follow ub=1`), the tint's dip lowers it.
//! Built on `delirium::partial::Partial` (`Mode::Legs`, upstream 0.7.0 "Partial ragdolls", our vendored copy, open
//! stand-in numbers), not on our own pinned-pelvis follow: the keyframed legs carry the weight that a bare pose follow
//! lacked (`AN38a`'s collapse).
//!
//! - [`TintAgent::new`]: one agent standing in the bind pose at the sim origin, facing +Y (sim = authoring axes),
//!   in its own floor world ([`crate::sim::FLOOR_HALF_M`]): the build the provider does off the frame (its pool).
//!   [`TintAgent::set_ground`] swaps that floor for the real world's triangles around the body (D4).
//! - [`TintAgent::start`]: the pooled agent moves to the clip's parts (one set of bodies, with the clip's velocity) and
//!   the partial ragdoll starts. [`TintAgent::follow`] feeds the clip each tick, [`TintAgent::set_strength`] the
//!   envelope, [`TintAgent::hit`] a blow, [`TintAgent::step`] one step and the health check.
//! - Sizes: the agent is the authored size; the host feeds the model pose unscaled (the actor's scale stays on its
//!   entity), so one pool serves every human actor (spec "Design", `AN40b`).
//!
//! A `Knocked` / `Stumbled` / `Fell` event is the host's promotion to the full takeover; `breaks` off (action
//! characters: combat owns their falls) keeps the legs on the clip whatever the blow.

use delirium::collision::Collision;
use delirium::msg::{self, Value};
use delirium::nm::Agent;
use delirium::partial::{Event, Mode, Partial};
use delirium::prelude::*;
use delirium::ragdoll::{Build, Ragdoll};
use sf_anim::tint::TintRegions;

use crate::Body;
use crate::ground::{Ground, Patch};
use crate::sim::{SpawnPose, spawn};
use crate::takeover::{Rules, velocity};

/// Delirium's partial hold on the upper body at strength 1 (`partial::STUMBLE_HOLD`, kv 127 = 14 in the open table, 0.9.3 numbering).
pub fn full_hold() -> f32 {
    delirium::partial::STUMBLE_HOLD()
}

/// The tint region of Delirium part `k` (`body::NAMES` order): the pelvis has none (always the clip's).
pub fn part_region(k: usize) -> TintRegions {
    match k {
        1..=3 => TintRegions::LEG_L,
        4..=6 => TintRegions::LEG_R,
        7..=10 => TintRegions::SPINE,
        11 | 12 => TintRegions::NECK,
        13..=16 => TintRegions::ARM_L,
        17..=20 => TintRegions::ARM_R,
        _ => TintRegions::EMPTY,
    }
}

/// Why a step needs the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TintStep {
    /// A part is not finite, runs away or sank under the floor: the tint failed.
    Failed,
    /// The partial ragdoll let go (`Knocked`, `Stumbled`, `Fell`): promote to the takeover.
    Fell(Event),
}

/// One pooled agent (module docs).
pub struct TintAgent {
    pub build: Build,
    pub world: Collision,
    pub agent: Agent,
    pub partial: Partial,
    /// The floor, sim z (the flat floor's; on the real ground, the bottom of its patch).
    pub floor: f32,
    /// The real world around the body (D4), once the host gave one ([`TintAgent::set_ground`]).
    pub ground: Ground,
    strength: f32,
}

/// How far under the floor a part may go before the tint counts as failed, m (a capsule radius).
// tunables: const (a safety margin of the health check, not a feel or cost knob)
const SINK_M: f32 = 0.1;

/// Speed past which a part counts as runaway, m/s (the takeover's own check).
// tunables: const (blow-up detection threshold, same as `Takeover::step`)
const RUNAWAY_MPS: f32 = 30.0;

impl TintAgent {
    /// Builds the agent (off the frame; was 5.7 ms on a 50 m floor, the floor being all of it).
    ///
    /// # Panics
    /// The character carries no build.
    pub fn new(body: &Body, seed: f32) -> TintAgent {
        let spawned = spawn(body, SpawnPose::Bind, None);
        let doll = Ragdoll::new(&spawned.build, &spawned.frames, Vec3::ZERO);
        let agent = Agent::new(&spawned.build, doll, Quat::IDENTITY, seed);
        let mut world = Collision::default();
        world.add_floor(0.0, 0.0, 0.0, crate::sim::FLOOR_HALF_M, 0);
        TintAgent { build: spawned.build, world, agent, partial: Partial::new(Mode::Legs), floor: 0.0, ground: Ground::default(), strength: 1.0 }
    }

    /// Starts the tint at `parts` (sim space, one frame per part), moving from `previous` (`dt` earlier) when known;
    /// `breaks`: a hard blow or a large drift lets the legs go (promotion).
    pub fn start(&mut self, parts: &[Transform], previous: Option<(&[Transform], f32)>, breaks: bool) {
        let max = Rules::default().max_velocity;
        for (k, p) in parts.iter().enumerate().take(self.build.parts.len()) {
            let (v, w) = previous.filter(|(p, dt)| p.len() == parts.len() && *dt > 1e-4).map_or((Vec3::ZERO, Vec3::ZERO), |(prev, dt)| velocity(&prev[k], p, dt, max));
            self.agent.doll.set_body(k, p.translation, p.rotation, v, w);
        }
        self.follow(parts);
        self.partial = Partial::new(Mode::Legs);
        self.partial.keep_running = false;
        self.partial.breaks = breaks;
        self.partial.start(&mut self.agent);
        self.strength = 1.0;
    }

    /// The real world around the body (sim space) in place of the pool's flat floor (D4); a part under the patch's
    /// bottom then fails the tint (it left the known world). Whether it loaded (an empty patch keeps the floor).
    pub fn set_ground(&mut self, patch: &Patch) -> bool {
        let loaded = self.ground.load(&mut self.world, patch);
        if let Some(bottom) = self.ground.bottom().filter(|_| loaded) {
            self.floor = bottom;
        }
        loaded
    }

    /// Adopts a collision world built off the frame from a patch ([`crate::ground::build`]) in place of its own (the
    /// pool's flat floor, or the last patch).
    pub fn adopt_ground(&mut self, world: Collision, ground: Ground) {
        self.world = world;
        self.ground = ground;
        if let Some(bottom) = self.ground.bottom() {
            self.floor = bottom;
        }
    }

    /// Where the host should take a new patch (sim space): the pelvis once it moved half a patch (root motion carries a
    /// tinted body along); `None` inside it or on the flat floor.
    pub fn ground_wanted(&self) -> Option<Vec3> {
        self.ground.wants(self.agent.doll.frames().next()?.translation)
    }

    /// The clip's parts this tick (sim space): the legs' keyframes and the upper body's target.
    pub fn follow(&mut self, parts: &[Transform]) {
        self.agent.incoming.clear();
        self.agent.incoming.extend_from_slice(parts);
    }

    /// The envelope's strength (1 = the partial hold): the share of the upper body's muscle gain (its stiffness
    /// scales by the square root: Delirium's effector strength is stiffness squared).
    ///
    /// # Panics
    /// Delirium refuses `setStiffness` (never with these parameters).
    pub fn set_strength(&mut self, strength: f32) {
        let s = strength.clamp(0.0, 1.0);
        if (s - self.strength).abs() < 1e-3 || !self.partial.animating() {
            return;
        }
        self.strength = s;
        // Strength is the PD gain's share (Delirium's effector strength = stiffness squared): stiffness by its root.
        let hold = full_hold() * s.sqrt();
        for h in self.agent.hold.iter_mut().filter(|h| h.0 == "ub") {
            h.1 = hold;
        }
        // The hold only raises an effector's strength; the stiffness sets it (both scale together).
        let mut st = std::mem::take(&mut self.agent.msgs);
        let params = [("bodyStiffness", Value::Float(hold)), ("mask", Value::Str("ub".into())), ("damping", Value::Float(1.0))];
        let r = msg::send(&mut self.agent, &self.build, &self.world, &mut st, "setStiffness", &params);
        self.agent.msgs = st;
        r.expect("setStiffness");
    }

    /// A blow: `impulse` (N s, sim space) on part `part` at `at`; `Some` when it breaks the partial ragdoll.
    pub fn hit(&mut self, part: usize, at: Vec3, impulse: Vec3) -> Option<TintStep> {
        self.agent.doll.impulse(part, at, impulse);
        self.partial.hit(&mut self.agent, impulse.length()).map(TintStep::Fell)
    }

    /// One step of `dt` s.
    pub fn step(&mut self, dt: f32) -> Option<TintStep> {
        let event = self.partial.step(&mut self.agent, dt, false);
        self.agent.step(&self.build, &self.world, dt, &[], &[]);
        let n = self.build.parts.len();
        let bad = (0..n).any(|k| {
            let (v, _) = self.agent.doll.vel(k);
            v.length() > RUNAWAY_MPS || !v.is_finite()
        }) || self.agent.doll.frames().any(|f| !f.translation.is_finite() || !f.rotation.is_finite() || f.translation.z < self.floor - SINK_M);
        if bad {
            return Some(TintStep::Failed);
        }
        match event {
            Some(e @ (Event::Knocked | Event::Stumbled | Event::Fell)) => Some(TintStep::Fell(e)),
            _ => None,
        }
    }

    /// The parts now (sim space).
    pub fn frames(&self) -> Vec<Transform> {
        self.agent.doll.frames().collect()
    }

    /// Stops the partial ragdoll (before the agent is dropped or handed to a takeover).
    pub fn stop(&mut self) {
        self.partial.stop(&mut self.agent);
    }
}
