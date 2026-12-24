//! The map's host (`superfargoth/docs/specs/map.md`, ui-adapter.md "Map"): the `open_map` action opens and closes
//! `sf_ui_screens::map_screen` with the baked layer, where the player is and the target. Time keeps running (owner,
//! map-in-hand.md). With `map.hand.enabled` on it opens on a sheet in the player's hands (`sf_held_page_bevy`, the
//! `sf.interact.page` record of the screen's id), over the whole screen where the hands can't hold one.
//!
//! - [`MapData`]: the layer as it was baked and where its tiles are, read once at the start. No layer (a test level, a
//!   generated world): the action answers with a line instead of a map. No bake: the map opens empty and says what to run.
//! - [`MapPlaces`]: the places, kinds and regions, from the exterior's records ([`mw_world::map::MapWorld`]: one place per
//!   name, however many cells carry it) and from `sf.map.place` / `sf.map.region` records, which win. [`index_places`] turns
//!   them into the [`MapBookRes`] the framework discovers places with.
//! - `sf_map_bevy::MapMarks` holds what a map marks, for this screen and any later surface: [`follow`] writes the player's
//!   last place outside when it changes; a quest tracker writes the target. It also says where the player explores
//!   (`MapExplorers`): outside only, nothing is discovered indoors.
//! - The player's pins: the screen asks ([`MapScreenEvent`]), [`pin`] sends the command, `sf/map` saves them. All look alike.
//! - `ShowMap` in a dialogue result discovers every place whose name starts with its prefix ([`show_map`]).
//!
//! - A load and a new game forget all of it and bring back what was saved (`sf_map_bevy::map_section`, registered in
//!   `mw_saves_bevy`); [`recall`] then marks the last place outside, for a player who loads indoors.
//!
//! While the map is closed: [`follow`] when the player's place changed, [`toggle`]'s read of the UI actions, and the
//! framework's `apply_map` in `FixedUpdate`, which returns at once unless the player moved.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use bevy_app::prelude::*;
use bevy_asset::AssetServer;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_math::Vec2;
use bevy_ui::UiTargetCamera;
use mw_game_core::player::{PlayerBody, PlayerMode};
use mw_player_bevy::hud::heading_degrees;
use sf_bake::{Manifest, Store};
use sf_camera_bevy::PlayerCamera;
use sf_console_bevy::ConsoleOpen;
use sf_held_page_bevy::HeldPages;
use sf_map::{MapBook, MapCommand, MapError, MapLayer, MapLayerId, MapPlace, MapRegion, NewPin, PinError, PinOp, PlaceFilter, PlaceKind, RevealRecord, TileId};
/// The map bake's tunables, for the game catalog.
pub use sf_map_bake::TUNABLES as MAP_BAKE_TUNABLES;
use sf_map_bake::{INDEX_FORMAT, MAP_INDEX, MAP_TILE, MapIndex, index_subject, tile_subject};
use sf_map_bevy::{MapBookRes, MapCommandDone, MapCommandMsg, MapExplorers, MapMarks, MapRevealRes, MapSettings, MapSpot};
use sf_model_bevy::baked_path;
use sf_records::{RecordDb, RecordId};
use sf_rpg::PlayerId;
use sf_tunables_bevy::TunableSystems;
use sf_ui::{Layer, UiRegistry};
use sf_ui_bevy::{ScreenStackRes, Toasts, UiAction, UiActionEvent, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{LoadingScreen, MapIntent, MapLabel, MapScreen, MapScreenEvent, MapTiles, ScreenSystems};
use sf_world_bevy::{FadeTransition, PlayerPlace};

use crate::dialogue::crime_hooks::ShowMapRequest;

/// The map's screen id.
pub const MAP: &str = "map";
/// The file extension of a baked tile (`baked://map.tile/<subject>.ktx2`), for the source's step table.
// content: code (a file format)
pub const TILE_EXT: (&str, &str) = (MAP_TILE, "ktx2");

/// The icon a pin is saved with; nothing draws icons yet, every pin looks the same.
// content: code (a saved id until pins have icons)
const PIN_ICON: &str = "map.pin";

/// Whose map it is. TODO(net): the player at this machine.
const ME: PlayerId = PlayerId::HOST;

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
    places: MapPlaces,
}

