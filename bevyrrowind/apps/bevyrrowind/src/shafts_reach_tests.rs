//! WA-20 reachability (`superfargoth/docs/specs/water-shafts.md` Verification): the `wa-shafts`
//! scene's camera 4.5 m under the sea just north of the ship moored at the real Seyda Neen docks
//! reaches what the underwater light shafts need: it is `Under` on every frame of two minutes of
//! clear-weather waves, the High tier draws the shafts volume with the switch on by default, the
//! camera's body (the optics record the post reads at the lens) scatters forward (`phase_g` > 0),
//! the sun is the shadowed key light above the horizon at the scene's hour, there is open water
//! above the eye, and inside the sun's first two cascades and the volume's far end the view ray
//! toward the sun crosses lit water and the ship's hull shadow, the ray turned to the docks theirs;
//! no mesh comes within 1.5 m of the eye.
//!
//! Over the installed game: the scene's camera from the built-in registry; the sea and its wave twin
//! as the host builds them under clear weather and the near plane of the exterior camera
//! (`waterline_reach_tests`); the optics map as the shore bake leaves it (`caustics_reach_tests`),
//! read at the lens's centre as `WaterMediums::update` does (`optics_index_at`); the cascades from
//! `SunShadowQuality::default()` (the `shadow.sun.*` defaults); the shafts' far end from
//! `water.shafts.far_m`'s default; the sun from `SkySettings::default()` on `view`'s day. The shadow
//! test casts the unrefracted sun ray (the CSM's projection, which the shafts inject samples at the
//! froxel) from points on the view ray against the visible triangles of every placed model near
//! the eye (the NIFs as `mw_nif` loads them, each placement's transform). Not covered: alpha-tested
//! cut-outs (a tree's leaf cards block the ray whole), the terrain's own shadow, the cloud cookie,
//! the picture itself. Ignored: needs a Morrowind install (skips with a line without one).

use std::collections::HashMap;

use glam::{Affine3A, DVec3, Vec3};
use mw_environment_bevy::quality_tunables::WaterQuality;
use mw_water::{WaterIni, optics_records};
use mw_weather::WeatherType;
use sf_sky_bevy::SunShadowQuality;
use sf_sky_bevy::sf_sky::{SkyClock, SkySettings, Weather};
use sf_vfs::VfsPath;
use sf_water::{CameraMedium, MediumState, WaterKind, WaterQuery, optics_index_at};
use sf_water_bevy::{WATER_SHAFTS, WATER_SHAFTS_SLICES, WaterLook};

const SCENE: &str = "wa-shafts";
const CHECK: &str = "WA-20";
/// The day `view` runs on (`--day`'s default, `main.rs`).
const VIEW_DAY: f64 = 172.0;
/// The spec's camera: 3-5 m under (water-shafts.md Verification WA-20), m.
const UNDER_M: (f64, f64) = (3.0, 5.0);
/// The eye stays clear of the bed, m.
const BED_CLEARANCE_M: f64 = 0.5;
/// Two minutes of waves at 10 Hz.
const FRAMES: u32 = 1200;
const DT_S: f64 = 0.1;
/// "The CSM's first cascades": the first two.
const FIRST_CASCADES: usize = 2;
/// The view ray's samples: step, and how far under the level a sample must stay to count as water, m.
const STEP_M: f64 = 0.25;
const SURFACE_MARGIN_M: f64 = 0.5;
/// The models whose shadow the check asks about: the moored ship's hull, then the docks' statics.
const HULL_OR_PIER: [&str; 2] = ["ex_de_ship.nif", "ex_de_docks"];
/// No mesh this close to the eye (the near plane clear of the hull and the pilings), m.
const CLEARANCE_M: f32 = 1.5;
/// Placements searched for casters: those whose box comes this close to the eye, m.
const SEARCH_M: f32 = 80.0;

/// A placed model's visible triangles and their world box (engine metres).
struct Caster {
    model: String,
    lo: Vec3,
    hi: Vec3,
    tris: Vec<[Vec3; 3]>,
}

