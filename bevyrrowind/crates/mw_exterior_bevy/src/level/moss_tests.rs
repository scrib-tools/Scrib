//! SW-10 is reachable (scene `level-moss`): the real level and its climates under the real weather and surface plugins, the look the
//! shipped file draws, no file of the install. No window, no renderer.

use bevy::ecs::system::RunSystemOnce;
use bevy::math::{DVec2, UVec2};
use bevy::mesh::VertexAttributeValues;
use bevy::pbr::SurfaceGrowthReceiver;
use sf_level::Level;
use sf_scenekit_bevy::{ActiveKit, KitActions, KitToast, press};
use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue};
use sf_surface_bevy::sf_surface::moss::{MossPoint, amount};
use sf_surface_bevy::sf_surface::view::{CellSites, TexelRect, fill_moss};
use sf_surface_bevy::sf_surface::{CELL_M, cell_of};
use sf_surface_bevy::{CoverLayers, MossSettings, SurfaceUniform, SurfaceWeatherCamera, SurfaceWeatherPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, Tunables};
use sf_weather_bevy::{WeatherRecords, WorldSurface};
use sf_wind_bevy::WindField;
use sf_world_bevy::big_space::prelude::CellCoord;

use super::*;
use crate::level::cover::tests::weather_of;

fn scene() -> (Arc<Level>, App) {
    let level = Arc::new(find("moss").expect("the level loads").1);
    let ws = worldspace(&level.name);
    let mut app = weather_of(&level);
    app.insert_resource(Assets::<Image>::default())
        .insert_resource(Assets::<Mesh>::default())
        .insert_resource(Assets::<StandardMaterial>::default())
        .insert_resource(Physics::default())
        .insert_resource(WindField::new(sf_wind_bevy::sf_wind::Wind::default(), sf_wind_bevy::sf_wind::WindSettings::default()))
        .init_resource::<sf_sky_bevy::WeatherState>()
        .add_plugins(SurfaceWeatherPlugin);
    place::add(&mut app);
    movers::add(&mut app, &level, &ws);
    let kit = Kit::parse(&mw_base::GAME.text("levels/moss.kit.ron")).expect("the kit parses");
    app.init_resource::<KitToast>().insert_resource(ActiveKit { scene: "level-moss".into(), kit });
    app.insert_resource(ActiveLevel(LevelSetup {
        level: level.clone(),
        worldspace: ws,
        actors: Arc::from(Vec::new()),
        placed: Vec::new(),
        solids: Vec::new(),
        texture_lab: None,
        rock_lab: None,
        camera: String::new(),
    }));
    app.world_mut().run_system_cached(spawn).expect("the objects stand");
    app.finish();
    (level, app)
}

/// How mossy the ground is at world X, Z, blended between the squares' middles as the renderer reads them.
fn place_at(app: &App, x: f32, z: f32) -> f32 {
    let (surface, records) = (app.world().resource::<WorldSurface>(), &app.world().resource::<WeatherRecords>().0);
    let grid = surface.grid().expect("the level has cells");
    let at = DVec2::new(f64::from(x), f64::from(z)) - 0.5 * CELL_M;
    let first_cell = cell_of(at);
    let mut four = Vec::new();
    fill_moss(|c| records.climate_record(c).moss, CellSites::Grid(grid), TexelRect { texel: UVec2::ZERO, size: UVec2::splat(2), first_cell }, &mut four);
    let f = (at / CELL_M - first_cell.as_dvec2()).as_vec2();
    let v = |i: usize| f32::from(four[i]) / 255.0;
    v(0).lerp(v(1), f.x).lerp(v(2).lerp(v(3), f.x), f.y)
}

