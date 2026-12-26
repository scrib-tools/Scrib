//! Flight by the actor's Flee and health (`AI37`; ai-adapter.md "Flee"): an actor nobody gave a temperament (a creature,
//! an NPC of a class without a row, everyone under the Classic rule) runs from an enemy when `OpenMW`'s flee rating says so
//! ([`flee_rating`], [`wants_to_flee`]: `apps/openmw/mwmechanics/aicombataction.cpp` 457-503, 5f3aafb). Who has a
//! temperament answers by it alone (a guard fights).
//!
//! - **When** ([`flee_by_rating`]): each fixed tick between the hits and the combat drive, for every enemy the actor is
//!   hostile to and knows the place of: struck, on sight or by script. The request drops that hostility and
//!   `sf_ai_bevy::flight` runs it.
//! - **Health** from the actor's stats sheet, whole without one. Flee is the sheet's modified one
//!   (`SetFlee` counts; [`FightSetting::flee`]), the record's without a sheet.
//! - **Gaps**: what it could attack with is not weighed (as `OpenMW`'s fists, rating 0); an actor without a corridor (a
//!   flier, a swimmer) has no way to run and fights on.
//! - Tunables: none (`OpenMW`'s GMSTs, read from the records: [`FleeGmst::from_db`]).

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use mw_ai::settings::{FleeGmst, FleeInput, aggro_distance_units, flee_rating, wants_to_flee};
use sf_action_bevy::ActionBody;
use sf_ai_bevy::body::{AiHurry, AiStandBefore};
use sf_ai_bevy::combat::answer_hits;
use sf_ai_bevy::flight::start_flights;
use sf_ai_bevy::{
    AiActor, AiAwareness, AiCombatSystems, AiFightsOnSight, AiFleeRequest, AiFlight, AiFlightConfig, AiHostilities, AiPin, AiRelations, AiSeeks, AiWalks,
    end_fight,
};
use sf_controller_bevy::Mover;
use sf_nav_bevy::{NavCorridor, NavQueries};
use sf_stats_bevy::sf_stats::Role;
use sf_stats_bevy::{StatTableRes, Stats};

use crate::fight_sight::{FightSetting, feet};
use crate::physics::Dead;
use crate::walkers::WalkerContent;

/// Adds the rule (called by [`crate::fight_sight::add`]).
pub(crate) fn add(app: &mut App) {
    app.add_systems(FixedUpdate, (flee_by_rating.after(answer_hits).before(start_flights).in_set(AiCombatSystems), end_flights_of_the_dead.after(AiCombatSystems).run_if(any_match_filter::<(With<Dead>, With<AiFlight>)>)))
        .add_observer(end_fights_of_the_dead);
}

/// The dead fight, hunt and follow nobody: what the AI, the law and the walks put on the actor for it goes. Combat has its
/// tokens back by then: a fighter becomes [`Dead`] the tick after its death at the earliest.
fn end_fights_of_the_dead(died: On<Add<Dead>>, pins: Query<Option<&AiPin>>, mut commands: Commands) {
    let Ok(mut e) = commands.get_entity(died.entity) else { return };
    end_fight(&mut e, pins.get(died.entity).ok().flatten());
    e.try_remove::<(AiHurry, AiStandBefore, AiSeeks, AiWalks, AiFightsOnSight)>();
}

/// The dead run from nobody: the flight goes (and with it what `sf_ai_bevy` put on the actor), and the corridor's goal.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn end_flights_of_the_dead(
    mut dead: Query<(Entity, Option<&mut NavCorridor>), (With<Dead>, With<AiFlight>)>,
    mut queries: Option<ResMut<NavQueries>>,
    mut commands: Commands,
) {
    for (entity, nav) in &mut dead {
        if let Some(mut nav) = nav {
            crate::walkers::clear_corridor_goal(&mut nav, queries.as_deref_mut());
        }
        commands.entity(entity).try_remove::<AiFlight>();
    }
}

/// Whether an actor with `health` (current, maximum) runs from an enemy `distance_units` away.
pub fn flees_of(s: &FightSetting, health: (f32, f32), distance_units: f32, gmst: &FleeGmst) -> bool {
    let input = FleeInput {
        flee: s.flee,
        health_current: health.0,
        health_max: health.1,
        // Read against werewolves only, which nobody is yet.
        level: 1,
        observer_npc: s.npc,
        enemy_npc: true,
        enemy_werewolf: false,
        distance_units,
    };
    wants_to_flee(flee_rating(&input, gmst), 0.0, false)
}

/// What [`flee_by_rating`] reads of an actor.
type Actors = (Entity, &'static AiActor, &'static AiAwareness, (Option<&'static Mover>, Option<&'static ActionBody>), &'static FightSetting, Option<&'static Stats>);

/// Asks for a flight from every enemy the rating runs from (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn flee_by_rating(
    content: Option<Res<WalkerContent>>,
    table: Option<Res<StatTableRes>>,
    relations: Res<AiRelations>,
    book: Res<AiHostilities>,
    mut gmst: Local<Option<FleeGmst>>,
    actors: Query<Actors, (With<NavCorridor>, Without<Dead>)>,
    (cfg, mut flee): (Res<AiFlightConfig>, MessageWriter<AiFleeRequest>),
) {
    if !cfg.enabled || book.is_empty() {
        return;
    }
    let gmst = *gmst.get_or_insert_with(|| content.as_ref().map_or_else(FleeGmst::default, |c| FleeGmst::from_db(&c.db)));
    for (victim, actor, meter, body, setting, stats) in &actors {
        let Some(enemies) = book.get(actor.0) else { continue };
        if relations.0.temperament(actor.0).is_some() {
            continue;
        }
        let Some(at) = feet(body) else { continue };
        let health = table.as_ref().zip(stats).and_then(|(t, s)| {
            let (read, pool) = (s.view(&t.0), t.0.role(Role::Health)?);
            Some((read.current(pool), read.max(pool)))
        });
        for enemy in enemies.iter() {
            let Some(known) = meter.0.get(enemy.target) else { continue };
            let d = aggro_distance_units(bevy_math::Vec3::ZERO, at.delta_f32(known.last_seen.pos), setting.ignore_height);
            if flees_of(setting, health.unwrap_or((1.0, 1.0)), d, &gmst) {
                flee.write(AiFleeRequest { victim, actor: actor.0, from: Some(enemy.target), at: None });
            }
        }
    }
}
