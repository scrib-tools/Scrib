//! Morrowind poise pools on combatants (C3a-mw; combat-adapter.md "Poise (modern)").
//!
//! - **Outfit** ([`dress_poise`], `Update`): a combatant without a [`PoiseOutfit`] takes its avatar's: the
//!   armour pieces an `NPC_` record wears (`crate::hit_feel::with_npc_worn`), each as its part and weight
//!   class ([`outfit_pieces`]); none for any other avatar (bare).
//! - **Pool** (`crate::vitals` refresh): a combatant with an outfit and a character sheet gets the pool
//!   `mw_combat::poise::PoiseParams::pool_max` of its outfit and the sheet's Strength/Endurance, and the
//!   Morrowind poise behaviour (`PoiseParams::spec`); the current value keeps up to a new maximum (full the
//!   first time). Without a sheet a combatant keeps no pool (every hit staggers at its row tier).
//! - **Override** ([`PoiseOverride`], test scenes; owner check CB-10): pools off for everyone, or the
//!   sparring dummies dressed bare or in full heavy instead of their own outfit; a change re-dresses them full.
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

/// A combatant's worn armour weight, shield included (C27: its equip load; clothing weighs nothing
/// here). Set with its [`PoiseOutfit`]; 0 for bare bodies and the dummies' synthetic override sets.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct WornWeight(pub f32);

/// The summed weight of the armour pieces in `worn` (clothing ignored).
pub fn outfit_weight(worn: &[(EquipSlot, Item<'_>)]) -> f32 {
    worn.iter()
        .map(|(_, item)| match item {
            Item::Armor(a) => a.data.weight,
            Item::Clothing(_) => 0.0,
        })
        .sum()
}

/// The armour pieces and their summed weight an `NPC_` record wears (empty and 0 without the record).
pub fn npc_outfit_and_weight(db: &RecordDb, rules: &EquipRules, id: &RecordId) -> (Vec<(ArmourPart, TagId)>, f32) {
    crate::hit_feel::with_npc_worn(db, rules, id, |worn| (outfit_pieces(rules, worn), outfit_weight(worn))).unwrap_or_default()
}

/// What the sparring dummies wear for their pool (a test-scene override, CB-10).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DummyOutfit {
    /// Their avatar's own outfit (module docs, "Outfit").
    #[default]
    Own,
    /// No armour.
    Bare,
    /// A full heavy set.
    Heavy,
}

impl DummyOutfit {
    /// The next in the cycle own → bare → heavy → own.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Own => Self::Bare,
            Self::Bare => Self::Heavy,
            Self::Heavy => Self::Own,
        }
    }

    /// Its short name.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Bare => "bare",
            Self::Heavy => "full heavy",
        }
    }

    /// The pieces it puts on (`None`: the avatar's own).
    fn pieces(self) -> Option<Vec<(ArmourPart, TagId)>> {
        match self {
            Self::Own => None,
            Self::Bare => Some(Vec::new()),
            Self::Heavy => Some(ArmourPart::full_set(HEAVY_ARMOR)),
        }
    }
}

/// Test-scene switches over the poise pools (owner check CB-10, `level-sparring`): `on` false gives no
/// combatant a pool (every hit staggers at its row tier); `dummy` dresses the sparring dummies. A change
/// re-dresses them with a full pool.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoiseOverride {
    pub on: bool,
    pub dummy: DummyOutfit,
}

impl Default for PoiseOverride {
    fn default() -> Self {
        Self { on: true, dummy: DummyOutfit::Own }
    }
}

/// The first sparring dummy's poise pool, for a test scene's overlay.
#[derive(bevy_ecs::system::SystemParam)]
pub struct DummyPoise<'w, 's> {
    dummies: Query<'w, 's, &'static Combatant, With<crate::dummy::Sparring>>,
}

impl DummyPoise<'_, '_> {
    /// (current, max); `None` without a sparring dummy or a pool.
    #[must_use]
    pub fn pool(&self) -> Option<(f32, f32)> {
        self.dummies.iter().next()?.fighter.vitals.poise.map(|p| (p.cur, p.max))
    }
}

/// The records the outfits read.
#[derive(Resource)]
struct PoiseRecords {
    db: Arc<RecordDb>,
    rules: EquipRules,
}

pub(crate) fn add(app: &mut App, db: Option<Arc<RecordDb>>) {
    app.init_resource::<PoiseOverride>()
        .add_systems(Update, (redress_on_override.run_if(resource_changed::<PoiseOverride>), dress_poise).chain());
    if let Some(db) = db {
        app.insert_resource(PoiseRecords { rules: EquipRules::from_db(&db), db });
    }
}

/// An override change undresses the sparring dummies, their pool emptied so the next dressing fills it.
fn redress_on_override(mut commands: Commands, mut dummies: Query<(Entity, &mut Combatant), With<crate::dummy::Sparring>>) {
    for (body, mut combatant) in &mut dummies {
        combatant.fighter.vitals.poise = None;
        commands.entity(body).remove::<PoiseOutfit>();
    }
}

/// A combatant without an outfit takes its avatar's (module docs, "Outfit"), or the override's for a
/// sparring dummy.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn dress_poise(
    mut commands: Commands,
    records: Option<Res<PoiseRecords>>,
    over: Res<PoiseOverride>,
    dressed: crate::npc_fighters::Dressed,
    bodies: Query<(Entity, Has<crate::dummy::Sparring>), (With<Combatant>, Without<PoiseOutfit>)>,
) {
    for (body, sparring) in &bodies {
        let Some((_, character)) = dressed.of(body) else { continue };
        let (pieces, weight) = match (sparring.then(|| over.dummy.pieces()).flatten(), records.as_deref()) {
            (Some(pieces), _) => (pieces, 0.0),
            // Without records nobody is dressed but by the override.
            (None, None) => continue,
            (None, Some(records)) => match character {
                Character::Record { kind, id, .. } if &**kind == NPC_KIND => npc_outfit_and_weight(&records.db, &records.rules, id),
                _ => (Vec::new(), 0.0),
            },
        };
        commands.entity(body).insert((PoiseOutfit(pieces), WornWeight(weight), sf_combat_bevy::EquipLoad::default()));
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
