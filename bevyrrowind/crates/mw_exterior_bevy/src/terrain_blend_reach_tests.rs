//! TR-BL1 is reachable (superfargoth terrain.md "Object-terrain blending"): the last bake's statics at the corner of Suran
//! the scene `terrain-blend` looks at, streamed headless as the game streams them, carry the ground blend where they must
//! (wall, trees, rocks), not where they must not (the thin signpost), and a rule line or a changed minimum height re-flags
//! them live; the scene's camera stands above the ground and has them in view.
//!
//! `cargo test -p mw_exterior_bevy --lib terrain_blend_reach -- --ignored --nocapture`: needs an install and its bake.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bevy::asset::AssetPlugin;
use bevy::mesh::MeshPlugin;
use bevy::pbr::MeshFlags;
use bevy::pbr::gpu_instance_batch::GpuBatchedMesh3d;
use bevy::prelude::*;
use glam::DVec3;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use sf_coords::WorldPos;
use sf_model_bevy::{BAKED_SOURCE, BakedManifest, baked_source};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_scene_bevy::{SceneConfig, ScenePlugin, SceneSpaces};
use sf_tunables_bevy::sf_tunables::SetBy;
use sf_tunables_bevy::{SetTunable, TunablesPlugin};
use sf_world::bake::BakedIndex;
use sf_world::{Partition, RingRadii};
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{ActiveWorldspace, Streaming, StreamingAnchor, StreamingConfig, WorldIndexSource, WorldStreamingPlugin, WorldspaceRegistry, to_grid};

/// The corner, render x and z (m).
const PLACE: (f64, f64) = (798.0, 795.0);
const WALL: &str = "ex_hlaalu_wall_curve_01";
const TREE: &str = "flora_tree_02";
const ROCK: &str = "terrain_rock_ai_";
const SIGNPOST: &str = "furn_de_signpost_04";

/// The file name of a model path, without its extension.
fn stem(model: &str) -> &str {
    model.rsplit('/').next().unwrap_or(model).trim_end_matches(".nif")
}

/// Every model the resident batches draw, with whether its ranges blend (all ranges of a model must agree).
fn flags(app: &mut App) -> BTreeMap<String, bool> {
    let mut model_of = BTreeMap::new();
    for chain in app.world().resource::<SceneSpaces>().0.values().flat_map(|s| &s.chains).flatten() {
        for id in chain.level_ids() {
            model_of.insert(id, chain.model.clone());
        }
    }
    let mut out: BTreeMap<String, bool> = BTreeMap::new();
    let mut batches = app.world_mut().query::<&GpuBatchedMesh3d>();
    for range in batches.iter(app.world()).flat_map(|b| &b.ranges) {
        let model = stem(&model_of[&range.mesh.id()]).to_owned();
        assert_eq!(range.flags & !MeshFlags::TERRAIN_BLEND.bits(), MeshFlags::SURFACE_GROWTH.bits(), "{model}: no other bit");
        let blends = range.flags & MeshFlags::TERRAIN_BLEND.bits() != 0;
        assert_eq!(*out.entry(model.clone()).or_insert(blends), blends, "{model}: its ranges disagree");
    }
    out
}

/// An empty record set that knows the rule kind.
fn rule_db() -> RecordDb {
    let mut db = RecordDb::new();
    sf_world::terrain_blend::register_kinds(&mut db).unwrap();
    db
}

