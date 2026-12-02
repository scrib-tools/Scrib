//! Every landed blow as a push on the defender's body (`bevyrrowind/docs/specs/delirium-reactions.md` "Every hit";
//! replaces the Medium/Large tier tints of `AN41a`, BG-175): the rules' push (`sf_combat::Outcome::push`, the
//! formula in [`crate::push`]) goes to Delirium's partial ragdoll at the hit point, times [`SCALE`]. The request
//! itself (a landed hit -> one `TintRequested`) is `mw_player_bevy::hit_tint`.
//!
//! [`SCALE`] 0 sends no request: the reaction clip alone, the look before Delirium took hits (the owner's A/B arm).
//! The clip stays the move either way (owner 2026-11-26: the clip, its root motion and its windows are the game).

use sf_combat::Tier;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// The share of the rules' push that reaches the body (1 = the formula's push; 0 = no physical reaction, the clip
/// alone: the A/B arm).
pub const SCALE: Def<f32> = def!(float "mw.tint.hit.scale" = 1.0)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Hit push on the body (Delirium): share of the rules' push applied (0 = the reaction clip alone)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every hit tint tunable, in [`HitTintParams::from_values`] order.
pub const TUNABLES: [&Def<f32>; 1] = [&SCALE];

/// The hit tint tunables' values ([`Default`]: the declared defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitTintParams {
    pub scale: f32,
}

impl Default for HitTintParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl HitTintParams {
    /// The params with each of [`TUNABLES`] read by `read` (live values: the tunables store).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self { scale: read(&SCALE) }
    }

    /// The push (N s) a blow of `tier` with the rules' `push` gives the partial ragdoll; `None` at scale 0, for no
    /// push, and for knockdowns and deaths (the full takeover takes those, `mw_delirium_bevy`).
    #[must_use]
    pub fn push(&self, tier: Tier, push: f32) -> Option<f32> {
        let ns = push.max(0.0) * self.scale.max(0.0);
        match tier {
            Tier::Knockdown | Tier::Death => None,
            Tier::Additive | Tier::Small | Tier::Medium | Tier::Large => (ns > 0.0).then_some(ns),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reaction_tier_pushes_and_zero_asks_for_nothing() {
        let p = HitTintParams::default();
        for tier in [Tier::Additive, Tier::Small, Tier::Medium, Tier::Large] {
            assert_eq!(p.push(tier, 30.0), Some(30.0), "{tier:?}");
        }
        for tier in [Tier::Knockdown, Tier::Death] {
            assert_eq!(p.push(tier, 30.0), None, "{tier:?}: the takeover's");
        }
        assert_eq!(p.push(Tier::Large, 0.0), None, "no push from the rules");
        let off = HitTintParams::from_values(|d| if d.name() == SCALE.name() { 0.0 } else { d.default_value() });
        assert_eq!(off.push(Tier::Large, 30.0), None, "scale 0: the clip alone (the A/B arm)");
    }
}
