//! Follow settings (`docs/specs/followers.md` "Following as built"): the `ai.follow.*` and `ai.escort.*` tunables the host's
//! [`sf_ai::follow`] steps read (the walker host, `mw_walkers_bevy::follow`). Host only, at tick boundaries.

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_ai::follow::{EscortTuning, FollowTuning};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

/// `ai.follow.stand_m`: [`FollowTuning::stand_m`].
pub const FOLLOW_STAND_M: Def<f32> = def!(float "ai.follow.stand_m" = 3.66)
    .range(0.5, 30.0)
    .unit(Unit::Meters)
    .help("How far from its leader a follower stops (feet to feet)")
    .source(Source::Reference("OpenMW aifollow.cpp:124-140, 256 units between two people"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.band_m`: [`FollowTuning::band_m`].
pub const FOLLOW_BAND_M: Def<f32> = def!(float "ai.follow.band_m" = 0.43)
    .range(0.0, 5.0)
    .unit(Unit::Meters)
    .help("A follower stops this much closer and starts again this much farther than its stop distance")
    .source(Source::Reference("OpenMW aifollow.cpp:193-196, 30 units"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.run_m`: [`FollowTuning::run_m`].
pub const FOLLOW_RUN_M: Def<f32> = def!(float "ai.follow.run_m" = 6.43)
    .range(1.0, 100.0)
    .unit(Unit::Meters)
    .help("A follower farther than this from its leader runs")
    .source(Source::Reference("OpenMW aifollow.cpp:219, 450 units"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.walk_m`: [`FollowTuning::walk_m`].
pub const FOLLOW_WALK_M: Def<f32> = def!(float "ai.follow.walk_m" = 4.64)
    .range(1.0, 100.0)
    .unit(Unit::Meters)
    .help("A running follower nearer than this walks again, unless its leader is faster than its walk")
    .source(Source::Reference("OpenMW aifollow.cpp:222, 325 units"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.next_m`: [`FollowTuning::next_m`].
pub const FOLLOW_NEXT_M: Def<f32> = def!(float "ai.follow.next_m" = 2.74)
    .range(0.0, 20.0)
    .unit(Unit::Meters)
    .help("Every follower but the leader's first keeps this much more distance")
    .source(Source::Reference("OpenMW aifollow.cpp:127-138, 192 units between two people"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.join_m`: [`FollowTuning::join_m`].
pub const FOLLOW_JOIN_M: Def<f32> = def!(float "ai.follow.join_m" = 5.49)
    .range(0.0, 1000.0)
    .unit(Unit::Meters)
    .help("A follower by its own record sets off once its leader is this near its stop distance (one told by a script at once)")
    .source(Source::Reference("OpenMW aifollow.cpp:143-158, 384 units"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.run_ratio`: [`FollowTuning::run_ratio`].
pub const FOLLOW_RUN_RATIO: Def<f32> = def!(float "ai.follow.run_ratio" = 2.0)
    .range(1.0, 5.0)
    .unit(Unit::Ratio)
    .help("A follower's running speed over its walking speed")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.catch_up_ratio`: [`FollowTuning::catch_up_ratio`].
pub const FOLLOW_CATCH_UP_RATIO: Def<f32> = def!(float "ai.follow.catch_up_ratio" = 1.15)
    .range(1.0, 3.0)
    .unit(Unit::Ratio)
    .help("A follower that is behind runs at least this much faster than its leader moves")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.max_mps`: [`FollowTuning::max_mps`].
pub const FOLLOW_MAX_MPS: Def<f32> = def!(float "ai.follow.max_mps" = 7.5)
    .range(1.0, 30.0)
    .unit(Unit::None)
    .help("No follower runs faster than this, m/s (its own walk aside), however fast its leader is")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.match_share`: [`FollowTuning::match_share`].
pub const FOLLOW_MATCH_SHARE: Def<f32> = def!(float "ai.follow.match_share" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("A follower close behind a leader that moves at this share of its walking speed or more takes the leader's speed")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.reaim_m`: [`FollowTuning::reaim_m`].
pub const FOLLOW_REAIM_M: Def<f32> = def!(float "ai.follow.reaim_m" = 1.0)
    .range(0.1, 20.0)
    .unit(Unit::Meters)
    .help("A follower asks for a new path once its leader is this far from where it was heading")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.reaim_share`: [`FollowTuning::reaim_share`].
pub const FOLLOW_REAIM_SHARE: Def<f32> = def!(float "ai.follow.reaim_share" = 0.1)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("The same as a share of the distance to the leader, when that is more")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.follow.face_deg`: [`FollowTuning::face_deg`].
pub const FOLLOW_FACE_DEG: Def<f32> = def!(float "ai.follow.face_deg" = 45.0)
    .range(0.0, 180.0)
    .unit(Unit::Degrees)
    .help("A standing follower turns to its leader once it looks this far away from it")
    .source(Source::Reference("OpenMW aifollow.cpp:198-208, 45 degrees"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.escort.wait_m`: [`EscortTuning::wait_m`].
pub const ESCORT_WAIT_M: Def<f32> = def!(float "ai.escort.wait_m" = 6.43)
    .range(0.5, 100.0)
    .unit(Unit::Meters)
    .help("Someone leading a person to a place stops and waits once they are this far behind (plus half its own size)")
    .source(Source::Reference("OpenMW aiescort.cpp:123, 450 units"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.escort.resume_m`: [`EscortTuning::resume_m`].
pub const ESCORT_RESUME_M: Def<f32> = def!(float "ai.escort.resume_m" = 3.57)
    .range(0.5, 100.0)
    .unit(Unit::Meters)
    .help("Someone waiting for the person it leads goes on once they are this near (plus half its own size)")
    .source(Source::Reference("OpenMW aiescort.cpp:130, 250 units"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// This module's live tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &FOLLOW_STAND_M,
    &FOLLOW_BAND_M,
    &FOLLOW_RUN_M,
    &FOLLOW_WALK_M,
    &FOLLOW_NEXT_M,
    &FOLLOW_JOIN_M,
    &FOLLOW_RUN_RATIO,
    &FOLLOW_CATCH_UP_RATIO,
    &FOLLOW_MAX_MPS,
    &FOLLOW_MATCH_SHARE,
    &FOLLOW_REAIM_M,
    &FOLLOW_REAIM_SHARE,
    &FOLLOW_FACE_DEG,
    &ESCORT_WAIT_M,
    &ESCORT_RESUME_M,
];

/// Live follow settings bound from [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiFollowSettings(pub FollowTuning);

impl Default for AiFollowSettings {
    fn default() -> Self {
        Self(FollowTuning {
            stand_m: FOLLOW_STAND_M.default_value(),
            band_m: FOLLOW_BAND_M.default_value(),
            run_m: FOLLOW_RUN_M.default_value(),
            walk_m: FOLLOW_WALK_M.default_value(),
            next_m: FOLLOW_NEXT_M.default_value(),
            join_m: FOLLOW_JOIN_M.default_value(),
            run_ratio: FOLLOW_RUN_RATIO.default_value(),
            catch_up_ratio: FOLLOW_CATCH_UP_RATIO.default_value(),
            max_mps: FOLLOW_MAX_MPS.default_value(),
            match_share: FOLLOW_MATCH_SHARE.default_value(),
            reaim_m: FOLLOW_REAIM_M.default_value(),
            reaim_share: FOLLOW_REAIM_SHARE.default_value(),
            face_deg: FOLLOW_FACE_DEG.default_value(),
        })
    }
}

/// Live escort settings bound from [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiEscortSettings(pub EscortTuning);

impl Default for AiEscortSettings {
    fn default() -> Self {
        Self(EscortTuning { wait_m: ESCORT_WAIT_M.default_value(), resume_m: ESCORT_RESUME_M.default_value() })
    }
}

/// Inserts [`AiFollowSettings`] and [`AiEscortSettings`] (unless present) and binds the [`TUNABLES`] to them.
pub fn add_follow_tunables(app: &mut App) {
    app.init_resource::<AiFollowSettings>().init_resource::<AiEscortSettings>();
    let _wait_m = app.add_tunable(&ESCORT_WAIT_M).bind_resource(|s: &mut AiEscortSettings, v| s.0.wait_m = v);
    let _resume_m = app.add_tunable(&ESCORT_RESUME_M).bind_resource(|s: &mut AiEscortSettings, v| s.0.resume_m = v);
    let _stand_m = app.add_tunable(&FOLLOW_STAND_M).bind_resource(|s: &mut AiFollowSettings, v| s.0.stand_m = v);
    let _band_m = app.add_tunable(&FOLLOW_BAND_M).bind_resource(|s: &mut AiFollowSettings, v| s.0.band_m = v);
    let _run_m = app.add_tunable(&FOLLOW_RUN_M).bind_resource(|s: &mut AiFollowSettings, v| s.0.run_m = v);
    let _walk_m = app.add_tunable(&FOLLOW_WALK_M).bind_resource(|s: &mut AiFollowSettings, v| s.0.walk_m = v);
    let _next_m = app.add_tunable(&FOLLOW_NEXT_M).bind_resource(|s: &mut AiFollowSettings, v| s.0.next_m = v);
    let _join_m = app.add_tunable(&FOLLOW_JOIN_M).bind_resource(|s: &mut AiFollowSettings, v| s.0.join_m = v);
    let _run_ratio = app.add_tunable(&FOLLOW_RUN_RATIO).bind_resource(|s: &mut AiFollowSettings, v| s.0.run_ratio = v);
    let _catch_up_ratio = app.add_tunable(&FOLLOW_CATCH_UP_RATIO).bind_resource(|s: &mut AiFollowSettings, v| s.0.catch_up_ratio = v);
    let _max_mps = app.add_tunable(&FOLLOW_MAX_MPS).bind_resource(|s: &mut AiFollowSettings, v| s.0.max_mps = v);
    let _match_share = app.add_tunable(&FOLLOW_MATCH_SHARE).bind_resource(|s: &mut AiFollowSettings, v| s.0.match_share = v);
    let _reaim_m = app.add_tunable(&FOLLOW_REAIM_M).bind_resource(|s: &mut AiFollowSettings, v| s.0.reaim_m = v);
    let _reaim_share = app.add_tunable(&FOLLOW_REAIM_SHARE).bind_resource(|s: &mut AiFollowSettings, v| s.0.reaim_share = v);
    let _face_deg = app.add_tunable(&FOLLOW_FACE_DEG).bind_resource(|s: &mut AiFollowSettings, v| s.0.face_deg = v);
}
