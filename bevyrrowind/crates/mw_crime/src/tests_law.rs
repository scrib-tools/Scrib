//! `A3` tests (crime-adapter.md "Guards, pay and jail (A3)", "Sleeping in a bed (A3)"): exact vs `OpenMW`
//! `ca5e2576`, synthetic GMSTs, then the install's globals and arrest dialogue.

use sf_crime::{
    ArrestSession, Assessment, CrimeEffect, CrimeId, CrimeLedger, JailClock, JailRules, Jurisdiction, LawCtx, LawRules, LawStance,
    Pardon, PlaceView, ReportPlan, Sentence, decay,
};
use sf_ids::{ActorKey, PlayerId};
use sf_stats::{IncreaseSource, StatKey};

use crate::{
    MwAssessment, MwClassicJail, MwCrimeGmst, MwCrimeScript, MwDialogueGlobals, MwJurisdictionRows, MwModernLaw,
    MwScriptIn, MwSleep, MwSleepIn, after_bed_crime, jurisdiction_id, mw_jurisdiction, mw_law, run_crime_script,
    sleep_in_bed,
};

const P: PlayerId = PlayerId::HOST;
const MODERN: MwModernLaw =
    MwModernLaw { warn_from: 1, arrest_from: 40, pursue_from: 1000, kill_on_sight: 1000, murder_floor: 1000, decay_per_day: 10 };

fn jail() -> PlaceView {
    PlaceView { worldspace: Some(mw_world::ids::interior("Balmora, Hlaalu Prison Cells")), pos: sf_coords::WorldPos::ORIGIN }
}

fn juris(short: &str, classic: bool) -> Jurisdiction {
    let rows = MwJurisdictionRows::vanilla();
    let def = rows.defs.iter().find(|d| d.short() == short).unwrap();
    mw_jurisdiction(def, classic, &MwCrimeGmst::default(), &MODERN, jail())
}

fn stance(j: &Jurisdiction, bounty: i32, murder: bool) -> LawStance {
    mw_law(&MwCrimeGmst::default()).stance(&LawCtx { bounty, murder_on_record: murder, wanted_known: true, jurisdiction: j })
}

#[test]
fn classic_ladder_is_the_sight_rule() {
    let j = juris("imperial", true);
    let cases = [(0, LawStance::Ignore), (999, LawStance::Ignore), (1000, LawStance::Arrest), (9999, LawStance::Arrest), (10_000, LawStance::Attack)];
    for (bounty, want) in cases {
        assert_eq!(stance(&j, bounty, false), want, "bounty {bounty}: no murder test in Classic");
    }
    assert_eq!(decay(&j, 500, 30, false), 500, "no decay");
    assert_eq!(j.bounty_stat, StatKey::new("bounty"));
    assert_eq!(j.options.iter().map(sf_records::RecordId::as_str).collect::<Vec<_>>(), ["mw.crime.arrest.pay", "mw.crime.arrest.jail", "mw.crime.arrest.resist"]);
    assert_eq!((j.jail_place.clone(), j.release_place.clone(), j.guard_class.as_str()), (jail(), jail(), "guard"));
}

#[test]
fn modern_ladder_warns_first_kills_only_for_murder() {
    let j = juris("hlaalu", false);
    let cases = [(0, false, LawStance::Ignore), (1, false, LawStance::Warn), (40, false, LawStance::Arrest), (1000, false, LawStance::Pursue), (1000, true, LawStance::Attack)];
    for (bounty, murder, want) in cases {
        assert_eq!(stance(&j, bounty, murder), want, "bounty {bounty}, murder {murder}");
    }
    assert_eq!(decay(&j, 1500, 100, true), 1000, "decay stops at the murder floor");
    assert_eq!(decay(&j, 1500, 100, false), 500);
    assert_eq!(j.bounty_stat, StatKey::new("bounty.hlaalu"));
    assert_eq!(j.options.len(), 4, "flee is Modern's");
}

