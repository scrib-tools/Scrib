//! Reports and bounty on the host (`docs/specs/crime.md` "Reports and recognition", "Jurisdictions,
//! bounty and heat", "Commands and events"; slice `LW9a`). A witness never adds bounty: it walks a
//! report to the law, and the bounty lands when it arrives.
//!
//! - **Assess** ([`CrimeHostSystems::Assess`]): the game reads [`OffenceAttempted`], asks its
//!   [`sf_crime::WitnessQuery`] (the AI lane's event-time query, `sf_ai_bevy::AiWitnesses`) and its
//!   own rules (`sf_crime::assess`; Morrowind's `mw_assess` borrows its actors' stats per call, so
//!   assessing is the game's system, not a host rule slot) and writes [`OffenceAssessed`].
//!   [`CrimeReportSettings::recognition`] is the framework's recognition from the tunables.
//! - **File** ([`file_assessed`]): a seen batch opens a [`CrimeId`] in the crime's jurisdiction's
//!   [`CrimeLedger`] and files one `Pending` [`Report`] per planned reporter ([`ReportFiled`]: the
//!   AI lane's `AI22` walks it to `Report::target`). Unseen: nothing.
//! - **Advance** ([`advance_reports`]): [`ReportUpdate`]s (AI22's walk started or arrived, the
//!   reporter died or is downed) and [`LawCommand::StopReport`] (a bribe or threat, settled by
//!   [`CrimeLawRules::stops`] with a seeded roll) in write order, then one `Tick` per open report
//!   (a guard witness delivers on its first tick; past `crime.report.timeout_s`, Modern cancels and
//!   Classic delivers). Every change goes out as [`ReportStateChanged`]; settled reports leave
//!   [`CrimeLaw`].
//! - **Deliver**: `sf_crime::deliver` on the ledger of the report's own jurisdiction, with the
//!   bounty the game reports in [`CrimeView::bounties`]; a charge goes out as
//!   [`LawEffect`]`(CrimeEffect::SetBounty)` for the game to write into its bounty stat, the
//!   crime's first delivery as [`OffenceCommitted`]. Several deliveries in one tick add up.
//! - **Commands** ([`LawCommand`]): `Identify` moves the held sums of `Description` reports onto
//!   the bounty; `Pardon` (paid fine, served sentence, a script's bounty reaching 0) pardons every
//!   crime id so far and drops held sums: [`LawEffect`]`(CrimeEffect::Pardon)`, and a report of a
//!   pardoned crime that arrives later charges nothing.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use sf_crime::{
    Assessment, BountyCause, CrimeEffect, CrimeId, CrimeLedger, JurisdictionId, OffenceAttempt, OffenceTable, Report,
    ReportChanged, ReportEvent, ReportId, ReportIn, ReportPolicy, ReportRules, ReportTarget, StandardRecognition, StopBy,
    TimeoutPolicy, deliver, file_reports, roll_seed, stop_report,
};
use sf_ids::PlayerId;
use sf_interaction_bevy::InteractionTick;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};

use crate::host::CrimeView;

// --- Tunables ---------------------------------------------------------------------------------

/// Gameplay metadata (net `Gameplay`, scope `Dev`, source `Guess`, live).
const fn gp(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

pub const REPORT_TIMEOUT_S: Def<f32> = gp(def!(float "crime.report.timeout_s" = 180.0)
    .range(30.0, 900.0)
    .help("Sim seconds a witness has to reach the law; past it Modern drops the report, Classic delivers it (crime.md)"));
pub const IDENTIFY_AT: Def<f32> = gp(def!(float "crime.recognition.identify_at" = 0.6)
    .range(0.0, 1.0)
    .help("Visibility x (1 - disguise) at or above which an alerted witness identifies the offender"));
pub const DESCRIBE_AT: Def<f32> = gp(def!(float "crime.recognition.describe_at" = 0.25)
    .range(0.0, 1.0)
    .help("Visibility x (1 - disguise) at or above which a witness can describe the offender"));

/// The report tunables, bound by [`crate::CrimeHostPlugin`].
pub const REPORT_TUNABLES: &[&dyn AnyDef] = &[&REPORT_TIMEOUT_S, &IDENTIFY_AT, &DESCRIBE_AT];

/// The values of [`REPORT_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CrimeReportSettings {
    pub timeout_s: f32,
    /// The framework's recognition (Modern); a Classic game assesses with `ClassicRecognition`.
    pub recognition: StandardRecognition,
}

