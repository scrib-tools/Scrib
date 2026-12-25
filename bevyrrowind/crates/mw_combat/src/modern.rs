//! Morrowind's modern combat rules (C13a; `docs/specs/combat-adapter.md` "Damage types, armour and
//! resistances", "Swing types", "Poise (modern)" hit poise, "Skill mapping"): `sf_combat::StandardRules`
//! with a per-character stats table the record mapping fills (C13b).
//!
//! - **Physical damage**: `max[swing] × condition × str_term × skill_term × mv × strength`. `swing` is the
//!   hit row's `kind` (chop / slash / thrust) when the weapon offers it (its max ≥ [`DIR_MIN_FRAC`] × the
//!   best max), else the weapon's best ("always use best attack" as a rule). The max, not a roll: modern
//!   has no hit roll. A creature's own attack (a hit row of `kind` `attack1`..`attack3`) deals a value inside that range of
//!   its record, picked by the swing's luck, no Strength or skill term ([`NaturalAttacks`]). Without the attacker's stats, the fighter's `offense.attack` as in `StandardRules`.
//! - **Armour** (physical only): absorb `.absorb_max × AR / (AR + .ar_half)` ([`armour_absorb`]); without
//!   the defender's stats, its flat `defense.absorb` on every type as in `StandardRules`.
//! - **Resistances** ([`resist_mult`]: `1 − clamp(resist − weakness, −100, 100) / 100`): Resist Normal
//!   Weapons on physical damage from a normal weapon (`OpenMW` `isNormalWeapon` / `resistNormalWeapon`,
//!   `apps/openmw/mwmechanics/combat.cpp` 180-207); a typed entry's own resistance (fire, frost, ...). Silver
//!   on a werewolf × `fWereWolfSilverWeaponDamageMult` (`combat.cpp` 209-222; [`ModernParams::silver_mult`],
//!   the record value, set by the mapping).
//! - **Hit poise** (unguarded): the row's `poise × armor` × `(weight / .ref_weight)^.weight_exp` × the
//!   swing's direction factor × `.blunt_mult` for blunt weapons. A weapon of weight 0 (fists) keeps factor 1.
//! - Guarded hits, costs, regeneration and starts are `StandardRules`'.
//! - Not here: the charge multiplier on heavy rows (C3b, the charged heavy), stamina by weapon weight, the
//!   weapon's feel class (C29w), on-strike enchantments (C13c).

use std::collections::HashMap;

use sf_action::{ActionClass, CharacterId, TagId};
use sf_combat::{CombatRules, Contact, DamagePacket, DamageType, Fighter, Outcome, PoolDelta, RegenState, ShotPower, StandardRules, Swing, SwingPlan, add_capped, packet_sum};
use sf_tunables::{Def, Net, Source, Unit, def};

use crate::poise::ArmourPart;

/// Damage types (the sheets' ids; a sheet's default is `physical`).
pub const PHYSICAL: DamageType = DamageType::of("physical");
pub const FIRE: DamageType = DamageType::of("fire");
pub const FROST: DamageType = DamageType::of("frost");
pub const SHOCK: DamageType = DamageType::of("shock");
pub const POISON: DamageType = DamageType::of("poison");
pub const MAGICKA: DamageType = DamageType::of("magicka");

pub const ABSORB_MAX: Def<f32> = def!(float "mw.combat.armor.absorb_max" = 0.8)
    .range(0.0, 1.0)
    .help("Modern armour: the most physical damage armour can absorb (share)")
    .source(Source::Reference("Skyrim 80 % armour cap (combat-adapter.md C13)"))
    .net(Net::Gameplay);

pub const AR_HALF: Def<f32> = def!(float "mw.combat.armor.ar_half" = 60.0)
    .range(10.0, 200.0)
    .help("Modern armour: the armour rating that absorbs half of absorb_max")
    .source(Source::Reference("Veloren p / (60 + p) protection curve (combat-adapter.md C13)"))
    .net(Net::Gameplay);

pub const DIR_MIN_FRAC: Def<f32> = def!(float "mw.combat.dir_min_frac" = 0.5)
    .range(0.0, 1.0)
    .help("Swing types: a weapon offers a chop/slash/thrust whose max reaches this share of its best max; else the best plays")
    .net(Net::Gameplay);

pub const SKILL_DMG_BASE: Def<f32> = def!(float "mw.combat.skill_dmg_base" = 0.75)
    .range(0.0, 2.0)
    .help("Weapon skill damage term at skill 0 (1 at skill 50 with the default per-point)")
    .net(Net::Gameplay);

pub const SKILL_DMG_PER: Def<f32> = def!(float "mw.combat.skill_dmg_per" = 0.005)
    .range(0.0, 0.05)
    .help("Weapon skill damage term per skill point")
    .net(Net::Gameplay);

pub const REF_WEIGHT: Def<f32> = def!(float "mw.combat.poise.ref_weight" = 20.0)
    .range(1.0, 100.0)
    .help("Hit poise: the weapon weight that deals the row's poise as authored (a longsword)")
    .net(Net::Gameplay);

pub const WEIGHT_EXP: Def<f32> = def!(float "mw.combat.poise.weight_exp" = 0.5)
    .range(0.0, 1.0)
    .help("Hit poise: exponent of weight / ref_weight (0.5: dagger ~0.45, warhammer ~1.7)")
    .net(Net::Gameplay);

pub const CHOP_POISE: Def<f32> = def!(float "mw.combat.poise.chop" = 1.2)
    .range(0.5, 2.0)
    .help("Hit poise multiplier of a chop")
    .net(Net::Gameplay);

pub const SLASH_POISE: Def<f32> = def!(float "mw.combat.poise.slash" = 1.0)
    .range(0.5, 2.0)
    .help("Hit poise multiplier of a slash")
    .net(Net::Gameplay);

pub const THRUST_POISE: Def<f32> = def!(float "mw.combat.poise.thrust" = 0.8)
    .range(0.5, 2.0)
    .help("Hit poise multiplier of a thrust")
    .net(Net::Gameplay);

