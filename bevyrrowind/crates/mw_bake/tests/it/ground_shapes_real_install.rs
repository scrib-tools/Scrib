//! The shipped ground shapes (`base/records/ground_shapes.ron`) on the real land: the Odai's spring course.

use std::collections::BTreeSet;

use mw_world::convert::UNIT_METERS_F64;
use sf_terrain::bake::{TerrainBakeConfig, TerrainPlan};
use sf_terrain::{
    BASE_SPACING, EncodedHeights, GroundShape, GroundShapes, HeightTile, SourceMosaic, TerrainSource, layer_id, upsample,
};

/// Rocks round the lake and on the banks may hang over the cut (course study 2026-12-17); nothing else.
const MAY_HANG: &str = "terrain_rock";
/// Known and open (2026-12-17): two fence spears at the ford and the lip, a root, a spawn or person without a model.
const KNOWN: usize = 4;

#[test]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::many_single_char_names, clippy::similar_names, clippy::too_many_lines)]
fn the_odai_spring_course_is_cut_into_the_real_land() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else { return println!("no Morrowind install detected; skipping") };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("vfs").vfs;
    let mut db = mw_records::load(&vfs, &install.game_files()).expect("records").db;
    sf_terrain::ground_shapes::register_kinds(&mut db).expect("registers once");
    let base = db.add_source("base", &[]);
    let file = mw_base::GAME.text("records/ground_shapes.ron");
    let applied = sf_records::apply_record_file(&mut db, base, &file, sf_records::RecordFormat::Ron).expect("the file reads");
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    let (db, ws) = (&std::sync::Arc::new(db), mw_world::ids::exterior());
    let shapes = GroundShapes::from_db(db);
    assert!(shapes.problems.is_empty() && !shapes.is_empty(), "{:?}", shapes.problems);
    let course = |id: &str| db.get::<GroundShape>(&sf_records::RecordId::new(id)).unwrap_or_else(|| panic!("no {id}"));
    let source = mw_world::MwTerrainSource::new(db.clone());
    let config = TerrainBakeConfig { fill_height: mw_world::terrain::fill_height(), ..TerrainBakeConfig::default() };
    let plan = TerrainPlan::new(&ws, &source, &config);

    let (mut cost, mut tiles) = (std::time::Duration::ZERO, Vec::new());
    for &c in plan.tiles.iter().filter(|c| c.level == 0 && shapes.key(&ws, **c).is_some()) {
        let parts: Vec<_> = plan.sources_of(c).map(|i| (i.id, source.read(&ws, i.id).expect("LAND"))).collect();
        let t = std::time::Instant::now();
        let mosaic = SourceMosaic::new(parts, config.fill_height, &mut |id| layer_id(id.as_str())).expect("one lattice");
        let natural = upsample(c, &mosaic);
        let up = t.elapsed();
        let t = std::time::Instant::now();
        let mut cut = natural.clone();
        shapes.apply(&ws, &mut cut);
        let cut = EncodedHeights::encode_spanning(&cut, natural.range()).decode(c);
        cost += t.elapsed();
        println!("tile {c:?}: upsample {up:.1?}, shape and encode {:.1?}", t.elapsed());
        tiles.push((natural, cut));
    }
    println!("{} tiles touched, shapes cost {cost:.1?} in all", tiles.len());
    // (natural, shaped) ground at (x east, y north), bilinear; outside the touched tiles nothing changed.
    let ground = |x: f64, y: f64| {
        tiles.iter().find_map(|(a, b)| {
            let o = a.coord.origin().to_f64();
            let (u, v) = ((x - o.x) / f64::from(BASE_SPACING), (-y - o.z) / f64::from(BASE_SPACING));
            let at = |t: &HeightTile| {
                let (i, j) = ((u as usize).min(511), (v as usize).min(511));
                let (fu, fv) = ((u - i as f64) as f32, (v - j as f64) as f32);
                let row = |j| t.get(i, j) * (1.0 - fu) + t.get(i + 1, j) * fu;
                row(j) * (1.0 - fv) + row(j + 1) * fv
            };
            ((0.0..=512.0).contains(&u) && (0.0..=512.0).contains(&v)).then(|| (at(a), at(b)))
        })
    };

    let (mut off, mut deepest) = (0.0f32, 0.0f32);
    for id in ["odai_spring_to_lake", "odai_lake_to_head"] {
        let mut last = f32::INFINITY;
        for p in course(id).points.windows(2) {
            for k in 0..4 {
                let t = f64::from(k) / 4.0;
                let level = p[0].level + (p[1].level - p[0].level) * t as f32;
                let (natural, bed) = ground(p[0].x + (p[1].x - p[0].x) * t, p[0].y + (p[1].y - p[0].y) * t).expect("a touched tile");
                assert!(level <= last, "the bed only falls");
                last = level;
                deepest = deepest.max(natural - bed);
                // Where the ground is already lower than the bed there is nothing to cut (the lake).
                if natural > level {
                    off = off.max((bed - level).abs());
                }
            }
        }
    }
    println!("bed: at most {off:.3} m from the file's level, cut at most {deepest:.2} m");
    assert!(off < 0.25, "{off}");
    for x in [-124.0, -121.0, -118.0, -115.0] {
        let line: Vec<String> = (0..14).map(|k| f64::from(k) - 75.0).map(|y| ground(x, y).map_or(String::new(), |(a, b)| format!("{y}:{a:.2}/{b:.2}"))).collect();
        println!("ford x {x}: {}", line.join(" "));
    }

    let placed = mw_world::MwWorldSource::build(db, &mw_world::SourceOptions::default());
    let mut hanging = BTreeSet::new();
    for p in placed.all_placements(&ws) {
        let at = p.transform.pos.to_f64();
        let Some((a, b)) = ground(at.x, -at.z).filter(|(a, b)| (a - b).abs() > 0.1) else { continue };
        // Nothing stands on ground it is not near: buried roots of big rocks, birds and lights overhead.
        let model = p.model.as_ref().map_or("-", |m| m.as_str()).to_owned();
        println!("loses {:.2} m: {model} at ({:.1}, {:.1}), {:.2} m over its ground", a - b, at.x, -at.z, at.y as f32 - a);
        // Only where ground went: a bank built round a trunk leaves nothing in the air.
        if a > b && !model.contains(MAY_HANG) {
            hanging.insert(format!("{model} ({:.1}, {:.1})", at.x, -at.z));
        }
    }
    assert!(hanging.len() <= KNOWN, "{hanging:#?}");
    for (_, grid) in db.iter::<tes3::esp::PathGrid>().filter(|(_, g)| g.cell.is_empty() || g.data.grid != (0, 0)) {
        for p in &grid.points {
            let m = |cell: i32, v: i32| (f64::from(cell) * mw_world::convert::CELL_UNITS + f64::from(v)) * UNIT_METERS_F64;
            let (x, y) = (m(grid.data.grid.0, p.location[0]), m(grid.data.grid.1, p.location[1]));
            assert!(ground(x, y).is_none_or(|(a, b)| (a - b).abs() < 0.02), "path point ({x:.1}, {y:.1}) moved");
        }
    }
}
