//! NPC fighters (C17a; `bevyrrowind/docs/specs/combat-adapter.md` "NPC fighters (C17a)"): when a world NPC becomes a
//! fighter (near a drawn weapon) and when it is a walker again. The promotion itself is `mw_player_bevy::npc_fighters`.

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// A walker within this distance of a drawn (or drawing) weapon becomes a fighter. 6 m: sword reach + step-in + a
/// roll, so the fighter exists before a swing can reach it.
pub const PROMOTE_RADIUS: Def<f32> = def!(float "mw.combat.npc.promote_radius_m" = 6.0)
    .range(1.0, 50.0)
    .unit(Unit::Meters)
    .help("NPC fighters: a walker this close to a drawn weapon becomes a fighter")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// A fighter with no drawn weapon within the radius + [`DEMOTE_MARGIN`] for this long is a walker again.
pub const DEMOTE_S: Def<f32> = def!(float "mw.combat.npc.demote_s" = 5.0)
    .range(0.0, 120.0)
    .unit(Unit::Seconds)
    .help("NPC fighters: seconds with no drawn weapon near before a fighter is a walker again")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Hysteresis: demotion counts only beyond the promote radius plus this.
pub const DEMOTE_MARGIN: Def<f32> = def!(float "mw.combat.npc.demote_margin_m" = 2.0)
    .range(0.0, 20.0)
    .unit(Unit::Meters)
    .help("NPC fighters: extra distance beyond the promote radius before the demotion timer runs")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Every NPC fighter tunable, in [`NpcParams::from_values`] order.
pub const TUNABLES: [&Def<f32>; 3] = [&PROMOTE_RADIUS, &DEMOTE_S, &DEMOTE_MARGIN];

/// The NPC fighter tunables' values ([`Default`]: the declared defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NpcParams {
    /// m.
    pub promote_radius: f32,
    /// s.
    pub demote_s: f32,
    /// m.
    pub demote_margin: f32,
}

impl Default for NpcParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl NpcParams {
    /// The params with each of [`TUNABLES`] read by `read` (live values: the tunables store).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self { promote_radius: read(&PROMOTE_RADIUS), demote_s: read(&DEMOTE_S), demote_margin: read(&DEMOTE_MARGIN) }
    }

    /// Whether a weapon `distance` m away promotes a walker.
    #[must_use]
    pub fn promotes(&self, distance: f32) -> bool {
        distance <= self.promote_radius
    }

    /// Whether a weapon `distance` m away keeps a fighter (the demotion timer doesn't run).
    #[must_use]
    pub fn keeps(&self, distance: f32) -> bool {
        distance <= self.promote_radius + self.demote_margin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keep_band_is_wider_than_the_promote_radius() {
        let p = NpcParams::default();
        assert!(p.promotes(6.0) && !p.promotes(6.5));
        assert!(p.keeps(7.9) && !p.keeps(8.1));
    }
}