#[test]
#[ignore = "needs a Morrowind install and its bake; proves TR-BL1's flags on the real statics"]
fn the_corner_s_statics_carry_the_blend_and_a_live_rule_or_height_changes_it() {
    let Some(bake) = mw_testkit::bake() else { return };
    let ext = mw_bake::world::exterior();
    let manifest = Arc::new(bake.manifest.clone());
    let mut extensions = BTreeMap::from([("mesh.cook".to_owned(), mw_bake::SFMESH_EXT.to_owned())]);
    extensions.extend(sf_scene_bevy::baked_extensions());
    let mut config = StreamingConfig::default();
    config.scheduler.rings.near = RingRadii::new(40.0, 60.0);
    config.scheduler.rings.active = RingRadii::new(20.0, 30.0);
    config.scheduler.rings.far = RingRadii::new(60.0, 80.0);

    let mut app = App::new();
    app.register_asset_source(BAKED_SOURCE, baked_source(bake.store.clone(), BakedManifest::new((*manifest).clone()), extensions));
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), MeshPlugin, TunablesPlugin))
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .add_plugins(WorldStreamingPlugin { config })
        .add_plugins(ScenePlugin { config: SceneConfig { enabled: true, worldspaces: Some(vec![ext.clone()]), ..default() } })
        .add_plugins(mw_environment_bevy::terrain_blend::TerrainBlendRecords(None))
        .insert_resource(WorldIndexSource(Arc::new(BakedIndex::new(bake.store.clone(), manifest.clone()))))
        .insert_resource(ActiveWorldspace(Some(ext.clone())));
    app.finish();
    app.cleanup();
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ext).root;
    let at = WorldPos::from_f64(DVec3::new(PLACE.0, 20.0, PLACE.1));
    let (cell, transform) = to_grid(at);
    app.world_mut().spawn((cell, transform, StreamingAnchor::visual(), FloatingOrigin, ChildOf(root)));
    app.world_mut().spawn((cell, transform, StreamingAnchor::gameplay(), ChildOf(root)));
    app.world_mut().resource_mut::<Streaming>().begin_burst();

    let cell = Partition::STREAMING.cell_of(at);
    let resident = |app: &App| {
        let spaces = &app.world().resource::<SceneSpaces>().0;
        spaces.get(&ext).is_some_and(|s| s.tables.contains_key(&cell) && s.loading.is_empty())
    };
    let mut frames = 0;
    while !(resident(&app) && app.world().resource::<Streaming>().is_idle()) {
        app.update();
        std::thread::sleep(Duration::from_millis(1));
        frames += 1;
        assert!(frames < 60_000, "the corner never streamed in");
    }
    let stock = flags(&mut app);
    let (on, off): (Vec<_>, Vec<_>) = stock.iter().partition(|(_, b)| **b);
    println!("{} models blend, {} do not: {:?}", on.len(), off.len(), off.iter().map(|m| m.0).collect::<Vec<_>>());
    assert!(stock[WALL], "the Hlaalu wall blends");
    assert!(stock[TREE], "the tree blends");
    let rocks: Vec<_> = stock.iter().filter(|(m, _)| m.starts_with(ROCK)).collect();
    assert!(rocks.len() >= 3 && rocks.iter().all(|r| *r.1), "the rocks blend: {rocks:?}");
    assert!(!stock[SIGNPOST], "the thin signpost does not");

    // A rule line, as a saved record file: it clears the wall and passes the signpost, and touches nothing else.
    let mut db = rule_db();
    let src = db.add_source("test", &[]);
    let text = format!(
        r#"[define(kind: "sf.terrain.blend_rule", id: "a", value: (model: "*/{WALL}.nif", blend: false)),
            define(kind: "sf.terrain.blend_rule", id: "b", value: (model: "*/{SIGNPOST}.nif", blend: true))]"#
    );
    let out = apply_record_file(&mut db, src, &text, RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let reload = |app: &mut App, db| {
        app.insert_resource(LiveRecords(Arc::new(db)));
        app.world_mut().write_message(RecordsChanged { files: Vec::new(), errors: Vec::new() });
        app.update();
    };
    reload(&mut app, db);
    let mut want = stock.clone();
    want.insert(WALL.into(), false);
    want.insert(SIGNPOST.into(), true);
    assert_eq!(flags(&mut app), want, "the rules decide for the models they name, live");
    reload(&mut app, rule_db());
    assert_eq!(flags(&mut app), stock, "without the rules the height decides again");

    // The minimum height through the tunable store: under the signpost's 0.2 m it blends, at the top nothing low does.
    let set = |app: &mut App, v: &str| {
        app.world_mut().write_message(SetTunable::new("terrain.blend.min_height_m", v, SetBy::Console));
        app.update();
        app.update();
    };
    set(&mut app, "0");
    assert!(flags(&mut app).values().all(|b| *b), "at 0 m everything blends");
    set(&mut app, "5");
    let high = flags(&mut app);
    assert!(high.values().any(|b| !*b) && high.iter().filter(|(_, b)| !**b).count() > off.len(), "at 5 m the low ones stop: {high:?}");
    set(&mut app, "0.5");
    assert_eq!(flags(&mut app), stock);
}

// ---- the scene's camera ----

use sf_scene::StaticCellTableView;
use sf_scene::bake::{CELLS_STEP, parse_cell_subject};
use sf_terrain_bevy::sf_terrain::bake::BakedTerrain;
use sf_terrain_bevy::sf_terrain::{ResidentTile, TerrainHeights};

/// One placed part of the bake near the camera: its model, where it sits (render metres), its bounding sphere radius and
/// its model's own height (m).
pub(crate) struct Placed {
    model: String,
    at: DVec3,
    pub(crate) centre: DVec3,
    pub(crate) radius: f32,
    height_m: f32,
}

/// The baked ground and what the bake places within `reach` metres (horizontally) of `centre`.
pub(crate) struct Corner {
    pub(crate) heights: TerrainHeights,
    pub(crate) placed: Vec<Placed>,
}

