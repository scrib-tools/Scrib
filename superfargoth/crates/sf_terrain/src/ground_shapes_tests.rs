//! Ground shapes on the synthetic land of `bake_tests`.

use sf_bake::{Manifest, ProductKey};
use sf_records::{RecordDb, RecordFormat, apply_record_file};

use super::*;
use crate::ground_shapes::{GROUND_SHAPES, GroundShapes, register_kinds};
use crate::product::TileProduct;
use crate::tile::TILE_QUADS;

const BROOK: &str = r#"define(kind: "sf.terrain.ground_shape", id: "a_brook", value: (
    worldspace: "test", op: lower, side_slope: 0.7, bowl_m: 0.1, max_change_m: 4.0,
    points: [(x: 60.0, y: -40.0, level: 0.0, width: 2.0), (x: 250.0, y: -60.0, level: -2.0, width: 3.0)])),"#;
const DYKE: &str = r#"define(kind: "sf.terrain.ground_shape", id: "a_dyke", value: (
    worldspace: "test", op: raise, side_slope: 0.5, max_change_m: 2.0,
    points: [(x: 150.0, y: -20.0, level: 60.0, width: 1.0), (x: 150.0, y: -80.0, level: 60.0, width: 1.0)])),"#;

fn shapes(records: &[&str]) -> GroundShapes {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    db.register_serde::<sf_tunables::presets::TunableRecord>(sf_tunables::presets::TUNABLE_KIND).unwrap();
    let source = db.add_source("test", &[]);
    let out = apply_record_file(&mut db, source, &format!("[{}]", records.concat()), RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    GroundShapes::from_db(&db)
}

fn baked(store: &Store, ground: GroundShapes) -> (Manifest, Arc<TerrainBake>) {
    let source = Synthetic::new();
    let bake = TerrainBake::new(source.clone(), Arc::new(NoFootprints), Arc::new(Layers), ground, config());
    let mut baker = Baker::new(store.clone(), Arc::new(Host { source }));
    bake.register(&mut baker);
    let failed = bake.bake(&baker, &ws(), 16);
    assert!(failed.is_empty(), "{failed:?}");
    (baker.manifest(), bake)
}

fn tile(store: &Store, manifest: &Manifest, c: TileCoord) -> crate::HeightTile {
    let digest = manifest.products[&ProductKey::new(tile_step(c), tile_subject(&ws(), c))];
    TileProduct::from_bytes(&store.get(&digest).unwrap()).unwrap().height_tile()
}

/// Metres from (x, y) to the brook's middle line, and its level there.
fn brook_at(x: f64, y: f64) -> (f64, f64) {
    let t = (((x - 60.0) * 190.0 + (y + 40.0) * -20.0) / (190.0 * 190.0 + 400.0)).clamp(0.0, 1.0);
    ((x - 60.0 - 190.0 * t).hypot(y + 40.0 + 20.0 * t), -2.0 * t)
}

#[test]
fn a_course_changes_only_its_reach_and_every_tile_and_level_agrees() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(folder.path()).unwrap();
    let (original, bake) = baked(&store, GroundShapes::default());
    let (cut, shaped) = baked(&store, shapes(&[BROOK]));
    let all = bake.plan(&ws());
    let (mut touched, mut on_bed, mut deepest) = (0, 0, 0.0f32);
    for &c in &all.tiles {
        let (a, b) = (tile(&store, &original, c), tile(&store, &cut, c));
        if c.level == 0 && shaped.ground.key(&ws(), c).is_none() {
            let key = ProductKey::new(TILE_STEP, tile_subject(&ws(), c));
            assert_eq!(original.products[&key], cut.products[&key], "{c:?}: no shape reaches it");
        } else {
            touched += usize::from(c.level == 0);
        }
        for j in 0..=TILE_QUADS {
            for i in 0..=TILE_QUADS {
                let (gx, gz) = c.global_sample(i, j);
                let (x, y) = (crate::sample_meters(gx), -crate::sample_meters(gz));
                let (off, level) = brook_at(x, y);
                let (h0, h) = (a.get(i, j), b.get(i, j));
                if off > 1.5 + 4.0 / 0.7 + 0.01 {
                    assert_eq!(h0.to_bits(), h.to_bits(), "{c:?} ({x}, {y}): outside the course");
                }
                assert!(h <= h0 + 0.02 && h0 - h <= 4.02, "{c:?} ({x}, {y}): {h0} to {h}");
                deepest = deepest.max(h0 - h);
                if off < 0.3 && f64::from(h0) > level && f64::from(h0) < level + 4.0 {
                    on_bed += 1;
                    assert!((f64::from(h) - level).abs() < 0.05, "{c:?} ({x}, {y}): bed {h}, file {level}");
                }
            }
        }
        // Shared edges, and the coarser level at its own samples.
        let east = TileCoord::new(c.level, c.x + 1, c.z);
        if all.tiles.contains(&east) {
            let e = tile(&store, &cut, east);
            assert!((0..=TILE_QUADS).all(|j| b.get(TILE_QUADS, j).to_bits() == e.get(0, j).to_bits()), "{c:?}: a seam");
        }
        if c.level > 0 {
            let child = c.children()[0];
            if all.tiles.contains(&child) {
                let f = tile(&store, &cut, child);
                assert!((0..=TILE_QUADS / 2).all(|k| (b.get(k, k) - f.get(2 * k, 2 * k)).abs() <= 0.02), "{c:?}: not its child");
            }
        }
    }
    assert!(touched > 1 && on_bed > 20 && deepest > 3.9, "{touched} tiles, {on_bed} bed samples, {deepest} m");
}

