//! A scripted thing dropped and taken back, over made-up records: the drop, the take and the scripts' tick are the game's.

#![allow(clippy::float_cmp)] // whole counts

use std::sync::Arc;

use bevy_app::{App, PreUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_math::IVec3;
use mw_scripts_bevy::{ActivePlacement, ActivePlacements};
use sf_coords::WorldTransform;
use sf_records::RecordDb;
use sf_rpg::{Attrs, PlayerId, StackId};
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementFlags, PlacementId, PlacementOverlay, RecordRef, WorldspaceId};
use sf_world_bevy::WorldOverlay;
use tes3::esp::{Cell, Clothing, GlobalValue, GlobalVariable, MiscItem, Reference, Script};

use super::item_memory::{ItemMemory, STATE_OWNER};
use super::local_scripts::RegionCell;
use super::{GlobalScripts, NoSheets, Rpg, id};
use crate::inventory::{ItemRecords, TakeKind, TakeRequest, apply_takes};
use crate::item_drop::drop_stack;

/// Counts its first run ever, and its runs.
const IDOL: &str = "Begin zq_idol_s
short done
long runs
set runs to ( runs + 1 )
if ( done == 0 )
\tset done to 1
\tset zq_wakes to ( zq_wakes + 1 )
endif
End
";
/// Never clears what putting it on sets.
const HOOD: &str = "Begin zq_hood_s
short OnPCEquip
short seen
set seen to 1
End
";

fn records(idol: &str) -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, id("zq_wakes"), GlobalVariable { id: "zq_wakes".into(), value: GlobalValue::Short(0), ..Default::default() }).unwrap();
    for (script, text) in [("zq_idol_s", idol), ("zq_hood_s", HOOD)] {
        db.define(src, id(script), Script { id: script.into(), text: text.into(), ..Default::default() }).unwrap();
    }
    for (thing, script) in [("zq_idol", "zq_idol_s"), ("zq_stone", "")] {
        db.define(src, id(thing), MiscItem { id: thing.into(), script: script.into(), mesh: "m\\zq.nif".into(), ..Default::default() }).unwrap();
    }
    let hood = Clothing { id: "zq_hood".into(), script: "zq_hood_s".into(), mesh: "c\\zq.nif".into(), ..Default::default() };
    db.define(src, id("zq_hood"), hood).unwrap();
    Arc::new(db)
}

fn app(db: &Arc<RecordDb>) -> App {
    let mut rpg = Rpg::new(db.clone()).unwrap();
    let scripts = GlobalScripts::new_game(&mut rpg);
    let mut app = App::new();
    app.insert_resource(rpg)
        .insert_resource(scripts)
        .insert_resource(ItemRecords(db.clone()))
        .init_resource::<WorldOverlay>()
        .init_resource::<ActivePlacements>()
        .add_message::<TakeRequest>()
        .add_message::<crate::inventory::ItemsTaken>()
        .add_message::<crate::inventory::ContainerOpened>()
        .add_systems(Update, apply_takes);
    app
}

fn tick(app: &mut App) {
    app.world_mut().resource_scope(|world, mut scripts: Mut<GlobalScripts>| scripts.tick(&mut world.resource_mut::<Rpg>(), &NoSheets));
}

fn give(app: &mut App, item: &str, count: u32) -> StackId {
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(id(item), count, Attrs::new()).unwrap()
}

fn ws() -> WorldspaceId {
    WorldspaceId::new("test")
}

fn put(app: &mut App, stack: StackId, count: u32) -> PlacementId {
    drop_stack(app.world_mut(), stack, count, &ws(), WorldTransform::IDENTITY).expect("it lies in the world")
}

