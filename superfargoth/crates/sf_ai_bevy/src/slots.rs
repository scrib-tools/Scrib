//! NPC slot use settings (`AI14d`, `docs/specs/ai-slots.md` sections 2-4): which claim tier a
//! directive's source claims at, and the `ai.slots.*` tunables the host's
//! [`sf_ai::slot_use::SlotUse`] steps read. The claim table and its priorities are the interaction
//! shell's; this crate names no interaction type, so the host maps a [`ClaimTier`] to its
//! priority (`interact.claim.priority_{ambient, schedule, quest}`).

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_ai::DirectiveSource;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

/// The claim priority tier a slot use asks at (ai-slots.md section 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClaimTier {
    /// The record's own routine.
    Ambient,
    /// A schedule window (and a memory goal or a free-time pick: they outrank the routine, never a
    /// script).
    Schedule,
    /// A script or a quest.
    Quest,
}

impl ClaimTier {
    /// The tier of a directive from `source` (reactions and fights never use slots: they are
    /// not directives that reach a slot use).
    #[must_use]
    pub const fn of(source: DirectiveSource) -> Self {
        match source {
            DirectiveSource::Record => Self::Ambient,
            // A free-time pick (AI27: a lamp round, a shelter) outranks the routine like a window.
            DirectiveSource::Schedule | DirectiveSource::Ambient | DirectiveSource::Reaction | DirectiveSource::Memory => {
                Self::Schedule
            }
            DirectiveSource::Script | DirectiveSource::Quest => Self::Quest,
        }
    }
}

/// `ai.slots.repick_s`: [`AiSlotSettings::repick_s`].
pub const SLOTS_REPICK_S: Def<f32> = def!(float "ai.slots.repick_s" = 30.0)
    .range(5.0, 600.0)
    .unit(Unit::Seconds)
    .help("Game seconds a slot use waits before it picks again (no slot, a refusal, a queue ticket's wait)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.slots.pose_blend_s`: [`AiSlotSettings::pose_blend_s`].
pub const SLOTS_POSE_BLEND_S: Def<f32> = def!(float "ai.slots.pose_blend_s" = 0.25)
    .range(0.05, 1.0)
    .unit(Unit::Seconds)
    .help("Blend into or out of a slot's pose loop when its set has no enter or exit clip (PoseBlend fallback), and between its clips, where it is the shortest one if the clip family's record lets that join settle (anim.join.settle_mps)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.slots.door_probe_m`: [`AiSlotSettings::door_probe_m`].
pub const SLOTS_DOOR_PROBE_M: Def<f32> = def!(float "ai.slots.door_probe_m" = 3.0)
    .range(1.0, 10.0)
    .unit(Unit::Meters)
    .help("How far ahead on its path a walking NPC looks for a closed swing door to open (about two strides)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.slots.seat_hips_m`: [`AiSlotSettings::seat_hips_m`].
pub const SLOTS_SEAT_HIPS_M: Def<f32> = def!(float "ai.slots.seat_hips_m" = 0.05)
    .range(-0.1, 0.3)
    .unit(Unit::Meters)
    .help("Height of a seated NPC's hip joint above the seat's top: higher if it sinks into the seat, lower if it floats")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// This module's live tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&SLOTS_REPICK_S, &SLOTS_POSE_BLEND_S, &SLOTS_DOOR_PROBE_M, &SLOTS_SEAT_HIPS_M];

/// Live slot use settings bound from [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiSlotSettings {
    pub repick_s: f32,
    pub pose_blend_s: f32,
    pub door_probe_m: f32,
    pub seat_hips_m: f32,
}

impl Default for AiSlotSettings {
    fn default() -> Self {
        Self {
            repick_s: SLOTS_REPICK_S.default_value(),
            pose_blend_s: SLOTS_POSE_BLEND_S.default_value(),
            door_probe_m: SLOTS_DOOR_PROBE_M.default_value(),
            seat_hips_m: SLOTS_SEAT_HIPS_M.default_value(),
        }
    }
}

/// Inserts [`AiSlotSettings`] (unless present) and binds the `ai.slots.*` [`TUNABLES`] to it.
pub fn add_slot_tunables(app: &mut App) {
    app.init_resource::<AiSlotSettings>();
    let _repick = app.add_tunable(&SLOTS_REPICK_S).bind_resource(|s: &mut AiSlotSettings, v| s.repick_s = v);
    let _blend = app.add_tunable(&SLOTS_POSE_BLEND_S).bind_resource(|s: &mut AiSlotSettings, v| s.pose_blend_s = v);
    let _probe = app.add_tunable(&SLOTS_DOOR_PROBE_M).bind_resource(|s: &mut AiSlotSettings, v| s.door_probe_m = v);
    let _hips = app.add_tunable(&SLOTS_SEAT_HIPS_M).bind_resource(|s: &mut AiSlotSettings, v| s.seat_hips_m = v);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_source_claims_at_its_tier() {
        assert_eq!(ClaimTier::of(DirectiveSource::Record), ClaimTier::Ambient);
        assert_eq!(ClaimTier::of(DirectiveSource::Schedule), ClaimTier::Schedule);
        assert_eq!(ClaimTier::of(DirectiveSource::Memory), ClaimTier::Schedule);
        assert_eq!(ClaimTier::of(DirectiveSource::Script), ClaimTier::Quest);
        assert_eq!(ClaimTier::of(DirectiveSource::Quest), ClaimTier::Quest);
    }
}
