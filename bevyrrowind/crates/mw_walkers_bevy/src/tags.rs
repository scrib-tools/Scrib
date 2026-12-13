//! What every NPC user of the interaction shell is (its user tag) and how strongly its directive claims (the priority of
//! its source): shared by the slot uses, the lamp round, the door pass, the errands and the activities.

use bevy_math::Vec3;
use sf_ai::DirectiveSource;
use sf_ai_bevy::ClaimTier;
use sf_interaction_bevy::InteractionSettings;
use sf_interaction_bevy::sf_interaction::{Frame, TagId};

/// The user tag of every NPC slot user: the slots' `users` filters (Morrowind's swing doors) test
/// it. The same string as `mw_interaction::defs::USER_NPC` (a data name, not a tunable).
pub const NPC_USER_TAG: &str = "npc";

/// `local`, a point of `object`'s frame, in the world.
pub(crate) fn point_in(object: &Frame, local: Vec3) -> Vec3 {
    object.translation + object.rotation * local
}

/// The claim priority of a directive from `source`.
pub(crate) fn priority_of(source: DirectiveSource, settings: &InteractionSettings) -> u8 {
    let p = &settings.0;
    match ClaimTier::of(source) {
        ClaimTier::Ambient => p.priority_ambient,
        ClaimTier::Schedule => p.priority_schedule,
        ClaimTier::Quest => p.priority_quest,
    }
}

/// The tags of an NPC user.
pub(crate) fn npc_tags() -> impl Iterator<Item = TagId> {
    std::iter::once(TagId::of(NPC_USER_TAG))
}
