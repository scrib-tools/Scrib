//! `IN38b2` headless tests of the host stage hook: a removing break takes a live container out
//! once (hooks, overlay, visuals), leaves a standing stage alone, and an unloaded placement's
//! break removes it from the overlay alone. `IN38b3c`: the spill (every stack whole at no
//! overkill, thinned and worn by a vaporising one, the take reading the loose blob, an unloaded
//! container spilling into the overlay alone). `IN38c2`: a live breakable static, scene-drawn
//! or entity-drawn, broken out of the world. `IN15b`: the smash's reset stamps.

#![allow(clippy::default_trait_access, reason = "the crate has no math dependency to name IVec3 / Vec3")]

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use mw_interaction::breakable::draw;
use mw_interaction::{LOOSE_STATE_OWNER, LooseItem, spill_draw};
use mw_scripts_bevy::{ActivePlacement, ActivePlacements, LiveRoot};
use sf_coords::WorldTransform;
use sf_interaction_bevy::Destroyed;
use sf_interaction_bevy::sf_interaction::{self, Tick};
use sf_physics_bevy::ItemMotion;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, AttrValue, Holder, PlayerId};
use sf_world::{Delta, IndexedPlacement, Partition, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, ResetClass, WorldspaceId};
use sf_world_bevy::{ActivateCx, OverlayReset, PlacementSpawner, PlacementSpawners, SpawnCx, Streaming, StreamingConfig, WorldOverlay};
use tes3::esp::{Container, FixedString, MiscItem, Weapon};

use crate::breakable::{Removal, SpillHost, remove_broken};
use crate::dialogue::Rpg;
use crate::inventory::{RefOwners, TakeKind, TakeRequest};

const CRATE: PlacementId = PlacementId(80);
const FAR_CRATE: PlacementId = PlacementId(81);

/// The container class's spawner: counts deactivations.
struct Counting(Arc<AtomicU32>);

