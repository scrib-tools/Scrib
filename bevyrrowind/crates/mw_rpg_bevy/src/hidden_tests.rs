//! Live hide and show of things on a streamed place, one of each kind side by side, through the real hooks (scripts,
//! items, doors, lights, [`RootHook`]) over a spawner that draws one entity a placement. One `update` is one fixed tick.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::PoisonError;
use std::time::Duration;

use bevy_app::TaskPoolPlugin;
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_math::{Affine3A, DVec3, IVec3, Quat, Vec2, Vec3};
use bevy_mesh::MeshPlugin;
use bevy_pbr::StandardMaterial;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_interaction::{LightFacts, SpillParams};
use mw_interaction_bevy::{DoorHook, LightAnchor, LightFactsTable, LightHook, TravelDoors};
use mw_scripts_bevy::{ActivePlacements, LiveStatics, hook_placements};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::{DOOR_STATE_OWNER, DoorState};
use sf_interaction_bevy::{DoorPivot, DoorRest, IndexChange, LightRest};
use sf_physics_bevy::sf_physics::HolderLimits;
use sf_physics_bevy::sf_physics::cook::{BodyShape, FitSettings, fit_render};
use sf_physics_bevy::{
    CarryInput, Holder, ItemBody, ItemContent, ItemMotion, Physics, PhysicsBodySource, PhysicsPlugin, PhysicsShapeSource, PhysicsStreaming,
    STATE_OWNER, TickView, hook_items, hook_physics,
};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, Attrs};
use sf_script_bevy::ScriptPlacements;
use sf_world::{DoorLink, IndexParams, LinkEnd, Location, MemoryIndex, Partition, Placement, PlacementFlags, RecordRef, WorldspaceId};
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{
    ActiveWorldspace, DoorLinks, StreamCell, Streaming, StreamingAnchor, StreamingConfig, WorldIndexSource, WorldOverlay, WorldStreamingPlugin,
    WorldspaceRegistry, to_grid,
};

use super::*;
use crate::breakable::{Removal, remove_broken};

const CUP: PlacementId = PlacementId(1);
const CHEST: PlacementId = PlacementId(2);
/// A static the breakables list.
const URN: PlacementId = PlacementId(3);
const GATE: PlacementId = PlacementId(4);
/// A door to elsewhere: no pivot.
const LOAD_DOOR: PlacementId = PlacementId(5);
const CANDLE: PlacementId = PlacementId(6);
/// A light without a def: no anchor.
const GLOW: PlacementId = PlacementId(7);
/// A light that can be carried.
const LAMP: PlacementId = PlacementId(8);
const LEVER: PlacementId = PlacementId(9);
/// Alone in the cell next to theirs.
const FAR_CUP: PlacementId = PlacementId(20);

const THINGS_HERE: [PlacementId; 9] = [CUP, CHEST, URN, GATE, LOAD_DOOR, CANDLE, GLOW, LAMP, LEVER];

/// The one entity a placement is drawn with.
#[derive(Component)]
struct Drawn(PlacementId);

struct Draw;

impl PlacementSpawner for Draw {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, p: &IndexedPlacement) -> u32 {
        world.spawn((Drawn(p.placement.id), cx.local, ChildOf(cx.parent)));
        1
    }
    fn needs_model(&self, _: &IndexedPlacement) -> bool {
        false
    }
    fn prepare(&self, _: &AssetServer, _: &IndexedPlacement, _: Option<&LoadedModel>) -> Option<UntypedHandle> {
        None
    }
}

struct Items;

impl ItemContent for Items {
    fn is_item(&self, p: &Placement) -> bool {
        p.class == PlacementClass::Dynamic || p.id == LAMP
    }
    fn item_body(&self, _: &WorldspaceId, _: &Placement, _: f32) -> ItemBody {
        ItemBody { mass: Some(1.0), hold: false }
    }
}