impl Default for CrimeReportSettings {
    fn default() -> Self {
        Self {
            timeout_s: REPORT_TIMEOUT_S.default_value(),
            recognition: StandardRecognition {
                identify_at: IDENTIFY_AT.default_value(),
                describe_at: DESCRIBE_AT.default_value(),
            },
        }
    }
}

// --- Rules and state ----------------------------------------------------------------------------

/// No bribe or threat stops a report (the default; Morrowind has no such dialogue).
struct NeverStop;

impl ReportRules for NeverStop {
    fn target(&self, _: &ReportIn<'_>) -> Option<ReportTarget> {
        None
    }
}

/// The game's law rules for reports.
#[derive(Resource, Clone)]
pub struct CrimeLawRules {
    /// The offence defs: the delivery sum of each report's kind.
    pub offences: OffenceTable,
    /// Modern `Cancel` (RDR2, KCD2), Classic `Deliver` (crime-adapter.md "Open questions" 2).
    pub on_timeout: TimeoutPolicy,
    /// Settles [`LawCommand::StopReport`] (`ReportRules::stop`).
    pub stops: Arc<dyn ReportRules>,
}

impl Default for CrimeLawRules {
    fn default() -> Self {
        Self {
            offences: OffenceTable::default(),
            on_timeout: TimeoutPolicy::Cancel,
            // tunables: const (rule slot: no bribe or threat stops a report unless the game's rules say so)
            stops: Arc::new(NeverStop),
        }
    }
}

/// The host's law state: one [`CrimeLedger`] per (player, jurisdiction) and the open reports.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CrimeLaw {
    pub(crate) ledgers: BTreeMap<(PlayerId, JurisdictionId), CrimeLedger>,
    /// Open (unsettled) reports.
    pub(crate) reports: BTreeMap<ReportId, Report>,
    /// The id the next report gets.
    pub(crate) next_report: ReportId,
}

impl CrimeLaw {
    #[must_use]
    pub fn ledger(&self, player: PlayerId, jurisdiction: &JurisdictionId) -> Option<&CrimeLedger> {
        self.ledgers.get(&(player, jurisdiction.clone()))
    }

    /// The ledger a game's own settlement writes (Morrowind's `PayFine` pardons in it).
    pub fn ledger_mut(&mut self, player: PlayerId, jurisdiction: &JurisdictionId) -> &mut CrimeLedger {
        self.ledgers.entry((player, jurisdiction.clone())).or_default()
    }

    /// One player's ledgers, by jurisdiction.
    pub fn ledgers_of(&self, player: PlayerId) -> impl Iterator<Item = (&JurisdictionId, &CrimeLedger)> {
        self.ledgers.iter().filter(move |((p, _), _)| *p == player).map(|((_, j), l)| (j, l))
    }

    #[must_use]
    pub fn report(&self, id: ReportId) -> Option<&Report> {
        self.reports.get(&id)
    }

    /// The open reports, by id.
    pub fn reports(&self) -> impl Iterator<Item = &Report> {
        self.reports.values()
    }

    /// Puts a loaded player's ledgers and open reports back (`crime_load`) at tick `now`: a report's age is not saved in
    /// this session's ticks, so its timeout starts again.
    pub(crate) fn restore(&mut self, player: PlayerId, ledgers: Vec<(JurisdictionId, CrimeLedger)>, reports: Vec<Report>, now: u64) {
        self.ledgers.retain(|(p, _), _| *p != player);
        self.reports.retain(|_, r| r.offender != player);
        for (j, l) in ledgers {
            self.ledgers.insert((player, j), l);
        }
        for mut r in reports {
            // The saved offender id may differ from this session's (a co-op join order): the key decides.
            r.offender = player;
            r.born = now;
            self.next_report = ReportId(self.next_report.0.max(r.id.0 + 1));
            self.reports.insert(r.id, r);
        }
    }
}

