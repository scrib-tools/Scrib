//! `LW9a` headless tests (crime.md "Tests": Reports, Jurisdictions; crime roadmap LW9 "stopped
//! reporter files nothing"): a stub `WitnessQuery` answers, a test assess system writes
//! `OffenceAssessed`, the host files, advances and delivers.

use bevy_app::{App, FixedUpdate};
use bevy_time::{Fixed, Time};
use sf_ai::AwarenessBand;
use sf_coords::WorldPos;
use sf_crime::{
    Amount, BountyRule, CancelCause, CrimeEffect, CrimeId, ExpelRule, JurisdictionId, JurisdictionRules, LawActorView,
    OffenceAttempt, OffenceCtx, OffenceDef, OffenceTable, PlaceView, ReactionIn, ReactionRules, Recognition, ReportIn,
    ReportRules, ReportState, ReportTarget, Response, RoleAmounts, StopBy, StopIn, Witness, WitnessQuery,
    WitnessRequest, WitnessRule, WitnessView, assess,
};
use sf_ids::{ActorKey, PlayerId};
use sf_interaction_bevy::{InteractionPlugin, InteractionTick};
use sf_records::RecordId;
use sf_script_bevy::sf_script::ScriptRuntime;
use sf_script_bevy::{Scripts, ScriptsPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;
use crate::CrimePursuitSettings;
use crate::reports::{DESCRIBE_AT, IDENTIFY_AT, REPORT_TIMEOUT_S};

pub(crate) const PASSER: ActorKey = ActorKey(12);
pub(crate) const GUARD: ActorKey = ActorKey(4);
const B_GUARD: ActorKey = ActorKey(5);
/// Fixed rate of the test app: 2 Hz, so 30 s are 60 ticks.
const HZ: f64 = 2.0;

fn rid(s: &str) -> RecordId {
    RecordId::new(s)
}

pub(crate) fn jur(s: &str) -> JurisdictionId {
    JurisdictionId(rid(s))
}

/// A: the origin; B: anywhere else.
pub(crate) fn place_in(j: &str) -> PlaceView {
    let pos = if j == "a" { WorldPos::ORIGIN } else { WorldPos::ORIGIN.offset(glam::Vec3::X * 500.0) };
    PlaceView { worldspace: None, pos }
}

struct Places;

impl JurisdictionRules for Places {
    fn at(&self, p: &PlaceView) -> JurisdictionId {
        if p.pos == WorldPos::ORIGIN { jur("a") } else { jur("b") }
    }

    fn of_law(&self, _: &LawActorView) -> Option<JurisdictionId> {
        None
    }
}

struct NoReactions;

impl ReactionRules for NoReactions {
    fn react(&self, _: &ReactionIn<'_>) -> Option<Response> {
        None
    }
}

/// Every observer reports to `GUARD`; a bribe of 50 or more stops it.
struct ToGuard;

impl ReportRules for ToGuard {
    fn target(&self, q: &ReportIn<'_>) -> Option<ReportTarget> {
        q.observed.then_some(ReportTarget::Guard(GUARD))
    }

    fn stop(&self, q: &StopIn<'_>) -> bool {
        matches!(q.by, StopBy::Bribe { gold } if gold >= 50)
    }
}

/// The stub `WitnessQuery`: whoever the test puts here saw it.
#[derive(Resource, Default)]
struct StubWitnesses(Vec<(ActorKey, f32)>);

impl WitnessQuery for StubWitnesses {
    fn witnesses(&self, q: &WitnessRequest) -> Vec<Witness> {
        self.0
            .iter()
            .map(|&(actor, visibility)| Witness {
                actor,
                saw: true,
                heard: true,
                is_victim: q.victim == Some(actor),
                can_report: true,
                band: AwarenessBand::Alerted,
                visibility,
            })
            .collect()
    }
}

/// Theft: a quarter of the value, at least 1.
fn theft() -> OffenceDef {
    OffenceDef {
        id: rid("theft"),
        bounty: BountyRule::PerValue { mult: 0.25, min: 1 },
        witness: WitnessRule::Seen,
        provoke: RoleAmounts { witness: Amount::PerArg(0.0), victim: Amount::PerArg(0.0) },
        disposition: RoleAmounts { witness: Amount::PerArg(0.0), victim: Amount::PerArg(0.0) },
        expels: ExpelRule::NamedFaction,
        say: None,
    }
}

/// The game's assess step, here over the stub query.
#[allow(clippy::needless_pass_by_value)]
fn stub_assess(
    mut attempted: MessageReader<OffenceAttempted>,
    stub: Res<StubWitnesses>,
    rules: Res<CrimeLawRules>,
    settings: Res<CrimeReportSettings>,
    mut out: MessageWriter<OffenceAssessed>,
) {
    for OffenceAttempted(attempt) in attempted.read() {
        let def = rules.offences.get(&attempt.kind).expect("theft");
        let request = WitnessRequest::for_attempt(attempt, def, 30.0);
        let views: Vec<WitnessView> = stub
            .witnesses(&request)
            .into_iter()
            .map(|w| WitnessView { law: (w.actor == GUARD).then(|| jur("a")), knows_offender: false, witness: w })
            .collect();
        let assessment = assess(&OffenceCtx {
            attempt,
            def,
            witnesses: &views,
            disguise: 0.0,
            jurisdictions: &Places,
            reactions: &NoReactions,
            reports: &ToGuard,
            recognition: &settings.recognition,
        });
        out.write(OffenceAssessed { attempt: attempt.clone(), assessment });
    }
}

#[derive(Resource, Default)]
pub(crate) struct Got {
    pub(crate) filed: Vec<Report>,
    changed: Vec<ReportState>,
    pub(crate) committed: Vec<OffenceCommitted>,
    pub(crate) effects: Vec<CrimeEffect>,
}

type Report = sf_crime::Report;

#[allow(clippy::needless_pass_by_value)]
fn gather(
    mut got: ResMut<Got>,
    mut filed: MessageReader<ReportFiled>,
    mut changed: MessageReader<ReportStateChanged>,
    mut committed: MessageReader<OffenceCommitted>,
    mut effects: MessageReader<LawEffect>,
) {
    got.filed.extend(filed.read().map(|f| f.0.clone()));
    got.changed.extend(changed.read().map(|c| c.0.state));
    got.committed.extend(committed.read().cloned());
    got.effects.extend(effects.read().map(|e| e.0.clone()));
}

pub(crate) fn app(witnesses: Vec<(ActorKey, f32)>) -> App {
    let mut app = App::new();
    app.insert_resource(Scripts::new(ScriptRuntime::default()))
        .add_plugins((TunablesPlugin, ScriptsPlugin, InteractionPlugin, CrimeHostPlugin))
        .insert_resource(Time::<Fixed>::from_hz(HZ))
        .insert_resource(StubWitnesses(witnesses))
        .init_resource::<Got>()
        .add_systems(FixedUpdate, stub_assess.in_set(CrimeHostSystems::Assess))
        .add_systems(FixedUpdate, gather.after(CrimeHostSystems::Reports));
    let mut table = OffenceTable::default();
    table.insert(theft());
    app.world_mut().resource_mut::<CrimeLawRules>().offences = table;
    app.world_mut().resource_mut::<CrimeView>().bounties.insert((PlayerId::HOST, jur("a")), 5);
    app.update();
    app
}

pub(crate) fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

pub(crate) fn now(app: &App) -> u64 {
    app.world().resource::<InteractionTick>().0.0
}

/// A 40-gold theft in `j`, filed by the host's own path, then one tick (assess, file).
fn steal_in(app: &mut App, j: &str) {
    steal_by(app, &[PlayerId::HOST], j);
}

/// The same theft by each of `offenders`, in one tick.
pub(crate) fn steal_by(app: &mut App, offenders: &[PlayerId], j: &str) {
    let tick_now = now(app);
    for &offender in offenders {
        write_theft(app, offender, j, tick_now);
    }
    tick(app);
}

fn write_theft(app: &mut App, offender: PlayerId, j: &str, tick_now: u64) {
    app.world_mut().write_message(OffenceAttempted(OffenceAttempt {
        offender,
        kind: rid("theft"),
        victim: None,
        subject: None,
        item: Some(rid("silver spoon")),
        arg: 40,
        faction: None,
        victim_aware: false,
        place: place_in(j),
        tick: tick_now,
    }));
}

pub(crate) fn update(app: &mut App, report: sf_crime::ReportId, event: sf_crime::ReportEvent) {
    app.world_mut().write_message(ReportUpdate { report, event });
    tick(app);
}

pub(crate) fn got(app: &mut App) -> Got {
    std::mem::take(&mut *app.world_mut().resource_mut::<Got>())
}

pub(crate) fn set_bounty(effects: &[CrimeEffect]) -> Vec<(JurisdictionId, i32)> {
    effects
        .iter()
        .filter_map(|e| match e {
            CrimeEffect::SetBounty { jurisdiction, value, .. } => Some((jurisdiction.clone(), *value)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_delivered_report_sets_the_bounty_in_the_crimes_jurisdiction_once() {
    let mut app = app(vec![(PASSER, 1.0)]);
    steal_in(&mut app, "a");
    let g = got(&mut app);
    assert_eq!(g.filed.len(), 1, "{:?}", g.filed);
    let report = g.filed[0].clone();
    assert_eq!((report.reporter, &report.target, report.recognition), (PASSER, &ReportTarget::Guard(GUARD), Recognition::Identified));
    assert_eq!((report.jurisdiction.clone(), report.crime), (jur("a"), CrimeId(1)));
    assert!(g.effects.is_empty(), "no bounty at sight");

    update(&mut app, report.id, sf_crime::ReportEvent::Started { guard: GUARD });
    assert!(got(&mut app).effects.is_empty(), "no bounty on the way");
    // A guard of B receives it: the bounty still lands in A, the crime's.
    update(&mut app, report.id, sf_crime::ReportEvent::Arrived { guard: B_GUARD });
    let g = got(&mut app);
    assert_eq!(g.changed, vec![ReportState::Delivered]);
    assert_eq!(set_bounty(&g.effects), vec![(jur("a"), 15)], "5 before + a quarter of 40");
    assert_eq!(g.committed.len(), 1);
    assert_eq!((g.committed[0].crime, g.committed[0].bounty_added, g.committed[0].cause.reporter), (CrimeId(1), 10, PASSER));
    let law = app.world().resource::<CrimeLaw>();
    assert_eq!(law.reports().count(), 0, "settled reports leave");
    assert_eq!(law.ledger(PlayerId::HOST, &jur("a")).expect("A's ledger").causes.len(), 1);
    assert!(law.ledger(PlayerId::HOST, &jur("b")).is_none());
}

#[test]
fn a_guard_witness_delivers_on_the_next_tick_and_two_reports_charge_once() {
    let mut app = app(vec![(GUARD, 1.0), (PASSER, 1.0)]);
    steal_in(&mut app, "b");
    let g = got(&mut app);
    assert_eq!(g.filed.len(), 2);
    // The tick after the attempt's: the guard's own report, in B (no bounty there before).
    assert_eq!(set_bounty(&g.effects), vec![(jur("b"), 10)]);
    let passer = app.world().resource::<CrimeLaw>().reports().next().expect("the passer's report").id;
    update(&mut app, passer, sf_crime::ReportEvent::Arrived { guard: GUARD });
    let g = got(&mut app);
    assert!(set_bounty(&g.effects).is_empty(), "the same crime is charged once");
    assert!(g.committed.is_empty());
    assert_eq!(app.world().resource::<CrimeLaw>().ledger(PlayerId::HOST, &jur("b")).unwrap().causes.len(), 2);
}

#[test]
fn a_stopped_reporter_files_nothing() {
    let cancel: [(sf_crime::ReportEvent, CancelCause); 2] = [
        (sf_crime::ReportEvent::ReporterDied, CancelCause::Dead),
        (sf_crime::ReportEvent::ReporterDowned, CancelCause::Downed),
    ];
    for (event, cause) in cancel {
        let mut app = app(vec![(PASSER, 1.0)]);
        steal_in(&mut app, "a");
        let id = got(&mut app).filed[0].id;
        update(&mut app, id, event);
        update(&mut app, id, sf_crime::ReportEvent::Arrived { guard: GUARD });
        let g = got(&mut app);
        assert_eq!(g.changed, vec![ReportState::Cancelled(cause)]);
        assert!(g.effects.is_empty() && g.committed.is_empty(), "{cause:?} files nothing");
    }

    // A bribe the rules accept; a smaller one changes nothing.
    let mut app = app(vec![(PASSER, 1.0)]);
    steal_in(&mut app, "a");
    let id = got(&mut app).filed[0].id;
    app.world_mut().write_message(LawCommand::StopReport { report: id, by: StopBy::Bribe { gold: 50 } });
    tick(&mut app);
    assert!(got(&mut app).changed.is_empty(), "the default rules: no bribe stops a report");
    app.world_mut().resource_mut::<CrimeLawRules>().stops = Arc::new(ToGuard);
    app.world_mut().write_message(LawCommand::StopReport { report: id, by: StopBy::Bribe { gold: 10 } });
    tick(&mut app);
    assert!(got(&mut app).changed.is_empty(), "too small");
    app.world_mut().write_message(LawCommand::StopReport { report: id, by: StopBy::Bribe { gold: 50 } });
    tick(&mut app);
    assert_eq!(got(&mut app).changed, vec![ReportState::Cancelled(CancelCause::Bribed)]);
    update(&mut app, id, sf_crime::ReportEvent::Arrived { guard: GUARD });
    assert!(got(&mut app).effects.is_empty());
}

#[test]
fn the_timeout_tunable_cancels_a_report_that_never_arrives() {
    let mut app = app(vec![(PASSER, 1.0)]);
    // Nobody carries it: the timed carrier (`crate::pursuit::carry_reports`) is off.
    app.world_mut().resource_mut::<CrimePursuitSettings>().enabled = false;
    app.world_mut().write_message(SetTunable::new(REPORT_TIMEOUT_S.name(), "30", SetBy::Console));
    app.update();
    steal_in(&mut app, "a");
    let _ = got(&mut app);
    for _ in 0..58 {
        tick(&mut app);
    }
    assert!(got(&mut app).changed.is_empty(), "30 s at 2 Hz is 60 ticks");
    tick(&mut app);
    tick(&mut app);
    let g = got(&mut app);
    assert_eq!(g.changed, vec![ReportState::Cancelled(CancelCause::Timeout)]);
    assert!(g.effects.is_empty());

    // Classic delivers at the timeout instead.
    let mut app = app_classic();
    steal_in(&mut app, "a");
    for _ in 0..60 {
        tick(&mut app);
    }
    assert_eq!(set_bounty(&got(&mut app).effects), vec![(jur("a"), 15)]);
}

fn app_classic() -> App {
    let mut app = app(vec![(PASSER, 1.0)]);
    app.world_mut().resource_mut::<CrimeLawRules>().on_timeout = sf_crime::TimeoutPolicy::Deliver;
    app.world_mut().write_message(SetTunable::new(REPORT_TIMEOUT_S.name(), "30", SetBy::Console));
    app.update();
    app
}

#[test]
fn a_description_holds_until_identify_and_pardon_ends_it_all() {
    // Visibility 0.5: a description at the defaults (0.25 / 0.6).
    let mut app = app(vec![(PASSER, 0.5)]);
    steal_in(&mut app, "a");
    let report = got(&mut app).filed[0].clone();
    assert_eq!(report.recognition, Recognition::Description);
    update(&mut app, report.id, sf_crime::ReportEvent::Arrived { guard: GUARD });
    let g = got(&mut app);
    assert!(set_bounty(&g.effects).is_empty(), "a description charges nothing at delivery");
    assert_eq!(app.world().resource::<CrimeLaw>().ledger(PlayerId::HOST, &jur("a")).unwrap().held, vec![(CrimeId(1), 10)]);
    app.world_mut().write_message(LawCommand::Identify { player: PlayerId::HOST, jurisdiction: jur("a") });
    tick(&mut app);
    assert_eq!(set_bounty(&got(&mut app).effects), vec![(jur("a"), 15)]);

    // Pardon: a crime filed before it and delivered after charges nothing.
    steal_in(&mut app, "a");
    let late = got(&mut app).filed[0].id;
    app.world_mut().write_message(LawCommand::Pardon { player: PlayerId::HOST, jurisdiction: jur("a") });
    tick(&mut app);
    let g = got(&mut app);
    assert!(matches!(&g.effects[..], [CrimeEffect::Pardon(p)] if p.through == CrimeId(2) && p.jurisdiction == jur("a")));
    update(&mut app, late, sf_crime::ReportEvent::Arrived { guard: GUARD });
    assert!(set_bounty(&got(&mut app).effects).is_empty(), "pardoned");
}

#[test]
fn the_recognition_tunables_decide_identified_or_described() {
    let mut app = app(vec![(PASSER, 0.5)]);
    app.world_mut().write_message(SetTunable::new(IDENTIFY_AT.name(), "0.4", SetBy::Console));
    app.update();
    steal_in(&mut app, "a");
    assert_eq!(got(&mut app).filed[0].recognition, Recognition::Identified);
    app.world_mut().write_message(SetTunable::new(DESCRIBE_AT.name(), "0.45", SetBy::Console));
    app.world_mut().write_message(SetTunable::new(IDENTIFY_AT.name(), "0.9", SetBy::Console));
    app.update();
    steal_in(&mut app, "a");
    assert_eq!(got(&mut app).filed[0].recognition, Recognition::Description);
}

#[test]
fn reports_and_ledgers_survive_a_save_round_trip() {
    let mut app = app(vec![(PASSER, 1.0)]);
    app.world_mut().resource_mut::<CrimeView>().players = vec![tests_host::player(PlayerId::HOST, 1, sf_script_bevy::PLAYER)];
    steal_in(&mut app, "a");
    let saved = crime_save(app.world()).expect("a section");
    let before = app.world().resource::<CrimeLaw>().clone();
    let mut b = self::app(vec![(PASSER, 1.0)]);
    b.world_mut().resource_mut::<CrimeView>().players = vec![tests_host::player(PlayerId::HOST, 1, sf_script_bevy::PLAYER)];
    crime_load(b.world_mut(), saved);
    assert_eq!(*b.world().resource::<CrimeLaw>(), before);
    let id = before.reports().next().expect("open report").id;
    update(&mut b, id, sf_crime::ReportEvent::Arrived { guard: GUARD });
    assert_eq!(set_bounty(&got(&mut b).effects), vec![(jur("a"), 15)], "the loaded report delivers");
}