pub const BLUNT_MULT: Def<f32> = def!(float "mw.combat.poise.blunt_mult" = 1.25)
    .range(1.0, 2.0)
    .help("Hit poise multiplier of a blunt weapon")
    .source(Source::Reference("Veloren Crushing (combat-veloren.md)"))
    .net(Net::Gameplay);

/// `mw.combat.weapon_damage.enabled`: the held weapon's record decides the damage of a hit.
pub const WEAPON_DAMAGE: Def<bool> = def!(bool "mw.combat.weapon_damage.enabled" = true)
    .help("A hit deals the held weapon's own chop, slash or thrust damage (with Strength, skill and weight); off: every weapon deals the same flat 10")
    .net(Net::Gameplay);

/// `mw.combat.creature_damage.enabled`: a creature's record decides what its own attacks take.
pub const CREATURE_DAMAGE: Def<bool> = def!(bool "mw.combat.creature_damage.enabled" = true)
    .help("A creature's bite or claw deals its record's own attack damage (a rat a little, a daedroth a lot); off: every creature deals the same flat 10")
    .net(Net::Gameplay);

/// `mw.combat.creature_limbs.enabled`: creatures are hit on their own limbs, people always are.
pub const CREATURE_LIMBS: Def<bool> = def!(bool "mw.combat.creature_limbs.enabled" = false)
    .help("A creature is hit on its own limbs as it moves; off: on one upright capsule around its body, larger than a low creature. Read when a kind of creature first appears: restart to compare")
    .net(Net::Gameplay);

/// How much of the original's hit roll weakens a creature's blow ([`ModernParams::creature_share`]).
pub const HIT_ROLL: Def<f32> = def!(float "mw.combat.creature_damage.hit_roll" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("The original's creatures miss by a dice roll and their damage counts on it; ours always land. 1: a blow is worth its damage times that chance (combat skill, Agility and Luck against yours); 0: always the full damage")
    .source(Source::Reference("OpenMW mwmechanics/combat.cpp getHitChance, commit f1e92f59"))
    .net(Net::Gameplay);

/// The modern rules' tunables, for live registration.
pub const TUNABLES: [&Def<f32>; 12] = [
    &ABSORB_MAX,
    &AR_HALF,
    &DIR_MIN_FRAC,
    &SKILL_DMG_BASE,
    &SKILL_DMG_PER,
    &REF_WEIGHT,
    &WEIGHT_EXP,
    &CHOP_POISE,
    &SLASH_POISE,
    &THRUST_POISE,
    &BLUNT_MULT,
    &HIT_ROLL,
];

/// A hit row's swing type (its `kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwingType {
    Chop,
    Slash,
    Thrust,
}

impl SwingType {
    pub const ALL: [Self; 3] = [Self::Chop, Self::Slash, Self::Thrust];

    /// The swing type a row's `kind` names (`chop`, `slash`, `thrust`); `None` for any other kind.
    #[must_use]
    pub fn of_kind(kind: TagId) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.tag() == kind)
    }

    /// The row kind tag.
    #[must_use]
    pub fn tag(self) -> TagId {
        match self {
            Self::Chop => TagId::of("chop"),
            Self::Slash => TagId::of("slash"),
            Self::Thrust => TagId::of("thrust"),
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// A weapon's numbers (record values; fists from Hand To Hand).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponStats {
    /// Record (min, max) damage per swing type: chop, slash, thrust.
    pub ranges: [(f32, f32); 3],
    /// Condition / max condition, 0..1 (1: unbreakable, fists).
    pub condition: f32,
    /// Record weight (0: fists).
    pub weight: f32,
    pub blunt: bool,
    /// Not silver, magical or enchanted: Resist Normal Weapons applies.
    pub normal: bool,
    pub silver: bool,
}

/// [`sf_combat::ShotPower::traits`]: a normal weapon, a silver one.
pub const NORMAL: u32 = 1;
pub const SILVER: u32 = 2;

impl WeaponStats {
    /// Its [`NORMAL`] and [`SILVER`] bits.
    #[must_use]
    pub fn traits(&self) -> u32 {
        (u32::from(self.normal) * NORMAL) | (u32::from(self.silver) * SILVER)
    }

    /// The record max of a swing type.
    #[must_use]
    pub fn max(&self, t: SwingType) -> f32 {
        self.ranges[t.index()].1
    }

    /// The record's least and most damage of a swing type.
    #[must_use]
    pub fn range(&self, t: SwingType) -> (f32, f32) {
        self.ranges[t.index()]
    }

    /// The best swing type (the largest max; the first on ties: chop, slash, thrust).
    #[must_use]
    pub fn best(&self) -> SwingType {
        SwingType::ALL.into_iter().fold(SwingType::Chop, |b, t| if self.max(t) > self.max(b) { t } else { b })
    }

    /// Does the weapon offer `t` (its max reaches `min_frac` × the best max)?
    #[must_use]
    pub fn offers(&self, t: SwingType, min_frac: f32) -> bool {
        self.max(t) >= min_frac * self.max(self.best())
    }

    /// The swing type a move of `t` deals: `t` when offered, else the best.
    #[must_use]
    pub fn swing(&self, t: SwingType, min_frac: f32) -> SwingType {
        if self.offers(t, min_frac) { t } else { self.best() }
    }
}

/// What each of a creature's own attacks takes, least to most: its record's `attack1`, `attack2`, `attack3`. The hit row's
/// `kind` names which one a move deals.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NaturalAttacks {
    pub ranges: [(f32, f32); 3],
    /// Its side of the original's hit roll, in points of 100 ([`hit_term`] with its combat skill).
    pub accuracy: f32,
}

impl NaturalAttacks {
    /// The attack a row of `kind` is, 0 to 2.
    fn index_of(kind: TagId) -> Option<usize> {
        ["attack1", "attack2", "attack3"].iter().position(|name| TagId::of(name) == kind)
    }

