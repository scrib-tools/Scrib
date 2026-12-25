//! Made-up tree models (a trunk, leaves whose texture is half open): measured and pictured by their alpha, and drawn part by
//! part at the LOD level their size on screen asks for.

use std::sync::Arc;

use bevy_asset::Assets;
use bevy_ecs::entity::Entity;
use bevy_image::Image;
use bevy_math::{DVec3, Vec2, Vec3};
use bevy_mesh::Mesh;
use bevy_pbr::gpu_instance_batch::GpuBatchedMesh3d;
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use sf_bigworld::{CanopySpecies, Instance, InstanceSource, TileKey};
use sf_coords::WorldPos;
use sf_lod::{CaptureMesh, TextureImage};
use sf_model::{Aabb, AlphaMode, CookedLod, CookedModel, CookedSubmesh, Material, Vertex};

use crate::tests_near::{World, brute, forest, same, world};
use crate::{CanopyForest, TreeLodScreen, TreeModel, TreeParts, TreeShape, TreeSkin, tests_impostor};

/// A level 4 x 4 m leaf quad 10 m up over a 0.2 m wide upright trunk card; half the leaf texture is clear.
fn tree(clear: u8) -> TreeShape {
    let leaf = [(-2.0, -2.0), (2.0, -2.0), (2.0, 2.0), (-2.0, 2.0)];
    let trunk = [(-0.1, 0.0), (0.1, 0.0), (0.1, 10.0), (-0.1, 10.0)];
    let positions = leaf.iter().map(|(x, z)| Vec3::new(*x, 10.0, *z)).chain(trunk.iter().map(|(x, y)| Vec3::new(*x, *y, 0.05)));
    let uvs = leaf.iter().map(|(x, z)| Vec2::new(x / 4.0 + 0.5, z / 4.0 + 0.5)).chain([Vec2::ZERO; 4]);
    let mesh = CaptureMesh {
        positions: positions.collect(),
        uvs: uvs.collect(),
        indices: vec![0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7],
        triangle_material: vec![0, 0, 1, 1],
        ..CaptureMesh::default()
    };
    let texels = (0..64 * 64).flat_map(|i| [0, 255, 0, if i % 64 < 32 { 255 } else { clear }]).collect();
    let texture = TextureImage { width: 64, height: 64, rgba: texels };
    TreeShape { mesh, skins: vec![TreeSkin { texture: Some(texture), cutoff: 0.5, ..TreeSkin::default() }, TreeSkin::default()] }
}

#[test]
fn a_model_is_measured_by_what_its_alpha_leaves() {
    let [whole, half] = [255, 0].map(|clear| tree(clear).measure().expect("a tree"));
    let area = |s: CanopySpecies| std::f32::consts::PI * (0.5 * s.dims.crown_m).powi(2);
    assert!((area(whole) - 16.0).abs() < 1.0 && (area(half) - 8.0).abs() < 0.8, "{} {}", area(whole), area(half));
    assert!((half.dims.height_m - 10.0).abs() < 0.2, "{half:?}");
    assert!(half.albedo[1] > half.albedo[0], "green leaves over a white trunk: {half:?}");
}

#[test]
fn a_tree_of_upright_cards_still_has_a_crown() {
    // The leaf quad turned upright: 16 m2 or nothing from the side, a line from above.
    let mut cards = tree(255);
    for p in &mut cards.mesh.positions[..4] {
        *p = Vec3::new(p.x, p.z + 8.0, 0.0);
    }
    let seen = cards.measure().expect("a tree");
    assert!((seen.rho - 4.0).abs() < 1e-3 && seen.dims.crown_m > 1.0, "{seen:?}");
}

