//! The shipped running water (`base/records/waters.ron`) on the kept bake's ground: the Odai from its spring to the sea.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use glam::{DVec2, DVec3};
use mw_bake::nav::{CELL_STEP, NavCell, NavObject, cell_subject};
use sf_controller::CollisionMesh;
use sf_controller::steps::COLLISION_COOK;
use sf_terrain::bake::BakedTerrain;
use sf_water::network::save::{GroundFn, is_kept, solve_or_load};
use sf_water::network::world::{WorldWater, baked_ground, kept_in, register_kinds};
use sf_water::solids::{Solid, SolidTile, solid_ground};
use sf_water::{Network, NetworkSettings};

/// Ground this much above the sea is the brook's: the river below its head stands under it.
const ABOVE_RIVER: f64 = 2.5;
/// The cameras of the scenes `odai-spring` and `odai-mouth` (`base/scenes.ron`), east and north.
const SPRING_EYE: (f64, f64) = (-131.0, -73.0);
const MOUTH_EYE: (f64, f64) = (-575.0, -745.0);

fn at(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, -y)
}

/// The records of a file of `base`, with `kinds` known.
pub(crate) fn base_records(file: &str, kinds: impl Fn(&mut sf_records::RecordDb)) -> sf_records::RecordDb {
    let mut db = sf_records::RecordDb::default();
    kinds(&mut db);
    let base = db.add_source("base", &[]);
    let applied = sf_records::apply_record_file(&mut db, base, &mw_base::GAME.text(file), sf_records::RecordFormat::Ron).expect("the file reads");
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    db
}

/// What the kept bake has standing in the world, less what hands can take, and with what `placements.ron` says since.
pub(crate) struct Stuff {
    store: sf_bake::Store,
    manifest: sf_bake::Manifest,
    out: std::collections::BTreeSet<u128>,
    /// Left out by the file.
    gone: std::collections::BTreeSet<u128>,
    numbers: std::collections::HashMap<u128, u32>,
    /// Moved by the file: where it was, and by how much.
    moved: std::collections::HashMap<u128, (DVec3, DVec3)>,
    /// The places people walk by.
    pub nodes: Vec<DVec3>,
}

impl Stuff {
    pub fn new(install: &mw_install::MorrowindInstall, store: sf_bake::Store, manifest: sf_bake::Manifest) -> Self {
        let vfs = mw_vfs::mount_install(install, sf_vfs::Vfs::builder()).expect("the install mounts").vfs;
        let db = mw_records::load(&vfs, &install.game_files()).expect("the records load").db;
        let source = mw_world::MwWorldSource::build(&db, &mw_world::SourceOptions::default());
        let out: std::collections::BTreeSet<u128> = source.all_placements(&mw_world::ids::exterior()).filter(|p| p.class == sf_world::PlacementClass::Dynamic).map(|p| p.id.0).collect();
        let changes = base_records("records/placements.ron", |db| mw_world::changes::register_kinds(db).expect("registers once"));
        // For surveys: KEEP=<number>,... leaves these in as if the file did not name them.
        let keep: Vec<u32> = std::env::var("KEEP").map(|k| k.split(',').filter_map(|n| n.parse().ok()).collect()).unwrap_or_default();
        let gone = changes.iter::<mw_world::changes::PlacementChange>().filter(|(_, c)| c.remove && !keep.contains(&c.reference)).map(|(_, c)| mw_world::ids::placement_id(&c.file, c.reference).0).collect();
        let shift: std::collections::HashMap<u128, DVec3> = changes.iter::<mw_world::changes::PlacementChange>().map(|(_, c)| (mw_world::ids::placement_id(&c.file, c.reference).0, DVec3::new(c.shift.0, c.shift.2, -c.shift.1))).collect();
        let moved = source.all_placements(&mw_world::ids::exterior()).filter_map(|p| Some((p.id.0, (p.transform.pos.to_f64(), *shift.get(&p.id.0)?)))).collect();
        let numbers: std::collections::HashMap<u128, u32> = db.iter::<tes3::esp::Cell>().flat_map(|(_, cell)| cell.references.keys()).map(|&(source, number)| (mw_world::ids::placement_id(&db.source(sf_records::SourceId(source)).name, number).0, number)).collect();
        let nodes = mw_ai::pathgrid::PathGrids::build(&db).grids.iter().filter(|(k, _)| matches!(k, mw_ai::pathgrid::CellKey::Exterior(..))).flat_map(|(_, g)| g.positions().map(sf_coords::WorldPos::to_f64).collect::<Vec<_>>()).collect();
        Self { store, manifest, out, gone, numbers, moved, nodes }
    }

