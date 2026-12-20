//! `LW3` lock and trap tests (crime-locks.md "Tests": gate, roll, force, trespass, tool wear,
//! scripts; exact and seeded).

use sf_ai::StatId;
use sf_records::RecordId;

use crate::{
    ActorView, AttemptKind, Chance, Gate, LockConfig, LockOutcome, LockRules, LockState, LockTier, ObjectLaw, PickIn,
    ProbeIn, RollMode, SkillUse, StandardLockRules, StatView, Tool, TrapState, VerbClass, force, gate_activation,
    is_trespass, is_vandalism, lock_spell, open_spell, pick, probe, roll_percent, roll_seed, script_lock, script_unlock,
    settle_gate,
};

const SECURITY: StatId = StatId(3);

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn rules() -> StandardLockRules {
    StandardLockRules(LockConfig { tier_levels: [20, 40, 60, 80], hp_per_level: 2, skill: Some(SECURITY) })
}

fn locked(level: i32) -> LockState {
    LockState { level, locked: true, key: Some(id("key_arrille")), hp: 2 * u32::try_from(level).unwrap(), ..LockState::default() }
}

fn law(lock: Option<LockState>, trap: Option<&str>) -> ObjectLaw {
    ObjectLaw { lock, trap: TrapState { source: trap.map(id) }, ..ObjectLaw::default() }
}

fn no_keys() -> ActorView<'static> {
    ActorView { keys: &[] }
}

#[test]
fn a_held_key_unlocks_and_disarms() {
    let keys = [id("key_arrille")];
    let mut l = law(Some(locked(50)), Some("trap_fire"));
    let gate = gate_activation(&l, &ActorView { keys: &keys }, VerbClass::Open, &rules());
    assert_eq!(gate, Gate::KeyUsed { key: id("key_arrille"), trap_disarmed: true });
    settle_gate(&mut l, &gate);
    assert!(!l.lock.as_ref().unwrap().locked);
    assert_eq!(l.lock.as_ref().unwrap().level, 50);
    assert_eq!(l.trap.source, None);
    // Nothing to unlock: the key is not "used".
    assert_eq!(gate_activation(&l, &ActorView { keys: &keys }, VerbClass::Open, &rules()), Gate::Pass);
}

#[test]
fn a_trap_fires_instead_of_the_open_and_is_cleared() {
    let mut l = law(None, Some("trap_fire"));
    let gate = gate_activation(&l, &no_keys(), VerbClass::Open, &rules());
    assert_eq!(gate, Gate::TrapSprung { source: id("trap_fire") });
    settle_gate(&mut l, &gate);
    assert_eq!(l.trap.source, None);
    assert_eq!(gate_activation(&l, &no_keys(), VerbClass::Open, &rules()), Gate::Pass);
}

#[test]
fn locked_and_trapped_without_a_key_is_locked_and_the_trap_stays() {
    let mut l = law(Some(locked(50)), Some("trap_fire"));
    let gate = gate_activation(&l, &no_keys(), VerbClass::Open, &rules());
    assert_eq!(gate, Gate::Locked { tier: LockTier::Adept, impossible: false });
    settle_gate(&mut l, &gate);
    assert_eq!(l.trap.source, Some(id("trap_fire")));
}

#[test]
fn pick_probe_and_other_verbs_pass_and_a_pick_never_springs_the_trap() {
    let l = law(Some(locked(50)), Some("trap_fire"));
    for verb in [VerbClass::Pick, VerbClass::Probe, VerbClass::Other] {
        assert_eq!(gate_activation(&l, &no_keys(), verb, &rules()), Gate::Pass);
    }
    let tool = Tool { item: id("pick_apprentice"), quality: 1.0, uses: 5 };
    let a = pick(&l, &PickIn { lock: l.lock.as_ref().unwrap(), tool: &tool, picker: StatView::default() }, &rules(), RollMode::Classic, 99.0);
    assert_eq!(a.law.trap.source, Some(id("trap_fire")));
}

#[test]
fn a_broken_lock_passes_the_gate() {
    let l = law(Some(LockState { broken: true, ..locked(50) }), None);
    assert_eq!(gate_activation(&l, &no_keys(), VerbClass::Open, &rules()), Gate::Pass);
}

#[test]
fn tiers_change_exactly_at_the_bounds() {
    let r = rules();
    let tiers: Vec<LockTier> = [1, 19, 20, 39, 40, 60, 79, 80, 100].into_iter().map(|l| r.tier(l)).collect();
    assert_eq!(
        tiers,
        vec![
            LockTier::Novice,
            LockTier::Novice,
            LockTier::Apprentice,
            LockTier::Apprentice,
            LockTier::Adept,
            LockTier::Expert,
            LockTier::Expert,
            LockTier::Master,
            LockTier::Master
        ]
    );
    assert_eq!(r.max_hp(50), 100);
    assert_eq!(r.max_hp(-5), 0);
}

