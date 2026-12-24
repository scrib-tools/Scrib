//! When the adapter has nothing to do (nobody takes, strikes, is wanted, jailed or at a lock) its systems do not run: one
//! condition per group, asked before the group's first system (the framework's half: `sf_crime_bevy`'s `rest`). A
//! message counts for as long as it exists, so a group reads it on the tick it did before.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_game_core::player::{PlayerBody, PlayerCharacter};
use mw_rpg::MwSlot;
use mw_rpg_bevy::dialogue::crime_hooks::{JailDue, MwCrimeScriptCall};
use mw_rpg_bevy::breakable::{Broke, CameOut};
use mw_rpg_bevy::dialogue::{GoodsSold, Rpg, SaleVetoed};
use mw_rpg_bevy::inventory::{ContainerOpened, ItemsTaken};
use mw_rpg_bevy::inventory_ui::OpenContainer;
use mw_walkers_bevy::physics::Dead;
use mw_walkers_bevy::walkers::ActorSpace;
use sf_ai_bevy::{AiActor, AiCannotReport, AiDamaged, AiHostilities, AiPerceptClock};
use sf_character_bevy::Character;
use sf_controller_bevy::Mover;
use sf_crime_bevy::{
    ArrestEvent, ChallengeSessions, ChallengeSettings, ChallengeViews, ConcernChanged, CrimeConcerns, CrimeFences, CrimeHostRules,
    CrimeHostSettings, CrimePursuitSettings, CrimeSentences, CrimeView, LawEffect, LockAttempted, LockSkillUsed, OffenceAttempted,
    OffenceCommitted, ReportStateChanged, StolenLedgers, ToolWorn,
};
use sf_ids::PlayerId;
use sf_interaction_bevy::PendingUses;
use sf_records::RecordId;
use sf_rpg::talk::TalkClosed;
use sf_stats_bevy::sf_stats::StatIdx;
use sf_stats_bevy::{StatTableRes, Stats};
use sf_ui_screens::SweetSpotEvent;
use sf_world::WorldspaceId;

use crate::bounty::{MwBountyState, MwJurisdictions, single_stat, whole};
use crate::witness::{Fights, MwPerson, NoPerson};
use crate::{MwCrimeRecords, MwStolenMode, StolenVetNow};

pub(crate) fn any<M: Message>(m: Res<Messages<M>>) -> bool {
    !m.is_empty()
}

/// The frame's own view: a use for the gates to judge, a container's window, a jail to begin. The fixed step has its own.
pub(crate) fn frame_view_awake(
    uses: Option<Res<PendingUses>>,
    opened: Res<Messages<ContainerOpened>>,
    due: Res<Messages<JailDue>>,
    windows: Query<(), With<OpenContainer>>,
) -> bool {
    uses.is_some_and(|u| !u.uses().is_empty()) || !(opened.is_empty() && due.is_empty() && windows.is_empty())
}

/// A sentence held or due; once more after it ended, so the next one begins.
pub(crate) fn jail_awake(due: Res<Messages<JailDue>>, sentences: Res<CrimeSentences>, mut held: Local<bool>) -> bool {
    let now = sentences.iter().next().is_some();
    std::mem::replace(&mut *held, now) || now || !due.is_empty()
}

/// The lock screen: a session of the player and once more after it ended, its events, a changed setting or view.
pub(crate) fn hands_awake(
    sessions: Res<ChallengeSessions>,
    events: Res<Messages<SweetSpotEvent>>,
    settings: Res<ChallengeSettings>,
    views: Res<ChallengeViews>,
    mut picking: Local<bool>,
) -> bool {
    let now = sessions.of(PlayerId::HOST).is_some();
    std::mem::replace(&mut *picking, now) || now || !events.is_empty() || settings.is_changed() || views.is_changed()
}

