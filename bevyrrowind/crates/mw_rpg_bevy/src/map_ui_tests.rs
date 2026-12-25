//! The map's host on made-up records: the real action opens and closes it, the marks follow the world, the baked files are
//! found through a temporary store.

use std::collections::BTreeMap;

use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
use bevy::image::{CompressedImageFormats, ImageLoader};
use bevy::input::{ButtonState, gamepad::{Gamepad, GamepadButton}, keyboard::{Key, KeyCode, KeyboardInput}};
use bevy::math::DVec3;
use bevy::prelude::*;
use mw_game_core::player::{PlayerBody, PlayerMode};
use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey};
use sf_action_bevy::ActionCharacter;
use sf_bake::{Manifest, ProductKey, Store};
use sf_camera_bevy::{CameraFrame, PlayerCamera};
use sf_coords::WorldPos;
use sf_held_page_bevy::{HeldPagePlugin, HolderStruck, PageInHands, PageTaken};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::sf_interaction::data::Vocabulary;
use sf_interaction_bevy::{ActiveUse, HolderBody, HolderBones, InteractionPlugin as ObjectUsePlugin, ObjectUseData, ObjectUser, UseClock, rebuild_object_use_data};
use mw_world::map::{CELL_M, PlaceRule};
use sf_map::{MapLayer, MapLayerId, PlaceKind, Rect2, TileId};
use sf_map_bake::{INDEX_FORMAT, MapIndex, index_subject, tile_subject};
use sf_map_bevy::{MapBookRes, MapExplorers, MapMarks, MapRevealRes, MapSpot};
use sf_model_bevy::{BAKED_SOURCE, BakedManifest, baked_source};
use sf_records::{RecordDb, RecordId};
use sf_texture::ktx2_out::{Bc7Quality, bc7_ktx2};
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_ui_bevy::page::PageSurface;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
use sf_ui_screens::{MapScreen, MapScreenParts};
use sf_world_bevy::{
    ActiveWorldspace, FadeCutHooks, FadeTransition, PlayerPlace, PlayerPlaceSource, StartBlackout, StreamingConfig, WorldStreamingPlugin, WorldspaceId, to_grid,
};

use tes3::esp::{Cell, CellFlags};

use super::{MAP, MapData, TILE_EXT};
use crate::dialogue::crime_hooks::ShowMapRequest;

/// Dots, as the shipped ids have.
const LAYER: &str = "made.up.layer.land";
const STYLE: &str = "made.up.style.ink";

fn land() -> Rect2 {
    Rect2::new(Vec2::splat(-4096.0), Vec2::splat(4096.0))
}

fn records() -> RecordDb {
    let mut db = RecordDb::new();
    sf_map::register_kinds(&mut db).unwrap();
    let source = db.add_source("made up", &[]);
    let layer = MapLayer { id: MapLayerId::new(""), bounds_m: land(), reveal_cell_m: None, m_per_px: 1.0, style: RecordId::new(STYLE) };
    db.define(source, RecordId::new(LAYER), layer).unwrap();
    // A town over four cells, a mill of one, a cellar that is no place outside.
    mw_records::register_kinds(&mut db).unwrap();
    mw_world::map::register_kinds(&mut db).unwrap();
    let cells = [("Ashfen", (0, 0)), ("Ashfen", (1, 0)), ("Ashfen", (0, 1)), ("Ashfen", (1, 1)), ("Old Mill", (5, 0)), ("Ashfen, Cellar", (0, 0))];
    for (i, (name, grid)) in cells.into_iter().enumerate() {
        let mut cell = Cell { name: name.into(), ..Cell::default() };
        cell.data.grid = grid;
        if name.contains(',') {
            cell.data.flags |= CellFlags::IS_INTERIOR;
        }
        db.define(source, RecordId::new(&format!("cell{i}")), cell).unwrap();
    }
    db.define(source, RecordId::new("any"), PlaceRule { kind: "spot".into(), ..PlaceRule::default() }).unwrap();
    // No zoom range: without a window the map has no size, so no zoom.
    let kind = PlaceKind { label_priority: 1, zoom_min: None, icon: String::new(), label_class: String::new(), zoom_max: None, compass: sf_map::CompassRule::Never, reveals_footprint: false };
    db.define(source, RecordId::new("spot"), kind).unwrap();
    db
}