/// Leaves 4 x 4 m 10 m up over a trunk card, both seen from both sides, sunk half a metre; the coarser level, 0.1 m off, has
/// one side of the leaves less.
fn cooked() -> CookedModel {
    let vertex = |x: f32, y: f32, z: f32, uv| Vertex { position: [x, y - 0.5, z], normal: [0.0, 1.0, 0.0], uv, color: [255; 4] };
    let quad = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let leaf = quad.map(|[u, v]| vertex(4.0 * u - 2.0, 10.0, 4.0 * v - 2.0, [u, v]));
    let trunk = quad.map(|[u, v]| vertex(0.4 * u - 0.2, 10.0 * v, 0.0, [u, v]));
    let (up, both) = ([0, 2, 1, 0, 3, 2], [0, 2, 1, 0, 3, 2, 0, 1, 2, 0, 2, 3]);
    let part = |material, at: &[Vertex], index: &[u32]| CookedSubmesh::encode(material, at, index).expect("encodes");
    let open = Material {
        name: "leaves".into(),
        base_color_texture: Some("leaves.dds".into()),
        alpha: AlphaMode::Mask(0.5),
        ..Material::default()
    };
    CookedModel {
        bounds: Aabb { min: [-2.0, -0.5, -2.0], max: [2.0, 9.5, 2.0] },
        has_normals: true,
        has_uvs: true,
        has_colors: false,
        materials: vec![Material { name: "bark".into(), base_color: [0.5, 0.2, 0.1, 1.0], ..Material::default() }, open],
        lods: vec![
            CookedLod { error: 0.0, submeshes: vec![part(0, &trunk, &both), part(1, &leaf, &both)] },
            CookedLod { error: 0.1, submeshes: vec![part(0, &trunk, &both), part(1, &leaf, &up)] },
        ],
    }
}

/// `rgb` in one half, nothing in the other.
fn leaves(rgb: [u8; 3]) -> TextureImage {
    let texels = (0..64 * 64).flat_map(|i| [rgb[0], rgb[1], rgb[2], if i % 64 < 32 { 255 } else { 0 }]).collect();
    TextureImage { width: 64, height: 64, rgba: texels }
}

pub(crate) fn parts(height_m: Option<f32>, rgb: [u8; 3]) -> TreeParts {
    let texture = |path: &str| (path == "leaves.dds").then(|| leaves(rgb));
    TreeParts::from_cooked("made-up", &cooked(), (0.5, height_m), texture).expect("a tree")
}

pub(crate) fn model(parts: TreeParts, app: &mut bevy_app::App) -> Arc<TreeModel> {
    app.world_mut().resource_scope(|world, mut meshes: bevy_ecs::prelude::Mut<Assets<Mesh>>| {
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let name = |m: &Material| if m.name == "bark" { 0.9 } else { 0.4 };
        Arc::new(parts.into_model(&mut meshes, |m| (materials.add(StandardMaterial { perceptual_roughness: name(m), ..StandardMaterial::default() }), m.name != "bark")))
    })
}

#[test]
fn a_model_keeps_its_size_unless_a_height_is_asked_for() {
    let area = |s: CanopySpecies| std::f32::consts::PI * (0.5 * s.dims.crown_m).powi(2);
    let own = parts(None, [0, 255, 0]);
    assert!((own.measured.dims.height_m - 10.0).abs() < 0.2 && (area(own.measured) - 8.0).abs() < 0.8, "{:?}", own.measured);
    assert_eq!((own.stand.scale, own.stand.lift_m), (1.0, 0.5));
    let tall = parts(Some(20.0), [0, 255, 0]);
    assert!((tall.measured.dims.height_m - 20.0).abs() < 1e-3 && (area(tall.measured) - 32.0).abs() < 3.2, "{:?}", tall.measured);
    assert!((tall.stand.scale - 2.0).abs() < 0.05, "{:?}", tall.stand);
    let foot = tall.shape.mesh.positions.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    assert!(foot.abs() < 1e-3, "it stands on the ground, not {foot} m off it");
    // Nothing but holes is no tree; the caller falls back.
    let clear = |_: &str| Some(TextureImage { width: 1, height: 1, rgba: vec![0; 4] });
    let mut bare = cooked();
    bare.lods[0].submeshes.remove(0);
    assert!(TreeParts::from_cooked("clear", &bare, (0.0, None), clear).is_err());
}

/// Trees of one kind of a forest.
struct Kind(Arc<dyn InstanceSource>, u16);

impl InstanceSource for Kind {
    fn tile(&self, key: TileKey, tile_m: f32, out: &mut Vec<Instance>) {
        self.0.tile(key, tile_m, out);
        out.retain(|t| t.species == self.1);
    }

    fn max_scale(&self) -> f32 {
        self.0.max_scale()
    }
}

