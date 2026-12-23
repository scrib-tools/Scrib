//! Alchemy's rules by hand-computed numbers (crafting-adapter.md "Tests"). The standard brewer: Alchemy 50,
//! Intelligence 40, Luck 50, a mortar of quality 1; effects of base cost 10.

#![allow(clippy::float_cmp)]

use super::*;
use tes3::esp::{AttributeId, EffectId, EffectSchool, IngredientData, MagicEffect, MagicEffectData, MagicEffectFlags, SkillId};

/// Restore Health and Fortify Attribute (wanted, both numbers), Fire Damage (harmful, both), Dispel (wanted, no
/// duration), Water Walking (wanted, no magnitude), Drain Skill (harmful, takes a skill), Damage Health.
const KNOWN: [EffectId; 7] =
    [EffectId::RestoreHealth, EffectId::FortifyAttribute, EffectId::FireDamage, EffectId::Dispel, EffectId::WaterWalking, EffectId::DrainSkill, EffectId::DamageHealth];

fn world(base_cost: f32) -> MwEffects {
    let record = |effect_id| MagicEffect {
        effect_id,
        data: MagicEffectData { school: EffectSchool::Restoration, base_cost, flags: MagicEffectFlags::empty(), ..Default::default() },
        ..Default::default()
    };
    MwEffects::from_records(&KNOWN.map(record))
}

fn ingredient(id: &str, effects: &[EffectId]) -> Ingredient {
    let mut data = IngredientData { effects: [EffectId::None; 4], skills: [SkillId::None; 4], attributes: [AttributeId::None; 4], ..Default::default() };
    data.effects[..effects.len()].copy_from_slice(effects);
    Ingredient { id: id.to_owned(), data, ..Default::default() }
}

fn plain(effect: EffectId) -> EffectUse {
    EffectUse { effect: effect as usize, arg: EffectArg::None }
}

fn standard() -> f32 {
    factor(50.0, 40.0, 50.0)
}

/// Magnitude and duration of a potion with the one `effect`, made by the standard brewer.
fn numbers(effect: EffectId, tools: Tools) -> (u32, u32) {
    let (fx, gmst) = (world(10.0), MwGmst::vanilla());
    let out = potion(&PotionIn { factor: standard(), tools: Tools { mortar: Some(1.0), ..tools }, shared: &[plain(effect)], fx: &fx, gmst: &gmst });
    (out.effects[0].magnitude, out.effects[0].duration)
}

#[test]
fn shared_effects_keep_slot_order() {
    use EffectId::{Dispel, FireDamage, RestoreHealth, WaterWalking};
    let fx = world(10.0);
    let (a, b, c) = (ingredient("a", &[FireDamage, Dispel, WaterWalking]), ingredient("b", &[WaterWalking, RestoreHealth]), ingredient("c", &[RestoreHealth, Dispel, WaterWalking]));
    let shared = |list: &[&Ingredient]| shared_effects(&fx, list).iter().map(|k| k.effect).collect::<Vec<_>>();
    // a with b, a with c, then b with c; Water Walking is in all three and listed once.
    assert_eq!(shared(&[&a, &b, &c]), [WaterWalking as usize, Dispel as usize, RestoreHealth as usize]);
    assert_eq!(shared(&[&c, &b, &a]), [RestoreHealth as usize, WaterWalking as usize, Dispel as usize]);
    assert!(shared(&[&a]).is_empty() && shared(&[]).is_empty());
}

#[test]
fn what_an_effect_works_on_is_part_of_it() {
    let fx = world(10.0);
    let fortify = |id: &str, attribute, skill| {
        let mut i = ingredient(id, &[EffectId::FortifyAttribute]);
        (i.data.attributes[0], i.data.skills[0]) = (attribute, skill);
        i
    };
    let strength = fortify("a", AttributeId::Strength, SkillId::None);
    assert!(shared_effects(&fx, &[&strength, &fortify("b", AttributeId::Luck, SkillId::None)]).is_empty());
    // A skill on an effect that takes none is broken data and does not count.
    let same = shared_effects(&fx, &[&strength, &fortify("c", AttributeId::Strength, SkillId::Block)]);
    assert_eq!(same, [EffectUse { effect: EffectId::FortifyAttribute as usize, arg: EffectArg::Attribute(AttributeId::Strength as i8) }]);
    // An effect the content has no record of is nothing to share.
    let unknown = [ingredient("d", &[EffectId::Paralyze]), ingredient("e", &[EffectId::Paralyze])];
    assert!(shared_effects(&fx, &[&unknown[0], &unknown[1]]).is_empty());
}