    /// Its number in its content file.
    pub fn number(&self, object: &NavObject) -> u32 {
        self.numbers.get(&object.id).copied().unwrap_or(0)
    }

    /// What reaches into a square of 64 m.
    pub fn at(&self, at: (i32, i32)) -> Vec<(NavObject, Solid)> {
        let product = |step: &str, subject: &str| self.manifest.get(step, subject).and_then(|d| self.store.get(&d).ok());
        let cell = |at| product(CELL_STEP, &cell_subject(&mw_world::ids::exterior(), at)).map(|b| postcard::from_bytes::<NavCell>(&b).expect("a cell")).unwrap_or_default().solids;
        let mut solids = cell(at);
        // One moved since the bake may reach in from beside.
        for beside in (-1..=1).flat_map(|i| (-1..=1).map(move |j| (at.0 + i, at.1 + j))) {
            for o in cell(beside).into_iter().filter(|o| self.moved.contains_key(&o.id)) {
                if solids.iter().all(|s| s.id != o.id) {
                    solids.push(o);
                }
            }
        }
        for o in &mut solids {
            let pos = glam::Vec3::from(o.pos);
            // The bake may have moved it already.
            if let Some((_, by)) = self.moved.get(&o.id).filter(|(was, _)| was.distance(pos.as_dvec3()) < 0.01) {
                o.pos = (pos + by.as_vec3()).to_array();
            }
        }
        solids.into_iter().filter(|o| !self.out.contains(&o.id) && !self.gone.contains(&o.id)).filter_map(|o| {
            let mesh = CollisionMesh::from_bytes(&product(COLLISION_COOK, &o.model)?).expect("a mesh");
            let solid = mw_bake::water::placed(&o, &mesh);
            Some((o, solid))
        }).collect()
    }
}

fn course(shapes: &sf_records::RecordDb, id: &str) -> Vec<DVec2> {
    let shape = shapes.get::<sf_terrain::GroundShape>(&sf_records::RecordId::new(id)).unwrap_or_else(|| panic!("no {id}"));
    shape.points.iter().map(|p| at(p.x, p.y)).collect()
}

/// Distance to a line through `points`.
fn off(points: &[DVec2], p: DVec2) -> f64 {
    points.windows(2).map(|s| {
        let along = s[1] - s[0];
        (s[0] + along * ((p - s[0]).dot(along) / along.length_squared()).clamp(0.0, 1.0)).distance(p)
    }).fold(f64::MAX, f64::min)
}

/// The deepest water within `r` of a place: (level, depth, speed there).
fn near(water: &Network, p: DVec2, r: f64) -> Option<(f64, f64, f64)> {
    water.cells().filter(|c| c.centre.distance(p) <= r && c.water.depth > 0.02).max_by(|a, b| a.water.depth.total_cmp(&b.water.depth)).map(|c| (c.water.level, c.water.depth, c.water.current.length()))
}