/// The batches of a kind: their mesh's triangles, whether the material is bark, and their slots.
fn batches(w: &mut World) -> Vec<(usize, bool, Vec<[i64; 4]>)> {
    let world = w.app.world_mut();
    let all: Vec<_> = world.query::<(Entity, &GpuBatchedMesh3d, &MeshMaterial3d<StandardMaterial>)>().iter(world).map(|(e, m, k)| (e, m.mesh.clone(), k.0.clone())).collect();
    let world = w.app.world();
    let of = |(e, mesh, material): (Entity, bevy_asset::Handle<Mesh>, bevy_asset::Handle<StandardMaterial>)| {
        let triangles = world.resource::<Assets<Mesh>>().get(&mesh).and_then(Mesh::indices).map_or(0, |i| i.len() / 3);
        let bark = world.resource::<Assets<StandardMaterial>>().get(&material).expect("kept").perceptual_roughness > 0.8;
        (triangles, bark, w.slots(e))
    };
    all.into_iter().map(of).collect()
}

#[test]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, reason = "centimetres and thousandths of a few hundred metres")]
fn every_part_stands_at_every_tree_at_the_level_its_size_asks_for() {
    let mut w = world();
    let eye = DVec3::new(300.0, 40.0, -200.0);
    w.place(eye, WorldPos::from_f64(DVec3::ZERO));
    let model = model(parts(Some(14.0), [0, 255, 0]), &mut w.app);
    let stand = model.stand;
    let mut of = forest(100.0);
    of.species[0] = parts(Some(14.0), [0, 255, 0]).measured;
    of.models = vec![Some(model)];
    w.app.insert_resource(of.clone());
    w.set("bigworld.mesh.enabled", "true");
    w.settle();

    // The other species, without a model, is drawn as in a forest without the list.
    let only = |kind| CanopyForest { source: Arc::new(Kind(of.source.clone(), kind)), species: of.species.clone(), models: Vec::new() };
    let all = batches(&mut w);
    let (trees, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|(t, ..)| [2, 4].contains(t));
    assert_eq!(rest.len(), 1);
    same(&rest[0].2, &brute(&only(1), eye, 80.0));

    // A tree of the model stands raised by its lift and at the model's scale, in every part of one level.
    let raised = |[x, y, z, s]: [i64; 4]| {
        let scale = f64::from(stand.scale) * s as f64 / 1000.0;
        [x, (y as f64 + 100.0 * f64::from(stand.lift_m) * scale).round() as i64, z, (scale * 1000.0).round() as i64]
    };
    let switch_m = f64::from(w.app.world().resource::<TreeLodScreen>().0.distance(0.1));
    let near = |t: &[i64; 4]| {
        let away = [0, 1, 2].map(|i| (t[i] as f64 / 100.0 - eye[i]).powi(2)).iter().sum::<f64>().sqrt();
        away < switch_m * f64::from(stand.scale) * t[3] as f64 / 1000.0
    };
    let want = brute(&only(0), eye, 80.0);
    let [fine, coarse]: [Vec<_>; 2] = [true, false].map(|fine| want.iter().filter(|t| near(t) == fine).copied().map(raised).collect());
    assert!(fine.len() > 20 && coarse.len() > 20, "{} {}", fine.len(), coarse.len());
    assert_eq!(trees.len(), 4, "two parts, two levels");
    for bark in [true, false] {
        let slots = |leaves: usize| {
            let level = trees.iter().filter(|(t, b, s)| *b == bark && (!bark && *t == leaves || bark && s.len() == if leaves == 4 { fine.len() } else { coarse.len() }));
            let level: Vec<_> = level.collect();
            assert_eq!(level.len(), 1, "bark {bark}, {leaves}");
            level[0].2.clone()
        };
        same(&slots(4), &fine);
        same(&slots(2), &coarse);
    }
    let stand_ins = w.stats().triangles - fine.len() * 8 - coarse.len() * 6;
    assert_eq!(stand_ins, rest[0].0 * rest[0].2.len());

    // Without room for error there is only the finest level; the coarse batches empty.
    w.app.world_mut().resource_mut::<TreeLodScreen>().0.pixel_error = 1e-6;
    w.settle();
    let drawn: usize = batches(&mut w).iter().filter(|(t, bark, _)| !bark && *t == 2).map(|(.., s)| s.len()).sum();
    assert_eq!((drawn, w.stats().drawn), (0, want.len() + rest[0].2.len()));

    // Another model takes the old one's batches along; no list is the stand-ins again.
    w.app.insert_resource(CanopyForest { models: Vec::new(), ..of });
    w.settle();
    assert_eq!(w.batches(), 2);
}

