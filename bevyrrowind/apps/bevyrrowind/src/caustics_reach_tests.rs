//! WA-19 reachability (`superfargoth/docs/specs/water-caustics.md` Verification): the `wa-caustics`
//! scene's camera on the real Seyda Neen docks reaches what the caustics need, from above and from
//! 1 m under: its body is the ocean, the High tier rasters the caustics array, the water's optics
//! there give a caustics scale > 0, the sun is above the horizon at the scene's hour (and the dusk
//! launch's), and the view ray lands on a `LAND` bed 1-4 m deep, inside the depth and view fades.
//!
//! Over the installed game: the scene's camera from the built-in registry ("+h" over the ground or
//! the sea as `view` resolves it); the sea body from `mw_water::MwWaterSource` as the host builds it;
//! the optics as the shore bake leaves them (`mw_environment_bevy` water.rs: the wet mask of every
//! `LAND`, `ShoreField::bake`, `cell_openness`, `optics_map` with `water.swamp_enclosed_below`),
//! blended between cell centres as the GPU reads the map; the tier's array (`WaterQuality::caustics`
//! with the default planes); the sun from `SkySettings::default()` (the game's orbit) on `view`'s
//! default day; the fades from `sf_water::caustics` defaults. Not covered: the direct share of
//! the light under each weather (`s_dir`, the storm's overcast), the dock's CSM shadow, the bed's
//! texture, the picture itself. Ignored: needs a Morrowind install (skips with a line without one).

use std::collections::HashMap;

use glam::{DVec2, DVec3};
use mw_environment_bevy::quality_tunables::WaterQuality;
use mw_water::{WaterIni, optics_records};
use sf_coords::WorldPos;
use sf_sky_bevy::sf_sky::{SkyClock, SkySettings, Weather};
use sf_water::caustics::{CausticsSettings, fade, view_fade};
use sf_water::{OpticsMap, ShoreField, WaterKind, WaterSource, WorldspaceWater};
use sf_water_bevy::{WaterCausticsSettings, WaterLook};

const SCENE: &str = "wa-caustics";
const CHECK: &str = "WA-19";
/// The entry's dusk launch (`--hour`), h.
const DUSK_HOUR: f64 = 18.5;
/// The day `view` runs on (`--day`'s default, `main.rs`).
const VIEW_DAY: f64 = 172.0;
/// The spec's bed: shallow, 1-4 m deep (water-caustics.md Verification WA-19), m.
const BED_DEPTH_M: (f64, f64) = (1.0, 4.0);
/// "From 1 m under": the owner flies the free camera 1 m below the sea there, and that eye must
/// stay over the bed with room to spare, m.
const UNDER_M: f64 = 1.0;
const UNDER_CLEARANCE_M: f64 = 0.5;
/// The view ray's march: step and reach, m.
const MARCH_STEP_M: f64 = 0.02;
const MARCH_REACH_M: f64 = 60.0;

/// The bed (world metres, `None` off the terrain) at render XZ.
pub(super) fn bed(heights: &mut mw_world::terrain::HeightSampler<'_>, x: f64, z: f64) -> Option<f64> {
    let u = mw_world::convert::UNIT_METERS_F64;
    #[allow(clippy::cast_possible_truncation, reason = "world metres to game units")]
    heights.height((x / u) as f32, (-z / u) as f32).map(|h| f64::from(h) * u)
}

/// Where the ray from `eye` along `dir` first meets the terrain (or the bed under the sea).
fn first_hit(heights: &mut mw_world::terrain::HeightSampler<'_>, eye: DVec3, dir: DVec3) -> Option<DVec3> {
    let mut t = 0.0;
    while t < MARCH_REACH_M {
        let p = eye + dir * t;
        if bed(heights, p.x, p.z).is_some_and(|b| p.y <= b) {
            return Some(p);
        }
        t += MARCH_STEP_M;
    }
    None
}

