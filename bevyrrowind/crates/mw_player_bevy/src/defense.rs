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
//!   normal / silver flags (`OpenMW` `isNormalWeapon`, `combat.cpp` 180-207), and how whole the piece in hand is
//!   ([`HeldCondition`], the player's; everybody else's is whole).
//! - **Body** (same system): Strength and Agility (modified) as the rules' `BodyStats`, for the hit push
//!   (`mw_combat::push`: the attacker's Strength, the defender's footing).
//! - **GMSTs**: `fWereWolfSilverWeaponDamageMult` sets the rules' silver multiplier.
//! - **Attack** ([`refresh_attack`], same set, `mw.combat.weapon_damage.enabled`, on by default): the held weapon's
//!   numbers with the sheet's Strength and weapon skill as the rules' `AttackStats`, for the player (its latched
//!   [`crate::combat::Wielded`]) and any `NPC_` body: the weapon it was given, else its record's own ([`weapon_in_hand`]).
//!   Bare hands keep `offense.attack` in the modern set.
//! - **Creatures** (same system, `mw.combat.creature_damage.enabled`): the record's three attack ranges as the rules'
//!   `NaturalAttacks`; a levelled list's are those of the creature it shows. One that carries a weapon has that as well.
//! - **Person** (same system): what Morrowind's own rules read of everybody with a sheet, the modified values as they are now
//!   (`mw_combat::classic::PersonStats`): attributes, the skill of what is in hand, Hand to Hand, Block, Sanctuary, encumbrance, whether a
//!   shield is on the left arm ([`shield_in_hand`]) and the right hand leaves it free. A creature's sheet has its Combat, Magic and
//!   Stealth values as its skills (`mw_stats::init::creature_ops`).
//! - **Shield**: a carried shield counts in the armour rating, once, whether equipment put it on or the record's own loadout.
//! - Not yet: the Shield effect (no sheet stat) adds no rating; a worn piece's condition; werewolves.

use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use mw_actors::equip::{EquipRules, EquipSlot, Item, WeightClass, gmst};
use mw_combat::classic::{ClassicParams, Held, Kind, PersonStats};
use mw_combat::modern::{DefendStats, FIRE, FROST, MAGICKA, NaturalAttacks, POISON, SHOCK, WeaponStats, armour_rating, hit_term};
use mw_combat::poise::ArmourPart;
use mw_game_core::player::PlayerBody;
use sf_combat::DamageType;
use sf_combat_bevy::{CombatSystems, Combatant};
use sf_records::{RecordDb, RecordId};
use sf_stats_bevy::sf_stats::{Role, StatIdx, StatTable};
use sf_stats_bevy::{StatIndex, StatTableRes, Stats};
use tes3::esp::{Armor, ArmorType, Creature, CreatureFlags, Weapon, WeaponFlags, WeaponType};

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

/// How whole the weapon in a body's hand is, `0..=1`: whoever keeps its pieces writes it (the player's bag,
/// `mw_rpg_bevy::wear`). A body without it, or with another weapon in hand by now, has a whole one.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct HeldCondition {
    pub weapon: RecordId,
    pub share: f32,
}

impl HeldCondition {
    /// How whole `weapon` is in the hand of a body with `this`.
    #[must_use]
    pub fn share_of(this: Option<&Self>, weapon: &str) -> f32 {
        this.filter(|c| c.weapon == RecordId::new(weapon)).map_or(1.0, |c| c.share.clamp(0.0, 1.0))
    }
}

/// The armour pieces an `NPC_` record wears (empty without the record).
pub fn npc_armour(db: &RecordDb, rules: &EquipRules, id: &RecordId) -> Vec<WornPiece> {
    crate::hit_feel::with_npc_worn(db, rules, id, |worn| pieces_of(rules, worn)).unwrap_or_default()
}

