use bevy_camera::Camera;
use bevy_math::{Vec3, Vec4};
use bevy_transform::components::GlobalTransform;
use sf_surface::cover::{CoverChannel, SurfaceLayer};
use sf_tunables::Value;
use sf_weather_bevy::WeatherRecords;
use sf_weather_bevy::sf_weather::{Climate, WeatherBook, WeatherPreset};

use crate::cover::{CoverLayers, CoverSource, LayerImage};
use crate::shader_tests::{HIGH, LOW, compile, with};
use crate::tests::{app, id};
use crate::uniform::U_MOSS;
use crate::*;

/// The mask is the CPU twin's: its constants, and the lines of its two formulas.
#[test]
fn the_mask_matches_its_twin() {
    let wgsl = include_str!("layer.wesl");
    for (name, value) in sf_surface::moss::SHADER_CONSTANTS {
        let line = wgsl.lines().find(|l| l.starts_with(&format!("const {name}: f32 = "))).unwrap_or_else(|| panic!("{name}"));
        let v: f32 = line.split('=').nth(1).unwrap().trim().trim_end_matches(';').parse().unwrap();
        assert!((v - value).abs() < 1e-6, "{name}: wgsl {v}, rust {value}");
    }
}

/// The ground, statics and their far forms can grow it; a skinned mesh's input says so too but its class never does.
#[test]
fn moss_links_everywhere_and_never_on_a_body() {
    for base in [LOW, HIGH] {
        for (module, extra) in [("bevy_pbr::render::pbr", &[][..]), ("bevy_pbr::render::pbr", &["SKINNED"][..]), ("sf_terrain_bevy::shaders::terrain", &[][..]), ("sf_lod_bevy::shaders::proxy", &[][..])] {
            let wgsl = compile(module, &with(&with(base, extra), &["SURFACE_WEATHER"])).unwrap_or_else(|e| panic!("{e}"));
            assert!(wgsl.contains("surface_apply_moss"), "{module} {extra:?}");
        }
    }
    assert!(include_str!("layer.wesl").contains("(flags & FLAG_MOSS) != 0u && s.surface_class != CLASS_DYNAMIC;"));
}

/// Off: no slot, no flag, no cells written. On with a look and a mossy climate: all of them; a slider reaches the uniform.
#[test]
fn the_switch_and_the_sliders_reach_the_uniform() {
    let mut app = app();
    let book = WeatherBook::new([(id("clear"), WeatherPreset::default())], [(id("land"), Climate { weights: vec![(id("clear"), 1.0)], moss: 0.8, ..Climate::default() })], []);
    app.insert_resource(WeatherRecords(std::sync::Arc::new(book)));
    let grey = LayerImage { width: 1, height: 1, rgba: vec![90, 120, 40, 200] };
    let mut layer = SurfaceLayer::new(CoverChannel::Moss, "made-up");
    layer.tiling_m = 2.0;
    app.insert_resource(CoverLayers([None, None, Some(CoverSource { layer, albedo_height: grey, normal: None, arm: None })]));
    app.world_mut().spawn((Camera::default(), SurfaceWeatherCamera, GlobalTransform::from_translation(Vec3::new(-240.0, 5.0, 20.0))));
    let set = |app: &mut App, name: &str, v: Value| {
        let mut t = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
        let id = t.id(name).expect("registered by the plugin");
        t.set(id, v).expect("in range");
        app.world_mut().resource_mut::<CellWrites>().0.clear();
        app.update();
    };
    let moss_cells = |app: &App| app.world().resource::<CellWrites>().0.iter().filter(|w| w.layer == 1).map(|w| w.data[0]).max();
    app.update();
    let u = *app.world().resource::<SurfaceUniform>();
    assert_eq!((u.moss, u.flags, moss_cells(&app)), ([Vec4::ZERO; 5], 0, None), "off is the default");

    set(&mut app, "surface.moss.enabled", Value::Bool(true));
    let u = *app.world().resource::<SurfaceUniform>();
    assert_eq!((u.flags, moss_cells(&app)), (FLAG_MOSS, Some(204)));
    assert_eq!(u.slots()[U_MOSS][0], 0.5_f32.to_bits());
    assert!(u.moss[4].truncate().distance(Vec3::new(0.0, -1.0, 0.0)) < 1e-5, "north of a northern world: {}", u.moss[4]);

    set(&mut app, "surface.moss.amount", Value::Float(1.5));
    set(&mut app, "surface.moss.side_share", Value::Float(0.25));
    let u = *app.world().resource::<SurfaceUniform>();
    assert_eq!((u.moss[3].x, u.moss[3].z), (1.5, 0.25));

    set(&mut app, "surface.moss.enabled", Value::Bool(false));
    let u = *app.world().resource::<SurfaceUniform>();
    assert_eq!((u.moss, u.flags), ([Vec4::ZERO; 5], 0));
}