fn take(app: &mut App, lies: PlacementId) {
    let (record, placement) = {
        let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap();
        let placement = overlay.placed(lies).expect("it lies there").1.clone();
        (placement.base.id.clone(), IndexedPlacement { placement, radius: 0.0 })
    };
    let entry = ActivePlacement { placement, worldspace: ws(), cell: IVec3::default(), cell_entity: Entity::PLACEHOLDER };
    app.world_mut().resource_mut::<ActivePlacements>().0.insert(lies, entry);
    app.world_mut().write_message(TakeRequest { player: PlayerId::HOST, target: lies, record, kind: TakeKind::Item });
    app.world_mut().run_schedule(Update);
}

fn bag(app: &App) -> Vec<(StackId, u32)> {
    app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks().iter().map(|s| (s.id, s.count)).collect()
}

fn local(app: &App, stack: StackId, name: &str) -> f64 {
    let memory = app.world().resource::<Rpg>().stack_memory(stack);
    memory.and_then(|m| m.locals.iter().find(|(n, _)| n == name).map(|(_, v)| *v)).unwrap_or(0.0)
}

fn wakes(app: &App) -> f32 {
    app.world().resource::<Rpg>().state.globals.get(&id("zq_wakes")).copied().unwrap_or(0.0)
}

fn blob(app: &App, lies: PlacementId) -> Option<Vec<u8>> {
    app.world().resource::<WorldOverlay>().0.read().unwrap().state(lies, STATE_OWNER).map(<[u8]>::to_vec)
}

#[test]
fn a_dropped_things_script_goes_on_where_it_was() {
    let db = records(IDOL);
    let mut app = app(&db);
    let idol = give(&mut app, "zq_idol", 1);
    (0..3).for_each(|_| tick(&mut app));
    assert_eq!((wakes(&app), local(&app, idol, "runs")), (1.0, 3.0));
    let lies = put(&mut app, idol, 1);
    (0..2).for_each(|_| tick(&mut app));
    // As the save keeps the world.
    let bytes = app.world().resource::<WorldOverlay>().0.read().unwrap().to_bytes();
    *app.world().resource::<WorldOverlay>().0.write().unwrap() = PlacementOverlay::from_bytes(&bytes).unwrap();
    take(&mut app, lies);
    let [(back, 1)] = bag(&app)[..] else { panic!("{:?}", bag(&app)) };
    assert_eq!(local(&app, back, "runs"), 3.0, "read before its first tick");
    tick(&mut app);
    assert_eq!((wakes(&app), local(&app, back, "runs")), (1.0, 4.0), "it does not wake a second time");
}

#[test]
fn dropped_and_taken_between_two_ticks_it_forgets_nothing() {
    let mut app = app(&records(IDOL));
    let idol = give(&mut app, "zq_idol", 1);
    tick(&mut app);
    let lies = put(&mut app, idol, 1);
    take(&mut app, lies);
    // A save before the next tick has it too.
    let save = app.world().resource::<GlobalScripts>().snapshot(app.world().resource::<Rpg>());
    let kept = save.locals.locals.iter().any(|s| s.locals.iter().any(|l| l.name.eq_ignore_ascii_case("done") && l.value == 1.0));
    assert!(kept, "{:?}", save.locals);
    tick(&mut app);
    assert_eq!(wakes(&app), 1.0);
}

#[test]
fn two_memories_stay_two_stacks() {
    let mut app = app(&records(IDOL));
    let idol = give(&mut app, "zq_idol", 3);
    (0..5).for_each(|_| tick(&mut app));
    let lies = put(&mut app, idol, 2);
    tick(&mut app);
    assert_eq!(local(&app, idol, "runs"), 6.0, "what stays keeps its own");
    take(&mut app, lies);
    let all = bag(&app);
    assert_eq!(all.iter().map(|s| s.1).collect::<Vec<_>>(), [1, 2]);
    assert_eq!((local(&app, all[0].0, "runs"), local(&app, all[1].0, "runs")), (6.0, 5.0));
    tick(&mut app);
    assert_eq!((local(&app, all[0].0, "runs"), local(&app, all[1].0, "runs"), wakes(&app)), (7.0, 6.0, 1.0));
}