/// The armour pieces among `worn`.
fn pieces_of(rules: &EquipRules, worn: &[(EquipSlot, Item<'_>)]) -> Vec<WornPiece> {
    worn.iter()
        .filter_map(|(_, item)| match item {
            Item::Armor(a) => Some(piece_of(rules, a)),
            Item::Clothing(_) => None,
        })
        .collect()
}

fn piece_of(rules: &EquipRules, a: &Armor) -> WornPiece {
    #[allow(clippy::cast_precision_loss)] // small record numbers
    let rating = a.data.armor_rating as f32;
    WornPiece { part: crate::poise::part_of(a.data.armor_type), rating, class: (a.data.weight != 0.0).then(|| rules.weight_class(a)) }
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

/// The file word of a weapon type ([`mw_combat::weapon_classes::WEAPON_TYPES`]).
#[must_use]
pub fn type_word(t: WeaponType) -> &'static str {
    use WeaponType as W;
    match t {
        W::ShortBladeOneHand => "short_blade_1h",
        W::LongBladeOneHand => "long_blade_1h",
        W::LongBladeTwoClose => "long_blade_2h",
        W::BluntOneHand => "blunt_1h",
        W::BluntTwoClose => "blunt_2h_close",
        W::BluntTwoWide => "blunt_2h_wide",
        W::SpearTwoWide => "spear",
        W::AxeOneHand => "axe_1h",
        W::AxeTwoHand => "axe_2h",
        W::MarksmanBow => "bow",
        W::MarksmanCrossbow => "crossbow",
        W::MarksmanThrown => "thrown",
        W::Arrow => "arrow",
        W::Bolt => "bolt",
    }
}

/// The first shield among `items`.
fn first_shield<'a, 'i>(db: &'a RecordDb, items: impl IntoIterator<Item = &'i sf_character::HeldItem>) -> Option<&'a Armor> {
    let armour = |h: &sf_character::HeldItem| db.get::<Armor>(&RecordId::new(h.item.as_str().split('#').next()?));
    items.into_iter().filter_map(armour).find(|a| a.data.armor_type == ArmorType::Shield)
}

/// The shield a dressed character carries, found as [`weapon_in_hand`] finds the weapon: the given one, else what its drawn body
/// carries. With a weapon in both hands it hangs on the back.
#[must_use]
pub fn shield_in_hand<'a>(db: &'a RecordDb, character: &sf_character_bevy::Character, shown: Option<&sf_character_bevy::HeldProps>) -> Option<&'a Armor> {
    let sf_character_bevy::Character::Record { state, .. } = character else { return None };
    first_shield(db, state.held.iter().flatten()).or_else(|| first_shield(db, shown?.props.iter().map(|p| &p.item)))
}

/// The first weapon record among `items`.
fn first_weapon<'a, 'i>(db: &'a RecordDb, items: impl IntoIterator<Item = &'i sf_character::HeldItem>) -> Option<(RecordId, &'a Weapon)> {
    items.into_iter().find_map(|h| {
        let id = RecordId::new(h.item.as_str().split('#').next()?);
        let weapon = db.get::<Weapon>(&id)?;
        Some((id, weapon))
    })
}

/// The weapon a dressed character was given to hold: the first weapon record among its held items (`None`: bare hands,
/// or its record's own loadout).
///
/// The player's weapon class (`combat::arm`) asks the given weapon only. (Every person fights by the one-hand sword's sheet and
/// tactics, whatever it holds: `npc_fighters::promote`.) What a body carries, and strikes with, is [`weapon_in_hand`].
#[must_use]
pub fn held_weapon<'a>(db: &'a RecordDb, character: &sf_character_bevy::Character) -> Option<&'a Weapon> {
    held_weapon_record(db, character).map(|(_, w)| w)
}

/// [`held_weapon`] with the id it is held by.
#[must_use]
pub fn held_weapon_record<'a>(db: &'a RecordDb, character: &sf_character_bevy::Character) -> Option<(RecordId, &'a Weapon)> {
    let sf_character_bevy::Character::Record { state, .. } = character else { return None };
    first_weapon(db, state.held.iter().flatten())
}

/// The weapon a dressed character has in hand: the given one ([`held_weapon`]), else the one its drawn body carries, which
/// is its record's own when nothing was given (BG-417; the loadout is worked out once, where the body is dressed).
#[must_use]
pub fn weapon_in_hand<'a>(db: &'a RecordDb, character: &sf_character_bevy::Character, shown: Option<&sf_character_bevy::HeldProps>) -> Option<&'a Weapon> {
    held_weapon(db, character).or_else(|| first_weapon(db, shown?.props.iter().map(|p| &p.item)).map(|(_, w)| w))
}