/// A model's visible (not collision) triangles in model space, as the renderer draws them.
pub(super) fn model_tris(vfs: &sf_vfs::Vfs, model: &str) -> Option<Vec<[Vec3; 3]>> {
    let bytes = vfs.read(&VfsPath::new(model).ok()?).ok()?;
    let m = mw_nif::load(&bytes).ok()?;
    let world = mw_nif::world_transforms(&m);
    let mut tris = Vec::new();
    for (node, t) in m.nodes.iter().zip(&world) {
        let Some(mesh) = node.mesh.filter(|_| node.visible).map(|i| &m.meshes[i]).filter(|mesh| !mesh.collision) else { continue };
        let t = Affine3A::from_cols_array(&t.to_cols_array());
        let at = |i: u32| t.transform_point3(Vec3::from_array(mesh.positions[i as usize]));
        tris.extend(mesh.indices.as_chunks::<3>().0.iter().map(|&[i0, i1, i2]| [at(i0), at(i1), at(i2)]));
    }
    Some(tris)
}

/// Every placed model near `eye` in the exterior cells around grid `(gx, gy)`, in world space.
fn casters(db: &sf_records::RecordDb, vfs: &sf_vfs::Vfs, (gx, gy): (i32, i32), eye: Vec3) -> Vec<Caster> {
    let mut models: HashMap<String, Option<Vec<[Vec3; 3]>>> = HashMap::new();
    let mut out = Vec::new();
    for (_, cell) in db.iter::<tes3::esp::Cell>().filter(|(_, c)| !c.is_interior()) {
        let (x, y) = cell.data.grid;
        if (x - gx).abs() > 1 || (y - gy).abs() > 1 {
            continue;
        }
        for p in mw_world::cell_placements(db, cell).0 {
            let Some(model) = p.model.filter(|_| !p.editor_only && p.kind != mw_world::BaseKind::Actor) else { continue };
            let Some(local) = models.entry(model.clone()).or_insert_with(|| model_tris(vfs, &model)) else { continue };
            let tr = p.transform;
            let t = Affine3A::from_scale_rotation_translation(Vec3::splat(tr.scale), glam::Quat::from_array(tr.rotation), Vec3::from_array(tr.translation));
            let tris: Vec<[Vec3; 3]> = local.iter().map(|tri| tri.map(|v| t.transform_point3(v))).collect();
            let (lo, hi) = tris.iter().flatten().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), &c| (a.min(c), b.max(c)));
            if !tris.is_empty() && eye.clamp(lo, hi).distance(eye) <= SEARCH_M {
                out.push(Caster { model, lo, hi, tris });
            }
        }
    }
    out
}

/// Whether the ray from `p` toward `dir` meets the box (slab test, ahead of `p`).
fn box_hit(p: Vec3, dir: Vec3, c: &Caster) -> bool {
    let inv = dir.recip();
    let (t0, t1) = ((c.lo - p) * inv, (c.hi - p) * inv);
    let (near, far) = (t0.min(t1).max_element(), t0.max(t1).min_element());
    far >= near.max(0.0)
}

/// Whether the ray from `p` toward `dir` meets one of the caster's triangles, from either side
/// (Möller-Trumbore).
fn ray_hits(p: Vec3, dir: Vec3, c: &Caster) -> bool {
    hit_within(p, dir, c, f32::INFINITY)
}

/// Whether that ray meets one of the triangles within `max_t` (`dir` a unit vector: metres).
fn hit_within(origin: Vec3, dir: Vec3, caster: &Caster, max_t: f32) -> bool {
    box_hit(origin, dir, caster)
        && caster.tris.iter().any(|[v0, v1, v2]| {
            let (edge1, edge2) = (*v1 - *v0, *v2 - *v0);
            let pvec = dir.cross(edge2);
            let det = edge1.dot(pvec);
            if det.abs() < 1e-9 {
                return false;
            }
            let tvec = origin - *v0;
            let bary_u = tvec.dot(pvec) / det;
            let qvec = tvec.cross(edge1);
            let bary_v = dir.dot(qvec) / det;
            let dist = edge2.dot(qvec) / det;
            bary_u >= 0.0 && bary_v >= 0.0 && bary_u + bary_v <= 1.0 && dist > 1e-4 && dist <= max_t
        })
}