#[test]
fn a_thing_without_a_memory_lies_and_stacks_as_before() {
    let mut app = app(&records(IDOL));
    let stone = give(&mut app, "zq_stone", 3);
    let fresh = give(&mut app, "zq_idol", 2);
    let (a, b) = (put(&mut app, stone, 1), put(&mut app, fresh, 1));
    assert_eq!((blob(&app, a), blob(&app, b)), (None, None), "its script never ran");
    take(&mut app, a);
    take(&mut app, b);
    assert_eq!(bag(&app), [(stone, 3), (fresh, 2)]);
}

#[test]
fn what_lies_in_the_world_is_not_worn() {
    let mut app = app(&records(IDOL));
    let hood = give(&mut app, "zq_hood", 1);
    tick(&mut app);
    let key = super::LocalKey::Stack { holder: super::local_scripts::PLAYER_HOLDER, stack: u64::from(hood.0) };
    app.world_mut().resource_mut::<Rpg>().script_locals.set_object_local(key, &id("onpcequip"), 1.0);
    let lies = put(&mut app, hood, 1);
    let memory = ItemMemory::decode(&blob(&app, lies).expect("it saw something")).unwrap();
    assert_eq!(memory.locals, [("seen".to_owned(), 1.0)]);
}

#[test]
fn another_script_behind_the_thing_starts_afresh() {
    let mut first = app(&records(IDOL));
    let idol = give(&mut first, "zq_idol", 1);
    tick(&mut first);
    let memory = first.world().resource::<Rpg>().stack_memory(idol).unwrap();
    assert_eq!(ItemMemory::decode(&memory.encode().unwrap()), Some(memory.clone()));
    assert_eq!((ItemMemory::decode(&[]), ItemMemory::decode(&[9, 1, 2])), (None, None));

    // The local `done` is gone from the script: the rest comes back.
    let mut again = app(&records("Begin zq_idol_s\nlong runs\nEnd\n"));
    let idol = give(&mut again, "zq_idol", 1);
    again.world_mut().resource_mut::<Rpg>().remember_stack(idol, &memory);
    assert_eq!(again.world().resource::<Rpg>().stack_memory(idol).unwrap().locals, [("runs".to_owned(), 1.0)]);

    let hood = give(&mut again, "zq_hood", 1);
    again.world_mut().resource_mut::<Rpg>().remember_stack(hood, &memory);
    assert_eq!(again.world().resource::<Rpg>().stack_memory(hood), None);
}

/// The idol the world was built with, in the cell (0, 0).
const BUILT: u32 = 7;

fn with_built_idol() -> Arc<RecordDb> {
    let mut db = Arc::into_inner(records(IDOL)).unwrap();
    let src = db.add_source("world", &[]);
    let mut cell = Cell::default();
    cell.references.insert((0, BUILT), Reference { mast_index: 0, refr_index: BUILT, id: "zq_idol".into(), ..Default::default() });
    db.define(src, mw_records::keys::exterior((0, 0)), cell).unwrap();
    Arc::new(db)
}

fn tick_at(app: &mut App, grid: (i32, i32)) {
    app.world_mut().resource_mut::<GlobalScripts>().set_region_centre(Some(RegionCell::Exterior(grid.0, grid.1)));
    tick(app);
}

/// Takes the built idol as [`take`] does.
fn take_built(app: &mut App) -> PlacementId {
    let lies = mw_world::ids::placement_id("test", BUILT);
    let placement = Placement {
        id: lies,
        base: RecordRef::new("MISC", "zq_idol"),
        model: None,
        transform: WorldTransform::IDENTITY,
        class: PlacementClass::Dynamic,
        flags: PlacementFlags::empty(),
    };
    let placement = IndexedPlacement { placement, radius: 0.0 };
    let entry = ActivePlacement { placement, worldspace: ws(), cell: IVec3::default(), cell_entity: Entity::PLACEHOLDER };
    app.world_mut().resource_mut::<ActivePlacements>().0.insert(lies, entry);
    app.world_mut().write_message(TakeRequest { player: PlayerId::HOST, target: lies, record: id("zq_idol"), kind: TakeKind::Item });
    app.world_mut().run_schedule(Update);
    lies
}