/// The middle of a cell, as world x and z.
fn cell_middle(x: f64, y: f64) -> (f64, f64) {
    ((x + 0.5) * f64::from(CELL_M), -(y + 0.5) * f64::from(CELL_M))
}

fn walk_to(app: &mut App, x: f64, y: f64) {
    let (x, z) = cell_middle(x, y);
    stand(app, mw_world::ids::exterior(), x, z);
    app.world_mut().run_schedule(FixedUpdate);
}

/// The names on the map, opened and closed again.
fn names(app: &mut App) -> Vec<String> {
    press(app, KeyCode::KeyM);
    let names = screen(app).labels.iter().map(|l| l.text.clone()).collect();
    press(app, KeyCode::KeyM);
    names
}

/// A bake that had to coarsen the layer to 4 m a pixel, with its one top tile.
fn baked(dir: &std::path::Path) -> (Store, Manifest) {
    let (store, mut manifest) = (Store::open(dir).unwrap(), Manifest::default());
    let (layer, style) = (MapLayerId::new(LAYER), RecordId::new(STYLE));
    let index = MapIndex {
        format: INDEX_FORMAT,
        layer: LAYER.into(),
        style: STYLE.into(),
        bounds_m: land(),
        m_per_px: 4.0,
        requested_m_per_px: 1.0,
        coarsened: true,
        levels: 4,
        tiles_per_level: vec![(8, 8), (4, 4), (2, 2), (1, 1)],
        authored: false,
        roads: false,
        region_anchors: Vec::new(),
    };
    let tile = bc7_ktx2(&[200; 16 * 16 * 4], 16, 16, true, Bc7Quality::default());
    let top = TileId { level: 3, x: 0, y: 0 };
    manifest.products.insert(ProductKey::new("map.index", index_subject(&layer, &style)), store.put(&index.encode(), true).unwrap());
    manifest.products.insert(ProductKey::new("map.tile", tile_subject(&layer, &style, top)), store.put(&tile, true).unwrap());
    (store, manifest)
}

fn unbaked() -> MapData {
    let dir = tempfile::tempdir().unwrap();
    MapData::load(&records(), &Store::open(dir.path()).unwrap(), &Manifest::default()).unwrap()
}

fn playing(data: Option<MapData>, source: Option<(Store, Manifest)>) -> App {
    let mut app = starting(data, source);
    (0..3).for_each(|_| app.update());
    app
}

/// Before its first frame.
fn starting(data: Option<MapData>, source: Option<(Store, Manifest)>) -> App {
    starting_with(data, source, |_| {})
}

fn starting_with(data: Option<MapData>, source: Option<(Store, Manifest)>, extra: impl FnOnce(&mut App)) -> App {
    let mut app = App::new();
    if let Some((store, manifest)) = source {
        let extensions = BTreeMap::from([(TILE_EXT.0.to_owned(), TILE_EXT.1.to_owned())]);
        app.register_asset_source(BAKED_SOURCE, baked_source(store, BakedManifest::new(manifest), extensions));
    }
    let mut hud = RecordDb::new();
    sf_ui::register_kinds(&mut hud).unwrap();
    let base = hud.add_source("made up", &[]);
    let text = "[[define]]\nkind = \"ui.screen\"\nid = \"hud\"\nvalue = { layer = \"Hud\", implementation = { Template = \"hud\" } }\n";
    sf_records::apply_record_file(&mut hud, base, text, sf_records::RecordFormat::Toml).unwrap();
    app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin, bevy::text::TextPlugin, bevy::ui::UiPlugin))
        .add_plugins((bevy::input::InputPlugin, PickingPlugin, InteractionPlugin, bevy_enhanced_input::prelude::EnhancedInputPlugin))
        .add_plugins((sf_ui_bevy::SfUiPlugin, sf_ui_bevy::UiTextPlugin, sf_ui_screens::SfScreensPlugin, sf_tunables_bevy::TunablesPlugin))
        .register_asset_loader(ImageLoader::new(CompressedImageFormats::BC))
        .insert_resource(UiRegistryRes(sf_ui::UiRegistry::build(&hud).0))
        .insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None })
        .insert_resource(mw_controls_bevy::strings())
        .init_resource::<PlayerPlace>();
    super::add(&mut app, data);
    extra(&mut app);
    let registry = app.world().resource::<UiRegistryRes>().0.clone();
    app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, "hud").unwrap();
    app.finish();
    app
}

