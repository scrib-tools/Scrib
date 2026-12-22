//! Morrowind's arrest (crime roadmap `LW14b`; crime-adapter.md "Guards, pay and jail (A3)", "Jurisdictions
//! (A3b)"; superfargoth `crime.md` "Reactions, arrest, jail"): the framework arrest host (`LW14a`) with
//! Morrowind's records, and the guards' dialogue as its screen.
//!
//! - **Records** ([`sync_jurisdictions`], at start and whenever the `crime.*` arrest tunables change): one
//!   `Jurisdiction` per [`MwJurisdictions`] def through `mw_crime::mw_jurisdiction` (Modern: the ladder from
//!   `CrimeArrestSettings::ladder`; Classic: `iCrimeThreshold` and its multiplier), its jail the closest
//!   prison marker it owns (`MwJurisdictionMap::jail_for`; `crate::jail` re-resolves it from the player's place);
//!   options `mw_arrest_options`, law `mw_law` (fine = bounty, `iDaysinPrisonMod` days), murder
//!   `mw.crime.murder`.
//! - **The screen** ([`settle_dialogue_calls`]): a guard's result script calls `PayFine`, `PayFineThief` or
//!   `GoToJail` (`mw_rpg_bevy`'s [`MwCrimeScriptCall`], DQ-15b). Its jurisdiction is the open session's (the
//!   arresting guard's), else a named guard row's (`MwJurisdictionMap::npc_law`), else the player's current
//!   one (a guard's post: where it talks).
//!   `mw_crime::run_crime_script` settles it there (no gold: the script removes it) and closes the session
//!   (`ArrestEvent::Settled`); its effects go out as `LawEffect`, like a framework choice's.
//! - **The talk** ([`arrest_talks`], `LW14c`): a session that opened (a guard confronted the player, or the player
//!   surrendered) asks the dialogue for the guard's arrest greeting (`TalkRequest`, cause `Arrest`: Morrowind's guard
//!   greetings with `Pay Gold` / `Go to Jail` / `Resist Arrest` are the screen, `OpenMW` `aipursue.cpp` 30-79). The
//!   talk closing with the session still open is the refusal: `Resist` (heat, the guard fights; crime-adapter.md
//!   "Arrest": "the refusal = Resist"); a talk the dialogue could not open (another window up) drops the session
//!   (`Dismiss`: the guard re-offers on sight). A paying or jailing talk settled at the call, so its close does nothing.
//! - **Effects** ([`apply_arrest_effects`]): `TakeGold` (a framework `Pay`) removes `gold_001`;
//!   `Confiscate` moves the stolen pieces the player holds into the `stolen_goods` chest of the prison the
//!   jurisdiction's closest marker leads to and locks it at 50 (`mw_crime::confiscate_to_chest`, `OpenMW`
//!   `World::confiscateStolenItems`, `worldimp.cpp` 3515-3537 at `ca5e2576`). `Holster` is the player's
//!   combat stance (not this lane): logged. `Heat`, `GuardFights` (AI29) are logged until their rows apply
//!   them; the jail's effects are `crate::jail`'s (`LW15b`). One `crime: arrest ...` line each.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use mw_crime::{MwCrimeGmst, MwModernLaw, MwOffence, confiscate_to_chest, mw_arrest_options, mw_jurisdiction, mw_law, run_crime_script};
use mw_crime::ARREST_RESIST;
use mw_rpg_bevy::dialogue::crime_hooks::{MwCrimeScript, MwCrimeScriptCall};
use mw_rpg_bevy::dialogue::{DialogueSheets, Rpg};
use mw_rpg_bevy::inventory::{GOLD, container_store, move_stack, player_level};
use sf_crime::{ArrestKind, CrimeEffect, JailClock, JurisdictionId, LockRules, PlaceView, StandardLockRules};
use sf_crime_bevy::{
    ArrestEvent, ArrestRequest, CrimeArrestSettings, CrimeArrests, CrimeCommand, CrimeHostRules, CrimeHostSettings, CrimeJurisdictions,
    CrimeLaw, CrimeView, LawEffect, ObjectLaws, StolenLedgers,
};
use sf_coords::WorldPos;
use sf_ids::PlayerId;
use sf_interaction_bevy::InteractionTick;
use sf_records::RecordId;
use sf_rpg::talk::{TalkCause, TalkClosed, TalkRequest};
use sf_rpg::{ActorKey, Holder};
use sf_world::PlacementId;

use crate::bounty::MwJurisdictions;
use crate::{MwCrimeContent, MwCrimeRecords};

/// Morrowind's law numbers and preset, read once at load.
#[derive(Resource, Clone, Debug)]
pub struct MwLaw {
    pub gmst: MwCrimeGmst,
}

