//! BY-6: item bodies that wake over the game's water get a floater at the adapter's density (record
//! weight over the body's volume, not the clamped simulated mass) and float; heavy items sink to the
//! bed; a placed item that never woke stays where it was; other dynamic bodies (the dev balls) float
//! at their mass; a worldspace without CPU water gets no floaters. BY-7/BY-7b: a death ragdoll dropped in the lake
//! sinks to the bed at the default corpse density, settles, and loses its floater with the ragdoll.
//!
//! Item shapes are cooked the way the bake cooks items without authored collision
//! (`sf_physics::cook::fit_render`, the `body.cook` product): a 0.6 m crate, a 24-sided barrel
//! (r 0.3 m, 0.8 m tall) and a 0.3 m anvil. A flat lake at y 0 over a fixed bed at y −3.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use glam::{DVec2, IVec3, Vec3};
use mw_physics::{ItemRecords, item_mass};
use sf_anim::fixtures::{biped, gait};
use sf_anim::{ClipRules, CookSettings, Looping, RigHints, RootMotionMode, RootMotionRules, cook_clip, detect_profile};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimRootMotion, AnimTier, Animator, SfAnimPlugin, spawn_rig};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_buoyancy_bevy::Floater;
use sf_coords::{WorldPos, WorldTransform};
use sf_physics_bevy::sf_physics::cook::{FitSettings, fit_render};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyId, BodyKind, BodyShape, Layer, PhysicsWorld, ShapeRef};
use sf_physics_bevy::sf_ragdoll::{CookParams, cook};
use sf_physics_bevy::{ItemPivot, Physics, PhysicsBody, PhysicsFocus, PhysicsPlugin, PhysicsStreaming, Ragdoll, RagdollMode, RagdollSource, Ragdolls};
use sf_records::{RecordDb, RecordId};
use sf_water::buoyancy::{stability_radius, submerged_fraction};
use sf_water::{WaterBody, WaterKind, WaterShape, WaterWorld, WaveTerms, WorldspaceWater};
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::{ActivateCx, ActiveWorldspace, PlacementSpawner, SpawnCx, WorldspaceRoot};
use tes3::esp::MiscItem;

use super::{CORPSE_DENSITY, CorpseFloater, FloatItemsHook, add, item_density};
use crate::water::Water;

pub(crate) const HZ: f64 = 60.0;
pub(crate) const BED_TOP: f32 = -3.0;

pub(crate) fn exterior() -> WorldspaceId {
    mw_world::ids::exterior()
}

/// A spawner that spawns nothing (the hook's inner one).
struct Nothing;

impl PlacementSpawner for Nothing {
    fn spawn(&self, _: &mut World, _: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        0
    }
}

/// Item records: a weightless crate, a 180-weight barrel (90 kg: simulated at the 60 kg clamp), a
/// 100-weight anvil (50 kg).
fn records() -> ItemRecords {
    let mut db = RecordDb::new();
    db.register::<MiscItem>("MISC").unwrap();
    let src = db.add_source("test", &[]);
    for (id, weight) in [("test_crate", 0.0), ("test_barrel", 180.0), ("test_anvil", 100.0)] {
        let mut m = MiscItem { id: id.into(), ..Default::default() };
        m.data.weight = weight;
        db.define(src, RecordId::new(id), m).unwrap();
    }
    ItemRecords::new(&db)
}

/// A flat lake at y 0, 100 m square around the origin.
pub(crate) fn lake(ws: &WorldspaceId) -> WaterWorld {
    let c = |x: f64, z: f64| DVec2::new(x, z);
    let body = WaterBody {
        id: RecordId::new("test_lake"),
        worldspace: ws.clone(),
        kind: WaterKind::Lake,
        shape: WaterShape::Polygon { outline: vec![c(-50.0, -50.0), c(50.0, -50.0), c(50.0, 50.0), c(-50.0, 50.0)], holes: vec![] },
        level: 0.0,
        priority: 0,
        optics: None,
        waves: WaveTerms::FLAT,
        flow: None,
    };
    let mut world = WaterWorld::new();
    world.insert(ws.clone(), WorldspaceWater::new(vec![body]));
    world
}

/// Physics and the floaters over a lake in the exterior, `active` the active worldspace (with a
/// fixed bed there).
pub(crate) fn app(active: &WorldspaceId) -> App {
    app_over(active, lake(&exterior()))
}