fn cube() -> Arc<BodyShape> {
    let side = |i: usize, bit: usize| if i & bit == 0 { -0.1 } else { 0.1 };
    let points: Vec<Vec3> = (0..8).map(|i| Vec3::new(side(i, 1), side(i, 2), side(i, 4))).collect();
    let triangles =
        [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
    Arc::new(fit_render(&points, &triangles, &FitSettings::default()).unwrap())
}

fn ws() -> WorldspaceId {
    mw_world::ids::exterior()
}

fn cell_of(pos: WorldPos) -> IVec3 {
    Partition::STREAMING.cell_of(pos)
}

fn at(x: f64) -> WorldPos {
    WorldPos::from_f64(DVec3::new(x, 2.0, 5.0))
}

/// The first x of the cell next to the things'.
fn next_cell_x() -> f64 {
    let here = cell_of(at(5.0));
    (1..1000).map(|i| 5.0 + f64::from(i)).find(|x| cell_of(at(*x)) != here).expect("cells end")
}

fn thing(id: PlacementId, class: PlacementClass, record: &str, x: f64, model: bool) -> Placement {
    Placement {
        id,
        base: RecordRef::new("STAT", record),
        model: model.then(|| sf_vfs::VfsPath::new("cube.nif").unwrap()),
        transform: WorldTransform { pos: at(x), rotation: Quat::from_rotation_y(0.7), scale: Vec3::splat(2.0) },
        class,
        flags: PlacementFlags::empty(),
    }
}

/// The loaded place. `solid`: the cup has a body (nothing under it: it falls).
fn place_with(solid: bool) -> App {
    let things = vec![
        thing(CUP, PlacementClass::Dynamic, "h_cup", 5.0, solid),
        thing(CHEST, mw_world::source::CONTAINER, "h_chest", 6.0, false),
        thing(URN, PlacementClass::Static, "h_urn", 7.0, false),
        thing(GATE, PlacementClass::Door, "h_gate", 8.0, false),
        thing(LOAD_DOOR, PlacementClass::Door, "h_way_in", 9.0, false),
        thing(CANDLE, PlacementClass::Light, "h_candle", 10.0, false),
        thing(GLOW, PlacementClass::Light, "h_glow", 11.0, false),
        thing(LAMP, PlacementClass::Light, "h_lamp", 12.0, false),
        thing(LEVER, mw_world::source::ACTIVATOR, "h_lever", 13.0, false),
        thing(FAR_CUP, PlacementClass::Dynamic, "h_cup", next_cell_x() + 1.0, false),
    ];
    let params = IndexParams { far_min_radius: f32::MAX, ..IndexParams::default() };
    let (pages, _) = sf_world::build_pages(&params, things, &|_| None);
    let directory = sf_world::build_directory(ws(), &params, &pages);
    let mut index = MemoryIndex::new();
    index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });
    let end = |door| LinkEnd { worldspace: ws(), frame: WorldTransform::IDENTITY, arrival: WorldTransform::IDENTITY, door, extent: Vec2::ZERO };
    let candle = LightFacts { radius_m: 2.0, fire: true, carryable: false, negative: false, off_by_default: false };
    let shape = cube();

    let mut app = App::new();
    app.add_plugins((TimePlugin, TaskPoolPlugin::default(), AssetPlugin::default(), MeshPlugin))
        .init_asset::<StandardMaterial>()
        .add_plugins((WorldStreamingPlugin { config: StreamingConfig::default() }, PhysicsPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(WorldIndexSource(Arc::new(index)))
        .insert_resource(ActiveWorldspace(Some(ws())))
        .insert_resource(DoorLinks(vec![DoorLink { a: end(None), b: end(Some(LOAD_DOOR)), two_way: true }]))
        .insert_resource(LightFactsTable(Arc::new(HashMap::from([("h_candle".to_owned(), candle)]))))
        .insert_resource(LiveStatics(Arc::new(HashSet::from(["h_urn".to_owned()]))))
        .insert_resource(PhysicsBodySource { loader: Arc::new(move |_: &str| Some(shape.clone())), items: Arc::new(Items), supports: None })
        .insert_resource(PhysicsShapeSource(Arc::new(|_: &str| None)))
        .init_resource::<WorldOverlay>()
        .init_resource::<ScriptPlacements>()
        .init_resource::<ActivePlacements>()
        .add_message::<IndexChange>()
        .add_message::<DoorRest>()
        .add_message::<LightRest>()
        .add_systems(PostStartup, (hook_placements, hook_the_rest));
    mw_walkers_bevy::hidden::add(&mut app);
    add(&mut app);
    crate::breakable::add(&mut app, |_| SpillParams::default());
    app.finish();
    app.cleanup();
    let mut spawners = PlacementSpawners::default();
    spawners.set_default(Some(Arc::new(Draw)));
    for class in [PlacementClass::Static, PlacementClass::Dynamic, PlacementClass::Door, PlacementClass::Light] {
        spawners.set(class, Arc::new(Draw));
    }
    app.insert_resource(spawners);
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws()).root;
    let (cell, transform) = to_grid(at(5.0));
    app.world_mut().spawn((cell, transform, StreamingAnchor::visual(), FloatingOrigin, ChildOf(root)));
    app.world_mut().spawn((cell, transform, StreamingAnchor::gameplay(), ChildOf(root)));
    until(&mut app, "everything loaded", |app| THINGS_HERE.iter().chain([&FAR_CUP]).all(|id| drawn(app, *id).len() == 1 && in_reach(app, *id)));
    app
}

