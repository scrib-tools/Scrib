//! Eating an ingredient (`map_ingredient`, `ingredient_chance`): every branch of `rollIngredientEffect` with fixed
//! rolls, exact numbers. The chance is 80 unless a test says otherwise (alchemy 50, intelligence 100, luck 100).

#![allow(clippy::float_cmp)]

use sf_effects::{Range, SourceClass};
use tes3::esp::{AttributeId, EffectId, EffectSchool, Ingredient, IngredientData, MagicEffect, MagicEffectData, MagicEffectFlags, SkillId};

use crate::*;

/// A world knowing `effect` (its no-duration and no-magnitude flags are `OpenMW`'s hardcoded ones, not the record's).
fn world_of(effect: EffectId, base_cost: f32) -> MwEffects {
    let record = MagicEffect {
        effect_id: effect,
        data: MagicEffectData { school: EffectSchool::Destruction, base_cost, flags: MagicEffectFlags::empty(), ..Default::default() },
        ..Default::default()
    };
    MwEffects::from_records(&[record])
}

fn world(base_cost: f32) -> MwEffects {
    world_of(EffectId::FireDamage, base_cost)
}

fn ingredient(first: EffectId) -> Ingredient {
    let data = IngredientData { effects: [first, EffectId::None, EffectId::None, EffectId::None], skills: [SkillId::None; 4], attributes: [AttributeId::None; 4], ..Default::default() };
    Ingredient { id: "ingred_test".to_owned(), data, ..Default::default() }
}

fn landed(u: IngredientUse) -> (f32, (f32, f32)) {
    let IngredientUse::Effect(source, notes) = u else { panic!("no effect: {u:?}") };
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!((source.class, source.effects.len(), source.id.as_str()), (SourceClass::Consumable, 1, "ingred_test"));
    let e = &source.effects[0];
    assert_eq!((e.range, e.area, e.arg.is_none()), (Range::OnSelf, 0.0, true));
    (e.duration, e.magnitude)
}

#[test]
fn the_chance_is_alchemy_plus_a_fifth_of_intelligence_and_a_tenth_of_luck_times_the_fatigue_term() {
    assert_eq!(ingredient_chance(50.0, 100.0, 100.0, 1.0), 80.0);
    assert_eq!(ingredient_chance(40.0, 50.0, 50.0, 0.5), 27.5);
    assert_eq!(ingredient_chance(0.0, 0.0, 0.0, 1.25), 0.0);
}

#[test]
fn a_roll_within_the_chance_lands_the_first_effect_with_duration_and_magnitude_from_the_roll() {
    let (fx, ingr) = (world(5.0), ingredient(EffectId::FireDamage));
    // y = roll / 80 * 20: 10, so 10 s; magnitude floor(0.05 * 10 / 0.5) = 1.
    assert_eq!(landed(map_ingredient(&fx, &ingr, 80.0, 40)), (10.0, (1.0, 1.0)));
    // The roll equal to the chance still lands: y = 20, magnitude 2.
    assert_eq!(landed(map_ingredient(&fx, &ingr, 80.0, 80)), (20.0, (2.0, 2.0)));
    // Roll 0: no duration, magnitude at least 1.
    assert_eq!(landed(map_ingredient(&fx, &ingr, 80.0, 0)), (0.0, (1.0, 1.0)));
    // A chance over 100 divides by 100: y = 99 / 100 * 50 = 49.5, cost 1: duration 49, magnitude floor(24.75).
    assert_eq!(landed(map_ingredient(&world(1.0), &ingr, 200.0, 99)), (49.0, (24.0, 24.0)));
}

#[test]
fn a_roll_above_the_chance_has_no_effect_and_is_still_used_up() {
    let (fx, ingr) = (world(5.0), ingredient(EffectId::FireDamage));
    assert_eq!(map_ingredient(&fx, &ingr, 80.0, 81), IngredientUse::Fizzled);
    assert_eq!(map_ingredient(&fx, &ingr, 0.0, 1), IngredientUse::Fizzled);
    // Chance 0 and roll 0 (the source divides 0 by 0): lands, y = 0.
    assert_eq!(landed(map_ingredient(&fx, &ingr, 0.0, 0)), (0.0, (1.0, 1.0)));
}

#[test]
fn no_duration_lasts_one_and_takes_its_magnitude_from_the_whole_roll_and_no_magnitude_is_one() {
    // Dispel is NoDuration: y = 20, duration 1, magnitude floor(20 / 0.5) = 40.
    let dispel = ingredient(EffectId::Dispel);
    assert_eq!(landed(map_ingredient(&world_of(EffectId::Dispel, 5.0), &dispel, 80.0, 80)), (1.0, (40.0, 40.0)));
    // Water Walking is NoMagnitude: 1, the duration from y as usual.
    let walking = ingredient(EffectId::WaterWalking);
    assert_eq!(landed(map_ingredient(&world_of(EffectId::WaterWalking, 5.0), &walking, 80.0, 80)), (20.0, (1.0, 1.0)));
    // Cure Common Disease is both.
    let cure = ingredient(EffectId::CureCommonDisease);
    assert_eq!(landed(map_ingredient(&world_of(EffectId::CureCommonDisease, 5.0), &cure, 80.0, 80)), (1.0, (1.0, 1.0)));
}

#[test]
fn a_missing_first_effect_does_nothing_and_an_effect_without_a_record_is_refused() {
    let fx = world(5.0);
    assert_eq!(map_ingredient(&fx, &ingredient(EffectId::None), 80.0, 0), IngredientUse::NoEffect);
    // Only the first effect counts: a second one does not stand in.
    let mut second = ingredient(EffectId::None);
    second.data.effects[1] = EffectId::FireDamage;
    assert_eq!(map_ingredient(&fx, &second, 80.0, 0), IngredientUse::NoEffect);
    let unknown = ingredient(EffectId::Charm);
    assert_eq!(map_ingredient(&fx, &unknown, 80.0, 0), IngredientUse::Unknown(EffectId::Charm as i32));
}
