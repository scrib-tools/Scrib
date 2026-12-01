//! NPCs perceive the hits they take (`MA15b`; ai.md "Stimuli" Damage): each landed hit
//! (`sf_combat_bevy::HitLanded`) is one [`AiDamaged`] for its defender, blamed on the hit's credit
//! (the attacker for a weapon hit). Combat never depends on the AI; this module, like the combat
//! noise (`mw_player_bevy::combat_noise`), is the game reading combat's events for perception.
//!
//! - **Order**: `FixedUpdate`, after `CombatSystems::Apply` and before
//!   [`AiPerceptionSystems::Damage`], which this orders after the combat step: a hit alerts its
//!   defender toward the attacker on the tick it lands, and forces the defender's sight check on
//!   the next tick (the hit's noise is heard on the next tick too).
//! - A defender without perception (the player, a level's dummies) is skipped by the AI system.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use sf_ai_bevy::{AiDamaged, AiPerceptionSystems};
use sf_combat_bevy::{CombatSystems, HitLanded};

/// Adds the bridge (needs `AiSightPlugin`, added by [`crate::sight::add`], for [`AiDamaged`]).
pub fn add(app: &mut App) {
    app.configure_sets(FixedUpdate, AiPerceptionSystems::Damage.after(CombatSystems::Apply))
        .add_systems(
            FixedUpdate,
            report_hits
                .after(CombatSystems::Apply)
                .before(AiPerceptionSystems::Damage)
                .run_if(resource_exists::<Messages<HitLanded>>),
        );
}

/// One landed hit as damage to perception.
pub fn hurt(hit: &HitLanded) -> AiDamaged {
    AiDamaged { victim: hit.defender, by: hit.credit, at: hit.point }
}

/// This tick's landed hits, reported to the defenders' perception.
fn report_hits(mut hits: MessageReader<HitLanded>, mut out: MessageWriter<AiDamaged>) {
    out.write_batch(hits.read().map(hurt));
}
