//! Equipment load (combat-load.md, C27): the game gives each fighter an equip-load ratio (worn
//! weight over what it carries comfortably); the tiers classify it into the body's
//! [`LoadClass`], and a sheet's dodge moves pick their variant by it (`MoveDef::load`): a light
//! roll, a medium one, a heavy one, none over the cap. Tiers are the Souls games' (Dark Souls 3,
//! Elden Ring: under 30 % light, to 70 % medium, to 100 % heavy, over 100 % no roll; sources in the
//! spec).

use serde::{Deserialize, Serialize};
use sf_action::LoadClass;
use sf_tunables::{Def, Net, Source, def};

pub const MEDIUM: Def<f32> = def!(float "combat.load.medium" = 0.30)
    .range(0.0, 2.0)
    .help("Equip-load ratio from which a fighter rolls medium (shorter, later recovery)")
    .source(Source::Industry("Dark Souls 3 / Elden Ring equip load tiers, combat-load.md"))
    .net(Net::Gameplay);

pub const HEAVY: Def<f32> = def!(float "combat.load.heavy" = 0.70)
    .range(0.0, 2.0)
    .help("Equip-load ratio from which a fighter rolls heavy (slow, shortest)")
    .source(Source::Industry("Dark Souls 3 / Elden Ring equip load tiers, combat-load.md"))
    .net(Net::Gameplay);

pub const OVER: Def<f32> = def!(float "combat.load.over" = 1.0)
    .range(0.0, 3.0)
    .help("Equip-load ratio over which a fighter cannot roll or backstep")
    .source(Source::Industry("Dark Souls 3 / Elden Ring equip load tiers, combat-load.md"))
    .net(Net::Gameplay);

/// The framework's load tunables (`combat.load.*`), read where the content loads them.
pub const TUNABLES: [&Def<f32>; 3] = [&MEDIUM, &HEAVY, &OVER];

/// The tier boundaries, as equip-load ratios.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LoadTiers {
    pub medium: f32,
    pub heavy: f32,
    pub over: f32,
}

impl Default for LoadTiers {
    fn default() -> Self {
        Self { medium: MEDIUM.default_value(), heavy: HEAVY.default_value(), over: OVER.default_value() }
    }
}

impl LoadTiers {
    /// From tunable values (`read` returns a tunable's current value). Out-of-order values are
    /// sorted up (`medium <= heavy <= over`), so a live edit never inverts the tiers.
    #[must_use]
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        let medium = read(&MEDIUM);
        let heavy = read(&HEAVY).max(medium);
        Self { medium, heavy, over: read(&OVER).max(heavy) }
    }

    /// The class of an equip-load `ratio`: under `medium` Light, under `heavy` Medium, up to `over`
    /// Heavy, strictly over it Over. A non-finite or negative ratio is Light (content clamps).
    #[must_use]
    pub fn classify(&self, ratio: f32) -> LoadClass {
        if !ratio.is_finite() || ratio < self.medium {
            LoadClass::Light
        } else if ratio < self.heavy {
            LoadClass::Medium
        } else if ratio <= self.over {
            LoadClass::Heavy
        } else {
            LoadClass::Over
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_at_the_tier_edges() {
        let t = LoadTiers::default();
        let cases = [
            (0.0, LoadClass::Light),
            (0.29, LoadClass::Light),
            (0.30, LoadClass::Medium),
            (0.69, LoadClass::Medium),
            (0.70, LoadClass::Heavy),
            (1.0, LoadClass::Heavy),
            (1.01, LoadClass::Over),
            (f32::NAN, LoadClass::Light),
            (f32::INFINITY, LoadClass::Light),
            (-0.5, LoadClass::Light),
        ];
        for (ratio, class) in cases {
            assert_eq!(t.classify(ratio), class, "ratio {ratio}");
        }
    }

    #[test]
    fn inverted_values_sort_up() {
        let t = LoadTiers::from_values(|d| if d.name() == MEDIUM.name() { 0.8 } else if d.name() == HEAVY.name() { 0.5 } else { 0.6 });
        assert_eq!((t.medium, t.heavy, t.over), (0.8, 0.8, 0.8));
        assert_eq!(t.classify(0.8), LoadClass::Heavy);
        assert_eq!(t.classify(0.81), LoadClass::Over);
    }
}