/// [`app`] over `water` (IP-2: a flooded interior's pool).
pub(crate) fn app_over(active: &WorldspaceId, water: WaterWorld) -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, PhysicsPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / HZ)))
        .insert_resource(ActiveWorldspace(Some(active.clone())))
        .insert_resource(PhysicsFocus(Some(WorldPos::ORIGIN)))
        .insert_resource(Water { world: water, time: 0.0 });
    add(&mut app, records());
    let bed = WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::Y * (BED_TOP - 0.5)));
    app.world_mut().resource_mut::<Physics>().insert(active, &BodyDesc::fixed(bed, ShapeRef::Box(Vec3::new(100.0, 0.5, 100.0)), Layer::STATIC));
    app.update();
    app
}

/// A closed prism of `outline` (XZ), `height` tall around y 0, cooked as the bake cooks an item
/// without authored collision.
fn cooked_prism(outline: &[(f32, f32)], height: f32) -> Arc<BodyShape> {
    let n = u32::try_from(outline.len()).unwrap();
    let mut pts: Vec<Vec3> = outline.iter().map(|&(x, z)| Vec3::new(x, -height / 2.0, z)).collect();
    pts.extend(outline.iter().map(|&(x, z)| Vec3::new(x, height / 2.0, z)));
    let mut tris = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        tris.push([i, n + j, j]);
        tris.push([i, n + i, n + j]);
    }
    for i in 1..n - 1 {
        tris.push([0, i + 1, i]);
        tris.push([n, n + i, n + i + 1]);
    }
    Arc::new(fit_render(&pts, &tris, &FitSettings::default()).unwrap())
}

pub(crate) fn cooked_box(side: f32) -> Arc<BodyShape> {
    let h = side / 2.0;
    cooked_prism(&[(-h, -h), (h, -h), (h, h), (-h, h)], side)
}

/// A 24-sided barrel, r 0.3 m, 0.8 m tall.
fn cooked_barrel() -> Arc<BodyShape> {
    let outline: Vec<(f32, f32)> = (0..24_u16)
        .map(|i| {
            let a = f32::from(i) / 24.0 * std::f32::consts::TAU;
            (0.3 * a.cos(), 0.3 * a.sin())
        })
        .collect();
    cooked_prism(&outline, 0.8)
}

pub(crate) fn world(app: &App) -> &PhysicsWorld {
    app.world().resource::<Physics>().world(&exterior()).unwrap()
}

/// An item placement of `record` at `at` through the item path: the hook's R0 activation, the body
/// inserted asleep at the adapter's simulated mass (clamp included), listed with streaming, and its
/// pivot entity.
pub(crate) fn item(app: &mut App, n: u128, record: &str, shape: &Arc<BodyShape>, at: Vec3) -> (Entity, BodyId) {
    item_in(app, &exterior(), n, record, shape, at)
}

/// [`item`] in worldspace `ws`.
fn item_in(app: &mut App, ws: &WorldspaceId, n: u128, record: &str, shape: &Arc<BodyShape>, at: Vec3) -> (Entity, BodyId) {
    let ws = ws.clone();
    let pose = WorldTransform::from_pos(WorldPos::ORIGIN.offset(at));
    let base = RecordRef::new("MISC", record);
    let placement = Placement { id: PlacementId(n), base, model: None, transform: pose, class: PlacementClass::Dynamic, flags: PlacementFlags::empty() };
    let cell_entity = app.world_mut().spawn_empty().id();
    let cx = ActivateCx { worldspace: &ws, cell: IVec3::ZERO, cell_entity, discard: false };
    FloatItemsHook(Arc::new(Nothing)).activate(app.world_mut(), &cx, &IndexedPlacement { placement, radius: 0.5 });
    let mass = item_mass(records().weight(&RecordId::new(record)).unwrap(), shape.volume);
    let desc = BodyDesc::item(pose, ShapeRef::Body(shape.clone()), Layer::PROP, Some(mass));
    let id = app.world_mut().resource_mut::<Physics>().insert(&ws, &desc);
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, PlacementId(n), id);
    let pivot = app.world_mut().spawn(ItemPivot { worldspace: ws, id: PlacementId(n), origin: WorldPos::ORIGIN }).id();
    (pivot, id)
}

pub(crate) fn wake(app: &mut App, id: BodyId) {
    app.world_mut().resource_mut::<Physics>().world_mut(&exterior()).unwrap().wake(id);
}

pub(crate) fn run(app: &mut App, seconds: f64) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    for _ in 0..(seconds * HZ).round() as usize {
        app.update();
    }
}

