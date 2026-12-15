//! What the owner's FG-15 check asks is there to see (CONTRIBUTING "A check is proven reachable first"): in `scene
//! valley-fog` the forecast's Foggy region fills its low ground with fog in plain view of the camera, its hills
//! stand clear, and the panel's switch is the game's.

#![allow(clippy::cast_precision_loss, reason = "grid indices and ray counts")]

use std::sync::Arc;

use bevy::math::{DVec2, DVec3};
use mw_environment_bevy::weather::WeatherSetup;
use mw_weather::WeatherType;
use sf_atmos_bevy::sf_atmos::valley_fog::{FogMapTexel, spread};
use sf_coords::WorldPos;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_terrain_bevy::sf_terrain::bake::BakedTerrain;
use sf_terrain_bevy::sf_terrain::{ResidentTile, TerrainHeights, WorldRay};
use sf_weather_bevy::sf_weather::{ValleyFogTerms, WeatherMap};

use crate::fog_ground::{LEVEL, Made, SIZE, TEXEL_M, meters, wanted};

/// `view`'s default `--day`, and the scene's hour.
const HOURS: f64 = 172.0 * 24.0 + 10.0;
/// The scene's camera: its place, how high above the ground, and what it looks at.
const CAMERA: &str = "180,+70,380,1165,38,206";
const EYE: DVec2 = DVec2::new(180.0, 380.0);
const UP: f64 = 70.0;
const TARGET: DVec3 = DVec3::new(1165.0, 38.0, 206.0);

/// The real land and the weather over it at the scene's hour, as the fog map has them.
struct Land {
    heights: TerrainHeights,
    ground: Made,
    terms: ValleyFogTerms,
    /// The fog map (`fog_map.wesl`) on the ground's lattice.
    fog: Vec<FogMapTexel>,
}

impl Land {
    fn load() -> Option<Self> {
        let (Some(game), Some(bake)) = (mw_testkit::game(), mw_testkit::bake()) else {
            eprintln!("no Morrowind install or bake; skipping");
            return None;
        };
        let baked = BakedTerrain::new(bake.store.clone(), &bake.manifest, mw_bake::world::exterior());
        let mut heights = TerrainHeights::default();
        // 2 m samples for the view, the fog ground's own level under them.
        for c in baked.tiles().into_iter().filter(|c| c.level == 2 || c.level == LEVEL) {
            let product = baked.tile(c).expect("listed").expect("decodes");
            heights.insert(Arc::new(ResidentTile { tile: product.height_tile(), bounds: product.bounds }));
        }
        let setup = WeatherSetup::build(&game.db, DVec3::new(EYE.x, 0.0, EYE.y), HOURS, None, 0);
        let mut book = (*setup.book).clone();
        book.valley_fog = true;
        let mut map = WeatherMap::new(setup.raster().expect("regions"), sf_weather_bevy::sf_weather::MAP_SIZE, TEXEL_M);
        map.update(&book, &setup.state, HOURS, 10.0, EYE);
        let terms = book.preset_record(book.preset(&WeatherType::Foggy.preset_id()).expect("Foggy")).fog.valley;
        let ground = wanted(None, (EYE + 128.0) / TEXEL_M, 8, 0.0, &heights);
        assert!(ground.tiles.iter().all(|(_, t)| t.is_some()), "the bake has the fog ground's level out to its edge");
        let fade = sf_atmos_bevy::VALLEY_FADE.default_value();
        let density = |p: DVec2| spread(fade, |dx, dz| map.texel_at(p + DVec2::new(f64::from(dx), f64::from(dz))).map_or(0.0, |t| t.e[0])) / 1_000.0;
        let texel = |(i, low): (usize, f32)| {
            let at = meters(ground.corner) + DVec2::new((i % SIZE) as f64, (i / SIZE) as f64) * TEXEL_M;
            FogMapTexel { start: low + terms.lift, density: density(at), falloff: terms.falloff }
        };
        let fog = ground.low().into_iter().enumerate().map(texel).collect();
        Some(Self { heights, ground, terms, fog })
    }

    fn height(&self, p: DVec2) -> f32 {
        self.heights.height(WorldPos::from_f64(DVec3::new(p.x, 0.0, p.y))).unwrap_or(0.0)
    }

    /// The fog map at `p`.
    fn fog(&self, p: DVec2) -> FogMapTexel {
        let at = ((p - meters(self.ground.corner)) / TEXEL_M).round().clamp(DVec2::ZERO, DVec2::splat(SIZE as f64 - 1.0)).as_usizevec2();
        self.fog[at.y * SIZE + at.x]
    }

    /// The land a ray from `eye` meets first, and the fog's transmittance up to it.
    #[allow(clippy::cast_possible_truncation)]
    fn look(&self, eye: DVec3, dir: DVec3) -> Option<(DVec3, f32)> {
        let hit = self.heights.raycast(WorldRay { origin: WorldPos::from_f64(eye), dir: dir.as_vec3() }, 8_000.0)?;
        let step = dir * f64::from(hit.distance) / 256.0;
        let depth = |i: i32| {
            let (a, b) = (eye + step * f64::from(i), eye + step * f64::from(i + 1));
            let m = 0.5 * (a + b);
            self.fog(DVec2::new(m.x, m.z)).optical_depth(a.y as f32, b.y as f32, step.length() as f32)
        };
        Some((hit.pos.to_f64(), (-(0..256).map(depth).sum::<f32>()).exp()))
    }
}