/// The framework's arrest records from Morrowind's (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn sync_jurisdictions(
    settings: Res<CrimeArrestSettings>,
    map: Res<MwJurisdictions>,
    law: Res<MwLaw>,
    mut out: ResMut<CrimeJurisdictions>,
    mut built: Local<bool>,
) {
    if *built && !settings.is_changed() && !map.is_changed() {
        return;
    }
    *built = true;
    let l = settings.ladder;
    let modern = MwModernLaw {
        warn_from: l.warn_from,
        arrest_from: l.arrest_from,
        pursue_from: l.pursue_from,
        kill_on_sight: l.kill_on_sight,
        murder_floor: l.murder_floor,
        decay_per_day: l.decay_per_day,
    };
    let origin = PlaceView { worldspace: None, pos: WorldPos::ORIGIN };
    let classic = map.0.classic;
    out.by_id = map
        .0
        .rows
        .defs
        .iter()
        .map(|d| {
            let jail = map.0.jail_for(&d.id, &origin).map_or_else(|| origin.clone(), |m| m.place.clone());
            (d.id.clone(), mw_jurisdiction(d, classic, &law.gmst, &modern, jail))
        })
        .collect();
    out.options = mw_arrest_options();
    out.law = Some(Arc::new(mw_law(&law.gmst)));
    out.murder = Some(RecordId::new(MwOffence::Murder.id()));
    // tunables: const (session rule: solo passes time; co-op sets Credit, crime.md "Reactions")
    out.clock = JailClock::PassTime;
}

/// The arrest option a crime script settles.
const fn kind_of(script: MwCrimeScript) -> ArrestKind {
    match script {
        MwCrimeScript::PayFine => ArrestKind::Pay,
        MwCrimeScript::PayFineThief => ArrestKind::PayKeepGoods,
        MwCrimeScript::GoToJail => ArrestKind::Jail,
    }
}

/// What [`settle_dialogue_calls`] writes.
#[derive(bevy_ecs::system::SystemParam)]
pub struct SettleOut<'w> {
    effects: MessageWriter<'w, LawEffect>,
    events: MessageWriter<'w, ArrestEvent>,
}

/// The guards' crime scripts settle the arrest (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn settle_dialogue_calls(
    mut calls: MessageReader<MwCrimeScriptCall>,
    mut arrests: ResMut<CrimeArrests>,
    mut law: ResMut<CrimeLaw>,
    jurisdictions: Res<CrimeJurisdictions>,
    settings: Res<CrimeArrestSettings>,
    view: Res<CrimeView>,
    map: Res<MwJurisdictions>,
    tick: Res<InteractionTick>,
    mut out: SettleOut,
) {
    let rules = jurisdictions.law(&settings);
    for call in calls.read() {
        let player = call.player;
        let j = arrests
            .session_mut(player)
            .map(|s| s.jurisdiction.clone())
            .or_else(|| call.speaker.and_then(|g| map.0.npc_law.get(&g).cloned()))
            .or_else(|| view.current.get(&player).cloned())
            .unwrap_or_else(|| map.0.rows.default.clone());
        let jurisdiction = jurisdictions.get(&j, &settings).into_owned();
        let bounty = view.bounties.get(&(player, j.clone())).copied().unwrap_or(0);
        let effects = run_crime_script(
            call.script,
            arrests.session_mut(player),
            mw_crime::MwScriptIn {
                player,
                jurisdiction: &jurisdiction,
                bounty,
                ledger: law.ledger_mut(player, &j),
                rules: rules.as_ref(),
                clock: jurisdictions.clock,
                tick: tick.0.0,
            },
        );
        info!("crime: arrest {:?} in {} (bounty {bounty}) by {:?}", call.script, j.0.as_str(), call.speaker);
        if let Some(session) = arrests.end_settled(player) {
            out.events.write(ArrestEvent::Settled {
                player,
                guard: session.guard,
                jurisdiction: j.clone(),
                option: call.script.option(),
                kind: kind_of(call.script),
            });
        }
        for e in effects {
            out.effects.write(LawEffect(e));
        }
    }
}

/// Opens the guard's arrest talk for every session that opened, and turns a talk that closed on an open session
/// into the refusal or a dismissal (module docs). Runs after [`settle_dialogue_calls`], so a talk that paid or jailed
/// in the same tick finds its session already settled.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn arrest_talks(
    mut events: MessageReader<ArrestEvent>,
    mut closed: MessageReader<TalkClosed>,
    arrests: Res<CrimeArrests>,
    view: Res<CrimeView>,
    mut talks: MessageWriter<TalkRequest>,
    mut requests: MessageWriter<ArrestRequest>,
) {
    for e in events.read() {
        if let ArrestEvent::Opened(s) = e {
            talks.write(TalkRequest { speaker: s.guard, player: s.player, cause: TalkCause::Arrest });
        }
    }
    for c in closed.read() {
        if c.cause != TalkCause::Arrest || arrests.session(c.player).is_none_or(|s| s.guard != c.speaker) {
            continue;
        }
        if c.opened && view.players.iter().any(|p| p.id == c.player) {
            info!("crime: arrest talk with {:?} closed unsettled: resisting", c.speaker);
            requests.write(ArrestRequest::Choose { player: c.player, option: RecordId::new(ARREST_RESIST) });
        } else {
            info!("crime: arrest talk with {:?} could not open, or the player died: dismissed", c.speaker);
            requests.write(ArrestRequest::Dismiss { player: c.player });
        }
    }
}

