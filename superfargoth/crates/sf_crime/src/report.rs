//! Reports, recognition rules and heat raises (crime.md "Reports and recognition", "Jurisdictions,
//! bounty and heat"; `LW2b`).
//!
//! A witness never adds bounty: it walks a [`Report`] to the law (decision 2; RDR2, KCD2; owner
//! 2026-11-25, both presets). [`file_reports`] turns an [`Assessment`]'s plan into `Pending`
//! reports; [`Report::apply`] is the pure state machine the host runs on the fixed tick (AI22's
//! walk starts, arrives, the reporter dies or is downed, the timeout passes, a guard witness
//! delivers on the next tick); [`stop_report`] settles a bribe or threat through
//! [`ReportRules::stop`]. A cancelled report files nothing; [`deliver`] charges a delivered one
//! (`LW9a`), once per crime, in the report's jurisdiction.
//!
//! Recognition is fixed at sight: [`StandardRecognition`] (visibility x (1 - disguise) against two
//! thresholds, one tier higher for law and acquaintances) and [`ClassicRecognition`] (always
//! `Identified`). Heat is AI29's pursuit level; crime only raises it ([`HeatRaise`]), and a guard
//! raises it on sight only for a `Wanted` fact about its own jurisdiction ([`seen_wanted`]).

use serde::{Deserialize, Serialize};
use sf_ai::AwarenessBand;
use sf_ids::{ActorKey, PlayerId};
use sf_records::RecordId;

use crate::{
    Assessment, BountyCause, CrimeId, CrimeLedger, JurisdictionId, OffenceAttempt, OffenceDef, PlaceView, Recognition,
    RecognitionIn, RecognitionRules, ReportRules, ReportTarget,
};

/// A report's id, unique on the host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReportId(pub u64);

/// Why a report never arrived. Each files nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CancelCause {
    Dead,
    /// Downed in combat.
    Downed,
    Bribed,
    Threatened,
    /// Missed the report timeout (Modern; Classic delivers anyway: [`TimeoutPolicy`]).
    Timeout,
}

/// Where a report is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportState {
    #[default]
    Pending,
    /// On its way to this guard (AI22's `Report` directive runs).
    Walking(ActorKey),
    Delivered,
    Cancelled(CancelCause),
}

impl ReportState {
    /// Delivered or cancelled: no event moves it again.
    #[must_use]
    pub fn is_settled(self) -> bool {
        matches!(self, Self::Delivered | Self::Cancelled(_))
    }
}

/// A witness's report of one crime, host-owned and saved (crime.md "Saves").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub id: ReportId,
    pub crime: CrimeId,
    pub offender: PlayerId,
    pub reporter: ActorKey,
    /// The crime's (the place's), whoever receives it.
    pub jurisdiction: JurisdictionId,
    pub recognition: Recognition,
    pub target: ReportTarget,
    /// The offence, for the bounty sum and its cause at delivery.
    pub kind: RecordId,
    pub arg: i32,
    pub place: PlaceView,
    pub item: Option<RecordId>,
    /// Fixed tick it was filed.
    pub born: u64,
    pub state: ReportState,
}

/// Files one `Pending` report per planned reporter of a seen batch, ids from `next` (advanced).
#[must_use]
pub fn file_reports(
    assessment: &Assessment,
    crime: CrimeId,
    attempt: &OffenceAttempt,
    next: &mut ReportId,
) -> Vec<Report> {
    if !assessment.seen {
        return Vec::new();
    }
    assessment
        .reports
        .0
        .iter()
        .map(|p| {
            let id = *next;
            next.0 += 1;
            Report {
                id,
                crime,
                offender: attempt.offender,
                reporter: p.reporter,
                jurisdiction: assessment.jurisdiction.clone(),
                recognition: p.recognition,
                target: p.target.clone(),
                kind: attempt.kind.clone(),
                arg: attempt.arg,
                place: attempt.place.clone(),
                item: attempt.item.clone(),
                born: attempt.tick,
                state: ReportState::Pending,
            }
        })
        .collect()
}

/// What a report that outlives the timeout does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeoutPolicy {
    /// Modern (RDR2, KCD2): an unreported crime in the wilds stays unreported.
    Cancel,
    /// Classic: Morrowind's bounty lands, later (crime-adapter.md "Open questions" 2).
    Deliver,
}

/// The host's report settings: `crime.report.timeout_s` in fixed ticks, and the preset's policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportPolicy {
    pub timeout_ticks: u64,
    pub on_timeout: TimeoutPolicy,
}