fn placed_runs(app: &App, lies: PlacementId) -> Option<f64> {
    app.world().resource::<GlobalScripts>().object_local(lies.0, "runs").map(|(_, v)| v)
}

/// Taken from where the world was built with it, its script runs once per tick, in the bag, and nowhere else.
#[test]
fn a_built_things_script_goes_with_who_takes_it() {
    let db = with_built_idol();
    let mut app = app(&db);
    app.add_systems(PreUpdate, crate::dialogue::sync_overlay);
    app.world_mut().run_schedule(PreUpdate);
    (0..2).for_each(|_| tick_at(&mut app, (0, 0)));
    let lies = mw_world::ids::placement_id("test", BUILT);
    assert_eq!(placed_runs(&app, lies), Some(2.0), "it runs where it lies");
    assert_eq!(take_built(&mut app), lies);
    let [(back, 1)] = bag(&app)[..] else { panic!("{:?}", bag(&app)) };
    (0..2).for_each(|_| tick_at(&mut app, (0, 0)));
    assert_eq!((placed_runs(&app, lies), local(&app, back, "runs"), wakes(&app)), (None, 4.0, 1.0));

    // Neither a walk away and back nor a load brings the old one back.
    tick_at(&mut app, (9, 9));
    tick_at(&mut app, (0, 0));
    app.world_mut().resource_scope(|world, mut scripts: Mut<GlobalScripts>| {
        let mut rpg = world.resource_mut::<Rpg>();
        let save = scripts.snapshot(&rpg);
        scripts.load(&save, &mut rpg);
    });
    tick_at(&mut app, (0, 0));
    assert_eq!((placed_runs(&app, lies), wakes(&app)), (None, 1.0));
}

/// A save from before this was repaired still has the script of what was taken, near or far.
#[test]
fn an_old_saves_script_of_a_taken_thing_ends() {
    for away in [(0, 0), (9, 9)] {
        let mut app = app(&with_built_idol());
        app.add_systems(PreUpdate, crate::dialogue::sync_overlay);
        app.world_mut().run_schedule(PreUpdate);
        let lies = mw_world::ids::placement_id("test", BUILT);
        tick_at(&mut app, (0, 0));
        tick_at(&mut app, away);
        assert!(placed_runs(&app, lies).is_some(), "live or parked: {away:?}");
        app.world().resource::<WorldOverlay>().0.write().unwrap().remove(lies);
        tick_at(&mut app, away);
        assert_eq!(placed_runs(&app, lies), None, "{away:?}");
        // Put back by a reset, it starts anew.
        app.world().resource::<WorldOverlay>().0.write().unwrap().reset(lies);
        tick_at(&mut app, (0, 0));
        assert_eq!(placed_runs(&app, lies), Some(1.0), "{away:?}");
    }
}

/// One piece of a lying stack breaks, the rest keeps what it knew.
#[test]
fn the_rest_of_a_broken_stack_remembers() {
    let mut app = app(&records(IDOL));
    let idol = give(&mut app, "zq_idol", 2);
    tick(&mut app);
    let lies = put(&mut app, idol, 2);
    let memory = blob(&app, lies);
    assert!(memory.is_some());
    crate::breakable::remove_broken(app.world_mut(), lies);
    let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap();
    assert!(overlay.placed(lies).is_none());
    let rest = overlay.apply(&ws(), sf_world::Partition::Single, IVec3::default(), &[]);
    let [rest] = &rest[..] else { panic!("one stack lies there: {}", rest.len()) };
    assert_eq!(overlay.state(rest.placement.id, STATE_OWNER).map(<[u8]>::to_vec), memory);
}
