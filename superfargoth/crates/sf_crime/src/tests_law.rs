//! `LW5` law tests (crime.md "Tests": Law flow, Jurisdictions; fake clock = explicit ticks and days).

use glam::{IVec3, Vec3};
use sf_coords::WorldPos;
use sf_ids::{ActorKey, PlayerId};
use sf_records::RecordId;
use sf_stats::StatKey;

use crate::{
    ArrestIn, ArrestKind, ArrestOptionDef, ArrestRefusal, ArrestSession, BountyCause, CrimeEffect, CrimeId, CrimeLedger,
    HeatCause, HeatConfig, HeatRaise, JailClock, Jurisdiction, JurisdictionId, LadderStep, LawCtx, LawRules, LawStance,
    OfferedOption, Pardon, PlaceView, Recognition, Sentence, Settle, StandardJail, StandardLaw, Warning, decay,
    ladder_stance,
};

const GUARD: ActorKey = ActorKey(4);
const P: PlayerId = PlayerId::HOST;
const LAW: StandardLaw = StandardLaw { bounty_per_day: 100 };
const HEAT: HeatConfig = HeatConfig { on_flee: 0.5, on_resist: 1.0, on_seen_wanted: 0.25 };

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn jid(s: &str) -> JurisdictionId {
    JurisdictionId(id(s))
}

fn place(x: f32) -> PlaceView {
    PlaceView { worldspace: None, pos: WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, 0.0)) }
}

/// Modern defaults of crime.md's `crime.law.*` table.
fn modern(name: &str) -> Jurisdiction {
    Jurisdiction {
        id: jid(name),
        bounty_stat: StatKey::new(&format!("bounty.{name}")),
        ladder: vec![
            LadderStep { from: 1, stance: LawStance::Warn },
            LadderStep { from: 40, stance: LawStance::Arrest },
            LadderStep { from: 1000, stance: LawStance::Pursue },
        ],
        kill_on_sight: Some(1000),
        kill_needs_murder: true,
        decay_per_day: 10,
        murder_floor: 1000,
        options: ["pay", "pay_thief", "jail", "resist", "flee"].map(id).to_vec(),
        jail_place: place(1.0),
        release_place: place(2.0),
        guard_class: id("guard"),
    }
}

/// Morrowind-like: `Arrest` from 1000, `Attack` from 5000 with no murder test, no decay.
fn classic() -> Jurisdiction {
    Jurisdiction {
        ladder: vec![LadderStep { from: 1000, stance: LawStance::Arrest }],
        kill_on_sight: Some(5000),
        kill_needs_murder: false,
        decay_per_day: 0,
        ..modern("vvardenfell")
    }
}

fn defs() -> Vec<ArrestOptionDef> {
    [
        ("pay", ArrestKind::Pay),
        ("pay_thief", ArrestKind::PayKeepGoods),
        ("jail", ArrestKind::Jail),
        ("resist", ArrestKind::Resist),
        ("flee", ArrestKind::Flee),
        ("unused", ArrestKind::Pay),
    ]
    .map(|(n, kind)| ArrestOptionDef { id: id(n), kind })
    .to_vec()
}

fn stance(j: &Jurisdiction, bounty: i32, murder: bool) -> LawStance {
    LAW.stance(&LawCtx { bounty, murder_on_record: murder, wanted_known: false, jurisdiction: j })
}

#[test]
fn ladder_exact_at_each_boundary_kill_on_sight_only_for_murder() {
    let j = modern("a");
    let cases = [
        (-5, false, LawStance::Ignore),
        (0, false, LawStance::Ignore),
        (1, false, LawStance::Warn),
        (39, false, LawStance::Warn),
        (40, false, LawStance::Arrest),
        (999, true, LawStance::Arrest),
        (1000, false, LawStance::Pursue),
        (1000, true, LawStance::Attack),
        (50_000, false, LawStance::Pursue),
    ];
    for (bounty, murder, want) in cases {
        assert_eq!(stance(&j, bounty, murder), want, "bounty {bounty}, murder {murder}");
    }
    let c = classic();
    assert_eq!(ladder_stance(&c, 999, false), LawStance::Ignore);
    assert_eq!(ladder_stance(&c, 1000, false), LawStance::Arrest);
    assert_eq!(ladder_stance(&c, 5000, false), LawStance::Attack, "Classic kills on sight with no murder test");
}

#[test]
fn a_guard_reads_only_its_own_jurisdiction() {
    let (a, b) = (modern("a"), modern("b"));
    let bounty_in = |j: &Jurisdiction| if j.id == a.id { 5000 } else { 0 };
    assert_eq!(stance(&b, bounty_in(&b), true), LawStance::Ignore, "A's 5000 means nothing to a B guard");
    assert_eq!(stance(&a, bounty_in(&a), true), LawStance::Attack);
}

