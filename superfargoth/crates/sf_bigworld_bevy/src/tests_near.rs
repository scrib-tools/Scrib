//! The near trees without a GPU: the slots the batches end up with are the trees a direct look finds.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_camera::{Camera, PerspectiveProjection, Projection, RenderTargetInfo};
use bevy_ecs::entity::Entity;
use bevy_math::{DVec3, UVec2};
use bevy_mesh::Mesh;
use bevy_pbr::StandardMaterial;
use bevy_pbr::gpu_instance_batch::{GpuBatchInstanceFade, GpuBatchedMesh3d};
use bevy_shader::Shader;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_bigworld::{CanopySpecies, SpeciesDims, SyntheticForest, TileKey, ViewScale};
use sf_coords::{GRID_CELL, WorldPos};
use sf_terrain_bevy::{TerrainCamera, TerrainOrigin};
use sf_tunables_bevy::sf_tunables::SetBy;
use sf_tunables_bevy::{SetTunable, TunablesPlugin};

use crate::upload::{SLOT_BYTES, SlotUploads, WriteTarget};
use crate::{CanopyForest, NearTreesPlugin, NearTreesStats};

const TILE_M: f32 = 256.0;

fn species() -> Vec<CanopySpecies> {
    [(12.0, 8.0), (20.0, 6.0)]
        .map(|(height_m, crown_m)| CanopySpecies { dims: SpeciesDims { height_m, crown_m }, albedo: [0.1; 3], rho: 1.5 })
        .into()
}

pub(crate) fn forest(density_per_ha: f32) -> CanopyForest {
    let source = SyntheticForest {
        seed: 9,
        density_per_ha,
        species_count: 2,
        scale: [0.7, 1.3],
        relief_m: 30.0,
        relief_wavelength_m: 700.0,
    };
    CanopyForest { source: Arc::new(source), species: species(), models: Vec::new() }
}

/// What the GPU's buffers would hold.
#[derive(Default)]
struct Slots(HashMap<Entity, Vec<u8>>);

pub(crate) struct World {
    pub app: App,
    camera: Entity,
    gpu: Slots,
}

pub(crate) fn world() -> World {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default(), TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Shader>()
        .add_plugins(NearTreesPlugin)
        .insert_resource(forest(100.0));
    let mut camera = Camera::default();
    camera.computed.target_info = Some(RenderTargetInfo { physical_size: UVec2::new(1600, 1000), scale_factor: 1.0 });
    let lens = Projection::Perspective(PerspectiveProjection { fov: 1.0, ..PerspectiveProjection::default() });
    let camera = app.world_mut().spawn((camera, lens, TerrainCamera, GlobalTransform::default())).id();
    app.finish();
    app.cleanup();
    let mut w = World { app, camera, gpu: Slots::default() };
    w.set("bigworld.mesh.update_m", "0");
    w
}

impl World {
    pub fn set(&mut self, name: &str, value: &str) {
        self.app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        self.update();
    }

    pub fn update(&mut self) {
        self.app.update();
        let writes = std::mem::take(&mut self.app.world_mut().resource_mut::<SlotUploads>().0);
        for w in writes {
            let WriteTarget::Batch(batch) = w.target else { panic!("near trees write slots only") };
            let capacity = self.app.world().get::<GpuBatchedMesh3d>(batch).expect("a batch").max_capacity as usize;
            // Garbage where nothing was written.
            let slots = self.gpu.0.entry(batch).or_default();
            slots.resize(capacity * SLOT_BYTES, 0xff);
            let first = usize::try_from(w.offset).expect("small");
            slots[first..first + w.bytes.len()].copy_from_slice(&w.bytes);
        }
    }

    pub fn stats(&self) -> NearTreesStats {
        *self.app.world().resource::<NearTreesStats>()
    }