fn picker(security: f32) -> StatView {
    let mut s = StatView::default();
    s.set(SECURITY, security);
    s
}

#[test]
fn pick_chance_and_the_roll() {
    let l = law(Some(locked(30)), None);
    let tool = Tool { item: id("pick"), quality: 1.5, uses: 3 };
    let i = PickIn { lock: l.lock.as_ref().unwrap(), tool: &tool, picker: picker(40.0) };
    // 40 x 1.5 - 30 = 30 %.
    assert_eq!(rules().pick_chance(&i), Chance::Percent(30.0));
    let hit = pick(&l, &i, &rules(), RollMode::Classic, 29.9);
    assert_eq!(hit.outcome, LockOutcome::Unlocked);
    assert!(!hit.law.lock.as_ref().unwrap().locked);
    assert_eq!(hit.uses_left, Some(2));
    assert_eq!(hit.skill, Some(SkillUse { skill: SECURITY, attempt: AttemptKind::Pick }));
    let miss = pick(&l, &i, &rules(), RollMode::Classic, 30.0);
    assert_eq!((miss.outcome, miss.uses_left, miss.skill), (LockOutcome::Failed, Some(2), None));
    assert_eq!(miss.law, l);
    // The last use wears the tool to 0 (the host removes it).
    let last = Tool { uses: 1, ..tool.clone() };
    assert_eq!(pick(&l, &PickIn { tool: &last, ..i.clone() }, &rules(), RollMode::Classic, 99.0).uses_left, Some(0));
}

/// A rule that refuses (Morrowind `x <= 0`).
struct Refusing;
impl LockRules for Refusing {
    fn pick_term(&self, _i: &PickIn<'_>) -> f32 {
        0.0
    }
    fn pick_chance(&self, _i: &PickIn<'_>) -> Chance {
        Chance::Impossible
    }
    fn probe_chance(&self, _i: &ProbeIn<'_>) -> Chance {
        Chance::Impossible
    }
    fn tier(&self, _level: i32) -> LockTier {
        LockTier::Novice
    }
    fn max_hp(&self, _level: i32) -> u32 {
        1
    }
    fn tool_wear(&self, _tool: &Tool) -> u32 {
        1
    }
    fn skill_use(&self, _kind: AttemptKind, _outcome: LockOutcome) -> Option<SkillUse> {
        None
    }
}

#[test]
fn classic_impossible_refuses_auto_floors_the_chance() {
    let l = law(Some(locked(90)), None);
    let tool = Tool { item: id("pick"), quality: 1.0, uses: 3 };
    let i = PickIn { lock: l.lock.as_ref().unwrap(), tool: &tool, picker: StatView::default() };
    let refused = pick(&l, &i, &Refusing, RollMode::Classic, 0.0);
    assert_eq!((refused.outcome, refused.uses_left), (LockOutcome::Impossible, None));
    let auto = RollMode::Auto { min_chance: 5.0 };
    assert_eq!(pick(&l, &i, &Refusing, auto, 4.9).outcome, LockOutcome::Unlocked);
    assert_eq!(pick(&l, &i, &Refusing, auto, 5.0).outcome, LockOutcome::Failed);
    // Standard rules at 0 % also floor in Auto.
    assert_eq!(pick(&l, &i, &rules(), auto, 4.0).outcome, LockOutcome::Unlocked);
}

#[test]
fn the_impossible_flag_refuses_every_mode_at_no_cost() {
    let l = law(Some(LockState { impossible: true, ..locked(10) }), None);
    let tool = Tool { item: id("pick"), quality: 5.0, uses: 3 };
    let i = PickIn { lock: l.lock.as_ref().unwrap(), tool: &tool, picker: picker(100.0) };
    for mode in [RollMode::Classic, RollMode::Auto { min_chance: 50.0 }] {
        let a = pick(&l, &i, &rules(), mode, 0.0);
        assert_eq!((a.outcome, a.uses_left), (LockOutcome::Impossible, None));
    }
    assert_eq!(force(l.lock.as_ref().unwrap(), 1000).1, LockOutcome::Impossible);
    assert_eq!(open_spell(l.lock.as_ref().unwrap(), 100).1, LockOutcome::Impossible);
}