/// Leaves take shadows on their far side too, bark does not.
#[test]
fn only_batches_of_leaves_take_shadows_from_behind() {
    let mut w = world();
    w.place(DVec3::new(300.0, 40.0, -200.0), WorldPos::from_f64(DVec3::ZERO));
    let made = parts(Some(14.0), [0, 255, 0]);
    let mut of = forest(100.0);
    of.species[0] = made.measured;
    of.models = vec![Some(model(made, &mut w.app))];
    w.app.insert_resource(of);
    w.set("bigworld.mesh.enabled", "true");
    w.settle();
    let world = w.app.world_mut();
    let all: Vec<_> = world
        .query::<(&MeshMaterial3d<StandardMaterial>, bevy_ecs::prelude::Has<bevy_light::TransmittedShadowReceiver>)>()
        .iter(world)
        .map(|(m, s)| (m.0.clone(), s))
        .collect();
    let materials = world.resource::<Assets<StandardMaterial>>();
    // Bark is 0.9 and the stand-ins are 0.95 rough.
    let leaf = |m| materials.get(m).expect("kept").perceptual_roughness < 0.8;
    assert_eq!(all.iter().filter(|(_, behind)| *behind).count(), 2, "the leaves of both levels");
    assert!(all.iter().all(|(m, behind)| leaf(m) == *behind));
}

/// A card is lit with the values of the near trees' own materials, by leaf and bark, and follows a change of them; with the
/// switch off, and for a species without a model, all is one matt surface.
#[test]
fn the_cards_take_their_light_from_the_materials_of_the_near_trees() {
    let mut app = tests_impostor::app();
    for (name, value) in [("frames", "4"), ("frame_px", "16"), ("enabled", "true"), ("mesh_light", "true")] {
        tests_impostor::change(&mut app, &format!("bigworld.impostor.{name}"), value);
    }
    if !app.world().contains_resource::<Assets<StandardMaterial>>() {
        app.insert_resource(Assets::<StandardMaterial>::default());
    }
    let mut scratch = bevy_app::App::new();
    scratch.insert_resource(Assets::<Mesh>::default()).insert_resource(std::mem::take(&mut *app.world_mut().resource_mut::<Assets<StandardMaterial>>()));
    let tree = model(parts(None, [0, 255, 0]), &mut scratch);
    app.insert_resource(scratch.world_mut().remove_resource::<Assets<StandardMaterial>>().expect("made"));
    assert!(tree.shape.skins.iter().map(|s| s.skin.leaf).eq([0.0, 1.0]), "bark, then leaves");
    let was = app.world().resource::<CanopyForest>().clone();
    app.insert_resource(CanopyForest { models: vec![Some(tree.clone()), None], ..was });
    app.update();
    let lit = |app: &mut bevy_app::App| {
        let transmits = tests_impostor::shown(app).transmits;
        let of = app.world().resource::<crate::impostor::TreeImpostors>().cards.as_ref().expect("pictures").surfaces.clone();
        (of, transmits)
    };
    let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
    let (of, transmits) = lit(&mut app);
    let [leaf, bark] = of[0];
    assert!(near(leaf.roughness, 0.4) && near(bark.roughness, 0.9) && !transmits, "{of:?}");
    assert_eq!(of[1][0], of[1][1], "no model");
    {
        let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
        let mut m = materials.get_mut(&tree.leaves[0]).expect("kept");
        (m.diffuse_transmission, m.thickness, m.reflectance) = (0.7, 0.05, 0.2);
    }
    app.update();
    let (of, transmits) = lit(&mut app);
    let [leaf, bark] = of[0];
    assert!(near(leaf.transmission, 0.7) && near(leaf.thickness_m, 0.05) && near(leaf.reflectance, 0.2) && transmits, "{leaf:?}");
    assert!(near(bark.transmission, 0.0), "{bark:?}");
    tests_impostor::change(&mut app, "bigworld.impostor.mesh_light", "false");
    app.update();
    let (of, transmits) = lit(&mut app);
    assert!(of[0] == of[1] && of[0][0] == of[0][1] && !transmits, "{of:?}");
}

