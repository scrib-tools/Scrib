//! `A2` tests (crime-adapter.md "Tests": Offence table, Witness, Reported, Disposition, Fight; exact vs
//! `OpenMW` MM 1137-1507 and `combat.cpp` 567-591 at `ca5e2576`).

use std::collections::BTreeMap;

use sf_coords::WorldPos;
use sf_crime::{
    BountyRule, ClassicRecognition, ExpelRule, JurisdictionId, JurisdictionRules, LawActorView, OffenceAttempt, OffenceCtx,
    PlaceView, PlannedReport, Reaction, Recognition, ReportTarget, Response, Witness, WitnessRule, WitnessView,
};
use sf_ids::{ActorKey, PlayerId};
use sf_records::RecordId;

use crate::{
    BARK_INTRUDER, BARK_THIEF, MwAssessment, MwCrimeGmst, MwOffence, MwReactionRules, MwReportRules, MwVictim,
    MwWitnessStats, bounty_on_delivery, mw_assess, mw_offence_def, mw_offence_table, script_write_pardons,
};

const VICTIM: ActorKey = ActorKey(9);
const BYSTANDER: ActorKey = ActorKey(20);
const GUARD: ActorKey = ActorKey(30);

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn here() -> PlaceView {
    PlaceView { worldspace: None, pos: WorldPos::default() }
}

/// Classic: one jurisdiction for everyone.
struct One;

impl JurisdictionRules for One {
    fn at(&self, _: &PlaceView) -> JurisdictionId {
        JurisdictionId(id("mw.law.vvardenfell"))
    }
    fn of_law(&self, _: &LawActorView) -> Option<JurisdictionId> {
        None
    }
}

fn attempt(o: MwOffence, arg: i32) -> OffenceAttempt {
    OffenceAttempt {
        offender: PlayerId::HOST,
        kind: id(o.id()),
        victim: Some(VICTIM),
        subject: None,
        item: None,
        arg,
        faction: Some(id("hlaalu")),
        victim_aware: false,
        place: here(),
        tick: 7,
    }
}

#[allow(clippy::default_trait_access)] // `AwarenessBand` lives in `sf_ai`, not a dependency of this crate
fn seen_by(actor: ActorKey, saw: bool, can_report: bool) -> WitnessView {
    WitnessView {
        witness: Witness {
            actor,
            saw,
            heard: false,
            is_victim: actor == VICTIM,
            can_report,
            band: Default::default(),
            visibility: 1.0,
        },
        law: None,
        knows_offender: false,
    }
}

fn stats(alarm: i32, fight: i32, disposition: i32, guard: bool) -> MwWitnessStats {
    MwWitnessStats { alarm, fight, disposition, guard, distance: 0.0 }
}

/// Distances in these tests are 0, so the distance bias is `iFightDistanceBase` (40 here).
fn gmst() -> MwCrimeGmst {
    MwCrimeGmst {
        disp_stealing: -0.5,
        fight_attack_witness: 50,
        disp_attack_witness: -30.0,
        fight_disp_mult: 0.2,
        fight_distance_base: 40,
        ..MwCrimeGmst::default()
    }
}

#[allow(clippy::unnecessary_wraps)] // the `ReportRoute` signature
fn post(_: ActorKey, _: &JurisdictionId) -> Option<ReportTarget> {
    Some(ReportTarget::Guard(GUARD))
}

fn run(
    o: MwOffence,
    arg: i32,
    ws: &[WitnessView],
    st: &BTreeMap<ActorKey, MwWitnessStats>,
    classic: bool,
    victim: Option<&MwVictim>,
) -> MwAssessment {
    let g = gmst();
    let def = mw_offence_def(o, &g);
    let at = attempt(o, arg);
    let reactions = MwReactionRules { gmst: &g, stats: st, classic };
    let reports = MwReportRules { stats: st, classic, route: &post };
    mw_assess(
        &OffenceCtx {
            attempt: &at,
            def: &def,
            witnesses: ws,
            disguise: 0.0,
            jurisdictions: &One,
            reactions: &reactions,
            reports: &reports,
            recognition: &ClassicRecognition,
        },
        victim,
    )
}