fn press(app: &mut App, key: KeyCode) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput { key_code: key, logical_key: Key::Escape, state, text: None, repeat: false, window: Entity::PLACEHOLDER });
        (0..3).for_each(|_| app.update());
    }
}

fn open(app: &App) -> bool {
    app.world().resource::<ScreenStackRes>().0.is_open(MAP)
}

fn screen(app: &mut App) -> &MapScreen {
    app.world_mut().query::<&MapScreen>().single(app.world()).unwrap()
}

fn stand(app: &mut App, worldspace: WorldspaceId, x: f64, z: f64) {
    let at = sf_world::Location::new(worldspace, WorldPos::from_f64(DVec3::new(x, 5.0, z)));
    app.world_mut().resource_mut::<PlayerPlace>().location = Some(at);
    app.update();
}

#[test]
fn the_map_action_opens_and_closes_it_and_escape_closes_it_too() {
    let mut app = playing(Some(unbaked()), None);
    press(&mut app, KeyCode::KeyM);
    assert!(open(&app));
    let notice = screen(&mut app).notice.clone();
    assert!(notice.contains("options") && !notice.contains("bake"), "nothing baked: it opens and says what a player can do: {notice}");
    press(&mut app, KeyCode::KeyM);
    assert!(!open(&app));
    assert_eq!(app.world_mut().query::<&MapScreen>().iter(app.world()).count(), 0, "nothing left to run");
    press(&mut app, KeyCode::KeyM);
    press(&mut app, KeyCode::Escape);
    assert!(!open(&app));
}

#[test]
fn without_a_map_or_a_living_game_nothing_opens() {
    let mut app = playing(None, None);
    press(&mut app, KeyCode::KeyM);
    assert!(!open(&app));
    app.update();
    assert_eq!(app.world_mut().query::<&sf_ui_bevy::ToastView>().iter(app.world()).count(), 1, "one line says there is none");
    let mut app = playing(Some(unbaked()), None);
    app.world_mut().resource_mut::<PlayerMode>().on = false;
    press(&mut app, KeyCode::KeyM);
    assert!(!open(&app), "the free camera");
}

#[test]
fn the_marks_follow_the_player_outside_stay_indoors_and_a_target_shows() {
    let mut app = playing(Some(unbaked()), None);
    stand(&mut app, mw_world::ids::exterior(), 120.0, -340.0);
    stand(&mut app, WorldspaceId::new("some cellar"), 7.0, 7.0);
    press(&mut app, KeyCode::KeyM);
    assert_eq!(screen(&mut app).here.map(|h| h.0), Some(Vec2::new(120.0, -340.0)), "where they went in");
    assert_eq!(screen(&mut app).target, None);
    app.world_mut().resource_mut::<MapMarks>().target = Some(MapSpot { layer: MapLayerId::new(LAYER), at: Vec2::new(9.0, 8.0) });
    app.update();
    assert_eq!(screen(&mut app).target, Some(Vec2::new(9.0, 8.0)));
    app.world_mut().resource_mut::<MapMarks>().target = Some(MapSpot { layer: MapLayerId::new("elsewhere"), at: Vec2::ZERO });
    app.update();
    assert_eq!(screen(&mut app).target, None, "on another map");
}

