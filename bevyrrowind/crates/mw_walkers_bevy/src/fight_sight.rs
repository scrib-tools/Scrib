//! The Morrowind Fight rating as on-sight hostility (`MA10a`; ai-combat.md "Morrowind mapping (MA10)").
//!
//! An actor whose Fight rating makes it aggressive toward the player (`mw_ai::engages_on_sight`: `OpenMW`'s
//! `isAggressive` with the `engageCombat` gates) and who has noticed the player (its awareness band is
//! `Alerted`, the sight check passed) becomes hostile to the player with [`HostileReason::Rating`]. `AI15c`'s fighter
//! glue then makes it engage. Modern and Classic rules share this rule (bandits, creatures and daedra are hostile by
//! content intent). Who runs instead is [`crate::flee_rating`]'s; an actor in flight from the player is not made hostile again.
//!
//! - **On watch** ([`watch_whom_it_would_fight`]): sight and footsteps of a target an actor has no concern about never
//!   raise its awareness, so an actor that would attack the player from where it stands is [`AiWatchful`] ([`Aggressive`]
//!   marks the ones this rule put on watch; a guard's own watch is not touched).
//! - **Fighters**: an actor near a drawn weapon is an action character without a `Mover`; the rule reads either body.
//! - **Input**: [`FightSetting`], put on a placed actor by [`crate::walkers`]'s `attach` from its record (`AiData`
//!   Fight, creature or NPC, the record's disposition as a start). From then on the RPG layer keeps
//!   [`FightSetting::fight`] at the *modified* Fight of the actor's stats sheet (scripts' `SetFight` and `ModFight`, a
//!   taunt; [`FightSetting::flee`] at its Flee), in [`FightSettingSystems`], so whom a script angers is put on watch and attacks on sight, a creature too.
//!   The sheets apply their commands later in the tick than sight runs, so a change counts from the next tick on.
//! - **Disposition**: an NPC's is its *derived* disposition toward the player, a creature's is 50, as `OpenMW`'s
//!   aggression check reads it (`apps/openmw/mwmechanics/combat.cpp` `getFightTerm`, called by `isAggressive`, master
//!   34994ca6: `isNpc() ? getDerivedDisposition(actor) : 50`, clamped 0..=100). The RPG layer keeps
//!   [`FightSetting::disposition`] derived each tick in [`FightSettingSystems`] (`mw_rpg_bevy` `fight_disposition`):
//!   race, Personality, faction standing, bounty and `ModDisposition` count, so a town NPC with a low record value
//!   and a well-liked player does not attack on sight.
//! - **Gates not modelled yet**: followers and escorts (`observer_player_side`), a magically hidden player, a dead
//!   target; a dead observer is skipped.
//! - Tunables: none (`OpenMW`'s GMST ratings, read from the records: [`FightGmst::from_db`]).

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use mw_ai::settings::{EngageGates, FightGmst, FightInput, aggro_distance_units, engages_on_sight};
use sf_ai::{AwarenessBand, HostileReason, PerceptTarget};
use sf_action_bevy::ActionBody;
use sf_ai_bevy::{
    AiActor, AiAwareness, AiCombatConfig, AiCombatSystems, AiFlight, AiHostilities, AiPerceptClock, AiPerceptionSystems, AiWatchful, Perceivable,
    PerceivablePose,
};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;

use crate::physics::Dead;
use crate::walkers::WalkerContent;

/// What the on-sight rule reads of an actor.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FightSetting {
    /// The Fight rating: the record's at spawn (AIDT, 0..=255 as the ESM stores it), then the modified one of the
    /// actor's stats sheet, which the RPG layer writes (module docs, "Input"); a script may take it out of that range.
    pub fight: i32,
    /// The Flee rating ([`crate::flee_rating`]): the record's at spawn, then the sheet's modified one, as Fight.
    pub flee: i32,
    /// The disposition toward the player, 0..=100 (a creature counts as 50): the record's value at spawn, then the
    /// derived one the RPG layer writes (module docs, "Disposition").
    pub disposition: i32,
    /// An NPC (`false`: a creature).
    pub npc: bool,
    /// The actor swims or flies (the aggro distance ignores height).
    pub ignore_height: bool,
}

