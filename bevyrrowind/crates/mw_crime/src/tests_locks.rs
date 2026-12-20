//! `A5`: Morrowind's pick and probe rules, exact against `OpenMW` `ca5e2576`
//! `mwmechanics/security.cpp` (`pickLock` 41-72, `probeTrap` 89-123) and `creaturestats.cpp`
//! `getFatigueTerm` 39-54.

use sf_crime::{
    AttemptKind, Chance, LockConfig, LockOutcome, LockRules, LockState, LockTier, ObjectLaw, PickIn, ProbeIn, RollMode,
    SkillUse, StatId, StatView, Tool, pick, probe,
};
use sf_records::{RecordDb, RecordId};
use tes3::esp::{GameSetting, GameSettingValue};

use crate::{MwCrimeGmst, MwLockRules, MwSecurityStats};

const STATS: MwSecurityStats = MwSecurityStats {
    agility: StatId(1),
    luck: StatId(2),
    security: StatId(3),
    fatigue: StatId(4),
    fatigue_max: StatId(5),
};

fn rules() -> MwLockRules {
    MwLockRules {
        gmst: MwCrimeGmst::default(),
        stats: STATS,
        config: LockConfig { tier_levels: [20, 40, 60, 80], hp_per_level: 2, skill: None },
    }
}

/// Agility 52, Luck 40, Security 30: `0.2 x 52 + 0.1 x 40 + 30 = 44.4`.
fn picker(fatigue: f32, fatigue_max: f32) -> StatView {
    let mut v = StatView::default();
    for (s, x) in [(STATS.agility, 52.0), (STATS.luck, 40.0), (STATS.security, 30.0), (STATS.fatigue, fatigue), (
        STATS.fatigue_max,
        fatigue_max,
    )] {
        assert!(v.set(s, x));
    }
    v
}

fn lock(level: i32) -> LockState {
    LockState { level, locked: true, ..LockState::default() }
}

