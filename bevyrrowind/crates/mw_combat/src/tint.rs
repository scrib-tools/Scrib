//! Combat hits as physics stagger tints (`superfargoth/docs/specs/physics-tint.md` "Hits: bands and combat tiers",
//! `AN41a`): a Medium or Large reaction on a defender asks for a `Stagger` on its animated body, how hard and with what
//! blow. The request itself (a landed hit -> one `TintRequested`) is `mw_player_bevy::hit_tint`.
//!
//! An intensity of 0 sends no request: the reaction clip alone, today's look (the A/B arm). The clip stays the move
//! either way (owner 2026-11-26: Large hits get the tint too; the clip, its root motion and its windows are the game).

use sf_combat::Tier;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// How hard a Medium reaction's stagger is, 0-1 (the share of the profile's weight and dip).
pub const MEDIUM_INTENSITY: Def<f32> = def!(float "mw.tint.medium.intensity" = 0.6)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Physics stagger on a Medium hit reaction: intensity 0-1 (0 = no stagger, the clip alone)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// How hard a Large reaction's stagger is, 0-1 (`docs/roadmaps/anim.md` `AN41a`: default 1).
pub const LARGE_INTENSITY: Def<f32> = def!(float "mw.tint.large.intensity" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Physics stagger on a Large hit reaction: intensity 0-1 (0 = no stagger, the clip alone)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The blow a Medium reaction hands the stagger, N s, from the attacker toward the defender at the hit point (the
/// provider scales it by the profile's `anim.tint.stagger.impulse_gain`). Inside the spec's stagger band (10-25 N s).
pub const MEDIUM_IMPULSE: Def<f32> = def!(float "mw.tint.medium.impulse_ns" = 15.0)
    .range(0.0, 100.0)
    .unit(Unit::None)
    .help("Physics stagger on a Medium hit reaction: the blow's momentum (N s) at the hit point")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The blow a Large reaction hands the stagger, N s (the top of the spec's stagger band).
pub const LARGE_IMPULSE: Def<f32> = def!(float "mw.tint.large.impulse_ns" = 25.0)
    .range(0.0, 100.0)
    .unit(Unit::None)
    .help("Physics stagger on a Large hit reaction: the blow's momentum (N s) at the hit point")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every hit tint tunable, in [`HitTintParams::from_values`] order.
pub const TUNABLES: [&Def<f32>; 4] = [&MEDIUM_INTENSITY, &LARGE_INTENSITY, &MEDIUM_IMPULSE, &LARGE_IMPULSE];

/// The hit tint tunables' values ([`Default`]: the declared defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitTintParams {
    pub medium_intensity: f32,
    pub large_intensity: f32,
    /// N s.
    pub medium_impulse: f32,
    /// N s.
    pub large_impulse: f32,
}

impl Default for HitTintParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl HitTintParams {
    /// The params with each of [`TUNABLES`] read by `read` (live values: the tunables store).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            medium_intensity: read(&MEDIUM_INTENSITY),
            large_intensity: read(&LARGE_INTENSITY),
            medium_impulse: read(&MEDIUM_IMPULSE),
            large_impulse: read(&LARGE_IMPULSE),
        }
    }

    /// The stagger a reaction of `tier` asks for: (intensity 0-1, blow N s); `None` for every other tier and at
    /// intensity 0 (no request: the clip alone).
    #[must_use]
    pub fn stagger(&self, tier: Tier) -> Option<(f32, f32)> {
        let (intensity, impulse) = match tier {
            Tier::Medium => (self.medium_intensity, self.medium_impulse),
            Tier::Large => (self.large_intensity, self.large_impulse),
            Tier::Additive | Tier::Small | Tier::Knockdown | Tier::Death => return None,
        };
        (intensity > 0.0).then_some((intensity.min(1.0), impulse.max(0.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn medium_and_large_ask_for_a_stagger_and_zero_asks_for_nothing() {
        let p = HitTintParams::default();
        assert_eq!(p.stagger(Tier::Medium), Some((0.6, 15.0)));
        assert_eq!(p.stagger(Tier::Large), Some((1.0, 25.0)));
        for tier in [Tier::Additive, Tier::Small, Tier::Knockdown, Tier::Death] {
            assert_eq!(p.stagger(tier), None, "{tier:?}: no tint (a flinch, or a takeover)");
        }
        let off = HitTintParams::from_values(|d| if d.name() == "mw.tint.large.intensity" { 0.0 } else { d.default_value() });
        assert_eq!(off.stagger(Tier::Large), None, "intensity 0: the clip alone (the A/B arm)");
        assert_eq!(off.stagger(Tier::Medium), Some((0.6, 15.0)));
    }
}
