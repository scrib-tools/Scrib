//! The impostors' tiles without a GPU: what the batch and the pool end up with, read as the vertex shader reads it, against
//! a direct look at the forest.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_camera::{Camera, PerspectiveProjection, Projection, RenderTargetInfo};
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_image::Image;
use bevy_math::{DVec3, UVec2, Vec3};
use bevy_mesh::Mesh;
use bevy_pbr::StandardMaterial;
use bevy_pbr::gpu_instance_batch::GpuBatchedMesh3d;
use bevy_render::storage::ShaderBuffer;
use bevy_shader::Shader;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_bigworld::{CanopySpecies, Instance, SpeciesDims, SyntheticForest, TileKey, canopy_math};
use sf_coords::{GRID_CELL, WorldPos};
use sf_terrain_bevy::{TerrainCamera, TerrainOrigin};
use sf_tunables_bevy::sf_tunables::SetBy;
use sf_tunables_bevy::{SetTunable, TunablesPlugin};

use crate::blocks::{CLUSTER_BYTES, TreeImpostorBatch};
use crate::impostor::{TreeImpostorParams, TreeImpostors};
use crate::upload::{SLOT_BYTES, SlotUploads, WriteTarget};
use crate::{CanopyForest, CanopyPlugin, NearTreeBatch, NearTreesPlugin, NearTreesStats, TreeImpostorsPlugin, TreeImpostorsStats};

const TILE_M: f32 = 256.0;

fn species(height_m: f32) -> Vec<CanopySpecies> {
    [(height_m, 8.0), (20.0, 6.0)]
        .map(|(height_m, crown_m)| CanopySpecies { dims: SpeciesDims { height_m, crown_m }, albedo: [0.1; 3], rho: 1.5 })
        .into()
}

fn forest(seed: u64, density_per_ha: f32) -> CanopyForest {
    let source =
        SyntheticForest { seed, density_per_ha, species_count: 2, scale: [0.7, 1.3], relief_m: 60.0, relief_wavelength_m: 1700.0 };
    CanopyForest { source: Arc::new(source), species: species(12.0), models: Vec::new() }
}

struct World {
    app: App,
    camera: Entity,
    eye: DVec3,
    /// What the GPU's buffers would hold; what nobody wrote is zero there.
    slots: HashMap<Entity, Vec<u8>>,
    pool: Vec<u8>,
    /// Bytes of trees and of the cards' slots in the last frame.
    sent: [usize; 2],
}

fn world(density_per_ha: f32) -> World {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default(), TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Shader>()
        .init_asset::<ShaderBuffer>()
        .add_plugins((NearTreesPlugin, CanopyPlugin, TreeImpostorsPlugin))
        .insert_resource(forest(9, density_per_ha));
    let mut camera = Camera::default();
    camera.computed.target_info = Some(RenderTargetInfo { physical_size: UVec2::new(1600, 1000), scale_factor: 1.0 });
    let lens = Projection::Perspective(PerspectiveProjection { fov: 1.0, ..PerspectiveProjection::default() });
    let camera = app.world_mut().spawn((camera, lens, TerrainCamera, GlobalTransform::default())).id();
    app.finish();
    app.cleanup();
    let mut w = World { app, camera, eye: DVec3::ZERO, slots: HashMap::new(), pool: Vec::new(), sent: [0; 2] };
    // The far forest takes over between 640 and 1070 m: a few hundred tiles; small pictures.
    for (name, value) in [("aggregate.switch_px", "10"), ("aggregate.end_px", "6"), ("impostor.frames", "4"), ("impostor.frame_px", "16")] {
        w.set(name, value);
    }
    w
}

impl World {
    fn set(&mut self, name: &str, value: &str) {
        self.app.world_mut().write_message(SetTunable::new(format!("bigworld.{name}"), value, SetBy::Console));
        self.update();
    }