impl PlacementSpawner for Counting {
    fn spawn(&self, _: &mut World, _: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        0
    }
    fn deactivate(&self, _: &mut World, _: &ActivateCx<'_>, _: &IndexedPlacement) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

fn ws() -> WorldspaceId {
    WorldspaceId::new("test")
}

fn placed(id: PlacementId) -> IndexedPlacement {
    IndexedPlacement {
        placement: Placement {
            id,
            base: RecordRef::new("CONT", "contain_crate_01"),
            model: None,
            transform: WorldTransform::IDENTITY,
            class: mw_world::source::CONTAINER,
            flags: PlacementFlags::empty(),
        },
        radius: 0.5,
    }
}

/// The hook over a live crate in R0 (its `ActivePlacements` entry and a root with one visual
/// under it); returns (app, deactivation count, root, visual).
fn app() -> (App, Arc<AtomicU32>, Entity, Entity) {
    let deactivated = Arc::new(AtomicU32::new(0));
    let mut app = App::new();
    let mut spawners = PlacementSpawners::default();
    spawners.set(mw_world::source::CONTAINER, Arc::new(Counting(deactivated.clone())));
    app.insert_resource(spawners).init_resource::<ActivePlacements>().init_resource::<WorldOverlay>();
    crate::breakable::add(&mut app, SpillHost::default());
    let world = app.world_mut();
    let cell_entity = world.spawn_empty().id();
    let root = world.spawn((LiveRoot(CRATE), ChildOf(cell_entity))).id();
    let visual = world.spawn(ChildOf(root)).id();
    let entry = ActivePlacement { placement: placed(CRATE), worldspace: ws(), cell: Default::default(), cell_entity };
    world.resource_mut::<ActivePlacements>().0.insert(CRATE, entry);
    (app, deactivated, root, visual)
}

/// One released break of `placement`'s first stage.
fn broke(placement: PlacementId, removes: bool) -> Destroyed {
    Destroyed(sf_interaction::Destroyed {
        tick: Tick(3),
        placement,
        stage: 0,
        point: Default::default(),
        dir: Default::default(),
        seed: 7,
        culprit: None,
        overkill: 0.0,
        removes,
        kind: sf_interaction::DAMAGE_IMPACT,
    })
}

fn removed(app: &App, id: PlacementId) -> bool {
    app.world().resource::<WorldOverlay>().0.read().unwrap().is_removed(id)
}

#[test]
fn a_removing_break_takes_a_live_container_out_once() {
    let (mut app, deactivated, root, visual) = app();
    // A standing stage changes nothing.
    app.world_mut().write_message(broke(CRATE, false));
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(deactivated.load(Ordering::Relaxed), 0);
    assert!(!removed(&app, CRATE) && app.world().get_entity(root).is_ok());

    // The removing stage: hooks once, overlay, root and visual; the same break again finds it gone.
    app.world_mut().write_message(broke(CRATE, true));
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(deactivated.load(Ordering::Relaxed), 1);
    assert!(removed(&app, CRATE));
    assert!(app.world().get_entity(root).is_err() && app.world().get_entity(visual).is_err());
    assert!(app.world().resource::<ActivePlacements>().0.is_empty());
    assert_eq!(remove_broken(app.world_mut(), CRATE), Removal::Gone);
    assert_eq!(deactivated.load(Ordering::Relaxed), 1);
}

/// Who broke what is told once, with what is gone for good; a break nobody did is not told.
#[test]
fn a_break_by_somebody_is_told_once_with_what_was_lost() {
    use crate::breakable::Broke;
    let mut app = spill_app();
    let me = sf_interaction::UserKey::Player(mw_game_core::player::HOST_KEY);
    let mut b = broke(CRATE, true);
    (b.0.culprit, b.0.overkill) = (Some(me), 2.5);
    for _ in 0..2 {
        app.world_mut().write_message(b);
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.world_mut().write_message(broke(FAR_CRATE, true));
    app.world_mut().run_schedule(FixedUpdate);
    let told: Vec<Broke> = app.world_mut().resource_mut::<Messages<Broke>>().drain().collect();
    let [Broke { placement: CRATE, culprit, lost }] = told.as_slice() else { panic!("{told:?}") };
    assert_eq!(*culprit, me);
    assert_eq!(lost[0], (RecordId::new("contain_crate_01"), 1));
    assert!(lost.contains(&(RecordId::new("misc_bottle"), 9)) && lost.iter().all(|(i, _)| i.as_str() != "gold_001"), "{lost:?}");
}

#[test]
fn an_unloaded_placement_break_removes_it_from_the_overlay_only() {
    let (mut app, deactivated, root, _) = app();
    assert_eq!(remove_broken(app.world_mut(), FAR_CRATE), Removal::Unloaded);
    assert!(removed(&app, FAR_CRATE) && !removed(&app, CRATE));
    // No hook ran, the live crate kept its visuals.
    assert_eq!(deactivated.load(Ordering::Relaxed), 0);
    assert!(app.world().get_entity(root).is_ok());
    assert_eq!(remove_broken(app.world_mut(), FAR_CRATE), Removal::Gone);
    assert_eq!(remove_broken(app.world_mut(), CRATE), Removal::Live);
}

// -- IN38c2: a decorative static ---------------------------------------------------------------

const URN: PlacementId = PlacementId(82);
const DRAWN_URN: PlacementId = PlacementId(83);

/// Two live `furn_urn_01` statics: [`URN`] drawn by the scene (no entity), [`DRAWN_URN`] as an
/// entity under its root; a `Streaming` with no resident cell. Returns (app, deactivations, root).
fn static_app() -> (App, Arc<AtomicU32>, Entity) {
    let deactivated = Arc::new(AtomicU32::new(0));
    let mut app = App::new();
    let mut spawners = PlacementSpawners::default();
    spawners.set(PlacementClass::Static, Arc::new(Counting(deactivated.clone())));
    app.insert_resource(spawners)
        .init_resource::<ActivePlacements>()
        .init_resource::<WorldOverlay>()
        .insert_resource(Streaming::new(StreamingConfig::default()));
    crate::breakable::add(&mut app, SpillHost::default());
    let world = app.world_mut();
    let cell_entity = world.spawn_empty().id();
    let root = world.spawn((LiveRoot(DRAWN_URN), ChildOf(cell_entity))).id();
    for id in [URN, DRAWN_URN] {
        let mut placement = placed(id);
        placement.placement.base = RecordRef::new("STAT", "furn_urn_01");
        placement.placement.class = PlacementClass::Static;
        let entry = ActivePlacement { placement, worldspace: ws(), cell: Default::default(), cell_entity };
        world.resource_mut::<ActivePlacements>().0.insert(id, entry);
    }
    (app, deactivated, root)
}

#[test]
fn a_broken_static_loses_its_body_and_overlay_place_whether_the_scene_or_an_entity_draws_it() {
    let (mut app, deactivated, root) = static_app();
    // Scene-drawn: the collider's hook once, the overlay removal; the hide finds no resident
    // cell here (its true half is `sf_world_bevy`'s `hide_covered` test) and spawns nothing.
    app.world_mut().write_message(broke(URN, true));
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(deactivated.load(Ordering::Relaxed), 1);
    assert!(removed(&app, URN) && !removed(&app, DRAWN_URN));
    assert!(app.world().get_entity(root).is_ok());
    assert_eq!(app.world().resource::<Streaming>().pending_spawns(), 0, "a static spills nothing");

    // Entity-drawn: its root goes with it; a second break finds it gone.
    app.world_mut().write_message(broke(DRAWN_URN, true));
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(deactivated.load(Ordering::Relaxed), 2);
    assert!(removed(&app, DRAWN_URN) && app.world().get_entity(root).is_err());
    assert!(app.world().resource::<ActivePlacements>().0.is_empty());
    assert_eq!(remove_broken(app.world_mut(), DRAWN_URN), Removal::Gone);
}

// -- IN38b3c: the spill ------------------------------------------------------------------------

/// `contain_crate_01` holds 25 gold, 10 bottles and an iron dagger of condition 400.
fn spill_db() -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let inventory = [(25, "gold_001"), (10, "misc_bottle"), (1, "iron_dagger")].map(|(n, i)| (n, FixedString(i.into()))).to_vec();
    let crate_record = Container { id: "contain_crate_01".into(), inventory, ..Default::default() };
    db.define(src, RecordId::new("contain_crate_01"), crate_record).unwrap();
    for (id, mesh) in [("gold_001", "m\\gold.nif"), ("misc_bottle", "m\\bottle.nif")] {
        db.define(src, RecordId::new(id), MiscItem { id: id.into(), mesh: mesh.into(), ..Default::default() }).unwrap();
    }
    for id in ["misc_candle", "misc_letter", "misc_plate", "misc_spoon", "misc_whistle"] {
        let script = if id == "misc_whistle" { "blow_it".into() } else { String::new() };
        db.define(src, RecordId::new(id), MiscItem { id: id.into(), mesh: "m\\bottle.nif".into(), script, ..Default::default() }).unwrap();
    }
    db.define(src, RecordId::new("misc_ghost"), MiscItem { id: "misc_ghost".into(), ..Default::default() }).unwrap();
    let mut dagger = Weapon { id: "iron_dagger".into(), mesh: "w\\dagger.nif".into(), ..Default::default() };
    dagger.data.health = 400;
    db.define(src, RecordId::new("iron_dagger"), dagger).unwrap();
    Arc::new(db)
}

/// [`app`] with the RPG host over [`spill_db`], the take, and `CRATE` owned.
fn spill_app() -> App {
    let (mut app, ..) = app();
    let db = spill_db();
    crate::inventory::add(&mut app, Some(db.clone()));
    app.insert_resource(Rpg::new(db).unwrap()).insert_resource(RefOwners([CRATE].into_iter().collect()));
    app
}

fn break_with(app: &mut App, placement: PlacementId, overkill: f32) {
    let mut b = broke(placement, true);
    b.0.overkill = overkill;
    app.world_mut().write_message(b);
    app.world_mut().run_schedule(FixedUpdate);
}

/// The overlay's spawned placements in `test`, by id: (item, loose blob, placement); each starts
/// awake at rest (the `physics` blob).
fn spilled(app: &App) -> Vec<(String, LooseItem, Placement)> {
    let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap();
    overlay
        .apply(&ws(), Partition::Single, Default::default(), &[])
        .into_iter()
        .filter(|p| overlay.is_spawned(p.placement.id))
        .map(|p| {
            let id = p.placement.id;
            assert_eq!(overlay.state(id, sf_physics_bevy::STATE_OWNER).and_then(ItemMotion::decode), Some(ItemMotion::DROPPED));
            let loose = LooseItem::decode(overlay.state(id, LOOSE_STATE_OWNER).unwrap()).unwrap();
            (p.placement.base.id.as_str().to_owned(), loose, p.placement)
        })
        .collect()
}

fn by_item(mut v: Vec<(String, LooseItem, Placement)>) -> Vec<(String, LooseItem)> {
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v.into_iter().map(|(i, l, _)| (i, l)).collect()
}

#[test]
fn an_ordinary_smash_spills_every_stack_whole_and_owned() {
    let mut app = spill_app();
    break_with(&mut app, CRATE, 0.0);
    // The store is gone: nothing stays keyed by the broken placement.
    assert!(app.world().resource::<Rpg>().state.inventories.is_empty());
    let all = spilled(&app);
    for (item, _, p) in &all {
        assert_eq!(p.class, PlacementClass::Dynamic, "{item}");
        assert!(p.model.is_some(), "{item}");
        // Inside the former footprint, above the crate's origin.
        let d = WorldTransform::IDENTITY.pos.delta(p.transform.pos);
        assert!(d.x.hypot(d.z) <= 0.25 + 1e-6 && d.y >= 0.3 - 1e-6, "{item}: {d}");
    }
    let whole = |count| LooseItem { count, owned: true, health: None, charge: None, extra: sf_rpg::Attrs::new() };
    let want = [("gold_001", whole(25)), ("iron_dagger", whole(1)), ("misc_bottle", whole(10))];
    assert_eq!(by_item(all), want.map(|(i, l)| (i.to_owned(), l)).to_vec());
}

#[test]
fn a_vaporising_hit_thins_the_stacks_wears_the_weapon_and_keeps_the_gold() {
    let mut app = spill_app();
    // Defaults: loss 0.9 at overkill 2.5 (10 bottles keep exactly 1); condition loss capped at
    // 0.75 of 400 = 300.
    break_with(&mut app, CRATE, 2.5);
    let owned = |count, health| LooseItem { count, owned: true, health, charge: None, extra: sf_rpg::Attrs::new() };
    let mut want = vec![("gold_001".to_owned(), owned(25, None)), ("misc_bottle".to_owned(), owned(1, None))];
    // The single dagger (store index 2) is lost iff its draw is at least 1 - 0.9.
    if spill_draw(7, 2, draw::COUNT) < 0.1 {
        want.insert(1, ("iron_dagger".to_owned(), owned(1, Some(100))));
    }
    assert_eq!(by_item(spilled(&app)), want);
}

#[test]
fn taking_a_spilled_stack_gives_its_count_and_condition() {
    let mut app = spill_app();
    // At the knee: no piece lost, the dagger loses 0.5 x 0.5 x 400 = 100.
    break_with(&mut app, CRATE, 0.5);
    let all = spilled(&app);
    assert_eq!(all.len(), 3);
    for (item, loose, p) in &all {
        assert_eq!(loose.health, (item == "iron_dagger").then_some(300), "{item}");
        // The item went live (its streaming activation), then the player takes it.
        let placement = IndexedPlacement { placement: p.clone(), radius: 0.0 };
        let entry = ActivePlacement { placement, worldspace: ws(), cell: Default::default(), cell_entity: Entity::PLACEHOLDER };
        app.world_mut().resource_mut::<ActivePlacements>().0.insert(p.id, entry);
        let request = TakeRequest { player: PlayerId::HOST, target: p.id, record: RecordId::new(item), kind: TakeKind::Item };
        app.world_mut().write_message(request);
        app.world_mut().run_schedule(Update);
        let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap();
        assert!(overlay.state(p.id, LOOSE_STATE_OWNER).is_none() && overlay.placed(p.id).is_none(), "{item}: forgotten");
    }
    let pc = &app.world().resource::<Rpg>().state.pc.loadout;
    assert_eq!((pc.count(&RecordId::new("gold_001")), pc.count(&RecordId::new("misc_bottle"))), (25, 10));
    let dagger = pc.inventory().stacks().iter().find(|s| s.item.as_str() == "iron_dagger").unwrap();
    assert_eq!((dagger.count, dagger.attrs.get(&RecordId::new(mw_rpg::ATTR_HEALTH))), (1, Some(&AttrValue::Int(300))));
}

#[test]
fn an_unloaded_container_spills_into_the_overlay_only() {
    let mut app = spill_app();
    // A spawned crate (it carries its transform in the overlay) whose cell left R0.
    let at = WorldTransform::IDENTITY.pos.offset([10.0, 0.0, 0.0].into());
    let crate_at = Placement { transform: WorldTransform::from_pos(at), ..placed(CRATE).placement };
    let far = app.world().resource::<WorldOverlay>().0.write().unwrap().spawn(ws(), crate_at);
    break_with(&mut app, far, 0.0);
    assert!(app.world().resource::<WorldOverlay>().0.read().unwrap().placed(far).is_none(), "the crate is gone");
    let all = spilled(&app);
    assert_eq!(all.len(), 3);
    for (item, loose, p) in &all {
        // Not owned (a spawned crate has no reference owner), around its own position.
        assert!(!loose.owned, "{item}");
        let d = at.delta(p.transform.pos);
        assert!(d.x.hypot(d.z) <= 0.25 + 1e-6, "{item}: {d}");
    }
    // The live crate was untouched: its store was never seeded.
    assert!(app.world().resource::<ActivePlacements>().0.contains_key(&CRATE));
    assert!(app.world().resource::<Rpg>().state.inventories.is_empty());
}

// -- C14: what the player would miss ----------------------------------------------------------

/// The hit that leaves one bottle of ten takes nothing the player would miss, and the clearing a day later leaves it lying: what
/// they put in themselves, what a script or a dialogue line names, what has a script of its own, what was made in play and what
/// has a property of its own. The box's other loot thins and is cleared as before.
#[test]
fn a_break_neither_destroys_nor_clears_what_the_player_would_miss() {
    const HOUR: u64 = 3_600_000;
    let mut app = spill_app();
    app.insert_resource(OverlayReset::default());
    app.world_mut().resource_mut::<SpillHost>().named = |_, item| ["misc_letter", "gold_001"].contains(&item.as_str());
    let made = MiscItem { id: String::new(), name: "Marked Cup".into(), mesh: "m\\bottle.nif".into(), ..Default::default() };
    let made = crate::created::get_or_create(app.world_mut(), "MISC", "cup", &made).expect("a cup is made");
    let db = app.world().resource::<crate::inventory::ItemRecords>().0.clone();
    let id = RecordId::new;
    {
        let state = &mut app.world_mut().resource_mut::<Rpg>().state;
        let key = ActorKey(CRATE.0);
        let store = &mut crate::inventory::container_store(state, &db, key, &id("contain_crate_01"), 1).loadout;
        let mut engraved = sf_rpg::Attrs::new();
        engraved.set("made.engraving", AttrValue::Int(1));
        for (item, attrs) in [(id("misc_letter"), None), (id("misc_whistle"), None), (made.clone(), None), (id("misc_plate"), Some(engraved))] {
            store.add(item, 1, attrs.unwrap_or_default()).unwrap();
        }
        // The player's own four candles; a fifth goes in and out again, and so does the one spoon.
        let (host, there) = (Holder::Player(PlayerId::HOST), Holder::Actor(key));
        let candles = state.pc.loadout.add(id("misc_candle"), 5, Default::default()).unwrap();
        let spoon = state.pc.loadout.add(id("misc_spoon"), 1, Default::default()).unwrap();
        crate::inventory::move_stack(state, host, there, candles, 5).unwrap();
        crate::inventory::move_stack(state, host, there, spoon, 1).unwrap();
        let of = |state: &crate::dialogue::RpgState, item: &str| {
            state.inventories[&key].loadout.inventory().stacks().iter().find(|s| s.item == id(item)).unwrap().id
        };
        let (candles, spoon) = (of(state, "misc_candle"), of(state, "misc_spoon"));
        crate::inventory::move_stack(state, there, host, candles, 1).unwrap();
        crate::inventory::move_stack(state, there, host, spoon, 1).unwrap();
        assert_eq!(state.put_in.0[&key].iter().collect::<Vec<_>>(), [&id("misc_candle")]);
    }

    break_with(&mut app, CRATE, 2.5);
    assert!(app.world().resource::<Rpg>().state.put_in.0.is_empty(), "nothing stays noted about a box that is gone");
    let missed = [("misc_candle", 4), ("misc_letter", 1), ("misc_plate", 1), ("misc_whistle", 1), (made.as_str(), 1)];
    let counts = |app: &App| spilled(app).into_iter().map(|(i, l, _)| (i, l.count)).collect::<std::collections::BTreeMap<_, _>>();
    let lying = counts(&app);
    for (item, count) in missed {
        assert_eq!(lying.get(item), Some(&count), "{item}: {lying:?}");
    }
    assert_eq!((lying["misc_bottle"], lying["gold_001"]), (1, 25), "the loot thins as before");

    let reset = app.world().resource::<OverlayReset>().for_cell(&ws(), Default::default());
    app.world().resource::<WorldOverlay>().0.write().unwrap().reconcile(&ws(), Partition::Single, Default::default(), &[], 9000 * HOUR, |_, d| {
        reset.window(d)
    });
    assert_eq!(counts(&app), missed.map(|(i, n)| (i.to_owned(), n)).into(), "only the loot is cleared");
}

// -- INV4: the player's drop ------------------------------------------------------------------

#[derive(Resource)]
struct Marked(RecordId, Vec<u8>);

/// A drop then a take, each with its count and condition, across a round trip of the overlay's saved bytes; a drop
/// that cannot be done changes nothing.
#[test]
fn a_dropped_stack_is_in_the_bag_or_in_the_world_and_comes_back_whole() {
    let mut app = spill_app();
    app.insert_resource(OverlayReset { now_ms: 7, ..OverlayReset::default() });
    let (bottle, dagger, health) = (RecordId::new("misc_bottle"), RecordId::new("iron_dagger"), RecordId::new(mw_rpg::ATTR_HEALTH));
    let (bottles, worn) = {
        let bag = &mut app.world_mut().resource_mut::<Rpg>().state.pc.loadout;
        let attrs = sf_rpg::Attrs::new().with(mw_rpg::ATTR_HEALTH, AttrValue::Int(120));
        (bag.add(bottle.clone(), 5, sf_rpg::Attrs::new()).unwrap(), bag.add(dagger.clone(), 1, attrs).unwrap())
    };
    app.insert_resource(crate::item_drop::LooseMark {
        blob: "test.mark",
        leave: |_, _, item, count, held| (item.as_str() == "misc_bottle").then(|| [count, held].iter().flat_map(|n| n.to_le_bytes()).collect()),
        back: |world, _, item, blob| {
            world.insert_resource(Marked(item.clone(), blob.to_vec()));
        },
        // Test mark: the pieces lying after the break, then the old blob's first byte.
        shrink: |blob, lying| vec![u8::try_from(lying - 1).unwrap(), blob[0]],
    });
    let at = WorldTransform::IDENTITY;
    let drop = |app: &mut App, stack, n| crate::item_drop::drop_stack(app.world_mut(), stack, n, &ws(), at);
    assert_eq!((drop(&mut app, bottles, 6), drop(&mut app, bottles, 0)), (None, None));
    assert!(spilled(&app).is_empty());
    let ids = [drop(&mut app, bottles, 3).unwrap(), drop(&mut app, worn, 1).unwrap()];
    let count = |app: &App, item| app.world().resource::<Rpg>().state.pc.loadout.count(item);
    assert_eq!((count(&app, &bottle), count(&app, &dagger)), (2, 0));
    let lies = |count, health| LooseItem { count, owned: false, health, charge: None, extra: sf_rpg::Attrs::new() };
    let want = vec![("iron_dagger".to_owned(), lies(1, Some(120))), ("misc_bottle".to_owned(), lies(3, None))];
    assert_eq!(by_item(spilled(&app)), want);
    {
        let saved = app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
        assert!(ids.iter().all(|id| saved.delta(*id).is_none()), "never cleared");
        let loaded = sf_world::PlacementOverlay::from_bytes(&saved.to_bytes()).unwrap();
        *app.world().resource::<WorldOverlay>().0.write().unwrap() = loaded;
    }
    for (item, _, p) in spilled(&app) {
        let placement = IndexedPlacement { placement: p.clone(), radius: 0.0 };
        let entry = ActivePlacement { placement, worldspace: ws(), cell: Default::default(), cell_entity: Entity::PLACEHOLDER };
        app.world_mut().resource_mut::<ActivePlacements>().0.insert(p.id, entry);
        app.world_mut().write_message(TakeRequest { player: PlayerId::HOST, target: p.id, record: RecordId::new(&item), kind: TakeKind::Item });
        app.world_mut().run_schedule(Update);
    }
    assert_eq!((count(&app, &bottle), count(&app, &dagger), spilled(&app).len()), (5, 1, 0));
    let bag = &app.world().resource::<Rpg>().state.pc.loadout;
    let back = bag.inventory().stacks().iter().find(|s| s.item == dagger).unwrap();
    assert_eq!(back.attrs.get(&health), Some(&AttrValue::Int(120)));
    let marked = app.world().resource::<Marked>();
    assert_eq!((&marked.0, marked.1.as_slice()), (&bottle, [3, 0, 0, 0, 5, 0, 0, 0].as_slice()), "the mark lay with the pieces");
}

/// A lockpick keeps its uses in the attribute that is the condition of armour: a used one stays used when its crate
/// breaks, however hard, and one never used stays full.
#[test]
fn a_used_lockpick_spills_with_the_uses_it_has_left() {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let pick = RecordId::new("test_pick");
    db.define(src, pick.clone(), tes3::esp::Lockpick { id: "test_pick".into(), ..Default::default() }).unwrap();
    let used = sf_rpg::Attrs::new().with(mw_rpg::ATTR_HEALTH, AttrValue::Int(3));
    for (attrs, left) in [(used, Some(3)), (sf_rpg::Attrs::new(), None)] {
        let mut bag = sf_rpg::Loadout::default();
        bag.add(pick.clone(), 1, attrs.clone()).unwrap();
        let params = mw_interaction::SpillParams { loss_max: 0.0, ..Default::default() };
        let spilled = crate::breakable::spill_stacks(&db, bag.inventory().stacks(), 1, 100.0, false, |_| false, &params);
        assert_eq!((spilled.len(), spilled[0].loose.health), (1, left));
        assert_eq!(crate::breakable::loose_attrs(&spilled[0].loose), attrs);
    }
}

/// A filled gem lies in the world with its soul: put down by the player or spilled from a crate that breaks, through a save
/// and back into the bag; two of three gems stay filled when one of them breaks. A shop's endless stock lands once, unmarked.
/// The use prompt says whose soul it is.
#[test]
fn a_filled_gem_keeps_its_soul_on_the_ground() {
    let mut app = spill_app();
    let (gem, soul) = (RecordId::new("misc_bottle"), AttrValue::Id(RecordId::new("made_up_rat")));
    let filled = sf_rpg::Attrs::new().with(mw_rpg::ATTR_SOUL, soul.clone());
    let mut chest = sf_rpg::CharacterRpg::default();
    chest.loadout.add(gem.clone(), 2, filled.clone().with(mw_rpg::ATTR_RESTOCK, AttrValue::Int(1))).unwrap();
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    rpg.state.inventories.insert(ActorKey(CRATE.0), chest);
    let gems = rpg.state.pc.loadout.add(gem.clone(), 3, filled.clone()).unwrap();
    break_with(&mut app, CRATE, 0.0);
    let dropped = crate::item_drop::drop_stack(app.world_mut(), gems, 3, &ws(), WorldTransform::IDENTITY).expect("it can lie in the world");
    break_with(&mut app, dropped, 0.0);
    let saved = app.world().resource::<WorldOverlay>().0.read().unwrap().to_bytes();
    *app.world().resource::<WorldOverlay>().0.write().unwrap() = sf_world::PlacementOverlay::from_bytes(&saved).unwrap();

    let lies = spilled(&app);
    let mut piles: Vec<_> = lies.iter().map(|(i, l, _)| (i.as_str(), l.count, l.owned, l.extra.clone())).collect();
    piles.sort_by_key(|p| p.2);
    assert_eq!(piles, [("misc_bottle", 2, false, filled.clone()), ("misc_bottle", 2, true, filled.clone())]);
    for (item, _, p) in lies {
        app.insert_resource(mw_player_bevy::Focus {
            target: Some(mw_player_bevy::FocusTarget {
                handle: sf_script_bevy::sf_script::Handle(p.id.0),
                record: item.clone(),
                name: "Gem".into(),
                verb: None,
                distance: 1.0,
                extras: mw_player_bevy::PromptExtras::default(),
            }),
            ..Default::default()
        });
        app.world_mut().run_system_cached(crate::item_drop::name_lying).unwrap();
        assert_eq!(app.world().resource::<mw_player_bevy::Focus>().target.as_ref().unwrap().name, "Gem (made_up_rat)");
        let placement = IndexedPlacement { placement: p.clone(), radius: 0.0 };
        let entry = ActivePlacement { placement, worldspace: ws(), cell: Default::default(), cell_entity: Entity::PLACEHOLDER };
        app.world_mut().resource_mut::<ActivePlacements>().0.insert(p.id, entry);
        app.world_mut().write_message(TakeRequest { player: PlayerId::HOST, target: p.id, record: RecordId::new(&item), kind: TakeKind::Item });
        app.world_mut().run_schedule(Update);
    }
    let bag = &app.world().resource::<Rpg>().state.pc.loadout;
    let bag: Vec<_> = bag.inventory().stacks().iter().map(|s| (&s.item, s.count, mw_rpg::soul_of(&s.attrs).map(RecordId::as_str))).collect();
    assert_eq!(bag, [(&gem, 4, Some("made_up_rat"))]);
}

/// Breaking a dropped stack of three: one piece goes, the other two lie there whole (condition, mark of the rest), the
/// broken placement is gone; a single piece breaks away entirely.
#[test]
fn breaking_a_dropped_stack_destroys_one_piece_and_leaves_the_rest_whole() {
    let mut app = spill_app();
    app.insert_resource(OverlayReset { now_ms: 7, ..OverlayReset::default() });
    let (bottle, dagger) = (RecordId::new("misc_bottle"), RecordId::new("iron_dagger"));
    let (bottles, daggers) = {
        let bag = &mut app.world_mut().resource_mut::<Rpg>().state.pc.loadout;
        let attrs = sf_rpg::Attrs::new().with(mw_rpg::ATTR_HEALTH, AttrValue::Int(120));
        (bag.add(bottle.clone(), 3, sf_rpg::Attrs::new()).unwrap(), bag.add(dagger.clone(), 2, attrs).unwrap())
    };
    app.insert_resource(crate::item_drop::LooseMark {
        blob: "test.mark",
        leave: |_, _, _, count, _| Some(vec![u8::try_from(count).unwrap()]),
        back: |_, _, _, _| {},
        shrink: |blob, lying| vec![u8::try_from(lying - 1).unwrap(), blob[0]],
    });
    let at = WorldTransform::IDENTITY;
    let put = |app: &mut App, stack, n| crate::item_drop::drop_stack(app.world_mut(), stack, n, &ws(), at).unwrap();
    let (a, b) = (put(&mut app, bottles, 3), put(&mut app, daggers, 2));
    // A change on a dropped item (a light snuffed, a breakable hurt) never stamps it: a reset would forget it.
    for id in [a, b] {
        let reset = app.world().resource::<OverlayReset>().clone();
        let mut overlay = app.world().resource::<WorldOverlay>().0.write().unwrap();
        reset.stamp(&mut overlay, id, ResetClass::State);
        reset.stamp(&mut overlay, id, ResetClass::Broken);
        assert_eq!(overlay.delta(id), None);
    }
    break_with(&mut app, a, 0.0);
    break_with(&mut app, b, 0.0);
    let all = by_item(spilled(&app));
    let lies = |count, health| LooseItem { count, owned: false, health, charge: None, extra: sf_rpg::Attrs::new() };
    assert_eq!(all, vec![("iron_dagger".to_owned(), lies(1, Some(120))), ("misc_bottle".to_owned(), lies(2, None))]);
    let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap();
    assert!(overlay.placed(a).is_none() && overlay.placed(b).is_none(), "the broken placements are gone");
    let rest = spilled(&app).into_iter().find(|(i, ..)| i == "misc_bottle").unwrap().2.id;
    assert_eq!(overlay.state(rest, "test.mark"), Some([2, 3].as_slice()), "the mark follows the pieces left");
    assert_eq!(overlay.delta(rest), None, "and nothing clears them");
    drop(overlay);
    // The last piece of a stack just breaks.
    let rest = spilled(&app).into_iter().find(|(i, ..)| i == "iron_dagger").unwrap().2.id;
    break_with(&mut app, rest, 0.0);
    assert_eq!(by_item(spilled(&app)), vec![("misc_bottle".to_owned(), lies(2, None))]);
    let two = spilled(&app).remove(0).2.id;
    break_with(&mut app, two, 0.0);
    assert_eq!(by_item(spilled(&app)), vec![("misc_bottle".to_owned(), lies(1, None))]);
    let one = spilled(&app).remove(0).2.id;
    break_with(&mut app, one, 0.0);
    assert!(spilled(&app).is_empty());
}

/// An item with no model cannot be seen or taken back on the ground: its drop is refused.
#[test]
fn an_item_without_a_model_is_not_dropped() {
    let mut app = spill_app();
    let bag = &mut app.world_mut().resource_mut::<Rpg>().state.pc.loadout;
    let (bottles, ghosts) = (
        bag.add(RecordId::new("misc_bottle"), 1, sf_rpg::Attrs::new()).unwrap(),
        bag.add(RecordId::new("misc_ghost"), 1, sf_rpg::Attrs::new()).unwrap(),
    );
    assert!(!crate::item_drop::stack_has_no_model(app.world(), bottles));
    assert!(crate::item_drop::stack_has_no_model(app.world(), ghosts));
}

// -- IN15b: reset stamps ----------------------------------------------------------------------

/// With the world's reset clock, a smashed live crate's removal is stamped `Broken` and each
/// spilled stack `Ephemeral`, both at the clock's instant; the reconcile a day later clears the
/// junk and keeps the crate broken (wild windows: junk 24 h, broken 10 days).
#[test]
fn a_smash_stamps_the_removal_broken_and_the_spill_ephemeral() {
    const HOUR: u64 = 3_600_000;
    let mut app = spill_app();
    app.insert_resource(OverlayReset { now_ms: 7 * HOUR, ..OverlayReset::default() });
    break_with(&mut app, CRATE, 0.0);
    let junk: Vec<PlacementId> = spilled(&app).into_iter().map(|(_, _, p)| p.id).collect();
    assert_eq!(junk.len(), 3);
    {
        let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap();
        assert_eq!(overlay.delta(CRATE), Some(Delta { class: ResetClass::Broken, born_ms: 7 * HOUR }));
        for id in &junk {
            assert_eq!(overlay.delta(*id), Some(Delta { class: ResetClass::Ephemeral, born_ms: 7 * HOUR }));
        }
    }
    let reset = app.world().resource::<OverlayReset>().for_cell(&ws(), Default::default());
    let mut overlay = app.world().resource::<WorldOverlay>().0.write().unwrap();
    let mut undone = overlay.reconcile(&ws(), Partition::Single, Default::default(), &[placed(CRATE)], 31 * HOUR, |_, d| reset.window(d));
    undone.sort_unstable();
    let mut want = junk.clone();
    want.sort_unstable();
    assert_eq!(undone, want, "the junk is cleared, the crate stays broken");
    assert!(overlay.is_removed(CRATE));
    assert!(overlay.apply(&ws(), Partition::Single, Default::default(), &[placed(CRATE)]).is_empty());
}

/// Told of every piece that came out of the box but what the player put in.
#[test]
fn what_comes_out_is_told_but_not_what_the_player_put_in() {
    use crate::breakable::CameOut;
    let told = |app: &mut App| app.world_mut().resource_mut::<Messages<CameOut>>().drain().collect::<Vec<_>>();
    let mut app = spill_app();
    let id = RecordId::new;
    app.world_mut().resource_mut::<Rpg>().state.put_in.note(ActorKey(CRATE.0), id("misc_bottle"));
    break_with(&mut app, CRATE, 0.0);
    let lies = spilled(&app);
    assert!(lies.len() > 1 && lies.iter().any(|(item, ..)| item == "misc_bottle"), "{lies:?}");
    let mut want: Vec<_> = lies.iter().filter(|(item, ..)| item != "misc_bottle").map(|(.., p)| CameOut { from: CRATE, piece: p.id }).collect();
    let mut got = told(&mut app);
    want.sort_by_key(|c| c.piece);
    got.sort_by_key(|c| c.piece);
    assert_eq!(got, want);
}
