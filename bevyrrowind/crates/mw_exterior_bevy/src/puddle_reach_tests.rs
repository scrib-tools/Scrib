//! SW-PUD1 is reachable (superfargoth surface-weather.md "Puddle water level"): from the scene `puddles`' camera, over the last
//! bake's ground, cobbled level ground stands in view with water in its gaps and dry tops, by the shader's CPU twin.
//!
//! `cargo test -p mw_exterior_bevy --lib puddle_reach -- --ignored --nocapture`: needs an install and its bake.

use glam::DVec3;
use sf_surface_bevy::sf_surface::layer::{self, PuddleLook};
use sf_terrain_bevy::sf_terrain::bake::BakedTerrain;

use crate::terrain_blend_reach_tests::{Corner, hits, scene_camera};

/// Caldera's streets (render metres) and how far around them the test looks.
const PLACE: DVec3 = DVec3::new(-175.0, 0.0, -290.0);
const REACH: f64 = 90.0;

#[test]
#[allow(clippy::many_single_char_names, clippy::cast_precision_loss, clippy::cast_possible_truncation)]
#[ignore = "needs a Morrowind install and its bake; proves SW-PUD1's camera sees cobbles with standing water"]
fn the_scene_s_camera_sees_cobbles_with_water_in_the_gaps() {
    let Some(bake) = mw_testkit::bake() else { return };
    let baked = BakedTerrain::new(bake.store.clone(), &bake.manifest, mw_bake::world::exterior());
    let table = baked.layer_table().expect("a layer table").expect("it decodes");
    let corner = Corner::load(bake, PLACE, REACH + 20.0);
    let ground = |x: f64, z: f64| corner.ground(x, z).unwrap_or(0.0);
    let noise = sf_surface_bevy::sf_surface::view::noise_atlas();
    let size = f64::from(sf_surface_bevy::sf_surface::view::NOISE_SIZE);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let pool_noise = |x: f64, z: f64| {
        let at = |v: f64, o: f64| ((v / f64::from(layer::POOL_TILE_M) + o).rem_euclid(1.0) * size) as usize;
        f32::from(noise[at(z, 0.57) * size as usize + at(x, 0.31)][1]) / 255.0
    };

    // Cobbled samples of the finest tiles: (place, water in a gap, water on a top, hollow).
    let mut wet = Vec::new();
    let (mut cobbles, mut hollows) = (0, Vec::new());
    for c in baked.tiles().into_iter().filter(|c| c.level == 0) {
        let (o, e) = (c.origin().to_f64(), f64::from(c.extent()));
        if (o.x + e * 0.5 - PLACE.x).abs() > REACH + e || (o.z + e * 0.5 - PLACE.z).abs() > REACH + e {
            continue;
        }
        let Some(map) = baked.tile(c).and_then(Result::ok).and_then(|t| t.layers) else { continue };
        let n = map.slots.len().isqrt();
        for (i, j) in (0..n - 1).flat_map(|j| (0..n - 1).map(move |i| (i, j))) {
            let (x, z) = (o.x + e * i as f64 / (n - 1) as f64, o.z + e * j as f64 / (n - 1) as f64);
            let heaviest = map.sample(i, j).into_iter().max_by_key(|s| s.1).expect("four slots");
            let Some(info) = table.layers.iter().find(|l| l.id == heaviest.0 && l.record.to_lowercase().contains("cobble")) else { continue };
            if (x - PLACE.x).hypot(z - PLACE.z) > REACH || heaviest.1 < 200 {
                continue;
            }
            cobbles += 1;
            let h = |dx: f64, dz: f64| ground(x + dx, z + dz) as f32;
            let (g, basin) = layer::ground([h(2.0, 0.0), h(-2.0, 0.0), h(0.0, 2.0), h(0.0, -2.0)], h(0.0, 0.0), 2.0);
            let up = layer::up_of_gradient(g);
            hollows.push(basin);
            let water = |height: f32| layer::puddle(1.0, layer::pool(pool_noise(x, z), basin), basin, layer::relief_share(height, info.mean_height, info.p90_height), up, PuddleLook::DEFAULT);
            if water(2.0 * info.mean_height - info.p90_height) > 0.9 && water(info.p90_height) < 0.05 {
                wet.push(DVec3::new(x, ground(x, z), z));
            }
        }
    }
    for l in table.layers.iter().filter(|l| l.record.to_lowercase().contains("cobble")) {
        println!("{}: mean {:.2} high point {:.2}", l.record, l.mean_height, l.p90_height);
    }
    hollows.sort_by(f32::total_cmp);
    let q = |f: usize| hollows.get(hollows.len() * f / 100).copied().unwrap_or_default();
    println!("{cobbles} cobbled samples, {} with water in the gaps and dry tops; hollow p50 {:.3} p90 {:.3} p99 {:.3} m", wet.len(), q(50), q(90), q(99));

    // Samples stand 1 m apart: each is about a square metre of street.
    // Wet cobbles 2-12 m ahead, within 30 degrees of the look, no large static between.
    let big: Vec<_> = corner.placed.iter().filter(|p| p.radius > 1.0).collect();
    let seen = |eye: DVec3, dir: DVec3| {
        wet.iter()
            .filter(|p| {
                let flat = DVec3::new(p.x - eye.x, 0.0, p.z - eye.z);
                (2.0..12.0).contains(&flat.length()) && flat.normalize().dot(dir) > 0.866 && !big.iter().any(|b| hits(eye, **p, b.centre, f64::from(b.radius) * 0.7))
            })
            .count()
    };
    let mut best: Vec<(usize, DVec3, DVec3)> = Vec::new();
    for p in wet.iter().step_by(7) {
        let eye = *p + DVec3::Y * 1.7;
        for a in 0..8 {
            let dir = DVec3::new((f64::from(a) * 0.785).cos(), 0.0, (f64::from(a) * 0.785).sin());
            best.push((seen(eye, dir), eye, dir));
        }
    }
    best.sort_by_key(|b| std::cmp::Reverse(b.0));
    for (n, eye, dir) in best.iter().take(3) {
        println!("candidate: {n} from {:.0},+1.7,{:.0} to {:.0},+0.2,{:.0}", eye.x, eye.z, eye.x + dir.x * 7.0, eye.z + dir.z * 7.0);
    }
    let (eye, target) = scene_camera("puddles", &ground);
    let look = target - eye;
    let n = seen(eye, DVec3::new(look.x, 0.0, look.z).normalize());
    println!("the scene's camera sees {n}");
    assert!((1.2..2.2).contains(&(eye.y - ground(eye.x, eye.z))));
    assert!(n >= 15, "cobbles with standing water in view: {n}");
}

/// The scene names the kit, the kit parses and every row binds a live tunable of the surface crate (no dead row).
#[test]
fn the_panel_s_rows_bind_live_tunables() {
    assert!(mw_base::GAME.text("scenes.ron").contains(r#"kit: "puddles""#));
    let kit = sf_scenekit_bevy::sf_scenekit::Kit::parse(&mw_base::GAME.text("levels/puddles.kit.ron")).expect("the kit parses");
    let names: Vec<&str> = kit.tunables().collect();
    assert_eq!(names.len(), 4);
    for name in names {
        assert!(sf_surface_bevy::TUNABLES.iter().any(|d| d.name() == name), "{name}");
    }
}
