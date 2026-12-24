//! What a shot leaves, on a streamed place with real bodies and made-up records: the dart `zing_dart`, 0.6 m long, its tip 0.5 m ahead
//! of its model's origin. [`bow`]: from a drawn bow on. One `update` is one fixed tick.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bevy_app::TaskPoolPlugin;
use bevy_app::prelude::*;
use bevy_asset::{AssetApp, AssetPlugin, AssetServer, UntypedHandle};
use bevy_ecs::system::RunSystemOnce;
use bevy_math::{DVec3, Vec3};
use bevy_mesh::MeshPlugin;
use bevy_pbr::StandardMaterial;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bevy_tasks::AsyncComputeTaskPool;
use mw_interaction::{LOOSE_STATE_OWNER, LooseItem};
use mw_player_bevy::combat::CombatTuning;
use mw_scripts_bevy::{ActivePlacements, hook_placements};
use sf_action::CharacterId;
use sf_combat::projectile::{End, Ended, Impact, Impacts, ProjectileId};
use sf_combat_bevy::projectile::{ClearProjectiles, ProjectileEnded};
use sf_controller_bevy::Surfaces;
use sf_coords::WorldPos;
use sf_physics_bevy::sf_physics::cook::{BodyShape, FitSettings, fit_render};
use sf_physics_bevy::{ItemBody, ItemContent, ItemMotion, Physics, PhysicsBodySource, PhysicsPlugin, PhysicsShapeSource, SMALL_STATE_OWNER, STATE_OWNER, hook_physics};
use sf_rpg::{AttrValue, PlayerId};
use sf_shots_bevy::stick::{Fronts, Spent, StickSettings, StoppedShots, Stopping, stick};
use sf_shots_bevy::{ShotSettings, ShotSystems};
use sf_world::{IndexParams, IndexedPlacement, MemoryIndex, PlacementClass, PlacementFlags, RecordRef};
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{
    ActiveWorldspace, LoadedModel, OverlayReset, PlacementSpawner, PlacementSpawners, SpawnCx, Streaming, StreamingAnchor, StreamingConfig, WorldIndexSource, WorldOverlay, WorldStreamingPlugin, WorldspaceRegistry, to_grid,
};
use tes3::esp::{Weapon, WeaponData, WeaponType};

use super::*;
use crate::breakable::{CameOut, SpillHost, loose_attrs};
use crate::dialogue::Rpg;
use crate::inventory::{TakeKind, TakeRequest};
use crate::shot::{ShotsInFlight, land};

const DART: &str = "zing_dart";
const POST: PlacementId = PlacementId(1);
const FRONT: f32 = 0.5;
const RADIUS: f32 = 0.04;
const DEPTH: f32 = 0.07;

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
        p.class == PlacementClass::Dynamic
    }
    fn item_body(&self, _: &WorldspaceId, _: &Placement, _: f32) -> ItemBody {
        ItemBody { mass: Some(0.1), hold: false }
    }
}

/// A square stick from `z` = -[`FRONT`] to 0.1.
fn stick_shape() -> Arc<BodyShape> {
    let points: Vec<Vec3> = (0..8).map(|i| Vec3::new([-0.02, 0.02][i & 1], [-0.02, 0.02][i >> 1 & 1], [-FRONT, 0.1][i >> 2])).collect();
    let triangles =
        [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
    Arc::new(fit_render(&points, &triangles, &FitSettings::default()).unwrap())
}

fn ws() -> WorldspaceId {
    mw_world::ids::exterior()
}

fn here() -> WorldPos {
    WorldPos::from_f64(DVec3::new(5.0, 2.0, 5.0))
}

fn records() -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let data = WeaponData { weapon_type: WeaponType::Arrow, ..Default::default() };
    db.define(src, RecordId::new(DART), Weapon { id: DART.into(), mesh: "zing.nif".into(), data, ..Default::default() }).unwrap();
    Arc::new(db)
}

/// Sticks, but breaks on "zorpstuff".
fn impacts() -> Impacts {
    Impacts { default: Impact::Stick { depth_m: DEPTH }, surfaces: BTreeMap::from([("zorpstuff".to_owned(), Impact::Break)]), ..Impacts::default() }
}

fn worn(health: i32) -> LooseItem {
    LooseItem { count: 1, owned: false, health: Some(health), charge: None, extra: Attrs::new() }
}

