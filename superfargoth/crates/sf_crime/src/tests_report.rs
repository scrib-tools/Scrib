//! `LW2b` report tests (crime.md "Tests": Reports, recognition tiers, every cancel cause;
//! Jurisdictions: a `Wanted` fact about A held by a B guard raises no heat).

use glam::{IVec3, Vec3};
use sf_ai::AwarenessBand;
use sf_coords::WorldPos;
use sf_ids::{ActorKey, PlayerId};
use sf_records::RecordId;

use crate::{
    Assessment, CancelCause, ClassicRecognition, CrimeId, HeatCause, HeatConfig, HeatRaise, JurisdictionId,
    OffenceAttempt, PlaceView, PlannedReport, Recognition, RecognitionIn, RecognitionRules, Report, ReportChanged,
    ReportEvent, ReportId, ReportIn, ReportPlan, ReportPolicy, ReportRules, ReportState, ReportTarget,
    StandardRecognition, StopBy, StopIn, TimeoutPolicy, file_reports, seen_wanted, stop_report,
};

const PASSER: ActorKey = ActorKey(12);
const GUARD: ActorKey = ActorKey(4);
const OTHER_GUARD: ActorKey = ActorKey(5);
const BORN: u64 = 100;
const MODERN: ReportPolicy = ReportPolicy { timeout_ticks: 50, on_timeout: TimeoutPolicy::Cancel };
const CLASSIC: ReportPolicy = ReportPolicy { timeout_ticks: 50, on_timeout: TimeoutPolicy::Deliver };

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn jur(s: &str) -> JurisdictionId {
    JurisdictionId(id(s))
}

fn place(x: f32) -> PlaceView {
    PlaceView { worldspace: None, pos: WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, 0.0)) }
}

fn attempt() -> OffenceAttempt {
    OffenceAttempt {
        offender: PlayerId::HOST,
        kind: id("theft"),
        victim: None,
        subject: None,
        item: Some(id("silver spoon")),
        arg: 40,
        faction: None,
        victim_aware: false,
        place: place(-10.0),
        tick: BORN,
    }
}

fn assessment(seen: bool) -> Assessment {
    Assessment {
        jurisdiction: jur("a"),
        seen,
        per_witness: Vec::new(),
        reports: ReportPlan(vec![
            PlannedReport { reporter: GUARD, target: ReportTarget::Guard(GUARD), recognition: Recognition::Identified },
            PlannedReport { reporter: PASSER, target: ReportTarget::Post(place(-50.0)), recognition: Recognition::Unknown },
        ]),
    }
}

/// The passer's report, pending.
fn passer_report() -> Report {
    let mut next = ReportId(1);
    file_reports(&assessment(true), CrimeId(3), &attempt(), &mut next).remove(1)
}

fn changed(state: ReportState, tick: u64) -> ReportChanged {
    ReportChanged { report: ReportId(2), player: PlayerId::HOST, state, tick }
}

/// One way to cancel a walking report.
type Cancel = fn(&mut Report) -> Option<ReportChanged>;

#[test]
fn file_reports_copies_the_crime_one_per_planned_reporter() {
    let mut next = ReportId(7);
    let reports = file_reports(&assessment(true), CrimeId(3), &attempt(), &mut next);
    assert_eq!(next, ReportId(9));
    assert_eq!(reports.iter().map(|r| (r.id, r.reporter)).collect::<Vec<_>>(), [(ReportId(7), GUARD), (ReportId(8), PASSER)]);
    let r = &reports[1];
    assert_eq!(
        *r,
        Report {
            id: ReportId(8),
            crime: CrimeId(3),
            offender: PlayerId::HOST,
            reporter: PASSER,
            jurisdiction: jur("a"),
            recognition: Recognition::Unknown,
            target: ReportTarget::Post(place(-50.0)),
            kind: id("theft"),
            arg: 40,
            place: place(-10.0),
            item: Some(id("silver spoon")),
            born: BORN,
            state: ReportState::Pending,
        }
    );
    let mut next = ReportId(7);
    assert!(file_reports(&assessment(false), CrimeId(3), &attempt(), &mut next).is_empty(), "an unseen batch files none");
    assert_eq!(next, ReportId(7));
}

