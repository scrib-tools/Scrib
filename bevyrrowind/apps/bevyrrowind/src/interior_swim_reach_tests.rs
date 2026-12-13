//! WA-21 reachability (water-adapter.md "Interiors", IP-3): the `wa-interior-swim` scene's camera
//! stands on the arrival marker of a real door into a flooded interior, and within a short walk of
//! it the interior's water is deep enough to swim, with air above it, and in the CPU query the game
//! builds (IP-1), so the swim rule, breath and the camera medium run there (IP-2's tests).
//!
//! Over the installed game: the worldspaces and door arrivals as `mw_world` builds them
//! (`WorldRecords::build`, `worldspaces::door_ends`: an arrival is a door's `DODT` marker); the
//! interior's water from `mw_environment_bevy::water::add_interiors` over `MwWaterSource`; the floor
//! and the rock from the visible triangles of every placed model in the cell (`mw_nif`, each
//! placement's transform; interiors have no `LAND`). A point counts as swimmable where a ray down
//! from just over the level first meets a triangle `SWIM_DEPTH_M` or more under the level and a ray
//! up meets the cave's ceiling no closer than `HEADROOM_M` (inside the cell, not in a rock). Not
//! covered: the walk from the arrival to the water (only the distance is proven), collision meshes
//! that differ from the visible ones, the picture. Ignored: needs a Morrowind install (skips with a
//! line without one). The scan prints every flooded interior's best arrival.

use std::collections::{BTreeMap, HashMap};

use glam::{Affine3A, DVec3, Vec3};
use sf_water::{WaterKind, WaterQuery, WaterWorld};
use sf_world::WorldspaceId;

const SCENE: &str = "wa-interior-swim";
const CHECK: &str = "WA-21";
/// Water over the floor at a swimmable point: a 1.8 m body standing there is under, m.
const SWIM_DEPTH_M: f32 = 2.0;
/// Air over the surface there, a body's height: the swimmer surfaces into the open, not under a
/// walkway or inside a rock (the first scan, at 0.5 m, counted the water under walkways), m.
const HEADROOM_M: f32 = 2.0;
/// How far (horizontally) from the arrival the swimmable water must be, m.
const REACH_M: f32 = 10.0;
/// The scan's grid step, m.
const STEP_M: f32 = 0.5;
/// Arrivals scanned: their floor within this of the interior's level (the water at the door's height), m.
const NEAR_LEVEL_M: f32 = 4.0;
/// The rays start this far over the level, m.
const OVER_M: f32 = 0.05;
/// The scene's eye over the arrival's floor, m.
const EYE_M: f64 = 1.6;

/// A placed model's visible triangles and their box (engine metres).
struct Mesh {
    lo: Vec3,
    hi: Vec3,
    tris: Vec<[Vec3; 3]>,
}

/// Every placed model of `cell` (no actors, no editor markers), in world space.
fn meshes(db: &sf_records::RecordDb, vfs: &sf_vfs::Vfs, cell: &tes3::esp::Cell, cache: &mut HashMap<String, Option<Vec<[Vec3; 3]>>>) -> Vec<Mesh> {
    let mut out = Vec::new();
    for p in mw_world::cell_placements(db, cell).0 {
        let Some(model) = p.model.filter(|_| !p.editor_only && p.kind != mw_world::BaseKind::Actor) else { continue };
        let Some(local) = cache.entry(model.clone()).or_insert_with(|| super::shafts_reach_tests::model_tris(vfs, &model)) else { continue };
        let tr = p.transform;
        let t = Affine3A::from_scale_rotation_translation(Vec3::splat(tr.scale), glam::Quat::from_array(tr.rotation), Vec3::from_array(tr.translation));
        let tris: Vec<[Vec3; 3]> = local.iter().map(|tri| tri.map(|v| t.transform_point3(v))).collect();
        let (lo, hi) = tris.iter().flatten().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), &c| (a.min(c), b.max(c)));
        if !tris.is_empty() {
            out.push(Mesh { lo, hi, tris });
        }
    }
    out
}

