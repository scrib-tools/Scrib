//! `LW2` offence tests (crime.md "Tests": Offences, `CrimeLedger`, Witnesses; fake rules, fake
//! `WitnessQuery`, two jurisdictions).

use glam::{IVec3, Vec3};
use sf_ai::AwarenessBand;
use sf_coords::WorldPos;
use sf_ids::{ActorKey, PlayerId};
use sf_records::RecordId;

use crate::{
    Amount, BountyRule, CrimeId, CrimeLedger, ExpelRule, JurisdictionId, JurisdictionRules, LawActorView,
    OffenceAttempt, OffenceCtx, OffenceDef, OffenceTable, PlaceView, PlannedReport, Reaction, ReactionIn,
    ReactionRules, Recognition, RecognitionIn, RecognitionRules, ReportIn, ReportRules, ReportTarget, Response,
    RoleAmounts, UnknownOffence, Witness, WitnessQuery, WitnessRequest, WitnessRule, WitnessView, assess,
};

const FARGOTH: ActorKey = ActorKey(9);
const GUARD: ActorKey = ActorKey(4);
const ALLY: ActorKey = ActorKey(6);
const CORPSE: ActorKey = ActorKey(7);
const PASSER: ActorKey = ActorKey(12);

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn jur(s: &str) -> JurisdictionId {
    JurisdictionId(id(s))
}

fn place(x: f32) -> PlaceView {
    PlaceView { worldspace: None, pos: WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, 0.0)) }
}

fn theft() -> OffenceDef {
    OffenceDef {
        id: id("theft"),
        bounty: BountyRule::PerValue { mult: 0.25, min: 1 },
        witness: WitnessRule::Seen,
        provoke: RoleAmounts { witness: Amount::PerArg(1.0), victim: Amount::PerArg(1.0) },
        disposition: RoleAmounts { witness: Amount::PerArg(-0.5), victim: Amount::PerArg(-1.0) },
        expels: ExpelRule::NamedFaction,
        say: Some(id("thief")),
    }
}

fn attempt(x: f32) -> OffenceAttempt {
    OffenceAttempt {
        offender: PlayerId::HOST,
        kind: id("theft"),
        victim: Some(FARGOTH),
        subject: None,
        item: Some(id("silver spoon")),
        arg: 40,
        faction: None,
        victim_aware: false,
        place: place(x),
        tick: 100,
    }
}

fn witness(actor: ActorKey, saw: bool, can_report: bool) -> WitnessView {
    WitnessView {
        witness: Witness {
            actor,
            saw,
            heard: false,
            is_victim: actor == FARGOTH,
            can_report,
            band: if saw { AwarenessBand::Alerted } else { AwarenessBand::Unaware },
            visibility: if saw { 0.8 } else { 0.0 },
        },
        law: None,
        knows_offender: false,
    }
}

fn guard(saw: bool) -> WitnessView {
    WitnessView { law: Some(jur("a")), ..witness(GUARD, saw, true) }
}

/// West of x = 0 is jurisdiction A, east is B.
struct TwoJurisdictions;

impl JurisdictionRules for TwoJurisdictions {
    fn at(&self, p: &PlaceView) -> JurisdictionId {
        if p.pos.local.x < 0.0 { jur("a") } else { jur("b") }
    }
    fn of_law(&self, _: &LawActorView) -> Option<JurisdictionId> {
        None
    }
}

/// Observers flee (law pursues) and lose the def's disposition; nobody reacts to an unseen act.
struct FakeReactions;

impl ReactionRules for FakeReactions {
    #[allow(clippy::cast_possible_truncation)]
    fn react(&self, q: &ReactionIn<'_>) -> Option<Response> {
        if !q.observed {
            return None;
        }
        let w = &q.witness.witness;
        Some(Response {
            reaction: if q.witness.law.is_some() { Reaction::Pursue } else { Reaction::Flee },
            disposition_delta: q.def.disposition.of(w.is_victim, q.attempt.arg) as i32,
            fight_delta: 0,
            permanent: w.is_victim,
            say: q.def.say.clone(),
        })
    }
}

/// Reports to a post; `classic` also takes candidates that did not observe (Morrowind's alarm rule).
struct FakeReports {
    classic: bool,
}

impl ReportRules for FakeReports {
    fn target(&self, q: &ReportIn<'_>) -> Option<ReportTarget> {
        (q.observed || self.classic).then(|| ReportTarget::Post(place(-50.0)))
    }
}

/// Law identifies, acquaintances describe, others are unknown.
struct FakeRecognition;

impl RecognitionRules for FakeRecognition {
    fn tier(&self, q: &RecognitionIn) -> Recognition {
        if q.is_law {
            Recognition::Identified
        } else if q.knows_offender {
            Recognition::Description
        } else {
            Recognition::Unknown
        }
    }
}