/// The optics map as the shore bake leaves it (`mw_environment_bevy` water.rs `WaterInputs::build`
/// + the bake thread), over every installed `LAND` and exterior cell region.
pub(super) fn baked_optics(db: &sf_records::RecordDb) -> OpticsMap {
    let lands: Vec<((i32, i32), Vec<f32>)> =
        db.iter::<tes3::esp::Landscape>().map(|(_, l)| (l.grid, mw_world::terrain::LandData::decode(l).heights)).collect();
    let regions: HashMap<(i32, i32), String> =
        db.iter::<tes3::esp::Cell>().filter(|(_, c)| !c.is_interior()).filter_map(|(_, c)| Some((c.data.grid, c.region.clone()?))).collect();
    let bounds = mw_water::cell_bounds(lands.iter().map(|(g, _)| *g).chain(regions.keys().copied())).expect("exterior cells");
    let mask = mw_water::wet_mask(bounds, lands.iter().map(|(g, h)| (*g, h.as_slice())));
    let field = ShoreField::bake(&mask, mw_water::shore_settings());
    let open = mw_water::cell_openness(&field);
    mw_water::optics_map(bounds, |x, y| regions.get(&(x, y)).cloned(), |x, y| open.get(&(x, y)).copied(), mw_water::SWAMP_ENCLOSED_BELOW.default_value())
}