#[test]
fn off_or_without_files_the_bake_is_the_original_one() {
    let off = format!(r#"define(kind: "sf.tunable", id: "{}", value: (value: false, source: "test")),"#, GROUND_SHAPES.name());
    assert!(!shapes(&[BROOK]).is_empty(), "on by default");
    assert!(shapes(&[BROOK, &off]).is_empty(), "the switch leaves no shape, so no key and no height differs");
    let elsewhere = BROOK.replace("\"test\"", "\"another\"");
    let c = TileCoord::new(0, 0, 0);
    assert_eq!(shapes(&[&elsewhere]).key(&ws(), c), None, "a shape belongs to its worldspace");
}

#[test]
fn editing_a_shape_changes_only_the_keys_of_the_tiles_it_reaches() {
    let (a, b) = (shapes(&[BROOK]), shapes(&[&BROOK.replace("level: -2.0", "level: -2.5")]));
    let long = BROOK.replace("points: [", "points: [(x: -900.0, y: -40.0, level: 1.0, width: 2.0), ");
    let (c, d) = (shapes(&[&long]), shapes(&[&long.replace("level: -2.0", "level: -2.5")]));
    let mut changed = 0;
    for z in -2..4 {
        for x in -5..4 {
            let t = TileCoord::new(0, x, z);
            let near = a.key(&ws(), t).is_some();
            assert_eq!(a.key(&ws(), t) != b.key(&ws(), t), near, "{t:?}");
            assert!(c.key(&ws(), t) == d.key(&ws(), t) || near, "{t:?}: the far end of a long course keeps its key");
            changed += usize::from(near);
        }
    }
    assert!((1..6).contains(&changed), "{changed}");
}

#[test]
fn a_dyke_is_built_up_and_a_bed_cuts_it_whatever_their_order() {
    let (both, swapped) = (shapes(&[BROOK, DYKE]), shapes(&[&DYKE.replace("a_dyke", "0"), BROOK]));
    let at = |s: &GroundShapes, x: f64, y: f64| s.height(&ws(), x, y, 1.0);
    assert!((at(&both, 150.0, -25.0) - 3.0).abs() < 1e-5, "at most max_change_m over the ground");
    let (_, level) = brook_at(150.0, -49.47);
    assert!((f64::from(at(&both, 150.0, -49.47)) - level).abs() < 0.01, "the bed keeps its level through the dyke");
    for k in 0..400 {
        let (x, y) = (140.0 + f64::from(k % 20), -60.0 + f64::from(k / 20) * 1.5);
        assert_eq!(at(&both, x, y).to_bits(), at(&swapped, x, y).to_bits());
    }
    let bad = shapes(&[&BROOK.replace("side_slope: 0.7", "side_slope: 0.0")]);
    assert!(bad.is_empty() && bad.problems.len() == 1, "{:?}", bad.problems);
}
