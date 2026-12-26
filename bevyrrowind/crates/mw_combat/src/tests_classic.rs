//! Morrowind's formulas ([`crate::classic`]) against numbers worked out by hand from `OpenMW` at 4e718b5; one test per
//! formula of `docs/specs/combat-classic.md`. None says who wins a fight.

use glam::{Vec2, Vec3};
use sf_action::{ActionClass, CharacterId, ClassSet, RuleKey, TICK_HZ, TagId};
use sf_combat::{CombatRules, Contact, DamageSplit, DefenderState, Fighter, HitMask, Outcome, Paid, RegenState, ShotPower, Side, StandardRules, Tier};

use crate::classic::{ClassicParams, Held, Kind, PersonStats, drawn, hit_chance, in_range, resist_normal};
use crate::modern::{AttackStats, CombatStats, DefendStats, ModernRules, NORMAL, NaturalAttacks, PHYSICAL, RuleSet, SILVER, WeaponStats};

const A: CharacterId = CharacterId(1);
const D: CharacterId = CharacterId(2);

/// 100 health, 200 fatigue (100 stamina).
fn fighter(id: CharacterId) -> Fighter {
    let sheet = sf_combat::load(&crate::SWORD_1H, &crate::tests::first_candidates).expect("sword_1h compiles");
    crate::fighter(id, &sheet, 100.0, 200.0, (0.3, 1.8), true)
}

/// Agility, Luck, Strength, Endurance 50, every skill 100.
fn person() -> PersonStats {
    PersonStats { held: Held::Weapon, skill: 100.0, hand_to_hand: 100.0, block: 100.0, strength: 50.0, endurance: 50.0, agility: 50.0, luck: 50.0, ..PersonStats::default() }
}

/// Every swing type 10 to 30, weight 20, normal.
fn weapon() -> WeaponStats {
    WeaponStats { ranges: [(10.0, 30.0); 3], condition: 1.0, weight: 20.0, blunt: false, normal: true, silver: false }
}

fn rules(by: PersonStats, to: PersonStats, armor_rating: f32) -> ModernRules {
    let mut r = ModernRules::of(RuleSet::Morrowind);
    // The two terms are the modern set's: Morrowind's reads neither.
    let attack = AttackStats { weapon: weapon(), str_term: 9.0 };
    r.stats.insert(A, CombatStats { attack: Some(attack), person: Some(by), ..CombatStats::default() });
    r.stats.insert(D, CombatStats { defend: Some(DefendStats { armor_rating, ..DefendStats::default() }), person: Some(to), ..CombatStats::default() });
    r
}

/// A chop from ahead, half drawn, at one that stands.
fn chop() -> Contact {
    Contact {
        attacker: A,
        defender: D,
        move_key: RuleKey::of("test.light1"),
        hit: 0,
        strength: 1.0,
        kind: TagId::of("chop"),
        mv: 1.5,
        damage: DamageSplit::single(PHYSICAL),
        poise: 20.0,
        armor: 1.0,
        flags: HitMask(0),
        guard_damage: 20.0,
        point: Vec3::new(0.1, 1.2, 0.3),
        region: None,
        direction: -Vec3::Z,
        side: Side::Front,
        defender_state: DefenderState::default(),
        luck: 0.4,
        drawn: Some(0.5),
        facing: Vec3::Z,
        shot: None,
    }
}

/// `n` contacts that differ in luck alone, all drawn alike.
fn many(n: u16, c: Contact) -> impl Iterator<Item = Contact> {
    (0..n).map(move |i| Contact { luck: f32::from(i) / f32::from(n), ..c })
}

fn share_of(n: u16, c: Contact, r: &ModernRules, is: impl Fn(&Outcome) -> bool) -> f32 {
    let (by, to) = (fighter(A), fighter(D));
    let hits = many(n, c).filter(|c| is(&r.resolve_contact(c, &by, &to))).count();
    f32::from(u16::try_from(hits).expect("few")) / f32::from(n)
}