/// The brook as it is drawn: where the ground stands over it inside the water (cells with water all round), by how steep it falls
/// there and by how coarse the ground is drawn, and the pieces of it that lie alone. For tuning.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn surface(water: &Network, ground: &GroundFn) {
    const STEP: f64 = 0.125;
    let drawn = water.mesh(&|p| ground(p), DVec2::ZERO).raster(STEP);
    let wet: std::collections::BTreeMap<(i32, i32), sf_water::network::NetworkCell> = water.cells().filter(|c| c.water.depth > 0.02 && c.size < 0.6).map(|c| (((c.centre.x * 2.0).floor() as i32, (c.centre.y * 2.0).floor() as i32), c)).collect();
    let brook = |c: &sf_water::network::NetworkCell| c.bed > ABOVE_RIVER && c.centre.distance(at(-112.0, 65.0)) > 45.0;
    // As near ground is drawn, then as it is from about 48 m and 96 m on.
    for spacing in [0.5, 1.0, 2.0] {
        let land = |p: DVec2| {
            let (low, t) = ((p / spacing).floor(), p / spacing - (p / spacing).floor());
            let h = |x: f64, y: f64| ground((low + DVec2::new(x, y)) * spacing).unwrap_or(f64::NAN);
            (h(0.0, 0.0) * (1.0 - t.x) + h(1.0, 0.0) * t.x) * (1.0 - t.y) + (h(0.0, 1.0) * (1.0 - t.x) + h(1.0, 1.0) * t.x) * t.y
        };
        // By grade: points, points under the ground, the deepest; in cells with water all round, then all cells.
        let mut by = [[(0_u32, 0_u32, 0.0_f64); 2]; 4];
        for (&(x, y), c) in wet.iter().filter(|(_, c)| brook(c) && c.water.depth > 0.05) {
            let inside = (-1..=1).all(|j| (-1..=1).all(|i| wet.contains_key(&(x + i, y + j))));
            let level = |i: i32, j: i32| wet.get(&(x + i, y + j)).map_or(c.water.level, |c| c.water.level);
            let grade = (level(1, 0) - level(-1, 0)).hypot(level(0, 1) - level(0, -1));
            let k = if grade < 0.05 { 0 } else if grade < 0.15 { 1 } else if grade < 0.3 { 2 } else { 3 };
            for (i, j) in (0..4).flat_map(|i| (0..4).map(move |j| (4 * x + i, 4 * y + j))) {
                let over = land(DVec2::new(f64::from(i), f64::from(j)) * STEP) - drawn.get(&(i, j)).copied().unwrap_or(f64::MIN);
                for e in &mut by[k][usize::from(!inside)..=1] {
                    *e = (e.0 + 1, e.1 + u32::from(over > 0.0), e.2.max(over));
                }
            }
        }
        let share = by.map(|g| g.map(|(n, under, most)| format!("{:.1} % of {:.0} m2, most {most:.2}", 100.0 * f64::from(under) / f64::from(n.max(1)), f64::from(n) * STEP * STEP)));
        println!("SURFACE ground every {spacing} m, grades under 5, 15, 30 %, over: {share:?} (inside the water, all)");
        let mut left: std::collections::BTreeSet<(i32, i32)> = drawn.iter().filter(|(k, y)| { let p = DVec2::new(f64::from(k.0), f64::from(k.1)) * STEP; let g = land(p); g > ABOVE_RIVER && **y > g }).map(|(k, _)| *k).collect();
        let mut pieces = Vec::new();
        while let Some(first) = left.pop_first() {
            let (mut piece, mut next) = (vec![first], 0);
            while next < piece.len() {
                let (x, y) = piece[next];
                next += 1;
                let found: Vec<_> = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (x + i, y + j))).filter(|n| left.remove(n)).collect();
                piece.extend(found);
            }
            let p = DVec2::new(f64::from(first.0), f64::from(first.1)) * STEP;
            let depth = piece.iter().filter_map(|k| water.sample(DVec2::new(f64::from(k.0), f64::from(k.1)) * STEP)).map(|w| w.depth).fold(0.0, f64::max);
            pieces.push((piece.len() as f64 * STEP * STEP, format!("{:.2} m2 at ({:.1}, {:.1}), {depth:.2} deep", piece.len() as f64 * STEP * STEP, p.x, -p.y)));
        }
        pieces.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("SURFACE ground every {spacing} m: {} pieces, {:?}", pieces.len(), pieces.iter().take(8).map(|p| &p.1).collect::<Vec<_>>());
    }
}

