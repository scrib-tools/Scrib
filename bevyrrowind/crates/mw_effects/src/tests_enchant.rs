//! ENCH mapping against hand-computed `OpenMW` values.

#![allow(clippy::float_cmp)]

use sf_effects::SourceClass;
use tes3::esp::{EffectId2, EffectRange, EnchantType, Enchanting, EnchantingData, EnchantingFlags};

use crate::tests::{effects, entry};
use crate::*;

#[test]
fn the_four_types_map_with_cost_and_charge() {
    let fx = effects();
    // Fire: 0.5·30 · 0.1·5 · 5 = 37.5, + 0.05·10·5 = 40, ×0.5 = 20, ×1.5 at target = 30; a magnitude of 0 costs 0.
    let list = vec![
        entry(EffectId2::FireDamage, EffectRange::OnTarget, (10, 20), 5, 10),
        entry(EffectId2::RestoreHealth, EffectRange::OnSelf, (0, 0), 10, 0),
    ];
    let map = |enchant_type, flags| {
        let data = EnchantingData { enchant_type, cost: 3, max_charge: 40, flags };
        let e = Enchanting { id: "E".into(), effects: list.clone(), data, ..Enchanting::default() };
        map_enchantment(&fx, &MwEffectGmst::vanilla(), &EnchantGmst::vanilla(), &e).0
    };
    for (kind, trigger, class, charge, entries) in [
        (EnchantType::CastOnce, EnchantTrigger::Once, SourceClass::ItemCast, 30.0, 2),
        (EnchantType::CastOnStrike, EnchantTrigger::OnStrike, SourceClass::ItemCast, 300.0, 2),
        (EnchantType::CastWhenUsed, EnchantTrigger::OnUse, SourceClass::ItemCast, 150.0, 2),
        (EnchantType::ConstantEffect, EnchantTrigger::Constant, SourceClass::ItemConstant, 300.0, 1),
    ] {
        let e = map(kind, EnchantingFlags::AUTO_CALCULATE);
        assert_eq!((e.trigger, e.source.class, e.source.cost, e.max_charge), (trigger, class, Some(30.0), charge));
        assert_eq!(e.source.effects.len(), entries, "a constant effect keeps its self entries only");
        let e = map(kind, EnchantingFlags::empty());
        assert_eq!((e.source.cost, e.max_charge), (Some(3.0), 40.0));
    }
}

#[test]
fn a_use_costs_less_with_the_enchant_skill_never_below_one() {
    for (cost, skill, want) in [(20.0, 10.0, 20.0), (20.0, 5.0, 21.0), (20.0, 60.0, 10.0), (3.0, 40.0, 2.0), (20.0, 110.0, 1.0), (0.0, 10.0, 1.0)] {
        assert_eq!(cast_charge(cost, skill), want, "{cost} at {skill}");
    }
}

/// crafting-adapter.md "Recharge": the chance, the share of the soul, and the limits of luck and intelligence.
#[test]
fn a_soul_gives_back_the_share_the_draw_took_of_the_chance() {
    let at = RechargeIn { enchant: 40.0, intelligence: 50.0, luck: 50.0, fatigue_term: 1.0, soul: 110, roll: 10 };
    // `fails`: the first draw that is not under the chance.
    let is = |input: RechargeIn, chance: f32, fails: u32| {
        let got = recharged(&input).expect("under the chance");
        assert!((got - 1100.0 / chance).abs() < 1e-3, "{got} at {chance}");
        assert_eq!(recharged(&RechargeIn { roll: fails, ..input }), None, "{chance}");
        assert!(recharged(&RechargeIn { roll: fails - 1, ..input }).is_some(), "{chance}");
    };
    is(at, 55.0, 55);
    is(RechargeIn { luck: 100.0, ..at }, 60.0, 60);
    is(RechargeIn { luck: 120.0, ..at }, 51.0, 51);
    is(RechargeIn { luck: 5.0, ..at }, 51.0, 51);
    is(RechargeIn { intelligence: 200.0, ..at }, 65.0, 65);
    is(RechargeIn { intelligence: 0.0, ..at }, 46.0, 46);
    is(RechargeIn { fatigue_term: 0.5, ..at }, 27.5, 28);
    assert_eq!(recharged(&RechargeIn { fatigue_term: 0.0, roll: 0, ..at }), None);
}