#[test]
fn the_same_ingredient_twice_is_rejected() {
    assert!(fits([], "a") && fits(["a", "b", "c"], "d"));
    assert!(!fits(["a", "b"], "B"));
    assert!(!fits(["a", "b", "c", "d"], "e"), "four slots");
}

#[test]
fn potion_numbers_match_the_table() {
    let (fx, gmst) = (world(10.0), MwGmst::vanilla());
    assert_eq!(standard(), 59.0);
    let shared = [plain(EffectId::RestoreHealth), plain(EffectId::Dispel), plain(EffectId::WaterWalking)];
    let input = PotionIn { factor: 59.0, tools: Tools { mortar: Some(1.0), ..Tools::default() }, shared: &shared, fx: &fx, gmst: &gmst };
    let out = potion(&input);
    // x = 59 * 1 * 0.5 = 29.5; magnitude 29.5 / 1.5 / 10 = 1.97, duration 29.5 / 0.5 / 10 = 5.9; value 29.5 * 2.
    assert_eq!(out.effects.iter().map(|e| (e.magnitude, e.duration)).collect::<Vec<_>>(), [(2, 6), (2, 1), (1, 6)]);
    assert_eq!(out.value, 59);
    // A better mortar makes all of it stronger, a retort only the effects.
    let good = potion(&PotionIn { tools: Tools { mortar: Some(2.0), retort: Some(1.0), ..Tools::default() }, ..input });
    assert_eq!((good.effects[0].magnitude, good.effects[0].duration, good.value), (5, 13, 118));
    // Too weak for an effect: it is left out, the others keep their place for `revealed`.
    let weak = potion(&PotionIn { factor: 7.0, ..input });
    assert_eq!(weak.effects.iter().map(|e| (e.key, e.index, e.duration)).collect::<Vec<_>>(), [(shared[2], 2, 1)]);
    assert_eq!(potion(&PotionIn { tools: Tools::default(), ..input }), PotionOut::default(), "no mortar");
    let free = world(0.0);
    assert!(potion(&PotionIn { fx: &free, ..input }).effects.is_empty(), "no base cost, no effect");
}

/// Every cell of the tool table. Without tools 1.967 and 5.9.
#[test]
fn each_tool_setup() {
    use EffectId::{Dispel, FireDamage, RestoreHealth, WaterWalking};
    let (retort, alembic, calcinator) = (Some(1.0), Some(1.0), Some(0.5));
    // Tool and calcinator: + (2 + 0.5); / (2 + 1.5); one number missing: + (2/3 * 1.5 + 0.5).
    let both = Tools { retort, alembic, calcinator, mortar: None };
    assert_eq!(numbers(RestoreHealth, both), (4, 8));
    assert_eq!(numbers(FireDamage, both), (1, 2));
    assert_eq!((numbers(Dispel, both), numbers(WaterWalking, both)), ((3, 1), (1, 7)));
    // The tool alone: + 1; / (1 + 1); + 1.5.
    let tool = Tools { calcinator: None, ..both };
    assert_eq!(numbers(RestoreHealth, tool), (3, 7));
    assert_eq!(numbers(FireDamage, tool), (1, 3));
    assert_eq!((numbers(Dispel, tool), numbers(WaterWalking, tool)), ((3, 1), (1, 7)));
    // The calcinator alone adds to harmful effects too: + 0.5 (2.47, 6.4); one missing: + 1.
    let calcinator = Tools { calcinator, ..Tools::default() };
    assert_eq!((numbers(RestoreHealth, calcinator), numbers(FireDamage, calcinator)), ((2, 6), (2, 6)));
    assert_eq!((numbers(Dispel, calcinator), numbers(WaterWalking, calcinator)), ((3, 1), (1, 7)));
    // The wrong tool does nothing.
    assert_eq!(numbers(RestoreHealth, Tools { alembic, ..Tools::default() }), (2, 6));
    assert_eq!(numbers(FireDamage, Tools { retort, ..Tools::default() }), (2, 6));
}