/// The other hooks, as the game's plugins wrap them.
fn hook_the_rest(mut spawners: ResMut<PlacementSpawners>) {
    hook_physics(&mut spawners, &[PlacementClass::Dynamic]);
    hook_items(&mut spawners, &[PlacementClass::Light]);
    spawners.wrap(PlacementClass::Door, |inner| Arc::new(DoorHook(inner)));
    spawners.wrap(PlacementClass::Light, |inner| Arc::new(LightHook(inner)));
}

fn until(app: &mut App, what: &str, done: impl Fn(&mut App) -> bool) {
    for _ in 0..5_000 {
        app.update();
        if app.world().resource::<Streaming>().is_idle() && done(app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let seen: Vec<_> = THINGS_HERE.iter().chain([&FAR_CUP]).map(|id| (id.0, drawn(app, *id).len(), in_reach(app, *id))).collect();
    panic!("never: {what}; id, drawn, in reach: {seen:?}");
}

fn drawn(app: &mut App, id: PlacementId) -> Vec<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &Drawn)>().iter(world).filter(|(_, d)| d.0 == id).map(|(e, _)| e).collect()
}

/// Scripts and the player reach it: its cell's activation ran, and no deactivation since.
fn in_reach(app: &App, id: PlacementId) -> bool {
    app.world().resource::<ScriptPlacements>().loaded.contains_key(&sf_script_bevy::sf_script::Handle(id.0))
}

/// What everything but `id` is drawn with.
fn others(app: &mut App, id: PlacementId) -> BTreeMap<u128, Vec<Entity>> {
    THINGS_HERE.iter().filter(|t| **t != id).map(|t| (t.0, drawn(app, *t))).collect()
}

/// Where the one entity of `id` is in its cell.
fn pose(app: &mut App, id: PlacementId) -> Affine3A {
    let [mut e] = drawn(app, id)[..] else { panic!("one entity of {id:?}") };
    let world = app.world();
    let mut pose = Affine3A::IDENTITY;
    while world.get::<StreamCell>(e).is_none() {
        pose = world.get::<Transform>(e).unwrap().compute_affine() * pose;
        e = world.get::<ChildOf>(e).unwrap().parent();
    }
    pose
}

fn overlay<T>(app: &App, with: impl FnOnce(&mut sf_world::PlacementOverlay) -> T) -> T {
    with(&mut app.world().resource::<WorldOverlay>().0.write().unwrap_or_else(PoisonError::into_inner))
}

/// What a script's `Enable` (`on`) or `Disable` does.
fn set(app: &mut App, id: PlacementId, on: bool) {
    if overlay(app, |o| o.set_disabled(id, !on)) {
        app.world_mut().resource_mut::<Toggled>().push(id);
    }
}