#[test]
fn warn_window_then_arrest() {
    let w = Warning { guard: GUARD, player: P, jurisdiction: jid("a"), started: 100 };
    assert_eq!(w.stance_at(LawStance::Warn, 107, 8), LawStance::Warn);
    assert_eq!(w.stance_at(LawStance::Warn, 108, 8), LawStance::Arrest);
    assert_eq!(w.stance_at(LawStance::Pursue, 200, 8), LawStance::Pursue);
    assert_eq!(w.stance_at(LawStance::Ignore, 200, 8), LawStance::Ignore, "paid in the window: nothing to escalate");
}

#[test]
fn decay_stops_at_the_murder_floor_classic_none() {
    let j = modern("a");
    assert_eq!(decay(&j, 500, 3, false), 470);
    assert_eq!(decay(&j, 25, 3, false), 0, "never below 0");
    assert_eq!(decay(&j, 1200, 30, true), 1000, "stops at the floor");
    assert_eq!(decay(&j, 1200, 30, false), 900);
    assert_eq!(decay(&j, 800, 30, true), 800, "under the floor with a murder: held");
    assert_eq!(decay(&j, 0, 30, false), 0);
    assert_eq!(decay(&classic(), 1200, 30, false), 1200, "Classic: no decay");
}

#[test]
fn jail_days_floor_and_fine() {
    assert_eq!([0, 50, 100, 199, 250, 1000].map(|b| LAW.jail_days(b)), [0, 1, 1, 1, 2, 10]);
    assert_eq!(LAW.fine(250), 250);
    assert_eq!(LAW.fine(-3), 0);
}

fn arrest(j: &Jurisdiction, bounty: i32, murder: bool, gold: i32, clock: JailClock) -> Result<ArrestSession, ArrestRefusal> {
    let d = defs();
    ArrestSession::open(
        &ArrestIn { player: P, guard: GUARD, jurisdiction: j, bounty, murder_on_record: murder, gold, clock, defs: &d },
        &LAW,
    )
}

fn ledger() -> CrimeLedger {
    let mut l = CrimeLedger::default();
    l.open();
    l.open();
    l.held.push((CrimeId(2), 15));
    l
}

#[test]
fn arrest_options_in_order_pay_needs_the_gold() {
    let j = modern("a");
    let s = arrest(&j, 40, false, 30, JailClock::PassTime).unwrap();
    assert_eq!((s.fine, s.open, s.jurisdiction.clone()), (40, true, jid("a")));
    let offered = |n: &str, kind, available| OfferedOption { id: id(n), kind, available };
    assert_eq!(
        s.options,
        [
            offered("pay", ArrestKind::Pay, false),
            offered("pay_thief", ArrestKind::PayKeepGoods, false),
            offered("jail", ArrestKind::Jail, true),
            offered("resist", ArrestKind::Resist, true),
            offered("flee", ArrestKind::Flee, true),
        ],
        "the jurisdiction's options, in its order"
    );
    assert!(arrest(&j, 40, false, 40, JailClock::PassTime).unwrap().options[0].available);
    assert_eq!(arrest(&j, 1000, true, 9999, JailClock::PassTime), Err(ArrestRefusal::KillOnSight), "no surrender under kill on sight");
    assert_eq!(arrest(&j, 0, false, 9999, JailClock::PassTime), Err(ArrestRefusal::NoBounty));
    assert!(arrest(&j, 1000, false, 0, JailClock::PassTime).is_ok(), "Pursue without a murder still arrests");
}

#[test]
fn pay_settles_once_then_jail_is_refused() {
    let j = modern("a");
    let mut l = ledger();
    let mut s = arrest(&j, 40, false, 100, JailClock::PassTime).unwrap();
    let mut settle = Settle { jurisdiction: &j, ledger: &mut l, rules: &LAW, heat: &HEAT, tick: 77 };
    let out = s.choose(&id("pay"), &mut settle).unwrap();
    assert_eq!(
        out,
        [
            CrimeEffect::TakeGold { player: P, amount: 40 },
            CrimeEffect::SetBounty { player: P, jurisdiction: jid("a"), value: 0 },
            CrimeEffect::Confiscate { player: P, jurisdiction: jid("a") },
            CrimeEffect::Pardon(Pardon { player: P, jurisdiction: jid("a"), through: CrimeId(2), tick: 77 }),
            CrimeEffect::Holster { player: P },
        ]
    );
    assert_eq!(s.choose(&id("jail"), &mut settle), Err(ArrestRefusal::Closed), "goods confiscated once");
    assert_eq!(l.paid_through, CrimeId(2));
    assert!(l.held.is_empty());
}

#[test]
fn pay_keep_goods_skips_confiscation_unavailable_and_unknown_refused() {
    let j = modern("a");
    let mut l = ledger();
    let mut settle = Settle { jurisdiction: &j, ledger: &mut l, rules: &LAW, heat: &HEAT, tick: 1 };
    let mut poor = arrest(&j, 40, false, 10, JailClock::PassTime).unwrap();
    assert_eq!(poor.choose(&id("pay"), &mut settle), Err(ArrestRefusal::NotAvailable));
    assert_eq!(poor.choose(&id("unused"), &mut settle), Err(ArrestRefusal::UnknownOption), "not this jurisdiction's");
    assert!(poor.open, "a refusal keeps the session open");
    let mut s = arrest(&j, 40, false, 100, JailClock::PassTime).unwrap();
    let out = s.choose(&id("pay_thief"), &mut settle).unwrap();
    assert!(!out.iter().any(|e| matches!(e, CrimeEffect::Confiscate { .. })));
    assert!(out.contains(&CrimeEffect::SetBounty { player: P, jurisdiction: jid("a"), value: 0 }));
}

