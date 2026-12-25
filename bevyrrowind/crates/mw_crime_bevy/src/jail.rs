//! Morrowind's jail (crime roadmap `LW15b`; crime-adapter.md "Guards, pay and jail (A3)": the jail screen and its
//! mapping): the framework's sentence host (`sf_crime_bevy::jail`, `LW15a`) with Morrowind's prison markers, rest and
//! skill loss. `OpenMW` (GPL-3.0) at `ca5e2576`: `World::goToJail` (`mwworld/worldimp.cpp` 3540-3573) and the jail
//! screen (`mwgui/jailscreen.cpp` 35-90).
//!
//! - **Into the cell** ([`begin_jail`], `Update`): `GoToJail`'s second step ([`JailDue`], the guard's window closed)
//!   travels the player to the sentence jurisdiction's closest `prisonmarker` (`MwJurisdictionMap::jail_for` from the
//!   player's place, as `teleportToClosestMarker`) with the door fade (`StartTravel` on the `DoorUser` camera, the
//!   arrival raised to eye height as door arrivals are; the marker's yaw is not kept: facing north), then asks the host
//!   to begin the scene there (`JailRequest::Begin`, so the marker is also the release, as `OpenMW` leaves the player at
//!   it). A sentence loaded from a save begins again at once, where the save put the player, and `GetPCInJail` reads 1
//!   again ([`JailStatus`]), also when it is loaded in the middle of another scene; a load that ends a stay sets it to 0.
//!   A jail due before the fixed step settled its sentence waits for it. Classic sets the skill-loss rules first ([`MwClassicJail`] over the 27 skills, seeded by
//!   the game day so each stay rolls its own).
//! - **Served** ([`apply_jail_effects`], after the host's jail set): `AdvanceTime` rests the player as a sleep (`StatOp::Rest`,
//!   the jail screen's `rest(days x 24, true)`) and passes the hours on the game clock and calendar like a rest service
//!   (`Rpg::pass_time`); `RaiseSkill` (Classic) is one `StatOp::RaiseSkill` whose `Penalty` source `mw_stats` turns into
//!   -1 (Sneak and Security +1); `SentenceServed` clears `GetPCInJail`. The host's `MoveTo` (settle and release) is not
//!   applied: the marker is both. `Jailed` (the AI's fact) and `CreditDays` (co-op) are logged.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_log::{debug, info, warn};
use bevy_math::{Quat, Vec3};
use mw_crime::MwClassicJail;
use mw_game_core::doors::{ARRIVAL_EYE_M, DoorUser};
use mw_game_core::player::PlayerCharacter;
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::dialogue::crime_hooks::{JailDue, JailStatus, MwCrimeScriptCall};
use mw_rpg_bevy::stats::MwStats;
use sf_crime::{CrimeEffect, splitmix64};
use sf_crime_bevy::{CrimeJurisdictions, CrimeSentences, CrimeView, JailRequest, LawEffect};
use sf_ids::PlayerId;
use sf_stats_bevy::StatCommand;
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_world::Location;
use sf_world_bevy::StartTravel;

use crate::bounty::MwJurisdictions;

/// What [`begin_jail`] reads of the game.
#[derive(bevy_ecs::system::SystemParam)]
pub struct JailWorld<'w, 's> {
    map: Res<'w, MwJurisdictions>,
    view: Res<'w, CrimeView>,
    rpg: Option<Res<'w, Rpg>>,
    stats: Option<Res<'w, MwStats>>,
    travelers: Query<'w, 's, Entity, With<DoorUser>>,
    travel: Option<ResMut<'w, Messages<StartTravel>>>,
}

/// What [`begin_jail`] remembers from frame to frame.
#[derive(Default)]
pub struct JailAsks {
    /// Asked to begin and not begun yet, with whether the sentence came from a save: a load may put another in its place.
    begun: BTreeMap<PlayerId, bool>,
    /// In jail when it last looked.
    held: BTreeSet<PlayerId>,
    /// Due before their sentence was settled (the frame came before the fixed step).
    early: BTreeSet<PlayerId>,
}