impl Corner {
    pub(crate) fn load(bake: &mw_testkit::Baked, centre: DVec3, reach: f64) -> Self {
        let ext = mw_bake::world::exterior();
        let baked = BakedTerrain::new(bake.store.clone(), &bake.manifest, ext.clone());
        let mut heights = TerrainHeights::default();
        for c in baked.tiles().into_iter().filter(|c| c.level == 0) {
            let product = baked.tile(c).expect("tile listed but missing").expect("tile decodes");
            heights.insert(Arc::new(ResidentTile { tile: product.height_tile(), bounds: product.bounds }));
        }
        // Each model's height over its parts, as the game's flag decision reads it.
        let mut model_h: BTreeMap<String, (f32, f32)> = BTreeMap::new();
        for (key, digest) in bake.manifest.products.iter().filter(|(k, _)| k.step == sf_scene::CHAINS_STEP) {
            let Some((model, _)) = sf_scene::bake::parse_chain_subject(&key.subject) else { continue };
            let Ok(bytes) = bake.store.get(digest) else { continue };
            let Ok(sf_model::Cooked::Static(m)) = sf_model::Cooked::from_bytes(&bytes) else { continue };
            let e = model_h.entry(model.to_owned()).or_insert((f32::INFINITY, f32::NEG_INFINITY));
            *e = (e.0.min(m.bounds.min[1]), e.1.max(m.bounds.max[1]));
        }
        let mut placed = Vec::new();
        for (key, digest) in bake.manifest.products.iter().filter(|(k, _)| k.step == CELLS_STEP) {
            if parse_cell_subject(&key.subject).is_none_or(|(ws, _)| ws != ext) {
                continue;
            }
            let Ok(bytes) = bake.store.get(digest) else { continue };
            let Ok(view) = StaticCellTableView::parse(&bytes) else { continue };
            let origin = WorldPos::new(view.origin_cell(), Vec3::ZERO).to_f64();
            for i in view.instances() {
                let t = i.affine().translation;
                let at = origin + DVec3::new(f64::from(t.x), f64::from(t.y), f64::from(t.z));
                if (at.x - centre.x).hypot(at.z - centre.z) > reach {
                    continue;
                }
                let Some((model, _)) = view.chain_source(i.chain) else { continue };
                let (lo, hi) = model_h.get(model).copied().unwrap_or((0.0, 0.0));
                let c = i.sphere.center;
                placed.push(Placed { model: stem(model).to_owned(), at, centre: origin + DVec3::new(f64::from(c.x), f64::from(c.y), f64::from(c.z)), radius: i.sphere.radius, height_m: hi - lo });
            }
        }
        // One row per placement: its parts share the place, the largest part stands for it.
        placed.sort_by(|a, b| (&a.model, a.at.x, a.at.z, -a.radius).partial_cmp(&(&b.model, b.at.x, b.at.z, -b.radius)).unwrap());
        placed.dedup_by(|b, a| a.model == b.model && a.at == b.at);
        Self { heights, placed }
    }

    pub(crate) fn ground(&self, x: f64, z: f64) -> Option<f64> {
        self.heights.height(WorldPos::from_f64(DVec3::new(x, 0.0, z))).map(f64::from)
    }
}

/// The game's vertical field of view is 70 degrees (`exterior.rs` camera); the check keeps well inside it, on a 16:9 screen.
const HALF_WIDE: f64 = 45.0;
const HALF_HIGH: f64 = 30.0;

/// The scene `name`'s `camera:` line, eye and target in render metres, a `+h` height above the baked ground.
pub(crate) fn scene_camera(name: &str, ground: &dyn Fn(f64, f64) -> f64) -> (DVec3, DVec3) {
    let text = mw_base::GAME.text("scenes.ron");
    let at = text.find(&format!("name: \"{name}\"")).expect("the scene");
    let entry = &text[at..text[at..].find("        ),").expect("entry end") + at];
    let raw = entry.split("camera: \"").nth(1).and_then(|c| c.split('"').next()).expect("a camera");
    let v: Vec<&str> = raw.split(',').map(str::trim).collect();
    assert_eq!(v.len(), 6, "{raw}");
    let point = |x: &str, y: &str, z: &str| {
        let (x, z) = (x.parse::<f64>().unwrap(), z.parse::<f64>().unwrap());
        let y = y.strip_prefix('+').map_or_else(|| y.parse::<f64>().unwrap(), |h| ground(x, z) + h.parse::<f64>().unwrap());
        DVec3::new(x, y, z)
    };
    (point(v[0], v[1], v[2]), point(v[3], v[4], v[5]))
}

/// Whether the segment a-b passes through the sphere.
pub(crate) fn hits(from: DVec3, to: DVec3, centre: DVec3, radius: f64) -> bool { let along = to - from; let t = ((centre - from).dot(along) / along.length_squared()).clamp(0.0, 1.0); (from + along * t).distance(centre) < radius }

