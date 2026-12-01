//! Morrowind's [`LookRules`] for `player.look.attire` (dialogue-checks.md "Morrowind", DQ-43b).
//!
//! Zones head, torso, legs, feet, hands ([`zone`]); layers clothing 1, armour 2, robe 3 (a robe
//! covers the torso and the legs, over shirt, pants and cuirass alike). Pauldrons sit on the
//! torso and bracers on the hands with the armour; belts, rings, amulets and shields show
//! nothing. An item's look value is its record's gold value on a log scale, [`FULL`] at
//! `full_gold` (the `mw.look.attire_full_gold` tunable, owned by the host):
//! `FULL x ln(1 + value) / ln(1 + full_gold)`, clamped. Condition and enchantment are ignored,
//! as `PcClothingModifier` ignores them ([`crate::clothing_value`]).

use std::collections::HashMap;

use sf_records::{RecordDb, RecordId};
use sf_rpg::look::{FULL, LookItem, LookRules};
use tes3::esp::{Armor, ArmorType, Clothing, ClothingType};

/// Morrowind's body zones, bit `i` of [`LookItem::zones`].
pub mod zone {
    // tunables: const (format: a bit of LookItem::zones)
    pub const HEAD: u32 = 1;
    // tunables: const (format: a bit of LookItem::zones)
    pub const TORSO: u32 = 1 << 1;
    // tunables: const (format: a bit of LookItem::zones)
    pub const LEGS: u32 = 1 << 2;
    // tunables: const (format: a bit of LookItem::zones)
    pub const FEET: u32 = 1 << 3;
    // tunables: const (format: a bit of LookItem::zones)
    pub const HANDS: u32 = 1 << 4;
    /// The number of zones.
    // tunables: const (format: the count of the zones above)
    pub const COUNT: u32 = 5;
}

/// Layers: higher covers lower in a zone.
pub mod layer {
    // tunables: const (enum code: a layer's cover order)
    pub const CLOTHING: u8 = 1;
    // tunables: const (enum code: a layer's cover order)
    pub const ARMOUR: u8 = 2;
    // tunables: const (enum code: a layer's cover order)
    pub const ROBE: u8 = 3;
}

/// The zones an armour piece covers (`None`: shows nothing).
pub fn armor_zones(t: ArmorType) -> Option<u32> {
    match t {
        ArmorType::Helmet => Some(zone::HEAD),
        ArmorType::Cuirass | ArmorType::LeftPauldron | ArmorType::RightPauldron => Some(zone::TORSO),
        ArmorType::Greaves => Some(zone::LEGS),
        ArmorType::Boots => Some(zone::FEET),
        ArmorType::LeftGauntlet | ArmorType::RightGauntlet | ArmorType::LeftBracer | ArmorType::RightBracer => {
            Some(zone::HANDS)
        }
        ArmorType::Shield => None,
    }
}

/// The zones and layer of a clothing piece (`None`: shows nothing).
pub fn clothing_zones(t: ClothingType) -> Option<(u32, u8)> {
    match t {
        ClothingType::Shirt => Some((zone::TORSO, layer::CLOTHING)),
        ClothingType::Pants | ClothingType::Skirt => Some((zone::LEGS, layer::CLOTHING)),
        ClothingType::Shoes => Some((zone::FEET, layer::CLOTHING)),
        ClothingType::LeftGlove | ClothingType::RightGlove => Some((zone::HANDS, layer::CLOTHING)),
        ClothingType::Robe => Some((zone::TORSO | zone::LEGS, layer::ROBE)),
        ClothingType::Belt | ClothingType::Ring | ClothingType::Amulet => None,
    }
}

/// A gold value on the attire scale: `FULL x ln(1 + value) / ln(1 + full_gold)`, clamped.
#[expect(clippy::cast_possible_truncation, reason = "a 0..=100 look value")]
pub fn look_value(value: u32, full_gold: f64) -> f32 {
    let full = (1.0 + full_gold.max(1.0)).ln();
    (f64::from(FULL) * (1.0 + f64::from(value)).ln() / full).clamp(0.0, f64::from(FULL)) as f32
}

/// Item id → how it looks worn, from the record db's armour and clothing.
#[derive(Clone, Debug, Default)]
pub struct MwLookRules {
    items: HashMap<RecordId, LookItem>,
}

impl MwLookRules {
    /// `full_gold`: the `mw.look.attire_full_gold` tunable.
    pub fn from_records(records: &RecordDb, full_gold: f64) -> Self {
        let mut items = HashMap::new();
        for (id, r) in records.iter::<Armor>() {
            if let Some(zones) = armor_zones(r.data.armor_type) {
                let value = look_value(r.data.value, full_gold);
                items.insert(id.clone(), LookItem { zones, layer: layer::ARMOUR, value });
            }
        }
        for (id, r) in records.iter::<Clothing>() {
            if let Some((zones, layer)) = clothing_zones(r.data.clothing_type) {
                let value = look_value(u32::from(r.data.value), full_gold);
                items.insert(id.clone(), LookItem { zones, layer, value });
            }
        }
        Self { items }
    }
}

impl LookRules for MwLookRules {
    fn zone_count(&self) -> u32 {
        zone::COUNT
    }

    fn item(&self, item: &RecordId) -> Option<LookItem> {
        self.items.get(item).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_layers_and_the_value_scale() {
        assert_eq!(clothing_zones(ClothingType::Robe), Some((zone::TORSO | zone::LEGS, layer::ROBE)));
        assert_eq!(clothing_zones(ClothingType::Shirt), Some((zone::TORSO, layer::CLOTHING)));
        assert_eq!(clothing_zones(ClothingType::Skirt), Some((zone::LEGS, layer::CLOTHING)));
        assert_eq!(clothing_zones(ClothingType::Ring), None);
        assert_eq!(armor_zones(ArmorType::LeftPauldron), Some(zone::TORSO));
        assert_eq!(armor_zones(ArmorType::RightBracer), Some(zone::HANDS));
        assert_eq!(armor_zones(ArmorType::Shield), None);
        const { assert!(layer::ROBE > layer::ARMOUR && layer::ARMOUR > layer::CLOTHING) };
        // Log scale: 0 gold looks like nothing, `full_gold` and above look their finest.
        assert!(look_value(0, 1000.0).abs() < f32::EPSILON);
        assert!((look_value(1000, 1000.0) - FULL).abs() < 1e-4);
        assert!((look_value(50_000, 1000.0) - FULL).abs() < f32::EPSILON);
        // 31 gold is half the log scale of 1000 (ln 32 / ln 1001 ~ 0.50164).
        assert!((look_value(31, 1000.0) - 50.164).abs() < 0.01, "{}", look_value(31, 1000.0));
    }
}