/// The view ray's water samples within `reach`, each with the caster that shadows it (a hull or pier first, if any).
fn view_samples<'c>(heights: &mut mw_world::terrain::HeightSampler<'_>, casters: &'c [Caster], eye: DVec3, dir: DVec3, sun: Vec3, reach: f64) -> Vec<Option<&'c Caster>> {
    let mut out = Vec::new();
    let mut t = STEP_M;
    while t <= reach {
        let p = eye + dir * t;
        if p.y > -SURFACE_MARGIN_M || super::caustics_reach_tests::bed(heights, p.x, p.z).is_some_and(|b| p.y <= b) {
            break;
        }
        let hits = |c: &&Caster| ray_hits(p.as_vec3(), sun, c);
        out.push(casters.iter().filter(|c| HULL_OR_PIER.iter().any(|w| c.model.contains(w))).find(hits).or_else(|| casters.iter().find(hits)));
        t += STEP_M;
    }
    out
}

#[test]
#[ignore = "needs a Morrowind install; proves the WA-20 shafts scene reaches the shafts and a dock's shadow"]
fn wa_shafts_scene_reaches_the_shafts() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let (vfs, content) = mw_boot_bevy::load(&install, false).expect("content loads");
    let db = &content.db;

    // The scene: registered, names the check, clear weather, its camera 3-5 m under over the bed.
    let scenes = super::parse(&mw_base::GAME.text("scenes.ron"), "built-in").expect("scenes.ron parses");
    let scene = scenes.iter().find(|s| s.name == SCENE).expect("the scene is registered");
    assert!(scene.checks.iter().any(|c| c == CHECK), "{SCENE} names {CHECK}");
    assert!(scene.flags.windows(2).any(|w| w[0] == "--weather" && w[1] == "clear"), "{SCENE} fixes a clear sky");
    assert!(!scene.flags.iter().any(|f| f == "--day"), "{SCENE} keeps view's day");
    let hour = scene.hour.expect("the scene fixes its hour");
    let raw = scene.camera.as_deref().expect("the scene fixes its camera");
    let mut heights = mw_world::terrain::HeightSampler::new(db);
    let (eye, target) = crate::parse_exterior_camera(raw, &mut |x, z| crate::ground_m(&mut heights, x, z)).expect("camera parses");
    let dir = (target - eye).normalize();
    let bed = super::caustics_reach_tests::bed(&mut heights, eye.x, eye.z).expect("terrain under the eye");
    eprintln!("{SCENE}: eye ({:.1}, {:.2}, {:.1}), looking {:.0} deg up, bed {bed:.2} m", eye.x, eye.y, eye.z, dir.y.asin().to_degrees());
    assert!((UNDER_M.0..=UNDER_M.1).contains(&-eye.y), "the eye is 3-5 m under ({:.2} m)", -eye.y);
    assert!(eye.y - bed >= BED_CLEARANCE_M, "the eye floats over the bed ({:.2} m above it)", eye.y - bed);

    // Under on every frame of the clear sea's waves, the ocean at the lens.
    let rotation = bevy::prelude::Transform::from_translation(eye.as_vec3()).looking_at(target.as_vec3(), Vec3::Y).rotation;
    let plane = super::waterline_reach_tests::near_plane(eye, rotation);
    let (exterior, mut world, _, _) = super::waterline_reach_tests::sea(db, &install, WeatherType::Clear);
    let hysteresis = sf_water_bevy::WATER_MEDIUM_HYSTERESIS_M.default_value();
    let mut medium = CameraMedium::default();
    let mut under = 0;
    for frame in 0..FRAMES {
        world.step(f64::from(frame) * DT_S);
        medium.update(&plane, |p| world.sample(&exterior, p), hysteresis);
        under += u32::from(medium.state == MediumState::Under);
    }
    eprintln!("{FRAMES} frames: Under on {under}");
    assert_eq!(under, FRAMES, "the camera is Under on every frame");
    assert_eq!(medium.kind, Some(WaterKind::Ocean), "the lens's body is the ocean");

    // The tier and the switch: High draws the volume, the shafts are on by default.
    let grid = WaterQuality::High.shafts(WATER_SHAFTS_SLICES.default_value()).expect("High draws the shafts volume");
    eprintln!("High: shafts volume {grid:?}");
    assert!(WATER_SHAFTS.default_value(), "water.shafts is on by default");

    // The body's phase: the optics record at the lens (as the post reads it) scatters forward.
    let looks: Vec<(&'static str, WaterLook)> = optics_records(&WaterIni::default()).iter().map(|(n, o)| (*n, WaterLook::from_optics(o))).collect();
    let map = super::caustics_reach_tests::baked_optics(db);
    let (name, look) = &looks[usize::from(optics_index_at(&map, medium.centre_xz)).min(looks.len() - 1)];
    eprintln!("optics at the lens: {name}, phase_g {:.2}", look.phase_g);
    assert!(look.phase_g > 0.0, "the body's phase_g is forward");

    // The sun: the shadowed key light, above the horizon at the scene's hour.
    let sky = SkySettings::default();
    let s = sky.evaluate(&SkyClock::at(VIEW_DAY, hour, &sky.calendar), &Weather::default());
    let sun = s.sun.direction.normalize();
    eprintln!("hour {hour}: sun {:.1} deg up, toward ({:.2}, {:.2}, {:.2}), casts shadows {}", s.sun.elevation.to_degrees(), sun.x, sun.y, sun.z, s.sun.casts_shadows);
    assert!(s.sun.elevation > 0.0 && s.sun.casts_shadows, "the sun is up and the shadowed key light");
    assert!(dir.dot(sun.as_dvec3()) > 0.0, "the camera looks toward the sun's side");

    // Shadows in view: inside the first cascades and the volume, the view ray crosses lit water and
    // water a hull or pier shadows; turned to the nearest dock section, it crosses the docks' shadow.
    let bounds = SunShadowQuality::default().splits.bounds();
    let reach = f64::from(bounds[FIRST_CASCADES - 1].min(sf_water::shafts::FAR_M.default_value()));
    let u = mw_world::convert::UNIT_METERS_F64 * mw_world::convert::CELL_UNITS;
    #[allow(clippy::cast_possible_truncation, reason = "a cell grid index")]
    let grid_xy = ((eye.x / u).floor() as i32, (-eye.z / u).floor() as i32);
    let casters = casters(db, &vfs, grid_xy, eye.as_vec3());
    eprintln!("cascade bounds {bounds:?}: reach {reach:.1} m; {} placed models near the eye", casters.len());
    assert!(!casters.iter().any(|c| ray_hits(eye.as_vec3(), Vec3::Y, c)), "open water above the eye (not under a hull or deck)");
    let around = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z, Vec3::NEG_Y, dir.as_vec3()];
    assert!(!casters.iter().any(|c| around.iter().any(|a| hit_within(eye.as_vec3(), *a, c, CLEARANCE_M))), "nothing within {CLEARANCE_M} m of the eye");
    let docks = casters
        .iter()
        .filter(|c| c.model.contains(HULL_OR_PIER[1]))
        .map(|c| ((c.lo + c.hi) * 0.5).as_dvec3())
        .min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)))
        .expect("a dock section near the eye");
    let flat = DVec3::new(docks.x - eye.x, 0.0, docks.z - eye.z).normalize() * dir.x.hypot(dir.z);
    let to_docks = DVec3::new(flat.x, dir.y, flat.z);
    eprintln!("nearest dock section at ({:.1}, {:.1}), {:.1} m away", docks.x, docks.z, (docks.x - eye.x).hypot(docks.z - eye.z));
    for (what, d, wanted) in [("toward the sun", dir, &HULL_OR_PIER[..]), ("turned to the docks", to_docks, &HULL_OR_PIER[1..])] {
        let samples = view_samples(&mut heights, &casters, eye, d, sun, reach);
        let lit = samples.iter().filter(|s| s.is_none()).count();
        let mut by: HashMap<&str, usize> = HashMap::new();
        for c in samples.iter().flatten() {
            *by.entry(c.model.as_str()).or_default() += 1;
        }
        let ours: usize = by.iter().filter(|(m, _)| wanted.iter().any(|w| m.contains(w))).map(|(_, n)| n).sum();
        #[allow(clippy::cast_precision_loss, reason = "a sample count printed in metres")]
        let span = samples.len() as f64 * STEP_M;
        eprintln!("{what}: {} water samples to {span:.1} m, {lit} lit, shadowed by {by:?}", samples.len());
        assert!(lit > 0, "{what}: the view ray crosses lit water");
        assert!(ours > 0, "{what}: the view ray crosses the shadow of {wanted:?}");
    }
}
