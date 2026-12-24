//! When the crime host has nothing to do (nobody steals, is wanted, jailed or at a lock) its systems do not run: one
//! condition per stage of the tick, asked before the stage's first system. A message counts for as long as it exists, so
//! a stage never misses one and reads it on the tick it did before.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use sf_ai::PerceptTarget;
use sf_ai_bevy::AiSeeks;
use sf_ai_bevy::body::AiHurry;
use sf_crime::{JurisdictionId, LawCtx, LawStance};
use sf_interaction_bevy::{Bashed, PlayerFocus};

use crate::arrest::{ArrestRequest, CrimeArrestSettings, CrimeArrests, CrimeJurisdictions};
use crate::challenge::{ChallengeInputSent, ChallengeLeave, ChallengeSessions};
use crate::concern::{CrimeConcernSettings, CrimeConcerns};
use crate::decay::CrimeDecayClock;
use crate::host::{CrimeCommand, CrimeView, GateWork, HeldChanged, ItemTaken, LockRequest, ObjectBroken, ObjectLaws, StolenConfiscated};
use crate::jail::{CrimeSentences, JailRequest};
use crate::pursuit::{CrimePursuits, LawEnforcer};
use crate::reports::{CrimeLaw, LawCommand, LawEffect, OffenceAssessed, ReportUpdate};
use crate::save::HeldLaw;
use crate::walk_report::CrimeReportWalks;

/// The systems that follow the reports: arrests, decay, chases, who is wanted ([`law_awake`]).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LawStage;

/// The reports and what witnesses say ([`reports_awake`]).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ReportStage;

#[derive(SystemParam)]
pub(crate) struct Inputs<'w> {
    bashed: Res<'w, Messages<Bashed>>,
    locks: Res<'w, Messages<LockRequest>>,
    commands: Res<'w, Messages<CrimeCommand>>,
    leaves: Res<'w, Messages<ChallengeLeave>>,
    hands: Res<'w, Messages<ChallengeInputSent>>,
    broken: Res<'w, Messages<ObjectBroken>>,
    taken: Res<'w, Messages<ItemTaken>>,
    held: Res<'w, Messages<HeldChanged>>,
    confiscated: Res<'w, Messages<StolenConfiscated>>,
    broken: Res<'w, Messages<ObjectBroken>>,
}

/// Lock work, takes, something broken, an open session, a new day (cooling), or a saved law whose player is not here yet.
pub(crate) fn apply_awake(
    m: Inputs,
    work: Res<GateWork>,
    sessions: Res<ChallengeSessions>,
    held: Res<HeldLaw>,
    view: Res<CrimeView>,
    mut day: Local<Option<u32>>,
) -> bool {
    day.replace(view.day) != Some(view.day)
        || !(work.is_empty() && sessions.is_empty() && held.0.is_empty())
        || !(m.bashed.is_empty() && m.locks.is_empty() && m.commands.is_empty() && m.leaves.is_empty())
        || !(m.broken.is_empty() && m.hands.is_empty() && m.taken.is_empty() && m.held.is_empty() && m.confiscated.is_empty())
}

/// An open report, an assessed offence, a law command, or a walk to end.
pub(crate) fn reports_awake(
    assessed: Res<Messages<OffenceAssessed>>,
    updates: Res<Messages<ReportUpdate>>,
    commands: Res<Messages<LawCommand>>,
    law: Res<CrimeLaw>,
    walks: Res<CrimeReportWalks>,
) -> bool {
    !(assessed.is_empty() && updates.is_empty() && commands.is_empty() && law.reports.is_empty() && walks.at_rest())
}

#[derive(SystemParam)]
pub(crate) struct LawState<'w, 's> {
    law: Res<'w, CrimeLaw>,
    arrests: Res<'w, CrimeArrests>,
    pursuits: Res<'w, CrimePursuits>,
    concerns: Res<'w, CrimeConcerns>,
    clock: Res<'w, CrimeDecayClock>,
    view: Res<'w, CrimeView>,
    wanted: Res<'w, CrimeConcernSettings>,
    jurisdictions: Res<'w, CrimeJurisdictions>,
    settings: Res<'w, CrimeArrestSettings>,
    hurried: Query<'w, 's, (), (With<LawEnforcer>, With<AiHurry>)>,
    seeking: Query<'w, 's, &'static AiSeeks, With<LawEnforcer>>,
}

/// Anything a guard, an arrest, the decay or the concern acts on. A guard that slept through the end of a chase keeps the
/// stage awake until its hurry and its search are off.
pub(crate) fn law_awake(
    assessed: Res<Messages<OffenceAssessed>>,
    effects: Res<Messages<LawEffect>>,
    requests: Res<Messages<ArrestRequest>>,
    s: LawState,
    mut strict: Local<bool>,
) -> bool {
    if s.jurisdictions.is_changed() || s.settings.is_changed() {
        *strict = stops_the_innocent(&s.jurisdictions, &s.settings);
    }
    *strict
        || !(assessed.is_empty() && effects.is_empty() && requests.is_empty())
        || !s.view.bounties.is_empty()
        || s.wanted.wanted_from <= 0.0
        || s.clock.last_day != Some(s.view.day)
        || !(s.arrests.at_rest() && s.pursuits.at_rest() && s.concerns.at_rest(&s.view))
        || s.law.ledgers.values().any(|l| !l.held.is_empty())
        || !s.hurried.is_empty()
        || s.seeking.iter().any(|a| a.0.iter().any(|t| matches!(t, PerceptTarget::Player(_))))
}

/// Whether some law does anything about a player without a bounty (a ladder from 0, a game's own rules).
fn stops_the_innocent(jurisdictions: &CrimeJurisdictions, settings: &CrimeArrestSettings) -> bool {
    let rules = jurisdictions.law(settings);
    // tunables: const (no record's id: the default jurisdiction)
    let default = jurisdictions.get(&JurisdictionId(sf_records::RecordId::new("none")), settings);
    jurisdictions.by_id.values().chain([&*default]).any(|jurisdiction| {
        [false, true].iter().any(|&murder_on_record| {
            rules.stance(&LawCtx { bounty: 0, murder_on_record, wanted_known: true, jurisdiction }) != LawStance::Ignore
        })
    })
}

/// A sentence held, begun or started.
pub(crate) fn jail_awake(sentences: Res<CrimeSentences>, effects: Res<Messages<LawEffect>>, requests: Res<Messages<JailRequest>>) -> bool {
    !(sentences.by_player.is_empty() && effects.is_empty() && requests.is_empty())
}

/// A changed law, or somebody looks at a lock with a key; once more after they looked away.
pub(crate) fn tags_awake(laws: Res<ObjectLaws>, focus: Res<PlayerFocus>, mut looked: Local<bool>) -> bool {
    let lock = |object| laws.get(object).and_then(|l| l.lock.as_ref()).is_some_and(|l| l.key.is_some());
    let looks = focus.iter().filter_map(|(_, f)| f.target()).any(lock);
    std::mem::replace(&mut *looked, looks) || looks || laws.is_dirty()
}

/// The jurisdiction each player was last in, for `JurisdictionEntered`.
pub(crate) type LastIn = BTreeMap<sf_ids::PlayerId, JurisdictionId>;