#[test]
fn a_town_of_many_cells_is_one_name_once_the_player_was_there() {
    let mut app = playing(Some(unbaked()), None);
    assert_eq!(app.world().resource::<MapBookRes>().0.places().len(), 2, "the town and the mill");
    walk_to(&mut app, 10.0, 10.0);
    assert!(names(&mut app).is_empty(), "nothing found yet");
    walk_to(&mut app, 0.0, 0.0);
    walk_to(&mut app, 1.0, 1.0);
    assert_eq!(names(&mut app), ["Ashfen"]);
    // Found while the map is open: the name comes without reopening it.
    press(&mut app, KeyCode::KeyM);
    walk_to(&mut app, 5.0, 0.0);
    app.update();
    assert_eq!(screen(&mut app).labels.len(), 2);
}

#[test]
fn walking_uncovers_the_map_while_it_is_open_as_far_as_the_radius_says() {
    let mut app = playing(Some(unbaked()), None);
    press(&mut app, KeyCode::KeyM);
    assert_eq!(screen(&mut app).explored().count(), 0, "all covered");
    walk_to(&mut app, 0.0, 0.0);
    app.update();
    let near = screen(&mut app).explored().count();
    assert!(near > 0);
    let (x, z) = cell_middle(0.0, 0.0);
    #[allow(clippy::cast_possible_truncation)]
    let here = Vec2::new(x as f32, z as f32);
    assert!(screen(&mut app).explored().is_revealed(here));
    app.world_mut().write_message(SetTunable::new("map.reveal.radius_m", "600", SetBy::Console));
    app.update();
    walk_to(&mut app, 0.5, 0.0);
    app.update();
    assert!(!screen(&mut app).explored().is_revealed(here + Vec2::new(0.0, 700.0)));
    assert!(screen(&mut app).explored().is_revealed(here + Vec2::new(0.0, 500.0)), "the override's reach");
    // Reopened, it is as it was left.
    let count = screen(&mut app).explored().count();
    press(&mut app, KeyCode::KeyM);
    press(&mut app, KeyCode::KeyM);
    assert_eq!(screen(&mut app).explored().count(), count);
}

#[test]
fn the_cover_has_the_cells_the_tunable_or_the_layer_says() {
    let cells = |data: MapData, tunable: Option<&str>| {
        let mut app = starting(Some(data), None);
        if let Some(v) = tunable {
            app.world_mut().write_message(SetTunable::new("map.reveal.cell_m", v, SetBy::Console));
        }
        (0..3).for_each(|_| app.update());
        press(&mut app, KeyCode::KeyM);
        let before = screen(&mut app).explored().width();
        walk_to(&mut app, 0.0, 0.0);
        app.update();
        assert!(screen(&mut app).explored().count() > 0);
        (before, screen(&mut app).explored().width())
    };
    assert_eq!(cells(unbaked(), None), (128, 128), "8192 m in cells of 64 m, before and after the first step");
    assert_eq!(cells(unbaked(), Some("32")), (256, 256));
    let mut data = unbaked();
    data.layer.reveal_cell_m = Some(128.0);
    assert_eq!(cells(data, Some("32")), (64, 64), "the layer's own wins");
}

#[test]
fn a_new_game_covers_the_map_and_a_load_brings_its_own_cover() {
    let mut app = playing(Some(unbaked()), None);
    walk_to(&mut app, 0.0, 0.0);
    press(&mut app, KeyCode::KeyM);
    let (saved, first) = (app.world().resource::<MapRevealRes>().clone(), screen(&mut app).explored().clone());
    assert!(first.count() > 0);
    // Indoors, so nothing is explored anew.
    stand(&mut app, WorldspaceId::new("some cellar"), 7.0, 7.0);
    sf_map_bevy::forget_map(app.world_mut());
    app.update();
    assert_eq!(screen(&mut app).explored().count(), 0, "a new game");
    app.insert_resource(saved);
    app.update();
    assert_eq!(*screen(&mut app).explored(), first, "a load");
}