/// What a character with the stats `sheet` and `condition` in its hand attacks with `w` for (module docs, "Attack"); without a sheet its
/// terms are 1.
#[must_use]
pub fn attack_stats(
    records: &DefenseRecords,
    (w, condition): (&Weapon, Option<&HeldCondition>),
    sheet: Option<(&Stats, &StatTable)>,
    params: &mw_combat::modern::ModernParams,
) -> mw_combat::modern::AttackStats {
    let (str_term, skill_term) = own_terms(records, crate::skill_use::weapon_skill(w.data.weapon_type), sheet, params);
    mw_combat::modern::AttackStats { weapon: WeaponStats { condition: HeldCondition::share_of(condition, &w.id), ..weapon_stats(w) }, str_term, skill_term }
}

/// What Strength and the stat `skill` of the sheet multiply a blow by; 1 each without a sheet.
#[must_use]
pub fn own_terms(records: &DefenseRecords, skill: &str, sheet: Option<(&Stats, &StatTable)>, params: &mw_combat::modern::ModernParams) -> (f32, f32) {
    let stat = |key: &str| sheet.and_then(|(s, t)| Some(s.view(t).modified(t.find(key)?)));
    let (base, mult) = records.strength;
    (stat("strength").map_or(1.0, |s| mw_combat::modern::str_term(s, base, mult)), stat(skill).map_or(1.0, |s| params.skill_term(s)))
}

/// The creature record a character shows (`None`: not a creature, or no such record).
fn creature_record<'a>(db: &'a RecordDb, character: &sf_character_bevy::Character) -> Option<&'a Creature> {
    let sf_character_bevy::Character::Record { kind, id, .. } = character else { return None };
    if ![mw_actors::CREATURE_KIND, mw_actors::LEVELED_CREATURE_KIND].contains(&&**kind) {
        return None;
    }
    db.get::<Creature>(&mw_actors::leveled_pick(db, id)?.1)
}

/// What each of a creature record's own attacks takes, least to most, and how well it aims.
#[must_use]
pub fn natural_attacks(creature: &Creature, fatigue_base: f32) -> NaturalAttacks {
    let d = &creature.data;
    #[allow(clippy::cast_precision_loss)] // small record numbers
    NaturalAttacks {
        ranges: [d.attack1, d.attack2, d.attack3].map(|(min, max)| (min as f32, max as f32)),
        accuracy: hit_term(d.combat as f32, d.agility as f32, d.luck as f32, fatigue_base),
    }
}

/// A body the rules' attack side is filled for.
type Fighting = (Entity, &'static Combatant, Option<&'static CombatSheet>, Option<&'static crate::combat::Wielded>, Option<&'static HeldCondition>, Has<PlayerBody>);

/// Each combatant's held weapon, a creature's own attacks and what Morrowind's rules read of the sheet in the rules' table (module docs,
/// "Attack", "Creatures", "Person"); none of the first two while its switch is off.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn refresh_attack(
    records: Res<DefenseRecords>,
    tuning: Option<Res<crate::combat::CombatTuning>>,
    (table, index): (Option<Res<StatTableRes>>, Option<Res<StatIndex>>),
    rules: Option<ResMut<crate::combat::ModernRules>>,
    (dressed, shown): (Dressed, Query<&sf_character_bevy::HeldProps>),
    fighters: Query<Fighting>,
    sheets: Query<&Stats>,
    mut stats: Local<Option<DefenseStats>>,
) {
    let Some(mut rules) = rules else { return };
    if rules.0.classic != records.classic {
        rules.0.classic = records.classic;
    }
    let (on, creatures) = tuning.map_or((false, false), |t| (t.weapon_damage, t.creature_damage));
    for (body, combatant, link, wielded, condition, player) in &fighters {
        let look = dressed.of(body).map(|(root, c)| (c, shown.get(root).ok()));
        let creature = look.and_then(|(c, _)| creature_record(&records.db, c));
        let weapon = match wielded {
            Some(w) => w.weapon.as_ref().and_then(|id| records.db.get::<Weapon>(id)),
            None => look.and_then(|(c, shown)| {
                let npc = matches!(c, sf_character_bevy::Character::Record { kind, .. } if &**kind == mw_actors::NPC_KIND);
                (npc || creature.is_some()).then(|| weapon_in_hand(&records.db, c, shown))?
            }),
        };
        let sheet = link.zip(index.as_ref()).and_then(|(l, i)| sheets.get(i.get(l.owner)?).ok()).zip(table.as_ref().map(|t| &*t.0));
        let switch = if creature.is_some() { creatures } else { on };
        let attack = weapon.filter(|_| switch).map(|w| attack_stats(&records, (w, condition), sheet, &rules.0.params));
        let person = sheet.map(|(sheet, table)| {
            let s = *stats.get_or_insert_with(|| DefenseStats::of(table));
            let view = sheet.view(table);
            let value = |i: Option<StatIdx>| i.map_or(0.0, |i| view.modified(i));
            let kind = match creature {
                None => Kind::Person,
                Some(c) if c.creature_flags.contains(CreatureFlags::BIPED) => Kind::Biped,
                Some(_) => Kind::Beast,
            };
            let shield = look.is_some_and(|(c, shown)| shield_in_hand(&records.db, c, shown).is_some());
            person_stats(&s, kind, player, weapon, shield, value, |skill| value(table.find(skill)))
        });
        let natural = creature.filter(|_| creatures).map(|c| natural_attacks(c, records.fatigue_base));
        let id = combatant.fighter.id;
        let is = rules.0.stats.get(&id);
        if is.and_then(|e| e.attack.as_ref()) != attack.as_ref() || is.and_then(|e| e.natural) != natural || is.and_then(|e| e.person.as_ref()) != person.as_ref() {
            let entry = rules.0.stats.entry(id).or_default();
            (entry.attack, entry.natural, entry.person) = (attack, natural, person);
        }
    }
}