/// The caustics scale at render XZ `p`, the optics table's entries blended bilinearly between cell
/// centres as the GPU samples the map (outside it: index 0, the sea), with the records it mixes.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap, reason = "map texel indices")]
fn caustics_at(map: &OpticsMap, looks: &[(&'static str, WaterLook)], p: DVec2) -> (f32, Vec<&'static str>) {
    let q = (p - map.origin) / map.cell;
    let (i0, f) = (q.floor(), q - q.floor());
    let index = |x: i64, y: i64| {
        if x < 0 || y < 0 || x >= map.width as i64 || y >= map.height as i64 {
            0
        } else {
            map.index[y as usize * map.width + x as usize]
        }
    };
    let (mut scale, mut names) = (0.0, Vec::new());
    for (dx, dy, w) in [(0, 0, (1.0 - f.x) * (1.0 - f.y)), (1, 0, f.x * (1.0 - f.y)), (0, 1, (1.0 - f.x) * f.y), (1, 1, f.x * f.y)] {
        let (name, look) = &looks[usize::from(index(i0.x as i64 + dx, i0.y as i64 + dy))];
        #[allow(clippy::cast_possible_truncation, reason = "a blend weight")]
        let w = w as f32;
        scale += w * look.caustics;
        if w > 0.0 && !names.contains(name) {
            names.push(*name);
        }
    }
    (scale, names)
}

#[test]
#[ignore = "needs a Morrowind install; proves the WA-19 caustics scene reaches the caustics from above and below"]
#[allow(clippy::cast_possible_truncation, reason = "metres into the f32 fades")]
fn wa_caustics_scene_reaches_the_caustics() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let (_, content) = mw_boot_bevy::load(&install, false).expect("content loads");
    let db = &content.db;

    // The scene: registered, names the check, clear weather, its camera on the installed terrain.
    let scenes = super::parse(&mw_base::GAME.text("scenes.ron"), "built-in").expect("scenes.ron parses");
    let scene = scenes.iter().find(|s| s.name == SCENE).expect("the scene is registered");
    assert!(scene.checks.iter().any(|c| c == CHECK), "{SCENE} names {CHECK}");
    assert!(scene.flags.windows(2).any(|w| w[0] == "--weather" && w[1] == "clear"), "{SCENE} fixes a clear sky");
    let hour = scene.hour.expect("the scene fixes its hour");
    let raw = scene.camera.as_deref().expect("the scene fixes its camera");
    let mut heights = mw_world::terrain::HeightSampler::new(db);
    let (eye, target) = crate::parse_exterior_camera(raw, &mut |x, z| crate::ground_m(&mut heights, x, z)).expect("camera parses");
    let dir = (target - eye).normalize();
    eprintln!("{SCENE}: eye ({:.1}, {:.2}, {:.1}), looking {:.0} deg down", eye.x, eye.y, eye.z, (-dir.y).asin().to_degrees());

    // The body: the sea the host builds answers at the eye and 1 m under it.
    let exterior = mw_world::ids::exterior();
    let mut ws = sf_world::Worldspace::new("exterior");
    ws.has_terrain = true;
    ws.sea_level = Some(0.0);
    let mut bodies = Vec::new();
    mw_water::MwWaterSource.bodies(&exterior, &ws, &mut bodies);
    let water = WorldspaceWater::new(bodies);
    let under = DVec3::new(eye.x, -UNDER_M, eye.z);
    for p in [eye, under] {
        let s = water.sample(WorldPos::ORIGIN.offset(p.as_vec3())).expect("the sea answers at the eye");
        assert_eq!(s.kind, WaterKind::Ocean, "the camera's body is the ocean");
    }
    let column = -bed(&mut heights, eye.x, eye.z).expect("terrain under the eye");
    eprintln!("water under the eye: {column:.2} m");
    assert!(column >= UNDER_M + UNDER_CLEARANCE_M, "1 m under stays over the bed ({column:.2} m of water)");

    // The tier: High rasters the finest cascade's array on the default planes.
    let dims = WaterQuality::High.caustics(WaterCausticsSettings::default().planes).expect("High rasters the caustics");
    eprintln!("High: {} planes of {}^2", dims.planes, dims.grid);
    assert!(dims.planes >= 2 && dims.grid as usize == WaterQuality::High.resolution(), "the finest cascade's grid");

    // The bed in view: the view ray meets the bed 1-4 m deep, within both fades.
    let settings = CausticsSettings::default();
    let hit = first_hit(&mut heights, eye, dir).expect("the view ray meets the bed");
    let (depth, distance) = (-hit.y, (hit - eye).length());
    let (depth_fade, dist_fade) = (fade(depth as f32, &settings), view_fade(distance as f32, &settings));
    eprintln!("view ray: bed at ({:.1}, {:.2}, {:.1}), {depth:.2} m deep, {distance:.1} m away; fades {depth_fade:.3} x {dist_fade:.3}", hit.x, hit.y, hit.z);
    assert!((BED_DEPTH_M.0..=BED_DEPTH_M.1).contains(&depth), "a shallow bed in view ({depth:.2} m)");
    assert!(depth <= f64::from(settings.depth_max_m), "within depth_max_m");
    assert!(depth_fade > 0.99 && dist_fade > 0.99, "the fades keep the bed's caustics whole");
    // And from 1 m under, looking the same way: the same bed, closer.
    let hit_under = first_hit(&mut heights, under, dir).expect("from 1 m under the ray meets the bed");
    let d_under = (hit_under - under).length();
    eprintln!("from 1 m under: bed {:.2} m deep, {d_under:.1} m away", -hit_under.y);
    assert!(view_fade(d_under as f32, &settings) > 0.99 && fade(-hit_under.y as f32, &settings) > 0.0, "under: the bed's caustics in view");

    // The optics: the shore bake's map gives the bed and the eye a caustics scale.
    let records = optics_records(&WaterIni::default());
    let looks: Vec<(&'static str, WaterLook)> = records.iter().map(|(n, o)| (*n, WaterLook::from_optics(o))).collect();
    let map = baked_optics(db);
    for (what, p) in [("bed", hit), ("eye", eye)] {
        let (scale, names) = caustics_at(&map, &looks, DVec2::new(p.x, p.z));
        eprintln!("optics at the {what}: caustics {scale:.2} from {names:?}");
        assert!(scale > 0.0, "the {what}'s water has caustics");
    }

    // The sun: the key light, above the horizon at the scene's hour and the dusk launch's, on the
    // day `view` runs.
    assert!(!scene.flags.iter().any(|f| f == "--day"), "{SCENE} keeps view's day");
    let sky = SkySettings::default();
    for h in [hour, DUSK_HOUR] {
        let s = sky.evaluate(&SkyClock::at(VIEW_DAY, h, &sky.calendar), &Weather::default());
        eprintln!("hour {h}: sun {:.1} deg up, casts shadows {}", s.sun.elevation.to_degrees(), s.sun.casts_shadows);
        assert!(s.sun.elevation > 0.0 && s.sun.casts_shadows, "hour {h}: the sun is up and the shadowed key light");
    }
}