fn deal(r: &ModernRules, c: &Contact) -> Outcome {
    r.resolve_contact(c, &fighter(A), &fighter(D))
}

#[track_caller]
fn near(got: f32, want: f32) {
    assert!((got - want).abs() < 1e-3, "{got}, by hand {want}");
}

/// 1: the sheet's word, else 0.1 + luck, at most 1.
#[test]
fn a_swing_that_says_nothing_draws_by_luck() {
    near(drawn(Some(0.3), 0.9), 0.3);
    near(drawn(None, 0.0), 0.1);
    near(drawn(None, 0.25), 0.35);
    near(drawn(None, 0.95), 1.0);
}

/// 2: 10 to 30 half drawn: 20. Half worn: 10. Strength 80: 0.5 + 80 x 0.1 x 0.1 = 1.3, so 13; Strength 0: 5.
#[test]
fn the_weapon_deals_by_draw_condition_and_strength() {
    let p = ClassicParams::default();
    let half = in_range((10.0, 30.0), 0.5);
    near(half, 20.0);
    near(p.weapon_damage(half, 0.5, 80.0), 13.0);
    near(p.weapon_damage(half, 0.5, 0.0), 5.0);
    near(in_range((10.0, 30.0), 0.0), 10.0);
}

/// 2: the whole blow, no armour, a sure hit: 20 x (0.5 + 0.5) = 20, whatever the row's motion value; both sides' health and
/// the wear alike.
#[test]
fn a_plain_blow_deals_the_weapons_number() {
    let o = deal(&rules(PersonStats { skill: 200.0, ..person() }, person(), 0.0), &chop());
    near(o.defender.health, -20.0);
    near(o.raw, 20.0);
    near(o.absorbed, 0.0);
    assert!(o.landed && !o.guarded);
}

/// 2: 40 points of resistance take 0.4; 150 all of it; a weakness of 150 adds 1.5. A magical blade does not ask. Silver on a
/// werewolf by its own setting, here 1.5: 30.
#[test]
fn normal_weapons_are_resisted() {
    near(resist_normal(40.0), 0.6);
    near(resist_normal(150.0), 0.0);
    near(resist_normal(-150.0), 2.5);
    let mut r = rules(PersonStats { skill: 200.0, ..person() }, person(), 0.0);
    let defend = DefendStats { resist_normal: 40.0, werewolf: true, ..DefendStats::default() };
    r.stats.get_mut(&D).expect("there").defend = Some(defend);
    near(deal(&r, &chop()).defender.health, -12.0);
    r.params.silver_mult = 1.5;
    r.stats.get_mut(&A).and_then(|s| s.attack.as_mut()).expect("armed").weapon = WeaponStats { normal: false, silver: true, ..weapon() };
    near(deal(&r, &chop()).defender.health, -30.0);
}

/// 2: a beast's record: 4 to 8 half drawn is 6, no Strength.
#[test]
fn a_beast_deals_its_records_range() {
    let mut r = rules(PersonStats { kind: Kind::Beast, held: Held::Nothing, skill: 200.0, strength: 500.0, ..person() }, person(), 0.0);
    let a = r.stats.get_mut(&A).expect("there");
    (a.attack, a.natural) = (None, Some(NaturalAttacks { ranges: [(1.0, 1.0), (4.0, 8.0), (0.0, 0.0)] }));
    near(deal(&r, &Contact { kind: TagId::of("attack2"), ..chop() }).defender.health, -6.0);
}

/// 3: 20 x 1.5 from a person and from any shot; a creature's blow stays 20.
#[test]
fn one_that_lies_takes_half_again() {
    let down = Contact { defender_state: DefenderState { down: true, ..DefenderState::default() }, ..chop() };
    let sure = PersonStats { skill: 200.0, ..person() };
    near(deal(&rules(sure, person(), 0.0), &down).defender.health, -30.0);
    let beast = rules(PersonStats { kind: Kind::Biped, ..sure }, person(), 0.0);
    near(deal(&beast, &down).defender.health, -20.0);
    near(deal(&beast, &Contact { shot: Some(ShotPower::new(20.0)), ..down }).defender.health, -30.0);
}