/// What happens to a report (host input, fixed tick).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportEvent {
    /// AI22's `Report` directive started toward this guard (again: re-routed).
    Started { guard: ActorKey },
    /// The reporter reached a law (any law may receive it; the bounty stays the report's).
    Arrived { guard: ActorKey },
    ReporterDied,
    ReporterDowned,
    /// One fixed tick passed.
    Tick,
}

/// A report's state changed (host to clients).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportChanged {
    pub report: ReportId,
    pub player: PlayerId,
    pub state: ReportState,
    pub tick: u64,
}

impl Report {
    /// One transition at fixed tick `now`; `None` when nothing changed. Settled reports never move.
    /// A guard reporting what it saw itself delivers on the first tick after it was filed.
    pub fn apply(&mut self, event: ReportEvent, policy: ReportPolicy, now: u64) -> Option<ReportChanged> {
        if self.state.is_settled() {
            return None;
        }
        let next = match event {
            ReportEvent::Started { guard } if self.state == ReportState::Walking(guard) => return None,
            ReportEvent::Started { guard } => ReportState::Walking(guard),
            ReportEvent::Arrived { .. } => ReportState::Delivered,
            ReportEvent::ReporterDied => ReportState::Cancelled(CancelCause::Dead),
            ReportEvent::ReporterDowned => ReportState::Cancelled(CancelCause::Downed),
            ReportEvent::Tick => {
                let own = self.target == ReportTarget::Guard(self.reporter);
                if own && self.state == ReportState::Pending && now > self.born {
                    ReportState::Delivered
                } else if now.saturating_sub(self.born) >= policy.timeout_ticks {
                    match policy.on_timeout {
                        TimeoutPolicy::Cancel => ReportState::Cancelled(CancelCause::Timeout),
                        TimeoutPolicy::Deliver => ReportState::Delivered,
                    }
                } else {
                    return None;
                }
            }
        };
        self.state = next;
        Some(ReportChanged { report: self.id, player: self.offender, state: next, tick: now })
    }
}

/// What one delivered report did to its jurisdiction's [`CrimeLedger`] and bounty ([`deliver`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Delivery {
    /// The bounty added now (0: a `Description` held its sum, or the crime was charged already).
    pub charged: i32,
    /// The bounty after it: `max(0, bounty + charged)`.
    pub bounty: i32,
    /// The sum this report put in [`CrimeLedger::held`] (a first `Description`), else 0.
    pub held: i32,
    /// This crime reached the law for the first time (`OffenceCommitted` goes out).
    pub first: bool,
    pub cause: BountyCause,
}

/// A delivered report at fixed tick `now` (crime.md "Reports and recognition"; `LW9a`), on the
/// ledger of the report's own jurisdiction, whoever received it. `None` (nothing changes): the crime
/// is pardoned, or the reporter could not tell who did it (`Unknown`, AI23 suspicion only).
/// Otherwise the cause is listed and, once per [`CrimeId`]: `Identified` charges
/// `def.bounty.amount(arg)`; `Description` holds that sum until [`CrimeLedger::identify`]; a later
/// `Identified` report of a held crime charges the held sum. Later reports of a charged crime add
/// only a cause. The sum is the offence's at delivery (`OpenMW` `reportCrime`, MM 1464-1466:
/// `max(0, bounty + amount)`).
pub fn deliver(report: &Report, def: &OffenceDef, ledger: &mut CrimeLedger, bounty: i32, now: u64) -> Option<Delivery> {
    if ledger.is_pardoned(report.crime) || report.recognition == Recognition::Unknown {
        return None;
    }
    let first = !ledger.causes.iter().any(|c| c.crime == report.crime);
    let held_at = ledger.held.iter().position(|(id, _)| *id == report.crime);
    let amount = def.bounty.amount(report.arg);
    let (charged, held) = match (report.recognition, held_at) {
        (Recognition::Identified, Some(i)) => (ledger.held.remove(i).1, 0),
        (Recognition::Identified, None) if first => (amount, 0),
        (Recognition::Description, None) if first => {
            ledger.held.push((report.crime, amount));
            (0, amount)
        }
        _ => (0, 0),
    };
    let cause = BountyCause {
        crime: report.crime,
        kind: report.kind.clone(),
        reporter: report.reporter,
        place: report.place.clone(),
        item: report.item.clone(),
        recognition: report.recognition,
        tick: now,
    };
    ledger.causes.push(cause.clone());
    Some(Delivery { charged, bounty: bounty.saturating_add(charged).max(0), held, first, cause })
}

/// How the offender tries to stop a report (dialogue or an interaction verb: `ReportRequest::Stop`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopBy {
    Bribe { gold: u32 },
    Threat,
}