fn hide(app: &mut App, id: PlacementId) {
    set(app, id, false);
    app.update();
    assert_eq!((drawn(app, id).len(), in_reach(app, id)), (0, false), "{id:?} is gone the same tick");
    assert!(app.world().resource::<Toggled>().is_empty());
}

fn show(app: &mut App, id: PlacementId) {
    set(app, id, true);
    until(app, "back", |app| drawn(app, id).len() == 1 && in_reach(app, id));
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(drawn(app, id).len(), 1, "one of {id:?}");
}

/// Each kind goes alone and comes back once, where it was. Twice: the second time from the batch of its own it came back in.
#[test]
fn every_kind_of_thing_goes_at_once_and_comes_back_where_it_was() {
    let mut app = place_with(false);
    for id in THINGS_HERE {
        let (stood, beside) = (pose(&mut app, id), others(&mut app, id));
        for _ in 0..2 {
            hide(&mut app, id);
            assert_eq!(others(&mut app, id), beside, "what stood beside {id:?} is untouched");
            show(&mut app, id);
            assert!(pose(&mut app, id).abs_diff_eq(stood, 1e-3), "{id:?} is where it was");
            assert_eq!(others(&mut app, id), beside);
        }
    }
}

#[test]
fn what_a_chest_holds_is_kept() {
    let mut app = place_with(false);
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let mut rpg = Rpg::new(Arc::new(db)).unwrap();
    let chest = rpg.state.inventories.entry(ActorKey(CHEST.0)).or_default();
    let _ = chest.loadout.add(RecordId::new("h_ring"), 3, Attrs::new());
    app.insert_resource(rpg);
    let held = |app: &App| app.world().resource::<Rpg>().state.inventories[&ActorKey(CHEST.0)].loadout.count(&RecordId::new("h_ring"));
    hide(&mut app, CHEST);
    assert_eq!(held(&app), 3, "an open window still reads it");
    show(&mut app, CHEST);
    assert_eq!(held(&app), 3);
    assert!(app.world().resource::<ActivePlacements>().0.contains_key(&CHEST), "and it can be opened and broken again");
}

/// Broken or taken while hidden, or in the tick that hides it: nothing brings it back.
#[test]
fn what_is_broken_stays_gone() {
    let mut app = place_with(false);
    for id in [CHEST, URN, CUP] {
        hide(&mut app, id);
        assert_eq!(remove_broken(app.world_mut(), id), Removal::Unloaded);
        set(&mut app, id, true);
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(drawn(&mut app, id).len(), 0, "{id:?}");
    }
    set(&mut app, LAMP, false);
    assert_eq!(remove_broken(app.world_mut(), LAMP), Removal::Live);
    app.update();
    set(&mut app, LAMP, true);
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(drawn(&mut app, LAMP).len(), 0);
}

/// A door left open comes back open; one to elsewhere takes nobody while it is away.
#[test]
fn doors_come_back_as_they_were_left() {
    let mut app = place_with(false);
    overlay(&app, |o| o.set_state(GATE, DOOR_STATE_OWNER, DoorState::resting(true, 1).rest_bytes().to_vec()));
    let shut = pose(&mut app, GATE);
    hide(&mut app, GATE);
    show(&mut app, GATE);
    assert!(!pose(&mut app, GATE).abs_diff_eq(shut, 0.1), "open");
    let world = app.world_mut();
    assert_eq!(world.query::<&DoorPivot>().iter(world).filter(|p| p.id == GATE).count(), 1);
    assert_eq!(world.query::<&LightAnchor>().iter(world).filter(|a| a.id == CANDLE).count(), 1);

    let leads = |app: &App| app.world().resource::<TravelDoors>().contains(LOAD_DOOR);
    assert!(leads(&app));
    hide(&mut app, LOAD_DOOR);
    assert!(!leads(&app));
    show(&mut app, LOAD_DOOR);
    assert!(leads(&app));
}