/// 4: 20 against 20: half. Against 180: 20 / 200 = 0.1, the floor of 0.25 holds. 2 against 1000: 0.5, lifted to 1.
#[test]
fn armour_takes_its_share_down_to_a_quarter() {
    let p = ClassicParams::default();
    near(p.armour_mult(20.0, 20.0), 0.5);
    near(p.armour_mult(20.0, 180.0), 0.25);
    near(p.armour_mult(20.0, 0.0), 1.0);
    near(p.armour_mult(0.0, 0.0), 1.0);
    let sure = PersonStats { skill: 200.0, ..person() };
    let o = deal(&rules(sure, person(), 20.0), &chop());
    near(o.defender.health, -10.0);
    near(o.raw, 20.0);
    near(o.absorbed, 10.0);
    near(deal(&rules(sure, person(), 180.0), &chop()).defender.health, -5.0);
    near(deal(&rules(sure, person(), 1000.0), &Contact { shot: Some(ShotPower::new(2.0)), ..chop() }).defender.health, -1.0);
}

/// 5: rested, the fatigue term is 1.25, spent 0.75, half 1.0; nobody without fatigue is tired.
#[test]
fn the_fatigue_term_follows_the_pool() {
    let (p, mut f) = (ClassicParams::default(), fighter(A));
    for (cur, want) in [(100.0, 1.25), (50.0, 1.0), (0.0, 0.75)] {
        f.vitals.stamina.cur = cur;
        near(p.fatigue_term(&f), want);
    }
    f.vitals.stamina.max = 0.0;
    near(p.fatigue_term(&f), 1.25);
}

/// 5: skill 45.9 counts as 45: (45 + 50 / 5 + 50 / 10) x 1.25 = 75; evasion (10 + 5) x 1.25 = 18.75, with Sanctuary 20 38.75
/// (and at most 100 of it). 75 - 38.75 = 36.25, rounded 36 percent. Under 0 and over 100 it ends.
#[test]
fn the_chance_is_the_difference_of_both_sides() {
    let p = ClassicParams::default();
    let attack = p.attack_term(&PersonStats { skill: 45.9, ..person() }, 1.25);
    near(attack, 75.0);
    let evasion = |sanctuary| p.evasion(&PersonStats { sanctuary, ..person() }, 1.25);
    near(evasion(20.0), 38.75);
    near(evasion(300.0), 118.75);
    near(hit_chance(attack, evasion(20.0)), 0.36);
    near(hit_chance(10.0, 60.0), 0.0);
    near(hit_chance(200.0, 60.0), 1.0);
}

/// 5: skill 45: 75 - 18.75 = 56.25, 56 percent of 20 is 11.2, after armour of 20 5.6. A spent attacker: 60 x 0.75 - 18.75 =
/// 26.25: 5.2. A spent defender: 75 - 15 x 0.75 = 63.75, 64: 12.8. One that lies: 75 percent of 30, 22.5. No chance: 1.
#[test]
fn the_chance_is_a_share_of_the_damage() {
    let by = PersonStats { skill: 45.0, ..person() };
    let r = rules(by, person(), 0.0);
    let o = deal(&r, &chop());
    near(o.defender.health, -11.2);
    near(o.raw, 11.2);
    let o = deal(&rules(by, person(), 20.0), &chop());
    near(o.defender.health, -5.6);
    near(o.absorbed, 5.6);
    let (mut tired, fresh) = (fighter(A), fighter(D));
    tired.vitals.stamina.cur = 0.0;
    near(r.resolve_contact(&chop(), &tired, &fresh).defender.health, -5.2);
    let mut slow = fighter(D);
    slow.vitals.stamina.cur = 0.0;
    near(r.resolve_contact(&chop(), &fighter(A), &slow).defender.health, -12.8);
    let down = Contact { defender_state: DefenderState { down: true, ..DefenderState::default() }, ..chop() };
    near(deal(&r, &down).defender.health, -22.5);
    let o = deal(&rules(by, PersonStats { sanctuary: 100.0, ..person() }, 0.0), &chop());
    assert!(o.landed);
    near(o.defender.health, -1.0);
}