    /// The swing a creature's row of `kind` is with a weapon in hand: its three attacks are the chop, the slash and the thrust
    /// (`mwclass/creature.cpp` 258).
    #[must_use]
    pub fn swing_of(kind: TagId) -> Option<SwingType> {
        Some(SwingType::ALL[Self::index_of(kind)?])
    }

    /// The damage of a row of `kind` at `luck` (`0..1`); `None` for any other kind. `OpenMW` deals
    /// `min + (max - min) x strength` (`mwclass/creature.cpp` 315) and its AI draws an even strength per attack
    /// (`mwmechanics/aicombat.cpp` 673, commit 47de293c). A range the record leaves at 0 takes its best one: the rig
    /// plays an attack the record has no number for.
    #[must_use]
    pub fn damage(&self, kind: TagId, luck: f32) -> Option<f32> {
        let own = self.ranges[Self::index_of(kind)?];
        let (min, max) = if own.1 > 0.0 { own } else { self.ranges.into_iter().fold((0.0, 0.0), |b, r| if r.1 > b.1 { r } else { b }) };
        Some(min + (max - min) * luck.clamp(0.0, 1.0))
    }
}

/// What an attacker brings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttackStats {
    pub weapon: WeaponStats,
    /// [`str_term`] of its Strength.
    pub str_term: f32,
    /// [`ModernParams::skill_term`] of its weapon skill.
    pub skill_term: f32,
}

/// What a defender brings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DefendStats {
    /// Morrowind's armour rating (skill-adjusted, condition-weighted, with Shield).
    pub armor_rating: f32,
    /// Resistance minus weakness per damage type, in points (fire, frost, ...).
    pub resist: Vec<(DamageType, f32)>,
    /// Resist minus Weakness to Normal Weapons, in points.
    pub resist_normal: f32,
    /// Silver weapons deal [`ModernParams::silver_mult`].
    pub werewolf: bool,
    /// Its side of the original's hit roll, in points of 100 ([`hit_term`] without a skill).
    pub evasion: f32,
}

impl DefendStats {
    /// The points against `ty` (0 without an entry).
    #[must_use]
    pub fn resist_of(&self, ty: DamageType) -> f32 {
        self.resist.iter().find(|(t, _)| *t == ty).map_or(0.0, |(_, p)| *p)
    }
}

/// One character's entry in the stats table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CombatStats {
    /// The weapon in hand. A creature's own rows strike with it by Morrowind's rules only ([`crate::classic`]).
    pub attack: Option<AttackStats>,
    /// A creature's own attacks, for the hits no weapon deals.
    pub natural: Option<NaturalAttacks>,
    pub defend: Option<DefendStats>,
    /// The attributes the hit push reads ([`crate::push`]), attacker and defender side.
    pub body: Option<crate::push::BodyStats>,
    /// What Morrowind's own rules read of it, on both sides; `None`: it always hits and is hit, never blocks, never falls.
    pub person: Option<crate::classic::PersonStats>,
}

/// One side of the original's hit roll, rested: `(skill + Agility / 5 + Luck / 10) x fFatigueBase` (`OpenMW` `getHitChance`,
/// `mwmechanics/combat.cpp` 316, commit f1e92f59; the defender's `getEvasion` is the same without a skill). The chance in
/// percent is the attacker's minus the defender's.
#[must_use]
pub fn hit_term(skill: f32, agility: f32, luck: f32, fatigue_base: f32) -> f32 {
    (skill + agility / 5.0 + luck / 10.0) * fatigue_base
}

/// Morrowind's Strength damage term: `base + Strength × mult × 0.1` (`OpenMW` `adjustWeaponDamage`,
/// `combat.cpp` 452-476; GMSTs `fDamageStrengthBase`, `fDamageStrengthMult`: 1 at Strength 50 in vanilla).
#[must_use]
pub fn str_term(strength: f32, base: f32, mult: f32) -> f32 {
    base + strength * mult * 0.1
}

/// Morrowind's armour rating of a body (`OpenMW` `Npc::getArmorRating`, `apps/openmw/mwclass/npc.cpp`
/// 1025-1080 via combat-adapter.md): each slot of a full set ([`ArmourPart::FULL_SET`]) takes the next worn
/// piece of its part (its effective rating: skill-adjusted, condition-weighted) or `unarmored` when bare,
/// weighted by [`ArmourPart::share`]. Pieces past a part's slots count nothing.
#[must_use]
pub fn armour_rating(pieces: &[(ArmourPart, f32)], unarmored: f32) -> f32 {
    let mut used = vec![false; pieces.len()];
    ArmourPart::FULL_SET
        .iter()
        .map(|&part| {
            let piece = pieces.iter().enumerate().find(|(i, (p, _))| *p == part && !used[*i]);
            let rating = piece.map_or(unarmored, |(i, (_, r))| {
                used[i] = true;
                *r
            });
            part.share() * rating
        })
        .sum()
}

/// The damage multiplier of `points` of resistance (minus weakness): `1 − clamp(points, −100, 100) / 100`.
#[must_use]
pub fn resist_mult(points: f32) -> f32 {
    1.0 - points.clamp(-100.0, 100.0) / 100.0
}

/// The modern rules' values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModernParams {
    pub absorb_max: f32,
    pub ar_half: f32,
    pub dir_min_frac: f32,
    pub skill_dmg_base: f32,
    pub skill_dmg_per: f32,
    pub ref_weight: f32,
    pub weight_exp: f32,
    /// Hit poise per swing type: chop, slash, thrust.
    pub dir_poise: [f32; 3],
    pub blunt_mult: f32,
    /// [`HIT_ROLL`].
    pub hit_roll: f32,
    /// The hit push ([`crate::push`]).
    pub push: crate::push::PushParams,
    /// `fWereWolfSilverWeaponDamageMult` (a record value: 1 until the mapping sets it).
    pub silver_mult: f32,
}