/// One character's side of Morrowind's formulas (module docs, "Person"): `value` reads a stat of its sheet, `skill` one by name.
fn person_stats(
    s: &DefenseStats,
    kind: Kind,
    player: bool,
    weapon: Option<&Weapon>,
    shield: bool,
    value: impl Fn(Option<StatIdx>) -> f32,
    skill: impl Fn(&str) -> f32,
) -> PersonStats {
    use WeaponType::{MarksmanBow, MarksmanCrossbow, MarksmanThrown};
    let held = match weapon.map(|w| w.data.weapon_type) {
        None => Held::Nothing,
        Some(MarksmanBow | MarksmanCrossbow | MarksmanThrown) => Held::Launcher,
        Some(_) => Held::Weapon,
    };
    let (hand_to_hand, block) = (value(s.hand_to_hand), value(s.block));
    PersonStats {
        kind,
        player,
        held,
        shield: shield && held != Held::Launcher && !weapon.is_some_and(|w| mw_actors::held::two_handed(w.data.weapon_type)),
        skill: match weapon {
            // Whatever a creature strikes with, its Combat value aims it (`mwclass/creature.cpp` 288), as Block does.
            _ if kind != Kind::Person => block,
            Some(w) => skill(crate::skill_use::weapon_skill(w.data.weapon_type)),
            None => hand_to_hand,
        },
        hand_to_hand,
        block,
        strength: value(s.strength),
        endurance: value(s.endurance),
        agility: value(s.agility),
        luck: value(s.luck),
        sanctuary: value(s.sanctuary),
        encumbrance: mw_stats::normalized_encumbrance(value(s.encumbrance), value(s.capacity)),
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
    /// Luck and Sanctuary, with Agility, for a creature's hit chance.
    luck: Option<StatIdx>,
    sanctuary: Option<StatIdx>,
    endurance: Option<StatIdx>,
    block: Option<StatIdx>,
    hand_to_hand: Option<StatIdx>,
    encumbrance: Option<StatIdx>,
    capacity: Option<StatIdx>,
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
            luck: f("luck"),
            sanctuary: f("sanctuary"),
            endurance: f("endurance"),
            block: f("block"),
            hand_to_hand: f("handtohand"),
            encumbrance: table.role(Role::Encumbrance),
            capacity: table.role(Role::CarryCapacity),
        }
    }
}

/// The game settings the defence reads.
#[derive(Resource, Clone)]
pub struct DefenseRecords {
    pub(crate) db: Arc<RecordDb>,
    pub rules: EquipRules,
    /// `fWereWolfSilverWeaponDamageMult`.
    pub silver_mult: f32,
    /// `fDamageStrengthBase`, `fDamageStrengthMult`.
    strength: (f32, f32),
    /// `fFatigueBase`: what being rested multiplies both sides of the hit roll by.
    fatigue_base: f32,
    /// What Morrowind's own rules read.
    classic: ClassicParams,
}