#[test]
fn jail_days_and_fine() {
    let law = mw_law(&MwCrimeGmst::default());
    assert_eq!([0, 1, 99, 100, 250, 1000].map(|b| law.jail_days(b)), [0, 1, 1, 1, 2, 10], "max(1, bounty / iDaysinPrisonMod)");
    assert_eq!(law.fine(250), 250);
}

#[test]
fn dialogue_globals_floor_to_one_while_wanted() {
    let g = MwCrimeGmst::default();
    let pairs = |b, gold| MwDialogueGlobals::compute(b, gold, &g).pairs().map(|p| p.1);
    // PCHasCrimeGold, PCHasGoldDiscount, CrimeGoldDiscount, CrimeGoldTurnIn, PCHasTurnIn
    assert_eq!(pairs(0, 0), [1, 1, 0, 0, 1], "no bounty: nothing floored");
    assert_eq!(pairs(1, 0), [0, 0, 1, 1, 0], "int(0.5) and int(0.9) floored to 1");
    assert_eq!(pairs(1000, 600), [0, 1, 500, 900, 0]);
    assert_eq!(pairs(1000, 1000), [1, 1, 500, 900, 1]);
    assert_eq!(MwDialogueGlobals::NAMES[0], "PCHasCrimeGold");
}

fn ledger() -> CrimeLedger {
    CrimeLedger { next_id: CrimeId(3), ..CrimeLedger::default() }
}

fn session(short: &str) -> ArrestSession {
    ArrestSession { player: P, guard: ActorKey(4), jurisdiction: jurisdiction_id(short), bounty: 250, fine: 250, clock: JailClock::PassTime, options: vec![], open: true }
}

fn run(script: MwCrimeScript, s: Option<&mut ArrestSession>, l: &mut CrimeLedger, j: &Jurisdiction) -> Vec<CrimeEffect> {
    let law = mw_law(&MwCrimeGmst::default());
    run_crime_script(script, s, MwScriptIn { player: P, jurisdiction: j, bounty: 250, ledger: l, rules: &law, clock: JailClock::PassTime, tick: 9 })
}

#[test]
fn crime_scripts_settle_the_current_jurisdiction() {
    let j = juris("hlaalu", false);
    let id = j.id.clone();
    let bounty0 = CrimeEffect::SetBounty { player: P, jurisdiction: id.clone(), value: 0 };
    let confiscate = CrimeEffect::Confiscate { player: P, jurisdiction: id.clone() };
    let pardon = CrimeEffect::Pardon(Pardon { player: P, jurisdiction: id.clone(), through: CrimeId(2), tick: 9 });

    let mut l = ledger();
    let out = run(MwCrimeScript::PayFine, None, &mut l, &j);
    assert_eq!(out, vec![bounty0.clone(), confiscate.clone(), pardon.clone(), CrimeEffect::Holster { player: P }], "no gold taken");
    assert_eq!(l.paid_through, CrimeId(2), "recordCrimeId");

    let mut l = ledger();
    assert_eq!(run(MwCrimeScript::PayFineThief, None, &mut l, &j), vec![bounty0.clone(), pardon.clone()], "keeps the goods");

    let (mut here, mut there) = (session("hlaalu"), session("telvanni"));
    let mut l = ledger();
    let out = run(MwCrimeScript::GoToJail, Some(&mut here), &mut l, &j);
    let sentence = Sentence { player: P, jurisdiction: id, days: 2, release_place: jail(), clock: JailClock::PassTime, served: false };
    assert_eq!(out, vec![bounty0, pardon, confiscate, CrimeEffect::Holster { player: P }, CrimeEffect::MoveTo { player: P, place: jail() }, CrimeEffect::SentenceStarted(sentence)]);
    assert!(!here.open, "the content settled the arrest");
    let mut l = ledger();
    let _ = run(MwCrimeScript::PayFine, Some(&mut there), &mut l, &j);
    assert!(there.open, "another jurisdiction's arrest stays open");
}

fn skills() -> Vec<StatKey> {
    (0..27).map(|i| StatKey::new(&format!("skill.{i}"))).collect()
}

