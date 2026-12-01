//! Morrowind's poise (C3a-mw; `docs/specs/combat-adapter.md` "Poise (modern)"): the pool maximum from
//! the worn armour and Strength/Endurance, and the content's values for the framework's poise numbers.
//!
//! - **Pool max** (player and NPCs alike): `.base + Σ share[part] × class[piece] + .per_attr × (Strength +
//!   Endurance) / 2`. Shares are Morrowind's armour-rating weights ([`ArmourPart::share`]; `OpenMW`
//!   `apps/openmw/mwclass/npc.cpp` 1069-1079 @ `4e718b5`, via the adapter); a piece's class is its weight
//!   class (`mw_actors::equip::EquipRules::weight_class`, carried as the hit material tags of
//!   [`crate::feel`]).
//! - **Framework values**: the adapter sets `combat.poise.*` from Veloren's ladder (`combat-veloren.md` §4).
//!   The framework reads its poise numbers from `sf_combat::PoiseTuning` and `PoiseSpec`, never from the
//!   tunables store, so the content declares them here (`mw.combat.poise.per_mv` ...) and fills both
//!   ([`PoiseParams::tuning`], [`PoiseParams::spec`]).

use sf_action::TagId;
use sf_combat::{PoiseSpec, PoiseTuning};
use sf_tunables::{Def, Net, Source, Unit, def};

use crate::feel::{HEAVY_ARMOR, LIGHT_ARMOR, MEDIUM_ARMOR};

pub const BASE: Def<f32> = def!(float "mw.combat.poise.base" = 40.0)
    .range(0.0, 200.0)
    .help("Morrowind poise: a bare body's pool before attributes")
    .net(Net::Gameplay);

pub const LIGHT: Def<f32> = def!(float "mw.combat.poise.light" = 15.0)
    .range(0.0, 200.0)
    .help("Morrowind poise: pool added by a full set of light armour (each piece by its armour-rating share)")
    .net(Net::Gameplay);

pub const MEDIUM: Def<f32> = def!(float "mw.combat.poise.medium" = 35.0)
    .range(0.0, 200.0)
    .help("Morrowind poise: pool added by a full set of medium armour")
    .net(Net::Gameplay);

pub const HEAVY: Def<f32> = def!(float "mw.combat.poise.heavy" = 60.0)
    .range(0.0, 200.0)
    .help("Morrowind poise: pool added by a full set of heavy armour (owner Q2: heavy armour shrugs off light hits)")
    .net(Net::Gameplay);

pub const PER_ATTR: Def<f32> = def!(float "mw.combat.poise.per_attr" = 0.2)
    .range(0.0, 1.0)
    .help("Morrowind poise: pool per point of the Strength/Endurance average")
    .net(Net::Gameplay);

pub const PER_MV: Def<f32> = def!(float "mw.combat.poise.per_mv" = 20.0)
    .range(0.0, 100.0)
    .help("Morrowind poise: poise damage per motion value (a 1H light ~20: a bare body breaks on the third)")
    .source(Source::Reference("Veloren poise ladder on a 100 pool (combat-veloren.md §4, combat-adapter.md)"))
    .net(Net::Gameplay);

pub const REGEN_DELAY: Def<f32> = def!(float "mw.combat.poise.regen_delay_s" = 1.0)
    .range(0.5, 5.0)
    .unit(Unit::Seconds)
    .help("Morrowind poise: regeneration starts this long after the last poise damage")
    .source(Source::Reference("Veloren 1 s re-stun buffer (combat-veloren.md §4)"))
    .net(Net::Gameplay);

pub const REGEN_PER_S: Def<f32> = def!(float "mw.combat.poise.regen_per_s" = 0.1)
    .range(0.05, 1.0)
    .help("Morrowind poise: regeneration, share of the maximum per second")
    .source(Source::Reference("Veloren 10/s cap on a 100 pool (combat-veloren.md §4)"))
    .net(Net::Gameplay);

pub const BROKEN_S: Def<f32> = def!(float "mw.combat.poise.broken_s" = 1.5)
    .range(0.3, 3.0)
    .unit(Unit::Seconds)
    .help("Morrowind poise: a broken fighter stays riposte-eligible this long")
    .source(Source::Reference("Veloren Dazed stun, its crit window (combat-veloren.md §4)"))
    .net(Net::Gameplay);

pub const KNOCKDOWN_OVERFLOW: Def<f32> = def!(float "mw.combat.poise.knockdown_overflow" = 0.5)
    .range(0.0, 2.0)
    .help("Morrowind poise: a break overflowing the pool by this share of its maximum knocks down")
    .net(Net::Gameplay);

/// The poise tunables, for live registration.
pub const TUNABLES: [&Def<f32>; 10] =
    [&BASE, &LIGHT, &MEDIUM, &HEAVY, &PER_ATTR, &PER_MV, &REGEN_DELAY, &REGEN_PER_S, &BROKEN_S, &KNOCKDOWN_OVERFLOW];

/// An armour piece's part, for its share of the pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArmourPart {
    Cuirass,
    Shield,
    Helmet,
    Greaves,
    Boots,
    /// One pauldron (left or right).
    Pauldron,
    /// One gauntlet or bracer.
    Gauntlet,
}