/// `map.cover.enabled`: the drawn cover goes and comes back over the open map; what was explored is not touched.
#[test]
fn the_cover_switches_off_and_on_and_what_was_explored_stays() {
    // The map is laid out only with a picture.
    let (mut app, _) = on_a_pad();
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    let covers = |app: &mut App| {
        let cover = app.world_mut().query::<&MapScreenParts>().single(app.world()).unwrap().cover;
        app.world().get::<Node>(cover).unwrap().display != Display::None
    };
    let switch = |app: &mut App, on: &str| {
        app.world_mut().write_message(SetTunable::new("map.cover.enabled", on, SetBy::Console));
        app.update();
        app.update();
    };
    let (known, explored) = (app.world().resource::<MapRevealRes>().clone(), screen(&mut app).explored().clone());
    assert!(explored.count() > 0 && explored.count() < (explored.width() * explored.height()) as usize, "some of the land is left to cover");
    assert!(covers(&mut app));
    switch(&mut app, "false");
    assert!(!covers(&mut app));
    // A map opened while it is off has none either.
    press(&mut app, KeyCode::KeyM);
    press(&mut app, KeyCode::KeyM);
    assert!(!covers(&mut app));
    switch(&mut app, "true");
    assert!(covers(&mut app));
    assert_eq!(*app.world().resource::<MapRevealRes>(), known);
    assert_eq!(*screen(&mut app).explored(), explored);
}

#[test]
fn nothing_is_found_indoors_or_by_the_free_camera() {
    let mut app = playing(Some(unbaked()), None);
    walk_to(&mut app, 10.0, 10.0);
    let (x, z) = cell_middle(5.0, 0.0);
    stand(&mut app, WorldspaceId::new("some cellar"), x, z);
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(app.world().resource::<MapExplorers>().iter().count(), 0);
    app.world_mut().resource_mut::<PlayerMode>().on = false;
    walk_to(&mut app, 5.0, 0.0);
    app.world_mut().resource_mut::<PlayerMode>().on = true;
    assert!(names(&mut app).is_empty());
}

#[test]
fn a_dialogue_that_shows_a_place_puts_its_name_on_the_map() {
    let mut app = playing(Some(unbaked()), None);
    app.world_mut().write_message(ShowMapRequest { prefix: "old m".into() });
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(names(&mut app), ["Old Mill"]);
}

#[test]
fn a_load_indoors_marks_where_the_player_went_in() {
    let mut app = playing(Some(unbaked()), None);
    walk_to(&mut app, 0.0, 0.0);
    let saved = app.world().resource::<MapRevealRes>().clone();
    let outside = app.world().resource::<MapMarks>().here.clone();
    stand(&mut app, WorldspaceId::new("some cellar"), 7.0, 7.0);
    sf_map_bevy::forget_map(app.world_mut());
    app.update();
    assert_eq!(app.world().resource::<MapMarks>().here, None, "a new game indoors: no arrow");
    app.insert_resource(saved);
    app.update();
    assert_eq!(app.world().resource::<MapMarks>().here, outside);
}

/// From a fade's cut on, the worldspace is the new one while the body still has its old position: here the mill's, by its
/// numbers, in a cellar.
#[test]
fn a_door_out_explores_only_where_the_player_comes_out() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), bevy::mesh::MeshPlugin, ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
        .add_plugins((WindowPlugin { primary_window: None, ..Default::default() }, bevy::input::InputPlugin))
        .add_plugins((DefaultPickingPlugins, bevy::text::TextPlugin, bevy::ui::UiPlugin))
        .init_asset::<StandardMaterial>()
        .add_plugins(WorldStreamingPlugin { config: StreamingConfig::default() })
        .insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None });
    super::add(&mut app, Some(unbaked()));
    app.finish();
    let at = |(x, z): (f64, f64)| to_grid(WorldPos::from_f64(DVec3::new(x, 5.0, z)));
    let body = app.world_mut().spawn((PlayerPlaceSource, at(cell_middle(5.0, 0.0)))).id();
    app.insert_resource(ActiveWorldspace(Some(WorldspaceId::new("some cellar"))));
    app.world_mut().resource_mut::<FadeTransition>().fade_secs = 0.0;
    app.world_mut().resource_mut::<FadeCutHooks>().add(|w| w.resource_mut::<ActiveWorldspace>().0 = Some(mw_world::ids::exterior()));
    app.update();
    app.world_mut().write_message(StartBlackout);
    let step = |app: &mut App| {
        app.update();
        app.world_mut().run_schedule(FixedUpdate);
    };
    let outside = |app: &App| app.world().resource::<ActiveWorldspace>().0 == Some(mw_world::ids::exterior());
    (0..10).for_each(|_| if !outside(&app) { step(&mut app) });
    assert!(outside(&app), "the cut came");
    app.world_mut().entity_mut(body).insert(at(cell_middle(0.0, 0.0)));
    (0..5).for_each(|_| step(&mut app));
    let map = app.world().resource::<MapRevealRes>().0.player(super::ME).cloned().unwrap();
    let book = &app.world().resource::<MapBookRes>().0;
    let found: Vec<_> = map.places.iter().map(|id| book.place(id).unwrap().match_name.clone()).collect();
    assert_eq!(found, ["Ashfen"], "where they came out, and not by the cellar's numbers");
}