impl Default for ModernParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl ModernParams {
    /// From `read` (the tunables store's live values); `silver_mult` 1.
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            absorb_max: read(&ABSORB_MAX),
            ar_half: read(&AR_HALF),
            dir_min_frac: read(&DIR_MIN_FRAC),
            skill_dmg_base: read(&SKILL_DMG_BASE),
            skill_dmg_per: read(&SKILL_DMG_PER),
            ref_weight: read(&REF_WEIGHT),
            weight_exp: read(&WEIGHT_EXP),
            dir_poise: [read(&CHOP_POISE), read(&SLASH_POISE), read(&THRUST_POISE)],
            blunt_mult: read(&BLUNT_MULT),
            hit_roll: read(&HIT_ROLL),
            push: crate::push::PushParams::from_values(&read),
            silver_mult: 1.0,
        }
    }

    /// What a creature's blow is worth of its record's damage: the original's hit chance, so that over a fight it takes as
    /// much as the original's bites and misses together. Our blows land when they touch, no dice.
    #[must_use]
    pub fn creature_share(&self, accuracy: f32, evasion: f32) -> f32 {
        1.0 - self.hit_roll * (1.0 - ((accuracy - evasion) / 100.0).clamp(0.0, 1.0))
    }

    /// The share of physical damage an armour rating absorbs: `absorb_max × AR / (AR + ar_half)`.
    #[must_use]
    pub fn armour_absorb(&self, armor_rating: f32) -> f32 {
        let ar = armor_rating.max(0.0);
        (self.absorb_max * ar / (ar + self.ar_half.max(f32::EPSILON))).clamp(0.0, 1.0)
    }

    /// The weapon skill damage term: `skill_dmg_base + skill_dmg_per × skill`.
    #[must_use]
    pub fn skill_term(&self, skill: f32) -> f32 {
        self.skill_dmg_base + self.skill_dmg_per * skill
    }

    /// The hit poise multiplier of a weapon swinging `t`.
    #[must_use]
    pub fn poise_mult(&self, weapon: &WeaponStats, t: SwingType) -> f32 {
        let weight = if weapon.weight > 0.0 { (weapon.weight / self.ref_weight.max(f32::EPSILON)).powf(self.weight_exp) } else { 1.0 };
        let blunt = if weapon.blunt { self.blunt_mult } else { 1.0 };
        weight * self.dir_poise[t.index()] * blunt
    }
}

/// Whose formulas decide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RuleSet {
    /// Morrowind's own ([`crate::classic`]).
    #[default]
    Morrowind,
    /// This module's.
    Modern,
}

impl RuleSet {
    /// The choices of [`RULES`], the default first.
    // content: code (each is a set of formulas in this crate)
    pub const NAMES: &[&str] = &["morrowind", "modern"];

    /// The set of a choice's name; an unknown one: the default.
    #[must_use]
    pub fn of(name: &str) -> Self {
        if name == Self::NAMES[1] { Self::Modern } else { Self::Morrowind }
    }
}

/// `mw.combat.rules`: the player's option "Combat rules"; the next blow, swing and rest go by it.
pub const RULES: Def<&'static str> = def!(choice "mw.combat.rules" = "morrowind")
    .choices(RuleSet::NAMES)
    .help("Whose formulas decide damage, blocking, knockdowns and fatigue. morrowind: the original's (attributes, skill, weapon), without its misses; modern: ours")
    .net(Net::Gameplay);

/// `StandardRules` with Morrowind's numbers (module docs), or Morrowind's own rules, by `set`.
#[derive(Clone, Debug, Default)]
pub struct ModernRules {
    pub set: RuleSet,
    pub standard: StandardRules,
    /// The modern set's; both sets take poise and push from it.
    pub params: ModernParams,
    /// Morrowind's game settings.
    pub classic: crate::classic::ClassicParams,
    /// The slider of Morrowind's set, -100 (easiest) to 100; the modern set leaves the difficulty to the engine.
    pub difficulty: f32,
    /// [`crate::classic::HIT_ROLL`].
    pub hit_roll: bool,
    /// Per character; a missing entry (or half) falls back to the fighter's own numbers.
    pub stats: HashMap<CharacterId, CombatStats>,
}

impl ModernRules {
    /// By `set`, nobody known.
    #[must_use]
    pub fn of(set: RuleSet) -> Self {
        Self { set, ..Self::default() }
    }

    /// The damage multiplier on `ty` for this attacker and defender: armour and resistances (1 without the
    /// defender's stats: its flat absorb is already in the total).
    fn type_mult(&self, ty: DamageType, traits: u32, defend: Option<&DefendStats>) -> f32 {
        let Some(d) = defend else { return 1.0 };
        if ty != PHYSICAL {
            return resist_mult(d.resist_of(ty));
        }
        let mut mult = 1.0 - self.params.armour_absorb(d.armor_rating);
        if traits & NORMAL != 0 {
            mult *= resist_mult(d.resist_normal);
        }
        if traits & SILVER != 0 && d.werewolf {
            mult *= self.params.silver_mult;
        }
        mult
    }

    /// The swing type that a row of `kind` deals with the weapon in hand; `None`: no weapon strikes.
    pub(crate) fn swing_of(&self, attack: Option<&AttackStats>, kind: TagId) -> Option<SwingType> {
        Some(attack?.weapon.swing(SwingType::of_kind(kind)?, self.params.dir_min_frac))
    }

    /// A blow of `damage` with the attacker's poise and push; `swing` as [`Self::swing_of`].
    pub(crate) fn blow(&self, damage: f32, attack: Option<&AttackStats>, swing: Option<SwingType>) -> ShotPower {
        ShotPower {
            damage,
            poise: attack.zip(swing).map_or(1.0, |(a, t)| self.params.poise_mult(&a.weapon, t)),
            skill: attack.map_or(1.0, |a| a.skill_term),
            traits: attack.filter(|_| swing.is_some()).map_or(0, |a| a.weapon.traits()),
            accuracy: None,
        }
    }