/// 5: a shot counts what its shooter was worth as it left: 70 - 18.75 = 51.25, 51 percent of 20; without it, all of it.
#[test]
fn a_shot_keeps_its_shooters_aim() {
    let r = rules(PersonStats { skill: 0.0, ..person() }, person(), 0.0);
    let shot = |accuracy| Contact { shot: Some(ShotPower { accuracy, ..ShotPower::new(20.0) }), ..chop() };
    near(deal(&r, &shot(Some(70.0))).defender.health, -10.2);
    near(deal(&r, &shot(None)).defender.health, -20.0);
}

/// 2 and 5: bow and arrow, 10 to 30 each, half drawn: 40, x 0.5 worn x 1.3 (Strength 80) = 26. The aim: (45 + 15) x 1.25 = 75.
/// The bow's magic takes the arrow past the resistance, its silver is not the arrow's.
#[test]
fn a_shot_is_worth_bow_and_arrow() {
    let r = rules(PersonStats { skill: 45.0, strength: 80.0, held: Held::Launcher, ..person() }, person(), 0.0);
    let bow = AttackStats { weapon: WeaponStats { condition: 0.5, silver: true, ..weapon() }, str_term: 9.0 };
    let shot = r.shot_power(&fighter(A), &bow, &weapon(), 0.5);
    near(shot.damage, 26.0);
    near(shot.accuracy.expect("a known shooter"), 75.0);
    assert_eq!(shot.traits, NORMAL);
    let magic = AttackStats { weapon: WeaponStats { normal: false, ..bow.weapon }, ..bow };
    assert_eq!(r.shot_power(&fighter(A), &magic, &WeaponStats { silver: true, ..weapon() }, 0.5).traits, SILVER);
    assert_eq!(ModernRules::of(RuleSet::Modern).shot_power(&fighter(A), &bow, &weapon(), 0.5).accuracy, None);
}

/// 5, the switch: skill 45 has 56 percent; what lands deals all 20, the rest misses.
#[test]
fn with_the_roll_a_blow_lands_or_misses() {
    let mut r = rules(PersonStats { skill: 45.0, ..person() }, person(), 0.0);
    r.hit_roll = true;
    let c = chop();
    near((share_of(4000, c, &r, |o| o.landed) * 20.0).round(), 11.0);
    let (a, d) = (fighter(A), fighter(D));
    for o in many(100, c).map(|c| r.resolve_contact(&c, &a, &d)) {
        near(o.defender.health, if o.landed { -20.0 } else { 0.0 });
    }
    r.hit_roll = false;
    near(share_of(100, c, &r, |o| o.landed), 1.0);
}

/// 6: Block 60: (60 + 10 + 5) x (0.5 + 1) x 1.25 x 1.25 = 175.78; attacker (100 + 15) x 1.25 = 143.75: 32.03, 32 percent. Going
/// forward 140.625 - 143.75 is under 0: the least, 10. Hand to Hand 0 instead of the weapon's skill: 157.03: the most, 50.
#[test]
fn a_block_is_the_shields_skill_against_the_blow() {
    let p = ClassicParams::default();
    let (to, by) = (PersonStats { block: 60.0, ..person() }, person());
    near(p.block_chance((&to, 1.25), (&by, 1.25), 0.5, false), 0.32);
    near(p.block_chance((&to, 1.25), (&by, 1.25), 0.5, true), 0.10);
    let fists = PersonStats { held: Held::Nothing, hand_to_hand: 0.0, ..by };
    near(p.block_chance((&to, 1.25), (&fists, 1.25), 0.5, false), 0.50);
}