    fn update(&mut self) {
        self.app.update();
        let writes = std::mem::take(&mut self.app.world_mut().resource_mut::<SlotUploads>().0);
        self.sent = [0; 2];
        let batches = self.batches::<GpuBatchedMesh3d>();
        self.slots.retain(|batch, _| batches.contains(batch));
        for w in writes {
            let first = usize::try_from(w.offset).expect("small");
            let bytes = match w.target {
                WriteTarget::Batch(batch) => {
                    let world = self.app.world();
                    let capacity = world.get::<GpuBatchedMesh3d>(batch).expect("a batch").max_capacity as usize;
                    self.sent[1] += if world.get::<TreeImpostorBatch>(batch).is_some() { w.bytes.len() } else { 0 };
                    let slots = self.slots.entry(batch).or_default();
                    slots.resize(capacity * SLOT_BYTES, 0);
                    slots
                }
                WriteTarget::Buffer(_) => {
                    self.sent[0] += w.bytes.len();
                    self.pool.resize(self.pool.len().max(first + w.bytes.len()), 0);
                    &mut self.pool
                }
            };
            bytes[first..first + w.bytes.len()].copy_from_slice(&w.bytes);
        }
    }

    fn stats(&self) -> TreeImpostorsStats {
        *self.app.world().resource::<TreeImpostorsStats>()
    }

    fn settle(&mut self) {
        for _ in 0..20_000 {
            self.update();
            let near = self.app.world().resource::<NearTreesStats>();
            let near = near.complete || !self.app.world().resource::<crate::NearTreesSettings>().enabled;
            if near && self.stats().complete {
                return self.update();
            }
            std::thread::sleep(std::time::Duration::from_micros(100));
        }
        panic!("never complete: {:?}", self.stats());
    }

    fn place(&mut self, eye: DVec3, origin: WorldPos) {
        self.eye = eye;
        self.app.insert_resource(TerrainOrigin(origin));
        let at = Transform::from_translation((eye - origin.to_f64()).as_vec3());
        self.app.world_mut().entity_mut(self.camera).insert(GlobalTransform::from(at));
    }

    fn batches<C: bevy_ecs::component::Component>(&mut self) -> Vec<Entity> {
        let world = self.app.world_mut();
        world.query_filtered::<Entity, With<C>>().iter(world).collect()
    }

    fn params(&self) -> TreeImpostorParams {
        self.app.world().resource::<TreeImpostors>().cards.as_ref().expect("pictures").params
    }

    /// The active slots of the batches with a `C`: their place in the world, tag.
    fn active<C: bevy_ecs::component::Component>(&mut self) -> Vec<(DVec3, u32)> {
        let zero = self.app.world().resource::<TerrainOrigin>().0.to_f64();
        let mut out = Vec::new();
        for batch in self.batches::<C>() {
            for slot in self.slots.get(&batch).into_iter().flat_map(|bytes| bytes.as_chunks::<SLOT_BYTES>().0) {
                let word = |i: usize| u32::from_le_bytes([0, 1, 2, 3].map(|b| slot[4 * i + b]));
                let f = |i: usize| f64::from(f32::from_bits(word(i)));
                if word(12) == 1 {
                    out.push((zero + DVec3::new(f(3), f(7), f(11)), word(13)));
                }
            }
        }
        out
    }

    /// Every tree of the active clusters.
    fn cards(&mut self) -> Vec<Card> {
        let mut out = Vec::new();
        for (middle, place) in self.active::<TreeImpostorBatch>() {
            let first = place as usize * CLUSTER_BYTES;
            let words: Vec<u32> = self.pool[first..].as_chunks::<4>().0.iter().take(CLUSTER_BYTES / 4).map(|b| u32::from_le_bytes(*b)).collect();
            let (low, high) = (f32::from_bits(words[0]), f32::from_bits(words[1]));
            assert!((1..=128).contains(&words[2]), "an active slot without trees");
            for w in words[4..].as_chunks::<4>().0.iter().take(words[2] as usize) {
                #[allow(clippy::cast_precision_loss, reason = "16 bits")]
                let q = [w[0] & 0xffff, w[1] & 0xffff, w[0] >> 16].map(|v| v as f32 / 65_535.0);
                let foot = Vec3::new((q[0] - 0.5) * TILE_M, low + q[1] * (high - low), (q[2] - 0.5) * TILE_M);
                #[allow(clippy::cast_possible_truncation, reason = "16 bits")]
                out.push((middle + foot.as_dvec3(), (w[2] >> 16) as u16));
            }
        }
        out.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
        out
    }
}