    /// What a shot of `ammo` is worth as it leaves `launcher` in `shooter`'s hand, by the rules that hold now.
    #[must_use]
    pub fn shot_power(&self, shooter: &Fighter, launcher: &AttackStats, ammo: &WeaponStats, strength: f32) -> ShotPower {
        let modern = crate::ranged::power(launcher, ammo, strength, &self.params);
        match self.set {
            RuleSet::Modern => modern,
            RuleSet::Morrowind => {
                let by = self.stats.get(&shooter.id).and_then(|s| s.person.as_ref());
                self.classic.shot_power(by.map(|b| (b, self.classic.fatigue_term(shooter))), launcher, ammo, strength, modern.poise)
            }
        }
    }

    /// What a raised guard lets through; 1 without one.
    #[allow(clippy::unused_self)]
    pub(crate) fn guard_share(&self, c: &Contact, defender: &Fighter) -> f32 {
        if c.defender_state.guarded { 1.0 - defender.defense.guard_absorb.clamp(0.0, 1.0) } else { 1.0 }
    }

    pub(crate) fn push(&self, c: &Contact, blow: &ShotPower, defender: &Fighter) -> f32 {
        let stamina = defender.vitals.stamina;
        self.params.push.push(&crate::push::Blow {
            mv: c.mv * c.strength,
            weapon: blow.poise,
            skill_term: blow.skill,
            attacker: self.stats.get(&c.attacker).and_then(|s| s.body),
            defender: self.stats.get(&c.defender).and_then(|s| s.body),
            stamina: if stamina.max > 0.0 { stamina.cur / stamina.max } else { 1.0 },
        })
    }

    /// The outcome of a contact that deals `damage`, with the poise, the push and the raised guard's cost.
    pub(crate) fn landed(&self, c: &Contact, defender: &Fighter, blow: &ShotPower, damage: DamagePacket, (raw, absorbed): (f32, f32)) -> Outcome {
        let health = -packet_sum(&damage);
        let push = self.push(c, blow, defender);
        if !c.defender_state.guarded {
            let poise = -(c.poise * c.armor * blow.poise).max(0.0);
            return Outcome { landed: true, defender: PoolDelta { health, stamina: 0.0, poise }, damage, push, raw, absorbed, ..Outcome::miss() };
        }
        let stamina = self.standard.guard_stamina_damage(c.guard_damage, defender);
        let guard_break = defender.vitals.stamina.cur - stamina <= 0.0;
        Outcome { landed: true, defender: PoolDelta { health, stamina: -stamina, poise: 0.0 }, guarded: true, guard_break, damage, push, raw, absorbed, ..Outcome::miss() }
    }

    fn modern_contact(&self, c: &Contact, attacker: &Fighter, defender: &Fighter) -> Outcome {
        let attack = self.stats.get(&c.attacker).and_then(|s| s.attack.as_ref());
        let defend = self.stats.get(&c.defender).and_then(|s| s.defend.as_ref());
        // A shot brings its own numbers, whatever its shooter holds or is by now; only a blow asks for the attacker's.
        let blow = c.shot.unwrap_or_else(|| {
            let swing = self.swing_of(attack, c.kind);
            let base = if let (Some(a), Some(t)) = (attack, swing) {
                a.weapon.max(t) * a.weapon.condition * a.str_term * a.skill_term
            } else {
                let natural = self.stats.get(&c.attacker).and_then(|s| s.natural).and_then(|n| {
                    let share = defend.map_or(1.0, |d| self.params.creature_share(n.accuracy, d.evasion));
                    Some(n.damage(c.kind, c.luck)? * share)
                });
                natural.unwrap_or(attacker.offense.attack)
            };
            self.blow(base * c.strength, attack, swing)
        });
        // What the weapon did, before anything of the defender's.
        let dealt = blow.damage * c.mv;
        let mut total = dealt;
        let flat = defender.defense.absorb.clamp(0.0, 1.0);
        if defend.is_none() {
            // `StandardRules`' flat absorb, in its order (no stats = exactly its numbers).
            total *= 1.0 - flat;
        }
        let through = self.guard_share(c, defender);
        total *= through;
        // What the armour takes off a type; resistances are not its work.
        let armour = |ty| defend.map_or(flat, |d| if ty == PHYSICAL { self.params.armour_absorb(d.armor_rating) } else { 0.0 });
        let (mut raw, mut absorbed) = (0.0, 0.0);
        let mut damage = DamagePacket::new();
        for &(ty, ratio) in c.damage.parts() {
            raw += (dealt * ratio).max(0.0);
            absorbed += (dealt * ratio * through * armour(ty)).max(0.0);
            add_capped(&mut damage, ty, (total * ratio * self.type_mult(ty, blow.traits, defend)).max(0.0));
        }
        self.landed(c, defender, &blow, damage, (raw, absorbed))
    }
}

impl CombatRules for ModernRules {
    fn begin_swing(&self, swing: &Swing<'_>) -> SwingPlan {
        self.standard.begin_swing(swing)
    }

    fn resolve_contact(&self, c: &Contact, attacker: &Fighter, defender: &Fighter) -> Outcome {
        match self.set {
            RuleSet::Morrowind => self.classic_contact(c, attacker, defender),
            RuleSet::Modern => self.modern_contact(c, attacker, defender),
        }
    }

    fn can_start(&self, who: &Fighter, class: ActionClass) -> bool {
        match self.set {
            RuleSet::Morrowind => self.classic_can_start(who, class),
            RuleSet::Modern => self.standard.can_start(who, class),
        }
    }

    fn cost(&self, who: &Fighter, paid: sf_combat::Paid, base: f32, strength: f32) -> PoolDelta {
        match self.set {
            RuleSet::Morrowind => self.classic_cost(who, paid, base, strength),
            RuleSet::Modern => self.standard.cost(who, paid, base, strength),
        }
    }

    fn own_difficulty(&self) -> bool {
        self.set == RuleSet::Morrowind
    }

