//! SW-11a (`superfargoth/docs/specs/swimming.md` SW-11): the owner check WA-18 is reachable on the
//! real Seyda Neen coast. Over the installed game's records and its collision bake (the same
//! `collision.cook` products the game's ground world loads, `mw_walkers_bevy/src/walkers.rs`
//! `CollisionSource`), around every dock placement of the cells about Seyda Neen it finds water
//! points where the sea at its level (`water.rs` `add`: exterior `sea_level` 0) swims the player
//! by the game's swim rule (`enter_fraction` from `fSwimHeightScale`), and asserts that the shell's
//! context probe (as `sf_action_bevy` `sense_obstacle` runs it) finds from some of them a `Mantle`
//! whose lip lies in the climb-out rule's band. It prints the best spot (the WA-18 camera start).
//! Ignored: needs a Morrowind install and the game's bake (skips with a line when either is missing).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::Vec3;
use mw_world::convert::{CELL_UNITS, UNIT_METERS_F64, meters};
use mw_world::terrain::LandData;
use sf_controller::steps::COLLISION_COOK;
use sf_controller::{
    Affordance, CollisionMesh, ContextParams, ContextProbes, ContextQuery, ContextRequest, GroundProbe, HeightSurface, Nearest,
    ProbeQuery, StaticShape, StaticWorld, TerrainProbe,
};
use sf_coords::{WorldPos, WorldTransform};
use sf_water::{Capsule, SwimParams, WaterBody, WaterQuery, WaterWorld, WorldspaceWater, swim_medium};
use tes3::esp::{GameSetting, GameSettingValue, Landscape};

/// The cells searched: Seyda Neen (-2, -9) and its eight neighbours.
const CELLS: std::ops::RangeInclusive<i32> = -3..=-1;
const ROWS: std::ops::RangeInclusive<i32> = -10..=-8;
/// Model path parts that name a dock.
const DOCK_PARTS: [&str; 2] = ["dock", "pier"];
/// Swimmer points tried around each dock placement: half-width and step, metres.
const SEARCH_M: f32 = 14.0;
const STEP_M: f32 = 1.0;
/// Headings tried at each point.
const HEADINGS: u16 = 16;
/// The shell's obstacle probe reach (`sf_action_bevy/src/lib.rs` `OBSTACLE_RANGE_M`, private there).
const OBSTACLE_RANGE_M: f32 = 1.5;
/// `traverse.swim.climb_out`'s probe band, lip over the feet in capsule heights
/// (`sf_action/src/traversal_rules.ron`, `Obstacle(classes: [Mantle], height: (0.72, 1.25))`).
const BAND: (f32, f32) = (0.72, 1.25);
/// Open sky wanted over a swimmer point (not under a deck), metres above the feet.
const OVERHEAD_M: f32 = 3.0;

/// The installed exterior's terrain heights (`LAND`), as the context probe's height surface.
struct Land(HashMap<(i32, i32), LandData>);

impl Land {
    #[allow(clippy::cast_possible_truncation, reason = "cell grid indices of in-world positions")]
    fn sample(&self, p: WorldPos) -> Option<f32> {
        let d = WorldPos::ORIGIN.delta_f32(p);
        let (ux, uy) = (f64::from(d.x) / UNIT_METERS_F64, -f64::from(d.z) / UNIT_METERS_F64);
        let (gx, gy) = ((ux / CELL_UNITS).floor() as i32, (uy / CELL_UNITS).floor() as i32);
        let land = self.0.get(&(gx, gy))?;
        let (lx, ly) = (ux - f64::from(gx) * CELL_UNITS, uy - f64::from(gy) * CELL_UNITS);
        Some(meters(land.height_at(lx as f32, ly as f32)))
    }
}

impl HeightSurface for Land {
    fn height(&self, p: WorldPos) -> Option<f32> {
        self.sample(p)
    }
    fn normal(&self, p: WorldPos) -> Option<Vec3> {
        let e = 0.5;
        let h = |dx: f32, dz: f32| self.sample(p.offset(Vec3::new(dx, 0.0, dz)));
        let (x0, x1, z0, z1) = (h(-e, 0.0)?, h(e, 0.0)?, h(0.0, -e)?, h(0.0, e)?);
        Some(Vec3::new(x0 - x1, 2.0 * e, z0 - z1).normalize())
    }
    fn raycast(&self, origin: WorldPos, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        // March 0.1 m steps, then bisect the first crossing of the surface.
        let above = |t: f32| {
            let q = origin.offset(dir * t);
            self.sample(q).map(|h| WorldPos::ORIGIN.delta_f32(q).y - h)
        };
        let mut prev = (0.0, above(0.0)?);
        if prev.1 < 0.0 {
            return None;
        }
        let mut t = 0.0;
        while t < max {
            t = (t + 0.1).min(max);
            let a = above(t)?;
            if a <= 0.0 {
                let (mut lo, mut hi) = (prev.0, t);
                for _ in 0..12 {
                    let mid = f32::midpoint(lo, hi);
                    if above(mid)? > 0.0 { lo = mid } else { hi = mid }
                }
                return Some((hi, self.normal(origin.offset(dir * hi))?));
            }
            prev = (t, a);
        }
        None
    }
}