/// A card's foot and its tree's seed.
type Card = (DVec3, u16);

/// Places are kept in steps of 4 mm across a tile, slots in f32 metres of the render origin: a centimetre holds both.
const NEAR_ENOUGH: f64 = 0.01;

/// The card of a tree at `at`, in `cards` sorted by x.
fn find(cards: &[Card], at: DVec3, seed: u16) -> Option<usize> {
    let first = cards.partition_point(|c| c.0.x < at.x - NEAR_ENOUGH);
    (first..cards.len()).take_while(|i| cards[*i].0.x <= at.x + NEAR_ENOUGH).find(|i| cards[*i].1 == seed && cards[*i].0.distance(at) < NEAR_ENOUGH)
}

/// Every tree of the forest within `reach` metres of `eye` on the ground, and more.
fn brute(forest: &CanopyForest, eye: DVec3, reach: f64) -> Vec<(DVec3, Instance)> {
    #[allow(clippy::cast_possible_truncation, reason = "a few tiles")]
    let n = (reach / f64::from(TILE_M)).ceil() as i32 + 1;
    let middle = TileKey::containing(eye.x, eye.z, TILE_M);
    let mut out = Vec::new();
    for (dx, dz) in (-n..=n).flat_map(|x| (-n..=n).map(move |z| (x, z))) {
        let key = TileKey::new(middle.x + dx, middle.z + dz);
        let [x, z] = key.min_corner(TILE_M);
        let mut trees = Vec::new();
        forest.source.tile(key, TILE_M, &mut trees);
        out.extend(trees.into_iter().map(|t| (DVec3::new(x, 0.0, z) + Vec3::from(t.pos).as_dvec3(), t)));
    }
    out
}

/// Every tree that stays is in an active cluster, every card is a tree of the forest and there once, and the share that stays is `keep`.
fn check(w: &mut World, forest: &CanopyForest) {
    let cards = w.cards();
    let reach = w.params().reach;
    let (mut stay, mut mean, mut spread, mut found) = (0.0, 0.0, 0.0, 0);
    for (at, tree) in brute(forest, w.eye, f64::from(reach.y) + f64::from(TILE_M)) {
        #[allow(clippy::cast_possible_truncation, reason = "metres")]
        let keep = canopy_math::keep(at.distance(w.eye) as f32, reach.x, reach.y);
        let stays = canopy_math::rank(tree.seed) < keep;
        let there = find(&cards, at, tree.seed).is_some();
        assert!(there || !stays, "a tree {} m away with {keep} staying has no card", at.distance(w.eye));
        found += usize::from(there);
        if keep < 1.0 {
            stay += f64::from(u8::from(stays));
            mean += f64::from(keep);
            spread += f64::from(keep * (1.0 - keep));
        }
    }
    assert_eq!(found, cards.len(), "cards that are no tree, or twice there");
    assert!(cards.len() > 2000 && cards.len() == w.stats().drawn);
    // Four standard deviations of as many independent draws.
    assert!(mean > 500.0 && (stay - mean).abs() < 4.0 * spread.sqrt(), "{stay} stay, {mean} expected");
}

fn origin_of(eye: DVec3) -> WorldPos {
    let cell = f64::from(GRID_CELL);
    WorldPos::from_f64((eye / cell).round() * cell)
}