// --- Messages -----------------------------------------------------------------------------------

/// An offence the game assessed (its witness query and rules): the host files its reports.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct OffenceAssessed {
    pub attempt: OffenceAttempt,
    pub assessment: Assessment,
}

/// What happened to a report (AI22's walk, the reporter's death or downing).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportUpdate {
    pub report: ReportId,
    pub event: ReportEvent,
}

/// Law commands to the host (dialogue, scripts, the AI lane).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum LawCommand {
    /// A guard recognised the player from a description: held sums become bounty.
    Identify { player: PlayerId, jurisdiction: JurisdictionId },
    /// Paid up: every crime so far is pardoned, held sums dropped.
    Pardon { player: PlayerId, jurisdiction: JurisdictionId },
    /// A bribe or threat on a reporter on its way.
    StopReport { report: ReportId, by: StopBy },
}

/// A report was filed (AI22 starts its walk to `Report::target`).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ReportFiled(pub Report);

/// A report's state changed.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ReportStateChanged(pub ReportChanged);

/// A crime reached the law for the first time.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct OffenceCommitted {
    pub player: PlayerId,
    pub crime: CrimeId,
    pub jurisdiction: JurisdictionId,
    /// Charged now (0 when a `Description` held it).
    pub bounty_added: i32,
    pub cause: BountyCause,
    pub tick: u64,
}

/// What the game applies: `SetBounty` into the jurisdiction's bounty stat, `Pardon` to the
/// witnesses (AI calm-down, AI29 ends the pursuit).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct LawEffect(pub CrimeEffect);

// --- Systems --------------------------------------------------------------------------------------

/// Files the reports of each assessed, seen offence (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn file_assessed(
    mut assessed: MessageReader<OffenceAssessed>,
    mut law: ResMut<CrimeLaw>,
    mut filed: MessageWriter<ReportFiled>,
) {
    for OffenceAssessed { attempt, assessment } in assessed.read() {
        if !assessment.seen {
            continue;
        }
        let law = &mut *law;
        let ledger = law.ledgers.entry((attempt.offender, assessment.jurisdiction.clone())).or_default();
        let crime = ledger.open();
        for report in file_reports(assessment, crime, attempt, &mut law.next_report) {
            filed.write(ReportFiled(report.clone()));
            law.reports.insert(report.id, report);
        }
    }
}

/// The bounty a tick's deliveries start from: the game's, plus what this tick already charged.
struct Bounties<'a> {
    view: Option<&'a CrimeView>,
    now: BTreeMap<(PlayerId, JurisdictionId), i32>,
}

impl Bounties<'_> {
    fn get(&self, key: &(PlayerId, JurisdictionId)) -> i32 {
        self.now.get(key).copied().unwrap_or_else(|| self.view.and_then(|v| v.bounties.get(key).copied()).unwrap_or(0))
    }
}

