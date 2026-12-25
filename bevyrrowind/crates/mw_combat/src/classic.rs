//! Morrowind's own combat rules (`docs/specs/combat-classic.md`): what a contact, a swing and a rest are worth, by the
//! attributes, the skill and the weapon, one function for everybody. [`ModernRules`] asks them while its `set` is
//! [`RuleSet::Morrowind`](crate::modern::RuleSet). Ported from `OpenMW` at 4e718b5 (`apps/openmw/`, `files/data-mw/scripts/omw/combat/`), each
//! function names its source. Fatigue is the sheet's here; combat's stamina is [`STAMINA_PER_FATIGUE`] of it.
//!
//! **Order of a blow:** the weapon's damage, the resistances, a struck one that lies, the block (or the engine's raised
//! guard), the armour, the hit chance as a share, at least 1, the difficulty.
//!
//! **The share counts in `Outcome::raw` and `absorbed` too:** they are what weapon and armour wear by, and over a fight the
//! original's misses wear a point at most (`reduceWeaponCondition`, `mwmechanics/combat.cpp` 416). With the roll ([`HIT_ROLL`]) the
//! share of what lands is 1.

use sf_action::{ActionClass, TICK_HZ, Tick};
use sf_combat::{Contact, DamagePacket, DamageType, Fighter, Outcome, Paid, PoolDelta, RegenState, ShotPower, Tier, add_capped, packet_sum, roll};
use sf_combat::{CombatRules, StandardRules};
use sf_tunables::{Def, Net, Source, def};

use crate::STAMINA_PER_FATIGUE;
use crate::modern::{AttackStats, DefendStats, ModernRules, NORMAL, NaturalAttacks, PHYSICAL, SILVER, SwingType, WeaponStats, hit_term, least_mult, resist_mult, str_term};

/// `mw.combat.classic.hit_roll.enabled`: the original's roll to hit instead of the chance as a share of the damage.
// spec: bevyrrowind/docs/specs/combat-classic.md
pub const HIT_ROLL: Def<bool> = def!(bool "mw.combat.classic.hit_roll.enabled" = false)
    .help("Morrowind's combat rules: a blow that touches can miss by the original's dice roll and then deals its full damage; off: it always lands and is worth its damage times that chance")
    .net(Net::Gameplay);

/// `mw.combat.classic.difficulty`: the original's slider ([`ClassicParams::difficulty`]).
pub const DIFFICULTY: Def<i64> = def!(int "mw.combat.classic.difficulty" = 0)
    .range(-100, 100)
    .help("Morrowind's combat rules: its difficulty slider. Over 0 others hurt the player more and the player hurts them less (100: 6 times and a sixth), under 0 the other way round")
    .source(Source::Reference("OpenMW mwmechanics/difficultyscaling.cpp, commit 4e718b5"))
    .net(Net::Gameplay);

