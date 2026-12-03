//! Errand settings (`AI31`, `docs/specs/ai.md` "Errands, operators and links"): the `ai.errand.*` tunables the
//! host's [`sf_ai::errand::Errand`] steps read (the walker host, `mw_walkers_bevy::errand`). Host only, at tick
//! boundaries.

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

/// `ai.errand.spot_radius_m`: [`AiErrandSettings::spot_radius_m`].
pub const ERRAND_SPOT_RADIUS_M: Def<f32> = def!(float "ai.errand.spot_radius_m" = 5.0)
    .range(1.0, 20.0)
    .unit(Unit::Meters)
    .help("How far from an errand's place anchor a put-down slot may be (beyond: the nearest valid floor)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.errand.give_wait_s`: [`AiErrandSettings::give_wait_s`].
pub const ERRAND_GIVE_WAIT_S: Def<f32> = def!(float "ai.errand.give_wait_s" = 60.0)
    .range(5.0, 300.0)
    .unit(Unit::Seconds)
    .help("Game seconds a giver waits for its recipient (away, gone or holding something) before it puts the prop down")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.errand.reach_m`: [`AiErrandSettings::reach_m`].
pub const ERRAND_REACH_M: Def<f32> = def!(float "ai.errand.reach_m" = 0.9)
    .range(0.3, 3.0)
    .unit(Unit::Meters)
    .help("Horizontal distance from the carrier's feet within which it picks a prop up, puts it down or hands it over")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// This module's live tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&ERRAND_SPOT_RADIUS_M, &ERRAND_GIVE_WAIT_S, &ERRAND_REACH_M];

/// Live errand settings bound from [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiErrandSettings {
    pub spot_radius_m: f32,
    pub give_wait_s: f32,
    pub reach_m: f32,
}

impl Default for AiErrandSettings {
    fn default() -> Self {
        Self {
            spot_radius_m: ERRAND_SPOT_RADIUS_M.default_value(),
            give_wait_s: ERRAND_GIVE_WAIT_S.default_value(),
            reach_m: ERRAND_REACH_M.default_value(),
        }
    }
}

/// Inserts [`AiErrandSettings`] (unless present) and binds the `ai.errand.*` [`TUNABLES`] to it.
pub fn add_errand_tunables(app: &mut App) {
    app.init_resource::<AiErrandSettings>();
    let _spot = app.add_tunable(&ERRAND_SPOT_RADIUS_M).bind_resource(|s: &mut AiErrandSettings, v| s.spot_radius_m = v);
    let _wait = app.add_tunable(&ERRAND_GIVE_WAIT_S).bind_resource(|s: &mut AiErrandSettings, v| s.give_wait_s = v);
    let _reach = app.add_tunable(&ERRAND_REACH_M).bind_resource(|s: &mut AiErrandSettings, v| s.reach_m = v);
}