    pub fn settle(&mut self) {
        for _ in 0..5000 {
            self.update();
            if self.stats().complete {
                return self.update();
            }
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
        panic!("never complete: {:?}", self.stats());
    }

    pub fn place(&mut self, eye: DVec3, origin: WorldPos) {
        self.app.insert_resource(TerrainOrigin(origin));
        let at = Transform::from_translation((eye - origin.to_f64()).as_vec3());
        self.app.world_mut().entity_mut(self.camera).insert(GlobalTransform::from(at));
    }

    /// World places of the active slots (centimetres) with their scale (thousandths), sorted.
    pub fn drawn(&self) -> Vec<[i64; 4]> {
        let mut out: Vec<_> = self.gpu.0.keys().flat_map(|batch| self.slots(*batch)).collect();
        out.sort_unstable();
        out
    }

    /// [`Self::drawn`] of one batch, unsorted.
    #[allow(clippy::cast_possible_truncation)]
    pub fn slots(&self, batch: Entity) -> Vec<[i64; 4]> {
        let zero = self.app.world().resource::<TerrainOrigin>().0.to_f64();
        let slots = self.gpu.0.get(&batch).map_or(&[][..], |bytes| bytes.as_chunks::<SLOT_BYTES>().0);
        let active = slots.iter().filter_map(|slot| {
            let word = |i: usize| u32::from_le_bytes([0, 1, 2, 3].map(|b| slot[4 * i + b]));
            let f = |i: usize| f64::from(f32::from_bits(word(i)));
            assert!(word(12) <= 1, "a slot nobody wrote");
            let at = (zero + DVec3::new(f(3), f(7), f(11))) * 100.0;
            let scale = DVec3::new(f(1), f(5), f(9)).length() * 1000.0;
            (word(12) == 1).then(|| [at.x, at.y, at.z, scale].map(|v| v.round() as i64))
        });
        active.collect()
    }

    pub fn batches(&mut self) -> usize {
        let world = self.app.world_mut();
        world.query::<&GpuBatchedMesh3d>().iter(world).count()
    }
}

/// The trees at least `px` tall from `eye`, looked for in every tile that could hold one.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn brute(forest: &CanopyForest, eye: DVec3, px: f32) -> Vec<[i64; 4]> {
    let view = ViewScale::new(1000.0, 1.0);
    let middle = TileKey::containing(eye.x, eye.z, TILE_M);
    let mut out = Vec::new();
    for (dx, dz) in (-5..=5).flat_map(|x| (-5..=5).map(move |z| (x, z))) {
        let key = TileKey::new(middle.x + dx, middle.z + dz);
        let [x, z] = key.min_corner(TILE_M);
        let mut trees = Vec::new();
        forest.source.tile(key, TILE_M, &mut trees);
        for t in trees {
            let at = DVec3::new(x + f64::from(t.pos[0]), f64::from(t.pos[1]), z + f64::from(t.pos[2]));
            let end = view.distance(forest.species[usize::from(t.species)].dims.height_m * t.scale, px);
            if at.distance(eye) < f64::from(end) {
                out.push([at.x * 100.0, at.y * 100.0, at.z * 100.0, f64::from(t.scale) * 1000.0].map(|v| v.round() as i64));
            }
        }
    }
    out.sort_unstable();
    out
}

/// The same trees up to a step of rounding, whatever order rounding left them in.
pub(crate) fn same(got: &[[i64; 4]], want: &[[i64; 4]]) {
    assert_eq!(got.len(), want.len());
    let mut left = want.to_vec();
    for g in got {
        let i = left.iter().position(|w| g.iter().zip(w).all(|(a, b)| (a - b).abs() <= 1));
        left.swap_remove(i.unwrap_or_else(|| panic!("{g:?} is no tree")));
    }
}