    fn regen(&self, who: &Fighter, state: RegenState) -> PoolDelta {
        match self.set {
            RuleSet::Morrowind => self.classic_regen(who, state),
            RuleSet::Modern => self.standard.regen(who, state),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use sf_action::RuleKey;
    use sf_combat::{DamageSplit, DefenderState, HitMask, Side};

    const A: CharacterId = CharacterId(1);
    const D: CharacterId = CharacterId(2);

    fn fighters() -> (Fighter, Fighter) {
        let sheet = sf_combat::load(&crate::SWORD_1H, &crate::tests::first_candidates).expect("sword_1h compiles");
        (crate::fighter(A, &sheet, 100.0, 200.0, (0.3, 1.8), true), crate::fighter(D, &sheet, 100.0, 200.0, (0.3, 1.8), true))
    }

    fn contact(kind: &str, damage: DamageSplit, guarded: bool) -> Contact {
        Contact {
            attacker: A,
            defender: D,
            move_key: RuleKey::of("test.light1"),
            hit: 0,
            strength: 0.5,
            kind: TagId::of(kind),
            mv: 1.5,
            damage,
            poise: 20.0,
            armor: 1.0,
            flags: HitMask(0),
            guard_damage: 20.0,
            point: Vec3::ZERO,
            region: None,
            direction: Vec3::Z,
            side: Side::Front,
            defender_state: DefenderState { guarded, ..DefenderState::default() },
            luck: 0.25,
            drawn: None,
            facing: Vec3::Z,
            shot: None,
        }
    }

    /// A longsword-like weapon: chop 10, slash 8, thrust 3 (refused at 0.5 x 10), half condition, weight 20.
    fn sword() -> WeaponStats {
        WeaponStats { ranges: [(1.0, 10.0), (1.0, 8.0), (1.0, 3.0)], condition: 0.5, weight: 20.0, blunt: false, normal: true, silver: false }
    }

    /// Attacker: the sword, `str_term` 1.2, `skill_term` 1; defender: AR 60 (absorb 0.4), Resist Normal Weapons 50,
    /// fire 25.
    fn rules(weapon: WeaponStats, werewolf: bool) -> ModernRules {
        let mut r = ModernRules::of(RuleSet::Modern);
        r.stats.insert(A, CombatStats { attack: Some(AttackStats { weapon, str_term: 1.2, skill_term: 1.0 }), ..Default::default() });
        let defend = DefendStats { armor_rating: 60.0, resist: vec![(FIRE, 25.0)], resist_normal: 50.0, werewolf, evasion: 0.0 };
        r.stats.insert(D, CombatStats { defend: Some(defend), ..Default::default() });
        r
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    /// A creature's own attack deals its record's range for that attack, the best one where the record has none; another
    /// kind and a creature without numbers deal the flat attack.
    #[test]
    fn a_creatures_attack_deals_a_value_inside_its_records_range() {
        let (a, d) = fighters();
        let mut r = ModernRules::of(RuleSet::Modern);
        let deals = |r: &ModernRules, kind: &str| -r.resolve_contact(&contact(kind, DamageSplit::single(PHYSICAL), false), &a, &d).defender.health / (1.5 * 0.5);
        let flat = deals(&r, "attack1");
        r.stats.insert(A, CombatStats { natural: Some(NaturalAttacks { ranges: [(3.0, 3.0), (1.0, 9.0), (0.0, 0.0)], accuracy: 0.0 }), ..Default::default() });
        let near = |x: f32, y: f32| (x - y).abs() < 1e-3;
        assert!(near(deals(&r, "attack1") / flat, 3.0 / a.offense.attack), "{} of {flat}", deals(&r, "attack1"));
        assert!(near(deals(&r, "attack2") / flat, 3.0 / a.offense.attack), "1 + 8 x the swing's luck of 0.25");
        assert!(near(deals(&r, "attack3") / flat, 3.0 / a.offense.attack), "no number of its own: the best");
        assert!(near(deals(&r, "chop"), flat));
        let bite = r.stats[&A].natural.unwrap();
        let of = |luck| bite.damage(TagId::of("attack2"), luck).unwrap();
        assert!(near(of(0.0), 1.0) && near(of(1.0), 9.0));
        // Over many swings: even over the range, not the top of it.
        let swings: Vec<f32> = (0..2000).map(|t| of(sf_combat::swing_luck(A, sf_action::Tick(t * 37)))).collect();
        let mean = swings.iter().sum::<f32>() / 2000.0;
        assert!((mean - 5.0).abs() < 0.3, "{mean}");
        assert!(swings.iter().any(|d| *d < 1.5) && swings.iter().any(|d| *d > 8.5));
    }

    /// A rat's numbers against a new character: the bite is worth the share of bites that landed in the original.
    #[test]
    fn a_creatures_blow_is_worth_its_chance_to_hit() {
        let (a, d) = fighters();
        let deals = |r: &ModernRules| -r.resolve_contact(&contact("attack1", DamageSplit::single(PHYSICAL), false), &a, &d).defender.health;
        let mut r = ModernRules::of(RuleSet::Modern);
        let bite = NaturalAttacks { ranges: [(8.0, 8.0); 3], accuracy: hit_term(40.0, 50.0, 50.0, 1.25) };
        r.stats.insert(A, CombatStats { natural: Some(bite), ..Default::default() });
        let evasion = hit_term(0.0, 40.0, 40.0, 1.25);
        assert!(close(bite.accuracy, 68.75) && close(evasion, 15.0));
        r.stats.insert(D, CombatStats { defend: Some(DefendStats { evasion, ..Default::default() }), ..Default::default() });
        let share = |r: &mut ModernRules, on: f32| {
            r.params.hit_roll = on;
            deals(r)
        };
        let full = share(&mut r, 0.0);
        assert!((share(&mut r, 1.0) / full - 0.5375).abs() < 1e-4 && (share(&mut r, 0.5) / full - 0.768_75).abs() < 1e-4);
        assert!(close(r.params.creature_share(300.0, 15.0), 1.0), "a strong beast never misses");
        assert!(close(ModernParams::default().creature_share(10.0, 15.0), 0.0));
    }

    #[test]
    fn terms() {
        assert!(close(str_term(50.0, 0.5, 0.1), 1.0));
        let p = ModernParams::default();
        assert!(close(p.skill_term(50.0), 1.0) && close(p.skill_term(100.0), 1.25));
        assert!(close(p.armour_absorb(60.0), 0.4) && close(p.armour_absorb(0.0), 0.0));
        assert!(close(resist_mult(150.0), 0.0) && close(resist_mult(-150.0), 2.0) && close(resist_mult(25.0), 0.75));
    }

    /// Bare: the unarmored rating (shares sum to 1). A cuirass 40 and one gauntlet 10 over unarmored 2:
    /// 0.3 x 40 + 0.05 x 10 + (1 - 0.35) x 2 = 13.8; a third gauntlet counts nothing.
    #[test]
    fn armour_rating_fills_the_slots() {
        assert!(close(armour_rating(&[], 2.0), 2.0));
        let worn = [(ArmourPart::Cuirass, 40.0), (ArmourPart::Gauntlet, 10.0)];
        assert!(close(armour_rating(&worn, 2.0), 13.8));
        let three = [(ArmourPart::Gauntlet, 10.0), (ArmourPart::Gauntlet, 10.0), (ArmourPart::Gauntlet, 10.0)];
        assert!(close(armour_rating(&three, 0.0), 1.0));
    }

    /// Offered swing types: slash 8 >= 5 plays as itself, thrust 3 < 5 plays the best (chop); unknown kinds none.
    #[test]
    fn swing_types_offered_by_the_record() {
        let w = sword();
        assert_eq!(w.best(), SwingType::Chop);
        assert_eq!(w.swing(SwingType::Slash, 0.5), SwingType::Slash);
        assert_eq!(w.swing(SwingType::Thrust, 0.5), SwingType::Chop);
        assert_eq!(w.swing(SwingType::Thrust, 0.3), SwingType::Thrust);
        assert_eq!(SwingType::of_kind(TagId::of("thrust")), Some(SwingType::Thrust));
        assert_eq!(SwingType::of_kind(TagId::of("bash")), None);
    }

    /// Slash: 8 x 0.5 x 1.2 x 1 = 4.8; x mv 1.5 x strength 0.5 = 3.6; x (1 - 0.4) x resist normal 0.5 = 1.08.
    /// Poise 20 x weight 1 x slash 1. A refused thrust deals the chop: 10 x 0.5 x 1.2 x 0.75 x 0.6 x 0.5 = 1.35,
    /// poise x chop 1.2 = 24.
    #[test]
    fn physical_damage_from_the_record_armour_and_normal_weapon_resistance() {
        let (a, d) = fighters();
        let r = rules(sword(), false);
        let out = r.resolve_contact(&contact("slash", DamageSplit::single(PHYSICAL), false), &a, &d);
        assert!(out.landed && close(out.defender.health, -1.08) && close(out.defender.poise, -20.0), "{out:?}");
        assert_eq!(out.damage.len(), 1);
        assert!(out.damage[0].0 == PHYSICAL && close(out.damage[0].1, 1.08));
        let out = r.resolve_contact(&contact("thrust", DamageSplit::single(PHYSICAL), false), &a, &d);
        assert!(close(out.defender.health, -1.35) && close(out.defender.poise, -24.0), "{out:?}");
    }

    /// A normal shot's own 9 x mv 1.5 replaces the held weapon's numbers and the strength: 13.5 x (1 - 0.4) x resist normal 0.5 = 4.05.
    #[test]
    fn a_shot_deals_the_damage_it_left_with() {
        let (a, d) = fighters();
        let power = ShotPower { damage: 9.0, poise: 2.0, skill: 1.0, traits: NORMAL, accuracy: None };
        let shot = Contact { shot: Some(power), ..contact("slash", DamageSplit::single(PHYSICAL), false) };
        let out = rules(sword(), false).resolve_contact(&shot, &a, &d);
        assert!(close(out.defender.health, -4.05), "{out:?}");
        // The held weapon's traits and poise are not the shot's.
        let plain = Contact { shot: Some(ShotPower { traits: 0, ..power }), ..shot };
        let other = rules(WeaponStats { weight: 90.0, silver: true, ..sword() }, true).resolve_contact(&plain, &a, &d);
        assert!(close(other.defender.health, -8.1), "neither normal nor silver: {other:?}");
        assert!(close(other.defender.poise, out.defender.poise) && close(other.push, out.push));
    }

    /// 3.6 split 0.75 physical / 0.25 fire: physical 2.7 x 0.6 x 0.5 = 0.81, fire 0.9 x (1 - 0.25) = 0.675
    /// (armour never on fire).
    #[test]
    fn typed_entries_take_their_own_resistance() {
        let (a, d) = fighters();
        let (split, _) = DamageSplit::from_ratios(&[(PHYSICAL, 0.75), (FIRE, 0.25)]).unwrap();
        let out = rules(sword(), false).resolve_contact(&contact("slash", split, false), &a, &d);
        let of = |ty| out.damage.iter().find(|(t, _)| *t == ty).map(|(_, v)| *v).unwrap();
        assert!(close(of(PHYSICAL), 0.81) && close(of(FIRE), 0.675) && close(out.defender.health, -1.485), "{out:?}");
    }

    /// A silver blade on a werewolf: no normal-weapon resistance, x `silver_mult` (1.5 here): 3.6 x 0.6 x 1.5 = 3.24.
    /// Blunt weight 80: poise x (80 / 20)^0.5 = 2 x 1.25 = 50. Fists (weight 0) keep the row's poise.
    #[test]
    fn silver_blunt_and_fists() {
        let (a, d) = fighters();
        let silver = WeaponStats { normal: false, silver: true, ..sword() };
        let mut r = rules(silver, true);
        r.params.silver_mult = 1.5;
        let out = r.resolve_contact(&contact("slash", DamageSplit::single(PHYSICAL), false), &a, &d);
        assert!(close(out.defender.health, -3.24), "{out:?}");
        let blunt = WeaponStats { weight: 80.0, blunt: true, ..sword() };
        let out = rules(blunt, false).resolve_contact(&contact("slash", DamageSplit::single(PHYSICAL), false), &a, &d);
        assert!(close(out.defender.poise, -50.0), "{out:?}");
        let fists = WeaponStats { weight: 0.0, ..sword() };
        let out = rules(fists, false).resolve_contact(&contact("slash", DamageSplit::single(PHYSICAL), false), &a, &d);
        assert!(close(out.defender.poise, -20.0), "{out:?}");
    }

    /// Guarded: 3.6 x (1 - 0.65) x 0.6 x 0.5 = 0.378, stamina 20 x 0.55 / 1 = 11, no poise.
    #[test]
    fn guarded_hits_keep_the_standard_guard() {
        let (a, d) = fighters();
        let out = rules(sword(), false).resolve_contact(&contact("slash", DamageSplit::single(PHYSICAL), true), &a, &d);
        assert!(out.guarded && !out.guard_break, "{out:?}");
        assert!(close(out.defender.health, -0.378) && close(out.defender.stamina, -11.0) && out.defender.poise == 0.0, "{out:?}");
    }

    /// What the weapon did and what the armour took: 3.6 and its 0.4 of the physical part, whatever the resistances
    /// (here half against normal weapons, and fire) took after it.
    #[test]
    fn the_blow_reports_its_damage_before_armour() {
        let (a, d) = fighters();
        let out = rules(sword(), false).resolve_contact(&contact("slash", DamageSplit::single(PHYSICAL), false), &a, &d);
        assert!(close(out.raw, 3.6) && close(out.absorbed, 1.44) && close(out.defender.health, -1.08), "{out:?}");
        let (split, _) = DamageSplit::from_ratios(&[(PHYSICAL, 0.75), (FIRE, 0.25)]).unwrap();
        let out = rules(sword(), false).resolve_contact(&contact("slash", split, false), &a, &d);
        assert!(close(out.raw, 3.6) && close(out.absorbed, 1.08), "armour does nothing against fire: {out:?}");
    }

    /// A shot reports the damage it was loosed with, not what its shooter holds by now.
    #[test]
    fn a_shot_reports_its_own_damage_before_armour() {
        let (a, d) = fighters();
        let shot = ShotPower { damage: 10.0, poise: 1.0, skill: 1.0, traits: 0, accuracy: None };
        let c = Contact { shot: Some(shot), ..contact("slash", DamageSplit::single(PHYSICAL), false) };
        let out = rules(sword(), false).resolve_contact(&c, &a, &d);
        assert!(close(out.raw, 10.0 * c.mv) && close(out.absorbed, out.raw * 0.4), "{out:?}");
    }

    /// The guard changes nothing for the weapon; the armour meets what the guard let through (3.6 x 0.35 x 0.4).
    #[test]
    fn a_guarded_blow_reports_its_full_damage() {
        let (a, d) = fighters();
        let out = rules(sword(), false).resolve_contact(&contact("slash", DamageSplit::single(PHYSICAL), true), &a, &d);
        assert!(out.guarded && close(out.raw, 3.6) && close(out.absorbed, 0.504), "{out:?}");
    }

    /// Without stats the rules are exactly `StandardRules`, guarded or not, on any split.
    #[test]
    fn no_stats_is_exactly_standard_rules() {
        let (a, mut d) = fighters();
        d.defense.absorb = 0.3;
        let (split, _) = DamageSplit::from_ratios(&[(PHYSICAL, 0.75), (FIRE, 0.25)]).unwrap();
        let modern = ModernRules::of(RuleSet::Modern);
        for guarded in [false, true] {
            for kind in ["slash", "bash"] {
                let c = contact(kind, split, guarded);
                let mut m = modern.resolve_contact(&c, &a, &d);
                assert!(m.push > 0.0, "{kind} {guarded}: every landed blow pushes");
                m.push = 0.0;
                assert_eq!(m, StandardRules::default().resolve_contact(&c, &a, &d), "{kind} {guarded}");
            }
        }
    }

    /// The push (`crate::push`): base × mv × strength for average bodies; the attacker's Strength and weapon weight
    /// raise it, the defender's Agility lowers it; a tunable override reaches the rules through `from_values`.
    #[test]
    fn the_push_follows_abilities_and_weapon() {
        let (a, d) = fighters();
        let (split, _) = DamageSplit::from_ratios(&[(PHYSICAL, 1.0)]).unwrap();
        let c = contact("slash", split, false);
        let avg = crate::push::BodyStats { strength: 50.0, agility: 50.0 };
        let mut r = ModernRules::of(RuleSet::Modern);
        let base = r.resolve_contact(&c, &a, &d).push;
        assert!((base - r.params.push.base_ns * c.mv * c.strength).abs() < 1e-3, "{base}");
        r.stats.insert(A, CombatStats { body: Some(crate::push::BodyStats { strength: 100.0, ..avg }), ..CombatStats::default() });
        r.stats.insert(D, CombatStats { body: Some(avg), ..CombatStats::default() });
        let strong = r.resolve_contact(&c, &a, &d).push;
        assert!((strong - 2.0 * base).abs() < 1e-2, "{strong} vs {base}");
        r.stats.insert(D, CombatStats { body: Some(crate::push::BodyStats { agility: 100.0, ..avg }), ..CombatStats::default() });
        assert!(r.resolve_contact(&c, &a, &d).push < strong);
        let heavy = ModernParams::from_values(|x| if x.name() == crate::push::BASE_NS.name() { 70.0 } else { x.default_value() });
        let r2 = ModernRules { params: heavy, ..ModernRules::of(RuleSet::Modern) };
        assert!((r2.resolve_contact(&c, &a, &d).push - 2.0 * base).abs() < 1e-2);
    }
}
