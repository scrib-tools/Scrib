//! A cover (the loading screen, the black of a door or a save) stays up until the navmesh tiles near the
//! arrival place are there (nav.md "Waiting at an arrival"), so nobody near the player stands at a tile
//! that is still being built when the picture opens.
//!
//! - **How:** a named hold ([`NAV_HOLD`]) in [`RevealHolds`], which both covers wait on.
//! - **What for:** every tile within [`ARRIVAL_WAIT_M`] of the place that is not settled. Nothing to walk
//!   on, not in the bake, failed: those are answers and hold nothing. Over a complete bake that is the
//!   reading of those tiles, which the ring does first anyway, while the cells and textures load.
//! - **Never for long:** at most [`ARRIVAL_MAX_WAIT_S`] past the moment cells and textures are ready.
//! - **While it is up**, for whatever reason, missing tiles are built at the loading pace ([`crate::rebuild`]).
//! - **No cover, no work:** the system runs only while a [`RevealGate`] holds.

use bevy_ecs::prelude::*;
use bevy_log::warn;
use bevy_time::{Real, Time};
use sf_nav::TileState;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_world::Location;
use sf_world_bevy::{FadePhase, FadeTransition, PlayerPlace, RevealGate, RevealHolds};

use crate::residency::{BakedNavRing, NavRingSettings};

/// The [`RevealHolds`] name of the tiles near the arrival place.
pub const NAV_HOLD: &str = "nav";

/// `ai.nav.arrival.wait_m`: [`NavArrivalSettings::wait_m`]. About 45 tiles of 16 m per agent class
/// outdoors: who is farther off may stand a moment. Not measured.
pub const ARRIVAL_WAIT_M: Def<f32> = def!(float "ai.nav.arrival.wait_m" = 64.0)
    .range(0.0, 4096.0)
    .unit(Unit::Meters)
    .help("A loading screen or fade waits for the navmesh tiles this near the arrival place; 0 = for none")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.arrival.max_wait_s`: [`NavArrivalSettings::max_wait_s`]. Below the reveal gate's own cap and
/// the fade's (10 s each), so this one's warning names the cause; not measured.
pub const ARRIVAL_MAX_WAIT_S: Def<f32> = def!(float "ai.nav.arrival.max_wait_s" = 5.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("Longest a loading screen or fade waits for navmesh tiles once everything else was read; 0 = never")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&ARRIVAL_WAIT_M, &ARRIVAL_MAX_WAIT_S];

/// How long a cover waits, and for which tiles (bound from the tunables).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct NavArrivalSettings {
    /// Radius around the arrival place; at most the ring's load radius counts, no other tile comes.
    pub wait_m: f32,
    /// Seconds after cells and textures are ready.
    pub max_wait_s: f32,
}

impl Default for NavArrivalSettings {
    fn default() -> Self {
        Self { wait_m: ARRIVAL_WAIT_M.default_value(), max_wait_s: ARRIVAL_MAX_WAIT_S.default_value() }
    }
}

/// The wait of the cover that is up; the default when none is.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct NavArrival {
    /// A cover is up.
    covered: bool,
    /// Tiles it waits for.
    missing: usize,
    /// Seconds waited since cells and textures were ready.
    waited: f32,
    /// It waited as long as it may.
    gave_up: bool,
}

impl NavArrival {
    /// Whether a cover is up, for tiles or for anything else: nobody sees a frame, so tiles are built as fast as it goes.
    pub fn is_covered(&self) -> bool {
        self.covered
    }
}

/// Run condition: a cover is up, or was last frame (its hold is still to be taken back).
pub(crate) fn cover_is_up(gate: Option<Res<RevealGate>>, arrival: Res<NavArrival>) -> bool {
    arrival.covered || gate.is_some_and(|g| g.is_holding())
}

/// One frame under a cover: holds it while a tile near the arrival place is not settled.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn hold_for_tiles(
    settings: Res<NavArrivalSettings>,
    ring: Res<NavRingSettings>,
    baked: Res<BakedNavRing>,
    gate: Option<Res<RevealGate>>,
    fade: Option<Res<FadeTransition>>,
    place: Option<Res<PlayerPlace>>,
    time: Option<Res<Time<Real>>>,
    holds: Option<ResMut<RevealHolds>>,
    mut arrival: ResMut<NavArrival>,
) {
    let Some(mut holds) = holds else { return };
    let Some(gate) = gate.filter(|g| g.is_holding()) else {
        *arrival = NavArrival::default();
        holds.set(NAV_HOLD, false);
        return;
    };
    arrival.covered = true;
    let wanted = settings.max_wait_s > 0.0 && settings.wait_m > 0.0 && !arrival.gave_up;
    // A fade knows where it goes; the loading screen's place is the player's.
    let to = match fade.as_deref().map(FadeTransition::phase) {
        Some(FadePhase::Hold { to, .. }) => Some(to),
        _ => place.as_deref().and_then(|p| p.location.as_ref()),
    };
    arrival.missing = match to {
        Some(to) if wanted => missing_near(&baked, to, settings.wait_m.min(ring.radii.load)),
        _ => 0,
    };
    if arrival.missing > 0 && gate.cpu_ready() {
        arrival.waited += time.map_or(0.0, |t| t.delta_secs());
        if arrival.waited >= settings.max_wait_s {
            let at = to.map_or("?", |l| l.worldspace.as_str());
            warn!("nav ring: {} navmesh tiles near the arrival in {at} are not there after {:.1} s: shown without them", arrival.missing, arrival.waited);
            arrival.gave_up = true;
            arrival.missing = 0;
        }
    }
    holds.set(NAV_HOLD, arrival.missing > 0);
}

/// Tiles within `radius` of `at` that are still to come.
fn missing_near(baked: &BakedNavRing, at: &Location, radius: f32) -> usize {
    if !baked.is_streaming() {
        return 0;
    }
    let ring = baked.ring();
    let near = ring.layout().tiles_within(at, radius);
    near.iter().filter(|key| matches!(ring.state(key), None | Some(TileState::Building))).count()
}