#[test]
#[allow(clippy::cast_possible_truncation)]
fn the_fog_lies_in_the_low_ground_in_view_and_the_hills_stand_clear() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"valley-fog\"").expect("the scene is registered")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains(&format!("camera: \"{CAMERA}\"")) && scene.contains("hour: 10.0"));
    assert!(!scene.contains("\"--weather\"") && !scene.contains("\"--day\""), "the regions' own weather");
    let Some(land) = Land::load() else { return };
    let eye = DVec3::new(EYE.x, f64::from(land.height(EYE)) + UP, EYE.y);
    let ahead = (TARGET - eye).normalize();
    let (right, up) = (ahead.cross(DVec3::Y).normalize(), ahead.cross(DVec3::Y).normalize().cross(ahead));
    // Rays a degree apart over the middle 40 x 20 degrees of the view.
    let most = land.fog.iter().map(|f| f.density).fold(0.0, f32::max);
    let (mut filled, mut clear, mut before) = (Vec::new(), Vec::new(), 0);
    for (x, y) in (-20..=20).flat_map(|x| (-10..=10).map(move |y| (x, y))) {
        let dir = (ahead + right * f64::from(x).to_radians().tan() + up * f64::from(y).to_radians().tan()).normalize();
        let Some((at, seen)) = land.look(eye, dir) else { continue };
        let fog = land.fog(DVec2::new(at.x, at.z));
        // Land outside the foggy region.
        if fog.density < 0.5 * most {
            before += 1;
            continue;
        }
        if at.y as f32 <= fog.start {
            filled.push(seen);
        } else if at.y as f32 > fog.start + fog.falloff {
            clear.push(seen);
        }
    }
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    println!("eye {eye}: {} rays on low ground, seen through {:.2}; {} on higher ground, {:.2}; {before} outside the region", filled.len(), mean(&filled), clear.len(), mean(&clear));
    assert!(filled.len() > 100 && mean(&filled) < 0.5, "low ground in plain view, deep in fog");
    assert!(clear.len() > 100 && mean(&clear) > mean(&filled) + 0.2, "higher ground of the region stands clear of it");
}

/// The panel is one switch between the game's new and old Foggy, without a key, and it opens on the game's default.
#[test]
fn the_panel_is_the_switch() {
    let kit = Kit::parse(&mw_base::GAME.text("levels/valley-fog.kit.ron")).expect("the kit parses");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    assert_eq!(kit.tunables().collect::<Vec<_>>(), [sf_weather_bevy::FOG_VALLEY.name()]);
    assert!(catalog.id(sf_weather_bevy::FOG_VALLEY.name()).is_some() && sf_weather_bevy::FOG_VALLEY.default_value());
    assert!(kit.quick_keys().is_empty());
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["FG-15"]);
}

/// How well each `sky.fog.valley_ground_radius_m` tells valleys from ridges over the real land.
#[test]
#[ignore = "measurement: the ground radius over the real land"]
fn the_ground_radius_over_the_real_land() {
    let Some(land) = Land::load() else { return };
    let raw: Vec<f32> = (0..SIZE * SIZE).map(|i| land.height(meters(land.ground.corner) + DVec2::new((i % SIZE) as f64, (i / SIZE) as f64) * TEXEL_M).max(0.0)).collect();
    for radius in [1_usize, 2, 3, 4, 6, 8, 12] {
        let low = wanted(Some(land.ground.corner), (EYE + 128.0) / TEXEL_M, radius, 0.0, &land.heights).low();
        // (count, as wanted): floors within 8 m of the lowest land 192 m around, in the fog; tops the same way, clear of it.
        let (mut floors, mut tops) = ([0_u32; 2], [0_u32; 2]);
        for i in (3..SIZE - 3).flat_map(|z| (3..SIZE - 3).map(move |x| z * SIZE + x)).filter(|i| raw[*i] > 2.0) {
            let around = (0..49).map(|k| raw[i + (k / 7) * SIZE + k % 7 - 3 * SIZE - 3]);
            let (lo, hi) = around.fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(h), b.max(h)));
            let start = low[i] + land.terms.lift;
            if hi - lo > 25.0 && raw[i] < lo + 8.0 {
                floors = [floors[0] + 1, floors[1] + u32::from(raw[i] < start)];
            } else if hi - lo > 25.0 && raw[i] > hi - 8.0 {
                tops = [tops[0] + 1, tops[1] + u32::from(raw[i] > start + land.terms.falloff)];
            }
        }
        let share = |v: [u32; 2]| 100.0 * f64::from(v[1]) / f64::from(v[0].max(1));
        println!("{:4} m: {:3.0} % of {} valley floors in the fog, {:3.0} % of {} tops clear", radius * 64, share(floors), floors[0], share(tops), tops[0]);
    }
}