#[test]
#[ignore = "needs a Morrowind install and its bake; proves TR-BL1's camera sees the wall, a tree and rocks that blend"]
fn the_scene_s_camera_stands_on_the_ground_and_sees_the_wall_a_tree_and_rocks_that_blend() {
    let Some(bake) = mw_testkit::bake() else { return };
    let corner = Corner::load(bake, DVec3::new(PLACE.0, 0.0, PLACE.1), 60.0);
    let ground = |x: f64, z: f64| corner.ground(x, z).unwrap_or_else(|| panic!("no baked ground at {x},{z}"));
    let (eye, target) = scene_camera("terrain-blend", &ground);
    let h = eye.y - ground(eye.x, eye.z);
    println!("camera eye {eye:.1} target {target:.1}, {h:.2} m above the ground");
    assert!((1.2..=2.2).contains(&h), "eye height: {h}");
    let look = (target - eye).normalize();
    let rules = sf_world::terrain_blend::TerrainBlendRules::default();

    // The cell the scene opens exists (the camera stands in its streamed neighbourhood).
    if let Some(vanilla) = mw_testkit::vanilla() {
        assert!(vanilla.db.iter::<tes3::esp::Cell>().any(|(_, c)| !c.is_interior() && c.name.eq_ignore_ascii_case("Suran")), "cell Suran");
    }

    // In view: a point inside the cone, and the ground between the eye and the point's base does not rise above the line.
    let angles = |p: DVec3| {
        let d = p - eye;
        let yaw = look.x.mul_add(d.z, -(look.z * d.x)).atan2(look.x.mul_add(d.x, look.z * d.z)).to_degrees().abs();
        let pitch = (d.y / d.x.hypot(d.z)).atan().to_degrees();
        let pitch_look = (look.y / (look.x.hypot(look.z))).atan().to_degrees();
        (yaw, pitch - pitch_look)
    };
    let in_view = |p: &Placed| {
        let foot = DVec3::new(p.at.x, ground(p.at.x, p.at.z), p.at.z);
        let (yaw, dp) = angles(foot + DVec3::Y * 0.3);
        let (_, dp_top) = angles(foot + DVec3::Y * f64::from(p.height_m.max(0.5)).min(3.0));
        let far = foot.distance(eye);
        let clear = (1..40).all(|i| {
            let f = f64::from(i) / 40.0;
            let q = eye.lerp(foot + DVec3::Y * 0.3, f);
            q.y > ground(q.x, q.z) + 0.05 || f > 0.95
        });
        let ok = yaw < HALF_WIDE && dp.abs() < HALF_HIGH && dp_top.abs() < HALF_HIGH && far > 2.0 && far < 30.0 && clear;
        println!("  {:<26} at {:6.1},{:6.1} {:4.1} m away yaw {yaw:5.1} pitch {dp:5.1} clear {clear} -> {ok}", p.model, p.at.x, p.at.z, far);
        ok
    };

    // The wall, 5-8 m away.
    let wall = corner.placed.iter().filter(|p| p.model == WALL).find(|p| (5.0..=8.0).contains(&(p.at.x - eye.x).hypot(p.at.z - eye.z)) && in_view(p));
    let wall = wall.expect("a curved wall 5-8 m away is in view");
    assert!(rules.blends(&wall.model, wall.height_m), "the wall blends");
    let walled = DVec3::new(wall.at.x, ground(wall.at.x, wall.at.z), wall.at.z);

    // Nothing large stands between the camera and the wall (trees and rocks are what the check looks at; the signposts
    // and houses are what could hide it).
    let to_wall = walled + DVec3::Y * 1.5;
    for p in corner.placed.iter().filter(|p| p.radius > 1.5 && p.model != WALL && !p.model.starts_with("flora_") && !p.model.starts_with("terrain_rock")) {
        assert!(!hits(eye, to_wall, p.centre, f64::from(p.radius)), "{} at {:.1},{:.1} stands between the camera and the wall", p.model, p.at.x, p.at.z);
    }

    // A tree and at least two rocks that blend.
    let trees: Vec<_> = corner.placed.iter().filter(|p| p.model.starts_with("flora_tree") && rules.blends(&p.model, p.height_m) && in_view(p)).collect();
    let rocks: Vec<_> = corner.placed.iter().filter(|p| p.model.starts_with(ROCK) && rules.blends(&p.model, p.height_m) && in_view(p)).collect();
    println!("in view: the wall at {:.1},{:.1}; trees {:?}; rocks {:?}", wall.at.x, wall.at.z, trees.iter().map(|t| &t.model).collect::<Vec<_>>(), rocks.iter().map(|t| &t.model).collect::<Vec<_>>());
    assert!(!trees.is_empty(), "a tree that blends is in view");
    assert!(rocks.len() >= 2, "two rocks that blend are in view");
}
