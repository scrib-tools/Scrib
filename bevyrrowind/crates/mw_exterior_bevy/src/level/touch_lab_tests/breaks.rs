//! IN-BREAK is reachable (C14): what the shipped level places to be broken streams in as the game's own containers and items do,
//! a blow meets its body, and then the thing is out of the world and what it held lies there. No install: records made up under the
//! real ids, a box for every model. A blow from the attack button is `mw_rpg_bevy` `prop_attack_tests`.

use std::sync::atomic::{AtomicU64, Ordering};

use mw_interaction::LOOSE_STATE_OWNER;
use mw_interaction::breakable::kind;
use mw_scripts_bevy::ActivePlacements;
use sf_interaction_bevy::{Blow, BlowId, BlowWay, Destructibles};
use sf_controller::StaticShape;
use sf_physics_bevy::{PhysicsShapeSource, PhysicsStreaming, hook_physics};
use sf_world::PlacementClass;
use sf_world_bevy::{PlacementSpawner, PlacementSpawners, SpawnCx, StreamingAnchor, StreamingConfig, WorldStreamingPlugin};
use tes3::esp::Container;

use super::*;
use crate::level::actors::{placed_id, resolve_placed};
use crate::level::nav;

/// Half the size of every made-up model, its origin in the middle.
const HALF: f32 = 0.2;

struct Nothing;

impl PlacementSpawner for Nothing {
    fn spawn(&self, _: &mut World, _: &SpawnCx<'_>, _: &sf_world::IndexedPlacement) -> u32 {
        0
    }
    fn needs_model(&self, _: &sf_world::IndexedPlacement) -> bool {
        false
    }
}

/// The lab's records, and those it places: the crate is empty, the barrel holds four bottles.
fn records_to_break() -> Arc<RecordDb> {
    let mut db = Arc::into_inner(items()).expect("nobody else holds it");
    mw_interaction::break_class::register_kinds(&mut db).expect("the breakables' kinds");
    let source = db.add_source("to_break", &[]);
    let done = apply_record_file(&mut db, source, &mw_base::GAME.text("records/breakables.ron"), RecordFormat::Ron).expect("breakables.ron");
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    for (id, mesh, inventory) in [
        ("chargen_crate_01_misc01", "o\\contain_crate_01.nif", vec![]),
        ("chargenbarrel_01_drinks", "o\\contain_barrel_01.nif", vec![(4, BOTTLE.to_owned().into())]),
    ] {
        db.define(source, RecordId::new(id), Container { id: id.into(), mesh: mesh.into(), inventory, ..Container::default() }).expect("a container");
    }
    for id in ["misc_de_pot_redware_03", "misc_com_redware_cup"] {
        db.define(source, RecordId::new(id), MiscItem { id: id.into(), mesh: format!("m\\{id}.nif"), ..MiscItem::default() }).expect("an item");
    }
    Arc::new(db)
}

fn cube() -> Arc<StaticShape> {
    let corner = |i: u32| [0, 1, 2].map(|axis| if i >> axis & 1 == 1 { HALF } else { -HALF });
    let sides = [[0, 1, 3], [0, 3, 2], [4, 7, 5], [4, 6, 7], [0, 5, 1], [0, 4, 5], [2, 3, 7], [2, 7, 6], [0, 2, 6], [0, 6, 4], [1, 5, 7], [1, 7, 3]];
    let mesh = CollisionMesh { positions: (0..8).map(corner).collect(), triangles: sides.to_vec(), surfaces: vec![SurfaceId::DEFAULT; sides.len()] };
    Arc::new(StaticShape::new(&mesh).expect("a cube"))
}