/// The map open on a pad, with a picture to be laid out on (a pin needs the map's size on screen).
fn on_a_pad() -> (App, Entity) {
    let mut app = playing(Some(unbaked()), None);
    let physical_size = UVec2::new(1280, 720);
    let target_info = Some(RenderTargetInfo { physical_size, scale_factor: 1.0 });
    let viewport = Some(Viewport { physical_size, ..default() });
    app.world_mut().spawn((Camera2d, Camera { computed: ComputedCameraValues { target_info, ..default() }, viewport, ..default() }));
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    stand(&mut app, mw_world::ids::exterior(), 120.0, -340.0);
    press(&mut app, KeyCode::KeyM);
    assert!(screen(&mut app).viewport().min_element() > 0.0, "laid out");
    (app, pad)
}

/// Pressed and let go; then the fixed tick that does what was asked, and the frames that show it.
fn tap(app: &mut App, pad: Entity, button: GamepadButton) {
    for (down, value) in [(true, 1.0), (false, 0.0)] {
        let mut pad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
        if down { pad.digital_mut().press(button) } else { pad.digital_mut().release(button) }
        pad.analog_mut().set(button, value);
        app.update();
    }
    app.world_mut().run_schedule(FixedUpdate);
    (0..3).for_each(|_| app.update());
}

fn pins(app: &App) -> Vec<Vec2> {
    app.world().resource::<MapRevealRes>().0.player(super::ME).map_or_else(Vec::new, |p| p.pins.pins().iter().map(|p| p.pos).collect())
}

#[test]
fn a_pad_pins_the_middle_of_the_map_and_takes_it_away() {
    let (mut app, pad) = on_a_pad();
    tap(&mut app, pad, GamepadButton::South);
    let here = Vec2::new(120.0, -340.0);
    assert!(matches!(pins(&app)[..], [at] if at.distance(here) < 0.5), "where the map opened, on the player: {:?}", pins(&app));
    assert_eq!(screen(&mut app).pins.iter().map(|p| p.1).collect::<Vec<_>>(), pins(&app), "and it is drawn");
    // Another place, then back to the first.
    tap(&mut app, pad, GamepadButton::DPadRight);
    tap(&mut app, pad, GamepadButton::South);
    assert!(matches!(pins(&app)[..], [_, at] if at.x > here.x + 1.0), "{:?}", pins(&app));
    // Closed and opened again they are still there.
    press(&mut app, KeyCode::KeyM);
    press(&mut app, KeyCode::KeyM);
    assert_eq!(screen(&mut app).pins.len(), 2);
    // It opens on the player again, so on the first.
    tap(&mut app, pad, GamepadButton::South);
    assert!(matches!(pins(&app)[..], [at] if at.x > here.x + 1.0), "the first is gone: {:?}", pins(&app));
}

