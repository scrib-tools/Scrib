//! A thrown or falling thing that hits someone costs them health and is an attack of whoever threw it (`IN36`): the
//! host's side of `sf_interaction_bevy::CharacterStruck`, which decides that a hit hurts and how much
//! (`interact.impact.*`, off until its look).
//!
//! - **Health**: the hit's damage off the victim's sheet, never below 0; a deadly one depletes it, and the vitals glue
//!   ends the life as for any other loss. No armour, no weapon skill. An NPC's sheet is on its own entity, the player's
//!   on its character, not on the body that was hit.
//! - **Blame**: one [`AiDamaged`] by the thrower's body, as a blow's (`sf_ai_bevy::damage`): the victim turns to them
//!   and the crime witnesses file the assault. What nobody threw (a crate knocked off a shelf) hurts without blame.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::on_message;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use sf_ai_bevy::{AiDamaged, AiPerceptionSystems, Perceivable};
use sf_interaction_bevy::CharacterStruck;
use sf_interaction_bevy::sf_interaction::UserKey;
use sf_stats_bevy::sf_stats::{CauseKind, Role, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatSystems, StatTableRes, Stats};
use sf_tunables_bevy::rest::when;

use crate::cast::harm::body_of;

pub fn add(app: &mut App) {
    app.add_message::<CharacterStruck>().add_message::<AiDamaged>().add_message::<StatCommand>().add_systems(
        FixedUpdate,
        hurt.before(StatSystems::Apply).before(AiPerceptionSystems::Damage).run_if(resource_exists::<StatTableRes>).run_if(when(on_message::<CharacterStruck>)),
    );
}

/// Each strike as a health loss and an attack (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn hurt(
    mut struck: MessageReader<CharacterStruck>,
    table: Res<StatTableRes>,
    bodies: Query<(Entity, Option<&Perceivable>), With<PlayerBody>>,
    players: Query<(&PlayerCharacter, &Stats)>,
    actors: Query<(Entity, &Stats), Without<PlayerCharacter>>,
    mut stats: MessageWriter<StatCommand>,
    mut damaged: MessageWriter<AiDamaged>,
) {
    let Some(health) = table.0.role(Role::Health) else {
        struck.clear();
        return;
    };
    for hit in struck.read() {
        let sheet = if bodies.contains(hit.entity) {
            players.iter().find(|(p, _)| p.key == HOST_KEY).map(|(_, s)| s)
        } else {
            actors.get(hit.entity).ok().map(|(_, s)| s)
        };
        let Some(sheet) = sheet else { continue };
        let max = sheet.view(&table.0).max(health);
        let by = match hit.culprit {
            Some(UserKey::Player(key)) => body_of(key, bodies.iter()),
            Some(UserKey::Actor(key)) => actors.iter().find(|(_, s)| s.owner == StatOwner::Actor(key)).map(|(e, _)| e),
            _ => None,
        };
        let loss = StatOp::PoolAdjust { pool: health, delta: -hit.amount, below_zero: false, above_max: false };
        stats.write(StatCommand::new(sheet.owner, CauseKind::Combat, vec![loss]));
        let harm = if max > 0.0 { hit.amount / max } else { 0.0 };
        damaged.write(AiDamaged { victim: hit.entity, by, at: hit.point, harm });
    }
}

#[cfg(test)]
#[path = "struck_tests.rs"]
mod tests;