/// What [`index_places`] builds the [`MapBookRes`] from.
#[derive(Resource, Clone, Debug, Default)]
struct MapPlaces {
    kinds: BTreeMap<RecordId, PlaceKind>,
    places: BTreeMap<RecordId, MapPlace>,
    regions: BTreeMap<RecordId, MapRegion>,
    reveals: BTreeMap<RecordId, RevealRecord>,
}

impl MapPlaces {
    fn load(db: &RecordDb, derived: mw_world::map::MapWorld) -> Self {
        let mut out = Self {
            kinds: db.iter::<PlaceKind>().map(|(i, v)| (i.clone(), v.clone())).collect(),
            places: derived.places.into_iter().map(|p| (p.id.clone(), p)).collect(),
            regions: derived.regions.into_iter().map(|r| (r.id.clone(), r)).collect(),
            reveals: db.iter::<RevealRecord>().map(|(i, v)| (i.clone(), v.clone())).collect(),
        };
        out.places.extend(db.iter::<MapPlace>().map(|(i, v)| (i.clone(), v.clone())));
        out.regions.extend(db.iter::<MapRegion>().map(|(i, v)| (i.clone(), v.clone())));
        out
    }
}

impl MapData {
    /// The records' map layer with what the bake made of it, and its places. `None`: no layer, or no land to draw.
    pub fn load(db: &RecordDb, store: &Store, manifest: &Manifest) -> Option<Self> {
        let started = Instant::now();
        // One layer: the bake draws the exterior on every one (`mw_bake::map`).
        let (id, record) = db.iter::<MapLayer>().next()?;
        let mut layer = MapLayer { id: MapLayerId(id.clone()), ..record.clone() };
        let index = manifest
            .get(MAP_INDEX, &index_subject(&layer.id, &layer.style))
            .and_then(|digest| store.get(&digest).ok())
            .and_then(|bytes| MapIndex::decode(&bytes).ok())
            .filter(|i| i.format == INDEX_FORMAT);
        let world = mw_world::map::MapWorld::build(db, &layer.id);
        if let Some(i) = &index {
            // Coarsened to its budget: the tiles' own resolution, never the record's.
            (layer.bounds_m, layer.m_per_px) = (i.bounds_m, i.m_per_px);
        } else {
            warn!("map: {} has no baked map; run `bevyrrowind bake --only-map`", layer.id.0.as_str());
            if layer.bounds_m.size().min_element() <= 0.0 {
                layer.bounds_m = world.bounds?;
            }
        }
        let places = MapPlaces::load(db, world);
        info!("map: {} places and {} regions, read in {:.1} ms", places.places.len(), places.regions.len(), started.elapsed().as_secs_f64() * 1e3);
        Some(Self { layer, index: index.map(Arc::new), places })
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
    app.add_plugins(sf_map_bevy::MapPlugin).add_message::<ShowMapRequest>();
    if let Some(mut data) = data {
        app.insert_resource(std::mem::take(&mut data.places)).insert_resource(data);
    }
    if let Some(mut registry) = app.world_mut().get_resource_mut::<UiRegistryRes>() {
        registry.0.extend_screens(&screens());
    }
    let ready = resource_exists::<UiRegistryRes>.and_then(resource_exists::<ScreenStackRes>);
    // Once, before anything of the first `Update` (a load) needs the book.
    app.add_systems(PreUpdate, index_places.after(TunableSystems::Bind).run_if(resource_exists::<MapPlaces>));
    app.add_systems(Update, show_map.run_if(on_message::<ShowMapRequest>.and_then(resource_exists::<MapData>)));
    app.add_systems(Update, pins_full.run_if(on_message::<MapCommandDone>));
    // The screens' plugin has it too; a world without screens still runs the condition.
    app.add_message::<MapScreenEvent>();
    app.add_systems(Update, pin.after(ScreenSystems::Input).run_if(on_message::<MapScreenEvent>));
    app.add_systems(
        Update,
        (
            follow.run_if(settled_anew.and_then(resource_exists::<MapData>)),
            recall.run_if(resource_exists_and_changed::<MapRevealRes>),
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

/// The places and the settled tunables (a fog cell's size, the default discovery radius) → the [`MapBookRes`].
#[allow(clippy::needless_pass_by_value)] // system parameters
fn index_places(mut commands: Commands, data: Res<MapData>, mut places: ResMut<MapPlaces>, settings: Res<MapSettings>) {
    let MapPlaces { kinds, places, regions, reveals } = std::mem::take(&mut *places);
    let (book, issues) = MapBook::build([(data.layer.id.0.clone(), data.layer.clone())], kinds, places, regions, reveals, &settings.0);
    for issue in issues {
        warn!("map: {issue:?}");
    }
    commands.insert_resource(MapBookRes(book));
    commands.remove_resource::<MapPlaces>();
}

/// `ShowMap "prefix"`: the places whose name starts with it are known from now on (their names, not the land around them).
fn show_map(mut asked: MessageReader<ShowMapRequest>, mut out: MessageWriter<MapCommandMsg>) {
    out.write_batch(asked.read().map(|r| MapCommandMsg(MapCommand::Discover { player: ME, filter: PlaceFilter::NamePrefix(r.prefix.clone()) })));
}

/// What the player asked of their pins → the framework's command.
fn pin(mut asked: MessageReader<MapScreenEvent>, screens: Query<&MapScreen>, mut out: MessageWriter<MapCommandMsg>) {
    for MapScreenEvent { screen, intent } in asked.read() {
        let Ok(screen) = screens.get(*screen) else { continue };
        let op = match *intent {
            MapIntent::Pin(pos) => PinOp::Add(NewPin { layer: screen.layer.id.clone(), pos, icon: RecordId::new(PIN_ICON), text: None, tracked: false }),
            MapIntent::Unpin(id) => PinOp::Remove(id),
        };
        out.write(MapCommandMsg(MapCommand::Pin(ME, op)));
    }
}

/// One line when no more pins may be placed.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn pins_full(mut done: MessageReader<MapCommandDone>, localizer: Option<Res<UiLocalizer>>, toasts: Option<ResMut<Toasts>>) {
    let full = done.read().filter(|d| matches!(d.result, Err(MapError::Pin(PinError::PinsFull)))).count() > 0;
    if let (true, Some(mut toasts)) = (full, toasts) {
        toasts.push(localizer.map_or_else(|| "map-pins-full".to_owned(), |l| l.0.format("map-pins-full", None).into_owned()));
    }
}

/// The player's place changed, or a fade ended. Not while one runs: from its cut on, the worldspace is the new one while the
/// body still has its old position, and a door's few metres of a cellar would uncover land and find towns near the origin.
fn settled_anew(place: Option<Res<PlayerPlace>>, fade: Option<Res<FadeTransition>>, mut faded: Local<bool>) -> bool {
    let fading = fade.is_some_and(|f| f.is_active());
    let ended = std::mem::replace(&mut *faded, fading) && !fading;
    place.is_some_and(|p| p.is_changed()) && !fading || ended
}

/// Nothing marked yet, but the map remembers where the player last stood on it (a load indoors): that is the mark.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn recall(known: Res<MapRevealRes>, mut marks: ResMut<MapMarks>) {
    if marks.here.is_none()
        && let Some((layer, at)) = known.0.player(ME).and_then(|p| p.last_stamp.clone())
    {
        marks.here = Some(MapSpot { layer, at });
    }
}

/// The player's place outside → the mark, and where they explore. Indoors the last mark stays (where they went in) and
/// nothing is explored; nor by the free camera.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn follow(place: Res<PlayerPlace>, mode: Option<Res<PlayerMode>>, data: Res<MapData>, mut marks: ResMut<MapMarks>, mut explorers: ResMut<MapExplorers>) {
    let outside = place.location.as_ref().filter(|l| l.worldspace == mw_world::ids::exterior() && mode.is_some_and(|m| m.on));
    let Some(at) = outside else {
        if explorers.iter().next().is_some() {
            explorers.remove(ME);
        }
        return;
    };
    let pos = at.pos.to_f64();
    #[allow(clippy::cast_possible_truncation, reason = "layer metres")]
    let at = Vec2::new(pos.x as f32, pos.z as f32);
    marks.here = Some(MapSpot { layer: data.layer.id.clone(), at });
    explorers.set(ME, data.layer.id.clone(), at);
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
    mut pages: HeldPages,
    bodies: Query<Entity, With<PlayerBody>>,
    cameras: Query<(Entity, &PlayerCamera)>,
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
    let mut root = commands.spawn((UiScreenRoot(MAP.into()), screen));
    let reader = || cameras.iter().find_map(|(eye, c)| bodies.get(c.follow).ok().map(|body| (body, eye)));
    if let Some(page) = settings.0.in_hand.then(reader).flatten().and_then(|(body, eye)| pages.take(body, eye, &RecordId::new(MAP), MAP)) {
        root.insert(UiTargetCamera(page.camera));
    }
    if let Err(e) = stack.0.push(&registry.0, MAP) {
        warn!("map: {e:?}");
    }
}

/// The open map follows the marks, the player's look (the compass's heading), what the player explored, discovered and pinned, and
/// whether unexplored land is covered.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn show(
    marks: Res<MapMarks>,
    book: Option<Res<MapBookRes>>,
    known: Res<MapRevealRes>,
    settings: Res<MapSettings>,
    localizer: Option<Res<UiLocalizer>>,
    cameras: Query<&PlayerCamera>,
    mut screens: Query<&mut MapScreen>,
    mut zoom: Local<f32>,
) {
    // The player's look, not the camera's own way: before a page the camera faces the page, which sways with the hands.
    let heading = cameras.iter().next().and_then(|c| heading_degrees(c.look().forward())).unwrap_or(0.0);
    for mut screen in &mut screens {
        let on = |spot: &Option<MapSpot>| spot.as_ref().filter(|s| s.layer == screen.layer.id).map(|s| s.at);
        let (here, target) = (on(&marks.here).map(|at| (at, heading)), on(&marks.target));
        if screen.here != here || screen.target != target {
            (screen.here, screen.target) = (here, target);
        }
        if screen.params.cover_enabled != settings.0.cover_enabled {
            screen.params.cover_enabled = settings.0.cover_enabled;
        }
        if known.is_changed() || screen.is_added() {
            let layer = screen.layer.id.clone();
            let mine = known.0.player(ME);
            screen.set_explored(mine.and_then(|p| p.fog.get(&layer)));
            screen.pins = mine.map_or_else(Vec::new, |p| p.pins.pins().iter().filter(|p| p.layer == layer).map(|p| (p.id, p.pos)).collect());
        }
        // The names change with the zoom (a kind's range), a discovery or the language.
        let zoomed = screen.view().zoom.to_bits() != zoom.to_bits();
        if let Some(book) = &book
            && (zoomed || screen.is_added() || known.is_changed() || localizer.as_ref().is_some_and(DetectChanges::is_changed))
        {
            *zoom = screen.view().zoom;
            screen.labels = names(&screen, &book.0, &known, localizer.as_deref());
        }
    }
}

/// The names of the places the player knows. A place of the game's data has its name as it is written there, one of a map
/// record may name a text of the language files.
fn names(screen: &MapScreen, book: &MapBook, known: &MapRevealRes, localizer: Option<&UiLocalizer>) -> Vec<MapLabel> {
    let text = |key: &str| localizer.map_or_else(|| key.to_owned(), |l| l.0.format(key, None).into_owned());
    let label = |p: &MapPlace| MapLabel { id: p.id.clone(), priority: book.kind_of(p).label_priority, text: text(&p.name.0), at: p.pos };
    screen.view().named_places(book, known, ME).map(label).collect()
}

#[cfg(test)]
#[path = "map_ui_tests.rs"]
mod tests;