/// 6: from 90 degrees to the left to 30 to the right, both ends in.
#[test]
fn a_shield_covers_the_left_and_a_little_of_the_right() {
    let p = ClassicParams::default();
    for (deg, want) in [(-91.0, false), (-90.0, true), (0.0, true), (30.0, true), (31.0, false), (180.0, false)] {
        assert_eq!(p.in_block_arc(deg), want, "{deg}");
    }
}

/// 6: a sure 50 percent. A block costs no health, the raw 20 for the shield, and (4 + 20 x 0.5) fatigue, 7 stamina. None without
/// a shield, on the ground, staggered, from the right, against a shot; under the engine's own guard that one counts.
#[test]
fn a_blocked_blow_costs_fatigue_only() {
    let by = PersonStats { skill: 200.0, ..person() };
    let r = rules(by, PersonStats { shield: true, block: 300.0, ..person() }, 0.0);
    let blocked = |c: Contact, r: &ModernRules| share_of(4000, c, r, |o| o.guarded);
    assert!((blocked(chop(), &r) - 0.5).abs() < 0.03);
    let (a, d) = (fighter(A), fighter(D));
    let o = many(100, chop()).map(|c| r.resolve_contact(&c, &a, &d)).find(|o| o.guarded).expect("half of them");
    near(o.defender.health, 0.0);
    near(o.defender.stamina, -7.0);
    near(o.raw, 20.0);
    assert!(o.landed && !o.guard_break && o.damage.is_empty() && o.tier_hint.is_none());

    let state = |defender_state| Contact { defender_state, ..chop() };
    let none = [
        blocked(chop(), &rules(by, PersonStats { block: 300.0, ..person() }, 0.0)),
        blocked(state(DefenderState { down: true, ..DefenderState::default() }), &r),
        blocked(state(DefenderState { in_reaction: true, ..DefenderState::default() }), &r),
        blocked(Contact { direction: Vec3::X, ..chop() }, &r),
        blocked(Contact { shot: Some(ShotPower::new(20.0)), ..chop() }, &r),
    ];
    assert!(none.iter().all(|&share| share == 0.0), "{none:?}");
    assert!(blocked(Contact { direction: -Vec3::X, ..chop() }, &r) > 0.4, "from the left");
    assert!(blocked(state(DefenderState { swinging: true, ..DefenderState::default() }), &r) > 0.4, "in a swing of one's own");
    // The engine's guard: its absorb of 0.65 leaves 7 of 20.
    let raised = many(50, state(DefenderState { guarded: true, ..DefenderState::default() }));
    raised.for_each(|c| near(r.resolve_contact(&c, &a, &d).defender.health, -20.0 * (1.0 - crate::GUARD_ABSORB)));
}

/// 6: what moves forward counts as moving, a step back or aside as still.
#[test]
fn only_going_forward_loses_the_still_bonus() {
    let r = rules(person(), PersonStats { shield: true, block: 60.0, ..person() }, 0.0);
    let odds = |moving| share_of(4000, Contact { defender_state: DefenderState { moving, ..DefenderState::default() }, ..chop() }, &r, |o| o.guarded);
    assert!((odds(Vec2::Y) - 0.10).abs() < 0.03);
    assert!([Vec2::ZERO, Vec2::X, -Vec2::Y].iter().all(|&v| (odds(v) - 0.32).abs() < 0.03));
}