/// Distance along the vertical ray from `p` (`up` or down) to the nearest triangle, either side.
fn vertical_hit(p: Vec3, up: bool, meshes: &[Mesh]) -> Option<f32> {
    let dir = if up { Vec3::Y } else { Vec3::NEG_Y };
    let mut best: Option<f32> = None;
    for m in meshes {
        let ahead = if up { m.hi.y >= p.y } else { m.lo.y <= p.y };
        if !ahead || p.x < m.lo.x || p.x > m.hi.x || p.z < m.lo.z || p.z > m.hi.z {
            continue;
        }
        for [v0, v1, v2] in &m.tris {
            // Möller-Trumbore.
            let (e1, e2) = (*v1 - *v0, *v2 - *v0);
            let pvec = dir.cross(e2);
            let det = e1.dot(pvec);
            if det.abs() < 1e-9 {
                continue;
            }
            let tvec = p - *v0;
            let u = tvec.dot(pvec) / det;
            let qvec = tvec.cross(e1);
            let v = dir.dot(qvec) / det;
            let t = e2.dot(qvec) / det;
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 1e-4 && best.is_none_or(|b| t < b) {
                best = Some(t);
            }
        }
    }
    best
}

/// The swimmable points within `REACH_M` of `at` (XZ) in water at `level`: (point, depth, headroom).
fn swimmable(at: Vec3, level: f32, meshes: &[Mesh]) -> Vec<(Vec3, f32, f32)> {
    #[allow(clippy::cast_possible_truncation, reason = "a small grid")]
    let n = (REACH_M / STEP_M) as i32;
    let mut out = Vec::new();
    for i in -n..=n {
        for k in -n..=n {
            #[allow(clippy::cast_precision_loss, reason = "a small grid")]
            let d = Vec3::new(i as f32, 0.0, k as f32) * STEP_M;
            if d.length() > REACH_M {
                continue;
            }
            let p = Vec3::new(at.x + d.x, level + OVER_M, at.z + d.z);
            let (Some(down), Some(up)) = (vertical_hit(p, false, meshes), vertical_hit(p, true, meshes)) else { continue };
            let depth = down - OVER_M;
            if depth >= SWIM_DEPTH_M && up >= HEADROOM_M {
                out.push((p, depth, up));
            }
        }
    }
    out
}

