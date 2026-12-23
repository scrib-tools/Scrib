//! ENCH records as effect sources (effects-adapter.md "Records -> `SourceDef`", slice A6): all four types mapped with
//! their cost and charge, what a use costs and how fast charge comes back, and which enchantment an item carries. The host
//! runs constant ones (`mw_rpg_bevy::worn`) and those cast by hand (`mw_rpg_bevy::cast::items`) or by a blow (`mw_rpg_bevy::cast::strikes`).
//!
//! Ported from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`: `apps/openmw/mwmechanics/spellutil.cpp`
//! (`calcEffectCost` 42-79 and `getTotalCost` 23-39 with `EffectCostMethod::GameEnchantment`: as a spell's, but a
//! magnitude of 0 stays 0; `getEffectiveEnchantmentCastCost` 107-116: the record's cost, or the total with `Autocalc`;
//! `getEnchantmentCharge` 118-150; `getEffectiveEnchantmentCastCost` 96-105: [`cast_charge`]),
//! `apps/openmw/mwmechanics/recharge.cpp` `rechargeItem` 23-37 ([`recharge_per_second`]) and 39-108 ([`recharged`]), and `apps/openmw/mwmechanics/activespells.cpp` (`addEffects` 49-55: a constant
//! effect takes its self entries only).

use std::collections::BTreeMap;

use sf_effects::{Range, SourceClass};
use sf_records::{RecordDb, RecordId};
use tes3::esp::{Armor, Book, Clothing, EffectRange, EnchantType, Enchanting, EnchantingFlags, GameSetting, GameSettingValue, Weapon};

use crate::mgef::MwEffects;
use crate::source::{EffectCostMethod, MapNote, MwEffectGmst, MwSource, SourceFlags, effect_cost_by, info_of, map_effects};

/// When an enchantment acts (`ESM::Enchantment::Type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnchantTrigger {
    /// Cast once, and the item is used up (scrolls).
    Once,
    /// On a landed blow of the weapon.
    OnStrike,
    /// Cast by its bearer.
    OnUse,
    /// While the item is worn.
    Constant,
}

/// One ENCH record.
#[derive(Clone, Debug, PartialEq)]
pub struct MwEnchantment {
    /// The effects. `class`: `ItemConstant` or `ItemCast`; `cost`: charge per cast before the Enchant skill.
    pub source: MwSource,
    /// When it acts.
    pub trigger: EnchantTrigger,
    /// The full charge of an item that carries it.
    pub max_charge: f32,
}

/// The GMSTs an autocalculated charge reads: full charge = cost times this, by type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnchantGmst {
    /// `iMagicItemChargeOnce`.
    pub once: i32,
    /// `iMagicItemChargeStrike`.
    pub strike: i32,
    /// `iMagicItemChargeUse`.
    pub on_use: i32,
    /// `iMagicItemChargeConst`.
    pub constant: i32,
}

impl EnchantGmst {
    /// The defaults of `OpenMW` `ca5e2576` `apps/opencs/model/world/defaultgmsts.cpp` 1951-1954.
    #[must_use]
    pub fn vanilla() -> Self {
        Self { once: 1, strike: 10, on_use: 5, constant: 10 }
    }

    /// The values of `db`, and the names that fell back to vanilla.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> (Self, Vec<String>) {
        let mut g = Self::vanilla();
        let mut missing = Vec::new();
        for (name, slot) in [
            ("iMagicItemChargeOnce", &mut g.once),
            ("iMagicItemChargeStrike", &mut g.strike),
            ("iMagicItemChargeUse", &mut g.on_use),
            ("iMagicItemChargeConst", &mut g.constant),
        ] {
            match db.get::<GameSetting>(&RecordId::new(name)).map(|s| &s.value) {
                Some(GameSettingValue::Integer(v)) => *slot = *v,
                _ => missing.push(name.to_owned()),
            }
        }
        (g, missing)
    }

    fn of(&self, trigger: EnchantTrigger) -> i32 {
        match trigger {
            EnchantTrigger::Once => self.once,
            EnchantTrigger::OnStrike => self.strike,
            EnchantTrigger::OnUse => self.on_use,
            EnchantTrigger::Constant => self.constant,
        }
    }
}