fn sentence(days: u32, clock: JailClock) -> Sentence {
    Sentence { player: P, jurisdiction: jid("a"), days, release_place: place(2.0), clock, served: false }
}

#[test]
fn jail_starts_a_sentence_and_pass_time_moves_the_clock() {
    let j = modern("a");
    let mut l = ledger();
    let mut settle = Settle { jurisdiction: &j, ledger: &mut l, rules: &LAW, heat: &HEAT, tick: 5 };
    let mut s = arrest(&j, 250, false, 0, JailClock::PassTime).unwrap();
    let out = s.choose(&id("jail"), &mut settle).unwrap();
    assert_eq!(
        out,
        [
            CrimeEffect::SetBounty { player: P, jurisdiction: jid("a"), value: 0 },
            CrimeEffect::Confiscate { player: P, jurisdiction: jid("a") },
            CrimeEffect::Pardon(Pardon { player: P, jurisdiction: jid("a"), through: CrimeId(2), tick: 5 }),
            CrimeEffect::Holster { player: P },
            CrimeEffect::MoveTo { player: P, place: place(1.0) },
            CrimeEffect::SentenceStarted(sentence(2, JailClock::PassTime)),
        ]
    );
    let mut sent = sentence(2, JailClock::PassTime);
    assert_eq!(
        sent.serve(&StandardJail),
        Some(vec![
            CrimeEffect::AdvanceTime { hours: 48 },
            CrimeEffect::Jailed { player: P, jurisdiction: jid("a"), days: 2 },
            CrimeEffect::MoveTo { player: P, place: place(2.0) },
            CrimeEffect::SentenceServed { player: P, jurisdiction: jid("a"), days: 2 },
        ])
    );
    assert_eq!(sent.serve(&StandardJail), None, "served once");
}

#[test]
fn credit_never_moves_the_clock() {
    let out = sentence(3, JailClock::Credit).serve(&StandardJail).unwrap();
    assert_eq!(out[0], CrimeEffect::CreditDays { player: P, days: 3 });
    assert!(!out.iter().any(|e| matches!(e, CrimeEffect::AdvanceTime { .. })));
}

#[test]
fn a_saved_sentence_resumes_without_settling_again() {
    let saved = sentence(2, JailClock::PassTime);
    let mut loaded = saved.clone();
    let out = loaded.serve(&StandardJail).unwrap();
    assert!(
        !out.iter().any(|e| matches!(
            e,
            CrimeEffect::Confiscate { .. } | CrimeEffect::SetBounty { .. } | CrimeEffect::Pardon(_)
        )),
        "bounty, goods and pardon were settled when it started"
    );
    let mut fresh = saved;
    assert_eq!(fresh.serve(&StandardJail), Some(out));
}

#[test]
fn flee_and_resist_raise_heat_never_the_stance() {
    let j = modern("a");
    let mut l = ledger();
    let mut settle = Settle { jurisdiction: &j, ledger: &mut l, rules: &LAW, heat: &HEAT, tick: 9 };
    let heat = |cause, amount| HeatRaise { player: P, jurisdiction: jid("a"), cause, amount, tick: 9 };
    let before = stance(&j, 40, false);
    let mut s = arrest(&j, 40, false, 0, JailClock::PassTime).unwrap();
    assert_eq!(
        s.choose(&id("resist"), &mut settle).unwrap(),
        [CrimeEffect::Heat(heat(HeatCause::Resisted, 1.0)), CrimeEffect::GuardFights { guard: GUARD, player: P }]
    );
    let mut s = arrest(&j, 40, false, 0, JailClock::PassTime).unwrap();
    assert_eq!(s.choose(&id("flee"), &mut settle).unwrap(), [CrimeEffect::Heat(heat(HeatCause::Fled, 0.5))]);
    assert_eq!(l.paid_through, CrimeId::NONE, "no pardon");
    assert_eq!(stance(&j, 40, false), before, "the bounty, and so the stance, are untouched");
}

#[test]
fn murder_on_record_until_pardoned() {
    let mut l = CrimeLedger::default();
    let crime = l.open();
    l.causes.push(BountyCause {
        crime,
        kind: id("murder"),
        reporter: GUARD,
        place: place(0.0),
        item: None,
        recognition: Recognition::Identified,
        tick: 3,
    });
    assert!(l.on_record(&id("murder")));
    assert!(!l.on_record(&id("theft")));
    l.pardon(P, jid("a"), 4);
    assert!(!l.on_record(&id("murder")));
}