#[test]
fn offence_table_matches_openmw() {
    let g = MwCrimeGmst::default();
    let t = mw_offence_table(&g);
    assert_eq!(t.0.len(), 8);
    let bounty = |o: MwOffence, arg| t.get(&id(o.id())).unwrap().bounty.amount(arg);
    assert_eq!((bounty(MwOffence::Theft, 150), bounty(MwOffence::Theft, 0)), (150, 1), "min 1 for a worthless item");
    let half = mw_offence_def(MwOffence::Theft, &MwCrimeGmst { crime_stealing: 0.5, ..g });
    assert_eq!(half.bounty, BountyRule::PerValue { mult: 0.5, min: 1 });
    assert_eq!(half.bounty.amount(1), 1, "int(0.5) = 0, then the floor");
    assert_eq!(bounty(MwOffence::Pickpocket, 0), 25);
    assert_eq!((bounty(MwOffence::Assault, 0), bounty(MwOffence::Murder, 0)), (40, 1000));
    assert_eq!((bounty(MwOffence::Trespass, 0), bounty(MwOffence::SleepInBed, 0)), (5, 5), "trespass and bed share a row");
    assert_eq!(bounty(MwOffence::Script, 77), 77);
    assert_eq!(bounty(MwOffence::Vandalism, 150), 150, "vandalism as theft");
    let rule = |o: MwOffence| t.get(&id(o.id())).unwrap().witness;
    assert_eq!(rule(MwOffence::Murder), WitnessRule::Heard);
    assert_eq!(rule(MwOffence::Assault), WitnessRule::VictimAlwaysAware);
    assert_eq!(rule(MwOffence::Pickpocket), WitnessRule::SeenOrVictimAware);
    let pick = t.get(&id(MwOffence::Pickpocket.id())).unwrap();
    assert_eq!((pick.provoke.of(false, 0), pick.provoke.of(true, 0)), (25.0, 100.0), "the victim's is x 4");
    let say = |o: MwOffence| t.get(&id(o.id())).unwrap().say.clone();
    assert_eq!((say(MwOffence::Theft), say(MwOffence::Trespass), say(MwOffence::SleepInBed)), (
        Some(id(BARK_THIEF)),
        Some(id(BARK_INTRUDER)),
        None
    ));
    assert_eq!(MwOffence::of(&id("mw.crime.murder")), Some(MwOffence::Murder));
    // Expulsion (MM 1469-1487): an NPC victim's primary faction, else the named faction.
    let e = pick.expels;
    assert_eq!(e, ExpelRule::VictimElseNamed);
    assert_eq!(e.faction(Some(Some(&id("redoran"))), Some(&id("hlaalu"))), Some(id("redoran")));
    assert_eq!(e.faction(Some(None), Some(&id("hlaalu"))), None, "a factionless NPC victim expels nobody");
    assert_eq!(e.faction(None, Some(&id("hlaalu"))), Some(id("hlaalu")), "no NPC victim: the owning faction");
}

#[test]
fn witnesses_as_commit_crime() {
    let st = BTreeMap::from([(VICTIM, stats(0, 0, 50, false)), (BYSTANDER, stats(100, 0, 50, false))]);
    // Murder: hearing suffices.
    let mut heard = seen_by(BYSTANDER, false, true);
    heard.witness.heard = true;
    let m = run(MwOffence::Murder, 0, &[heard], &st, false, None);
    assert!(m.assessment.seen && m.reported);
    // Assault: the victim always knows, so it is seen with nobody looking.
    let a = run(MwOffence::Assault, 0, &[seen_by(VICTIM, false, true)], &st, false, None);
    assert!(a.assessment.seen);
    // A follower, a corpse or someone knocked down who saw counts for nothing.
    let t = run(MwOffence::Theft, 10, &[seen_by(BYSTANDER, true, false)], &st, true, None);
    assert!(!t.assessment.seen && t.assessment.per_witness.is_empty() && !t.reported);
}