/// How often something came out of something: what the crime host learns an owner from.
#[derive(Resource, Default)]
struct Told(usize);

/// The shots in the world, by number.
fn marks(overlay: &PlacementOverlay) -> impl Iterator<Item = (u64, PlacementId)> {
    sf_shots_bevy::stick::marks(overlay, MARK)
}

struct Field {
    app: App,
    /// Models can be measured.
    open: Arc<AtomicBool>,
    zorpstuff: u16,
}

impl Drop for Field {
    fn drop(&mut self) {
        self.open.store(true, Ordering::Relaxed);
    }
}

/// Streams a place with a post in it into `app` round [`here`]. `body`: models have one, once the switch it gives is on.
fn stream(app: &mut App, body: bool) -> Arc<AtomicBool> {
    let post = Placement {
        id: POST,
        base: RecordRef::new("STAT", "a_post"),
        model: None,
        transform: WorldTransform { pos: here(), ..WorldTransform::IDENTITY },
        class: PlacementClass::Static,
        flags: PlacementFlags::empty(),
    };
    let params = IndexParams { far_min_radius: f32::MAX, ..IndexParams::default() };
    let (pages, _) = sf_world::build_pages(&params, vec![post], &|_| None);
    let directory = sf_world::build_directory(ws(), &params, &pages);
    let mut index = MemoryIndex::new();
    index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });
    let (open, shape) = (Arc::new(AtomicBool::new(true)), stick_shape());
    let gate = open.clone();
    let loader = move |_: &str| {
        while !gate.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(1));
        }
        body.then(|| shape.clone())
    };
    app.add_plugins((WorldStreamingPlugin { config: StreamingConfig::default() }, PhysicsPlugin::default()))
        .insert_resource(WorldIndexSource(Arc::new(index)))
        .insert_resource(ActiveWorldspace(Some(ws())))
        .insert_resource(PhysicsBodySource { loader: Arc::new(loader), items: Arc::new(Items), supports: None })
        .insert_resource(PhysicsShapeSource(Arc::new(|_: &str| None)))
        .init_resource::<WorldOverlay>()
        .init_resource::<ActivePlacements>()
        .add_systems(PostStartup, (hook_placements, |mut s: ResMut<PlacementSpawners>| hook_physics(&mut s, &[PlacementClass::Dynamic])).chain());
    let mut spawners = PlacementSpawners::default();
    spawners.set_default(Some(Arc::new(Draw)));
    for class in [PlacementClass::Static, PlacementClass::Dynamic] {
        spawners.set(class, Arc::new(Draw));
    }
    app.insert_resource(spawners);
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws()).root;
    let (cell, transform) = to_grid(here());
    app.world_mut().spawn((cell, transform, StreamingAnchor::visual(), FloatingOrigin, ChildOf(root)));
    app.world_mut().spawn((cell, transform, StreamingAnchor::gameplay(), ChildOf(root)));
    open
}

impl Field {
    /// A loaded place with a post in it, both switches on. `body`: models have one.
    fn new(body: bool) -> Self {
        Self::with(body, |_| {})
    }

    /// [`Self::new`] with what `more` adds.
    fn with(body: bool, more: impl FnOnce(&mut App)) -> Self {
        let mut surfaces = Surfaces::default();
        let zorpstuff = surfaces.0.id("zorpstuff").0;
        let db = records();
        let mut app = App::new();
        app.add_plugins((TimePlugin, TaskPoolPlugin::default(), AssetPlugin::default(), MeshPlugin))
            .init_asset::<StandardMaterial>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            .insert_resource(surfaces)
            .insert_resource(CombatTuning { ranged: true, ..CombatTuning::default() })
            .init_resource::<OverlayReset>()
            .init_resource::<ShotsInFlight>()
            .init_resource::<Told>()
            .add_message::<ProjectileEnded>()
            .add_message::<ClearProjectiles>()
            .add_message::<CameOut>()
            .add_systems(FixedUpdate, land.in_set(ShotSystems::Land))
            .add_systems(Last, |mut told: MessageReader<CameOut>, mut n: ResMut<Told>| n.0 += told.read().count());
        let open = stream(&mut app, body);
        crate::inventory::add(&mut app, Some(db.clone()));
        app.insert_resource(Rpg::new(db.clone()).unwrap()).insert_resource(ItemRecords(db));
        add(&mut app);
        more(&mut app);
        app.finish();
        app.cleanup();
        let mut field = Self { app, open, zorpstuff };
        field.until("the place is loaded", |f| f.drawn(POST) == 1);
        // Not before: the first update writes the declared values.
        field.app.insert_resource(StickSettings { enabled: true, max: 64, ..StickSettings::default() });
        field.app.insert_resource(ShotSettings { enabled: true, ..ShotSettings::default() });
        field
    }

