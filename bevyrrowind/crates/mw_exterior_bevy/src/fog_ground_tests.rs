//! The valley fog's ground: what it is made of, that moving and loading do not change it under the fog, and
//! that `sky.fog.valley_ground_radius_m` does.

#![allow(clippy::cast_precision_loss, reason = "a grid's size")]

use bevy::transform::TransformPlugin;
use sf_terrain_bevy::sf_terrain::{HeightTile, TILE_SAMPLES};

use super::*;

/// Land from `h(x, z)` (absolute meters), in the tiles around the origin.
fn land(h: impl Fn(f64, f64) -> f32) -> TerrainHeights {
    let mut out = TerrainHeights::new();
    for (x, z) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
        let coord = TileCoord::new(LEVEL, x, z);
        let first = I64Vec2::new(i64::from(x), i64::from(z)) * to_i64(TILE_QUADS);
        let mut tile = HeightTile::flat(coord, 0.0);
        for j in 0..TILE_SAMPLES {
            for i in 0..TILE_SAMPLES {
                let at = meters(first + I64Vec2::new(to_i64(i), to_i64(j)));
                tile.set(i, j, h(at.x, at.y));
            }
        }
        out.insert(Arc::new(ResidentTile::new(tile)));
    }
    out
}

/// Hills of 300 m every 2 km over a floor that climbs north, and a sea in the west.
#[allow(clippy::cast_possible_truncation)]
fn hills(x: f64, z: f64) -> f32 {
    if x < -3_000.0 { -80.0 } else { (140.0 - 0.01 * z + 300.0 * (x / 320.0).sin().powi(8) * (z / 450.0).cos().powi(2)) as f32 }
}

fn samples(x: f64, z: f64) -> DVec2 {
    (DVec2::new(x, z) + 128.0) / TEXEL_M
}

#[test]
fn the_low_ground_is_the_valleys_and_the_waters_surface() {
    let land = land(hills);
    let made = wanted(None, samples(0.0, 0.0), 8, 2.0, &land);
    let low = made.low();
    assert_eq!(low.len(), SIZE * SIZE);
    for (i, h) in low.iter().enumerate() {
        let at = meters(made.corner + I64Vec2::new(to_i64(i % SIZE), to_i64(i / SIZE)));
        assert!(h.is_finite() && *h >= 2.0, "{at}: {h}");
        if at.x < -5_000.0 {
            assert!((h - 2.0).abs() < 1e-3, "the sea at {at}: {h}");
        } else if at.x > -1_000.0 {
            assert!((h - hills(0.0, at.y)).abs() < 30.0, "{at}: {h}, the valleys lie at {}", hills(0.0, at.y));
        }
    }
    // No land at all: the water, never a hole.
    assert!(wanted(None, samples(0.0, 0.0), 8, 2.0, &TerrainHeights::new()).low().iter().all(|h| (*h - 2.0).abs() < 1e-3));
}

/// A place keeps its value exactly when the grid follows the camera, so the fog on it does not jump.
#[test]
fn a_recenter_changes_no_place() {
    let land = land(hills);
    let a = wanted(None, samples(0.0, 0.0), 8, 0.0, &land);
    assert_eq!(wanted(Some(a.corner), samples(400.0, -400.0), 8, 0.0, &land).corner, a.corner, "kept near its middle");
    let b = wanted(Some(a.corner), samples(700.0, -900.0), 8, 0.0, &land);
    let by = b.corner - a.corner;
    assert_eq!(by, I64Vec2::new(11, -14));
    let (la, lb) = (a.low(), b.low());
    let n = to_i64(SIZE);
    let at = |v: &[f32], p: I64Vec2| (p.cmpge(I64Vec2::ZERO).all() && p.cmplt(I64Vec2::splat(n)).all()).then(|| v[usize::try_from(p.y * n + p.x).expect("inside")]);
    let mut both = 0;
    for z in 0..n {
        for x in 0..n {
            let p = I64Vec2::new(x, z);
            if let (Some(a), Some(b)) = (at(&la, p), at(&lb, p - by)) {
                assert!((a - b).abs() < 1e-3, "{p}: {a} {b}");
                both += 1;
            }
        }
    }
    assert!(both > 50_000);
}

/// The system in an app with the clouds' own bindings of its tunables.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), sf_tunables_bevy::TunablesPlugin));
    app.init_asset::<Shader>().init_asset::<Mesh>().init_asset::<StandardMaterial>();
    app.add_plugins((sf_atmos_bevy::CloudsPlugin::default(), FogGroundPlugin));
    app.insert_resource(TerrainOrigin(sf_coords::WorldPos::ORIGIN)).init_resource::<TerrainHeightsMap>();
    app.insert_resource(sf_weather_bevy::WeatherLookScale { valley: true, ..default() });
    app.world_mut().spawn((TerrainCamera, Transform::default(), GlobalTransform::default()));
    app
}

/// Runs until the ground is newer than `generation`, or the time is up.
fn settle(app: &mut App, generation: u64) -> FogGround {
    for _ in 0..400 {
        app.update();
        if app.world().resource::<FogGround>().generation > generation {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.world().resource::<FogGround>().clone()
}

#[test]
fn the_ground_follows_the_terrain_and_its_radius_tunable() {
    let mut app = app();
    assert_eq!(settle(&mut app, 100).generation, 0, "no terrain: the flat ground stays");
    let ws = mw_world::ids::exterior();
    app.world_mut().resource_mut::<TerrainHeightsMap>().0.insert(ws.clone(), land(hills));
    let first = settle(&mut app, 0);
    assert_eq!((first.generation, first.size, first.low.len()), (1, 256, SIZE * SIZE));
    let middle = first.corner + 0.5 * f64::from(first.size) * first.texel_m;
    assert!(middle.abs().max_element() <= 1.5 * TEXEL_M, "around the camera: {middle}");
    // A finer tile streams in: nothing to make anew.
    let fine = HeightTile::flat(TileCoord::new(0, 0, 0), 500.0);
    app.world_mut().resource_mut::<TerrainHeightsMap>().0.get_mut(&ws).expect("land").insert(Arc::new(ResidentTile::new(fine)));
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(app.world().resource::<FogGround>().generation, 1);

    app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("sky.fog.valley_ground_radius_m", "64", sf_tunables_bevy::SetBy::Console));
    let narrow = settle(&mut app, 1);
    assert_eq!(narrow.generation, 2, "the override reaches the ground");
    let mean = |g: &FogGround| g.low.iter().map(|h| f64::from(*h)).sum::<f64>() / g.low.len() as f64;
    assert!(mean(&narrow) > mean(&first) + 10.0, "a small radius climbs the hills: {} against {}", mean(&narrow), mean(&first));
}