impl DefenseRecords {
    #[must_use]
    pub fn new(db: Arc<RecordDb>, rules: EquipRules, silver_mult: f32) -> Self {
        // `OpenMW` `adjustWeaponDamage` (combat-adapter.md "Damage types"); the fallbacks are Morrowind.esm's values.
        let strength = (gmst(&db, "fDamageStrengthBase", 0.5), gmst(&db, "fDamageStrengthMult", 0.1));
        let fatigue_base = gmst(&db, "fFatigueBase", 1.25);
        let classic = ClassicParams::from_settings(|name, default| gmst(&db, name, default));
        Self { db, rules, silver_mult, strength, fatigue_base, classic }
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
    systems(app, DefenseRecords::new(db.clone(), EquipRules::from_db(&db), silver_mult));
}

/// [`add`] with these records (tests use an empty database).
pub fn systems(app: &mut App, records: DefenseRecords) {
    app.insert_resource(records)
        .add_systems(Update, dress_armour.after(crate::poise::redress_on_change))
        .add_systems(FixedUpdate, (refresh_defense, refresh_attack).chain().in_set(CombatSystems::Stats));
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
fn defend_stats(rules: &EquipRules, fatigue_base: f32, s: &DefenseStats, worn: impl IntoIterator<Item = WornPiece>, value: impl Fn(Option<StatIdx>) -> f32) -> DefendStats {
    let unarmored_skill = value(s.unarmored);
    let unarmored = (rules.unarmored_base1 * unarmored_skill) * (rules.unarmored_base2 * unarmored_skill);
    let pieces: Vec<(ArmourPart, f32)> = worn
        .into_iter()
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
        // `OpenMW` `CreatureStats::getEvasion`: Sanctuary counts in full, 100 at most.
        evasion: hit_term(0.0, value(s.agility), value(s.luck), fatigue_base) + value(s.sanctuary).min(100.0),
    }
}

/// Each combatant with a sheet gets its defence in the rules' table (module docs, "Defence").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::float_cmp)] // system parameters; the silver copy is set once
fn refresh_defense(
    records: Res<DefenseRecords>,
    table: Option<Res<StatTableRes>>,
    index: Option<Res<StatIndex>>,
    rules: Option<ResMut<crate::combat::ModernRules>>,
    fighters: Query<(Entity, &Combatant, &CombatSheet, Option<&WornArmour>)>,
    (dressed, shown): (Dressed, Query<&sf_character_bevy::HeldProps>),
    sheets: Query<&Stats>,
    mut stats: Local<Option<DefenseStats>>,
) {
    let Some(mut rules) = rules else { return };
    if rules.0.params.silver_mult != records.silver_mult {
        rules.0.params.silver_mult = records.silver_mult;
    }
    let (Some(table), Some(index)) = (table, index) else { return };
    let s = *stats.get_or_insert_with(|| DefenseStats::of(&table.0));
    for (body, combatant, link, worn) in &fighters {
        let Some(sheet) = index.get(link.owner).and_then(|e| sheets.get(e).ok()) else { continue };
        let view = sheet.view(&table.0);
        // The shield of a record's own loadout is not among what it wears; one that is counts once (`armour_rating`).
        let shield = dressed.of(body).and_then(|(root, c)| shield_in_hand(&records.db, c, shown.get(root).ok()));
        let pieces = worn.map(|w| &w.0).into_iter().flatten().copied().chain(shield.map(|a| piece_of(&records.rules, a)));
        let defend = defend_stats(&records.rules, records.fatigue_base, &s, pieces, |i| i.map_or(0.0, |i| view.modified(i)));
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
            luck: None,
            sanctuary: None,
            endurance: None,
            block: None,
            hand_to_hand: None,
            encumbrance: None,
            capacity: None,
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
        let d = defend_stats(&rules(), 1.25, &stats(), worn, |i| i.map_or(0.0, |i| values[usize::from(i.0)]));
        assert!((d.armor_rating - 26.56).abs() < 1e-4, "{d:?}");
        assert_eq!(d.resist, vec![(FIRE, 20.0)]);
        assert!((d.resist_normal + 25.0).abs() < 1e-6);
        let bare = defend_stats(&rules(), 1.25, &stats(), [], |i| i.map_or(0.0, |i| values[usize::from(i.0)]));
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