    fn until(&mut self, what: &str, done: impl Fn(&mut Self) -> bool) {
        for _ in 0..5_000 {
            self.app.update();
            if self.app.world().resource::<Streaming>().is_idle() && self.app.world().resource::<Streaming>().pending_spawns() == 0 && done(self) {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("never: {what}; {} lie", self.lying().len());
    }

    /// Until nothing is on its way.
    fn settle(&mut self) {
        self.until("nothing waits", |f| !f.app.world().resource::<StoppedShots>().waits());
    }

    fn drawn(&mut self, id: PlacementId) -> usize {
        let world = self.app.world_mut();
        world.query::<&Drawn>().iter(world).filter(|d| d.0 == id).count()
    }

    fn all_drawn(&mut self) -> usize {
        let world = self.app.world_mut();
        world.query::<&Drawn>().iter(world).filter(|d| d.0 != POST).count()
    }

    fn overlay<T>(&self, with: impl FnOnce(&PlacementOverlay) -> T) -> T {
        with(&self.app.world().resource::<WorldOverlay>().0.read().unwrap())
    }

    /// The shots in the world, the first one first.
    fn lying(&self) -> Vec<PlacementId> {
        let mut all: Vec<_> = self.overlay(|o| marks(o).collect());
        all.sort_unstable_by_key(|(n, _)| *n);
        all.into_iter().map(|(_, id)| id).collect()
    }

    fn state(&self, id: PlacementId, owner: &str) -> Option<Vec<u8>> {
        self.overlay(|o| o.state(id, owner).map(<[u8]>::to_vec))
    }

    /// A dart flying along `dir` ends at [`here`] on a wall that faces -Z, `more` changed of what is told of it.
    fn ends(&mut self, dir: Vec3, more: impl FnOnce(&mut Spent, &mut Ended)) {
        self.ends_as(&RecordId::new(DART), dir, more);
    }

    /// [`Self::ends`] of a piece of `ammo`.
    fn ends_as(&mut self, ammo: &RecordId, dir: Vec3, more: impl FnOnce(&mut Spent, &mut Ended)) {
        let mut spent = Spent { impact: impacts(), radius: RADIUS, piece: Some(loose_attrs(&worn(3))) };
        let mut ended = Ended {
            id: ProjectileId(0),
            token: 5,
            owner: CharacterId(1),
            at: here(),
            dir: dir.normalize(),
            speed: 40.0,
            normal: Vec3::NEG_Z,
            burst_m: 0.0,
            end: End::World,
            surface: 0,
            on_mover: false,
            body: None,
            touch: None,
        };
        more(&mut spent, &mut ended);
        let ammo = ammo.clone();
        self.app.world_mut().run_system_once(move |mut s: Stopping| s.stop(&ammo, spent.clone(), &ended)).unwrap();
    }

    fn waiting(&self) -> usize {
        self.app.world().resource::<StoppedShots>().queue.len()
    }
}

/// One thing in the wall at the flight's angle, its tip in it, there to stay. The normal take gives the one worn piece back, nobody's.
#[test]
fn a_shot_sticks_at_its_angle_and_is_taken_like_anything_else() {
    // The last one nearly along the wall.
    for dir in [Vec3::Z, Vec3::new(0.3, -0.4, 0.8), Vec3::new(1.0, 0.1, 0.02)] {
        let mut field = Field::new(true);
        field.ends(dir, |_, _| {});
        field.settle();
        let [id] = field.lying()[..] else { panic!("one of it") };
        assert_eq!(field.drawn(id), 1);
        let pose = |f: &Field| f.overlay(|o| o.placed(id).unwrap().1.transform);
        let (at, dir) = (pose(&field), dir.normalize());
        assert!((at.rotation * Vec3::NEG_Z).angle_between(dir) < 1e-3, "{dir}: {}", at.rotation * Vec3::NEG_Z);
        let tip = here().delta_f32(at.pos) + dir * FRONT;
        assert!(tip.z > RADIUS && (tip - Vec3::Z * RADIUS - dir * DEPTH).length() < 1e-3, "{dir}: {tip}");
        assert_eq!((field.state(id, SMALL_STATE_OWNER), field.state(id, STATE_OWNER)), (Some(Vec::new()), None), "small, and asleep");
        assert!(field.overlay(|o| o.delta(id).is_some()), "cleared in time, as a spill is");
        assert_eq!(field.state(id, LOOSE_STATE_OWNER).and_then(|b| LooseItem::decode(&b)), Some(worn(3)));
        (0..60).for_each(|_| field.app.update());
        assert_eq!((pose(&field), field.drawn(id)), (at, 1), "it stays");

        let request = TakeRequest { player: PlayerId::HOST, target: id, record: RecordId::new(DART), kind: TakeKind::Item };
        field.app.world_mut().write_message(request);
        (0..3).for_each(|_| field.app.update());
        let pc = &field.app.world().resource::<Rpg>().state.pc.loadout;
        let [stack] = pc.inventory().stacks() else { panic!("one stack") };
        assert_eq!((stack.item.as_str(), stack.count), (DART, 1));
        assert_eq!(stack.attrs.get(&RecordId::new(mw_rpg::ATTR_HEALTH)), Some(&AttrValue::Int(3)), "as worn as it was");
        assert_eq!((field.lying().len(), field.all_drawn()), (0, 0));
        assert_eq!(field.app.world().resource::<Told>().0, 0, "it came out of nothing that was somebody's");
    }
}

#[test]
fn the_record_says_what_is_left() {
    let mut field = Field::new(true);
    let zorpstuff = field.zorpstuff;
    field.ends(Vec3::Z, |_, e| e.surface = zorpstuff);
    field.ends(Vec3::Z, |s, _| s.impact.keep = 0.0);
    field.ends(Vec3::Z, |s, _| s.piece = None);
    field.ends(Vec3::Z, |_, e| e.end = End::Expired);
    assert_eq!(field.waiting(), 0, "none of these leaves anything");
    field.ends(Vec3::Z, |_, e| e.on_mover = true);
    field.app.update();
    field.until("it is in the world", |f| f.lying().len() == 1);
    let id = field.lying()[0];
    assert!(field.state(id, SMALL_STATE_OWNER).is_some());
    field.until("it falls", |f| f.overlay(|o| o.state(id, STATE_OWNER).and_then(ItemMotion::decode).is_some()));
}

/// Three on one tick where two may lie: the first goes as soon as it is in the world, and nothing of it is left. Then a lower cap.
#[test]
fn over_the_cap_the_first_goes_but_never_one_on_its_way() {
    let mut field = Field::new(true);
    field.app.world_mut().resource_mut::<StickSettings>().max = 2;
    // The model is known, so the three below are placed on one tick.
    field.ends(Vec3::Z, |_, _| {});
    field.settle();
    let first = field.lying()[0];
    assert_ne!(remove_broken(field.app.world_mut(), first), crate::breakable::Removal::Gone);
    for _ in 0..3 {
        field.ends(Vec3::Z, |_, _| {});
    }
    field.app.world_mut().run_system_once(stick).unwrap();
    let placed = field.lying();
    assert_eq!((placed.len(), field.all_drawn()), (3, 0), "all three wait for their entity");
    assert!(field.app.world().resource::<StoppedShots>().waits(), "and it asks again");
    field.settle();
    assert_eq!(field.lying(), placed[1..]);
    assert_eq!((field.drawn(placed[0]), field.all_drawn()), (0, 2), "no ghost of the first");
    for (max, left) in [(1, 1), (0, 0)] {
        field.app.world_mut().resource_mut::<StickSettings>().max = max;
        field.ends(Vec3::Z, |_, _| {});
        field.settle();
        assert_eq!((field.lying().len(), field.all_drawn()), (left, left), "at most {max}");
    }
}

/// Three the player would miss, each for another reason: the content knows it by name, it has a property of its own, it was made in play.
fn three_missed(field: &mut Field) -> Vec<PlacementId> {
    let named = SpillHost { named: |_, item| item.as_str() == DART, ..SpillHost::default() };
    field.app.world_mut().insert_resource(named);
    field.ends(Vec3::Z, |_, _| {});
    field.settle();
    field.app.world_mut().remove_resource::<SpillHost>();
    field.ends(Vec3::Z, |s, _| s.piece.as_mut().unwrap().set("made.engraving", AttrValue::Int(1)));
    let data = WeaponData { weapon_type: WeaponType::Arrow, ..Default::default() };
    let made = Weapon { name: "Zorp Dart".into(), mesh: "zing.nif".into(), data, ..Default::default() };
    let made = crate::created::get_or_create(field.app.world_mut(), "WEAP", "dart", &made).expect("a dart is made");
    field.ends_as(&made, Vec3::Z, |_, _| {});
    field.settle();
    let world = field.app.world_mut();
    world.query::<&Drawn>().iter(world).map(|d| d.0).filter(|id| *id != POST).collect()
}

/// Where no ordinary shot may lie they do, and they push none out.
#[test]
fn a_piece_the_player_would_miss_does_not_count_for_the_cap() {
    let mut field = Field::new(true);
    field.app.world_mut().resource_mut::<StickSettings>().max = 0;
    let kept = three_missed(&mut field);
    assert_eq!((kept.len(), field.lying().len()), (3, 0), "all three lie, none has a number");
    for (max, ordinary) in [(0, 0), (1, 1), (1, 1)] {
        field.app.world_mut().resource_mut::<StickSettings>().max = max;
        field.ends(Vec3::Z, |_, _| {});
        field.settle();
        assert_eq!((field.lying().len(), field.all_drawn()), (ordinary, 3 + ordinary), "at most {max}");
        assert!(kept.iter().all(|id| field.drawn(*id) == 1));
    }
}

/// The clearing long after takes the ordinary shot beside them, not them.
#[test]
fn a_piece_the_player_would_miss_is_not_cleared() {
    let mut field = Field::new(true);
    let kept = three_missed(&mut field);
    field.ends(Vec3::Z, |_, _| {});
    field.settle();
    let ordinary = field.lying();
    assert_eq!((kept.len(), ordinary.len()), (3, 1));
    let world = field.app.world();
    let partition = world.resource::<Streaming>().partition(&ws());
    let cell = partition.cell_of(here());
    let reset = world.resource::<OverlayReset>().for_cell(&ws(), cell);
    let mut overlay = world.resource::<WorldOverlay>().0.write().unwrap();
    let cleared = overlay.reconcile(&ws(), partition, cell, &[], u64::MAX, |_, d| reset.window(d));
    assert_eq!(cleared, ordinary);
    assert!(kept.iter().all(|id| overlay.placed(*id).is_some() && overlay.state(*id, SMALL_STATE_OWNER).is_some()));
}

/// It waits while its model is read; another place or a load ends the wait.
#[test]
fn a_clear_ends_what_waits_for_its_model() {
    let mut field = Field::new(true);
    field.open.store(false, Ordering::Relaxed);
    field.ends(Vec3::Z, |_, _| {});
    (0..5).for_each(|_| field.app.update());
    assert_eq!((field.waiting(), field.lying().len()), (1, 0));
    field.app.world_mut().write_message(ClearProjectiles);
    field.app.update();
    assert_eq!(field.waiting(), 0);
    field.open.store(true, Ordering::Relaxed);
    field.settle();
    (0..10).for_each(|_| field.app.update());
    assert_eq!(field.lying().len(), 0);
}

#[test]
fn what_nobody_could_take_breaks() {
    let mut field = Field::new(false);
    field.ends(Vec3::Z, |_, _| {});
    field.settle();
    assert_eq!(field.lying().len(), 0);
}

/// Either switch off: nothing is left, and what waits is gone.
#[test]
fn switched_off_nothing_stays() {
    for enabled in [false, true] {
        let mut field = Field::new(true);
        field.ends(Vec3::Z, |_, _| {});
        let world = field.app.world_mut();
        world.resource_mut::<StickSettings>().enabled = enabled;
        world.resource_mut::<CombatTuning>().ranged = !enabled;
        world.resource_mut::<ShotSettings>().enabled = !enabled;
        field.app.update();
        field.ends(Vec3::Z, |_, _| {});
        (0..5).for_each(|_| field.app.update());
        assert_eq!((field.waiting(), field.lying().len()), (0, 0));
    }
}

#[test]
fn it_does_not_run_while_nothing_ends() {
    let mut field = Field::new(true);
    let ran = |f: &Field| {
        let kind = IntoSystem::into_system(stick).system_type();
        let schedule = f.app.get_schedule(FixedUpdate).unwrap();
        schedule.systems().unwrap().find(|(_, s)| s.system_type() == kind).unwrap().1.get_last_run()
    };
    field.ends(Vec3::Z, |_, _| {});
    let never = ran(&field);
    field.settle();
    let last = ran(&field);
    assert_ne!(never, last, "the test can tell");
    (0..100).for_each(|_| field.app.update());
    assert_eq!(ran(&field), last);
}

/// An NPC's piece: a plain one before a worn one, each as it was; a shop's endless one is an ordinary piece once it is shot.
#[test]
fn a_store_gives_the_piece_as_it_was() {
    let mut store = sf_rpg::Loadout::default();
    let dart = RecordId::new(DART);
    let said = |key: &str, value| Attrs::new().with(RecordId::new(key), value);
    let _ = store.add(dart.clone(), 1, said(mw_rpg::ATTR_HEALTH, AttrValue::Int(3))).unwrap();
    let _ = store.add(dart.clone(), 1, Attrs::new()).unwrap();
    let mut take = || crate::shot::take_piece(&mut store, &dart);
    assert_eq!(take(), Ok(Some(LooseItem { health: None, ..worn(3) })));
    assert_eq!(take(), Ok(Some(worn(3))));
    assert!(take().is_err(), "there is no more");
    let _ = store.add(dart.clone(), 1, said(mw_rpg::ATTR_RESTOCK, AttrValue::Int(1))).unwrap();
    assert_eq!(crate::shot::take_piece(&mut store, &dart), Ok(Some(LooseItem { health: None, ..worn(3) })));
}

#[path = "shot_handoff_tests.rs"]
mod handoff;

#[path = "shot_bounce_tests.rs"]
mod bounce;

#[path = "shot_movers_tests.rs"]
mod movers;

/// From the drawn bow of [`crate::shot_tests`] on.
mod bow {
    use bevy_tasks::TaskPool;
    use sf_rpg::ItemStack;
    use sf_tunables_bevy::{SetBy, SetTunable};

    use super::*;
    use crate::shot_tests::{Rig, Yard};

    /// Shoots one of three twigs of condition `health` at a wall 6 m off; the pieces lying after that and what is left in the bag.
    fn shoot(stick: bool, max: u32, health: AttrValue) -> (Vec<LooseItem>, u32) {
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let mut rig = Rig::with(true, "blunt_twig", |app, _| {
            app.insert_resource(PhysicsBodySource { loader: Arc::new(|_: &str| Some(stick_shape())), items: Arc::new(Items), supports: None })
                .insert_resource(ActiveWorldspace(Some(ws())))
                .insert_resource(Yard(Some(6.0)))
                .init_resource::<WorldOverlay>();
            let loadout = &mut app.world_mut().resource_mut::<Rpg>().state.pc.loadout;
            let ItemStack { id, count, .. } = loadout.inventory().stacks()[0].clone();
            let taken = loadout.take(id, count).unwrap();
            loadout.add(taken.item, count, Attrs::new().with(mw_rpg::ATTR_HEALTH, health)).unwrap();
        });
        let target = rig.target;
        rig.app.world_mut().despawn(target);
        for (name, value) in [("enabled", stick.to_string()), ("max", max.to_string())] {
            rig.app.world_mut().write_message(SetTunable::new(format!("combat.ranged.stick.{name}"), value, SetBy::Console));
        }
        rig.draw(90);
        for _ in 0..200 {
            rig.ticks(1);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(rig.flying(), 0);
        let world = rig.app.world();
        let overlay = world.resource::<WorldOverlay>().0.read().unwrap();
        let lie = marks(&overlay).map(|(_, id)| LooseItem::decode(overlay.state(id, LOOSE_STATE_OWNER).unwrap()).unwrap()).collect();
        (lie, world.resource::<Rpg>().state.pc.loadout.inventory().stacks().iter().map(|s| s.count).sum())
    }

    /// The shipped record of an arrow sticks; the piece that lies there is the one that was shot. The switch and the cap are the real ones.
    #[test]
    fn an_arrow_shot_at_a_wall_lies_there_as_worn_as_it_was() {
        assert_eq!(shoot(true, 1, AttrValue::Int(3)), (vec![worn(3)], 2));
        assert_eq!(shoot(false, 1, AttrValue::Int(3)), (Vec::new(), 2));
        assert_eq!(shoot(true, 0, AttrValue::Int(3)), (Vec::new(), 2));
        assert_eq!(shoot(true, 1, AttrValue::Float(0.5)), (Vec::new(), 2), "a condition that is no number of points");
    }
}