#[test]
fn too_many_pins_says_so() {
    let (mut app, pad) = on_a_pad();
    app.world_mut().write_message(SetTunable::new("map.pins.max", "1", SetBy::Console));
    app.update();
    let toasts = |app: &mut App| app.world_mut().query::<&sf_ui_bevy::ToastView>().iter(app.world()).count();
    tap(&mut app, pad, GamepadButton::South);
    assert_eq!((pins(&app).len(), toasts(&mut app)), (1, 0));
    tap(&mut app, pad, GamepadButton::DPadRight);
    tap(&mut app, pad, GamepadButton::South);
    assert_eq!((pins(&app).len(), toasts(&mut app)), (1, 1), "refused, with one line");
}

/// The subject has `|` and dots: it goes through the asset path, the baked source and the picture loader.
#[test]
fn a_baked_tile_is_found_and_the_coarsened_resolution_is_used() {
    let dir = tempfile::tempdir().unwrap();
    let (store, manifest) = baked(dir.path());
    let data = MapData::load(&records(), &store, &manifest).unwrap();
    assert!((data.layer.m_per_px - 4.0).abs() < 1e-6, "the bake's, not the record's");
    let path = MapData::tile_path(&data.layer, TileId { level: 3, x: 0, y: 0 });
    let mut app = playing(Some(data), Some((store, manifest)));
    let handle: Handle<Image> = app.world().resource::<AssetServer>().load(&path);
    for _ in 0..500 {
        app.update();
        if app.world().resource::<AssetServer>().is_loaded(&handle) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let image = app.world().resource::<Assets<Image>>().get(&handle).unwrap_or_else(|| panic!("{path} did not load"));
    assert_eq!(image.width(), 16);
    press(&mut app, KeyCode::KeyM);
    assert!(screen(&mut app).notice.is_empty());
}

/// The bones the shipped `map.read` asks for, on a body of the test.
const HANDS: &str = r#"[define(kind: "sf.anim.hand_frame", id: "humanoid", value: (left_bone: "hand_l", right_bone: "hand_r",
    points: { "mouth": (bone: "head"), "chest": (bone: "chest") }))]"#;

/// The game with a body that can hold a page, its camera and the shipped object uses; `map.hand.enabled` is on.
fn with_hands() -> (App, Entity, Entity) {
    let mut app = starting_with(Some(unbaked()), None, |app| {
        app.add_plugins((ObjectUsePlugin, HeldPagePlugin))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(20)))
            .add_observer(|taken: On<PageTaken>, mut commands: Commands| {
                let at = |x: f32, y: f32| Frame { translation: Vec3::new(x, y, 0.0), rotation: Quat::IDENTITY };
                let bones = [("hand_l", at(0.3, 1.0)), ("hand_r", at(-0.3, 1.0)), ("chest", at(0.0, 1.3)), ("head", at(0.0, 1.6))];
                let body = HolderBody { rotation: Quat::IDENTITY, scale: Vec3::ONE };
                #[allow(clippy::default_trait_access, reason = "the tags' SmallVec is not a dependency here")]
                let user = ObjectUser { skeleton: "humanoid".into(), right_handed: true, tags: Default::default() };
                commands.entity(taken.holder).insert((user, HolderBones(bones.map(|(n, f)| (n.to_owned(), f)).into(), Some(body)), UseClock::default()));
            });
    });
    let mut db = RecordDb::new();
    sf_interaction_bevy::sf_interaction::data::register_kinds(&mut db).unwrap();
    for (name, text) in [("shipped", mw_base::GAME.text("records/object_use.ron")), ("made up", HANDS.to_owned())] {
        let source = db.add_source(name, &[]);
        assert!(sf_records::apply_record_file(&mut db, source, &text, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
    }
    assert!(rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default()));
    let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let body = app.world_mut().spawn((PlayerBody, character, Transform::default())).id();
    let camera = app.world_mut().spawn((PlayerCamera::new(body), Transform::default())).id();
    app.world_mut().write_message(SetTunable::new("map.hand.enabled", "true", SetBy::Console));
    (0..3).for_each(|_| app.update());
    (app, body, camera)
}

/// The camera the open map is drawn by, if it is not the window's.
fn drawn_by(app: &mut App) -> Option<Entity> {
    app.world_mut().query_filtered::<Option<&UiTargetCamera>, With<MapScreen>>().single(app.world()).unwrap().map(|c| c.0)
}