/// Put on watch by its Fight rating (module docs, "On watch"): the [`AiWatchful`] on this actor is this rule's.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Aggressive;

/// An actor's body: a walker's mover, or a fighter's action body.
pub(crate) type Body = (Option<&'static Mover>, Option<&'static ActionBody>);

pub(crate) fn feet((mover, action): (Option<&Mover>, Option<&ActionBody>)) -> Option<WorldPos> {
    mover.map(|m| m.loco.position).or_else(|| action.map(|a| a.loco.position))
}

/// What writes [`FightSetting`]: before the rule puts anyone on watch, so before the tick's sight checks.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FightSettingSystems;

/// The on-sight rule's verdict: after sight, before the combat drive.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FightSightSystems;

/// Adds the on-sight rule, after sight and before the combat drive reads the hostilities.
pub fn add(app: &mut App) {
    app.configure_sets(FixedUpdate, FightSightSystems.in_set(sf_ai_bevy::AiThinkSystems).after(AiPerceptionSystems::Sight).before(AiCombatSystems))
        .configure_sets(FixedUpdate, FightSettingSystems.before(AiPerceptionSystems::Sight))
        .add_systems(FixedUpdate, watch_whom_it_would_fight.in_set(sf_ai_bevy::AiThinkSystems).after(FightSettingSystems).before(AiPerceptionSystems::Sight))
        .add_systems(FixedUpdate, hostile_on_sight.in_set(FightSightSystems));
    crate::flee_rating::add(app);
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

/// Puts an actor that would attack the player from here on watch, and takes it off again (module docs, "On watch").
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
fn watch_whom_it_would_fight(
    mut commands: Commands,
    content: Option<Res<WalkerContent>>,
    mut gmst: Local<Option<FightGmst>>,
    players: Query<(&Perceivable, &PerceivablePose)>,
    actors: Query<(Entity, Body, &FightSetting, Has<AiWatchful>, Has<Aggressive>), Without<Dead>>,
) {
    let Some(player) = players.iter().find(|(p, _)| matches!(p.target, PerceptTarget::Player(_))).map(|(_, pose)| pose.feet) else { return };
    let gmst = *gmst.get_or_insert_with(|| content.as_ref().map_or_else(FightGmst::default, |c| FightGmst::from_db(&c.db)));
    for (entity, body, setting, watchful, ours) in &actors {
        let Some(at) = feet(body) else { continue };
        let d = aggro_distance_units(bevy_math::Vec3::ZERO, at.delta_f32(player), setting.ignore_height);
        let would = hostile_on_sight_of(setting, d, true, &gmst);
        if would && !watchful {
            commands.entity(entity).insert((AiWatchful, Aggressive));
        } else if !would && ours {
            commands.entity(entity).remove::<(AiWatchful, Aggressive)>();
        }
    }
}

#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
fn hostile_on_sight(
    content: Option<Res<WalkerContent>>,
    clock: Res<AiPerceptClock>,
    cfg: Res<AiCombatConfig>,
    mut hostilities: ResMut<AiHostilities>,
    mut gmst: Local<Option<FightGmst>>,
    players: Query<(&Perceivable, &PerceivablePose)>,
    actors: Query<(&AiActor, &AiAwareness, Body, &FightSetting, Option<&AiFlight>), Without<Dead>>,
) {
    let Some((target, pose)) = players.iter().find(|(p, _)| matches!(p.target, PerceptTarget::Player(_))).map(|(p, pose)| (p.target, pose))
    else {
        return;
    };
    let gmst = *gmst.get_or_insert_with(|| content.as_ref().map_or_else(FightGmst::default, |c| FightGmst::from_db(&c.db)));
    let now = clock.clock();
    for (actor, meter, body, setting, flight) in &actors {
        if flight.is_some_and(|f| f.flees(target)) || meter.0.band(target) != AwarenessBand::Alerted || hostilities.hostile(actor.0, target) {
            continue;
        }
        let Some(at) = feet(body) else { continue };
        let d = aggro_distance_units(bevy_math::Vec3::ZERO, at.delta_f32(pose.feet), setting.ignore_height);
        if hostile_on_sight_of(setting, d, true, &gmst) {
            let _ = hostilities.entry(actor.0).add(target, HostileReason::Rating, now, &cfg.0);
        }
    }
}
