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