/// Report events, stops, the tick, deliveries and law commands (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn advance_reports(
    mut updates: MessageReader<ReportUpdate>,
    mut commands: MessageReader<LawCommand>,
    mut law: ResMut<CrimeLaw>,
    rules: Res<CrimeLawRules>,
    settings: Res<CrimeReportSettings>,
    view: Option<Res<CrimeView>>,
    tick: Res<InteractionTick>,
    fixed: Option<Res<Time<Fixed>>>,
    mut out: ReportOut,
) {
    let now = tick.0.0;
    // tunables: const (fallback: Bevy's default fixed rate, 64 Hz, when no fixed clock exists)
    let hz = fixed.map_or(64.0, |f| 1.0 / f.timestep().as_secs_f64().max(1e-6));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // seconds in 30..900 at a fixed rate
    let timeout_ticks = ((f64::from(settings.timeout_s.max(0.0)) * hz).round() as u64).max(1);
    let policy = ReportPolicy { timeout_ticks, on_timeout: rules.on_timeout };
    let mut bounties = Bounties { view: view.as_deref(), now: BTreeMap::new() };
    let law = &mut *law;

    let mut changes: Vec<ReportChanged> = Vec::new();
    for u in updates.read() {
        if let Some(r) = law.reports.get_mut(&u.report) {
            changes.extend(r.apply(u.event, policy, now));
        }
    }
    let mut law_commands = Vec::new();
    for c in commands.read() {
        match c {
            LawCommand::StopReport { report, by } => {
                if let Some(r) = law.reports.get_mut(report) {
                    let attempt = u32::try_from(r.id.0).unwrap_or(u32::MAX);
                    let seed = roll_seed(r.offender.index(), r.reporter.0, attempt, now);
                    changes.extend(stop_report(r, *by, rules.stops.as_ref(), seed, now));
                }
            }
            other => law_commands.push(other.clone()),
        }
    }
    for r in law.reports.values_mut() {
        changes.extend(r.apply(ReportEvent::Tick, policy, now));
    }

    for change in changes {
        if change.state == sf_crime::ReportState::Delivered
            && let Some(report) = law.reports.get(&change.report)
        {
            deliver_one(report, &rules, &mut law.ledgers, &mut bounties, now, &mut out);
        }
        out.changed.write(ReportStateChanged(change));
    }
    law.reports.retain(|_, r| !r.state.is_settled());

    for c in law_commands {
        match c {
            LawCommand::Identify { player, jurisdiction } => {
                let key = (player, jurisdiction.clone());
                let Some(ledger) = law.ledgers.get_mut(&key) else { continue };
                let sum = ledger.identify();
                if sum != 0 {
                    let value = bounties.get(&key).saturating_add(sum).max(0);
                    bounties.now.insert(key, value);
                    out.effects.write(LawEffect(CrimeEffect::SetBounty { player, jurisdiction, value }));
                }
            }
            LawCommand::Pardon { player, jurisdiction } => {
                let ledger = law.ledgers.entry((player, jurisdiction.clone())).or_default();
                out.effects.write(LawEffect(CrimeEffect::Pardon(ledger.pardon(player, jurisdiction, now))));
            }
            LawCommand::StopReport { .. } => {}
        }
    }
}

/// The messages [`advance_reports`] writes.
#[derive(bevy_ecs::system::SystemParam)]
pub struct ReportOut<'w> {
    changed: MessageWriter<'w, ReportStateChanged>,
    committed: MessageWriter<'w, OffenceCommitted>,
    effects: MessageWriter<'w, LawEffect>,
}

fn deliver_one(
    report: &Report,
    rules: &CrimeLawRules,
    ledgers: &mut BTreeMap<(PlayerId, JurisdictionId), CrimeLedger>,
    bounties: &mut Bounties<'_>,
    now: u64,
    out: &mut ReportOut<'_>,
) {
    // An unknown kind was refused at assess (the game resolves the def there): nothing to charge.
    let Ok(def) = rules.offences.get(&report.kind) else { return };
    let key = (report.offender, report.jurisdiction.clone());
    let ledger = ledgers.entry(key.clone()).or_default();
    let Some(d) = deliver(report, def, ledger, bounties.get(&key), now) else { return };
    if d.charged != 0 {
        bounties.now.insert(key, d.bounty);
        out.effects.write(LawEffect(CrimeEffect::SetBounty {
            player: report.offender,
            jurisdiction: report.jurisdiction.clone(),
            value: d.bounty,
        }));
    }
    if d.first {
        out.committed.write(OffenceCommitted {
            player: report.offender,
            crime: report.crime,
            jurisdiction: report.jurisdiction.clone(),
            bounty_added: d.charged,
            cause: d.cause,
            tick: now,
        });
    }
}