fn y(app: &App, id: BodyId) -> f64 {
    world(app).pose(id).unwrap().pos.to_f64().y
}

fn floater(app: &App, e: Entity) -> Option<&Floater> {
    app.world().get::<Floater>(e)
}

fn pontoon_volume(app: &App, e: Entity) -> f32 {
    floater(app, e).expect("a floater").bodies[0].pontoons.iter().map(|p| p.volume).sum()
}

/// The submerged share of a floater's pontoon volume on the lake (surface at y 0), and its density.
fn submerged(app: &App, e: Entity) -> (f32, f32) {
    let b = &floater(app, e).expect("a floater").bodies[0];
    let w = world(app);
    let pose = w.pose(b.id).unwrap();
    let volume = pontoon_volume(app, e);
    let density = b.density.unwrap_or_else(|| w.mass(b.id).unwrap() / volume);
    #[allow(clippy::cast_possible_truncation)]
    let r_stab = stability_radius(9.81, 1000.0, density, (1.0 / HZ) as f32);
    let wet: f32 = b
        .pontoons
        .iter()
        .map(|p| {
            #[allow(clippy::cast_possible_truncation)]
            let h = -pose.pos.offset(pose.rotation * p.center).to_f64().y as f32;
            p.volume * submerged_fraction(h, p.radius.max(r_stab))
        })
        .sum();
    (wet / volume, density)
}

fn close(a: Option<f32>, b: f32) -> bool {
    a.is_some_and(|a| (a - b).abs() <= 1e-3 * b.abs())
}

#[test]
fn density_is_the_record_weight_over_the_volume() {
    assert!(close(item_density(10.0, 0.01), 500.0), "5 kg in 10 litres");
    assert!(close(item_density(0.0, 0.3), 400.0), "weightless: the adapter's 400 kg/m3");
    // 200 kg simulates at the 60 kg clamp; it floats at 400, not 60 / 0.5 = 120.
    assert!(close(item_density(400.0, 0.5), 400.0));
    assert_eq!(item_density(1.0, 0.0), None);
    assert_eq!(item_density(f32::NAN, 1.0), None);
}

#[test]
fn woken_items_float_at_their_record_density_and_heavy_ones_sink() {
    let mut app = app(&exterior());
    let (crate_hull, barrel_hull, anvil_hull) = (cooked_box(0.6), cooked_barrel(), cooked_box(0.3));
    let (crate_e, crate_id) = item(&mut app, 1, "test_crate", &crate_hull, Vec3::new(-3.0, 0.6, 0.0));
    let (barrel_e, barrel_id) = item(&mut app, 2, "test_barrel", &barrel_hull, Vec3::new(0.0, 0.6, 0.0));
    let (anvil_e, anvil_id) = item(&mut app, 3, "test_anvil", &anvil_hull, Vec3::new(3.0, 0.6, 0.0));
    // Placed under water and never touched: it stays where it was authored.
    let (sunk_e, sunk_id) = item(&mut app, 4, "test_crate", &crate_hull, Vec3::new(0.0, -1.5, 5.0));
    let sunk_at = world(&app).pose(sunk_id).unwrap().pos;
    for id in [crate_id, barrel_id, anvil_id] {
        wake(&mut app, id);
    }
    run(&mut app, 12.0);

    for id in [crate_id, barrel_id, anvil_id, sunk_id] {
        assert!(y(&app, id).is_finite());
    }
    let (crate_share, crate_density) = submerged(&app, crate_e);
    let (barrel_share, barrel_density) = submerged(&app, barrel_e);
    println!("crate: rho {crate_density:.1}, share {crate_share:.3}; barrel: rho {barrel_density:.1}, share {barrel_share:.3}, y {:.3}", y(&app, barrel_id));
    assert!(close(Some(crate_density), 400.0));
    assert!(close(Some(barrel_density), 90.0 / pontoon_volume(&app, barrel_e)), "the record's 90 kg, not the 60 kg clamp");
    assert!(close(world(&app).mass(barrel_id), 60.0), "simulated at the clamp");
    // Floating at their density's draft (the clamped mass would give the barrel 60 / V ~ 0.27).
    assert!((crate_share - 0.4).abs() < 0.05, "crate share {crate_share}");
    assert!((barrel_share - barrel_density / 1000.0).abs() < 0.05, "barrel share {barrel_share}");

    assert!(close(floater(&app, anvil_e).unwrap().bodies[0].density, 50.0 / pontoon_volume(&app, anvil_e)));
    let anvil_y = y(&app, anvil_id);
    assert!((anvil_y - f64::from(BED_TOP + 0.15)).abs() < 0.05, "the anvil rests on the bed: {anvil_y}");

    assert!(floater(&app, sunk_e).is_none(), "never woke: no floater");
    assert_eq!(world(&app).pose(sunk_id).unwrap().pos, sunk_at);
    assert_eq!(world(&app).is_sleeping(sunk_id), Some(true));
}

