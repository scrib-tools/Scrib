//! The Morrowind Fight rating as on-sight hostility (`MA10a`; ai-combat.md "Morrowind mapping (MA10)").
//!
//! An actor whose Fight rating makes it aggressive toward the player (`mw_ai::engages_on_sight`: `OpenMW`'s
//! `isAggressive` with the `engageCombat` gates) and who has noticed the player (its awareness band is
//! `Alerted`, the sight check passed) becomes hostile to the player with [`HostileReason::Rating`]. `AI15c`'s fighter
//! glue then makes it engage. Modern and Classic rules share this rule (bandits, creatures and daedra are hostile by
//! content intent); only the flight differs, and morale (bravery from the Flee rating, `MA4f`'s `wants_to_flee`) waits
//! for `AI37a`, so nothing here reads Flee.
//!
//! - **Input**: [`FightSetting`], put on a placed actor by [`crate::walkers`]'s `attach` from its record (`AiData`
//!   Fight, base disposition, creature or NPC). The game's modified Fight (scripts' `SetFight`, persuasion) lives in
//!   the stats sheet; reading it here is left (the record is the base value).
//! - **Gates not modelled yet**: followers and escorts (`observer_player_side`), a magically hidden player, a dead
//!   target; a dead observer is skipped.
//! - Tunables: none (`OpenMW`'s GMST ratings, read from the records: [`FightGmst::from_db`]).

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use mw_ai::settings::{EngageGates, FightGmst, FightInput, aggro_distance_units, engages_on_sight};
use sf_ai::{AwarenessBand, HostileReason, PerceptTarget};
use sf_ai_bevy::{AiActor, AiAwareness, AiCombatConfig, AiCombatSystems, AiHostilities, AiPerceptClock, AiPerceptionSystems, Perceivable, PerceivablePose};
use sf_controller_bevy::Mover;

use crate::physics::Dead;
use crate::walkers::WalkerContent;

/// An actor's record values the on-sight rule reads.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FightSetting {
    /// AIDT Fight, 0..=255 as the ESM stores it.
    pub fight: i32,
    /// The base disposition toward the player (NPCs; a creature counts as 50).
    pub disposition: i32,
    /// An NPC (`false`: a creature).
    pub npc: bool,
    /// The actor swims or flies (the aggro distance ignores height).
    pub ignore_height: bool,
}

/// Adds the on-sight rule, after sight and before the combat drive reads the hostilities.
pub fn add(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        hostile_on_sight.after(AiPerceptionSystems::Sight).before(AiCombatSystems),
    );
}

/// One actor's on-sight verdict toward the player at `distance_units`, `noticed` its sight check passed.
pub fn hostile_on_sight_of(s: &FightSetting, distance_units: f32, noticed: bool, gmst: &FightGmst) -> bool {
    let input = FightInput {
        fight: s.fight,
        observer_npc: s.npc,
        disposition: s.disposition,
        distance_units,
        in_combat_with_target: false,
        aggression_capable: true,
        target_npc: true,
        target_werewolf: false,
        target_is_player: true,
        pc_known_werewolf: false,
    };
    let gates = EngageGates {
        either_dead: false,
        target_hidden: false,
        can_fight: true,
        target_player_side: true,
        observer_player_side: false,
        sees_target: noticed,
    };
    engages_on_sight(&input, &gates, gmst)
}

#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
fn hostile_on_sight(
    content: Option<Res<WalkerContent>>,
    clock: Res<AiPerceptClock>,
    cfg: Res<AiCombatConfig>,
    mut hostilities: ResMut<AiHostilities>,
    mut gmst: Local<Option<FightGmst>>,
    players: Query<(&Perceivable, &PerceivablePose)>,
    actors: Query<(&AiActor, &AiAwareness, &Mover, &FightSetting), Without<Dead>>,
) {
    let Some((target, pose)) = players.iter().find(|(p, _)| matches!(p.target, PerceptTarget::Player(_))).map(|(p, pose)| (p.target, pose))
    else {
        return;
    };
    let gmst = *gmst.get_or_insert_with(|| content.as_ref().map_or_else(FightGmst::default, |c| FightGmst::from_db(&c.db)));
    let now = clock.clock();
    for (actor, meter, mover, setting) in &actors {
        if meter.0.band(target) != AwarenessBand::Alerted || hostilities.hostile(actor.0, target) {
            continue;
        }
        let d = aggro_distance_units(bevy_math::Vec3::ZERO, mover.loco.position.delta_f32(pose.feet), setting.ignore_height);
        if hostile_on_sight_of(setting, d, true, &gmst) {
            let _ = hostilities.entry(actor.0).add(target, HostileReason::Rating, now, &cfg.0);
        }
    }
}