/// The evidence chest of the prison `j` sends `place`'s offenders to.
fn evidence_chest(map: &MwJurisdictions, content: &MwCrimeContent, j: &JurisdictionId, place: &PlaceView) -> Option<PlacementId> {
    let prison = map.0.jail_for(j, place)?.prison.as_ref()?;
    content.evidence.get(prison).copied()
}

/// The world the effects change.
#[derive(bevy_ecs::system::SystemParam)]
pub struct ArrestWorld<'w, 's> {
    rpg: Option<ResMut<'w, Rpg>>,
    sheets: DialogueSheets<'w, 's>,
    ledgers: ResMut<'w, StolenLedgers>,
    laws: Res<'w, ObjectLaws>,
    host: Res<'w, CrimeHostRules>,
    host_settings: Res<'w, CrimeHostSettings>,
    records: Res<'w, MwCrimeRecords>,
    content: Res<'w, MwCrimeContent>,
    map: Res<'w, MwJurisdictions>,
    view: Res<'w, CrimeView>,
    locks: MessageWriter<'w, CrimeCommand>,
}

/// Applies what an arrest settled (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn apply_arrest_effects(mut effects: MessageReader<LawEffect>, mut w: ArrestWorld) {
    for LawEffect(e) in effects.read() {
        match e {
            CrimeEffect::TakeGold { player, amount } => take_gold(&mut w, *player, *amount),
            CrimeEffect::Confiscate { player, jurisdiction } => confiscate(&mut w, *player, jurisdiction),
            // Bounty and pardon: `crate::bounty`. The jail: `crate::jail` (the marker is the jail and the
            // release, so `MoveTo` is not applied).
            CrimeEffect::SetBounty { .. }
            | CrimeEffect::Pardon(_)
            | CrimeEffect::SentenceStarted(_)
            | CrimeEffect::MoveTo { .. }
            | CrimeEffect::AdvanceTime { .. }
            | CrimeEffect::CreditDays { .. }
            | CrimeEffect::Jailed { .. }
            | CrimeEffect::RaiseSkill { .. }
            | CrimeEffect::SentenceServed { .. } => {}
            // Holster (the combat stance), heat and the fight (AI29): their rows apply them.
            other => info!("crime: arrest effect {other:?}"),
        }
    }
}

fn take_gold(w: &mut ArrestWorld, player: PlayerId, amount: i32) {
    let Some(rpg) = w.rpg.as_deref_mut() else { return };
    if player != PlayerId::HOST || amount <= 0 {
        return;
    }
    let gold = RecordId::new(GOLD);
    let held = u32::try_from(rpg.state.pc.loadout.count(&gold)).unwrap_or(u32::MAX);
    let n = u32::try_from(amount).unwrap_or(0).min(held);
    if n > 0 && rpg.state.pc.loadout.remove(&gold, n).is_ok() {
        info!("crime: arrest took {n} gold");
    }
}

fn confiscate(w: &mut ArrestWorld, player: PlayerId, j: &JurisdictionId) {
    let Some(place) = w.view.player(player).map(|p| p.place.clone()) else { return };
    let Some(chest) = evidence_chest(&w.map, &w.content, j, &place) else {
        warn!("crime: no evidence chest for {} (no prison marker or no stolen_goods there)", j.0.as_str());
        return;
    };
    let level = player_level(&w.sheets);
    let Some(rpg) = w.rpg.as_deref_mut() else { return };
    let Some(ledger) = w.ledgers.get_mut(player) else { return };
    if player != PlayerId::HOST {
        return;
    }
    let held = |item: &RecordId| u32::try_from(rpg.state.pc.loadout.count(item)).unwrap_or(u32::MAX);
    let lock_rules: Arc<dyn LockRules> =
        w.host.locks.clone().unwrap_or_else(|| Arc::new(StandardLockRules(w.host_settings.lock)));
    let chest_lock = w.laws.get(chest).and_then(|l| l.lock.as_ref());
    let (moved, lock) = confiscate_to_chest(ledger, held, chest_lock, lock_rules.as_ref());
    let key = ActorKey(chest.0);
    let _ = container_store(&mut rpg.state, &w.records.0, key, &RecordId::new(mw_crime::STOLEN_GOODS), level);
    for c in &moved {
        let stacks: Vec<_> =
            rpg.state.pc.loadout.inventory().stacks().iter().filter(|s| s.item == c.item).map(|s| (s.id, s.count)).collect();
        let mut left = c.count;
        for (stack, n) in stacks {
            if left == 0 {
                break;
            }
            if let Some((_, m)) = move_stack(&mut rpg.state, Holder::Player(player), Holder::Actor(key), stack, n.min(left)) {
                left -= m.min(left);
            }
        }
    }
    info!("crime: arrest confiscated {moved:?} into {chest:?}");
    w.locks.write(CrimeCommand::Lock { object: chest, level: Some(lock.level) });
}