/// The shade is pictured only once it is asked for, then the switch only turns it on and off, and other trees get their own.
#[test]
fn the_shade_is_pictured_when_first_asked_for_and_follows_its_switch() {
    let mut app = tests_impostor::app();
    for (name, value) in [("frames", "4"), ("frame_px", "16"), ("enabled", "true")] {
        tests_impostor::change(&mut app, &format!("bigworld.impostor.{name}"), value);
    }
    let shown = tests_impostor::shown(&mut app);
    assert!(shown.shade.is_none() && !shown.shaded, "not asked for");
    let wait = |app: &mut bevy_app::App| {
        for _ in 0..2000 {
            app.update();
            let now = tests_impostor::shown(app);
            if now.shaded {
                return now.shade.expect("a picture of it");
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("no shade");
    };
    tests_impostor::change(&mut app, "bigworld.impostor.crown_shade", "true");
    let first = wait(&mut app);
    let image = app.world().resource::<Assets<Image>>().get(&first).expect("kept").clone();
    // 4 x 4 frames of 16 / 4 texels, a layer per species.
    assert_eq!((image.width(), image.texture_descriptor.size.depth_or_array_layers), (16, 2));
    tests_impostor::change(&mut app, "bigworld.impostor.crown_shade", "false");
    app.update();
    let off = tests_impostor::shown(&mut app);
    assert!(!off.shaded && off.shade.as_ref() == Some(&first), "off, and kept");
    tests_impostor::change(&mut app, "bigworld.impostor.crown_shade", "true");
    assert_eq!(wait(&mut app), first, "not pictured again");
    let mut scratch = bevy_app::App::new();
    scratch.insert_resource(Assets::<Mesh>::default()).insert_resource(Assets::<StandardMaterial>::default());
    let was = app.world().resource::<CanopyForest>().clone();
    app.insert_resource(CanopyForest { models: vec![Some(model(parts(None, [0, 255, 0]), &mut scratch)), None], ..was });
    app.update();
    tests_impostor::shown(&mut app);
    assert_ne!(wait(&mut app), first, "other trees, other shade");
}

/// The impostors' pictures are of the model and follow it; a species without one keeps its stand-in's.
#[test]
fn the_pictures_follow_the_model() {
    let mut app = tests_impostor::app();
    for (name, value) in [("frames", "4"), ("frame_px", "16"), ("enabled", "true")] {
        tests_impostor::change(&mut app, &format!("bigworld.impostor.{name}"), value);
    }
    let mut pictures = |models: Vec<Option<Arc<TreeModel>>>| {
        let was = app.world().resource::<CanopyForest>().clone();
        app.insert_resource(CanopyForest { models, ..was });
        app.update();
        let shown = tests_impostor::shown(&mut app);
        let image = app.world().resource::<Assets<Image>>().get(&shown.albedo).expect("kept").clone();
        let texels = image.data.expect("in main memory");
        // One layer per species.
        let layer = texels.len() / 2;
        [texels[..layer].to_vec(), texels[layer..].to_vec()]
    };
    let mut scratch = bevy_app::App::new();
    scratch.insert_resource(Assets::<Mesh>::default()).insert_resource(Assets::<StandardMaterial>::default());
    let stand_ins = pictures(Vec::new());
    let green = pictures(vec![Some(model(parts(None, [0, 255, 0]), &mut scratch)), None]);
    let red = pictures(vec![Some(model(parts(None, [255, 0, 0]), &mut scratch)), None]);
    assert!(stand_ins[1] == green[1] && green[1] == red[1], "the species without a model");
    assert!(stand_ins[0] != green[0] && green[0] != red[0]);
    let sum = |t: &[u8], c: usize| t.iter().skip(c).step_by(4).map(|v| u64::from(*v)).sum::<u64>();
    assert!(sum(&green[0], 1) > sum(&green[0], 0) && sum(&red[0], 0) > sum(&red[0], 1));
}
