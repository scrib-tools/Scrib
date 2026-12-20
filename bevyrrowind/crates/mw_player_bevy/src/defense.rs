//! Morrowind defence numbers into the modern rules' stats table (C13b; combat-adapter.md "Damage types,
//! armour and resistances"), and the weapon record mapping.
//!
//! - **Worn armour** ([`dress_armour`], `Update`): a combatant without [`WornArmour`] takes its avatar's: the
//!   armour an `NPC_` record wears (`crate::hit_feel::with_npc_worn`), each piece's part, record rating and
//!   weight class ([`npc_armour`]); none for any other avatar (bare).
//! - **Defence** ([`refresh_defense`], `CombatSystems::Stats`): a combatant with a character sheet gets its
//!   `DefendStats` in the rules' table: armour rating ([`mw_combat::modern::armour_rating`] of each piece's
//!   effective rating, `rating × skill / iBaseArmorSkill` in its class, and the unarmored rating
//!   `(fUnarmoredBase1 × Unarmored) × (fUnarmoredBase2 × Unarmored)` on bare slots, `OpenMW` `npc.cpp`
//!   1025-1080), resist − weakness per damage type and to normal weapons from the sheet's effect magnitudes.
//! - **Weapons** ([`weapon_stats`]): a `WEAP` record's chop / slash / thrust ranges, weight, blunt type and
//!   normal / silver flags (`OpenMW` `isNormalWeapon`, `combat.cpp` 180-207), condition full (no item
//!   condition state yet).
//! - **Body** (same system): Strength and Agility (modified) as the rules' `BodyStats`, for the hit push
//!   (`mw_combat::push`: the attacker's Strength, the defender's footing).
//! - **GMSTs**: `fWereWolfSilverWeaponDamageMult` sets the rules' silver multiplier.
//! - Not yet: attack stats (no gameplay equipment source: the player's `CarriedRight` loadout is empty and
//!   dummies have none, as for C29w), so attackers keep `offense.attack`; the Shield effect (no sheet stat)
//!   and held shields (held items, not worn) add no rating; werewolves.

use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use mw_actors::equip::{EquipRules, EquipSlot, Item, WeightClass, gmst};
use mw_combat::modern::{DefendStats, FIRE, FROST, MAGICKA, POISON, SHOCK, WeaponStats, armour_rating};
use mw_combat::poise::ArmourPart;
use sf_combat::DamageType;
use sf_combat_bevy::{CombatSystems, Combatant};
use sf_records::{RecordDb, RecordId};
use sf_stats_bevy::sf_stats::{StatIdx, StatTable};
use sf_stats_bevy::{StatIndex, StatTableRes, Stats};
use tes3::esp::{Weapon, WeaponFlags, WeaponType};

use crate::npc_fighters::Dressed;
use crate::vitals::CombatSheet;

/// A worn armour piece: its part, record rating and weight class (`None`: weight 0, the rating as is).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WornPiece {
    pub part: ArmourPart,
    pub rating: f32,
    pub class: Option<WeightClass>,
}

/// A combatant's worn armour (empty: bare).
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct WornArmour(pub Vec<WornPiece>);

/// The armour pieces an `NPC_` record wears (empty without the record).
pub fn npc_armour(db: &RecordDb, rules: &EquipRules, id: &RecordId) -> Vec<WornPiece> {
    crate::hit_feel::with_npc_worn(db, rules, id, |worn| pieces_of(rules, worn)).unwrap_or_default()
}

