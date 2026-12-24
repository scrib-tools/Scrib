//! Bevy shell for [`sf_map`] (`docs/specs/map.md` "Reveal and discovery (MAP1)", slice `MAP1b`).
//! Headless: no screen, no compass, nothing wired into a game here.
//!
//! - **State:** [`MapRevealRes`] holds the core's [`MapReveal`] (host state, saved) and is the
//!   [`DiscoverySource`] travel reads. The game inserts the data once as [`MapBookRes`] (built from
//!   the `sf.map.*` records) and may insert a [`MapRaster`] (the baked `map.regions`); without one a
//!   `Region` shape reveals nothing.
//! - **In:** [`MapCommandMsg`] wraps [`MapCommand`] (the orphan rule forbids a `Message` impl on the
//!   core type); the game's systems write it. [`MapExplorers`] holds where each player stands, one
//!   [`MapExplorer`] per player, set by the game when the player moves.
//! - **The system** [`apply_map`] runs in `FixedUpdate` ([`MapSystems`]): it applies the commands in
//!   the order written, then sends `Explore` for each explorer in player order (the core itself
//!   ignores a move under `map.reveal.step_m`). Every command answers with a [`MapCommandDone`]
//!   (the error, or for a pin added the id it got); every new discovery is one
//!   [`PlaceDiscoveredMsg`].
//! - **Tunables:** [`TUNABLES`] (`map.*`) bound into [`MapSettings`], live where the def says so.
//! - **Save:** [`map_section`], the `sf/map` provider, and [`forget_map`], its reset (module [`save`]).

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use glam::Vec2;
use sf_ids::PlayerId;
use sf_map::{
    DiscoverySource, MapBook, MapCommand, MapCtx, MapError, MapLayerId, MapParams, MapReveal, NoRaster, PinId, PlaceDiscovered,
    RegionRaster,
};
use sf_records::RecordId;
use sf_tunables_bevy::TunablesAppExt;

pub mod save;
#[cfg(test)]
mod tests;

pub use save::{MAP_SECTION_ORDER, forget_map, map_section};
pub use sf_map::TUNABLES;

/// The core's host state as a resource; also what travel asks (module docs).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct MapRevealRes(pub MapReveal);

impl DiscoverySource for MapRevealRes {
    fn is_discovered(&self, player: PlayerId, place: &RecordId) -> bool {
        self.0.is_discovered(player, place)
    }
}

/// The indexed map data, inserted by the game once its records are loaded.
#[derive(Resource)]
pub struct MapBookRes(pub MapBook);

/// The baked region raster (`map.regions`); absent: [`NoRaster`].
#[derive(Resource)]
pub struct MapRaster(pub Box<dyn RegionRaster + Send + Sync>);

/// The values the core reads, bound from the tunables.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct MapSettings(pub MapParams);

/// Where one player stands, for the fixed-tick stamp.
#[derive(Clone, Debug, PartialEq)]
pub struct MapExplorer {
    pub player: PlayerId,
    pub layer: MapLayerId,
    pub at: Vec2,
}

/// Every explorer, by player (the stamp order). The game sets a player's place when it changes and removes a player
/// that is on no map (indoors).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct MapExplorers(BTreeMap<PlayerId, MapExplorer>);

impl MapExplorers {
    pub fn set(&mut self, player: PlayerId, layer: MapLayerId, at: Vec2) {
        self.0.insert(player, MapExplorer { player, layer, at });
    }

    pub fn remove(&mut self, player: PlayerId) {
        self.0.remove(&player);
    }

    pub fn iter(&self) -> impl Iterator<Item = &MapExplorer> {
        self.0.values()
    }
}

/// A spot on a layer.
#[derive(Clone, Debug, PartialEq)]
pub struct MapSpot {
    pub layer: MapLayerId,
    pub at: Vec2,
}

/// What a map marks for the player at this machine, whatever draws it (a screen, a paper in the hands, a compass). Not
/// saved.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct MapMarks {
    /// Where the player is, or was last seen on a map (indoors: where they went in). The game writes it.
    pub here: Option<MapSpot>,
    /// The one place to go to. Whoever knows it writes it (a tracked quest, a script); `None` shows nothing.
    pub target: Option<MapSpot>,
}

/// A [`MapCommand`] for [`apply_map`].
#[derive(Message, Clone, Debug, PartialEq)]
pub struct MapCommandMsg(pub MapCommand);

/// A [`PlaceDiscovered`] sent after the host applied it (notifications, journal, XP hooks).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct PlaceDiscoveredMsg(pub PlaceDiscovered);