/// 7: skill 100, half drawn: 100 x (0.1 + 0.4 x 0.5) = 30 fatigue; of one that lies 3 health, x 1.5 from a person: 4.5. A biped
/// strikes the same way, 3 there.
#[test]
fn fists_tire_and_hurt_only_one_that_lies() {
    let p = ClassicParams::default();
    near(p.fist_damage(100.0, 0.5, false), 30.0);
    near(p.fist_damage(100.0, 0.5, true), 3.0);
    let fists = PersonStats { held: Held::Nothing, skill: 200.0, ..person() };
    let r = rules(fists, person(), 50.0);
    let o = deal(&r, &chop());
    near(o.defender.health, 0.0);
    near(o.defender.stamina, -15.0);
    near(o.raw, 0.0);
    assert!(o.landed && o.tier_hint.is_none());
    let down = Contact { defender_state: DefenderState { down: true, ..DefenderState::default() }, ..chop() };
    near(deal(&rules(fists, person(), 0.0), &down).defender.health, -4.5);
    near(deal(&rules(PersonStats { kind: Kind::Biped, ..fists }, person(), 0.0), &down).defender.health, -3.0);
}

/// 7: 15 stamina taken of 15 is the end, of 16 not.
#[test]
fn fists_that_take_the_last_fatigue_knock_down() {
    let r = rules(PersonStats { held: Held::Nothing, skill: 200.0, ..person() }, person(), 0.0);
    let (a, mut d) = (fighter(A), fighter(D));
    for (cur, want) in [(16.0, None), (15.0, Some(Tier::Knockdown)), (0.0, Some(Tier::Knockdown))] {
        d.vitals.stamina.cur = cur;
        assert_eq!(r.resolve_contact(&chop(), &a, &d).tier_hint, want, "{cur}");
    }
}

/// 8: 2 + 20 x 0.5 x 0.25 = 4.5 fatigue, 2.25 stamina; a shot none, bare hands 2; the move's start none. A jump and a dodge 5; a
/// second of sprinting half loaded 5 + 0.5 x 2 = 6. Endurance 50: 2.5 + 0.02 x 50 = 3.5 a second, half of it behind a guard.
#[test]
fn fatigue_is_spent_and_regained() {
    let half = PersonStats { encumbrance: 0.5, ..person() };
    let r = rules(half, person(), 0.0);
    let (a, hz) = (fighter(A), f32::from(u16::try_from(TICK_HZ).expect("small")));
    let swing = Paid::Swing { drawn: Some(0.5), luck: 0.0 };
    let cost = |r: &ModernRules, paid| r.cost(&a, paid, 40.0, 1.0).stamina;
    near(cost(&r, swing), -2.25);
    near(cost(&rules(PersonStats { held: Held::Nothing, ..half }, person(), 0.0), swing), -1.0);
    near(cost(&rules(PersonStats { held: Held::Launcher, ..half }, person(), 0.0), swing), 0.0);
    near(cost(&r, Paid::Start(ClassSet::of(&[ActionClass::Heavy]))), 0.0);
    near(cost(&r, Paid::Start(ClassSet::of(&[ActionClass::Dodge]))), -2.5);
    near(cost(&r, Paid::Start(ClassSet::of(&[ActionClass::Guard]))), -40.0);
    near(cost(&r, Paid::Jump), -2.5);
    near(cost(&r, Paid::Sprint) * hz, -3.0);
    near(r.regen(&a, RegenState::Open).stamina * hz, 1.75);
    near(r.regen(&a, RegenState::Guarding).stamina * hz, 0.875);
    assert_eq!(r.regen(&a, RegenState::Poise), StandardRules::default().regen(&a, RegenState::Poise));
}

/// 8: a spent fighter still strikes; the dodge asks as the engine does.
#[test]
fn no_attack_is_refused() {
    let (r, mut a) = (rules(person(), person(), 0.0), fighter(A));
    a.vitals.stamina.cur = 0.0;
    assert!([ActionClass::Light, ActionClass::Heavy, ActionClass::Offhand].iter().all(|&c| r.can_start(&a, c)));
    assert!(!r.can_start(&a, ActionClass::Dodge));
}

