//! `AI15a` combat core (ai-combat.md "Hostility", "Target choice"): exact hostility, forgetting, decay, eviction,
//! the answer to a hit per temperament, target scores and switching, and the v6 save shape.

use sf_ids::{ActorKey, PlayerKey};

use crate::combat::{AttackAnswer, CombatConfig, CombatTarget, HostileReason, Hostilities, TargetCandidate, answer_attack, choose_target, target_score};
use crate::concern_feed::ConcernFeeds;
use crate::concern_rules::ConcernRules;
use crate::perception::{PerceptClock, PerceptTarget};
use crate::save::{AiSave, legacy};

// tunables: const (test fixture: a 10 Hz perception clock)
const TICK_S: f32 = 0.1;

fn at(tick: u64) -> PerceptClock {
    PerceptClock::new(tick, TICK_S)
}

fn npc(n: u128) -> PerceptTarget {
    PerceptTarget::Actor(ActorKey(n))
}

fn player() -> PerceptTarget {
    PerceptTarget::Player(PlayerKey(1))
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

#[test]
fn the_shipped_attacked_row_answers_per_temperament() {
    let rules = ConcernRules::defaults();
    let attacked = ConcernFeeds::defaults().kind("attacked").expect("shipped attacked kind");
    let t = |name: &str| Some(rules.temperaments().id(name).unwrap_or_else(|| panic!("shipped {name}")));
    assert_eq!(answer_attack(&rules, attacked, None), AttackAnswer::FightBack);
    assert_eq!(answer_attack(&rules, attacked, t("confront")), AttackAnswer::FightBack);
    assert_eq!(answer_attack(&rules, attacked, t("fight")), AttackAnswer::FightBack);
    assert_eq!(answer_attack(&rules, attacked, t("test")), AttackAnswer::FightBack);
    assert_eq!(answer_attack(&rules, attacked, t("flee")), AttackAnswer::Flee);
    assert_eq!(answer_attack(&rules, attacked, t("freeze")), AttackAnswer::Cower);
}

#[test]
fn a_hit_adds_an_attacked_hostile_with_its_threat_and_keeps_the_first_reason() {
    let cfg = CombatConfig::default();
    let mut h = Hostilities::default();
    h.add(npc(7), HostileReason::Rating, at(5), &cfg);
    h.hit(player(), 0.25, at(10), &cfg);
    h.hit(player(), 0.10, at(12), &cfg);
    h.hit(npc(7), 0.05, at(12), &cfg);
    let p = h.get(player()).unwrap();
    assert_eq!(p.reason, HostileReason::Attacked);
    assert!(close(p.threat, 0.35), "{}", p.threat);
    assert_eq!((p.since_tick, p.last_seen_tick), (10, 12));
    assert_eq!(h.get(npc(7)).unwrap().reason, HostileReason::Rating, "a later hit never replaces the first reason");
    assert_eq!(h.iter().map(|e| e.target).collect::<Vec<_>>(), [player(), npc(7)], "target order");
    h.hit(player(), f32::NAN, at(13), &cfg);
    assert!(close(h.get(player()).unwrap().threat, 0.35), "a NaN hit adds nothing");
}

#[test]
fn an_unseen_hostile_is_forgotten_at_forget_s_and_seeing_it_restarts_the_clock() {
    let cfg = CombatConfig { forget_s: 6.0, ..CombatConfig::default() };
    let mut h = Hostilities::default();
    h.add(player(), HostileReason::Attacked, at(0), &cfg);
    h.add(npc(3), HostileReason::Script, at(0), &cfg);
    h.seen(npc(3), at(30));
    assert!(h.tick(at(59), &cfg).is_empty(), "5.9 s unseen: kept");
    assert_eq!(h.tick(at(60), &cfg), [player()], "6.0 s unseen: forgotten");
    assert!(h.tick(at(89), &cfg).is_empty(), "seen at 3 s, 5.9 s ago");
    assert_eq!(h.tick(at(90), &cfg), [npc(3)]);
    assert!(h.is_empty());
}

#[test]
fn a_rebase_counts_every_entry_as_seen_at_the_load_and_keeps_threat() {
    let cfg = CombatConfig { forget_s: 6.0, ..CombatConfig::default() };
    let mut h = Hostilities::default();
    h.hit(player(), 0.5, at(5000), &cfg);
    // A new session's clock starts low: without the rebase the entry would be "seen in the future".
    h.rebase(10);
    let e = h.get(player()).unwrap();
    assert_eq!((e.since_tick, e.last_seen_tick, e.reason), (10, 10, HostileReason::Attacked));
    assert!(close(e.threat, 0.5));
    assert!(h.tick(at(69), &cfg).is_empty(), "5.9 s after the load: kept");
    assert_eq!(h.tick(at(70), &cfg), [player()]);
}

#[test]
fn threat_halves_every_half_life() {
    let cfg = CombatConfig { threat_half_s: 2.0, forget_s: 1000.0, ..CombatConfig::default() };
    let mut h = Hostilities::default();
    h.hit(player(), 0.8, at(0), &cfg);
    h.tick(at(20), &cfg);
    assert!(close(h.get(player()).unwrap().threat, 0.4), "{}", h.get(player()).unwrap().threat);
    h.tick(at(30), &cfg);
    h.tick(at(40), &cfg);
    assert!(close(h.get(player()).unwrap().threat, 0.2), "two half steps = one half-life");
    h.tick(at(40), &cfg);
    assert!(close(h.get(player()).unwrap().threat, 0.2), "same tick decays nothing");
}

#[test]
fn a_full_list_evicts_the_weakest_and_zero_keeps_none() {
    let cfg = CombatConfig { max_hostile: 2, ..CombatConfig::default() };
    let mut h = Hostilities::default();
    h.hit(npc(1), 0.5, at(0), &cfg);
    h.add(npc(2), HostileReason::Rating, at(5), &cfg);
    h.add(npc(3), HostileReason::Rating, at(9), &cfg);
    assert_eq!(h.iter().map(|e| e.target).collect::<Vec<_>>(), [npc(1), npc(3)], "npc 2: no threat, seen earlier than 3");
    let none = CombatConfig { max_hostile: 0, ..CombatConfig::default() };
    let mut empty = Hostilities::default();
    assert_eq!(empty.add(player(), HostileReason::Attacked, at(0), &none), None);
    assert!(empty.is_empty());
    assert!(h.drop_target(npc(1)));
    assert!(!h.drop_target(npc(1)));
    assert_eq!(h.len(), 1);
}

#[test]
fn target_score_is_threat_times_distance_times_reach_times_keep() {
    let cfg = CombatConfig::default();
    let c = TargetCandidate { target: player(), dist_m: 20.0, reachable: true, threat: 0.5 };
    // (0.5 + 0.5 x 0.5) x (1 - 0.8 x 0.5) = 0.75 x 0.6
    assert!(close(target_score(&c, false, &cfg), 0.45));
    assert!(close(target_score(&c, true, &cfg), 0.45 * 1.25));
    let far = TargetCandidate { dist_m: 400.0, reachable: false, threat: 3.0, ..c };
    // threat capped at 1, distance at its floor, no path
    assert!(close(target_score(&far, false, &cfg), 1.0 * 0.2 * 0.3));
}

#[test]
fn the_target_switches_only_past_the_margin_and_ties_go_to_the_lower_target() {
    let cfg = CombatConfig::default();
    let a = TargetCandidate { target: npc(1), dist_m: 10.0, reachable: true, threat: 0.0 };
    let b = TargetCandidate { target: npc(2), dist_m: 10.0, reachable: true, threat: 0.0 };
    let first = choose_target(&[b, a], None, 4, &cfg).unwrap();
    assert_eq!(first, CombatTarget { target: npc(1), since_tick: 4 }, "a tie goes to the lower target");
    // npc 2 hurt us a little: 0.6 x 0.8 = 0.48 vs current 0.5 x 0.8 x 1.25 = 0.5: kept
    let b_hurt = TargetCandidate { threat: 0.2, ..b };
    assert_eq!(choose_target(&[a, b_hurt], Some(first), 9, &cfg), Some(first));
    // a lot: 1.0 x 0.8 = 0.8 > 0.5 + 0.15: switched
    let b_hit = TargetCandidate { threat: 1.0, ..b };
    assert_eq!(choose_target(&[a, b_hit], Some(first), 9, &cfg), Some(CombatTarget { target: npc(2), since_tick: 9 }));
    // the current one is gone: the best takes over
    assert_eq!(choose_target(&[b], Some(first), 11, &cfg), Some(CombatTarget { target: npc(2), since_tick: 11 }));
    assert_eq!(choose_target(&[], Some(first), 11, &cfg), None);
}

#[test]
fn hostilities_are_stored_per_actor_and_a_v5_section_migrates_with_none() {
    let cfg = CombatConfig::default();
    let mut h = Hostilities::default();
    h.hit(player(), 0.3, at(10), &cfg);
    h.add(npc(4), HostileReason::AllyCalled { by: ActorKey(9) }, at(11), &cfg);
    let save = AiSave::default().with_combat([(ActorKey(2), h.clone()), (ActorKey(3), Hostilities::default())]);
    assert_eq!(save.actors.len(), 1, "an empty list is not stored");
    assert_eq!(save.combat().collect::<Vec<_>>(), [(ActorKey(2), &h)]);
    let back = postcard::from_bytes::<AiSave>(&postcard::to_stdvec(&save).unwrap()).unwrap();
    assert_eq!(back, save, "bytes round-trip");
    assert!(save.check().is_ok());
    assert!(save.clone().into_stacks().unwrap().is_empty(), "hostilities alone build no stack");

    let v5 = legacy::v5::AiSave {
        actors: [(ActorKey(2), legacy::v5::ActorSave { directives: None, logical: None })].into_iter().collect(),
    };
    let migrated = v5.migrate().migrate();
    assert_eq!(migrated.combat().count(), 0);
    assert!(migrated.actors[&ActorKey(2)].directives.is_none());
}

/// `AI15b` on the shipped drives: any engageable target (even the weakest score: far and unreachable) beats a
/// directive and the heaviest notice; no target leaves the directive serving.
#[test]
fn the_shipped_combat_drive_beats_a_directive_and_a_notice_whenever_it_has_a_target() {
    use sf_records::RecordDb;
    use crate::combat::{COMBAT_DRIVE, CombatInputs, FLEE_DRIVE};
    use crate::drive::{ArbiterState, Drives, Inputs, arbitrate, register_drive_kinds};
    use crate::notice::{NoticeInputs, apply_default_drives};
    let mut vocab = Inputs::new();
    let notice = NoticeInputs::register(&mut vocab);
    let combat = CombatInputs::register(&mut vocab);
    let mut db = RecordDb::new();
    register_drive_kinds(&mut db).unwrap();
    let source = db.add_source("sf_ai", &[]);
    let out = apply_default_drives(&mut db, source).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let drives = Drives::build(&db, &vocab).unwrap();
    let (fight, flee) = (drives.drive_id(COMBAT_DRIVE).unwrap(), drives.drive_id(FLEE_DRIVE).unwrap());
    let weakest = target_score(&TargetCandidate { target: player(), dist_m: 1000.0, reachable: false, threat: 0.0 }, false, &CombatConfig::default());
    assert!(weakest > 0.0);
    let mut values = Vec::new();
    notice.fill(&mut values, true, None);
    let i = |id: crate::ids::InputId| usize::from(id.0);
    // The heaviest notice too: severity 1 at the Confront rung.
    values[i(notice.severity)] = 1.0;
    values[i(notice.rung)] = 6.0;
    for (score, want) in [(weakest, Some(fight)), (1.0, Some(fight)), (0.0, None)] {
        combat.fill(&mut values, score, 1.0, 0.0);
        let a = arbitrate(&drives, &values, &ArbiterState::default(), 0, None);
        match want {
            Some(d) => assert_eq!(a.drive, Some(d), "score {score}"),
            None => assert_ne!(a.drive, Some(fight), "no target: no fight"),
        }
    }
    combat.fill(&mut values, 0.0, 1.0, 1.0);
    assert_eq!(arbitrate(&drives, &values, &ArbiterState::default(), 0, None).drive, Some(flee), "morale's flee (AI37) wins the same way");
}