#[test]
fn unseen_assault_guard_reports_else_the_victim_fights() {
    // The guard victim is knocked down (cannot report); a bystander with Alarm 100 did not see.
    let st = BTreeMap::from([(GUARD, stats(100, 0, 50, true)), (BYSTANDER, stats(100, 0, 50, false))]);
    let mut knocked_down = seen_by(GUARD, false, false);
    knocked_down.witness.is_victim = true;
    let ws = [knocked_down, seen_by(BYSTANDER, false, true)];
    let guard = MwVictim { actor: GUARD, npc: true, guard: true, pursuing: false, fighting: false };
    let c = run(MwOffence::Assault, 0, &ws, &st, true, Some(&guard));
    assert!(c.reported, "Classic: reportCrime runs anyway and the Alarm 100 bystander reports");
    assert_eq!(c.assessment.reports.0, [PlannedReport {
        reporter: BYSTANDER,
        target: ReportTarget::Guard(GUARD),
        recognition: Recognition::Identified
    }]);
    assert_eq!(c.victim_fights, Some(GUARD));
    let m = run(MwOffence::Assault, 0, &ws, &st, false, Some(&guard));
    assert!(!m.reported && m.assessment.reports.0.is_empty(), "Modern needs a witness");
    assert_eq!(m.victim_fights, Some(GUARD));
    // A pursuing guard, or any other victim: combat, no report.
    let pursuing = MwVictim { pursuing: true, ..guard };
    assert!(!run(MwOffence::Assault, 0, &ws, &st, true, Some(&pursuing)).reported);
    let creature = MwVictim { actor: VICTIM, npc: false, guard: false, pursuing: false, fighting: false };
    let v = run(MwOffence::Assault, 0, &[seen_by(BYSTANDER, false, true)], &st, true, Some(&creature));
    assert_eq!((v.reported, v.victim_fights), (false, Some(VICTIM)));
    // Not an assault: nothing.
    assert_eq!(run(MwOffence::Theft, 5, &ws, &st, true, Some(&guard)).victim_fights, None);
}

#[test]
fn reported_assault_victim_fights_back_unless_it_pursues() {
    let st = BTreeMap::from([(VICTIM, stats(0, 0, 50, false)), (GUARD, stats(100, 0, 50, true))]);
    let npc = MwVictim { actor: VICTIM, npc: true, guard: false, pursuing: false, fighting: false };
    let ws = [seen_by(VICTIM, false, true), seen_by(GUARD, true, true)];
    let a = run(MwOffence::Assault, 0, &ws, &st, false, Some(&npc));
    assert!(a.reported);
    assert_eq!(a.victim_fights, Some(VICTIM));
    let guard_victim = MwVictim { actor: GUARD, guard: true, ..npc };
    let g = run(MwOffence::Assault, 0, &ws, &st, false, Some(&guard_victim));
    assert_eq!(g.victim_fights, None, "a guard with Alarm 100 pursues instead");
}

#[test]
fn classic_reports_beyond_sight_modern_needs_a_witness() {
    let st = BTreeMap::from([
        (VICTIM, stats(0, 0, 50, false)),
        (BYSTANDER, stats(100, 0, 50, false)),
        (ActorKey(21), stats(90, 0, 50, false)),
    ]);
    // The victim saw; the bystander (Alarm 100) and a 90 did not.
    let ws = [seen_by(VICTIM, true, true), seen_by(BYSTANDER, false, true), seen_by(ActorKey(21), false, true)];
    let reporters =
        |classic| run(MwOffence::Theft, 10, &ws, &st, classic, None).assessment.reports.0.iter().map(|r| r.reporter).collect::<Vec<_>>();
    assert_eq!(reporters(true), [BYSTANDER], "Classic: Alarm 100, seen or not; Alarm 90 never");
    assert!(reporters(false).is_empty(), "Modern: only a witness that observed it (the victim has Alarm 0)");
}

fn response_of(a: &MwAssessment, who: ActorKey) -> Option<Response> {
    a.assessment.per_witness.iter().find(|r| r.witness == who).map(|r| r.response.clone())
}