/// 9: Agility 40: from 20 damage on, the roll of 0 to 99 has to reach 40 x 0.5 + 50 = 70: 30 of 100. Agility 41: 70.5, from 71 on,
/// 29. Agility 100: 100, never.
#[test]
fn a_heavy_blow_may_knock_down() {
    let p = ClassicParams::default();
    near(p.knockdown_chance(20.0, 40.0), 0.30);
    near(p.knockdown_chance(19.9, 40.0), 0.0);
    near(p.knockdown_chance(50.0, 41.0), 0.29);
    near(p.knockdown_chance(500.0, 100.0), 0.0);
    near(p.knockdown_chance(0.0, 0.0), 0.0);
}

/// 9: the armour does not count (20 raw, 5 dealt), the hit chance does. Agility 40, sure to be hit: 30 percent. Skill 45: 75 - (8 +
/// 5) x 1.25 = 58.75, 59 percent of that: 0.177. Not on the ground.
#[test]
fn the_knockdown_counts_the_blow_before_armour_and_the_chance() {
    let light = PersonStats { agility: 40.0, ..person() };
    let falls = |skill, c| share_of(4000, c, &rules(PersonStats { skill, ..person() }, light, 180.0), |o| o.tier_hint == Some(Tier::Knockdown));
    assert!((falls(200.0, chop()) - 0.30).abs() < 0.03);
    assert!((falls(45.0, chop()) - 0.177).abs() < 0.03);
    near(falls(200.0, Contact { defender_state: DefenderState { down: true, ..DefenderState::default() }, ..chop() }), 0.0);
}

/// 10: at 100 the player takes 1 + 5 and deals 1 - 1 / 5; at -100 takes 1 - 1 / 5 and deals 1 + 5; at 50 takes 3.5, deals 0.9.
#[test]
fn the_difficulty_counts_for_a_player_only() {
    let p = ClassicParams::default();
    for (slider, takes, deals) in [(-100.0, 0.8, 6.0), (0.0, 1.0, 1.0), (50.0, 3.5, 0.9), (100.0, 6.0, 0.8)] {
        near(p.difficulty(slider, false, true), takes);
        near(p.difficulty(slider, true, false), deals);
        near(p.difficulty(slider, false, false), 1.0);
        near(p.difficulty(slider, true, true), 1.0);
    }
}

/// 10: 20 to the player at 100: 120, the weapon wears by 20 all the same; by the player 16; between two others 20.
#[test]
fn the_slider_scales_health_not_wear() {
    let (sure, player) = (PersonStats { skill: 200.0, ..person() }, true);
    let of = |by, to| {
        let mut r = rules(by, to, 0.0);
        r.difficulty = 100.0;
        assert!(r.own_difficulty() && !ModernRules::of(RuleSet::Modern).own_difficulty());
        deal(&r, &chop())
    };
    let taken = of(sure, PersonStats { player, ..person() });
    near(taken.defender.health, -120.0);
    near(taken.raw, 20.0);
    near(of(PersonStats { player, ..sure }, person()).defender.health, -16.0);
    near(of(sure, person()).defender.health, -20.0);
}

/// Nobody known: the fighters' own numbers, as the engine's rules have them.
#[test]
fn strangers_fight_by_the_standard_rules() {
    let r = ModernRules::of(RuleSet::Morrowind);
    let (a, d) = (fighter(A), fighter(D));
    let standard = StandardRules::default();
    let (ours, theirs) = (r.resolve_contact(&chop(), &a, &d), standard.resolve_contact(&chop(), &a, &d));
    near(ours.defender.health, theirs.defender.health);
    near(ours.defender.poise, theirs.defender.poise);
    assert!(ours.tier_hint.is_none() && !ours.guarded);
    let swing = Paid::Swing { drawn: None, luck: 0.0 };
    assert_eq!(r.cost(&a, swing, 7.0, 1.0), standard.cost(&a, swing, 7.0, 1.0));
    assert_eq!(r.regen(&a, RegenState::Open), standard.regen(&a, RegenState::Open));
}