/// A lockpick or probe in the hand or just put away, or changed lock rules.
pub(crate) fn tools_awake(
    rpg: Option<Res<Rpg>>,
    table: Option<Res<StatTableRes>>,
    settings: Res<CrimeHostSettings>,
    rules: Res<CrimeHostRules>,
    view: Res<CrimeView>,
    mut last: Local<Option<RecordId>>,
) -> bool {
    let held = rpg.as_deref().and_then(|r| {
        let loadout = &r.state.pc.loadout;
        Some(&loadout.inventory().get(loadout.slot(MwSlot::CarriedRight.id())?)?.item)
    });
    let other = held != last.as_ref();
    if other {
        *last = held.cloned();
    }
    let rules = table.is_some_and(|t| rules.locks.is_none() || settings.is_changed() || t.is_changed());
    other || rules || view.tools.contains_key(&PlayerId::HOST)
}

#[derive(SystemParam)]
pub(crate) struct Moved<'w> {
    taken: Res<'w, Messages<ItemsTaken>>,
    broken: Res<'w, Messages<Broke>>,
    spilled: Res<'w, Messages<CameOut>>,
    vetoed: Res<'w, Messages<SaleVetoed>>,
    sold: Res<'w, Messages<GoodsSold>>,
}

/// Something taken, broken, spilled or sold, a deal refused, or the player owns up to stolen goods.
pub(crate) fn takes_awake(
    m: Moved,
    mode: Res<MwStolenMode>,
    ledgers: Res<StolenLedgers>,
) -> bool {
    !(m.taken.is_empty() && m.broken.is_empty() && m.spilled.is_empty() && m.vetoed.is_empty() && m.sold.is_empty())
        || (mode.reconcile && ledgers.get(PlayerId::HOST).is_some_and(|l| l.iter().next().is_some()))
}

#[derive(SystemParam)]
pub(crate) struct Applied<'w> {
    offences: Res<'w, Messages<OffenceAttempted>>,
    used: Res<'w, Messages<LockSkillUsed>>,
    worn: Res<'w, Messages<ToolWorn>>,
    attempts: Res<'w, Messages<LockAttempted>>,
}

/// What the host's tick left behind: an offence, a lock attempt, changed stolen goods or their rules.
pub(crate) fn applied_awake(
    m: Applied,
    ledgers: Res<StolenLedgers>,
    rules: Res<CrimeHostRules>,
    settings: Res<CrimeHostSettings>,
    fences: Res<CrimeFences>,
    vet: Option<Res<StolenVetNow>>,
) -> bool {
    !(m.offences.is_empty() && m.used.is_empty() && m.worn.is_empty() && m.attempts.is_empty())
        || (ledgers.is_changed() || rules.is_changed() || settings.is_changed() || fences.is_changed() || vet.is_none())
}

/// What [`bounty_awake`] saw last: the counters' indices, then where the player was and what they read.
#[derive(Default)]
pub(crate) struct Counters {
    stats: Vec<StatIdx>,
    values: Vec<i32>,
    place: Option<(Option<WorldspaceId>, (i32, i32))>,
}

/// The player in another cell, a counter with another whole value, or a mirror that has not settled. By value: the
/// sheets are marked as changed on every tick.
pub(crate) fn bounty_awake(
    view: Res<CrimeView>,
    map: Res<MwJurisdictions>,
    table: Option<Res<StatTableRes>>,
    state: Res<MwBountyState>,
    sheets: Query<&Stats, With<PlayerCharacter>>,
    mut seen: Local<Counters>,
) -> bool {
    let Counters { stats, values, place } = &mut *seen;
    let mut awake = map.is_changed() || state.is_changed();
    if let Some(table) = &table
        && (table.is_changed() || map.is_changed())
    {
        awake = true;
        *stats = map.0.rows.defs.iter().filter_map(|d| map.stat(&table.0, &d.id)).chain(single_stat(&table.0)).collect();
    }
    let at = view.player(PlayerId::HOST).map(|p| (p.place.worldspace.as_ref(), mw_crime::exterior_grid(p.place.pos)));
    if at != place.as_ref().map(|(w, g)| (w.as_ref(), *g)) {
        awake = true;
        *place = at.map(|(w, g)| (w.cloned(), g));
    }
    let sheet = table.as_ref().zip(sheets.iter().next()).map(|(t, s)| s.sheet.view(&t.0));
    let now = || sheet.iter().flat_map(|v| stats.iter().map(|i| whole(v.modified(*i))));
    if !now().eq(values.iter().copied()) {
        awake = true;
        *values = now().collect();
    }
    awake
}