fn run(attempt: &OffenceAttempt, witnesses: &[WitnessView], classic: bool) -> crate::Assessment {
    let def = theft();
    let reports = FakeReports { classic };
    assess(&OffenceCtx {
        attempt,
        def: &def,
        witnesses,
        disguise: 0.0,
        jurisdictions: &TwoJurisdictions,
        reactions: &FakeReactions,
        reports: &reports,
        recognition: &FakeRecognition,
    })
}

#[test]
fn bounty_rules_flat_per_value_and_from_arg() {
    assert_eq!(BountyRule::Flat(40).amount(999), 40);
    let theft = BountyRule::PerValue { mult: 0.25, min: 1 };
    assert_eq!(theft.amount(100), 25);
    assert_eq!(theft.amount(7), 1, "1.75 truncates to 1");
    assert_eq!(theft.amount(3), 1, "0.75 floors to 0: the minimum 1 applies");
    assert_eq!(theft.amount(0), 1);
    assert_eq!(BountyRule::FromArg.amount(77), 77);
}

#[test]
fn unknown_offence_kind_is_an_error() {
    let mut table = OffenceTable::default();
    table.insert(theft());
    assert_eq!(table.get(&id("theft")).map(|d| d.bounty), Ok(BountyRule::PerValue { mult: 0.25, min: 1 }));
    assert_eq!(table.get(&id("arson")), Err(UnknownOffence(id("arson"))));
}

#[test]
fn witness_rules_observe_exactly() {
    let mut w = witness(PASSER, false, true).witness;
    w.heard = true;
    assert!(!WitnessRule::Seen.observed(&w, true));
    assert!(WitnessRule::Heard.observed(&w, false), "hearing suffices for murder");
    let mut v = witness(FARGOTH, false, true).witness;
    assert!(!WitnessRule::SeenOrVictimAware.observed(&v, false));
    assert!(WitnessRule::SeenOrVictimAware.observed(&v, true), "a caught pickpocket's victim knows");
    assert!(WitnessRule::VictimAlwaysAware.observed(&v, false), "an assault victim always knows");
    assert!(!WitnessRule::VictimAlwaysAware.observed(&w, false), "a bystander still needs sight");
    v.saw = true;
    for rule in [WitnessRule::Seen, WitnessRule::SeenOrVictimAware, WitnessRule::VictimAlwaysAware, WitnessRule::Heard]
    {
        assert!(rule.observed(&v, false), "{rule:?}: sight always counts");
    }
}

#[test]
fn assess_is_total_over_no_witnesses() {
    let a = run(&attempt(-10.0), &[], false);
    assert_eq!(a.jurisdiction, jur("a"));
    assert!(!a.seen);
    assert!(a.per_witness.is_empty());
    assert!(a.reports.0.is_empty());
}

#[test]
fn crime_lands_in_the_place_jurisdiction() {
    assert_eq!(run(&attempt(-10.0), &[], false).jurisdiction, jur("a"));
    assert_eq!(run(&attempt(10.0), &[], false).jurisdiction, jur("b"));
}

#[test]
fn reactions_and_reports_in_actor_order_allies_and_dead_never_report() {
    // Query order scrambled, the passer listed twice.
    let ws = [
        witness(PASSER, true, true),
        witness(CORPSE, true, false),
        guard(true),
        witness(FARGOTH, true, true),
        witness(ALLY, true, false),
        witness(PASSER, true, true),
    ];
    let a = run(&attempt(-10.0), &ws, false);
    assert!(a.seen);
    let reacting: Vec<ActorKey> = a.per_witness.iter().map(|r| r.witness).collect();
    assert_eq!(reacting, [GUARD, ALLY, CORPSE, FARGOTH, PASSER], "actor order, a repeated actor once");
    let victim = &a.per_witness[3].response;
    assert_eq!((victim.reaction, victim.disposition_delta, victim.permanent), (Reaction::Flee, -40, true));
    assert_eq!(victim.say, Some(id("thief")));
    assert_eq!(a.per_witness[0].response.reaction, Reaction::Pursue);
    assert_eq!(a.per_witness[4].response.disposition_delta, -20);

    let post = ReportTarget::Post(place(-50.0));
    assert_eq!(
        a.reports.0,
        [
            PlannedReport { reporter: GUARD, target: ReportTarget::Guard(GUARD), recognition: Recognition::Identified },
            PlannedReport { reporter: FARGOTH, target: post.clone(), recognition: Recognition::Unknown },
            PlannedReport { reporter: PASSER, target: post, recognition: Recognition::Unknown },
        ],
        "the ally and the corpse never report; a law witness is its own target"
    );

    let mut reversed = ws;
    reversed.reverse();
    assert_eq!(run(&attempt(-10.0), &reversed, false), a, "the query's order does not matter");
}