#[test]
fn walk_then_delivery_then_nothing_moves_it() {
    let mut r = passer_report();
    assert_eq!(r.apply(ReportEvent::Tick, MODERN, BORN + 1), None, "a walker does not deliver by itself");
    assert_eq!(r.apply(ReportEvent::Started { guard: GUARD }, MODERN, 110), Some(changed(ReportState::Walking(GUARD), 110)));
    assert_eq!(r.apply(ReportEvent::Started { guard: GUARD }, MODERN, 111), None, "same guard: no change");
    assert_eq!(
        r.apply(ReportEvent::Started { guard: OTHER_GUARD }, MODERN, 112),
        Some(changed(ReportState::Walking(OTHER_GUARD), 112)),
        "re-routed"
    );
    assert_eq!(r.apply(ReportEvent::Arrived { guard: GUARD }, MODERN, 120), Some(changed(ReportState::Delivered, 120)));
    for ev in [ReportEvent::ReporterDied, ReportEvent::Arrived { guard: GUARD }, ReportEvent::Tick] {
        assert_eq!(r.apply(ev, MODERN, 500), None);
    }
    assert_eq!(r.state, ReportState::Delivered);
}

#[test]
fn every_cancel_cause_files_nothing() {
    struct TakesBribes;
    impl ReportRules for TakesBribes {
        fn target(&self, _: &ReportIn<'_>) -> Option<ReportTarget> {
            None
        }
        fn stop(&self, q: &StopIn<'_>) -> bool {
            match q.by {
                StopBy::Bribe { gold } => gold >= 50,
                StopBy::Threat => q.seed.is_multiple_of(2),
            }
        }
    }
    let walking = || {
        let mut r = passer_report();
        r.apply(ReportEvent::Started { guard: GUARD }, MODERN, 110);
        r
    };
    let cases: [(CancelCause, Cancel); 5] = [
        (CancelCause::Dead, |r| r.apply(ReportEvent::ReporterDied, MODERN, 130)),
        (CancelCause::Downed, |r| r.apply(ReportEvent::ReporterDowned, MODERN, 130)),
        (CancelCause::Bribed, |r| stop_report(r, StopBy::Bribe { gold: 50 }, &TakesBribes, 1, 130)),
        (CancelCause::Threatened, |r| stop_report(r, StopBy::Threat, &TakesBribes, 2, 130)),
        (CancelCause::Timeout, |r| r.apply(ReportEvent::Tick, MODERN, BORN + 50)),
    ];
    for (cause, cancel) in cases {
        let mut r = walking();
        let mut c = changed(ReportState::Cancelled(cause), 130);
        if cause == CancelCause::Timeout {
            c.tick = BORN + 50;
        }
        assert_eq!(cancel(&mut r), Some(c), "{cause:?}");
        assert_eq!(r.apply(ReportEvent::Arrived { guard: GUARD }, MODERN, 140), None, "{cause:?}: never delivered");
        assert_eq!(r.state, ReportState::Cancelled(cause));
    }

    let mut r = walking();
    assert_eq!(stop_report(&mut r, StopBy::Bribe { gold: 49 }, &TakesBribes, 1, 130), None, "refused bribe");
    assert_eq!(stop_report(&mut r, StopBy::Threat, &TakesBribes, 1, 130), None, "threat ignored on this seed");
    assert_eq!(r.state, ReportState::Walking(GUARD));
}

#[test]
fn default_rules_never_stop_a_report() {
    struct Classic;
    impl ReportRules for Classic {
        fn target(&self, _: &ReportIn<'_>) -> Option<ReportTarget> {
            None
        }
    }
    let mut r = passer_report();
    assert_eq!(stop_report(&mut r, StopBy::Bribe { gold: 10_000 }, &Classic, 0, 120), None);
    assert_eq!(stop_report(&mut r, StopBy::Threat, &Classic, 0, 120), None);
    assert_eq!(r.state, ReportState::Pending);
}

#[test]
fn timeout_boundary_cancels_modern_and_delivers_classic() {
    let mut r = passer_report();
    assert_eq!(r.apply(ReportEvent::Tick, MODERN, BORN + 49), None);
    assert_eq!(r.apply(ReportEvent::Tick, MODERN, BORN + 50), Some(changed(ReportState::Cancelled(CancelCause::Timeout), BORN + 50)));
    let mut r = passer_report();
    assert_eq!(r.apply(ReportEvent::Tick, CLASSIC, BORN + 49), None);
    assert_eq!(r.apply(ReportEvent::Tick, CLASSIC, BORN + 50), Some(changed(ReportState::Delivered, BORN + 50)));
}