#[test]
#[ignore = "needs a Morrowind install; proves the WA-21 scene's door leads to swimmable interior water"]
fn wa_interior_swim_scene_reaches_deep_water() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let (vfs, content) = mw_boot_bevy::load(&install, false).expect("content loads");
    let db = &content.db;

    // Every flooded interior, its pool in the query as the game builds it.
    let records = mw_world::WorldRecords::build(db);
    let worldspaces: BTreeMap<WorldspaceId, sf_world::Worldspace> = records.worldspaces.into_iter().collect();
    let exterior = mw_world::ids::exterior();
    let mut world = WaterWorld::new();
    let levels = mw_environment_bevy::water::add_interiors(&mut world, &mw_water::MwWaterSource, &worldspaces, &exterior);
    let cells: HashMap<WorldspaceId, &tes3::esp::Cell> =
        db.iter::<tes3::esp::Cell>().filter(|(_, c)| c.is_interior()).map(|(_, c)| (mw_world::ids::worldspace_of(c), c)).collect();
    let (ends, _) = mw_world::worldspaces::door_ends(db);
    eprintln!("{} flooded interiors, {} door ends", levels.len(), ends.len());

    // The scan: every arrival into a flooded interior near its level, its swimmable water nearby.
    let mut cache = HashMap::new();
    let mut cell_meshes: HashMap<WorldspaceId, Vec<Mesh>> = HashMap::new();
    let mut found: Vec<(String, f32, f32, usize, f32, DVec3)> = Vec::new();
    for end in &ends {
        let Some(&level) = levels.get(&end.destination) else { continue };
        let Some(cell) = cells.get(&end.destination) else { continue };
        let meshes = cell_meshes.entry(end.destination.clone()).or_insert_with(|| meshes(db, &vfs, cell, &mut cache));
        let arrival = end.arrival.pos.to_f64().as_vec3();
        let Some(drop) = vertical_hit(arrival + Vec3::Y * 0.5, false, meshes) else { continue };
        let floor = arrival.y + 0.5 - drop;
        if (floor - level).abs() > NEAR_LEVEL_M {
            continue;
        }
        let wet = swimmable(arrival, level, meshes);
        let Some(nearest) = wet.iter().map(|(p, _, _)| Vec3::new(p.x - arrival.x, 0.0, p.z - arrival.z).length()).min_by(f32::total_cmp) else { continue };
        found.push((cell.name.clone(), level, floor - level, wet.len(), nearest, DVec3::new(f64::from(arrival.x), f64::from(floor), f64::from(arrival.z))));
    }
    // Each interior's best arrival (dry feet first: the player walks in, then nearest water, then
    // most of it), best first.
    let best = |a: &(String, f32, f32, usize, f32, DVec3), b: &(String, f32, f32, usize, f32, DVec3)| {
        (a.2 < 0.0).cmp(&(b.2 < 0.0)).then_with(|| a.4.total_cmp(&b.4)).then_with(|| b.3.cmp(&a.3))
    };
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| best(a, b)));
    found.dedup_by(|a, b| a.0 == b.0);
    found.sort_by(best);
    eprintln!("{} flooded interiors with swimmable water within {REACH_M} m of an arrival:", found.len());
    for (name, level, floor, n, nearest, at) in &found {
        eprintln!("  {name:?}: level {level:.2} m, arrival floor {floor:+.2} m over it at ({:.1}, {:.2}, {:.1}), {n} points, nearest {nearest:.1} m", at.x, at.y, at.z);
    }
    assert!(!found.is_empty(), "some flooded interior is reachable from its door");

    // The scene: registered, names the check, its camera on an arrival of a candidate.
    let scenes = super::parse(&mw_base::GAME.text("scenes.ron"), "built-in").expect("scenes.ron parses");
    let scene = scenes.iter().find(|s| s.name == SCENE).expect("the scene is registered");
    assert!(scene.checks.iter().any(|c| c == CHECK), "{SCENE} names {CHECK}");
    let cell = scene.cell.as_deref().expect("the scene names its cell");
    let ws = mw_world::ids::interior(cell);
    let level = *levels.get(&ws).expect("the scene's cell is flooded");
    let raw = scene.camera.as_deref().expect("the scene fixes its camera");
    let (eye, _) = crate::parse_exterior_camera(raw, &mut |_, _| 0.0).expect("camera parses");
    let floor = found.iter().find(|f| mw_world::ids::interior(&f.0) == ws).expect("the scene's cell is a candidate").5;
    assert!((eye.x - floor.x).abs() < 0.1 && (eye.z - floor.z).abs() < 0.1 && (eye.y - floor.y - EYE_M).abs() < 0.1, "the eye stands on the arrival: {eye:?} vs {floor:?}");
    let wet = swimmable(eye.as_vec3(), level, &cell_meshes[&ws]);
    let flat = |p: Vec3| Vec3::new(p.x - eye.as_vec3().x, 0.0, p.z - eye.as_vec3().z).length();
    let near = wet.iter().map(|w| w.0).min_by(|a, b| flat(*a).total_cmp(&flat(*b))).expect("swimmable water within reach");
    eprintln!("{SCENE}: nearest swimmable water at ({:.1}, {:.2}, {:.1}), {:.1} m from the eye", near.x, near.y, near.z, flat(near));
    let (p, depth, headroom) = wet.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)).expect("swimmable water within reach");
    eprintln!("{SCENE}: {:?} level {level:.2} m, {} swimmable points within {REACH_M} m, deepest {depth:.2} m (headroom {headroom:.2} m)", cell, wet.len());

    // The IP-1 path: the query answers the interior's still pool there.
    let s = world.sample(&ws, sf_coords::WorldPos::from_f64(p.as_dvec3())).expect("the pool is in the query");
    assert_eq!(s.kind, WaterKind::Pool);
    assert!((s.height - f64::from(level)).abs() < 1e-4, "the pool's surface is the cell's level");
}