/// An ENCH record as a source with its trigger, cost and full charge (module docs).
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "ESM costs and charges are far below 2^24")]
pub fn map_enchantment(fx: &MwEffects, g: &MwEffectGmst, charge: &EnchantGmst, ench: &Enchanting) -> (MwEnchantment, Vec<MapNote>) {
    let trigger = match ench.data.enchant_type {
        EnchantType::CastOnce => EnchantTrigger::Once,
        EnchantType::CastOnStrike => EnchantTrigger::OnStrike,
        EnchantType::CastWhenUsed => EnchantTrigger::OnUse,
        EnchantType::ConstantEffect => EnchantTrigger::Constant,
    };
    let auto_cost = ench.data.flags.contains(EnchantingFlags::AUTO_CALCULATE);
    let (cost, max_charge) = if auto_cost {
        let total: f32 = ench
            .effects
            .iter()
            .filter_map(|e| Some((info_of(fx, e).ok()?, e)))
            .map(|(info, e)| effect_cost_by(EffectCostMethod::GameEnchantment, info, e, g).max(0.0) * if e.range == EffectRange::OnTarget { 1.5 } else { 1.0 })
            .sum();
        (total, total.round() * charge.of(trigger) as f32)
    } else {
        (ench.data.cost as f32, ench.data.max_charge as f32)
    };
    let mut notes = Vec::new();
    let mut effects = map_effects(fx, &ench.effects, false, &mut notes);
    let class = if trigger == EnchantTrigger::Constant {
        effects.retain(|e| e.range == Range::OnSelf);
        SourceClass::ItemConstant
    } else {
        SourceClass::ItemCast
    };
    let source = MwSource {
        id: RecordId::new(&ench.id),
        class,
        recharge: None,
        affliction: None,
        effects,
        cost: Some(cost),
        flags: SourceFlags { auto_cost, ..SourceFlags::default() },
    };
    (MwEnchantment { source, trigger, max_charge }, notes)
}

/// Every ENCH record of `db` by id, and what the mapping changed. A table of its own, not rows of the `SourceTable`: an
/// enchantment may share its id with a spell. A source is named by the key: a record made in play has an empty `id` field.
#[must_use]
pub fn enchantments(fx: &MwEffects, g: &MwEffectGmst, charge: &EnchantGmst, db: &RecordDb) -> (BTreeMap<RecordId, MwEnchantment>, Vec<MapNote>) {
    let mut all = Vec::new();
    let table = db
        .iter::<Enchanting>()
        .map(|(id, e)| {
            let (mut mapped, notes) = map_enchantment(fx, g, charge, e);
            mapped.source.id = id.clone();
            all.extend(notes);
            (id.clone(), mapped)
        })
        .collect();
    (table, all)
}

/// The enchantment the item record `item` carries (weapon, armour, clothing, book or scroll); `None`: plain, or no such item.
#[must_use]
pub fn item_enchantment(db: &RecordDb, item: &RecordId) -> Option<RecordId> {
    let id = (db.get::<Weapon>(item).map(|i| &i.enchanting))
        .or_else(|| db.get::<Armor>(item).map(|i| &i.enchanting))
        .or_else(|| db.get::<Clothing>(item).map(|i| &i.enchanting))
        .or_else(|| db.get::<Book>(item).map(|i| &i.enchanting))?;
    (!id.is_empty()).then(|| RecordId::new(id))
}

/// The charge a use takes from an item, by its user's Enchant skill: 1 % less per point above 10, whole, at least 1.
#[must_use]
pub fn cast_charge(cost: f32, enchant: f32) -> f32 {
    (cost - cost / 100.0 * (enchant - 10.0)).max(1.0).trunc()
}

/// `fMagicItemRechargePerSecond`: the charge an item gets back per real second of play (`OpenMW`'s default without it,
/// `apps/opencs/model/world/defaultgmsts.cpp` 1757).
#[must_use]
pub fn recharge_per_second(db: &RecordDb) -> f32 {
    match db.get::<GameSetting>(&RecordId::new("fMagicItemRechargePerSecond")).map(|s| &s.value) {
        Some(GameSettingValue::Float(v)) => *v,
        _ => 0.05,
    }
}

/// What a try to recharge an item from a soul gem goes by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RechargeIn {
    pub enchant: f32,
    pub intelligence: f32,
    pub luck: f32,
    pub fatigue_term: f32,
    /// The size of the soul in the gem.
    pub soul: u32,
    /// The draw, 0 to 99.
    pub roll: u32,
}

/// The charge a soul gives back: more of the soul the closer the draw comes to the chance. `None`: the try failed.
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "a draw up to 99 and a soul far below 2^24")]
pub fn recharged(input: &RechargeIn) -> Option<f32> {
    // The luck above 100 counts as almost none, as there.
    let luck = Some(0.1 * input.luck).filter(|l| (1.0..=10.0).contains(l)).unwrap_or(1.0);
    let intelligence = (0.2 * input.intelligence).clamp(1.0, 20.0);
    let chance = (input.enchant + intelligence + luck) * input.fatigue_term;
    let roll = input.roll as f32;
    (roll < chance).then(|| input.soul as f32 * (roll / chance))
}