/// The lab with what it places in its streaming, up to every one standing there.
fn yard() -> App {
    let db = records_to_break();
    let level = shipped();
    let mut placed = resolve_placed(&level, &db);
    assert_eq!(placed.len(), level.placed.len(), "every one is a record that can be placed");
    nav::stand_by(&level, &mut placed, |_| Some(-HALF));
    for (p, def) in placed.iter().zip(&level.placed) {
        assert!((p.transform.pos.to_f64().y - f64::from(def.at.y + HALF)).abs() < 1e-3, "{}: its foot is where the file says", def.id);
    }
    let mut app = built(WorldOverlay::default(), db.clone());
    let mut spawners = PlacementSpawners::default();
    for class in [mw_world::source::CONTAINER, PlacementClass::Dynamic] {
        spawners.set(class, Arc::new(Nothing));
    }
    let ws = worldspace(&level.name);
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default(), bevy::mesh::MeshPlugin, WorldStreamingPlugin { config: StreamingConfig::default() }))
        .insert_resource(spawners)
        .insert_resource(PhysicsShapeSource(Arc::new(|_| Some(cube()))))
        .insert_resource(WorldIndexSource(Arc::new(LevelIndex::new(&ws, Arc::new(MemoryIndex::new()), placed))))
        .init_resource::<ActivePlacements>()
        .add_systems(PostStartup, mw_scripts_bevy::hook_placements)
        .add_systems(PostStartup, |mut s: ResMut<PlacementSpawners>| hook_physics(&mut s, &[mw_world::source::CONTAINER, PlacementClass::Dynamic]));
    mw_interaction_bevy::breakable::insert_records(&mut app, &db);
    let host = mw_rpg_bevy::breakable::SpillHost { params: mw_interaction_bevy::breakable::spill_params, named: mw_interaction_bevy::breakable::is_named };
    mw_rpg_bevy::breakable::add(&mut app, host);
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws).root;
    app.world_mut().spawn((CellCoord::default(), Transform::default(), StreamingAnchor::gameplay(), ChildOf(root)));
    let all: Vec<PlacementId> = (0..level.placed.len()).map(|i| placed_id(&level.name, i)).collect();
    for _ in 0..5000 {
        app.update();
        let (known, bodies) = (app.world().resource::<Destructibles>(), app.world().resource::<PhysicsStreaming>());
        if all.iter().all(|id| known.get(*id).is_some() && bodies.body(&ws, *id).is_some()) {
            return app;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let world = app.world();
    let missing: Vec<_> = level.placed.iter().zip(&all).map(|(p, id)| {
        (p.id.clone(), world.resource::<ActivePlacements>().0.contains_key(id), world.resource::<Destructibles>().get(*id).is_some(), world.resource::<PhysicsStreaming>().body(&ws, *id).is_some())
    }).collect();
    panic!("not all of them came in (live, breaks, has a body): {missing:?}");
}

/// One blow of a club from the south at the placed thing `name`, and the ticks it takes to do its work.
fn strike(app: &mut App, name: &str) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let at = shipped().placed_named(name).expect("in the level").1.at + Vec3::new(0.0, HALF, 1.0);
    let id = BlowId { by: 1, nr: NEXT.fetch_add(1, Ordering::Relaxed), part: 0 };
    let rays = vec![(WorldPos::from_f64(at.as_dvec3()), Vec3::NEG_Z * 1.5)];
    app.world_mut().write_message(Blow { id, amount: 8.0, kind: kind::BLUNT, culprit: None, rays, radius: 0.05, way: BlowWay::Swing });
    frames(app, 4);
}

/// What lies in the lab that the level did not place: the item and how many.
fn loot(app: &App) -> Vec<(String, u32)> {
    let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap();
    let ours = |id: &PlacementId| mw_interaction::LooseItem::decode(overlay.state(*id, LOOSE_STATE_OWNER)?).map(|l| l.count);
    let placed = overlay.apply(&worldspace("touch-lab"), sf_world::Partition::Single, IVec3::ZERO, &[]);
    placed.iter().filter_map(|p| Some((p.placement.base.id.as_str().to_owned(), ours(&p.placement.id)?))).collect()
}

#[test]
fn a_blow_breaks_what_the_level_places_and_the_barrels_bottles_lie_there() {
    let mut app = yard();
    let ws = worldspace("touch-lab");
    let level = shipped();
    for (name, held) in [("crate", vec![]), ("barrel", vec![(BOTTLE.to_owned(), 4)]), ("pot", vec![]), ("cup", vec![])] {
        let id = placed_id(&level.name, level.placed_named(name).expect("in the level").0);
        let before = loot(&app).len();
        let hits = (1..20).find(|_| {
            strike(&mut app, name);
            app.world().resource::<Destructibles>().get(id).is_none_or(|d| d.gone)
        });
        println!("{name}: {hits:?} hits of 8");
        assert!(hits.is_some(), "{name} never breaks");
        assert!(app.world().resource::<PhysicsStreaming>().body(&ws, id).is_none(), "{name}: nothing to bump into");
        assert!(!app.world().resource::<ActivePlacements>().0.contains_key(&id), "{name}: nothing to aim at");
        assert!(app.world().resource::<WorldOverlay>().0.read().unwrap().is_removed(id), "{name}: a save keeps it gone");
        assert_eq!(loot(&app)[before..], held, "{name}");
    }
}

#[test]
#[ignore = "needs a Morrowind install: what the lab places to be broken is real, breaks, and the barrel holds something"]
fn the_things_to_break_are_real_records() {
    let Some(game) = mw_testkit::game() else { return };
    let level = shipped();
    assert_eq!(resolve_placed(&level, &game.db).len(), level.placed.len(), "every placed record is real");
    let mut app = App::new();
    let _statics = mw_interaction_bevy::breakable::insert_records(&mut app, &game.db);
    let table = app.world().resource::<mw_interaction_bevy::breakable::BreakablesTable>();
    for p in &level.placed {
        assert!(table.get(&RecordId::new(&p.id)).is_some(), "{} breaks", p.id);
    }
    for (item, _) in level.player_equipped.iter().chain(&level.player_items) {
        assert!(mw_world::source::resolve_base(&game.db, item).is_some(), "{item} is real");
    }
}
