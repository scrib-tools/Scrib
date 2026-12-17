//! `mw.travel.*` tunables (travel-adapter.md "Tunables"); the speeds of the vehicles are the kind rows' own field.

use sf_tunables::{AnyDef, Def, Lifetime, Net, RegisterError, Scope, Source, Tunables, Unit, def};

/// `mw.travel.stop_merge_m`: [`MwTravelParams::stop_merge_m`].
pub const STOP_MERGE_M: Def<f32> = def!(float "mw.travel.stop_merge_m" = 40.0)
    .range(1.0, 200.0)
    .unit(Unit::Meters)
    .help("A destination within this of a same-kind provider's stop lands on that stop; farther, on an arrival-only stop")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.travel.vehicle_bind_m`: [`MwTravelParams::vehicle_bind_m`].
pub const VEHICLE_BIND_M: Def<f32> = def!(float "mw.travel.vehicle_bind_m" = 30.0)
    .range(1.0, 100.0)
    .unit(Unit::Meters)
    .help("A provider binds to the nearest vehicle reference of its kind within this (operators stand 6-20 m from theirs)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.travel.operator_leash_m`: [`MwTravelParams::operator_leash_m`].
pub const OPERATOR_LEASH_M: Def<f32> = def!(float "mw.travel.operator_leash_m" = 50.0)
    .range(5.0, 500.0)
    .unit(Unit::Meters)
    .help("An operator farther than this from their stop's board point offers no rides until back (read by the operator status, TV26)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.travel.route_time`: [`MwTravelParams::route_time`].
pub const ROUTE_TIME: Def<bool> = def!(bool "mw.travel.route_time" = false)
    .help("A trip takes the time its route needs at the vehicle's speed (modern); off: the classic hours by distance")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The adapter's tunables, for the game catalog.
pub const TUNABLES: &[&dyn AnyDef] = &[&STOP_MERGE_M, &VEHICLE_BIND_M, &OPERATOR_LEASH_M, &ROUTE_TIME];

/// The values the adapter reads, rebuilt from the [`Tunables`] store.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MwTravelParams {
    pub stop_merge_m: f32,
    pub vehicle_bind_m: f32,
    pub operator_leash_m: f32,
    /// The modern time rules ([`super::TravelOptions::modern`]).
    pub route_time: bool,
}

impl Default for MwTravelParams {
    fn default() -> Self {
        Self {
            stop_merge_m: STOP_MERGE_M.default_value(),
            vehicle_bind_m: VEHICLE_BIND_M.default_value(),
            operator_leash_m: OPERATOR_LEASH_M.default_value(),
            route_time: ROUTE_TIME.default_value(),
        }
    }
}

impl MwTravelParams {
    /// Registers [`TUNABLES`] (once; the owning plugin calls it).
    pub fn register(store: &mut Tunables) -> Result<(), RegisterError> {
        store.register_all(TUNABLES).map(drop)
    }

    /// The effective values; an unregistered name is an error.
    pub fn from_store(store: &Tunables) -> Result<Self, RegisterError> {
        let f = |d: &Def<f32>| -> Result<f32, RegisterError> { Ok(store.read(store.id_of(d)?)) };
        Ok(Self {
            stop_merge_m: f(&STOP_MERGE_M)?,
            vehicle_bind_m: f(&VEHICLE_BIND_M)?,
            operator_leash_m: f(&OPERATOR_LEASH_M)?,
            route_time: store.read(store.id_of(&ROUTE_TIME)?),
        })
    }
}