#[test]
fn classic_jail_raises_one_random_skill_per_day_at_penalty() {
    let rules = MwClassicJail { skills: skills(), seed: 42 };
    let mut s = Sentence { player: P, jurisdiction: jurisdiction_id("imperial"), days: 2, release_place: jail(), clock: JailClock::PassTime, served: false };
    let out = s.serve(&rules).unwrap();
    assert_eq!(out.len(), 5, "time, 2 skills, release, served: {out:?}");
    assert_eq!(out[0], CrimeEffect::AdvanceTime { hours: 48 });
    for e in &out[1..3] {
        assert!(matches!(e, CrimeEffect::RaiseSkill { player: P, source: IncreaseSource::Penalty, .. }), "{e:?}");
    }
    assert_eq!(out[3], CrimeEffect::MoveTo { player: P, place: jail() });
    assert_eq!(s.serve(&rules), None, "served once");

    let picks = |seed, days| {
        let mut s = Sentence { player: P, jurisdiction: jurisdiction_id("imperial"), days, release_place: jail(), clock: JailClock::Credit, served: false };
        s.serve(&MwClassicJail { skills: skills(), seed }).unwrap().into_iter().filter_map(|e| match e {
            CrimeEffect::RaiseSkill { skill, .. } => Some(skill),
            _ => None,
        }).collect::<Vec<_>>()
    };
    assert_eq!(picks(7, 30), picks(7, 30), "seeded: the same sentence picks the same skills");
    assert_ne!(picks(7, 30), picks(8, 30));
    let all = picks(7, 2700);
    assert!(skills().iter().all(|k| all.contains(k)), "uniform over every skill");
    assert!(MwClassicJail { skills: vec![], seed: 1 }.served(&sf_crime::JailIn { player: P, jurisdiction: &jurisdiction_id("imperial"), days: 3 }).is_empty());
}

fn assessed(seen: bool) -> MwAssessment {
    MwAssessment {
        assessment: Assessment { jurisdiction: jurisdiction_id("imperial"), seen, per_witness: vec![], reports: ReportPlan::default() },
        reported: false,
        victim_fights: None,
    }
}

#[test]
fn sleeping_in_a_bed_first_hit_wins() {
    let q = |werewolf, enemies_nearby, allowed| sleep_in_bed(MwSleepIn { werewolf, enemies_nearby, allowed });
    assert_eq!(q(true, true, true), MwSleep::Refused("sWerewolfRefusal"));
    assert_eq!(q(false, true, true), MwSleep::Refused("sNotifyMessage2"));
    assert_eq!(q(false, false, true), MwSleep::Sleep);
    assert_eq!(q(false, false, false), MwSleep::CommitCrime);
    assert_eq!(after_bed_crime(&assessed(true)), MwSleep::Refused("sNotifyMessage64"), "seen: no sleep");
    assert_eq!(after_bed_crime(&assessed(false)), MwSleep::Sleep, "unseen: sleeps");
}

/// The install: the five dialogue globals exist, and the arrest dialogue's result scripts (printed) show who
/// takes the gold.
#[test]
#[ignore = "needs Morrowind.esm"]
fn install_globals_and_arrest_dialogue() {
    let Some(db) = crate::tests::install_db() else { return };
    for name in MwDialogueGlobals::NAMES {
        assert!(db.get::<tes3::esp::GlobalVariable>(&sf_records::RecordId::new(name)).is_some(), "global {name}");
    }
    let mut n = 0;
    for (_, i) in db.iter::<tes3::esp::DialogueInfo>() {
        let t = i.script_text.to_ascii_lowercase();
        if ["payfine", "gotojail"].iter().any(|w| t.contains(w)) {
            n += 1;
            if n <= 12 {
                eprintln!("A3 info [{}]: {}", i.speaker_class, t.replace(['\r', '\n'], " / "));
            }
        }
    }
    eprintln!("A3 infos calling PayFine/PayFineThief/GoToJail: {n}");
}
