//! Bows, arrows and throwing weapons by Morrowind's records (superfargoth combat-delivery.md "Ranged sheet"): what a shot is worth and how
//! fast it leaves, from the launcher's and the ammunition's numbers. Bevy-free; the game launches with them.
//!
//! - **Damage** ([`power`]): the chop ranges of both, each `min + (max - min) x strength`, summed, then the launcher's
//!   condition and Strength term, as `OpenMW` `apps/openmw/mwmechanics/combat.cpp:236-263` `projectileHit` (ca5e2576).
//!   A throwing weapon is launcher and ammunition in one, so its range counts twice, as there.
//!   No hit roll: the modern rules have none.
//! - **Traits**: the ammunition's. What strikes is the arrow: a silver one shot from a plain bow is silver.
//! - **Speed** ([`speed_units`]): `fProjectileMinSpeed` to `fProjectileMaxSpeed` by strength, as `OpenMW`
//!   `apps/openmw/mwrender/weaponanimation.cpp` `releaseArrow`; what is thrown has a pair of its own there ([`speed_gmsts`]); a projectile record with a speed of its own goes first.

use sf_combat::ShotPower;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::modern::{AttackStats, ModernParams, SwingType, WeaponStats};

/// `mw.combat.ranged.npc.enabled`: an NPC with a launcher and ammunition shoots; needs `sf_combat::ranged::ENABLED` too.
pub const NPC_ENABLED: Def<bool> = def!(bool "mw.combat.ranged.npc.enabled" = false)
    .help("Enemies who hold a bow, crossbow or throwing weapon and something to shoot use it, and take up another weapon when they cannot (needs combat.ranged.enabled); off: they swing it like a sword")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.combat.ranged.npc.melee_m`. `OpenMW` rates a launcher as a ranged weapon only while the enemy is out of its own reach
/// (`apps/openmw/mwmechanics/weaponpriority.cpp:47-58`, ca5e2576); the number is ours.
pub const NPC_MELEE_M: Def<f32> = def!(float "mw.combat.ranged.npc.melee_m" = 3.0)
    .range(1.0, 10.0)
    .unit(Unit::Meters)
    .help("An enemy who shoots takes up a melee weapon when its target stays nearer than this (and shoots again from a bit beyond the least distance it shoots from)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const NPC_MELEE_S: Def<f32> = def!(float "mw.combat.ranged.npc.melee_s" = 1.5)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("How long an enemy's target must be that near before it puts its bow away, and that far off before it takes it up again")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.combat.ranged.recover.body_mult`: times [`RECOVER_GMST`].
pub const RECOVER_MULT: Def<f32> = def!(float "mw.combat.ranged.recover.body_mult" = 1.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("How many of the shots that hit somebody can be taken from the dead body, times the game's own share (fProjectileThrownStoreChance, a quarter in Morrowind); 0: none, 4: all of them there")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The game setting for the shots a body keeps, percent, and what it is worth in a content without it.
// tunables: const (fallback of a content value, combat-adapter.md)
// content: code (the record format's name of the setting)
pub const RECOVER_GMST: (&str, f32) = ("fProjectileThrownStoreChance", 25.0);

/// Whether a shot can be got back from the body that took it: the setting of [`RECOVER_GMST`], [`RECOVER_MULT`], a draw in `[0, 1)`.
#[must_use]
pub fn recovered(percent: f32, mult: f32, draw: f32) -> bool {
    draw < percent / 100.0 * mult
}

/// The game settings of the launch speed, units/s, and what they are worth in a content without them.
// tunables: const (fallbacks of content values, combat-adapter.md)
// content: code (the record format's names of the settings)
pub const SPEED_GMSTS: [(&str, f32); 2] = [("fProjectileMinSpeed", 400.0), ("fProjectileMaxSpeed", 3000.0)];

/// [`SPEED_GMSTS`] of a weapon that is thrown.
// tunables: const (fallbacks of content values, combat-adapter.md)
// content: code (the record format's names of the settings)
pub const THROWN_SPEED_GMSTS: [(&str, f32); 2] = [("fThrownWeaponMinSpeed", 300.0), ("fThrownWeaponMaxSpeed", 1000.0)];

/// The launch speed's settings of a class that shoots its ammunition, or with `own_ammo` itself.
#[must_use]
pub fn speed_gmsts(own_ammo: bool) -> [(&'static str, f32); 2] {
    if own_ammo { THROWN_SPEED_GMSTS } else { SPEED_GMSTS }
}

/// Launch speed drawn to `strength`, in the content's units a second, `gmst` as [`SPEED_GMSTS`].
#[must_use]
pub fn speed_units(gmst: [f32; 2], strength: f32) -> f32 {
    lerp((gmst[0], gmst[1]), strength)
}

/// What a shot of `ammo` from `launcher`, drawn to `strength` and aimed with `aim` ([`ShotPower::accuracy`]), is worth (module docs).
#[must_use]
pub fn power(aim: Option<f32>, launcher: &AttackStats, ammo: &WeaponStats, strength: f32, p: &ModernParams) -> ShotPower {
    let chop = |w: &WeaponStats| lerp(w.ranges[SwingType::Chop as usize], strength);
    let w = &launcher.weapon;
    ShotPower {
        damage: (chop(w) + chop(ammo)) * w.condition * launcher.str_term,
        poise: p.poise_mult(w, SwingType::Thrust),
        skill: crate::push::skill_of(aim),
        traits: ammo.traits(),
        accuracy: aim,
    }
}

fn lerp((min, max): (f32, f32), t: f32) -> f32 {
    min + (max - min) * t.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modern::{NORMAL, SILVER};

    fn weapon(chop: (f32, f32)) -> WeaponStats {
        WeaponStats { ranges: [chop, (90.0, 90.0), (90.0, 90.0)], condition: 1.0, weight: 5.0, blunt: false, normal: true, silver: false }
    }

    /// A stick of 2-10 and a twig of 1-5: 3 undrawn, 9 half, 15 full; half the condition halves it; the twig's silver counts,
    /// the stick's plainness does not.
    #[test]
    fn a_shot_adds_both_chop_ranges_at_its_strength() {
        let bow = AttackStats { weapon: weapon((2.0, 10.0)), str_term: 1.0 };
        let twig = WeaponStats { normal: false, silver: true, ..weapon((1.0, 5.0)) };
        let p = ModernParams::default();
        for (strength, want) in [(0.0, 3.0), (0.5, 9.0), (1.0, 15.0), (2.0, 15.0)] {
            assert!((power(None, &bow, &twig, strength, &p).damage - want).abs() < 1e-5, "{strength}");
        }
        assert_eq!(power(None, &bow, &twig, 1.0, &p).traits, SILVER);
        assert_eq!(power(None, &bow, &weapon((1.0, 5.0)), 1.0, &p).traits, NORMAL);
        let worn = AttackStats { weapon: WeaponStats { condition: 0.5, ..bow.weapon }, str_term: 1.2 };
        assert!((power(None, &worn, &twig, 1.0, &p).damage - 9.0).abs() < 1e-5);
    }

    #[test]
    fn the_speed_goes_from_the_least_to_the_most() {
        assert!([(0.0, 400.0), (0.5, 1700.0), (1.0, 3000.0)].iter().all(|(s, want)| (speed_units([400.0, 3000.0], *s) - want).abs() < 1e-2));
    }
}
