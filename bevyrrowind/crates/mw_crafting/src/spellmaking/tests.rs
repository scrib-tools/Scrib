//! Spellmaking's rules by hand-computed numbers (crafting-adapter.md "Tests"). Effects of base cost 10: magnitude 5 for
//! 20 seconds is 52.75 for a player's spell.

#![allow(clippy::float_cmp)]

use super::*;
use tes3::esp::{EffectId, EffectSchool, MagicEffect, MagicEffectData, MagicEffectFlags};

const FIRE: usize = EffectId::FireDamage as usize;
const FORTIFY: usize = EffectId::FortifyAttribute as usize;
const DRAIN_SKILL: usize = EffectId::DrainSkill as usize;
/// Its record does not allow spellmaking.
const SILENCE: usize = EffectId::Silence as usize;
/// Has no magnitude.
const WATER_WALKING: usize = EffectId::WaterWalking as usize;

fn world(base_cost: f32) -> MwEffects {
    let ids = [EffectId::FireDamage, EffectId::FortifyAttribute, EffectId::DrainSkill, EffectId::Silence, EffectId::WaterWalking];
    let record = |effect_id| {
        let flags = if effect_id == EffectId::Silence { 0 } else { flag::ALLOW_SPELLMAKING };
        let flags = MagicEffectFlags::from_bits_truncate(flags);
        MagicEffect { effect_id, data: MagicEffectData { school: EffectSchool::Restoration, base_cost, flags, ..Default::default() }, ..Default::default() }
    };
    MwEffects::from_records(&ids.map(record))
}

fn plain(effect: usize) -> EffectUse {
    EffectUse { effect, arg: EffectArg::None }
}

/// An entry of magnitude 5 for 20 seconds.
fn entry(effect: usize, range: EffectRange) -> Effect {
    Effect { range, duration: 20, min_magnitude: 5, max_magnitude: 5, ..plain(effect).entry().unwrap() }
}

fn spell(spell_type: SpellType, effects: &[usize]) -> Spell {
    let effects = effects.iter().map(|e| entry(*e, EffectRange::OnTouch)).collect();
    Spell { effects, data: SpellData { spell_type, ..Default::default() }, ..Default::default() }
}

fn name(index: usize) -> String {
    match index {
        FIRE => "the Ember",
        FORTIFY => "Oak",
        DRAIN_SKILL => "Clumsy Hands",
        _ => "Something",
    }
    .to_owned()
}

#[test]
fn known_effects_skip_powers_and_forbidden_effects() {
    let fx = world(10.0);
    let known = |spells: &[Spell]| known_effects(&fx, spells, name);
    let others = [SpellType::Ability, SpellType::Blight, SpellType::Disease, SpellType::Curse, SpellType::Power].map(|t| spell(t, &[FIRE]));
    assert!(known(&others).is_empty());
    // Silence is forbidden, Levitate (no record) unknown; Fire is in both and listed once; by name.
    let spells = [spell(SpellType::Spell, &[FIRE, SILENCE, FORTIFY]), spell(SpellType::Spell, &[FIRE, DRAIN_SKILL, EffectId::Levitate as usize])];
    assert_eq!(known(&spells), [DRAIN_SKILL, FORTIFY, FIRE]);
}

#[test]
fn a_player_spell_costs_by_its_own_method() {
    let (fx, g) = (world(10.0), MwEffectGmst::vanilla());
    assert_eq!(spell_cost(&fx, &g, &[]), 0.0);
    let one = [entry(FIRE, EffectRange::OnSelf)];
    assert_eq!(spell_cost(&fx, &g, &one), 52.75);
    assert_eq!(spell_record("Small Flame", &one, 52.75).data.cost, 52);
    assert_eq!(spell_cost(&fx, &g, &[entry(FIRE, EffectRange::OnTarget)]), 79.125);
    // Nothing is free: an effect that costs nothing counts as 1.
    assert_eq!(spell_cost(&world(0.0), &g, &[entry(FIRE, EffectRange::OnTouch), entry(FORTIFY, EffectRange::OnTouch)]), 2.0);
}

#[test]
fn target_multiplies_the_running_total() {
    let (fx, g) = (world(10.0), MwEffectGmst::vanilla());
    let (on_self, target) = (entry(FORTIFY, EffectRange::OnSelf), entry(FIRE, EffectRange::OnTarget));
    let last = spell_cost(&fx, &g, &[on_self.clone(), target.clone()]);
    assert_eq!(last, 105.5 * 1.5);
    assert_eq!(spell_record("x", &[], last).data.cost, 158);
    // The other way round only the first is multiplied.
    assert_eq!(spell_cost(&fx, &g, &[target, on_self]), 79.125 + 52.75);
}

#[test]
fn the_price_is_cut_and_never_nothing() {
    let g = MwGmst::vanilla();
    assert_eq!(price_base(&g, 52.75), 369); // 369.25
    assert_eq!(price_base(&g, 0.0), 1);
}

#[test]
fn refusals_come_in_order() {
    let draft = [entry(FIRE, EffectRange::OnTouch)];
    assert_eq!(refusal(&[], "", 0.0, 1, 0), Some(Refusal::NoEffects));
    assert_eq!(refusal(&draft, " ", 0.0, 1, 0), Some(Refusal::NoName));
    assert_eq!(refusal(&draft, "Small Flame", 0.9, 1, 0), Some(Refusal::NoCost));
    assert_eq!(refusal(&draft, "Small Flame", 1.0, 11, 10), Some(Refusal::TooLittleGold));
    assert_eq!(refusal(&draft, "Small Flame", 1.0, 10, 10), None);
}