#[test]
fn a_guard_witness_delivers_on_the_next_tick() {
    let mut next = ReportId(1);
    let mut r = file_reports(&assessment(true), CrimeId(3), &attempt(), &mut next).remove(0);
    assert_eq!(r.apply(ReportEvent::Tick, MODERN, BORN), None, "not on the offence tick");
    assert_eq!(
        r.apply(ReportEvent::Tick, MODERN, BORN + 1),
        Some(ReportChanged { report: ReportId(1), player: PlayerId::HOST, state: ReportState::Delivered, tick: BORN + 1 })
    );
}

fn seen(band: AwarenessBand, visibility: f32, disguise: f32) -> RecognitionIn {
    RecognitionIn { band, visibility, disguise, is_law: false, knows_offender: false }
}

#[test]
fn standard_recognition_tiers_exact() {
    let rules = StandardRecognition { identify_at: 0.6, describe_at: 0.25 };
    let alerted = AwarenessBand::Alerted;
    assert_eq!(rules.tier(&seen(alerted, 0.8, 0.0)), Recognition::Identified);
    assert_eq!(rules.tier(&seen(alerted, 0.6, 0.0)), Recognition::Identified, "identify_at is inclusive");
    assert_eq!(rules.tier(&seen(AwarenessBand::Searching, 0.8, 0.0)), Recognition::Description, "not alerted");
    assert_eq!(rules.tier(&seen(alerted, 0.8, 0.5)), Recognition::Description, "disguise halves 0.8 to 0.4");
    assert_eq!(rules.tier(&seen(alerted, 0.25, 0.0)), Recognition::Description, "describe_at is inclusive");
    assert_eq!(rules.tier(&seen(alerted, 0.2, 0.0)), Recognition::Unknown);
    assert_eq!(rules.tier(&seen(alerted, 1.0, 1.0)), Recognition::Unknown, "a full disguise hides the face");

    let law = |q: RecognitionIn| RecognitionIn { is_law: true, ..q };
    let friend = |q: RecognitionIn| RecognitionIn { knows_offender: true, ..q };
    assert_eq!(rules.tier(&law(seen(alerted, 0.2, 0.0))), Recognition::Description, "law: one tier up");
    assert_eq!(rules.tier(&law(seen(AwarenessBand::Curious, 0.8, 0.0))), Recognition::Identified);
    assert_eq!(rules.tier(&friend(seen(alerted, 0.8, 0.5))), Recognition::Identified, "an acquaintance knows the face");
    assert_eq!(rules.tier(&friend(seen(alerted, 0.8, 0.0))), Recognition::Identified, "never above Identified");
}

#[test]
fn classic_recognition_always_identifies() {
    assert_eq!(ClassicRecognition.tier(&seen(AwarenessBand::Unaware, 0.0, 1.0)), Recognition::Identified);
}

#[test]
fn heat_raises_per_cause_and_only_for_the_guards_own_jurisdiction() {
    let cfg = HeatConfig { on_flee: 0.5, on_resist: 1.0, on_seen_wanted: 0.25 };
    let p = PlayerId::HOST;
    let raise = |cause, amount| HeatRaise { player: p, jurisdiction: jur("a"), cause, amount, tick: 9 };
    assert_eq!(HeatRaise::new(p, jur("a"), HeatCause::Fled, &cfg, 9), raise(HeatCause::Fled, 0.5));
    assert_eq!(HeatRaise::new(p, jur("a"), HeatCause::Resisted, &cfg, 9), raise(HeatCause::Resisted, 1.0));
    assert_eq!(
        seen_wanted(p, Some(&jur("a")), &jur("a"), &cfg, 9),
        Some(HeatRaise { player: p, jurisdiction: jur("a"), cause: HeatCause::SeenWanted, amount: 0.25, tick: 9 })
    );
    assert_eq!(seen_wanted(p, Some(&jur("b")), &jur("a"), &cfg, 9), None, "a B guard reads A's Wanted as reputation");
    assert_eq!(seen_wanted(p, None, &jur("a"), &cfg, 9), None, "not law");
}

// --- LW9a: delivery -------------------------------------------------------------------------------

/// Theft: a quarter of the value, at least 1 (40 gold: 10).
fn theft() -> crate::OffenceDef {
    use crate::{Amount, BountyRule, ExpelRule, OffenceDef, RoleAmounts, WitnessRule};
    OffenceDef {
        id: id("theft"),
        bounty: BountyRule::PerValue { mult: 0.25, min: 1 },
        witness: WitnessRule::Seen,
        provoke: RoleAmounts { witness: Amount::PerArg(1.0), victim: Amount::PerArg(1.0) },
        disposition: RoleAmounts { witness: Amount::PerArg(-0.5), victim: Amount::PerArg(-1.0) },
        expels: ExpelRule::NamedFaction,
        say: None,
    }
}