/// The river in sections across its old course, every 10 m: what fills them, what runs through. For tuning: what dams it shows as a step in the level.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn sections(water: &Network, bare: &GroundFn, ground: &GroundFn, stuff: &Stuff, stations: &[(f64, DVec2, f64)]) {
    const STEP: f64 = 0.25;
    for pair in stations.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let mut s = (a.0 / 10.0).ceil() * 10.0;
        while s < b.0 {
            let middle = a.1.lerp(b.1, (s - a.0) / (b.0 - a.0));
            let side = (b.1 - a.1).normalize().perp();
            let half = (0.5 * a.2 + 8.0) / STEP;
            let (mut wet, mut area, mut level, mut fast, mut was) = (0.0, 0.0, 0.0, 0.0_f64, 0.0);
            let mut by: std::collections::BTreeMap<String, f64> = std::collections::BTreeMap::new();
            for i in -(half as i32)..=half as i32 {
                let p = middle + side * f64::from(i) * STEP;
                if let Some(w) = water.sample(p).filter(|w| w.depth > 0.05) {
                    (wet, area, level, fast) = (wet + STEP, area + w.depth * STEP, level + w.level * STEP, fast.max(w.current.length()));
                }
                let (Some(low), Some(high)) = (bare(p), ground(p)) else { continue };
                if low < 0.2 {
                    was += STEP;
                    if high > low + 0.1 {
                        for (o, solid) in stuff.at(SolidTile::containing(p)) {
                            if SolidTile::new(SolidTile::containing(p), std::slice::from_ref(&solid), bare.as_ref(), 0.3).height(p).is_some() {
                                *by.entry(format!("{}#{}", o.model.rsplit('/').next().expect("a name"), stuff.number(&o))).or_default() += STEP;
                            }
                        }
                    }
                }
            }
            let (from, to) = (middle - side * half * STEP, middle + side * half * STEP);
            println!("m {s:.0} ({:.0}, {:.0}): level {:.2}, wet {wet:.1} of {was:.1} m, area {area:.1} m2, through {:.2}, fastest {fast:.2}; {by:.1?}", middle.x, -middle.y, level / wet, water.through(from, to));
            s += 10.0;
        }
    }
}