#[test]
fn the_ninth_effect_is_refused() {
    let fx = world(10.0);
    let mut draft = Vec::new();
    for i in 0..8 {
        assert_eq!(add_effect(&fx, &mut draft, EffectUse { effect: FORTIFY, arg: EffectArg::Attribute(i) }), Ok(draft.len() - 1));
    }
    assert_eq!(add_effect(&fx, &mut draft, plain(FIRE)), Err(AddRefusal::Full));
    assert_eq!(draft.len(), 8);
}

#[test]
fn only_an_effect_with_a_skill_or_attribute_comes_twice() {
    let fx = world(10.0);
    let mut draft = Vec::new();
    let mut add = |effect, arg| add_effect(&fx, &mut draft, EffectUse { effect, arg });
    assert_eq!(add(FIRE, EffectArg::None), Ok(0));
    assert_eq!(add(FIRE, EffectArg::None), Err(AddRefusal::Twice));
    assert_eq!(add(DRAIN_SKILL, EffectArg::Skill(1)), Ok(1));
    assert_eq!(add(DRAIN_SKILL, EffectArg::Skill(2)), Ok(2));
    assert_eq!(add(DRAIN_SKILL, EffectArg::Skill(2)), Ok(3));
    // What it works on is asked for first, and must be of its kind.
    for wrong in [EffectArg::None, EffectArg::Attribute(1), EffectArg::Skill(99)] {
        assert_eq!(add(DRAIN_SKILL, wrong), Err(AddRefusal::NotOffered));
    }
    assert_eq!(add(FIRE, EffectArg::Skill(1)), Err(AddRefusal::NotOffered));
    assert_eq!(add(SILENCE, EffectArg::None), Err(AddRefusal::NotOffered));
}

#[test]
fn a_new_entry_is_the_smallest_there_is() {
    let fx = world(10.0);
    let mut draft = Vec::new();
    add_effect(&fx, &mut draft, plain(FIRE)).unwrap();
    let first = first_range(fx.info(FIRE).unwrap()).unwrap();
    assert_eq!(draft, [Effect { range: first, duration: 1, min_magnitude: 1, max_magnitude: 1, ..plain(FIRE).entry().unwrap() }]);
}

#[test]
fn a_change_stays_within_the_limits() {
    let fx = world(10.0);
    let info = fx.info(FIRE).unwrap();
    let mut e = entry(FIRE, EffectRange::OnTarget);
    let mut set = |c| {
        change(info, &mut e, c);
        (e.min_magnitude, e.max_magnitude, e.duration, e.area)
    };
    assert_eq!(set(Change::Lowest(30)), (30, 30, 20, 0));
    assert_eq!(set(Change::Highest(500)), (30, 100, 20, 0));
    assert_eq!(set(Change::Highest(3)), (30, 30, 20, 0));
    assert_eq!(set(Change::Lowest(0)), (1, 30, 20, 0));
    assert_eq!(set(Change::Duration(9999)), (1, 30, 1440, 0));
    assert_eq!(set(Change::Duration(0)), (1, 30, 1, 0));
    assert_eq!(set(Change::Area(51)), (1, 30, 1, 50));
}

#[test]
fn on_self_there_is_no_area() {
    let fx = world(10.0);
    let info = fx.info(FORTIFY).unwrap();
    let mut e = Effect { area: 10, ..entry(FORTIFY, EffectRange::OnTouch) };
    assert!(asked(info, e.range).area);
    change(info, &mut e, Change::Range(EffectRange::OnSelf));
    change(info, &mut e, Change::Area(10));
    assert_eq!((e.range, e.area), (EffectRange::OnSelf, 0));
    assert!(!asked(info, e.range).area);
}

#[test]
fn an_effect_is_asked_only_for_what_it_has() {
    let fx = world(10.0);
    let info = fx.info(WATER_WALKING).unwrap();
    assert_eq!(asked(info, EffectRange::OnTouch), Asked { magnitude: false, duration: true, area: true });
    let mut e = entry(WATER_WALKING, EffectRange::OnTouch);
    change(info, &mut e, Change::Lowest(50));
    assert_eq!(e.min_magnitude, 5);
}

#[test]
fn the_range_goes_round_the_ones_allowed() {
    let info = |flags| MwEffectInfo { flags, ..world(10.0).info(FIRE).unwrap().clone() };
    let all = info(flag::CAST_SELF | flag::CAST_TOUCH | flag::CAST_TARGET);
    assert_eq!(next_range(&all, EffectRange::OnTarget, 1), EffectRange::OnSelf);
    assert_eq!(next_range(&all, EffectRange::OnSelf, -1), EffectRange::OnTarget);
    let two = info(flag::CAST_SELF | flag::CAST_TARGET);
    assert_eq!(next_range(&two, EffectRange::OnSelf, 1), EffectRange::OnTarget);
    let one = info(flag::CAST_SELF);
    assert_eq!(next_range(&one, EffectRange::OnSelf, 1), EffectRange::OnSelf);
    assert_eq!(first_range(&info(0)), None);
}