#[test]
fn after_any_flight_the_slots_are_the_trees_tall_enough_on_screen() {
    let mut w = world();
    assert!(!w.app.world().resource::<crate::NearTreesSettings>().enabled);
    assert_eq!((w.batches(), w.stats()), (0, NearTreesStats::default()), "off: no batch, no tile");
    w.set("bigworld.mesh.enabled", "true");
    let cell = f64::from(GRID_CELL);
    let mut eye = DVec3::new(90_000.0, 60.0, -40_000.0);
    for (i, step) in [(0.0, 0.0), (3.0, 1.0), (210.0, -40.0), (-900.0, 500.0), (40.0, 700.0)].into_iter().enumerate() {
        // Frames on the way, with tiles still coming in.
        for _ in 0..6 {
            eye += DVec3::new(step.0, 0.0, step.1) / 6.0;
            w.place(eye, WorldPos::from_f64((eye / cell).round() * cell));
            w.update();
        }
        w.settle();
        let want = brute(&forest(100.0), eye, 80.0);
        assert!(want.len() > 200, "{} trees", want.len());
        same(&w.drawn(), &want);
        assert_eq!((w.stats().drawn, w.stats().overflow, w.batches()), (want.len(), 0, 2), "leg {i}");
    }

    // The origin moves, the camera does not: the same places, in the same frame.
    let before = w.drawn();
    w.place(eye, WorldPos::from_f64((eye / cell).round() * cell + DVec3::new(cell, 0.0, -2.0 * cell)));
    w.update();
    same(&w.drawn(), &before);
    w.update();
    assert_eq!(w.stats().upload_bytes, 0, "nothing moved, nothing is written");

    // Fewer trees: the old ones stay until the new ones are placed.
    w.app.insert_resource(forest(40.0));
    w.settle();
    same(&w.drawn(), &brute(&forest(40.0), eye, 80.0));

    // A smaller switch size reaches farther, and the cap drops the farthest.
    w.set("bigworld.mesh.switch_px", "50");
    w.settle();
    let want = brute(&forest(40.0), eye, 50.0);
    same(&w.drawn(), &want);
    w.set("bigworld.mesh.max_instances", "256");
    assert_eq!((w.stats().drawn, w.stats().overflow), (256, want.len() - 256));
    #[allow(clippy::cast_precision_loss)]
    let away = |t: &[i64; 4]| [0, 1, 2].map(|i| (t[i] as f64 / 100.0 - eye[i]).powi(2)).iter().sum::<f64>().sqrt();
    let kept = w.drawn();
    let farthest = kept.iter().map(away).fold(0.0, f64::max);
    let nearer = |m: f64| want.iter().filter(|t| away(t) < farthest + m).count();
    assert!(nearer(-0.05) < 256 && nearer(0.05) >= 256, "the nearest are kept");

    w.set("bigworld.mesh.enabled", "false");
    w.update();
    assert_eq!((w.batches(), w.stats()), (0, NearTreesStats::default()));
}

#[test]
fn the_other_settings_reach_the_trees() {
    let mut w = world();
    w.place(DVec3::new(10.0, 40.0, 10.0), WorldPos::ORIGIN);
    w.set("bigworld.mesh.enabled", "true");
    w.settle();
    let material = |w: &World| {
        let assets = w.app.world().resource::<bevy_asset::Assets<StandardMaterial>>();
        assets.iter().map(|(_, m)| m.perceptual_roughness).fold(0.0, f32::max)
    };
    assert!((material(&w) - 0.95).abs() < 1e-6);
    w.set("bigworld.canopy.roughness", "0.4");
    assert!((material(&w) - 0.4).abs() < 1e-6);

    // The camera may move this far before the trees are picked again.
    w.set("bigworld.mesh.update_m", "5");
    for (x, written) in [(14.0, false), (16.0, true), (20.0, false)] {
        w.place(DVec3::new(x, 40.0, 10.0), WorldPos::ORIGIN);
        w.update();
        assert_eq!(w.stats().upload_bytes > 0, written, "at {x}");
    }

    // How many tiles are placed at once: with one, one more a frame at most.
    w.set("bigworld.trees.tiles_in_flight", "1");
    w.app.insert_resource(forest(100.0));
    w.update();
    assert!(!w.stats().complete);
    w.settle();

    // The trunk's width and colour, and the tile's edge, make everything anew.
    for (name, value) in [
        ("bigworld.stand_in.trunk_width", "0.2"),
        ("bigworld.stand_in.trunk_albedo", "0.5,0.4,0.3"),
        ("bigworld.tile_m", "128"),
    ] {
        let world = w.app.world_mut();
        let before: Vec<Entity> = world.query_filtered::<Entity, bevy_ecs::query::With<GpuBatchedMesh3d>>().iter(world).collect();
        w.set(name, value);
        w.settle();
        assert!(before.iter().all(|e| w.app.world().get_entity(*e).is_err()) && w.batches() == 2, "{name}");
    }
}