/// Into the cell (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn begin_jail(
    mut due: MessageReader<JailDue>,
    calls: Res<Messages<MwCrimeScriptCall>>,
    mut effects: MessageReader<LawEffect>,
    sentences: Res<CrimeSentences>,
    mut jurisdictions: ResMut<CrimeJurisdictions>,
    mut w: JailWorld,
    mut begin: MessageWriter<JailRequest>,
    mut status: MessageWriter<JailStatus>,
    mut asks: Local<JailAsks>,
) {
    let JailAsks { begun, held, early } = &mut *asks;
    begun.retain(|p, resumed| sentences.get(*p).is_some_and(|s| s.scene_left.is_none() && s.resumed == *resumed));
    // Out of jail without having served: another save was loaded.
    let served: BTreeSet<PlayerId> = effects
        .read()
        .filter_map(|LawEffect(e)| if let CrimeEffect::SentenceServed { player, .. } = e { Some(*player) } else { None })
        .collect();
    let now: BTreeSet<PlayerId> = sentences.iter().map(|(p, _)| p).collect();
    status.write_batch(held.difference(&now).filter(|p| !served.contains(p)).map(|p| JailStatus { player: *p, in_jail: false }));
    *held = now;

    let mut starts = std::mem::take(early);
    starts.extend(due.read().map(|d| d.player));
    starts.extend(sentences.iter().filter(|(_, s)| s.resumed && s.scene_left.is_none()).map(|(p, _)| p));
    for player in starts {
        let Some(serving) = sentences.get(player) else {
            if calls.is_empty() {
                debug!("crime: jail due for {player:?} with no sentence held");
                status.write(JailStatus { player, in_jail: false });
            } else {
                early.insert(player);
            }
            continue;
        };
        let resumed = serving.resumed;
        if serving.scene_left.is_some() || begun.insert(player, resumed).is_some() {
            continue;
        }
        if w.map.0.classic {
            jurisdictions.jail = classic_rules(w.stats.as_deref(), w.rpg.as_deref());
        }
        let place = if resumed {
            status.write(JailStatus { player, in_jail: true });
            None
        } else {
            let from = w.view.player(player).map(|p| p.place.clone());
            let marker = from.as_ref().and_then(|from| w.map.0.jail_for(&serving.sentence.jurisdiction, from));
            let Some(marker) = marker.cloned() else {
                warn!("crime: no prison marker for {}: jailed where the player stands", serving.sentence.jurisdiction.0.as_str());
                begin.write(JailRequest::Begin { player, place: from });
                continue;
            };
            travel_to(&mut w, &marker.place);
            Some(marker.place)
        };
        info!(
            "crime: jail {} for {} days{}",
            serving.sentence.jurisdiction.0.as_str(),
            serving.sentence.days,
            if resumed { " (resumed)" } else { "" }
        );
        begin.write(JailRequest::Begin { player, place });
    }
}

/// The door fade to `place` for the host player's camera (module docs).
fn travel_to(w: &mut JailWorld, place: &sf_crime::PlaceView) {
    let (Some(worldspace), Some(cam), Some(travel)) =
        (place.worldspace.clone(), w.travelers.iter().next(), w.travel.as_deref_mut())
    else {
        debug!("crime: no door travel in this run; the jail scene starts where the player is");
        return;
    };
    let to = Location::new(worldspace, place.pos.offset(Vec3::Y * ARRIVAL_EYE_M));
    travel.write(StartTravel { traveler: cam, to, rotation: Quat::IDENTITY, reload: false, party: false });
}

/// Classic's skill loss over the 27 skills, seeded by the game day (module docs).
fn classic_rules(stats: Option<&MwStats>, rpg: Option<&Rpg>) -> Option<Arc<dyn sf_crime::JailRules>> {
    let table = &stats?.table;
    let skills = table.idx.skills.iter().map(|i| table.table.def(*i).key.clone()).collect();
    let day = rpg.map_or(0, |r| r.game_time().day);
    Some(Arc::new(MwClassicJail { skills, seed: splitmix64(u64::from(day)) }))
}

/// Served (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn apply_jail_effects(
    mut effects: MessageReader<LawEffect>,
    mut rpg: Option<ResMut<Rpg>>,
    stats: Option<Res<MwStats>>,
    characters: Query<&PlayerCharacter>,
    mut out: MessageWriter<StatCommand>,
    mut jail_status: MessageWriter<JailStatus>,
) {
    let owner = characters.iter().next().map(|c| StatOwner::Player(c.key));
    for LawEffect(e) in effects.read() {
        match e {
            CrimeEffect::AdvanceTime { hours } => {
                #[allow(clippy::cast_precision_loss)] // a sentence's hours are far below 2^24
                let hours = *hours as f32;
                if let Some(owner) = owner {
                    out.write(StatCommand::new(owner, CauseKind::Rest, vec![StatOp::Rest { hours, sleep: true }]));
                }
                if let Some(rpg) = rpg.as_deref_mut() {
                    rpg.pass_time(hours);
                }
            }
            CrimeEffect::RaiseSkill { player, skill, source } => {
                let idx = stats.as_ref().and_then(|s| s.table.table.idx(skill));
                match (owner, idx) {
                    (Some(owner), Some(skill)) if *player == PlayerId::HOST => {
                        out.write(StatCommand::new(owner, CauseKind::Rules, vec![StatOp::RaiseSkill { skill, source: *source }]));
                    }
                    _ => warn!("crime: jail skill {} for {player:?} not applied (no sheet)", skill.as_str()),
                }
            }
            CrimeEffect::SentenceServed { player, jurisdiction, days } => {
                info!("crime: jail served {} days in {}", days, jurisdiction.0.as_str());
                jail_status.write(JailStatus { player: *player, in_jail: false });
            }
            CrimeEffect::Jailed { .. } | CrimeEffect::CreditDays { .. } => info!("crime: jail {e:?}"),
            _ => {}
        }
    }
}