#[test]
#[allow(clippy::many_single_char_names)]
fn disposition_as_report_crime() {
    // Theft of value 100, fDispStealing -0.5, Alarm 50: int(-50 x 0.5) = -25, not permanent.
    let st = BTreeMap::from([(BYSTANDER, stats(50, 0, 50, false)), (VICTIM, stats(100, 0, 30, false))]);
    let ws = [seen_by(BYSTANDER, true, true), seen_by(VICTIM, true, true)];
    let a = run(MwOffence::Theft, 100, &ws, &st, false, None);
    let b = response_of(&a, BYSTANDER).unwrap();
    assert_eq!((b.disposition_delta, b.permanent, b.say), (-25, false, Some(id(BARK_THIEF))));
    // Value 160 at Alarm 100: -80, clamped to -30 by a current disposition of 30.
    let v = response_of(&run(MwOffence::Theft, 160, &ws, &st, false, None), VICTIM).unwrap();
    assert_eq!(v.disposition_delta, -30);
    // Pickpocket: the victim's loss edits its base (permanent).
    let g = MwCrimeGmst { disp_pickpocket: -20.0, ..gmst() };
    let def = mw_offence_def(MwOffence::Pickpocket, &g);
    let mut at = attempt(MwOffence::Pickpocket, 0);
    at.victim_aware = true;
    let reactions = MwReactionRules { gmst: &g, stats: &st, classic: false };
    let reports = MwReportRules { stats: &st, classic: false, route: &post };
    let p = mw_assess(
        &OffenceCtx {
            attempt: &at,
            def: &def,
            witnesses: &[seen_by(VICTIM, false, true)],
            disguise: 0.0,
            jurisdictions: &One,
            reactions: &reactions,
            reports: &reports,
            recognition: &ClassicRecognition,
        },
        None,
    );
    let pv = response_of(&p, VICTIM).unwrap();
    assert_eq!((pv.disposition_delta, pv.permanent), (-20, true));
    // Murder leaves disposition alone.
    let st2 = BTreeMap::from([(BYSTANDER, stats(50, 0, 50, false))]);
    let mut heard = seen_by(BYSTANDER, false, true);
    heard.witness.heard = true;
    assert_eq!(response_of(&run(MwOffence::Murder, 0, &[heard], &st2, false, None), BYSTANDER).map(|r| r.disposition_delta), None);
}

#[test]
fn fight_as_report_crime() {
    // Assault witness, Fight 30, Alarm 100, iFightAttacking 50, disp -30 (bias 16), distance bias 40:
    // 106, capped to 70: combat, base Fight 30 + 70 = 100.
    let st = BTreeMap::from([(BYSTANDER, stats(100, 30, 50, false))]);
    let ws = [seen_by(BYSTANDER, true, true)];
    let r = response_of(&run(MwOffence::Assault, 0, &ws, &st, false, None), BYSTANDER).unwrap();
    assert_eq!((r.reaction, r.fight_delta, r.disposition_delta), (Reaction::Fight, 70, -30));
    // Alarm 50: 53, 30 + 53 = 83 < 100: no combat, and the hostile-only disposition is not applied.
    let st = BTreeMap::from([(BYSTANDER, stats(50, 30, 50, false))]);
    assert_eq!(response_of(&run(MwOffence::Assault, 0, &ws, &st, false, None), BYSTANDER), None);
    // A guard with Alarm 100 pursues (no fight).
    let st = BTreeMap::from([(GUARD, stats(100, 30, 50, true))]);
    let g = response_of(&run(MwOffence::Assault, 0, &[seen_by(GUARD, true, true)], &st, false, None), GUARD).unwrap();
    assert_eq!((g.reaction, g.fight_delta), (Reaction::Pursue, 0));
    // Trespass: a reporter says `intruder`.
    let st = BTreeMap::from([(BYSTANDER, stats(100, 0, 50, false))]);
    let t = response_of(&run(MwOffence::Trespass, 0, &ws, &st, false, None), BYSTANDER).unwrap();
    assert_eq!(t.say, Some(id(BARK_INTRUDER)));
}

#[test]
fn bounty_at_delivery_never_below_zero() {
    let g = MwCrimeGmst::default();
    assert_eq!(bounty_on_delivery(&mw_offence_def(MwOffence::Theft, &g), 150, 10), 160);
    assert_eq!(bounty_on_delivery(&mw_offence_def(MwOffence::Script, &g), -500, 100), 0);
    assert!(script_write_pardons(0) && !script_write_pardons(5));
}