/// With `bigworld.mesh.fade_out` the same trees are drawn; the ones near their end are in batches of their own, each with the
/// distances between which its impostor comes in.
#[test]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, reason = "centimetres of a few hundred metres")]
fn a_tree_leaves_over_the_band_its_impostor_comes_in_over() {
    let mut w = world();
    let eye = DVec3::new(900.0, 60.0, -400.0);
    w.place(eye, WorldPos::ORIGIN);
    w.set("bigworld.mesh.enabled", "true");
    w.set("bigworld.mesh.update_m", "2");
    w.settle();
    let whole = w.drawn();
    assert_eq!(w.batches(), 2);
    for band in [0.1_f32, 0.4] {
        w.set("bigworld.fade_band", &band.to_string());
        w.set("bigworld.mesh.fade_out", "true");
        w.settle();
        same(&w.drawn(), &whole);
        assert_eq!(w.batches(), 4);
        let world = w.app.world_mut();
        let fading: Vec<Entity> = world.query_filtered::<Entity, bevy_ecs::query::With<GpuBatchInstanceFade>>().iter(world).collect();
        assert_eq!(fading.len(), 2);
        let (mut tagged, mut later) = (0, 0);
        for batch in w.gpu.0.keys().copied().collect::<Vec<_>>() {
            let fades = fading.contains(&batch);
            let tags: Vec<u32> = w.gpu.0[&batch].as_chunks::<SLOT_BYTES>().0.iter().filter(|s| s[48] == 1).map(|s| u32::from_le_bytes([s[52], s[53], s[54], s[55]])).collect();
            for (tree, tag) in w.slots(batch).iter().zip(tags) {
                let away = (DVec3::new(tree[0] as f64, tree[1] as f64, tree[2] as f64) / 100.0).distance(eye) as f32;
                // Which of the two species it is, only its reach tells: one of them must fit.
                let fits = species().iter().any(|s| {
                    let gone = ViewScale::new(1000.0, 1.0).distance(s.dims.height_m * tree[3] as f32 / 1000.0, 80.0) - 2.0;
                    let start = gone * (1.0 - band);
                    let [a, b] = [tag & 0xffff, tag >> 16].map(|m| m as f32 / 16.0);
                    if fades { away > start - 2.1 && (a - start).abs() < 0.2 && (b - gone).abs() < 0.2 } else { tag == 0 && away < start - 1.9 }
                });
                assert!(fits, "{away} m, tag {tag:x}, fades {fades}");
                if fades { tagged += 1 } else { later += 1 }
            }
        }
        assert!(tagged > 20 && later > 20, "{tagged} on their way out, {later} whole");
    }
    // The bands' ends follow the nearest tree the cap leaves out.
    w.set("bigworld.mesh.max_instances", "256");
    w.set("bigworld.mesh.fade_out", "false");
    w.settle();
    assert_eq!(w.stats().drawn, 256);
    let world = w.app.world_mut();
    let fading: Vec<Entity> = world.query_filtered::<Entity, bevy_ecs::query::With<GpuBatchInstanceFade>>().iter(world).collect();
    assert!(fading.iter().all(|b| w.slots(*b).is_empty()), "off, nothing fades");
}