fn tool(quality: f32) -> Tool {
    Tool { item: RecordId::new("pick"), quality, uses: 5 }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn fatigue_term_follows_get_fatigue_term() {
    let r = rules();
    assert!(near(r.fatigue_term(&picker(200.0, 200.0)), 1.25), "full: fFatigueBase");
    assert!(near(r.fatigue_term(&picker(100.0, 200.0)), 1.0), "half: 1.25 - 0.5 x 0.5");
    assert!(near(r.fatigue_term(&picker(-50.0, 200.0)), 0.75), "below 0: the ratio floors at 0");
    assert!(near(r.fatigue_term(&picker(0.0, 0.9)), 1.25), "a max that floors to 0: ratio 1");
}

#[test]
fn pick_term_and_chance_match_pick_lock() {
    let r = rules();
    let t = tool(1.0);
    let at = |level: i32, fatigue: f32, t: &Tool| {
        let l = lock(level);
        let i = PickIn { lock: &l, tool: t, picker: picker(fatigue, 200.0) };
        (r.pick_term(&i), r.pick_chance(&i))
    };
    // x = 44.4 x 1 x 1.25 - 1 x level = 55.5 - level.
    let (x, c) = at(50, 200.0, &t);
    assert!(near(x, 5.5));
    assert_eq!(c, Chance::Percent(6.0), "roll0to99 <= 5.5: rolls 0..=5");
    assert_eq!(at(55, 200.0, &t).1, Chance::Percent(1.0), "x 0.5: only a 0 roll");
    assert_eq!(at(56, 200.0, &t).1, Chance::Impossible, "x <= 0: sLockImpossible");
    assert_eq!(at(50, 100.0, &t).1, Chance::Impossible, "tired: 44.4 - 50");
    assert_eq!(at(1, 200.0, &t).1, Chance::Percent(55.0), "x 54.5");
    // Quality multiplies before the level is added: 44.4 x 2 x 1.25 - 50 = 61.
    assert_eq!(at(50, 200.0, &tool(2.0)).1, Chance::Percent(62.0));
    assert_eq!(at(5, 200.0, &tool(2.0)).1, Chance::Percent(100.0), "capped at 100");
    // security.cpp 34: a level <= 0 cannot be picked.
    assert_eq!(at(0, 200.0, &t).1, Chance::Impossible);
}

#[test]
fn probe_adds_the_trap_cost_before_the_multiply() {
    let mut r = rules();
    let trap = RecordId::new("trap_fire");
    let t = tool(2.0);
    let at = |r: &MwLockRules, cost: f32| {
        let i = ProbeIn { trap: &trap, difficulty: cost, tool: &t, prober: picker(200.0, 200.0) };
        (r.probe_term(&i), r.probe_chance(&i))
    };
    // fTrapCostMult 0 (vanilla): 44.4 x 2 x 1.25 = 111.
    let (x, c) = at(&r, 20.0);
    assert!(near(x, 111.0));
    assert_eq!(c, Chance::Percent(100.0));
    // A mod's fTrapCostMult -1: (44.4 - 20) x 2 x 1.25 = 61 (added after: 91).
    r.gmst.trap_cost_mult = -1.0;
    let (x, c) = at(&r, 20.0);
    assert!(near(x, 61.0));
    assert_eq!(c, Chance::Percent(62.0));
    assert_eq!(at(&r, 50.0).1, Chance::Impossible, "x <= 0: sTrapImpossible");
}

#[test]
fn classic_roll_settles_with_the_ported_odds_and_skill_uses() {
    let r = rules();
    let t = tool(1.0);
    let law = ObjectLaw { lock: Some(lock(50)), ..ObjectLaw::default() };
    let i = PickIn { lock: law.lock.as_ref().unwrap(), tool: &t, picker: picker(200.0, 200.0) };
    let hit = pick(&law, &i, &r, RollMode::Classic, 5.99);
    assert_eq!((hit.outcome, hit.uses_left), (LockOutcome::Unlocked, Some(4)));
    assert_eq!(hit.skill, Some(SkillUse { skill: STATS.security, attempt: AttemptKind::Pick }), "Security_PickLock");
    let miss = pick(&law, &i, &r, RollMode::Classic, 6.0);
    assert_eq!((miss.outcome, miss.uses_left, miss.skill), (LockOutcome::Failed, Some(4), None));
    // sLockImpossible: Classic refuses (the framework's `pick` costs nothing then).
    let hard = ObjectLaw { lock: Some(lock(60)), ..ObjectLaw::default() };
    let i = PickIn { lock: hard.lock.as_ref().unwrap(), ..i };
    assert_eq!(pick(&hard, &i, &r, RollMode::Classic, 0.0).outcome, LockOutcome::Impossible);
    // A probe that disarms trains Security_DisarmTrap.
    let trap = RecordId::new("trap_fire");
    let trapped = ObjectLaw { trap: sf_crime::TrapState { source: Some(trap.clone()) }, ..ObjectLaw::default() };
    let p = ProbeIn { trap: &trap, difficulty: 10.0, tool: &t, prober: picker(200.0, 200.0) };
    let done = probe(&trapped, &p, &r, RollMode::Classic, 0.0);
    assert_eq!(done.outcome, LockOutcome::Disarmed);
    assert_eq!(done.skill, Some(SkillUse { skill: STATS.security, attempt: AttemptKind::Probe }));
}

#[test]
fn tiers_and_hp_are_the_frameworks() {
    let r = rules();
    assert_eq!((r.tier(19), r.tier(20), r.tier(79), r.tier(100)), (
        LockTier::Novice,
        LockTier::Apprentice,
        LockTier::Expert,
        LockTier::Master
    ));
    assert_eq!(r.max_hp(50), 100);
    assert_eq!(r.tool_wear(&tool(1.0)), 1);
}

#[test]
fn lock_gmsts_read_from_records() {
    let mut db = RecordDb::new();
    db.register::<GameSetting>("GMST").unwrap();
    let src = db.add_source("test", &[]);
    let g = MwCrimeGmst::from_db(&db);
    assert_eq!((g.pick_lock_mult, g.trap_cost_mult, g.fatigue_base, g.fatigue_mult), (-1.0, 0.0, 1.25, 0.5));
    let name = "fPickLockMult";
    db.define(src, RecordId::new(name), GameSetting { id: name.into(), value: GameSettingValue::Float(-0.5), ..Default::default() })
        .unwrap();
    assert!(near(MwCrimeGmst::from_db(&db).pick_lock_mult, -0.5));
}
