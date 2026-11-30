//! Morrowind poise pools on combatants (C3a-mw; combat-adapter.md "Poise (modern)").
//!
//! - **Outfit** ([`dress_poise`], `Update`): a combatant without a [`PoiseOutfit`] takes its avatar's: the
//!   armour pieces an `NPC_` record wears (`crate::hit_feel::with_npc_worn`), each as its part and weight
//!   class ([`outfit_pieces`]); none for any other avatar (bare).
//! - **Pool** (`crate::vitals` refresh): a combatant with an outfit and a character sheet gets the pool
//!   `mw_combat::poise::PoiseParams::pool_max` of its outfit and the sheet's Strength/Endurance, and the
//!   Morrowind poise behaviour (`PoiseParams::spec`); the current value keeps up to a new maximum (full the
//!   first time). Without a sheet a combatant keeps no pool (every hit staggers at its row tier).
//! - **Pipeline numbers**: `crate::combat::follow_tuning` copies `PoiseParams::tuning` into the
//!   movesets (per motion value, broken time, knockdown overflow).
//! - Not yet: the player's own equipment (no gameplay equipment source: a player body whose avatar is no
//!   `NPC_` record is bare); a change of outfit after the first dressing.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use mw_actors::NPC_KIND;
use mw_actors::equip::{EquipRules, EquipSlot, Item, WeightClass};
use mw_combat::feel::{HEAVY_ARMOR, LIGHT_ARMOR, MEDIUM_ARMOR};
use mw_combat::poise::ArmourPart;
use sf_action::TagId;
use sf_character_bevy::Character;
use sf_combat_bevy::Combatant;
use sf_records::{RecordDb, RecordId};
use tes3::esp::ArmorType;

/// The pool formula and Morrowind poise numbers (for callers without `mw_combat`).
pub use mw_combat::poise as params;

/// A combatant's worn armour, as (part, weight class tag) per piece (empty: bare).
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct PoiseOutfit(pub Vec<(ArmourPart, TagId)>);

/// The pool part of an armour type.
pub fn part_of(armor_type: ArmorType) -> ArmourPart {
    match armor_type {
        ArmorType::Cuirass => ArmourPart::Cuirass,
        ArmorType::Shield => ArmourPart::Shield,
        ArmorType::Helmet => ArmourPart::Helmet,
        ArmorType::Greaves => ArmourPart::Greaves,
        ArmorType::Boots => ArmourPart::Boots,
        ArmorType::LeftPauldron | ArmorType::RightPauldron => ArmourPart::Pauldron,
        ArmorType::LeftGauntlet | ArmorType::RightGauntlet | ArmorType::LeftBracer | ArmorType::RightBracer => ArmourPart::Gauntlet,
    }
}

/// The armour pieces of a worn outfit (clothing and weapons add nothing).
pub fn outfit_pieces(rules: &EquipRules, worn: &[(EquipSlot, Item<'_>)]) -> Vec<(ArmourPart, TagId)> {
    worn.iter()
        .filter_map(|(_, item)| match item {
            Item::Armor(a) => Some((
                part_of(a.data.armor_type),
                match rules.weight_class(a) {
                    WeightClass::Light => LIGHT_ARMOR,
                    WeightClass::Medium => MEDIUM_ARMOR,
                    WeightClass::Heavy => HEAVY_ARMOR,
                },
            )),
            Item::Clothing(_) => None,
        })
        .collect()
}

/// The armour pieces an `NPC_` record wears (empty without the record).
pub fn npc_outfit(db: &RecordDb, rules: &EquipRules, id: &RecordId) -> Vec<(ArmourPart, TagId)> {
    crate::hit_feel::with_npc_worn(db, rules, id, |worn| outfit_pieces(rules, worn)).unwrap_or_default()
}

/// The records the outfits read.
#[derive(Resource)]
struct PoiseRecords {
    db: Arc<RecordDb>,
    rules: EquipRules,
}

pub(crate) fn add(app: &mut App, db: Option<Arc<RecordDb>>) {
    if let Some(db) = db {
        app.insert_resource(PoiseRecords { rules: EquipRules::from_db(&db), db }).add_systems(Update, dress_poise);
    }
}

/// A combatant without an outfit takes its avatar's (module docs, "Outfit").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn dress_poise(
    mut commands: Commands,
    records: Res<PoiseRecords>,
    avatars: Query<(&ChildOf, &Character)>,
    bodies: Query<(), (With<Combatant>, Without<PoiseOutfit>)>,
) {
    for (child_of, character) in &avatars {
        let body = child_of.parent();
        if bodies.get(body).is_err() {
            continue;
        }
        let pieces = match character {
            Character::Record { kind, id, .. } if &**kind == NPC_KIND => npc_outfit(&records.db, &records.rules, id),
            _ => Vec::new(),
        };
        commands.entity(body).insert(PoiseOutfit(pieces));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tes3::esp::{Armor, ArmorData, Clothing};

    fn armor(armor_type: ArmorType, weight: f32) -> Armor {
        Armor { data: ArmorData { armor_type, weight, ..Default::default() }, ..Default::default() }
    }

    /// Synthetic records with the default weight settings (`iCuirassWeight` 30, `fLightMaxMod` 0.6,
    /// `fMedMaxMod` 0.9): each piece's part and class, clothing ignored; the pool of the result.
    #[test]
    fn an_outfit_gives_its_pieces_and_pool() {
        let rules = EquipRules {
            unarmored_base1: 0.1,
            unarmored_base2: 0.065,
            base_armor_skill: 30.0,
            light_max_mod: 0.6,
            med_max_mod: 0.9,
            weights: [5.0, 30.0, 10.0, 15.0, 20.0, 5.0, 15.0],
        };
        let (cuirass, bracer, boots, helm) =
            (armor(ArmorType::Cuirass, 30.0), armor(ArmorType::LeftBracer, 2.0), armor(ArmorType::Boots, 15.0), armor(ArmorType::Helmet, 4.0));
        let shirt = Clothing::default();
        let worn = [
            (EquipSlot::Cuirass, Item::Armor(&cuirass)),
            (EquipSlot::LeftGauntlet, Item::Armor(&bracer)),
            (EquipSlot::Boots, Item::Armor(&boots)),
            (EquipSlot::Helmet, Item::Armor(&helm)),
            (EquipSlot::Shirt, Item::Clothing(&shirt)),
        ];
        let pieces = outfit_pieces(&rules, &worn);
        assert_eq!(
            pieces,
            [
                (ArmourPart::Cuirass, HEAVY_ARMOR),
                (ArmourPart::Gauntlet, LIGHT_ARMOR),
                (ArmourPart::Boots, MEDIUM_ARMOR),
                (ArmourPart::Helmet, MEDIUM_ARMOR),
            ]
        );
        // 40 + 0.3 x 60 + 0.05 x 15 + 0.1 x 35 + 0.1 x 35 + 0.2 x 50 = 75.75.
        let pool = mw_combat::poise::PoiseParams::default().pool_max(&pieces, 50.0, 50.0);
        assert!((pool - 75.75).abs() < 1e-4, "{pool}");
    }
}