/// The real coast: terrain and the static colliders of the searched cells.
struct Coast {
    terrain: TerrainProbe<Land>,
    statics: StaticWorld,
}

impl GroundProbe for Coast {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<sf_controller::GroundHit>]) {
        Nearest(&[&self.terrain, &self.statics]).probe(queries, out);
    }
}

/// A best climb-out spot: swimmer feet, heading, lip height over the feet, dock model.
struct Spot {
    feet: Vec3,
    dir: Vec3,
    height: f32,
    model: String,
}

#[test]
#[ignore = "needs a Morrowind install and the game's bake; proves the WA-18 swim and climb-out are reachable at Seyda Neen"]
#[allow(clippy::too_many_lines, clippy::cast_precision_loss, reason = "one scenario, printed as it goes")]
fn seyda_neen_docks_are_swimmable_and_climbable() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;
    let Some(root) = mw_bake::default_cache_root() else {
        eprintln!("no bake cache root; skipping");
        return;
    };
    let Ok(store) = sf_bake::Store::open(root) else {
        eprintln!("bake cache does not open; skipping");
        return;
    };
    let Ok(manifest) = store.load_manifest(&mw_bake::profile_name(&install)) else {
        eprintln!("no bake manifest for this install (run `bevyrrowind bake`); skipping");
        return;
    };

    // The game's swim rule on the records' fSwimHeightScale (`swim.rs` `add`).
    let mut swim = SwimParams::default();
    if let Some(GameSettingValue::Float(v)) = db.get::<GameSetting>(&sf_records::RecordId::new("fSwimHeightScale")).map(|g| &g.value) {
        swim.enter_fraction = v.clamp(0.0, 1.0);
    }
    let mover = mw_player_bevy::feel::mover_params();
    eprintln!("swim enter {:.2} exit {:.2}; capsule h {:.2} r {:.2}, swim depth {:.2}", swim.enter_fraction, swim.exit_fraction, mover.height, mover.radius, mover.swim_depth);

    // Statics (collision bake) and terrain of the cells about Seyda Neen.
    let mut shapes: HashMap<String, Option<Arc<StaticShape>>> = HashMap::new();
    let mut statics = StaticWorld::new(WorldPos::ORIGIN);
    let mut docks: Vec<(String, WorldTransform)> = Vec::new();
    let mut placed = 0_u32;
    for gx in CELLS {
        for gy in ROWS.clone() {
            for (model, pose) in mw_world::portal::cell_solids(db, &mw_records::keys::exterior((gx, gy))) {
                let shape = shapes
                    .entry(model.clone())
                    .or_insert_with_key(|m| {
                        let bytes = store.get(&manifest.get(COLLISION_COOK, m)?).ok()?;
                        StaticShape::new(&CollisionMesh::from_bytes(&bytes).ok()?).map(Arc::new)
                    })
                    .clone();
                let Some(shape) = shape else { continue };
                statics.insert(&shape, pose);
                placed += 1;
                let lower = model.to_ascii_lowercase();
                if DOCK_PARTS.iter().any(|p| lower.contains(p)) {
                    docks.push((model, pose));
                }
            }
        }
    }
    statics.rebuild();
    let land = Land(
        db.iter::<Landscape>()
            .filter(|(_, l)| CELLS.contains(&l.grid.0) && ROWS.contains(&l.grid.1))
            .map(|(_, l)| (l.grid, LandData::decode(l)))
            .collect(),
    );
    let mut dock_models: Vec<&str> = docks.iter().map(|(m, _)| m.as_str()).collect();
    dock_models.sort_unstable();
    dock_models.dedup();
    eprintln!("{placed} static colliders, {} LAND cells, {} dock placements: {dock_models:?}", land.0.len(), docks.len());
    assert!(!docks.is_empty(), "no dock placement near Seyda Neen");
    let coast = Coast { terrain: TerrainProbe(land), statics };

    // The sea as the game builds it: the exterior at sea level 0, no waves (calm).
    let exterior = mw_world::ids::exterior();
    let mut ws = sf_world::Worldspace::new("exterior");
    ws.has_terrain = true;
    ws.sea_level = Some(0.0);
    let mut water = WaterWorld::new();
    water.insert(exterior.clone(), WorldspaceWater::new(WaterBody::from_worldspace(&exterior, &ws).into_iter().collect()));

    let params = ContextParams::from_mover(&mover);
    let mut probes = ContextProbes::new();
    let mut seen: HashSet<(i32, i32)> = HashSet::new();
    let (mut swim_points, mut entered, mut covered, mut mantles, mut in_band) = (0_u32, 0_u32, 0_u32, 0_u32, 0_u32);
    let mut best: Option<Spot> = None;
    let mid = f32::midpoint(BAND.0, BAND.1) * mover.height;
    #[allow(clippy::cast_possible_truncation, reason = "a small search grid")]
    let n = (SEARCH_M / STEP_M) as i32;
    for (model, pose) in &docks {
        let centre = WorldPos::ORIGIN.delta_f32(pose.pos);
        for i in -n..=n {
            for j in -n..=n {
                let (x, z) = (centre.x + i as f32 * STEP_M, centre.z + j as f32 * STEP_M);
                #[allow(clippy::cast_possible_truncation, reason = "grid key")]
                if !seen.insert(((x / STEP_M).round() as i32, (z / STEP_M).round() as i32)) {
                    continue;
                }
                // Feet: floating at the surface rule's depth, or on the bed where it is higher.
                let Some(bed) = coast.terrain.0.sample(WorldPos::ORIGIN.offset(Vec3::new(x, 0.0, z))) else { continue };
                let feet = Vec3::new(x, bed.max(-mover.swim_depth), z);
                let feet_pos = WorldPos::ORIGIN.offset(feet);
                // Open sky over the swimmer: nothing of the dock between its feet and OVERHEAD_M.
                let over = coast.probe_one(ProbeQuery::down(feet_pos.offset(Vec3::Y * OVERHEAD_M), OVERHEAD_M - 0.05));
                if over.is_some() {
                    covered += 1;
                    continue;
                }
                let medium = |at: Vec3, swimming: bool| {
                    let at = WorldPos::ORIGIN.offset(at);
                    let capsule = Capsule {
                        a: at.offset(Vec3::Y * mover.radius),
                        b: at.offset(Vec3::Y * (mover.height - mover.radius)),
                        radius: mover.radius,
                    };
                    swim_medium(&water.immersion(&exterior, capsule), swimming, &swim).swim
                };
                // Wading in on the bed starts a swim here (enter fraction); a swimmer floating at
                // its feet keeps swimming (exit fraction): the climb-out is tried from those.
                if medium(Vec3::new(x, bed, z), false) {
                    entered += 1;
                }
                if !medium(feet, true) {
                    continue;
                }
                swim_points += 1;
                for k in 0..HEADINGS {
                    let a = f32::from(k) * std::f32::consts::TAU / f32::from(HEADINGS);
                    let dir = Vec3::new(a.sin(), 0.0, a.cos());
                    let query = ContextQuery::ObstacleAhead { range: OBSTACLE_RANGE_M };
                    let mut out = [None];
                    probes.run(&[ContextRequest { feet: feet_pos, dir, params: &params, query }], &coast, &mut out);
                    let Some(hit) = out[0].filter(|h| h.kind == Affordance::Mantle) else { continue };
                    mantles += 1;
                    let (lo, hi) = (BAND.0 * mover.height, BAND.1 * mover.height);
                    if hit.height <= lo || hit.height >= hi {
                        continue;
                    }
                    in_band += 1;
                    if best.as_ref().is_none_or(|b| (hit.height - mid).abs() < (b.height - mid).abs()) {
                        best = Some(Spot { feet, dir, height: hit.height, model: model.clone() });
                    }
                }
            }
        }
    }
    eprintln!("{swim_points} swim points by the docks ({entered} deep enough to start a swim, {covered} under a deck); {mantles} Mantle hits, {in_band} in the climb-out band ({:.2}-{:.2} m over the feet)", BAND.0 * mover.height, BAND.1 * mover.height);
    assert!(entered > 0, "the sea starts a swim nowhere by the Seyda Neen docks");
    assert!(swim_points > 0, "the sea keeps the player swimming nowhere by the Seyda Neen docks");
    let best = best.expect("no climb-out Mantle at the Seyda Neen docks");
    let eye = best.feet + Vec3::Y * (mover.swim_depth + 0.3) - best.dir * 3.0;
    let look = best.feet + Vec3::Y * best.height + best.dir;
    eprintln!(
        "best: feet ({:.1}, {:.2}, {:.1}) heading ({:.2}, {:.2}), lip {:.2} m over the feet ({:+.2} m over the sea), {}; camera {:.1},{:+.1},{:.1},{:.1},{:+.1},{:.1}",
        best.feet.x, best.feet.y, best.feet.z, best.dir.x, best.dir.z, best.height, best.feet.y + best.height, best.model,
        eye.x, eye.y, eye.z, look.x, look.y, look.z
    );
}
