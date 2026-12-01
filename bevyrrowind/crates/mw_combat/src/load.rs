//! Morrowind equipment load (C27; `bevyrrowind/docs/specs/combat-adapter.md` "Roll by load (C27)"): the
//! fighter's equip-load ratio for the framework's roll tiers (`sf_combat::load`).
//!
//! - **Ratio** = worn armour and shield weight / (carry capacity × [`EQUIP_SHARE`]). Capacity is
//!   Morrowind's own (Strength × `fEncumbranceStrMult`, the sheet's `capacity` stat; `OpenMW`
//!   `getCapacity`); the share turns it into an equip-load capacity.
//! - **Overburden**: carrying more than capacity is past every tier ([`OVERBURDENED`]), whatever is
//!   worn: Morrowind's own rule (`OpenMW` `apps/openmw/mwclass/npc.cpp` 890-892 and 920-921 @
//!   `388d36c`: move speed and jump 0 when the normalized encumbrance is over 1; zero capacity with
//!   any load is over, `getNormalizedEncumbrance`).

use sf_tunables::{Def, Lifetime, Net, Scope, Source, def};

/// Share of the carry capacity that is the equip-load capacity. At 0.85 and Strength 50 a full glass
/// set rolls light, bonemold and steel medium, ebony heavy, daedric not at all (spec table).
pub const EQUIP_SHARE: Def<f32> = def!(float "mw.combat.load.equip_share" = 0.85)
    .range(0.2, 2.0)
    .help("Equip-load capacity as a share of the carry capacity (Strength x fEncumbranceStrMult): sets which armour rolls light, medium or heavy")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Every load tunable, in [`LoadParams::from_values`] order.
pub const TUNABLES: [&Def<f32>; 1] = [&EQUIP_SHARE];

/// The ratio of an overburdened fighter: finite (the tiers read a non-finite ratio as light) and
/// past any tier's range.
pub const OVERBURDENED: f32 = f32::MAX;

/// The load tunables' values ([`Default`]: the declared defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoadParams {
    pub equip_share: f32,
}

impl Default for LoadParams {
    fn default() -> Self {
        Self { equip_share: EQUIP_SHARE.default_value() }
    }
}

impl LoadParams {
    /// From the tunables' live values.
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self { equip_share: read(&EQUIP_SHARE) }
    }

    /// The equip-load ratio of a fighter wearing `worn` weight with carry `capacity`, carrying
    /// `carried` in all (module docs). Nothing worn is 0; a zero capacity with anything worn or
    /// carried is [`OVERBURDENED`].
    #[must_use]
    pub fn ratio(&self, worn: f32, capacity: f32, carried: f32) -> f32 {
        if carried > 0.0 && (capacity <= 0.0 || carried > capacity) {
            return OVERBURDENED;
        }
        if worn <= 0.0 {
            return 0.0;
        }
        let equip = capacity * self.equip_share;
        if equip > 0.0 { worn / equip } else { OVERBURDENED }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_action::LoadClass;
    use sf_combat::LoadTiers;

    /// Full vanilla sets (helm, cuirass, two pauldrons, greaves, boots, two gauntlets or bracers;
    /// UESP "Morrowind:Base Armor"), worn weight.
    const SETS: [(&str, f32); 5] = [("glass", 45.0), ("bonemold", 81.4), ("steel", 103.0), ("ebony", 206.0), ("daedric", 309.0)];

    fn class(worn: f32, strength: f32) -> LoadClass {
        LoadTiers::default().classify(LoadParams::default().ratio(worn, strength * 5.0, worn))
    }

    #[test]
    fn full_sets_at_strength_50_take_the_spec_classes() {
        let got: Vec<_> = SETS.iter().map(|&(_, w)| class(w, 50.0)).collect();
        assert_eq!(got, [LoadClass::Light, LoadClass::Medium, LoadClass::Medium, LoadClass::Heavy, LoadClass::Over]);
        // Daedric rolls from Strength 73.
        assert_eq!(class(309.0, 72.0), LoadClass::Over);
        assert_eq!(class(309.0, 73.0), LoadClass::Heavy);
    }

    #[test]
    #[allow(clippy::float_cmp)] // exact by construction
    fn ratio_edges() {
        let p = LoadParams::default();
        assert!((p.ratio(85.0, 200.0, 85.0) - 0.5).abs() < 1e-6, "85 / (200 x 0.85)");
        assert_eq!(p.ratio(0.0, 200.0, 0.0), 0.0, "bare");
        assert_eq!(p.ratio(0.0, 200.0, 250.0), OVERBURDENED, "bare but overburdened");
        assert!((p.ratio(17.0, 200.0, 200.0) - 0.1).abs() < 1e-6, "exactly at capacity is not over: 17 / 170");
        assert_eq!(p.ratio(10.0, 0.0, 10.0), OVERBURDENED, "no capacity");
        assert_eq!(p.ratio(0.0, 0.0, 0.0), 0.0, "nothing at all");
        assert_eq!(LoadTiers::default().classify(OVERBURDENED), LoadClass::Over);
    }

    /// Prints every full set's class at Strength 30 / 50 / 80 (calibration table for CB-19).
    #[test]
    #[ignore = "measurement: vanilla full sets' load class by Strength"]
    fn print_full_set_classes() {
        for (name, w) in SETS {
            let row: Vec<_> = [30.0, 50.0, 80.0].iter().map(|&s| format!("Str {s}: {:?} ({:.2})", class(w, s), w / (s * 5.0 * 0.85))).collect();
            println!("{name:>9} {w:>6.1}  {}", row.join("  "));
        }
    }
}