impl ArmourPart {
    /// The part's armour-rating weight (a full set sums to 1: two pauldrons, two gauntlets).
    pub fn share(self) -> f32 {
        match self {
            Self::Cuirass => 0.3,
            Self::Shield | Self::Helmet | Self::Greaves | Self::Boots | Self::Pauldron => 0.1,
            Self::Gauntlet => 0.05,
        }
    }

    /// The pieces of a full set (two pauldrons, two gauntlets; shares sum to 1).
    pub const FULL_SET: [Self; 9] = [
        Self::Cuirass,
        Self::Shield,
        Self::Helmet,
        Self::Greaves,
        Self::Boots,
        Self::Pauldron,
        Self::Pauldron,
        Self::Gauntlet,
        Self::Gauntlet,
    ];

    /// A full set of weight class `class` (a tag: [`LIGHT_ARMOR`] ...), as pool pieces.
    pub fn full_set(class: TagId) -> Vec<(Self, TagId)> {
        Self::FULL_SET.iter().map(|&p| (p, class)).collect()
    }
}

/// The poise tunables' values ([`Default`]: the declared defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoiseParams {
    pub base: f32,
    /// Pool of a full set by weight class: light, medium, heavy.
    pub class: [f32; 3],
    pub per_attr: f32,
    pub per_mv: f32,
    pub regen_delay: f32,
    pub regen_per_s: f32,
    pub broken_s: f32,
    pub knockdown_overflow: f32,
}

impl Default for PoiseParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl PoiseParams {
    /// From `read` (the tunables store's live values).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            base: read(&BASE),
            class: [read(&LIGHT), read(&MEDIUM), read(&HEAVY)],
            per_attr: read(&PER_ATTR),
            per_mv: read(&PER_MV),
            regen_delay: read(&REGEN_DELAY),
            regen_per_s: read(&REGEN_PER_S),
            broken_s: read(&BROKEN_S),
            knockdown_overflow: read(&KNOCKDOWN_OVERFLOW),
        }
    }

    /// The pool maximum of a body wearing `pieces` (part, weight class tag: [`LIGHT_ARMOR`] ...; any
    /// other tag adds nothing) with these attributes.
    pub fn pool_max(&self, pieces: &[(ArmourPart, TagId)], strength: f32, endurance: f32) -> f32 {
        let armour: f32 = pieces
            .iter()
            .map(|&(part, class)| {
                let full = match class {
                    LIGHT_ARMOR => self.class[0],
                    MEDIUM_ARMOR => self.class[1],
                    HEAVY_ARMOR => self.class[2],
                    _ => 0.0,
                };
                part.share() * full
            })
            .sum();
        (self.base + armour + self.per_attr * (strength + endurance) / 2.0).max(0.0)
    }

    /// The framework's pipeline numbers.
    pub fn tuning(&self) -> PoiseTuning {
        PoiseTuning { per_mv: self.per_mv, broken_s: self.broken_s, knockdown_overflow: self.knockdown_overflow }
    }

    /// A Morrowind fighter's poise behaviour (no stance-break tier: bosses set theirs).
    pub fn spec(&self) -> PoiseSpec {
        PoiseSpec { break_tier: None, regen_delay: self.regen_delay, regen_per_s: self.regen_per_s }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_set_sums_to_one() {
        let sum: f32 = ArmourPart::FULL_SET.iter().map(|p| p.share()).sum();
        assert!((sum - 1.0).abs() < 1e-6, "{sum}");
    }

    /// The adapter's anchors: a bare average body 50, full heavy at 100 Strength/Endurance 120.
    #[test]
    fn pool_per_outfit() {
        let p = PoiseParams::default();
        assert!((p.pool_max(&[], 50.0, 50.0) - 50.0).abs() < 1e-6);
        let set = ArmourPart::full_set;
        assert!((p.pool_max(&set(HEAVY_ARMOR), 100.0, 100.0) - 120.0).abs() < 1e-4);
        assert!((p.pool_max(&set(MEDIUM_ARMOR), 50.0, 50.0) - 85.0).abs() < 1e-4);
        assert!((p.pool_max(&set(LIGHT_ARMOR), 50.0, 50.0) - 65.0).abs() < 1e-4);
        // A heavy cuirass (0.3 x 60 = 18) and light boots (0.1 x 15 = 1.5) on Strength 40 / Endurance 60.
        let mixed = [(ArmourPart::Cuirass, HEAVY_ARMOR), (ArmourPart::Boots, LIGHT_ARMOR), (ArmourPart::Helmet, TagId::of("flesh"))];
        assert!((p.pool_max(&mixed, 40.0, 60.0) - 69.5).abs() < 1e-4);
    }

    #[test]
    fn framework_values_fill_tuning_and_spec() {
        let p = PoiseParams::default();
        assert_eq!(p.tuning(), PoiseTuning { per_mv: 20.0, broken_s: 1.5, knockdown_overflow: 0.5 });
        assert_eq!(p.spec(), PoiseSpec { break_tier: None, regen_delay: 1.0, regen_per_s: 0.1 });
    }
}