#[test]
fn after_any_flight_every_tree_that_stays_is_in_an_active_cluster() {
    let mut w = world(60.0);
    let mut eye = DVec3::new(90_000.0, 60.0, -40_000.0);
    w.place(eye, origin_of(eye));
    w.update();
    assert_eq!((w.batches::<TreeImpostorBatch>().len(), w.stats()), (0, TreeImpostorsStats::default()), "off: nothing");
    w.set("impostor.clusters_per_frame", "20");
    w.set("impostor.enabled", "true");
    let wood = forest(9, 60.0);
    // Along, across, up, a jump farther than everything there is, and back down.
    for step in [(0.0, 0.0, 0.0), (7.0, 0.0, 2.0), (900.0, 20.0, -400.0), (30.0, 500.0, 0.0), (-20_000.0, 0.0, 9000.0), (0.0, -480.0, 700.0)] {
        for _ in 0..10 {
            eye += DVec3::from(step) / 10.0;
            w.place(eye, origin_of(eye));
            w.update();
            assert!(w.sent[0] <= 20 * CLUSTER_BYTES, "{} bytes of trees in a frame", w.sent[0]);
            // Whatever is on the way, no slot shows a place without trees.
            w.cards();
        }
        w.settle();
        check(&mut w, &wood);
        assert_eq!((w.stats().overflow, w.sent, w.stats().upload_bytes), (0, [0; 2], 0), "nothing moves, nothing is written");
    }

    // The origin moves, the camera does not: the same places in the same frame, one write of the slots and none of the trees.
    let before = w.cards();
    let origin = WorldPos::from_f64(origin_of(eye).to_f64() + f64::from(GRID_CELL) * DVec3::new(1.0, 0.0, -2.0));
    w.place(eye, origin);
    w.update();
    assert_eq!(w.sent, [0, w.stats().clusters * SLOT_BYTES]);
    let after = w.cards();
    assert!(after.len() == before.len() && before.iter().all(|(at, seed)| find(&after, *at, *seed).is_some()));
    w.update();
    assert_eq!(w.sent, [0; 2]);

    // Within `update_m` nothing is written and no tree is missing. Up and down: the tiles held go by the ground.
    for step in [DVec3::Y, DVec3::NEG_Y] {
        w.place(eye + step * 15.9, origin);
        w.update();
        assert_eq!(w.sent, [0; 2]);
        check(&mut w, &wood);
    }
    // Along the ground a tile can come or go, on a worker's time.
    for step in [DVec3::X, DVec3::NEG_X, DVec3::NEG_Z, DVec3::ZERO] {
        w.place(eye + step * 15.9, origin);
        w.settle();
        check(&mut w, &wood);
    }
    // Past it, only tiles whose number of clusters changed are written.
    w.place(eye + DVec3::X * 40.0, origin);
    w.update();
    assert!(w.sent[1] > 0 && w.sent[1] < 60 * SLOT_BYTES, "{} bytes of slots", w.sent[1]);
    w.settle();
    check(&mut w, &wood);
    // 0: chosen again with every move.
    w.set("impostor.update_m", "0");
    let all = w.stats().clusters;
    w.place(eye + DVec3::X * 41.0, origin);
    w.settle();
    assert!(w.stats().clusters <= all);
    check(&mut w, &wood);

    w.set("impostor.enabled", "false");
    w.update();
    assert_eq!((w.batches::<TreeImpostorBatch>().len(), w.stats()), (0, TreeImpostorsStats::default()), "off again");
}

