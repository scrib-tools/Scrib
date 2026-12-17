//! The tunables TV1 uses (travel.md "Budgets and tunables"); the rest wait for the slice that reads them.

use sf_tunables::{AnyDef, Def, Lifetime, Net, RegisterError, Scope, Source, Tunables, Unit, def};

/// `travel.fade.out_s`: [`TravelParams::fade_out_s`].
pub const FADE_OUT_S: Def<f32> = def!(float "travel.fade.out_s" = 1.0)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("Real-time fade to black before an instant trip moves the party (presentation only; gameplay never waits)")
    .source(Source::Reference("OpenMW travel window fade, travel.md \"Budgets and tunables\""))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `travel.fade.in_s`: [`TravelParams::fade_in_s`].
pub const FADE_IN_S: Def<f32> = def!(float "travel.fade.in_s" = 1.0)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("Real-time fade back in after an instant trip (presentation only)")
    .source(Source::Reference("OpenMW travel window fade, travel.md \"Budgets and tunables\""))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `travel.follow.radius_m`: [`TravelParams::follow_radius_m`].
pub const FOLLOW_RADIUS_M: Def<f32> = def!(float "travel.follow.radius_m" = 12.0)
    .range(0.0, 100.0)
    .unit(Unit::Meters)
    .help("How far a follower may be from the buyer and still travel with them (read by the adapter's follower query)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `travel.follow.ring_m`: [`TravelParams::follow_ring_m`].
pub const FOLLOW_RING_M: Def<f32> = def!(float "travel.follow.ring_m" = 1.5)
    .range(0.5, 10.0)
    .unit(Unit::Meters)
    .help("Radius of the ring round the arrival pose where followers appear")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `travel.route.detour_ratio`: [`TravelParams::detour_ratio`].
pub const DETOUR_RATIO: Def<f32> = def!(float "travel.route.detour_ratio" = 1.3)
    .range(1.0, 3.0)
    .unit(Unit::Ratio)
    .help("Route length over straight 2D distance when no nav route measured it (Stage 1 scaffold, gone with TV2)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `travel.route.speed_mps`: [`TravelParams::speed_mps`].
pub const ROUTE_SPEED_MPS: Def<f32> = def!(float "travel.route.speed_mps" = 4.0)
    .range(0.5, 50.0)
    .unit(Unit::None)
    .help("Route speed in metres per second when neither the route nor its vehicle profile gives one")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `travel.recall.anchors_count`: [`TravelParams::anchors_count`].
pub const ANCHORS_COUNT: Def<u32> = def!(count "travel.recall.anchors_count" = 1)
    .range(1, 16)
    .unit(Unit::Count)
    .help("Recall anchors a player keeps; setting one more replaces the oldest")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `travel.place.max_door_hops`: [`TravelParams::max_door_hops`].
pub const MAX_DOOR_HOPS: Def<u32> = def!(count "travel.place.max_door_hops" = 8)
    .range(1, 64)
    .unit(Unit::Count)
    .help("Doors the nearest-place search walks from an interior before it gives up")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `travel.operator.replace_delay_s`: [`TravelParams::replace_delay_s`].
pub const REPLACE_DELAY_S: Def<f32> = def!(float "travel.operator.replace_delay_s" = 86_400.0)
    .range(0.0, 2_592_000.0)
    .unit(Unit::Seconds)
    .help("Game seconds from an operator's vacancy to its replacement being allowed to spawn (one game day)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `travel.operator.spawn_min_dist_m`: [`TravelParams::spawn_min_dist_m`].
pub const SPAWN_MIN_DIST_M: Def<f32> = def!(float "travel.operator.spawn_min_dist_m" = 60.0)
    .range(0.0, 500.0)
    .unit(Unit::Meters)
    .help("A replacement operator only spawns farther than this from every player")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The travel core's tunables (`travel.*`), for the game catalog and the plugin that registers them.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &FADE_OUT_S,
    &FADE_IN_S,
    &FOLLOW_RADIUS_M,
    &FOLLOW_RING_M,
    &DETOUR_RATIO,
    &ROUTE_SPEED_MPS,
    &ANCHORS_COUNT,
    &MAX_DOOR_HOPS,
    &REPLACE_DELAY_S,
    &SPAWN_MIN_DIST_M,
];

/// The values the core reads, rebuilt from the [`Tunables`] store.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TravelParams {
    pub fade_out_s: f32,
    pub fade_in_s: f32,
    pub follow_radius_m: f32,
    pub follow_ring_m: f32,
    pub detour_ratio: f32,
    pub speed_mps: f32,
    pub anchors_count: u32,
    pub max_door_hops: u32,
    /// Game seconds.
    pub replace_delay_s: f32,
    pub spawn_min_dist_m: f32,
}

impl Default for TravelParams {
    fn default() -> Self {
        Self {
            fade_out_s: FADE_OUT_S.default_value(),
            fade_in_s: FADE_IN_S.default_value(),
            follow_radius_m: FOLLOW_RADIUS_M.default_value(),
            follow_ring_m: FOLLOW_RING_M.default_value(),
            detour_ratio: DETOUR_RATIO.default_value(),
            speed_mps: ROUTE_SPEED_MPS.default_value(),
            anchors_count: ANCHORS_COUNT.default_value(),
            max_door_hops: MAX_DOOR_HOPS.default_value(),
            replace_delay_s: REPLACE_DELAY_S.default_value(),
            spawn_min_dist_m: SPAWN_MIN_DIST_M.default_value(),
        }
    }
}

impl TravelParams {
    /// Registers [`TUNABLES`] (once; the owning plugin calls it).
    pub fn register(store: &mut Tunables) -> Result<(), RegisterError> {
        store.register_all(TUNABLES).map(drop)
    }

    /// Reads the effective values; an unregistered name is an error.
    pub fn from_store(store: &Tunables) -> Result<Self, RegisterError> {
        let f = |d: &Def<f32>| -> Result<f32, RegisterError> { Ok(store.read(store.id_of(d)?)) };
        let n = |d: &Def<u32>| -> Result<u32, RegisterError> { Ok(store.read(store.id_of(d)?)) };
        Ok(Self {
            fade_out_s: f(&FADE_OUT_S)?,
            fade_in_s: f(&FADE_IN_S)?,
            follow_radius_m: f(&FOLLOW_RADIUS_M)?,
            follow_ring_m: f(&FOLLOW_RING_M)?,
            detour_ratio: f(&DETOUR_RATIO)?,
            speed_mps: f(&ROUTE_SPEED_MPS)?,
            anchors_count: n(&ANCHORS_COUNT)?,
            max_door_hops: n(&MAX_DOOR_HOPS)?,
            replace_delay_s: f(&REPLACE_DELAY_S)?,
            spawn_min_dist_m: f(&SPAWN_MIN_DIST_M)?,
        })
    }
}