/// Changed arrest numbers or cells.
pub(crate) fn jurisdictions_awake(settings: Res<sf_crime_bevy::CrimeArrestSettings>, map: Res<MwJurisdictions>) -> bool {
    settings.is_changed() || map.is_changed()
}

/// A guard's script, a talk that ended, an arrest's step or its effects.
pub(crate) fn arrest_awake(
    calls: Res<Messages<MwCrimeScriptCall>>,
    events: Res<Messages<ArrestEvent>>,
    closed: Res<Messages<TalkClosed>>,
    effects: Res<Messages<LawEffect>>,
) -> bool {
    !(calls.is_empty() && events.is_empty() && closed.is_empty() && effects.is_empty())
}

/// The player concerns everybody, just started or stopped to, or still carries the marker `M`.
pub(crate) fn concern_awake<M: Component>(
    concerns: Res<CrimeConcerns>,
    changed: Res<Messages<ConcernChanged>>,
    marked: Query<(), (With<PlayerBody>, With<M>)>,
) -> bool {
    concerns.concerning(PlayerId::HOST) || !(changed.is_empty() && marked.is_empty())
}

type Unjudged = (With<AiActor>, With<Character>, With<Mover>, With<ActorSpace>, Without<MwPerson>, Without<NoPerson>);

type OtherNow = (With<NoPerson>, Without<MwPerson>, Changed<Character>);

#[derive(SystemParam)]
pub(crate) struct People<'w, 's> {
    unjudged: Query<'w, 's, (), Unjudged>,
    other: Query<'w, 's, (), OtherNow>,
    records: Res<'w, MwCrimeRecords>,
    loud: Query<'w, 's, (), (With<Dead>, Without<AiCannotReport>)>,
    died: Query<'w, 's, (), Added<Dead>>,
}

/// A body nobody looked at yet, a death, a blow, or a fight that is not over. A death counts without a fight too: seen
/// late, it would pass for the end of a blow at the corpse. So does the tick the witnesses or the combat come on.
pub(crate) fn people_awake(
    on: Option<Res<CrimePursuitSettings>>,
    hostilities: Option<Res<AiHostilities>>,
    damaged: Option<Res<Messages<AiDamaged>>>,
    fights: Res<Fights>,
    p: People,
) -> bool {
    on.is_some_and(|s| s.enabled && (s.is_changed() || !fights.0.is_empty() || damaged.is_some_and(|m| !m.is_empty())
        || hostilities.is_some_and(|h| h.is_added()) || p.records.is_changed()
        || !(p.unjudged.is_empty() && p.other.is_empty() && p.loud.is_empty() && p.died.is_empty())))
}

/// An offence, with the witnesses on and the AI's sight and combat there to ask.
pub(crate) fn offence_awake(
    offences: Res<Messages<OffenceAttempted>>,
    on: Option<Res<CrimePursuitSettings>>,
    hostilities: Option<Res<AiHostilities>>,
    clock: Option<Res<AiPerceptClock>>,
) -> bool {
    !offences.is_empty() && on.is_some_and(|s| s.enabled) && hostilities.is_some() && clock.is_some()
}

/// A crime that reached the law, or a report's step.
pub(crate) fn told_awake(committed: Res<Messages<OffenceCommitted>>, reports: Res<Messages<ReportStateChanged>>) -> bool {
    !(committed.is_empty() && reports.is_empty())
}
