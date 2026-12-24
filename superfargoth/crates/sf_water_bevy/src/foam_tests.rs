//! The foam's look (`foam.rs`, FO-1): the uniform slots, the texture choice and its live reload, the settings reaching the
//! material, and the new branch linking in every def set the material is compiled with.

use bevy_app::{App, Update};
use bevy_asset::{AssetApp, AssetPlugin, AssetServer, Assets, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::foam::{choose, grey_of, slots, WaterFoamFiles, WaterFoamSettings};

#[test]
#[allow(clippy::float_cmp)] // exact: whole copies and values passed through
#[allow(clippy::many_single_char_names)] // the slot vectors
fn slots_are_exact_and_off_is_zero() {
    let s = WaterFoamSettings::default();
    assert!(s.look, "the new foam is the default");
    let [a, b, c, d, e, g] = slots(&s);
    // 1024 / 1.5 m, 1024 / 0.8 m, 1024 / (0.8 m x sqrt 3).
    assert_eq!(a.to_array(), [1.0, 683.0, 1280.0, 739.0]);
    assert_eq!(b.to_array(), [0.06, 0.12, 0.5, 0.01]);
    assert_eq!(c.to_array(), [0.9, 0.7, 0.35, 0.75]);
    assert_eq!(d.to_array(), [0.25, 0.15, 1.0, 7.0]);
    // The picture cut is the default again (WA-42 failed): RayEngine's foam (FO-3) is off, its slots still carry its values.
    assert!(!s.rayengine, "the picture cut is the default");
    assert_eq!(e.to_array(), [0.8, 0.0, 0.4, 0.3]);
    assert_eq!(g.to_array(), [0.78, 0.8, 0.8, 0.8]);
    assert_eq!(slots(&WaterFoamSettings { rayengine: true, ..s.clone() })[4].y, 1.0, "RayEngine's foam");
    assert_eq!(slots(&WaterFoamSettings { look: false, ..s.clone() }), [bevy_math::Vec4::ZERO; 6], "the foam before");
    let moved = slots(&WaterFoamSettings { tile_m: 8.0, patch_m: 4.0, amount: 2.0, ..s.clone() });
    assert_eq!((moved[0].y, moved[0].z, moved[0].w, moved[3].z), (128.0, 256.0, 148.0, 2.0));
    let bad = WaterFoamSettings { tile_m: 0.0, patch_m: f32::NAN, soft_fresh: -1.0, amount: f32::NAN, roughness: 0.0, blend_exponent: f32::INFINITY, bubble_m: f32::NAN, color: [f32::NAN, 2.0, -1.0], whitewater_m: f32::INFINITY, ..s };
    let all = slots(&bad);
    assert!(all.iter().all(|v| v.is_finite()), "{all:?}");
    assert!(all[0].y >= 1.0 && all[0].z >= 1.0 && all[0].w >= 1.0 && all[1].x > 0.0 && all[2].w >= 0.05, "{all:?}");
}

#[test]
fn a_name_picks_a_file() {
    let files: Vec<String> = ["framework/water/foam/01-fine.png", "framework/water/foam/02-ragged.PNG", "framework/water/foam/zz.png"].map(String::from).to_vec();
    assert_eq!(choose(&files, "02-ragged"), Some(files[1].as_str()));
    assert_eq!(choose(&files, "ZZ.png"), Some(files[2].as_str()));
    assert_eq!(choose(&files, ""), Some(files[0].as_str()), "empty = the first");
    assert_eq!(choose(&files, "nothing"), Some(files[0].as_str()), "unknown = the first");
    assert_eq!(choose(&[], "x"), None);
}

fn picture(px: u32, format: TextureFormat, texel: &[u8]) -> Image {
    let data: Vec<u8> = (0..px * px).flat_map(|_| texel.iter().copied()).collect();
    Image::new(Extent3d { width: px, height: px, depth_or_array_layers: 1 }, TextureDimension::D2, data, format, RenderAssetUsages::all())
}

#[test]
fn grey_comes_from_grey_colour_and_wide_pictures_and_only_square_ones() {
    assert_eq!(grey_of(&picture(4, TextureFormat::R8Unorm, &[9])).map(|(g, px)| (g[0], g.len(), px)), Some((9, 16, 4)));
    assert_eq!(grey_of(&picture(4, TextureFormat::Rgba8UnormSrgb, &[7, 1, 2, 255])).map(|(g, _)| g[3]), Some(7));
    assert_eq!(grey_of(&picture(4, TextureFormat::Bgra8Unorm, &[1, 2, 7, 255])).map(|(g, _)| g[3]), Some(7));
    assert_eq!(grey_of(&picture(4, TextureFormat::R16Unorm, &[0, 200])).map(|(g, _)| g[0]), Some(200));
    assert!(grey_of(&picture(4, TextureFormat::Rgba32Float, &[0; 16])).is_none());
    let wide = Image::new(Extent3d { width: 4, height: 2, depth_or_array_layers: 1 }, TextureDimension::D2, vec![0; 8], TextureFormat::R8Unorm, RenderAssetUsages::all());
    assert!(grey_of(&wide).is_none());
}

/// The loader: the chosen file is swapped in when it loads, again when it is saved, the choice follows the setting, a picture
/// of a bad shape keeps the last one, and no file brings back the generated stand-in.
#[test]
fn the_chosen_file_is_loaded_reloaded_and_swapped() {
    use crate::{WaterFlowSettings, WaterImages, WaterQuality};
    const DIR: &str = "framework/water/foam";
    let (a, b) = (format!("{DIR}/a.png"), format!("{DIR}/b.png"));
    let mut app = App::new();
    app.add_plugins((bevy_app::TaskPoolPlugin::default(), AssetPlugin::default()))
        .init_asset::<Image>()
        .init_resource::<WaterQuality>()
        .init_resource::<WaterFlowSettings>()
        .init_resource::<WaterFoamSettings>()
        .init_resource::<crate::foam_swash::FoamSwashMaps>()
        .init_resource::<crate::level_map::LevelMapSettings>()
        .insert_resource(WaterFoamFiles(vec![a.clone(), b.clone()]))
        .add_systems(bevy_app::Startup, crate::create_images)
        .add_systems(Update, crate::foam::follow_texture);
    app.update();
    let stand_in = app.world().resource::<WaterImages>().foam.clone();
    let side = |app: &App| app.world().resource::<Assets<Image>>().get(&app.world().resource::<WaterImages>().foam).map(Image::width);
    assert_eq!(side(&app), Some(256), "the stand-in until a file loads");
    let put = |app: &mut App, path: &str, image: Image| {
        let handle = app.world().resource::<AssetServer>().load::<Image>(path.to_owned());
        app.world_mut().resource_mut::<Assets<Image>>().insert(&handle, image).expect("insert");
        handle
    };
    let _a = put(&mut app, &a, picture(64, TextureFormat::R8Unorm, &[100]));
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(side(&app), Some(64), "the first file, by default");
    assert_ne!(app.world().resource::<WaterImages>().foam, stand_in);
    put(&mut app, &a, picture(32, TextureFormat::R8Unorm, &[100]));
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(side(&app), Some(32), "a saved edit is read again");
    app.world_mut().resource_mut::<WaterFoamSettings>().texture = "b".to_owned();
    // Held here: with only the pending load task holding it, the picture is freed when that task ends first (red on a busy CI runner).
    let _b = put(&mut app, &b, picture(16, TextureFormat::R8Unorm, &[100]));
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(side(&app), Some(16), "the setting picks the file");
    let wide = Image::new(Extent3d { width: 4, height: 2, depth_or_array_layers: 1 }, TextureDimension::D2, vec![0; 8], TextureFormat::R8Unorm, RenderAssetUsages::all());
    put(&mut app, &b, wide);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(side(&app), Some(16), "a picture of a bad shape keeps the last");
    app.world_mut().insert_resource(WaterFoamFiles(Vec::new()));
    app.update();
    assert_eq!(side(&app), Some(256), "no file: the stand-in");
}

/// The settings reach the material's uniform every frame, and a texture swap rebinds the image.
#[test]
fn a_setting_reaches_the_water_material() {
    use crate::{WaterMaterial, WaterMeshSurface};
    use bevy_camera::visibility::InheritedVisibility;
    use bevy_pbr::MeshMaterial3d;
    use bevy_transform::components::{GlobalTransform, Transform};
    let (mut world, mut schedule) = crate::mesh_body_tests::world();
    let lake = world.resource_mut::<Assets<bevy_mesh::Mesh>>().add(crate::mesh_body_tests::ribbon(16.0, 10.0, 0.0, 0.0));
    let at = Transform::from_xyz(100.0, 40.0, 50.0);
    let body = world.spawn((WaterMeshSurface::still(lake, crate::WaterLook::default()), at, GlobalTransform::from(at), InheritedVisibility::VISIBLE)).id();
    let read = |world: &World| {
        let handle = world.entity(body).get::<MeshMaterial3d<WaterMaterial>>().expect("material").0.clone();
        let p = world.resource::<Assets<WaterMaterial>>().get(&handle).expect("asset").extension.params;
        [p.foam_look, p.foam_look2, p.foam_look3, p.foam_look4, p.foam_look5, p.foam_look6]
    };
    schedule.run(&mut world);
    assert_eq!(read(&world), slots(&WaterFoamSettings::default()), "the defaults");
    let set = WaterFoamSettings { tile_m: 6.0, relief_m: 0.05, air: 0.2, ..WaterFoamSettings::default() };
    world.insert_resource(set.clone());
    schedule.run(&mut world);
    assert_eq!(read(&world), slots(&set));
    world.insert_resource(WaterFoamSettings { look: false, ..set });
    schedule.run(&mut world);
    assert_eq!(read(&world), [bevy_math::Vec4::ZERO; 6], "off: the foam before");
    // A new foam texture handle reaches the material too.
    let fresh = world.resource_mut::<Assets<Image>>().add(picture(8, TextureFormat::R8Unorm, &[1]));
    world.resource_mut::<crate::WaterImages>().foam = fresh.clone();
    schedule.run(&mut world);
    let handle = world.entity(body).get::<MeshMaterial3d<WaterMaterial>>().expect("material").0.clone();
    assert_eq!(world.resource::<Assets<WaterMaterial>>().get(&handle).expect("asset").extension.foam, fresh);
}

/// The new branch links in every def set the material is compiled with, the diagnosis view's foam part included: `foam` and
/// `foam_rgb` are what it shows, so it is the new foam too.
#[test]
fn the_new_foam_links_in_every_water_path() {
    use crate::material::{WATER_CURRENT_DEF, WATER_FLOW_DEF, WATER_MESH_DEF, WATER_RIBBON_DEF, WATER_TERMS_DEF};
    use crate::shader_tests::compile;
    let module = "sf_water_bevy::shaders::water_material";
    let sets: [&[&str]; 5] = [&[], &[WATER_MESH_DEF], &[WATER_MESH_DEF, WATER_FLOW_DEF, WATER_RIBBON_DEF], &[WATER_MESH_DEF, WATER_FLOW_DEF, WATER_CURRENT_DEF], &["ENVIRONMENT_MAP"]];
    for defs in sets {
        for terms in [false, true] {
            let all = if terms { [defs, &[WATER_TERMS_DEF]].concat() } else { defs.to_vec() };
            let wgsl = compile(module, &all).unwrap_or_else(|e| panic!("{all:?}: {e}"));
            assert!(wgsl.contains("foam_look(") && wgsl.matches("foam_look").count() >= 6 && wgsl.contains("foam_look4"), "{all:?} does not link the new foam");
            if terms {
                assert!(wgsl.contains("show_terms("), "{all:?}");
            }
        }
    }
    let wgsl = compile("sf_water_bevy::shaders::water_foam", &[]).unwrap_or_else(|e| panic!("{e}"));
    assert!(!wgsl.is_empty());
}