/// Every peer draws the same; two shots of one pair, without luck, draw by where they hit.
#[test]
fn the_same_contact_ends_the_same_way() {
    let light = PersonStats { agility: 0.0, shield: true, ..person() };
    let (r, by, to) = (rules(person(), light, 0.0), fighter(A), fighter(D));
    for c in many(200, chop()) {
        assert_eq!(r.resolve_contact(&c, &by, &to), r.resolve_contact(&c, &by, &to));
    }
    let falls = |x: u16| {
        let point = Vec3::new(f32::from(x) * 0.01, 1.0, 0.0);
        let shot = Contact { shot: Some(ShotPower::new(20.0)), luck: 0.0, point, ..chop() };
        r.resolve_contact(&shot, &by, &to).tier_hint.is_some()
    };
    let fell = (0..400).filter(|&x| falls(x)).count();
    assert!((160..240).contains(&fell), "half of them: {fell}");
}

/// Every setting is asked for once by its own name, and what a content says counts.
#[test]
fn the_settings_come_from_the_records() {
    let asked = std::cell::RefCell::new(Vec::new());
    let p = ClassicParams::from_settings(|name, value| {
        asked.borrow_mut().push(name.to_owned());
        if name == "fCombatKODamageMult" { 3.0 } else { value }
    });
    assert_eq!(p, ClassicParams { down_mult: 3.0, ..ClassicParams::default() });
    let mut names = asked.into_inner();
    let all = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), all);
}

/// The same shot at one that stands and at one the sheet's knockdown has on the ground, through the whole combat step: 20,
/// then 20 x 1.5. Whether it may be struck at all is the flight's to say (`sf_combat_bevy`).
#[test]
fn a_shot_at_one_that_lies_takes_half_again_in_the_step() {
    use sf_action::{ActionOutput, ActionState, Tick};
    use sf_combat::{Body, CombatCtx, CombatOutput, FightState, Movesets, Shot, ShotContact, SocketTracks, Unit};
    let sheet = sf_combat::load(&crate::SWORD_1H, &crate::tests::first_candidates).expect("sword_1h compiles");
    let down = sheet.reactions.lookup(Tier::Knockdown, Side::Front).expect("the sheet has a knockdown");
    let light = sheet.rule_key("light1");
    let shot = Shot {
        by: fighter(A),
        player: false,
        credit: None,
        mov: light,
        hit: 0,
        row: sheet.moves.moves[&light].hits[0],
        strength: 1.0,
        power: ShotPower::new(20.0),
        feel: sheet.feel,
        ease: 0.0,
        note: None,
        token: None,
    };
    let shots = [ShotContact { shot, defender: D, point: Vec3::Y, direction: -Vec3::Z }];
    let mut movesets = Movesets::default();
    movesets.insert(sheet);
    let rules = rules(PersonStats { skill: 200.0, ..person() }, person(), 0.0);
    let lost = |mov: RuleKey, movesets: &Movesets| {
        let (mut who, mut fight, mut action, output) = (fighter(D), FightState::default(), ActionState::new(mov), ActionOutput::default());
        let mut unit = [Unit {
            fighter: &mut who,
            fight: &mut fight,
            action: &mut action,
            output: &output,
            body: Body::at(Vec3::ZERO, 0.0),
            lying: None,
            swing_pitch: None,
            player: false,
            assists: sf_combat::difficulty::Assists::default(),
            foe: None,
        }];
        let sockets = SocketTracks::default();
        let ctx = CombatCtx { tick: Tick(100), movesets, sockets: &sockets, difficulty: None, assist: sf_combat::difficulty::AssistTuning::default(), shots: &shots, lean: sf_combat::LeanRules::default(), trace: false };
        sf_combat::step(&ctx, &mut unit, &rules, &mut CombatOutput::default());
        100.0 - who.vitals.health.cur
    };
    near(lost(RuleKey::of("loco"), &movesets), 20.0);
    near(lost(down, &movesets), 30.0);
}