#[test]
fn probe_disarms_or_costs_a_use() {
    let l = law(None, Some("trap_fire"));
    let tool = Tool { item: id("probe"), quality: 1.0, uses: 2 };
    let trap = id("trap_fire");
    let i = ProbeIn { trap: &trap, difficulty: 20.0, tool: &tool, prober: picker(50.0) };
    assert_eq!(rules().probe_chance(&i), Chance::Percent(30.0));
    let ok = probe(&l, &i, &rules(), RollMode::Classic, 10.0);
    assert_eq!((ok.outcome, ok.law.trap.source.clone(), ok.uses_left), (LockOutcome::Disarmed, None, Some(1)));
    assert_eq!(ok.skill, Some(SkillUse { skill: SECURITY, attempt: AttemptKind::Probe }));
    let fail = probe(&l, &i, &rules(), RollMode::Classic, 30.0);
    assert_eq!((fail.outcome, fail.uses_left), (LockOutcome::Failed, Some(1)));
    assert_eq!(fail.law.trap.source, Some(trap.clone()));
    let none = probe(&law(None, None), &i, &rules(), RollMode::Classic, 0.0);
    assert_eq!((none.outcome, none.uses_left), (LockOutcome::Failed, None));
}

#[test]
fn force_damages_until_zero_then_forces() {
    let lock = locked(10); // 20 hp
    let (a, o) = force(&lock, 0);
    assert_eq!((a.hp, o), (20, LockOutcome::Damaged { hp_left: 20 }));
    let (b, o) = force(&a, 14);
    assert_eq!(o, LockOutcome::Damaged { hp_left: 6 });
    let (c, o) = force(&b, 14);
    assert_eq!(o, LockOutcome::Forced);
    assert!(c.broken && !c.locked && c.hp == 0 && c.level == 10);
    assert_eq!(force(&c, 5).1, LockOutcome::Failed);
}

#[test]
fn trespass_needs_an_owned_object_that_has_or_had_a_lock_or_a_trap() {
    let once_locked = law(Some(LockState { locked: false, ..locked(20) }), None);
    assert!(is_trespass(&law(Some(locked(20)), None), true));
    assert!(is_trespass(&once_locked, true));
    assert!(is_trespass(&law(None, Some("trap_fire")), true));
    assert!(!is_trespass(&law(Some(locked(20)), None), false));
    assert!(!is_trespass(&law(Some(LockState::default()), None), true));
    assert!(!is_trespass(&law(None, None), true));
    assert!(is_vandalism(LockOutcome::Forced, true));
    assert!(!is_vandalism(LockOutcome::Forced, false));
    assert!(!is_vandalism(LockOutcome::Damaged { hp_left: 1 }, true));
}

#[test]
fn spells_open_and_lock() {
    let lock = locked(40);
    assert_eq!(open_spell(&lock, 39).1, LockOutcome::Failed);
    let (open, o) = open_spell(&lock, 40);
    assert_eq!((open.locked, open.level, o), (false, 40, LockOutcome::Unlocked));
    assert_eq!(lock_spell(&lock, 40), None);
    assert_eq!(lock_spell(&lock, 60).map(|l| (l.locked, l.level)), Some((true, 60)));
    assert_eq!(lock_spell(&open, 10).map(|l| (l.locked, l.level)), Some((true, 40)));
    assert_eq!(lock_spell(&LockState { broken: true, locked: false, ..lock }, 100), None);
}

#[test]
fn script_unlock_keeps_the_level_and_lock_repairs() {
    let broken = LockState { broken: true, locked: false, hp: 0, ..locked(30) };
    let un = script_unlock(&locked(30));
    assert_eq!((un.locked, un.level), (false, 30));
    let re = script_lock(&broken, None, 50, &rules());
    assert_eq!((re.locked, re.broken, re.level, re.hp), (true, false, 30, 60));
    let fresh = script_lock(&LockState::default(), None, 50, &rules());
    assert_eq!((fresh.level, fresh.hp), (50, 100));
    assert_eq!(script_lock(&broken, Some(80), 50, &rules()).level, 80);
}

#[test]
fn seeds_are_deterministic_and_rolls_in_range() {
    let a = roll_seed(0, 0xdead_beef_u128 << 64 | 7, 3, 1200);
    assert_eq!(a, roll_seed(0, 0xdead_beef_u128 << 64 | 7, 3, 1200));
    assert_ne!(a, roll_seed(0, 0xdead_beef_u128 << 64 | 7, 4, 1200));
    assert_ne!(a, roll_seed(1, 0xdead_beef_u128 << 64 | 7, 3, 1200));
    for s in 0..1000u64 {
        let r = roll_percent(roll_seed(0, u128::from(s), 0, s));
        assert!((0.0..100.0).contains(&r));
    }
    assert!(roll_percent(u64::MAX) < 100.0);
    assert!(roll_percent(0).abs() < f32::EPSILON);
}