macro_rules! settings {
    ($($(#[$doc:meta])* $field:ident: $name:literal = $value:literal,)*) => {
        /// The game settings the formulas read ([`Default`]: Morrowind.esm's values).
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct ClassicParams {
            $($(#[$doc])* pub $field: f32,)*
        }

        impl ClassicParams {
            /// From `read(name, value without a record)`; whole-number settings as floats.
            pub fn from_settings(read: impl Fn(&str, f32) -> f32) -> Self {
                Self { $($field: read($name, $value),)* }
            }
        }
    };
}

// tunables: const (fallbacks of content values, combat-classic.md)
// content: code (the record format's names of the settings)
settings! {
    strength_base: "fDamageStrengthBase" = 0.5,
    strength_mult: "fDamageStrengthMult" = 0.1,
    fatigue_base: "fFatigueBase" = 1.25,
    fatigue_mult: "fFatigueMult" = 0.5,
    /// Of the damage to one that lies.
    down_mult: "fCombatKODamageMult" = 1.5,
    /// The least of the damage that armour lets through.
    armor_min: "fCombatArmorMinMult" = 0.25,
    /// Degrees, negative to the defender's left.
    block_left: "fCombatBlockLeftAngle" = -90.0,
    block_right: "fCombatBlockRightAngle" = 30.0,
    /// Percent.
    block_min: "iBlockMinChance" = 10.0,
    block_max: "iBlockMaxChance" = 50.0,
    block_swing_base: "fSwingBlockBase" = 1.0,
    block_swing_mult: "fSwingBlockMult" = 1.0,
    block_still: "fBlockStillBonus" = 1.25,
    block_cost_base: "fFatigueBlockBase" = 4.0,
    block_cost_load: "fFatigueBlockMult" = 0.0,
    block_cost_weight: "fWeaponFatigueBlockMult" = 1.0,
    fist_min: "fMinHandToHandMult" = 0.1,
    fist_max: "fMaxHandToHandMult" = 0.5,
    fist_health: "fHandtoHandHealthPer" = 0.1,
    swing_cost_base: "fFatigueAttackBase" = 2.0,
    swing_cost_load: "fFatigueAttackMult" = 0.0,
    swing_cost_weight: "fWeaponFatigueMult" = 0.25,
    rest_base: "fFatigueReturnBase" = 2.5,
    rest_endurance: "fFatigueReturnMult" = 0.02,
    jump_cost_base: "fFatigueJumpBase" = 5.0,
    jump_cost_load: "fFatigueJumpMult" = 0.0,
    /// A second.
    run_cost_base: "fFatigueRunBase" = 5.0,
    run_cost_load: "fFatigueRunMult" = 2.0,
    knockdown_mult: "fKnockDownMult" = 0.5,
    /// Percent.
    knockdown_odds_mult: "iKnockDownOddsMult" = 50.0,
    knockdown_odds_base: "iKnockDownOddsBase" = 50.0,
    difficulty_mult: "fDifficultyMult" = 5.0,
}

impl Default for ClassicParams {
    fn default() -> Self {
        Self::from_settings(|_, value| value)
    }
}

/// What somebody is, as far as the formulas ask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Person,
    /// A creature that walks on two legs: it fights by hand to hand when it holds nothing.
    Biped,
    Beast,
}

/// What is in the right hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Held {
    #[default]
    Nothing,
    Weapon,
    /// It shoots or is thrown: a shot costs no fatigue.
    Launcher,
}

/// One character's side of the formulas, everything counted in (spells, wounds).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PersonStats {
    pub kind: Kind,
    /// A player character: the difficulty counts.
    pub player: bool,
    pub held: Held,
    /// A shield in the left hand, and no two-handed weapon or launcher out.
    pub shield: bool,
    /// The skill it hits by: of the weapon in hand, else hand to hand; a creature's Combat value.
    pub skill: f32,
    /// Hand to hand; a creature's Stealth value (that skill's specialisation).
    pub hand_to_hand: f32,
    /// Block; a creature's Combat value.
    pub block: f32,
    pub strength: f32,
    pub endurance: f32,
    pub agility: f32,
    pub luck: f32,
    /// Points of Sanctuary.
    pub sanctuary: f32,
    /// What is carried of what can be, 1: all of it.
    pub encumbrance: f32,
}

/// How far a swing was drawn, 0..1; one that tells nothing as `CharacterController::prepareHit` draws a swing without a
/// wind-up (`mwmechanics/character.cpp` 1246).
#[must_use]
pub fn drawn(drawn: Option<f32>, luck: f32) -> f32 {
    drawn.unwrap_or(0.1 + luck).clamp(0.0, 1.0)
}

/// `Npc::hit` (`mwclass/npc.cpp` 573), `Creature::hit` (`mwclass/creature.cpp` 258): least to most by the draw.
#[must_use]
pub fn in_range((min, max): (f32, f32), drawn: f32) -> f32 {
    min + (max - min) * drawn
}

/// `getHitChance` (`mwmechanics/combat.cpp` 316), 0..1 of the two sides' terms.
#[must_use]
pub fn hit_chance(attack: f32, evasion: f32) -> f32 {
    ((attack - evasion).round() / 100.0).clamp(0.0, 1.0)
}

/// `resistNormalWeapon` (`mwmechanics/combat.cpp` 192): resistance minus weakness in points, a weakness has no end.
#[must_use]
pub fn resist_normal(points: f32) -> f32 {
    1.0 - (points / 100.0).min(1.0)
}

impl ClassicParams {
    /// `CreatureStats::getFatigueTerm` (`mwmechanics/creaturestats.cpp` 39).
    #[must_use]
    pub fn fatigue_term(&self, who: &Fighter) -> f32 {
        let pool = who.vitals.stamina;
        let rested = if pool.max < STAMINA_PER_FATIGUE { 1.0 } else { (pool.cur / pool.max).max(0.0) };
        self.fatigue_base - self.fatigue_mult * (1.0 - rested)
    }

    /// `getHitChance`'s attack term (`mwmechanics/combat.cpp` 341); the skill counts in whole points there.
    #[must_use]
    pub fn attack_term(&self, by: &PersonStats, fatigue_term: f32) -> f32 {
        hit_term(by.skill.trunc(), by.agility, by.luck, fatigue_term)
    }

    /// `CreatureStats::getEvasion` (`mwmechanics/creaturestats.cpp` 327).
    #[must_use]
    pub fn evasion(&self, to: &PersonStats, fatigue_term: f32) -> f32 {
        hit_term(0.0, to.agility, to.luck, fatigue_term) + to.sanctuary.min(100.0)
    }

    /// `adjustWeaponDamage` (`mwmechanics/combat.cpp` 452).
    #[must_use]
    pub fn weapon_damage(&self, damage: f32, condition: f32, strength: f32) -> f32 {
        damage * condition * str_term(strength, self.strength_base, self.strength_mult)
    }

    /// `getHandToHandDamage` (`mwmechanics/combat.cpp` 478): from fatigue, from health of one that lies (`down`). Strength
    /// does not count (`strength influences hand to hand` 0, its default).
    #[must_use]
    pub fn fist_damage(&self, hand_to_hand: f32, drawn: f32, down: bool) -> f32 {
        hand_to_hand * in_range((self.fist_min, self.fist_max), drawn) * if down { self.fist_health } else { 1.0 }
    }

    /// `adjustDamageForArmor` (`common.lua` 167): the share of `damage` that a rating lets through.
    #[must_use]
    pub fn armour_mult(&self, damage: f32, rating: f32) -> f32 {
        if damage <= 0.0 {
            return 1.0;
        }
        (damage / (damage + rating.max(0.0))).max(self.armor_min)
    }

    /// `blockMeleeAttack`'s angles (`mwmechanics/combat.cpp` 94), both ends in; degrees as [`Contact::bearing_deg`].
    #[must_use]
    pub fn in_block_arc(&self, bearing_deg: f32) -> bool {
        (self.block_left..=self.block_right).contains(&bearing_deg)
    }

    /// `blockMeleeAttack`'s chance (`mwmechanics/combat.cpp` 107), 0..1, of each side's fatigue term; `ahead`: the blocker
    /// goes forward.
    #[must_use]
    pub fn block_chance(&self, to: (&PersonStats, f32), by: (&PersonStats, f32), drawn: f32, ahead: bool) -> f32 {
        let ((to, to_fatigue), (by, fatigue)) = (to, by);
        let reach = drawn * self.block_swing_mult + self.block_swing_base;
        let bonus = if ahead { 1.0 } else { self.block_still };
        let defence = hit_term(to.block, to.agility, to.luck, reach * bonus * to_fatigue);
        let skill = if by.held == Held::Nothing { by.hand_to_hand } else { by.skill };
        let attack = hit_term(skill, by.agility, by.luck, fatigue);
        (defence - attack).trunc().min(self.block_max).max(self.block_min) / 100.0
    }

    /// The fatigue a block takes, by the striking weapon's weight (`blockMeleeAttack`, `mwmechanics/combat.cpp` 160).
    #[must_use]
    pub fn block_cost(&self, encumbrance: f32, weight: f32, drawn: f32) -> f32 {
        self.block_cost_base + encumbrance.min(1.0) * self.block_cost_load + weight * drawn * self.block_cost_weight
    }

    /// The fatigue a swing takes (`applyFatigueLoss`, `mwmechanics/combat.cpp` 532).
    #[must_use]
    pub fn swing_cost(&self, encumbrance: f32, weight: f32, drawn: f32) -> f32 {
        self.swing_cost_base + encumbrance * self.swing_cost_load + weight * drawn * self.swing_cost_weight
    }

    /// The fatigue a jump takes, and here a dodge.
    #[must_use]
    pub fn jump_cost(&self, encumbrance: f32) -> f32 {
        self.jump_cost_base + encumbrance * self.jump_cost_load
    }

    /// The fatigue a second of running takes, here of sprinting (`CharacterController::update`, `mwmechanics/character.cpp` 2187).
    #[must_use]
    pub fn run_cost(&self, encumbrance: f32) -> f32 {
        self.run_cost_base + encumbrance * self.run_cost_load
    }

    /// The fatigue that comes back in a second (`Actors::calculateRestoration`, `mwmechanics/actors.cpp` 939).
    #[must_use]
    pub fn rest(&self, endurance: f32) -> f32 {
        self.rest_base + self.rest_endurance * endurance
    }

    /// How often a blow of `damage` (before armour) knocks one of this Agility down, 0..1: `applyStagger` (`local.lua` 81),
    /// whose roll of 0 to 99 has to reach the odds' term.
    #[must_use]
    pub fn knockdown_chance(&self, damage: f32, agility: f32) -> f32 {
        if damage <= 0.0 || damage < agility * self.knockdown_mult {
            return 0.0;
        }
        let term = agility * self.knockdown_odds_mult * 0.01 + self.knockdown_odds_base;
        ((100.0 - term.ceil()) / 100.0).clamp(0.0, 1.0)
    }

    /// `scaleDamage` (`mwmechanics/difficultyscaling.cpp`), `adjustDamageForDifficulty` (`common.lua` 230): x the health damage,
    /// `slider` -100..100. Two players or none: 1.
    #[must_use]
    pub fn difficulty(&self, slider: f32, by_player: bool, to_player: bool) -> f32 {
        if by_player == to_player {
            return 1.0;
        }
        let t = slider / 100.0;
        // Over 0: more damage than the formulas say, for whoever strikes.
        let up = if to_player { t } else { -t };
        1.0 + if up > 0.0 { up * self.difficulty_mult } else { up / self.difficulty_mult }
    }

    /// What a shot is worth as it leaves, for [`ShotPower`] (`projectileHit`, `mwmechanics/combat.cpp` 253 to 283): both chop
    /// ranges by the draw. Without the shooter's side its launcher's Strength term counts, and no hit chance.
    #[must_use]
    pub fn shot_power(&self, by: Option<(&PersonStats, f32)>, launcher: &AttackStats, ammo: &WeaponStats, strength: f32, poise: f32) -> ShotPower {
        let s = strength.clamp(0.0, 1.0);
        let chop = |w: &WeaponStats| in_range(w.range(SwingType::Chop), s);
        let (w, both) = (&launcher.weapon, chop(&launcher.weapon) + chop(ammo));
        ShotPower {
            damage: by.map_or(both * w.condition * launcher.str_term, |(p, _)| self.weapon_damage(both, w.condition, p.strength)),
            poise,
            skill: crate::push::skill_of(by.map(|(p, fatigue)| self.attack_term(p, fatigue))),
            // A launcher that is no normal weapon itself bypasses the resistance too.
            traits: ammo.traits() & if w.normal { u32::MAX } else { !NORMAL },
            accuracy: by.map(|(p, fatigue)| self.attack_term(p, fatigue)),
        }
    }
}

const SALT_HIT: u64 = 0x6869_7431;
const SALT_BLOCK: u64 = 0x626c_6f63;
const SALT_DOWN: u64 = 0x646f_776e;

/// An even draw in `[0, 1)` for this contact, the same on every peer: of both ids, the swing's luck and the contact point (a
/// shot has no luck).
#[must_use]
fn draw(salt: u64, c: &Contact) -> f32 {
    let mix = |seed: u64, who, bits: f32| u64::from(roll(seed, who, Tick(bits.to_bits()))) | (seed << 32);
    let mut seed = mix(salt, c.attacker, c.luck);
    for bits in c.point.to_array() {
        seed = mix(seed, c.defender, bits);
    }
    let bits = roll(seed, c.attacker, Tick(u32::from(c.hit))) >> 8;
    #[allow(clippy::cast_precision_loss, reason = "24 bits are exact")]
    let even = bits as f32 / (1u32 << 24) as f32;
    even
}

/// What a contact brings before anything of the defender's.
struct Strike {
    power: ShotPower,
    /// Of the weapon that struck; 0: none did.
    weight: f32,
    drawn: f32,
    /// It takes fatigue, not health.
    tires: bool,
}

impl ModernRules {
    fn person(&self, id: sf_action::CharacterId) -> Option<&PersonStats> {
        self.stats.get(&id)?.person.as_ref()
    }

    /// `who`'s side of the hit chance now ([`ClassicParams::attack_term`]); `None` without its sheet.
    pub(crate) fn aim(&self, who: &Fighter) -> Option<f32> {
        self.person(who.id).map(|p| self.classic.attack_term(p, self.classic.fatigue_term(who)))
    }

    /// The hit chance of a blow aimed with `aim` ([`Self::aim`]) on `defender`, in both sets; `None` without both sheets.
    pub(crate) fn chance(&self, c: &Contact, aim: Option<f32>, defender: &Fighter) -> Option<f32> {
        let to = self.person(c.defender)?;
        let evasion = if c.defender_state.down { 0.0 } else { self.classic.evasion(to, self.classic.fatigue_term(defender)) };
        Some(hit_chance(aim?, evasion))
    }

    fn strike(&self, c: &Contact, attacker: &Fighter) -> Strike {
        let s = drawn(c.drawn, c.luck);
        if let Some(power) = c.shot {
            return Strike { power, weight: 0.0, drawn: s, tires: false };
        }
        let p = &self.classic;
        let stats = self.stats.get(&c.attacker);
        let attack = stats.and_then(|s| s.attack.as_ref());
        let by = stats.and_then(|s| s.person.as_ref());
        let swing = self.swing_of(attack, c.kind).or_else(|| Some(attack?.weapon.swing(NaturalAttacks::swing_of(c.kind)?, self.params.dir_min_frac)));
        let power = |damage, traits| ShotPower { traits, ..self.blow(damage, attack, swing, self.aim(attacker)) };
        if let Some(by) = by.filter(|b| b.held == Held::Nothing && b.kind != Kind::Beast) {
            let down = c.defender_state.down;
            return Strike { power: power(p.fist_damage(by.hand_to_hand, s, down), 0), weight: 0.0, drawn: s, tires: !down };
        }
        if let (Some(a), Some(t)) = (attack, swing) {
            let (w, damage) = (&a.weapon, in_range(a.weapon.range(t), s));
            let damage = by.map_or(damage * w.condition * a.str_term, |b| p.weapon_damage(damage, w.condition, b.strength));
            return Strike { power: power(damage, w.traits()), weight: w.weight, drawn: s, tires: false };
        }
        let natural = stats.and_then(|s| s.natural).and_then(|n| n.damage(c.kind, s));
        Strike { power: power(natural.unwrap_or(attacker.offense.attack * c.strength * c.mv), 0), weight: 0.0, drawn: s, tires: false }
    }

    /// The resistances against `ty`, no armour.
    fn resisted(&self, ty: DamageType, traits: u32, defend: Option<&DefendStats>) -> f32 {
        let Some(d) = defend else { return 1.0 };
        if ty != PHYSICAL {
            return resist_mult(d.resist_of(ty));
        }
        let normal = if traits & NORMAL != 0 { resist_normal(d.resist_normal) } else { 1.0 };
        normal * if traits & SILVER != 0 && d.werewolf { self.params.silver_mult } else { 1.0 }
    }

    pub(crate) fn classic_contact(&self, c: &Contact, attacker: &Fighter, defender: &Fighter) -> Outcome {
        let p = &self.classic;
        let (by, to) = (self.person(c.attacker), self.person(c.defender));
        let (by_fatigue, to_fatigue) = (p.fatigue_term(attacker), p.fatigue_term(defender));
        let defend = self.stats.get(&c.defender).and_then(|s| s.defend.as_ref());
        let state = &c.defender_state;

        let chance = self.chance(c, c.shot.map_or_else(|| self.aim(attacker), |s| s.accuracy), defender).unwrap_or(1.0);
        let share = if self.hit_roll { 1.0 } else { chance };
        if self.hit_roll && draw(SALT_HIT, c) >= chance {
            return Outcome::miss();
        }

        let strike = self.strike(c, attacker);
        let raw = strike.power.damage.max(0.0) * share;
        let on_a_downed = state.down && (c.shot.is_some() || by.is_some_and(|b| b.kind == Kind::Person));
        let down_mult = if on_a_downed { p.down_mult } else { 1.0 };

        let able = c.shot.is_none() && !(state.guarded || state.down || state.in_reaction) && p.in_block_arc(c.bearing_deg());
        if let Some((b, t)) = by.zip(to).filter(|(_, t)| able && t.shield)
            && draw(SALT_BLOCK, c) < p.block_chance((t, to_fatigue), (b, by_fatigue), strike.drawn, state.moving.y > 0.0)
        {
            let stamina = -p.block_cost(t.encumbrance, strike.weight, strike.drawn) * STAMINA_PER_FATIGUE;
            let push = self.push(c, &strike.power, defender);
            return Outcome { landed: true, guarded: true, defender: PoolDelta::stamina(stamina), raw, push, ..Outcome::miss() };
        }

        let through = self.guard_share(c, defender);
        if strike.tires {
            let tired = strike.power.damage * down_mult * through * share * STAMINA_PER_FATIGUE;
            let mut o = self.landed(c, defender, &strike.power, DamagePacket::new(), (0.0, 0.0));
            o.defender.stamina -= tired;
            let pool = defender.vitals.stamina;
            let spent = pool.max > 0.0 && pool.cur + o.defender.stamina <= 0.0;
            o.guard_break |= state.guarded && spent;
            o.tier_hint = (spent && !state.guarded && to.is_some()).then_some(Tier::Knockdown);
            return o;
        }

        let mut before = DamagePacket::new();
        for &(ty, ratio) in c.damage.parts() {
            add_capped(&mut before, ty, strike.power.damage * ratio * self.resisted(ty, strike.power.traits, defend) * down_mult * through);
        }
        let (mut damage, mut absorbed) = (DamagePacket::new(), 0.0);
        for &(ty, amount) in &before {
            let mult = match defend {
                None => 1.0 - defender.defense.absorb.clamp(0.0, 1.0),
                Some(d) if ty == PHYSICAL => p.armour_mult(amount, d.armor_rating),
                Some(_) => 1.0,
            };
            absorbed += amount * (1.0 - mult) * share;
            // A share of 0 still lands: the least below lifts it.
            add_capped(&mut damage, ty, amount * mult * share.max(f32::EPSILON));
        }
        let player = |who: Option<&PersonStats>| who.is_some_and(|w| w.player);
        let scale = least_mult(&damage) * p.difficulty(self.difficulty, player(by), player(to));
        for (_, amount) in &mut damage {
            *amount *= scale;
        }
        let mut o = self.landed(c, defender, &strike.power, damage, (raw, absorbed));
        let falls = to.filter(|_| !state.guarded && !state.down).map_or(0.0, |t| p.knockdown_chance(packet_sum(&before), t.agility) * share);
        o.tier_hint = (draw(SALT_DOWN, c) < falls).then_some(Tier::Knockdown);
        o
    }

    /// Fatigue never stops a blow; a dodge is the engine's.
    pub(crate) fn classic_can_start(&self, who: &Fighter, class: ActionClass) -> bool {
        class != ActionClass::Dodge || self.standard.can_start(who, class)
    }

    /// The sheets' costs do not count for a known fighter: a swing pays as it opens, not as its move starts.
    pub(crate) fn classic_cost(&self, who: &Fighter, paid: Paid, base: f32, strength: f32) -> PoolDelta {
        let Some(by) = self.person(who.id) else { return self.standard.cost(who, paid, base, strength) };
        let p = &self.classic;
        let fatigue = match paid {
            Paid::Swing { .. } if by.held == Held::Launcher => 0.0,
            Paid::Swing { drawn: d, luck } => {
                let weapon = self.stats.get(&who.id).and_then(|s| s.attack).filter(|_| by.held == Held::Weapon);
                p.swing_cost(by.encumbrance, weapon.map_or(0.0, |a| a.weapon.weight), drawn(d, luck))
            }
            Paid::Start(classes) if classes.contains(ActionClass::Dodge) => p.jump_cost(by.encumbrance),
            Paid::Start(classes) if classes.is_empty() || StandardRules::COSTED.iter().any(|c| classes.contains(*c)) => 0.0,
            Paid::Start(_) => return self.standard.cost(who, paid, base, strength),
            Paid::Jump => p.jump_cost(by.encumbrance),
            #[allow(clippy::cast_precision_loss)]
            Paid::Sprint => p.run_cost(by.encumbrance) / TICK_HZ as f32,
        };
        PoolDelta::stamina(-fatigue * STAMINA_PER_FATIGUE)
    }

    pub(crate) fn classic_regen(&self, who: &Fighter, state: RegenState) -> PoolDelta {
        let Some(by) = self.person(who.id).filter(|_| state != RegenState::Poise) else { return self.standard.regen(who, state) };
        let guarding = if state == RegenState::Guarding { self.standard.guard_regen } else { 1.0 };
        #[allow(clippy::cast_precision_loss)]
        let hz = TICK_HZ as f32;
        PoolDelta::stamina(self.classic.rest(by.endurance) * STAMINA_PER_FATIGUE / hz * guarding)
    }
}