fn sheets(app: &mut App) -> usize {
    app.world_mut().query::<&PageInHands>().iter(app.world()).count()
}

#[test]
fn the_shipped_page_of_the_map_has_its_use() {
    let (app, ..) = with_hands();
    let data = app.world().resource::<ObjectUseData>();
    assert!(data.issues().is_empty(), "{:?}", data.issues());
    let page = data.page(&RecordId::new(MAP)).expect("the map's page");
    assert!(data.get(&page.use_id).is_some());
}

/// One way to end reading, given the body.
type Close = fn(&mut App, Entity);

#[test]
fn with_the_switch_on_the_map_is_on_a_sheet_and_every_way_out_ends_both() {
    let (mut app, body, camera) = with_hands();
    let ways: [(&str, Close); 3] = [
        ("the key", |app, _| press(app, KeyCode::KeyM)),
        ("back", |app, _| press(app, KeyCode::Escape)),
        ("a hit", |app, body| {
            app.world_mut().write_message(HolderStruck { holder: body });
        }),
    ];
    for (way, close) in ways {
        press(&mut app, KeyCode::KeyM);
        assert!(open(&app), "{way}");
        let (sheet, surface) = app.world_mut().query::<(&PageInHands, &PageSurface)>().single(app.world()).map(|(p, s)| (p.clone(), s.clone())).unwrap();
        assert_eq!((sheet.holder, sheet.camera, drawn_by(&mut app)), (body, camera, Some(surface.camera)), "{way}: drawn on the sheet");
        assert!(app.world().get::<ActiveUse>(body).is_some_and(|u| u.use_id.as_str() == "map.read"), "{way}");
        close(&mut app, body);
        (0..4).for_each(|_| app.update());
        assert!(!open(&app), "{way}");
        assert_eq!((app.world_mut().query::<&MapScreen>().iter(app.world()).count(), sheets(&mut app)), (0, 0), "{way}: a screen or a sheet is left");
        assert!(app.world().get::<ActiveUse>(body).is_none() && app.world().get::<CameraFrame>(camera).is_none(), "{way}");
    }
}

#[test]
fn with_the_switch_off_or_no_free_hands_it_is_flat() {
    let flat = |app: &mut App, why: &str| {
        press(app, KeyCode::KeyM);
        assert!(open(app), "{why}");
        assert_eq!((drawn_by(app), sheets(app)), (None, 0), "{why}");
        press(app, KeyCode::KeyM);
        assert!(!open(app), "{why}");
    };
    let (mut app, body, _) = with_hands();
    app.world_mut().get_mut::<ActionCharacter>(body).unwrap().state.mode.combat = true;
    flat(&mut app, "a weapon is drawn");
    app.world_mut().get_mut::<ActionCharacter>(body).unwrap().state.mode.combat = false;
    app.world_mut().write_message(SetTunable::new("map.hand.enabled", "false", SetBy::Console));
    app.update();
    flat(&mut app, "off");
    app.world_mut().write_message(SetTunable::new("map.hand.enabled", "true", SetBy::Console));
    app.world_mut().despawn(body);
    app.update();
    flat(&mut app, "no body");
}

/// Reading turns the camera to the sheet, which sways with the hands: the arrow keeps the way the player looked.
#[test]
fn the_arrow_on_the_sheet_is_where_the_player_looked() {
    let (mut app, _, camera) = with_hands();
    stand(&mut app, mw_world::ids::exterior(), 1.0, 2.0);
    app.world_mut().get_mut::<PlayerCamera>(camera).unwrap().set_look(sf_camera::Look::new(std::f32::consts::FRAC_PI_2, 0.0));
    press(&mut app, KeyCode::KeyM);
    let here = |app: &mut App| screen(app).here.unwrap().1;
    let before = here(&mut app);
    assert!((before - 90.0).abs() < 1e-3, "{before}");
    app.world_mut().get_mut::<Transform>(camera).unwrap().rotation = Quat::from_rotation_y(1.0);
    app.update();
    assert_eq!(here(&mut app).to_bits(), before.to_bits());
}