#[test]
fn a_full_pool_leaves_out_the_farthest_trees() {
    let mut w = world(60.0);
    let eye = DVec3::new(500.0, 40.0, 700.0);
    w.place(eye, WorldPos::ORIGIN);
    w.set("impostor.enabled", "true");
    w.settle();
    let whole = w.stats();
    w.set("impostor.max_clusters", "64");
    w.settle();
    let full = w.stats();
    assert_eq!((full.clusters, full.complete), (64, true));
    assert!(full.overflow > 0 && full.tiles < whole.tiles, "tiles without room are not placed: {full:?}, all {whole:?}");
    // The first cluster of a tile is there before any of a tile farther away.
    let of = |cards: &[Card]| -> Vec<f64> {
        let mut tiles: Vec<TileKey> = cards.iter().map(|c| TileKey::containing(c.0.x, c.0.z, TILE_M)).collect();
        tiles.sort();
        tiles.dedup();
        tiles.iter().map(|t| t.distance_to(eye.x, eye.z, TILE_M)).collect()
    };
    let cards = w.cards();
    let farthest = of(&cards).into_iter().fold(0.0, f64::max);
    let nearer = (-8..=8).flat_map(|x| (-8..=8).map(move |z| TileKey::new(x, z))).filter(|t| t.distance_to(eye.x, eye.z, TILE_M) < farthest - f64::from(TILE_M));
    // One tile of room: near means in space, over hills of 60 m and an eye 40 m up.
    assert!(nearer.count() <= of(&cards).len() && farthest < 640.0, "{farthest}");
    // The camera walks: the pool goes with it, no slot is left behind.
    for _ in 0..8 {
        w.place(w.eye + DVec3::X * 200.0, WorldPos::ORIGIN);
        w.update();
        w.cards();
    }
    w.settle();
    let away = w.cards().iter().map(|c| c.0.distance(w.eye)).fold(0.0, f64::max);
    assert!(w.stats().clusters == 64 && away < farthest + 3.0 * f64::from(TILE_M), "{away}");
    w.set("impostor.max_clusters", "2048");
    w.settle();
    assert_eq!(w.stats().overflow, 0);
    check(&mut w, &forest(9, 60.0));

    // One cluster a frame.
    w.set("impostor.clusters_per_frame", "1");
    w.place(DVec3::new(30_000.0, 40.0, 0.0), WorldPos::ORIGIN);
    for _ in 0..50 {
        w.update();
        assert!(w.sent[0] <= CLUSTER_BYTES && !w.stats().complete);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(w.stats().clusters > 0);
}

#[test]
fn another_forest_or_look_leaves_no_old_tree() {
    type Change = fn(&mut World, &mut CanopyForest);
    let mut w = world(60.0);
    w.place(DVec3::new(10.0, 90.0, 10.0), WorldPos::ORIGIN);
    w.set("impostor.enabled", "true");
    w.settle();
    let mut now = forest(9, 60.0);
    let changes: [(&str, Change); 7] = [
        ("density", |_, f| *f = forest(9, 30.0)),
        ("place", |_, f| *f = forest(4, 60.0)),
        ("species", |_, f| f.species = species(15.0)),
        ("trunk", |w, _| w.set("stand_in.trunk_width", "0.2")),
        ("frames", |w, _| w.set("impostor.frames", "5")),
        ("frame size", |w, _| w.set("impostor.frame_px", "32")),
        ("pool", |w, _| w.set("impostor.max_clusters", "3000")),
    ];
    for (name, change) in changes {
        let old = w.batches::<TreeImpostorBatch>();
        change(&mut w, &mut now);
        w.app.insert_resource(now.clone());
        w.update();
        assert!(old.iter().all(|b| w.app.world().get_entity(*b).is_err()), "{name}: the old batch is gone at once");
        w.settle();
        assert_eq!(w.batches::<TreeImpostorBatch>().len(), 1, "{name}");
        check(&mut w, &now);
    }
}

/// Every tree is there: as a mesh, or as a whole card. Returns how many near trees are cards for want of a mesh.
fn no_hole(w: &mut World, forest: &CanopyForest) -> usize {
    let mut meshes: Vec<Card> = w.active::<NearTreeBatch>().into_iter().map(|(at, _)| (at, 0)).collect();
    meshes.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let (cards, p) = (w.cards(), w.params());
    let mut alone = 0;
    for (at, tree) in brute(forest, w.eye, 400.0) {
        // As the vertex shader has it.
        #[allow(clippy::cast_possible_truncation, reason = "metres")]
        let away = at.distance(w.eye) as f32;
        let own_end = p.reach.z * forest.species[usize::from(tree.species)].dims.height_m * tree.scale;
        let level = canopy_math::fade_in_level(away, own_end.min(p.fade.y), p.fade.x, p.reach.w);
        // Farther out trees leave for the far forest.
        if away < p.reach.x && find(&meshes, at, 0).is_none() {
            assert!(level == 0 && find(&cards, at, tree.seed).is_some(), "a hole {away} m away, level {level}");
            alone += usize::from(away < own_end);
        }
    }
    alone
}

/// Where the near trees leave some out, or have no tiles yet, the cards stay.
#[test]
fn cards_stay_wherever_a_mesh_is_missing() {
    let mut w = world(100.0);
    let wood = forest(9, 100.0);
    w.place(DVec3::new(300.0, 30.0, 300.0), WorldPos::ORIGIN);
    w.set("impostor.enabled", "true");
    w.settle();
    assert_eq!(no_hole(&mut w, &wood), 0, "no meshes, only cards");
    // One tile after the other, seen in every frame.
    w.set("trees.tiles_in_flight", "1");
    w.set("mesh.enabled", "true");
    let mut waited = 0;
    while !w.app.world().resource::<NearTreesStats>().complete {
        waited += usize::from(no_hole(&mut w, &wood) > 0);
        std::thread::sleep(std::time::Duration::from_micros(200));
        w.update();
    }
    assert!(waited > 0, "some frame had fewer tiles than it needs");
    w.settle();
    assert_eq!(no_hole(&mut w, &wood), 0, "a mesh wherever one belongs");
    let drawn = w.app.world().resource::<NearTreesStats>().drawn;
    assert!(drawn > 400);
    // The cap, standing and walking.
    w.set("mesh.max_instances", "256");
    assert_eq!(no_hole(&mut w, &wood), drawn - 256);
    for _ in 0..5 {
        w.place(w.eye + DVec3::new(0.8, 0.0, 0.3), WorldPos::ORIGIN);
        w.update();
        assert!(no_hole(&mut w, &wood) > 0);
    }
    w.set("mesh.enabled", "false");
    no_hole(&mut w, &wood);
}

/// `cargo test -p sf_bigworld_bevy --lib frame_time -- --ignored --nocapture`
#[test]
#[ignore = "measurement: main thread time of the impostors' tiles at 400 trees a hectare, High"]
fn frame_time() {
    let mut w = world(400.0);
    // The change-over of an 8 m crown at 960 lines: 2.2 to 4.4 km.
    w.set("aggregate.switch_px", "2.89");
    w.set("aggregate.end_px", "1.45");
    w.set("trees.tiles_in_flight", "64");
    let mut eye = DVec3::new(0.0, 60.0, 0.0);
    w.place(eye, WorldPos::ORIGIN);
    let frames = |w: &mut World, eye: &mut DVec3, step: DVec3| {
        let mut ms: Vec<f64> = (0..200)
            .map(|_| {
                *eye += step;
                w.place(*eye, origin_of(*eye));
                let start = std::time::Instant::now();
                w.app.update();
                let took = start.elapsed().as_secs_f64() * 1e3;
                w.app.world_mut().resource_mut::<SlotUploads>().0.clear();
                took
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        (ms[100], ms[199])
    };
    let off = frames(&mut w, &mut eye, DVec3::X);
    w.set("impostor.enabled", "true");
    let start = std::time::Instant::now();
    w.settle();
    println!("filled in {:.2} s: {:?}", start.elapsed().as_secs_f64(), w.stats());
    let still = frames(&mut w, &mut eye, DVec3::ZERO);
    let flying = frames(&mut w, &mut eye, DVec3::X);
    println!("whole frame, ms (median, worst of 200): off {off:.3?}, still {still:.3?}, 1 m a frame {flying:.3?}");
}