/// The dev ball (`V`, `mw_walkers_bevy` physics.rs `throw_ball`): 3 kg, r 0.12 m, inserted awake.
fn ball(app: &mut App, ws: &WorldspaceId) -> (Entity, BodyId) {
    let pose = WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::Y));
    let ball = BodyDesc::new(BodyKind::Dynamic { asleep: false }, pose, ShapeRef::Sphere(0.12), Layer::PROP);
    let id = app.world_mut().resource_mut::<Physics>().insert(ws, &BodyDesc { mass: Some(3.0), ccd: true, ..ball });
    (app.world_mut().spawn(PhysicsBody { worldspace: ws.clone(), id }).id(), id)
}

#[test]
fn a_thrown_ball_floats_at_its_mass() {
    let mut app = app(&exterior());
    let (e, id) = ball(&mut app, &exterior());
    run(&mut app, 10.0);
    let f = floater(&app, e).expect("a floater on the ball");
    assert_eq!(f.bodies[0].density, None, "no record: its mass over its volume");
    let rest = y(&app, id);
    assert!(rest.abs() < 0.12, "floats with its centre near the surface: {rest}");
}

#[test]
fn no_floaters_where_the_query_has_no_water() {
    let interior = WorldspaceId::new("test_interior");
    let mut app = app(&interior);
    let (e, _) = ball(&mut app, &interior);
    run(&mut app, 2.0);
    assert!(floater(&app, e).is_none());
}

/// IP-2: in a flooded interior (its pool at 2 m, IP-1) a woken crate gets a floater and floats at
/// its density's draft on the interior's level: weightless at 400 kg/m3, 0.4 of its 0.6 m under,
/// its centre 0.06 m over the level.
#[test]
fn a_woken_item_floats_in_a_flooded_interior() {
    let (room, water) = crate::water::flooded_interior("flooded cave", 2.0);
    let mut app = app_over(&room, water);
    let (e, id) = item_in(&mut app, &room, 1, "test_crate", &cooked_box(0.6), Vec3::new(0.0, 2.6, 0.0));
    app.world_mut().resource_mut::<Physics>().world_mut(&room).unwrap().wake(id);
    run(&mut app, 12.0);
    let f = floater(&app, e).expect("a floater in the interior");
    assert!(close(f.bodies[0].density, 400.0));
    let rest = app.world().resource::<Physics>().world(&room).unwrap().pose(id).unwrap().pos.to_f64().y;
    println!("interior crate rests at y {rest:.3}");
    assert!((rest - 2.06).abs() < 0.05, "floats on the interior's level: {rest}");
}

// --- BY-7: corpses ------------------------------------------------------------------------------

struct Walk(sf_anim::Clip);

impl CompileSource for Walk {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, sf_anim::Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
    fn profile(&mut self) -> Result<Option<sf_anim::RigProfile>, String> {
        detect_profile(&biped(), &RigHints::default()).map(Some).map_err(|e| e.to_string())
    }
}