/// The answer to one [`MapCommandMsg`] (explorers' stamps answer nothing).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct MapCommandDone {
    pub command: MapCommand,
    /// The command was applied, or why not.
    pub result: Result<(), MapError>,
    /// For a pin added: the id it got.
    pub pin: Option<PinId>,
}

/// The set [`apply_map`] runs in (`FixedUpdate`).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MapSystems;

/// Registers the messages, resources, tunable bindings and [`apply_map`]. Add `TunablesPlugin` and,
/// for saves, `SfSavePlugin` with [`map_section`].
#[derive(Default)]
pub struct MapPlugin;

macro_rules! bind {
    ($app:ident, $def:ident, $field:ident) => {
        let _ = $app.add_tunable(&sf_map::$def).bind_resource(|s: &mut MapSettings, v| s.0.$field = v);
    };
}

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<MapCommandMsg>()
            .add_message::<PlaceDiscoveredMsg>()
            .add_message::<MapCommandDone>()
            .init_resource::<MapRevealRes>()
            .init_resource::<MapExplorers>()
            .init_resource::<MapMarks>()
            .init_resource::<MapSettings>()
            .add_systems(FixedUpdate, apply_map.in_set(MapSystems).run_if(resource_exists::<MapBookRes>));
        bind!(app, REVEAL_CELL_M, reveal_cell_m);
        bind!(app, REVEAL_RADIUS_M, reveal_radius_m);
        bind!(app, REVEAL_STEP_M, reveal_step_m);
        bind!(app, DISCOVER_RADIUS_M, discover_radius_m);
        bind!(app, BUCKET_M, bucket_m);
        bind!(app, PINS_MAX, pins_max);
        bind!(app, PINS_TRACKED_MAX, pins_tracked_max);
        bind!(app, SHARED_REVEAL, shared_reveal);
        bind!(app, COVER_ENABLED, cover_enabled);
        bind!(app, MAX_MAGNIFY, max_magnify);
        bind!(app, LABEL_GAP_PX, label_gap_px);
        bind!(app, RESIDENT_TILES, resident_tiles);
        bind!(app, OPEN_SPAN_M, open_span_m);
        bind!(app, PAN_STEP, pan_step);
        bind!(app, ZOOM_STEP, zoom_step);
        bind!(app, MARK_PX, mark_px);
        bind!(app, HAND_ENABLED, in_hand);
    }
}

/// What [`apply_map`] answers with.
#[derive(bevy_ecs::system::SystemParam)]
pub struct MapOut<'w> {
    done: MessageWriter<'w, MapCommandDone>,
    discovered: MessageWriter<'w, PlaceDiscoveredMsg>,
}

/// Applies the commands in the order written, then stamps every explorer in player order. Nothing asked, nobody moved: it
/// returns at once. [`MapRevealRes`] is marked changed exactly when a command was applied or an explorer stamped.
#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
pub fn apply_map(
    book: Res<MapBookRes>,
    settings: Res<MapSettings>,
    raster: Option<Res<MapRaster>>,
    explorers: Res<MapExplorers>,
    mut state: ResMut<MapRevealRes>,
    mut commands: MessageReader<MapCommandMsg>,
    mut io: MapOut,
) {
    // A replaced state (a load) or book: whoever stands still stamps it too.
    if commands.is_empty() && !explorers.is_changed() && !state.is_changed() && !book.is_changed() {
        return;
    }
    let mut changed = !commands.is_empty();
    let map = &mut state.bypass_change_detection().0;
    let ctx = MapCtx { book: &book.0, params: &settings.0, raster: raster.as_ref().map_or(&NoRaster, |r| &*r.0) };
    for MapCommandMsg(command) in commands.read() {
        let (result, pin) = match map.apply(command.clone(), &ctx) {
            Ok(out) => {
                io.discovered.write_batch(out.discovered.into_iter().map(PlaceDiscoveredMsg));
                (Ok(()), out.pin)
            }
            Err(e) => (Err(e), None),
        };
        io.done.write(MapCommandDone { command: command.clone(), result, pin });
    }
    for e in explorers.iter() {
        let last = |m: &MapReveal| m.player(e.player).map(|p| p.last_stamp.as_ref().map(|s| s.1));
        let before = last(map);
        let cmd = MapCommand::Explore { player: e.player, layer: e.layer.clone(), at: e.at };
        if let Ok(out) = map.apply(cmd, &ctx) {
            io.discovered.write_batch(out.discovered.into_iter().map(PlaceDiscoveredMsg));
        }
        changed |= last(map) != before;
    }
    if changed {
        state.set_changed();
    }
}