#[test]
#[allow(clippy::too_many_lines, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn the_odai_runs_from_its_spring_to_the_sea_and_leaves_the_road_dry() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else { return println!("no Morrowind install detected; skipping") };
    let Some(root) = mw_bake::default_cache_root().filter(|r| r.exists()) else { return println!("no bake kept; skipping") };
    let store = sf_bake::Store::open(root.clone()).expect("store");
    let manifest = store.load_manifest(&mw_bake::profile_name(&install)).expect("manifest");
    let baked = BakedTerrain::new(store.clone(), &manifest, mw_world::ids::exterior());
    if baked.tiles().is_empty() {
        return println!("nothing baked; skipping");
    }
    let trouble: Arc<Mutex<Vec<String>>> = Arc::default();
    let heard = trouble.clone();
    let land = baked_ground(baked, move |e| heard.lock().expect("lock").push(e));
    let heard = trouble.clone();
    let kept = sf_water::solids::kept(&store, &manifest, &mw_world::ids::exterior(), move |e| heard.lock().expect("lock").push(e));
    let stuff = Arc::new(Stuff::new(&install, store, manifest));

    let waters = base_records("records/waters.ron", |db| register_kinds(db).expect("registers once"));
    let shapes = base_records("records/ground_shapes.ron", |db| sf_terrain::ground_shapes::register_kinds(db).expect("registers once"));
    let odai = waters.get::<WorldWater>(&sf_records::RecordId::new("odai")).expect("the Odai");
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let ground = solid_ground(land.clone(), kept, odai.cell_m.expect("its cell"));
    let mut job = odai.job(ground.clone(), &NetworkSettings { threads, ..NetworkSettings::default() });
    let tuning = std::env::var("ODAI").is_ok();
    // The water the bake kept, asked for as the game asks; with ODAI=<cell m>,<steps> a short run of its own.
    let mut folder = kept_in(&root, "odai");
    if let Ok(c) = std::env::var("ODAI") {
        // Tuning: cell and steps of a short run, with the file's shapes laid over the kept bake, and what stands there now (no bake needed).
        let v: Vec<f64> = c.split(',').map(|x| x.parse().unwrap()).collect();
        (job.settings.cell_m, job.settings.steps) = (v[0], v[1] as u32);
        folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("odai-{c}"));
        let (under, cut) = (land.clone(), sf_terrain::GroundShapes::from_db(&shapes));
        let land: GroundFn = Arc::new(move |p: DVec2| under(p).map(|h| f64::from(cut.height(&mw_world::ids::exterior(), p.x, -p.y, h as f32))));
        job.ground = land.clone();
        if std::env::var("BARE").is_err() {
            let (under, there) = (land.clone(), stuff.clone());
            let tiles = move |at| {
                let t = Instant::now();
                let solids: Vec<Solid> = there.at(at).into_iter().map(|s| s.1).collect();
                let tile = std::thread::scope(|s| s.spawn(|| SolidTile::new(at, &solids, under.as_ref(), 0.3)).join().expect("a tile"));
                println!("tile {at:?}: {} solids, {:.1?}", solids.len(), t.elapsed());
                Some(tile)
            };
            job.ground = solid_ground(land, Arc::new(tiles), v[0]);
        }
        // All its water let in at a place further down, "east,north": the last stretch alone, in seconds.
        if let Ok(from) = std::env::var("FROM") {
            let f: Vec<f64> = from.split(',').map(|x| x.parse().unwrap()).collect();
            folder = folder.with_extension(from.replace(',', "_"));
            let discharge = job.inflows.iter().map(|i| i.discharge).sum();
            job.inflows = vec![sf_water::network::Inflow { area: sf_water::network::Area::Disc { centre: at(f[0], f[1]), radius: 4.0 }, discharge }];
        }
        if v.len() > 2 {
            job.inflows.truncate(1);
            job.outlets = vec![sf_water::network::Outlet { area: sf_water::network::Area::Disc { centre: at(-152.0, -80.0), radius: 5.0 }, level: Some(0.6) }, sf_water::network::Outlet { area: sf_water::network::Area::Band { from: at(-160.0, -70.0), to: at(-148.0, -96.0), half_width: 1.5 }, level: Some(0.6) }];
        }
    }
    let ground = job.ground.clone();
    let bare = land.clone();
    if !tuning && !is_kept(&job, &folder) {
        return println!("the Odai is not baked with this solver; run `bevyrrowind bake`; skipping");
    }
    let t = Instant::now();
    let answer = solve_or_load(&job, &folder);
    println!("{} in {:.1?}; trouble {:?}", if answer.loaded { "loaded" } else { "solved" }, t.elapsed(), answer.trouble);
    assert!(trouble.lock().expect("lock").is_empty(), "{trouble:?}");
    let water = answer.network.expect("water");

    let rest = &water.rest;
    println!("{} cells, settled {} in {} steps, {} grids, share {:.4}, trembling {:.4}", water.cells().count(), rest.settled, rest.steps, rest.grids, rest.share, rest.trembling);
    println!("in {:.3}, out {:?}, left out {:?}, box {:?}", rest.inflow, rest.outflow, water.dropped, water.bounds());
    println!("worst {:.2?}\ntrembles {:.2?}", rest.worst.iter().take(4).collect::<Vec<_>>(), rest.trembles.iter().take(4).collect::<Vec<_>>());
    for f in water.falls().iter().take(8) {
        let (lip, foot) = (f.lip.first(), f.foot.first());
        println!("fall: {:.2} m, {:.3} m3/s, {} points, {lip:.2?} -> {foot:.2?}", f.drop, f.discharge, f.lip.len());
    }

    // The places on the way.
    let river: serde_json::Value = serde_json::from_str(&mw_base::GAME.text("water/odai.json")).expect("json");
    let points: Vec<(DVec2, f64)> = river["rivers"][0]["points"].as_array().expect("points").iter().map(|p| (at(p[0].as_f64().expect("x"), p[1].as_f64().expect("y")), p[2].as_f64().expect("width"))).collect();
    let mut along = 0.0;
    let mut stations = Vec::new();
    for (i, p) in points.iter().enumerate() {
        along += if i == 0 { 0.0 } else { p.0.distance(points[i - 1].0) };
        stations.push((along, p.0, p.1));
    }
    let station = |s: f64| stations.iter().min_by(|a, b| (a.0 - s).abs().total_cmp(&(b.0 - s).abs())).copied().expect("a station");
    let places = [("spring", at(-79.5, 116.0)), ("lake", at(-112.0, 85.0)), ("sill", at(-128.0, 37.0)), ("shelf", at(-132.4, -19.2)), ("ford", at(-120.0, -65.6)), ("head", at(-150.0, -76.5))];
    for (name, p) in places {
        println!("{name}: bed {:.2?}, deepest within 3 m (level, depth, speed) {:.2?}", ground(p), near(&water, p, 3.0));
    }
    for s in [0.0, 50.0, 75.0, 120.0, 188.0, 216.0, 240.0, 288.0, 400.0, 491.0, 600.0, 700.0, 797.0, 804.0, 900.0, 950.0, 985.0, 1020.0] {
        let (s, p, width) = station(s);
        println!("old course {s:.0} m ({:.0}, {:.0}) width {width:.0}: {:.2?}", p.x, -p.y, near(&water, p, 5.0));
    }

    // Levels, beds and speeds in a box, "west,south,east,north,step".
    if let Ok(map) = std::env::var("MAP") {
        let m: Vec<f64> = map.split(',').map(|x| x.parse().unwrap()).collect();
        for what in ["level", "bed", "speed"] {
            println!("{what}, from ({}, {}) east, south", m[0], m[3]);
            for j in 0..((m[3] - m[1]) / m[4]) as i32 {
                let row: String = (0..((m[2] - m[0]) / m[4]) as i32).map(|i| {
                    let p = at(m[0] + f64::from(i) * m[4], m[3] - f64::from(j) * m[4]);
                    let w = water.sample(p).filter(|w| w.depth > 0.02);
                    match (what, w) { ("bed", _) => ground(p).map_or("    ?".into(), |b| format!("{b:5.1}")), (_, None) => "    .".into(), ("level", Some(w)) => format!("{:5.2}", w.level), (_, Some(w)) => format!("{:5.1}", w.current.length()) }
                }).collect();
                println!("{:7.1} {row}", m[3] - f64::from(j) * m[4]);
            }
        }
    }
    if std::env::var("SURFACE").is_ok() {
        surface(&water, &ground);
    }
    if std::env::var("SECTIONS").is_ok() {
        sections(&water, &bare, &ground, &stuff, &stations);
    }

    // Water that left its course, in squares of 8 m.
    let brook = [course(&shapes, "odai_spring_to_lake"), course(&shapes, "odai_lake_to_head")];
    let in_lake = |c: DVec2, level: f64| (level - 17.06).abs() < 0.4 && c.distance(at(-112.0, 65.0)) < 45.0;
    let mut strayed = std::collections::BTreeMap::<(i32, i32), (f64, f64, f64)>::new();
    let mut lake = 0.0;
    for c in water.cells().filter(|c| c.water.depth > 0.02) {
        if in_lake(c.centre, c.water.level) {
            lake += c.size * c.size;
        } else if c.bed > ABOVE_RIVER && brook.iter().all(|b| off(b, c.centre) > 5.0) {
            let e = strayed.entry(((c.centre.x / 8.0).floor() as i32 * 8, (-c.centre.y / 8.0).floor() as i32 * 8)).or_default();
            *e = (e.0 + c.size * c.size, e.1.max(c.water.depth), c.water.level);
        }
    }
    println!("lake {lake:.0} m2; strayed {:.0} m2", strayed.values().map(|s| s.0).sum::<f64>());
    println!("strayed (x, y) -> (m2, deepest, level): {strayed:.2?}");
    // What stands in the river: water where its inside is, and how fast it runs past it.
    let mut inside: std::collections::BTreeMap<String, (f64, f64)> = std::collections::BTreeMap::new();
    let mut beside: std::collections::BTreeMap<String, (DVec3, f64, f64, f64, f64)> = std::collections::BTreeMap::new();
    let mut squares: std::collections::BTreeMap<(i32, i32), Vec<sf_water::network::NetworkCell>> = std::collections::BTreeMap::new();
    for c in water.cells().filter(|c| c.water.depth > 0.05) {
        squares.entry(SolidTile::containing(c.centre)).or_default().push(c);
    }
    for (at, cells) in squares {
        for (object, solid) in stuff.at(at) {
            let (low, high) = solid.vertices.iter().fold((DVec3::MAX, DVec3::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
            let name = format!("{} #{}", object.model.rsplit('/').next().expect("a name"), stuff.number(&object));
            for c in cells.iter().filter(|c| c.centre.cmpge(DVec2::new(low.x, low.z) - 1.0).all() && c.centre.cmple(DVec2::new(high.x, high.z) + 1.0).all() && low.y < c.water.level && high.y > c.water.level) {
                if solid.holds(DVec3::new(c.centre.x, c.water.level - 0.5 * c.water.depth, c.centre.y)) {
                    let e = inside.entry(name.clone()).or_default();
                    *e = (e.0 + c.size * c.size, e.1.max(c.water.depth));
                }
                let e = beside.entry(name.clone()).or_insert((glam::Vec3::from(object.pos).as_dvec3(), 0.0, 0.0, f64::MIN, f64::MAX));
                *e = (e.0, e.1 + c.size * c.size, e.2.max(c.water.current.length()), e.3.max(c.water.level), e.4.min(c.water.level));
            }
        }
    }
    println!("water where a thing's inside is, m2 and deepest: {inside:.2?}");
    for (name, (p, area, speed, high, low)) in &beside {
        println!("in the water: {name} ({:.0}, {:.0}): {area:.0} m2 round it, fastest {speed:.2} m/s, level {low:.2} to {high:.2}", p.x, -p.z);
    }
    // The last metres before the sea: the river ends at the sea's level, all across.
    let last: Vec<f64> = water.cells().filter(|c| c.centre.y > 776.0 && c.water.depth > 0.1).map(|c| c.water.level).collect();
    let (low, high) = last.iter().fold((f64::MAX, f64::MIN), |(l, h), &x| (l.min(x), h.max(x)));
    println!("last 6 m: {} cells, level {low:.3} to {high:.3}", last.len());
    // What the two scenes' cameras see over the bare ground: shares of the water there.
    let eye = |x: f64, y: f64| DVec3::new(x, ground(at(x, y)).unwrap_or(f64::MIN).max(0.0) + 1.7, -y);
    let sees = |eye: DVec3, to: DVec3| (1..100).all(|k| { let p = eye.lerp(to, f64::from(k) / 100.0); ground(DVec2::new(p.x, p.z)).is_none_or(|h| h < p.y + 0.15) });
    let share = |e: DVec3, c: DVec2, r: f64| {
        let wet: Vec<DVec3> = water.cells().filter(|w| w.water.depth > 0.05 && w.centre.distance(c) < r).map(|w| DVec3::new(w.centre.x, w.water.level, w.centre.y)).collect();
        wet.iter().filter(|p| sees(e, **p)).count() as f64 / wet.len().max(1) as f64
    };
    let falls: Vec<DVec3> = water.falls().iter().flat_map(|f| f.lip.iter().zip(&f.foot)).map(|(l, f)| DVec3::new(f64::midpoint(l.at.x, f.at.x), f64::midpoint(l.level, f.level), f64::midpoint(l.at.y, f.at.y))).collect();
    let fall = |e: DVec3| falls.iter().filter(|p| sees(e, **p)).count() as f64 / falls.len().max(1) as f64;
    if tuning || std::env::var("CAMERAS").is_ok() {
        for (x, y) in (0..20).flat_map(|i| (0..24).map(move |j| (-175.0 + f64::from(i) * 4.0, -125.0 + f64::from(j) * 4.0))) {
            let (b, f) = (share(eye(x, y), at(-128.0, -66.0), 8.0), fall(eye(x, y)));
            if b > 0.3 && f > 0.3 { println!("camera {x} {y}: brook {b:.2} falls {f:.2}"); }
        }
        return;
    }
    let (spring, mouth) = (eye(SPRING_EYE.0, SPRING_EYE.1), eye(MOUTH_EYE.0, MOUTH_EYE.1));
    println!("spring camera: brook {:.2}, falls {:.2}; mouth camera: {:.2}", share(spring, at(-128.0, -66.0), 8.0), fall(spring), share(mouth, at(-597.0, -765.0), 15.0));

    assert!(rest.settled && rest.outflow.iter().sum::<f64>() > 0.99 * rest.inflow && water.dropped.is_empty(), "{rest:?}");
    for (name, p) in places {
        assert!(near(&water, p, 3.0).is_some_and(|w| w.1 > 0.05), "no water at {name}");
    }
    let ford = near(&water, at(-120.0, -65.6), 3.0).expect("the ford").1;
    assert!(ford < 0.4, "the ford is waded, not swum: {ford}");
    assert!(strayed.is_empty(), "the roads beside the brook stay dry");
    // Balmora's quays and the pier at the mouth: the lowest deck there is 0.6 m over the sea.
    for s in [160.0, 190.0, 216.0, 240.0, 807.0] {
        let level = near(&water, station(s).1, 5.0).expect("the river").0;
        assert!(level < 0.4, "{level} at {s} m: over the low dock");
    }
    // Parts thinner than half a cell are no wall; each thing lets a few cells through, no more.
    assert!(inside.values().all(|i| i.0 <= 2.5), "water stands in solid things: {inside:?}");
    assert!(!water.falls().is_empty(), "it falls into its head");
    assert!(last.len() > 20 && low > -0.02 && high < 0.05, "no step to the sea");
    assert!(share(spring, at(-128.0, -66.0), 8.0) > 0.3 && fall(spring) > 0.3 && share(mouth, at(-597.0, -765.0), 15.0) > 0.3, "the scenes show the water");
}