/// The fixture biped walking (as `sf_physics_bevy`'s R0 ragdoll test).
pub(crate) fn walk_asset() -> Arc<AnimAsset> {
    let skeleton = biped();
    let src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let rules = ClipRules { looping: Looping::Whole, root_motion: RootMotionRules { mode: RootMotionMode::Drive, ..RootMotionRules::default() }, ..ClipRules::default() };
    let clip = cook_clip(&skeleton, &src, &rules, &CookSettings::default()).unwrap();
    let ron = r#"(profile_limbs: Support, nodes: {"walk": Clip(clip: "walk")}, layers: [(node: "walk")])"#;
    let graph = compile_str("walk", ron, &skeleton, &mut Walk(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// The lake app with animation and a 75 kg biped whose feet are `drop` m over the water, killed the
/// way the game kills (`mw_walkers_bevy` `kill`: the death clip, then the crumpling death ragdoll).
pub(crate) fn corpse_app(drop: f32) -> (App, Entity) {
    let ws = exterior();
    let mut app = App::new();
    app.add_plugins((TimePlugin, PhysicsPlugin::default(), SfAnimPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / HZ)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .insert_resource(PhysicsFocus(Some(WorldPos::ORIGIN)))
        .insert_resource(Water { world: lake(&ws), time: 0.0 });
    add(&mut app, records());
    let asset = walk_asset();
    let profile = detect_profile(&asset.skeleton, &RigHints::default()).unwrap();
    let def = Arc::new(cook(&asset.skeleton, &profile, &CookParams { total_mass: Some(75.0), ..CookParams::default() }).unwrap());
    app.insert_resource(RagdollSource(Arc::new(move |_| Some(def.clone()))));
    let bed = WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::Y * (BED_TOP - 0.5)));
    app.world_mut().resource_mut::<Physics>().insert(&ws, &BodyDesc::fixed(bed, ShapeRef::Box(Vec3::new(100.0, 0.5, 100.0)), Layer::STATIC));

    let grid = app.world_mut().spawn(WorldspaceRoot { id: ws, layer: 0 }).id();
    let (cell, t) = sf_world_bevy::to_grid(WorldPos::ORIGIN.offset(Vec3::Y * drop));
    let root = app.world_mut().spawn((cell, t, ChildOf(grid))).id();
    let body = app
        .world_mut()
        .spawn((Transform::IDENTITY, Animator::new(asset.clone()), AnimLod::forced(AnimTier::A0), AnimRootMotion { apply: true, ..Default::default() }, ChildOf(root)))
        .id();
    let world = app.world_mut();
    let mut commands = world.commands();
    spawn_rig(&mut commands, body, &asset.skeleton);
    world.flush();
    app.world_mut().entity_mut(body).insert(Ragdoll { skeleton: "biped".into(), delay: 0.4, mode: RagdollMode::Death { crumple: true } });
    app.update();
    (app, body)
}

#[test]
fn a_corpse_dropped_in_deep_water_sinks_and_settles_on_the_bed() {
    let (mut app, body) = corpse_app(0.5);
    run(&mut app, 120.0);

    let f = floater(&app, body).expect("the corpse floats").clone();
    assert!(app.world().get::<CorpseFloater>(body).is_some());
    let w = world(&app);
    let ragdolls = app.world().resource::<Ragdolls>();
    let (_, _, instance) = ragdolls.iter().find(|(e, ..)| *e == body).expect("a live ragdoll");
    assert_eq!(f.bodies.len(), instance.bodies.len(), "every bone floats");
    assert!(f.bodies.iter().all(|b| b.density == Some(CORPSE_DENSITY.default_value())));
    for &id in &instance.bodies {
        let p = w.pose(id).unwrap().pos.to_f64();
        assert!(p.is_finite(), "bone {id:?} at {p}");
        assert!(p.y > f64::from(BED_TOP), "bone {id:?} through the bed: {p}");
    }
    // The torso: the heaviest bone.
    let torso = *instance.bodies.iter().max_by(|a, b| w.mass(**a).unwrap().total_cmp(&w.mass(**b).unwrap())).unwrap();
    let torso_y = y(&app, torso);
    let stretch = instance.max_stretch(w);
    let lowest = instance.bodies.iter().map(|&id| y(&app, id)).fold(f64::INFINITY, f64::min);
    let highest = instance.bodies.iter().map(|&id| y(&app, id)).fold(f64::NEG_INFINITY, f64::max);
    let speed = instance.bodies.iter().map(|&id| w.velocity(id).unwrap().0.length()).fold(0.0_f32, f32::max);
    println!(
        "corpse: torso y {torso_y:.3}, bones {lowest:.3}..{highest:.3}, fastest {speed:.3} m/s, joint stretch {stretch:.4} m, {} bones",
        instance.bodies.len()
    );
    // Sanity (CONTRIBUTING "Tests"): sank (every bone under the surface, the torso near the 3 m bed),
    // came to rest, joints held.
    assert!(highest < 0.0, "every bone under the surface: highest {highest}");
    assert!(torso_y < f64::from(BED_TOP) + 0.6, "the torso lies on the bed: {torso_y}");
    assert!(speed < 0.3, "settled: fastest bone {speed} m/s");
    assert!(stretch < 0.05, "joint error {stretch}");

    // The ragdoll goes (the corpse is removed): so does its floater.
    app.world_mut().entity_mut(body).remove::<Ragdoll>();
    run(&mut app, 0.1);
    assert!(floater(&app, body).is_none() && app.world().get::<CorpseFloater>(body).is_none());
}