/// A delivered report of crime 3 by `reporter` with `recognition`.
fn delivered(reporter: ActorKey, recognition: Recognition) -> Report {
    let mut r = passer_report();
    r.reporter = reporter;
    r.recognition = recognition;
    r.state = ReportState::Delivered;
    r
}

fn ledger_at(next: u64) -> crate::CrimeLedger {
    crate::CrimeLedger { next_id: CrimeId(next), ..crate::CrimeLedger::default() }
}

#[test]
fn delivery_charges_once_per_crime_and_later_reports_add_a_cause() {
    let mut ledger = ledger_at(4);
    let d = crate::deliver(&delivered(GUARD, Recognition::Identified), &theft(), &mut ledger, 5, 200).unwrap();
    assert_eq!((d.charged, d.bounty, d.held, d.first), (10, 15, 0, true));
    assert_eq!((d.cause.crime, d.cause.reporter, d.cause.tick), (CrimeId(3), GUARD, 200));
    assert_eq!(d.cause.item, Some(id("silver spoon")));
    let again = crate::deliver(&delivered(PASSER, Recognition::Identified), &theft(), &mut ledger, 15, 210).unwrap();
    assert_eq!((again.charged, again.bounty, again.first), (0, 15, false));
    assert_eq!(ledger.causes.iter().map(|c| c.reporter).collect::<Vec<_>>(), vec![GUARD, PASSER]);
}

#[test]
fn an_unknown_reporter_or_a_pardoned_crime_changes_nothing() {
    let mut ledger = ledger_at(4);
    assert_eq!(crate::deliver(&delivered(PASSER, Recognition::Unknown), &theft(), &mut ledger, 5, 200), None);
    let _ = ledger.pardon(PlayerId::HOST, jur("a"), 150);
    assert_eq!(crate::deliver(&delivered(GUARD, Recognition::Identified), &theft(), &mut ledger, 5, 200), None);
    assert!(ledger.causes.is_empty() && ledger.held.is_empty());
}

#[test]
fn a_description_holds_its_sum_until_identified_or_pardoned() {
    let mut ledger = ledger_at(4);
    let d = crate::deliver(&delivered(PASSER, Recognition::Description), &theft(), &mut ledger, 0, 200).unwrap();
    assert_eq!((d.charged, d.bounty, d.held, d.first), (0, 0, 10, true));
    assert_eq!(ledger.held, vec![(CrimeId(3), 10)]);
    // A second description of the same crime holds nothing more.
    let d = crate::deliver(&delivered(GUARD, Recognition::Description), &theft(), &mut ledger, 0, 201).unwrap();
    assert_eq!((d.charged, d.held), (0, 0));
    assert_eq!(ledger.identify(), 10);
    assert!(ledger.held.is_empty());
    assert_eq!(ledger.identify(), 0, "moved once");

    let mut ledger = ledger_at(4);
    let _ = crate::deliver(&delivered(PASSER, Recognition::Description), &theft(), &mut ledger, 0, 200);
    let _ = ledger.pardon(PlayerId::HOST, jur("a"), 210);
    assert!(ledger.held.is_empty(), "Pardon drops held sums");
}

#[test]
fn an_identified_report_of_a_described_crime_charges_the_held_sum() {
    let mut ledger = ledger_at(4);
    let _ = crate::deliver(&delivered(PASSER, Recognition::Description), &theft(), &mut ledger, 0, 200);
    let d = crate::deliver(&delivered(GUARD, Recognition::Identified), &theft(), &mut ledger, 0, 205).unwrap();
    assert_eq!((d.charged, d.bounty, d.first), (10, 10, false));
    assert!(ledger.held.is_empty());
}

#[test]
fn delivery_never_takes_the_bounty_below_zero() {
    let mut neg = theft();
    neg.bounty = crate::BountyRule::FromArg;
    let mut r = delivered(GUARD, Recognition::Identified);
    r.arg = -50;
    let d = crate::deliver(&r, &neg, &mut ledger_at(4), 20, 200).unwrap();
    assert_eq!((d.charged, d.bounty), (-50, 0));
}