#[test]
fn the_best_tool_of_each_kind_is_taken() {
    let mut tools = Tools::default();
    for (kind, quality) in [(ApparatusType::MortarAndPestle, 0.5), (ApparatusType::MortarAndPestle, 1.2), (ApparatusType::MortarAndPestle, 1.0), (ApparatusType::Retort, 0.5)] {
        tools.offer(kind, quality);
    }
    assert_eq!(tools, Tools { mortar: Some(1.2), retort: Some(0.5), ..Tools::default() });
}

#[test]
fn a_roll_over_the_factor_fails() {
    let effect = PotionEffect { key: plain(EffectId::RestoreHealth), magnitude: 2, duration: 6, index: 0 };
    let out = PotionOut { effects: vec![effect], value: 59 };
    assert_eq!([59, 60].map(|roll| brew_one(59.0, &out, roll)), [true, false]);
    assert!(brew_one(120.0, &out, 99));
    assert_eq!([10, 90, 10].into_iter().filter(|&roll| brew_one(59.0, &out, roll)).count(), 2);
    assert!(!brew_one(120.0, &PotionOut::default(), 0), "a potion without effects never succeeds");
    // Rolls 0 to 59 are 60 of 100.
    assert_eq!([59.0, 59.5, 0.0, 98.0, 99.0, 500.0].map(|f| chance(f, &out)), [60, 60, 1, 99, 100, 100]);
    assert_eq!(chance(59.0, &PotionOut::default()), 0);
    assert_eq!((most([3, 7]), most([])), (3, 0));
}

#[test]
fn effects_show_by_skill() {
    let shown = |skill: f32| (0..9).take_while(|&i| revealed(i, skill, 15.0)).count();
    assert_eq!([14.0, 15.0, 29.0, 30.0, 59.0, 60.0, 100.0].map(shown), [0, 2, 2, 4, 6, 8, 8]);
}

#[test]
fn weight_is_the_mean() {
    let of = |weight| {
        let mut i = ingredient("a", &[]);
        i.data.weight = weight;
        i
    };
    let (a, b) = (of(0.1), of(0.5));
    let key = EffectUse { effect: EffectId::DrainSkill as usize, arg: EffectArg::Skill(SkillId::Alchemy as i8) };
    let out = PotionOut { effects: vec![PotionEffect { key, magnitude: 2, duration: 6, index: 0 }], value: 59 };
    let looks = [1, 2, 3].map(|n| Look { mesh: format!("{n}.nif"), icon: format!("{n}.dds") });
    let made = potion_record("Tonic", &[&a, &b], &out, &looks);
    assert_eq!((made.id.as_str(), made.name.as_str(), made.data.weight, made.data.value), ("", "Tonic", 0.3, 59));
    let effect = Effect { magic_effect: EffectId2::DrainSkill, skill: SkillId2::Alchemy, attribute: AttributeId2::None, range: EffectRange::OnSelf, area: 0, duration: 6, min_magnitude: 2, max_magnitude: 2 };
    assert_eq!(made.effects, [effect]);
    // The same brew looks the same; names spread over the looks.
    assert_eq!(potion_record("Tonic", &[&a, &b], &out, &looks), made);
    let seen: std::collections::BTreeSet<_> = (0..20).map(|n| potion_record(&format!("Tonic {n}"), &[&a, &b], &out, &looks).mesh).collect();
    assert_eq!(seen.len(), 3);
    assert_eq!(potion_record("Tonic", &[&a, &b], &out, &[]).mesh, "", "no looks, no model");
}