/// The armour pieces among `worn`.
fn pieces_of(rules: &EquipRules, worn: &[(EquipSlot, Item<'_>)]) -> Vec<WornPiece> {
        worn.iter()
            .filter_map(|(_, item)| match item {
                #[allow(clippy::cast_precision_loss)]
                Item::Armor(a) => Some(WornPiece {
                    part: crate::poise::part_of(a.data.armor_type),
                    rating: a.data.armor_rating as f32,
                    class: (a.data.weight != 0.0).then(|| rules.weight_class(a)),
                }),
                Item::Clothing(_) => None,
            })
            .collect()
}

/// A weapon record's numbers (module docs, "Weapons").
#[must_use]
pub fn weapon_stats(w: &Weapon) -> WeaponStats {
    let d = &w.data;
    let r = |min: u8, max: u8| (f32::from(min), f32::from(max));
    let silver = d.flags.contains(WeaponFlags::SILVER);
    let magical = d.flags.contains(WeaponFlags::IGNORES_NORMAL_WEAPON_RESISTANCE);
    WeaponStats {
        ranges: [r(d.chop_min, d.chop_max), r(d.slash_min, d.slash_max), r(d.thrust_min, d.thrust_max)],
        condition: 1.0,
        weight: d.weight,
        blunt: matches!(d.weapon_type, WeaponType::BluntOneHand | WeaponType::BluntTwoClose | WeaponType::BluntTwoWide),
        normal: !silver && !magical && w.enchanting.is_empty(),
        silver,
    }
}

/// The sheet's stats the defence reads.
#[derive(Clone, Copy, Debug)]
struct DefenseStats {
    unarmored: Option<StatIdx>,
    /// Light, medium, heavy armour skills.
    armour: [Option<StatIdx>; 3],
    /// (type, resist, weakness).
    resists: [(DamageType, Option<StatIdx>, Option<StatIdx>); 5],
    normal: (Option<StatIdx>, Option<StatIdx>),
    /// Strength and Agility, for the hit push (`mw_combat::push`).
    strength: Option<StatIdx>,
    agility: Option<StatIdx>,
}

impl DefenseStats {
    fn of(table: &StatTable) -> Self {
        let f = |k: &str| table.find(k);
        let pair = |ty, k: &str| (ty, f(&format!("resist{k}")), f(&format!("weaknessto{k}")));
        Self {
            unarmored: f("unarmored"),
            armour: [f("lightarmor"), f("mediumarmor"), f("heavyarmor")],
            resists: [pair(FIRE, "fire"), pair(FROST, "frost"), pair(SHOCK, "shock"), pair(POISON, "poison"), pair(MAGICKA, "magicka")],
            normal: (f("resistnormalweapons"), f("weaknesstonormalweapons")),
            strength: f("strength"),
            agility: f("agility"),
        }
    }
}

/// The game settings the defence reads.
#[derive(Resource, Clone)]
pub struct DefenseRecords {
    db: Arc<RecordDb>,
    pub rules: EquipRules,
    /// `fWereWolfSilverWeaponDamageMult`.
    pub silver_mult: f32,
}

impl DefenseRecords {
    #[must_use]
    pub fn new(db: Arc<RecordDb>, rules: EquipRules, silver_mult: f32) -> Self {
        Self { db, rules, silver_mult }
    }

    /// The game's records.
    #[must_use]
    pub fn db(&self) -> &RecordDb {
        &self.db
    }
}

pub(crate) fn add(app: &mut App, db: Option<Arc<RecordDb>>) {
    let Some(db) = db else { return };
    let silver_mult = gmst(&db, "fWereWolfSilverWeaponDamageMult", 1.0);
    systems(app, DefenseRecords { rules: EquipRules::from_db(&db), silver_mult, db });
}

/// [`add`] with these records (tests use an empty database).
pub(crate) fn systems(app: &mut App, records: DefenseRecords) {
    app.insert_resource(records)
        .add_systems(Update, dress_armour.after(crate::poise::redress_on_change))
        .add_systems(FixedUpdate, refresh_defense.in_set(CombatSystems::Stats));
}

/// A combatant without worn armour takes its avatar's (module docs, "Worn armour").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn dress_armour(
    mut commands: Commands,
    records: Res<DefenseRecords>,
    dressed: Dressed,
    bodies: Query<Entity, (With<Combatant>, Without<WornArmour>)>,
) {
    for body in &bodies {
        let Some((_, character)) = dressed.of(body) else { continue };
        let pieces = crate::hit_feel::with_worn_now(&records.db, &records.rules, character, |worn| pieces_of(&records.rules, worn)).unwrap_or_default();
        commands.entity(body).insert(WornArmour(pieces));
    }
}

/// A body's defence from its sheet's values (`value(stat)`: the modified value, 0 without the stat).
fn defend_stats(rules: &EquipRules, s: &DefenseStats, worn: &[WornPiece], value: impl Fn(Option<StatIdx>) -> f32) -> DefendStats {
    let unarmored_skill = value(s.unarmored);
    let unarmored = (rules.unarmored_base1 * unarmored_skill) * (rules.unarmored_base2 * unarmored_skill);
    let pieces: Vec<(ArmourPart, f32)> = worn
        .iter()
        .map(|p| {
            let rating = p.class.map_or(p.rating, |c| {
                let skill = value(s.armour[c as usize]);
                p.rating * skill / rules.base_armor_skill.max(1.0)
            });
            (p.part, rating)
        })
        .collect();
    DefendStats {
        armor_rating: armour_rating(&pieces, unarmored),
        resist: s.resists.iter().map(|&(ty, r, w)| (ty, value(r) - value(w))).filter(|(_, p)| *p != 0.0).collect(),
        resist_normal: value(s.normal.0) - value(s.normal.1),
        werewolf: false,
    }
}

/// Each combatant with a sheet gets its defence in the rules' table (module docs, "Defence").
#[allow(clippy::needless_pass_by_value, clippy::float_cmp)] // system parameters; the silver copy is set once
fn refresh_defense(
    records: Res<DefenseRecords>,
    table: Option<Res<StatTableRes>>,
    index: Option<Res<StatIndex>>,
    rules: Option<ResMut<crate::combat::ModernRules>>,
    fighters: Query<(&Combatant, &CombatSheet, Option<&WornArmour>)>,
    sheets: Query<&Stats>,
    mut stats: Local<Option<DefenseStats>>,
) {
    let Some(mut rules) = rules else { return };
    if rules.0.params.silver_mult != records.silver_mult {
        rules.0.params.silver_mult = records.silver_mult;
    }
    let (Some(table), Some(index)) = (table, index) else { return };
    let s = *stats.get_or_insert_with(|| DefenseStats::of(&table.0));
    for (combatant, link, worn) in &fighters {
        let Some(sheet) = index.get(link.owner).and_then(|e| sheets.get(e).ok()) else { continue };
        let view = sheet.view(&table.0);
        let defend = defend_stats(&records.rules, &s, worn.map_or(&[][..], |w| &w.0), |i| i.map_or(0.0, |i| view.modified(i)));
        let id = combatant.fighter.id;
        if rules.0.stats.get(&id).and_then(|e| e.defend.as_ref()) != Some(&defend) {
            rules.0.stats.entry(id).or_default().defend = Some(defend);
        }
        let attr = |i: Option<StatIdx>| i.map(|i| view.modified(i));
        let body = attr(s.strength).zip(attr(s.agility)).map(|(strength, agility)| mw_combat::push::BodyStats { strength, agility });
        if rules.0.stats.get(&id).and_then(|e| e.body) != body {
            rules.0.stats.entry(id).or_default().body = body;
        }
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // record bytes map exactly
mod tests {
    use super::*;

    fn rules() -> EquipRules {
        EquipRules {
            unarmored_base1: 0.1,
            unarmored_base2: 0.065,
            base_armor_skill: 30.0,
            light_max_mod: 0.6,
            med_max_mod: 0.9,
            weights: [5.0, 30.0, 10.0, 15.0, 20.0, 5.0, 15.0],
        }
    }

    fn stats() -> DefenseStats {
        let i = |n: u16| Some(StatIdx(n));
        DefenseStats {
            unarmored: i(0),
            armour: [i(1), i(2), i(3)],
            resists: [(FIRE, i(4), i(5)), (FROST, None, None), (SHOCK, None, None), (POISON, None, None), (MAGICKA, None, None)],
            normal: (i(6), i(7)),
            strength: None,
            agility: None,
        }
    }

    /// Unarmored 20: (0.1 x 20) x (0.065 x 20) = 2.6 per bare slot. A heavy cuirass rating 40 at Heavy Armor 60:
    /// 40 x 60 / 30 = 80; a weightless helm 10 as is: 0.3 x 80 + 0.1 x 10 + 0.6 x 2.6 = 26.56. Fire 30 - 10 = 20,
    /// normal weapons 0 - 25 = -25.
    #[test]
    fn defence_from_the_sheet_and_worn_armour() {
        let values = [20.0, 0.0, 0.0, 60.0, 30.0, 10.0, 0.0, 25.0];
        let worn = [
            WornPiece { part: ArmourPart::Cuirass, rating: 40.0, class: Some(WeightClass::Heavy) },
            WornPiece { part: ArmourPart::Helmet, rating: 10.0, class: None },
        ];
        let d = defend_stats(&rules(), &stats(), &worn, |i| i.map_or(0.0, |i| values[usize::from(i.0)]));
        assert!((d.armor_rating - 26.56).abs() < 1e-4, "{d:?}");
        assert_eq!(d.resist, vec![(FIRE, 20.0)]);
        assert!((d.resist_normal + 25.0).abs() < 1e-6);
        let bare = defend_stats(&rules(), &stats(), &[], |i| i.map_or(0.0, |i| values[usize::from(i.0)]));
        assert!((bare.armor_rating - 2.6).abs() < 1e-4, "{bare:?}");
    }

    /// Flags: silver is not normal; "magical" (ignores normal weapon resistance) or enchanted is not normal; a
    /// blunt type is blunt.
    #[test]
    fn weapon_record_mapping() {
        let mut w = Weapon::default();
        w.data.chop_min = 4;
        w.data.chop_max = 12;
        w.data.slash_min = 3;
        w.data.slash_max = 10;
        w.data.thrust_min = 1;
        w.data.thrust_max = 5;
        w.data.weight = 18.0;
        w.data.weapon_type = WeaponType::BluntOneHand;
        let s = weapon_stats(&w);
        assert_eq!(s.ranges, [(4.0, 12.0), (3.0, 10.0), (1.0, 5.0)]);
        assert!(s.blunt && s.normal && !s.silver && s.condition == 1.0 && s.weight == 18.0);
        w.data.flags = WeaponFlags::SILVER;
        assert!(!weapon_stats(&w).normal && weapon_stats(&w).silver);
        w.data.flags = WeaponFlags::IGNORES_NORMAL_WEAPON_RESISTANCE;
        assert!(!weapon_stats(&w).normal);
        w.data.flags = WeaponFlags::empty();
        w.enchanting = "fire bite".into();
        assert!(!weapon_stats(&w).normal);
    }
}
