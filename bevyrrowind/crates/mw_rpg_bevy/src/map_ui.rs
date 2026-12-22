//! The map's host (`superfargoth/docs/specs/map.md`, ui-adapter.md "Map"): the `open_map` action opens and closes
//! `sf_ui_screens::map_screen` with the baked layer, where the player is and the target. Time keeps running (owner,
//! map-in-hand.md).
//!
//! - [`MapData`]: the layer as it was baked and where its tiles are, read once at the start. No layer (a test level, a
//!   generated world): the action answers with a line instead of a map. No bake: the map opens empty and says what to run.
//! - `sf_map_bevy::MapMarks` holds what a map marks, for this screen and any later surface: [`follow`] writes the player's
//!   last place outside when it changes; a quest tracker writes the target.
//!
//! While the map is closed only [`follow`] (when the player's place changed) and [`toggle`]'s read of the UI actions run.

use std::sync::Arc;

use bevy_app::prelude::*;
use bevy_asset::AssetServer;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use bevy_math::Vec2;
use bevy_transform::prelude::GlobalTransform;
use mw_game_core::player::PlayerMode;
use mw_player_bevy::hud::heading_degrees;
use sf_bake::{Manifest, Store};
use sf_camera_bevy::PlayerCamera;
use sf_console_bevy::ConsoleOpen;
use sf_map::{MapLayer, MapLayerId, TileId};
use sf_map_bake::{INDEX_FORMAT, MAP_INDEX, MAP_TILE, MapIndex, index_subject, tile_subject};
use sf_map_bevy::{MapMarks, MapSettings, MapSpot};
use sf_model_bevy::baked_path;
use sf_records::RecordDb;
use sf_ui::{Layer, UiRegistry};
use sf_ui_bevy::{ScreenStackRes, Toasts, UiAction, UiActionEvent, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{LoadingScreen, MapScreen, MapTiles, ScreenSystems};
use sf_world_bevy::PlayerPlace;

/// The map's screen id.
pub const MAP: &str = "map";
/// The file extension of a baked tile (`baked://map.tile/<subject>.ktx2`), for the source's step table.
// content: code (a file format)
pub const TILE_EXT: (&str, &str) = (MAP_TILE, "ktx2");

const SCREENS: &str = r#"
[[define]]
kind = "ui.screen"
id = "map"
value = { layer = "Menu", implementation = { Template = "map" } }
"#;

/// The map of the outside world, as it was baked.
#[derive(Resource, Clone, Debug)]
pub struct MapData {
    /// Bounds and resolution of the baked tiles (the record's, when nothing was baked).
    pub layer: MapLayer,
    /// The baked pyramid; `None`: no map was made yet.
    pub index: Option<Arc<MapIndex>>,
}

impl MapData {
    /// The records' map layer with what the bake made of it. `None`: no layer, or no land to draw.
    pub fn load(db: &RecordDb, store: &Store, manifest: &Manifest) -> Option<Self> {
        // One layer: the bake draws the exterior on every one (`mw_bake::map`).
        let (id, record) = db.iter::<MapLayer>().next()?;
        let mut layer = MapLayer { id: MapLayerId(id.clone()), ..record.clone() };
        let index = manifest
            .get(MAP_INDEX, &index_subject(&layer.id, &layer.style))
            .and_then(|digest| store.get(&digest).ok())
            .and_then(|bytes| MapIndex::decode(&bytes).ok())
            .filter(|i| i.format == INDEX_FORMAT);
        if let Some(i) = &index {
            // Coarsened to its budget: the tiles' own resolution, never the record's.
            (layer.bounds_m, layer.m_per_px) = (i.bounds_m, i.m_per_px);
        } else {
            warn!("map: {} has no baked map; run `bevyrrowind bake --only-map`", layer.id.0.as_str());
            if layer.bounds_m.size().min_element() <= 0.0 {
                layer.bounds_m = mw_world::map::MapWorld::build(db, &layer.id).bounds?;
            }
        }
        Some(Self { layer, index: index.map(Arc::new) })
    }

    /// The asset path of a baked tile.
    #[must_use]
    pub fn tile_path(layer: &MapLayer, tile: TileId) -> String {
        baked_path(TILE_EXT.0, &tile_subject(&layer.id, &layer.style, tile), Some(TILE_EXT.1))
    }

    fn tiles(&self) -> Option<MapTiles> {
        let (index, layer) = (self.index.clone()?, self.layer.clone());
        Some(MapTiles::new(move |tile| index.has_tile(tile), move |server: &AssetServer, tile| server.load(Self::tile_path(&layer, tile))))
    }
}

/// Registers the host; after the UI registry exists. `data`: `None` where there is no map.
pub fn add(app: &mut App, data: Option<MapData>) {
    app.add_plugins(sf_map_bevy::MapPlugin);
    if let Some(data) = data {
        app.insert_resource(data);
    }
    if let Some(mut registry) = app.world_mut().get_resource_mut::<UiRegistryRes>() {
        registry.0.extend_screens(&screens());
    }
    let ready = resource_exists::<UiRegistryRes>.and_then(resource_exists::<ScreenStackRes>);
    app.add_systems(
        Update,
        (
            follow.run_if(resource_exists_and_changed::<PlayerPlace>.and_then(resource_exists::<MapData>)),
            toggle.before(ScreenSystems::Spawn).run_if(ready),
            show.after(ScreenSystems::Input).before(ScreenSystems::Sync).run_if(any_with_component::<MapScreen>),
        )
            .chain(),
    );
}

fn screens() -> UiRegistry {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI record kinds register");
    let base = db.add_source("bevyrrowind", &[]);
    let outcome = sf_records::apply_record_file(&mut db, base, SCREENS, sf_records::RecordFormat::Toml).expect("map screen");
    assert!(outcome.errors.is_empty(), "map screen: {:?}", outcome.errors);
    UiRegistry::build(&db).0
}

/// The player's place outside → the mark. Indoors the last one stays: where they went in.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn follow(place: Res<PlayerPlace>, data: Res<MapData>, mut marks: ResMut<MapMarks>) {
    let Some(at) = place.location.as_ref().filter(|l| l.worldspace == mw_world::ids::exterior()) else { return };
    let pos = at.pos.to_f64();
    #[allow(clippy::cast_possible_truncation, reason = "layer metres")]
    let at = Vec2::new(pos.x as f32, pos.z as f32);
    marks.here = Some(MapSpot { layer: data.layer.id.clone(), at });
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn toggle(
    mut commands: Commands,
    mut actions: MessageReader<UiActionEvent>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    data: Option<Res<MapData>>,
    settings: Res<MapSettings>,
    mode: Option<Res<PlayerMode>>,
    console: Option<Res<ConsoleOpen>>,
    localizer: Option<Res<UiLocalizer>>,
    toasts: Option<ResMut<Toasts>>,
    loading: Query<(), With<LoadingScreen>>,
) {
    if !actions.read().any(|a| a.action == UiAction::OpenMap) {
        return;
    }
    if stack.0.is_open(MAP) {
        stack.0.close(MAP);
        return;
    }
    let free = stack.0.top(Layer::Menu).is_none() && stack.0.top(Layer::Modal).is_none() && loading.is_empty();
    // An M typed into the console is a letter.
    if !free || !mode.is_some_and(|m| m.on) || console.is_some_and(|c| c.0) {
        return;
    }
    let text = |key: &str| localizer.as_ref().map_or_else(|| key.to_owned(), |l| l.0.format(key, None).into_owned());
    let Some(data) = data else {
        if let Some(mut toasts) = toasts {
            toasts.push(text("map-none"));
        }
        return;
    };
    let mut screen = MapScreen::new(data.layer.clone(), settings.0);
    screen.tiles = data.tiles();
    if data.index.is_none() {
        screen.notice = text("map-not-baked");
    }
    commands.spawn((UiScreenRoot(MAP.into()), screen));
    if let Err(e) = stack.0.push(&registry.0, MAP) {
        warn!("map: {e:?}");
    }
}

/// The open map follows the marks and the camera's heading (the compass's).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn show(marks: Res<MapMarks>, cameras: Query<&GlobalTransform, With<PlayerCamera>>, mut screens: Query<&mut MapScreen>) {
    let heading = cameras.iter().next().and_then(|t| heading_degrees(*t.forward())).unwrap_or(0.0);
    for mut screen in &mut screens {
        let on = |spot: &Option<MapSpot>| spot.as_ref().filter(|s| s.layer == screen.layer.id).map(|s| s.at);
        let (here, target) = (on(&marks.here).map(|at| (at, heading)), on(&marks.target));
        if screen.here != here || screen.target != target {
            (screen.here, screen.target) = (here, target);
        }
    }
}

#[cfg(test)]
#[path = "map_ui_tests.rs"]
mod tests;