/// A lamp carried into the next cell leaves an empty root behind, which must not pass for the lamp.
#[test]
fn a_lamp_carried_into_another_cell_goes_and_comes_there() {
    let mut app = place_with(false);
    let there = at(next_cell_x() + 2.0);
    let (from, to) = (cell_of(at(12.0)), cell_of(there));
    let world = app.world_mut();
    let (pivot, lamp) = (item(world, LAMP).unwrap(), world.resource::<ActivePlacements>().0[&LAMP].placement.placement.clone());
    let moved = world.resource_mut::<Streaming>().rehome(&ws(), LAMP, from, to).expect("both cells are loaded");
    world.entity_mut(pivot).insert((ChildOf(moved.parent), Transform::from_translation(moved.local(there))));
    overlay(&app, |o| o.move_to(&lamp, &Location::new(ws(), there), Quat::IDENTITY));
    let stood = pose(&mut app, LAMP);

    let beside = others(&mut app, LAMP);
    let far = drawn(&mut app, FAR_CUP);
    hide(&mut app, LAMP);
    assert!(root(app.world_mut(), LAMP).is_none(), "nothing of it is left where it was taken from");
    show(&mut app, LAMP);
    assert!(pose(&mut app, LAMP).translation.abs_diff_eq(stood.translation, 1e-3));
    assert_eq!((others(&mut app, LAMP), drawn(&mut app, FAR_CUP)), (beside, far));
}

fn body(app: &App, id: PlacementId) -> Option<sf_physics_bevy::sf_physics::BodyId> {
    app.world().resource::<PhysicsStreaming>().body(&ws(), id)
}

/// Taken away in mid air, from the player's hands or not: it leaves, body and all, and falls on from there once shown.
#[test]
#[allow(clippy::cast_possible_truncation, reason = "metres near the origin")]
fn a_thing_in_the_air_or_in_the_hands_goes_and_falls_on_once_shown() {
    let mut app = place_with(true);
    // As a thing just dropped: a placed one sleeps.
    hide(&mut app, CUP);
    overlay(&app, |o| o.set_state(CUP, STATE_OWNER, ItemMotion::DROPPED.encode()));
    show(&mut app, CUP);
    until(&mut app, "a body", |app| body(app, CUP).is_some());
    let height = |app: &App| {
        let physics = app.world().resource::<Physics>();
        physics.worlds.get(&ws()).unwrap().pose(body(app, CUP).unwrap()).unwrap().pos.to_f64().y
    };
    let start = height(&app);
    for _ in 0..10 {
        app.update();
    }
    let fell_to = height(&app);
    assert!(fell_to < start - 0.02, "{start} to {fell_to}");
    hide(&mut app, CUP);
    assert!(body(&app, CUP).is_none());
    let motion = overlay(&app, |o| o.state(CUP, STATE_OWNER).and_then(ItemMotion::decode)).expect("its motion is kept");
    assert!(!motion.asleep && motion.linear.y < 0.0, "{motion:?}");
    show(&mut app, CUP);
    until(&mut app, "a body again", |app| body(app, CUP).is_some());
    assert!(height(&app) < fell_to && height(&app) > fell_to - 3.0);

    // Eyes a metre beside it.
    let eyes = WorldTransform::from_pos(at(5.0).offset(Vec3::new(0.0, height(&app) as f32 - 2.0, 1.0)));
    let holder = app.world_mut().spawn((Holder::new(HolderLimits::default()), TickView(Some(eyes)))).id();
    app.update();
    let grabbed = body(&app, CUP).unwrap();
    app.world_mut().write_message(CarryInput::GrabBody { holder, body: grabbed });
    app.update();
    let held = |app: &App| app.world().get::<Holder>(holder).unwrap().carrier.held();
    assert_eq!(held(&app), Some(grabbed));
    hide(&mut app, CUP);
    app.update();
    app.update();
    assert_eq!(held(&app), None, "the hands are empty");
    show(&mut app, CUP);
    assert_eq!(held(&app), None);
}
