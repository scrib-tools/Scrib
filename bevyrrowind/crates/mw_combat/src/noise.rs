//! Combat noise (C15; `bevyrrowind/docs/specs/combat-adapter.md` "Events and combat noise (C15)"): how far a landed
//! hit is heard. The report itself (a landed hit → one perception noise) is `mw_player_bevy::combat_noise`.

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// Open-air reach of a landed, unguarded hit (flesh or armour struck). Above a sprinting footstep
/// (`mw.ai.noise.sprint_step_m`, 18 m): a fight is heard further than the feet in it.
pub const HIT_M: Def<f32> = def!(float "mw.combat.noise.hit_m" = 20.0)
    .range(0.0, 100.0)
    .unit(Unit::Meters)
    .help("Combat noise: open-air reach of a landed hit (before the listener's hearing and the weather)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Open-air reach of a hit that met a guard (a held or broken block): weapon on weapon or shield, the loudest.
pub const CLASH_M: Def<f32> = def!(float "mw.combat.noise.clash_m" = 30.0)
    .range(0.0, 100.0)
    .unit(Unit::Meters)
    .help("Combat noise: open-air reach of a guarded hit (weapon or shield clash)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Every combat noise tunable, in [`NoiseParams::from_values`] order.
pub const TUNABLES: [&Def<f32>; 2] = [&HIT_M, &CLASH_M];

/// The combat noise tunables' values ([`Default`]: the declared defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseParams {
    /// m.
    pub hit_m: f32,
    /// m.
    pub clash_m: f32,
}

impl Default for NoiseParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl NoiseParams {
    /// The params with each of [`TUNABLES`] read by `read` (live values: the tunables store).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self { hit_m: read(&HIT_M), clash_m: read(&CLASH_M) }
    }

    /// The reach of a hit, guarded or not, m.
    #[must_use]
    pub fn reach(&self, guarded: bool) -> f32 {
        if guarded { self.clash_m } else { self.hit_m }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guarded_hit_is_heard_at_the_clash_reach() {
        let p = NoiseParams { hit_m: 20.0, clash_m: 30.0 };
        assert_eq!((p.reach(false), p.reach(true)), (20.0, 30.0));
        assert_eq!(NoiseParams::default(), p);
    }
}