/// The least moss on the faces of a mesh that look up or to the shady side, the most on those that look to the sun or
/// down, and whether it stands east of the middle.
fn grown(app: &App, mesh: &Mesh, at: &Transform) -> (f32, f32, bool) {
    let read = |a| match mesh.attribute(a) {
        Some(VertexAttributeValues::Float32x3(v)) => v.clone(),
        _ => panic!("three numbers a point"),
    };
    let look = app.world().resource::<MossSettings>().look;
    let shade = app.world().resource::<SurfaceUniform>().moss[4];
    let (mut wanted, mut other, mut east) = (f32::MAX, 0.0_f32, false);
    for (p, n) in read(Mesh::ATTRIBUTE_POSITION).into_iter().zip(read(Mesh::ATTRIBUTE_NORMAL)) {
        let (p, n) = (at.transform_point(p.into()), at.rotation * Vec3::from(n));
        east = p.x > 0.0;
        let point = MossPoint { place: place_at(app, p.x, p.z), normal: n.to_array(), open: 1.0, leaves: 0.0, patch: 0.5, age: 0.5, share: 1.0 };
        let v = amount(&point, [shade.x, shade.y], &look);
        if n.y > 0.9 || n.z < -0.95 {
            wanted = wanted.min(v);
        } else if n.z > 0.95 || n.y < -0.9 {
            other = other.max(v);
        }
    }
    (wanted, other, east)
}

#[test]
fn moss_grows_on_the_damp_side_only_and_never_on_what_moves() {
    let (level, mut app) = scene();
    // The land's rocks are the same meshes the game stands up.
    let ws = worldspace(&level.name);
    let of = level.clone();
    app.world_mut().run_system_once(move |mut host: LevelHost| host.place_land(&of, &ws).len()).expect("the land stands");
    app.world_mut().spawn((Camera::default(), SurfaceWeatherCamera, GlobalTransform::from_translation(level.cameras[0].eye)));
    app.update();
    assert!(app.world().resource::<CoverLayers>().0[2].is_some(), "the look is loaded");
    assert_eq!(app.world().resource::<SurfaceUniform>().moss[0], Vec4::ZERO, "off in the game");
    app.world_mut().write_message(SetTunable::new("surface.moss.enabled", "true", SetBy::Console));
    press(app.world_mut(), "send", Some(KitValue::Index(0))).expect("the panel sends the stone");
    app.update();
    app.update();
    assert!(app.world().resource::<SurfaceUniform>().moss[0].x > 0.0, "the switch reaches the renderer");

    let mut things = app.world_mut().query::<(&Name, &Mesh3d, &MeshMaterial3d<StandardMaterial>, &Transform, &CellCoord, Has<SurfaceGrowthReceiver>)>();
    let (mut damp, mut dry, mut moving) = (0, 0, 0);
    for (name, mesh, _, at, cell, marked) in things.iter(app.world()) {
        let name = name.as_str();
        if name == "land" {
            continue;
        }
        if name.contains("crate") || name.starts_with("mover") {
            assert!(!marked, "{name} moves");
            moving += 1;
            continue;
        }
        assert!(marked, "{name} stands still");
        assert_eq!(*cell, CellCoord::default());
        let mesh = app.world().resource::<Assets<Mesh>>().get(&mesh.0).expect("a mesh");
        let (wanted, other, east) = grown(&app, mesh, at);
        if east {
            damp += 1;
            assert!(wanted > 0.1 && other < 0.01, "{name}: {wanted} up and in the shade, {other} in the sun");
        } else {
            dry += 1;
            assert!(wanted <= 0.0 && other <= 0.0, "{name}: {wanted}, {other} on dry ground");
        }
    }
    // Wall, block, three posts and three rocks on each side; two crates and the rolling stone.
    assert_eq!((damp, dry, moving), (8, 8, 3));
}

#[test]
fn the_panel_binds() {
    let (_, app) = scene();
    let kit = &app.world().resource::<ActiveKit>().kit;
    let (tunables, actions) = (app.world().resource::<Tunables>(), app.world().resource::<KitActions>());
    kit.check_bindings(|n| tunables.id(n).is_some(), |a| a == "camera-go" || actions.has(a)).expect("every row binds something that exists");
}