/// A victim that knows was face to face: it names the offender in the dark, unless a disguise hides them.
#[test]
fn an_aware_victim_recognises_the_offender_in_the_dark() {
    let def = OffenceDef { witness: WitnessRule::SeenOrVictimAware, ..theft() };
    let tier = |victim_aware, disguise| {
        let a = assess(&OffenceCtx {
            attempt: &OffenceAttempt { victim_aware, ..attempt(-1.0) },
            def: &def,
            witnesses: &[WitnessView { witness: Witness { saw: true, visibility: 0.0, ..witness(FARGOTH, false, true).witness }, ..witness(FARGOTH, false, true) }],
            disguise,
            jurisdictions: &TwoJurisdictions,
            reactions: &FakeReactions,
            reports: &FakeReports { classic: true },
            recognition: &crate::StandardRecognition { identify_at: 0.6, describe_at: 0.25 },
        });
        a.reports.0[0].recognition
    };
    assert_eq!(tier(true, 0.0), Recognition::Identified);
    assert_eq!(tier(true, 1.0), Recognition::Unknown, "a full disguise");
    assert_eq!(tier(false, 0.0), Recognition::Unknown, "a pickpocketed victim that felt nothing");
}

#[test]
fn unseen_offence_files_no_report() {
    let ws = [witness(PASSER, false, true), guard(false)];
    let a = run(&attempt(-10.0), &ws, true);
    assert!(!a.seen);
    assert!(a.per_witness.is_empty());
    assert!(a.reports.0.is_empty(), "even Classic's seen-or-not rule needs someone to have seen it");
}

#[test]
fn classic_rules_report_with_candidates_that_did_not_observe() {
    let mut friend = witness(PASSER, false, true);
    friend.knows_offender = true;
    let ws = [witness(FARGOTH, true, true), friend];
    let modern = run(&attempt(-10.0), &ws, false);
    assert_eq!(modern.reports.0.iter().map(|r| r.reporter).collect::<Vec<_>>(), [FARGOTH]);
    let classic = run(&attempt(-10.0), &ws, true);
    assert_eq!(classic.reports.0.iter().map(|r| r.reporter).collect::<Vec<_>>(), [FARGOTH, PASSER]);
    assert_eq!(classic.reports.0[1].recognition, Recognition::Description, "acquaintance knowledge reaches the rules");
}

#[test]
fn witness_request_copies_the_attempt() {
    struct Fake(Vec<Witness>);
    impl WitnessQuery for Fake {
        fn witnesses(&self, q: &WitnessRequest) -> Vec<Witness> {
            self.0.iter().filter(|w| q.rule.observed(w, false)).cloned().collect()
        }
    }
    let at = attempt(-10.0);
    let q = WitnessRequest::for_attempt(&at, &theft(), 12.5);
    assert_eq!(
        q,
        WitnessRequest {
            offender: PlayerId::HOST,
            at: at.place.pos,
            kind: id("theft"),
            victim: Some(FARGOTH),
            rule: WitnessRule::Seen,
            radius_m: 12.5,
            tick: 100,
        }
    );
    let fake = Fake(vec![witness(PASSER, true, true).witness, witness(FARGOTH, false, true).witness]);
    assert_eq!(fake.witnesses(&q).iter().map(|w| w.actor).collect::<Vec<_>>(), [PASSER]);
}

#[test]
fn crime_ids_increase_and_pardon_calms_exactly_through_paid() {
    let mut ledger = CrimeLedger::default();
    assert_eq!([ledger.open(), ledger.open(), ledger.open()], [CrimeId(1), CrimeId(2), CrimeId(3)]);
    ledger.held.push((CrimeId(2), 30));
    assert!(!ledger.is_pardoned(CrimeId(1)));

    let p = ledger.pardon(PlayerId::HOST, jur("a"), 500);
    assert_eq!(p.through, CrimeId(3));
    assert_eq!(ledger.paid_through, CrimeId(3));
    assert!(ledger.held.is_empty(), "a pardon drops held sums");
    assert_eq!(ledger.open(), CrimeId(4));
    assert!(ledger.is_pardoned(CrimeId(3)));
    assert!(!ledger.is_pardoned(CrimeId(4)));
    assert!(!ledger.is_pardoned(CrimeId::NONE));

    let a = jur("a");
    let calmed: Vec<u64> = (0..=4).filter(|&n| p.calms(PlayerId::HOST, &a, CrimeId(n))).collect();
    assert_eq!(calmed, [1, 2, 3]);
    assert!(!p.calms(PlayerId::HOST, &jur("b"), CrimeId(1)), "another jurisdiction's ids are its own");
    let other = PlayerId::new(1).unwrap();
    assert!(!p.calms(other, &a, CrimeId(1)), "another player's ids are their own");
}

#[test]
fn pardon_with_nothing_opened_pardons_nothing() {
    let mut ledger = CrimeLedger::default();
    let p = ledger.pardon(PlayerId::HOST, jur("a"), 0);
    assert_eq!(p.through, CrimeId::NONE);
    assert!(!p.calms(PlayerId::HOST, &jur("a"), CrimeId::NONE));
    assert_eq!(ledger.open(), CrimeId(1));
}