/// The [`ReportRules::stop`] input.
#[derive(Clone, Copy, Debug)]
pub struct StopIn<'a> {
    pub report: &'a Report,
    pub by: StopBy,
    /// splitmix64 seed from (player, reporter, attempt, tick) (crime.md "Co-op" 1).
    pub seed: u64,
}

/// Settles a bribe or threat: when the rules accept, the report is cancelled (`Bribed` /
/// `Threatened`). Settled reports and refusals change nothing.
pub fn stop_report(
    report: &mut Report,
    by: StopBy,
    rules: &dyn ReportRules,
    seed: u64,
    now: u64,
) -> Option<ReportChanged> {
    if report.state.is_settled() || !rules.stop(&StopIn { report, by, seed }) {
        return None;
    }
    let cause = match by {
        StopBy::Bribe { .. } => CancelCause::Bribed,
        StopBy::Threat => CancelCause::Threatened,
    };
    report.state = ReportState::Cancelled(cause);
    Some(ReportChanged { report: report.id, player: report.offender, state: report.state, tick: now })
}

/// The framework's recognition (decision 4; RDR2 seen vs identified, Hitman disguises): score =
/// `visibility x (1 - disguise)`; `Identified` at `band >= Alerted` and score `>= identify_at`,
/// `Description` at score `>= describe_at`, else `Unknown`; one tier higher for law and
/// acquaintances. Thresholds are the `crime.recognition.*` tunables, bound by the host.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StandardRecognition {
    pub identify_at: f32,
    pub describe_at: f32,
}

impl RecognitionRules for StandardRecognition {
    fn tier(&self, q: &RecognitionIn) -> Recognition {
        let score = q.visibility.clamp(0.0, 1.0) * (1.0 - q.disguise.clamp(0.0, 1.0));
        let tier = if q.band >= AwarenessBand::Alerted && score >= self.identify_at {
            Recognition::Identified
        } else if score >= self.describe_at {
            Recognition::Description
        } else {
            Recognition::Unknown
        };
        if q.is_law || q.knows_offender {
            match tier {
                Recognition::Unknown => Recognition::Description,
                Recognition::Description | Recognition::Identified => Recognition::Identified,
            }
        } else {
            tier
        }
    }
}

/// Classic (Morrowind): every reporter knows who did it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClassicRecognition;

impl RecognitionRules for ClassicRecognition {
    fn tier(&self, _: &RecognitionIn) -> Recognition {
        Recognition::Identified
    }
}

/// Why crime raises AI29's heat (decision 5). Losing the guards never lowers the bounty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HeatCause {
    /// Fled an arrest.
    Fled,
    /// Resisted an arrest.
    Resisted,
    /// A guard of the `Wanted` fact's jurisdiction saw the player.
    SeenWanted,
}

/// Heat per cause, levels in [0, 1]: the `crime.heat.on_*` tunables, bound by the host.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeatConfig {
    pub on_flee: f32,
    pub on_resist: f32,
    pub on_seen_wanted: f32,
}

impl HeatConfig {
    /// The raise for a cause.
    #[must_use]
    pub fn amount(&self, cause: HeatCause) -> f32 {
        match cause {
            HeatCause::Fled => self.on_flee,
            HeatCause::Resisted => self.on_resist,
            HeatCause::SeenWanted => self.on_seen_wanted,
        }
    }
}

/// Crime raises AI29's pursuit level for (player, jurisdiction); AI29 cools and ends it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeatRaise {
    pub player: PlayerId,
    pub jurisdiction: JurisdictionId,
    pub cause: HeatCause,
    pub amount: f32,
    pub tick: u64,
}

impl HeatRaise {
    #[must_use]
    pub fn new(player: PlayerId, jurisdiction: JurisdictionId, cause: HeatCause, cfg: &HeatConfig, tick: u64) -> Self {
        Self { player, jurisdiction, cause, amount: cfg.amount(cause), tick }
    }
}

/// A guard sees a player it holds a `Wanted` fact about: heat only when the guard enforces the
/// fact's jurisdiction (elsewhere the fact is reputation only, crime.md "Jurisdictions").
#[must_use]
pub fn seen_wanted(
    player: PlayerId,
    guard_law: Option<&JurisdictionId>,
    wanted_about: &JurisdictionId,
    cfg: &HeatConfig,
    tick: u64,
) -> Option<HeatRaise> {
    (guard_law == Some(wanted_about))
        .then(|| HeatRaise::new(player, wanted_about.clone(), HeatCause::SeenWanted, cfg, tick))
}
