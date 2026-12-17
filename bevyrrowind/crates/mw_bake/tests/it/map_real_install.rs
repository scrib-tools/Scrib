//! The world map over the real exterior (`mw_bake::map`): bakes the layer's styles into a SEPARATE store (reading the terrain and
//! routes from the profile's own store, read only), assembles the whole-map PNGs and prints places, regions, tiles, MiB, wall
//! time against the budgets in map.md (5 s, ~54 MiB for 50 km).
//!
//! `cargo test --release -p mw_bake --test it map_real_install:: -- --ignored --nocapture`
//! Env: `MORROWIND_DIR`, `SF_MAP_READ` (profile store, default the bake cache), `SF_MAP_OUT` (store for the map, required),
//! `SF_MAP_PNG` (folder for the pictures, default `shots/map`), `SF_MAP_LONG_SIDE` (default 4096).
#![allow(clippy::cast_precision_loss, clippy::chunks_exact_to_as_chunks, clippy::cast_lossless)]

use std::path::PathBuf;
use std::sync::Arc;

use mw_bake::map::{MapReport, NoFiles, ProductView, assemble_image, bake_map, write_png};
use mw_install::MorrowindInstall;
use sf_bake::Store;
use sf_map::MapLayerId;
use sf_records::RecordId;
use sf_vfs::Vfs;

#[test]
#[ignore = "needs Morrowind.esm and a bake in the profile's store; writes the map into SF_MAP_OUT"]
fn map_of_the_real_exterior() {
    let explicit = std::env::var_os("MORROWIND_DIR").map(PathBuf::from);
    let (install, _) = MorrowindInstall::detect(explicit.as_deref()).expect("Morrowind install");
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).expect("vfs").vfs;
    let mut db = mw_records::load(&vfs, &install.game_files()).expect("records").db;
    sf_map::register_kinds(&mut db).unwrap();
    sf_map_bake::MapStyle::register_kind(&mut db).unwrap();
    mw_world::map::register_kinds(&mut db).unwrap();
    let source = db.add_source("map", &[]);
    let text = mw_base::GAME.text("records/map.ron");
    let outcome = sf_records::apply_record_file(&mut db, source, &text, sf_records::RecordFormat::Ron).expect("map.ron parses");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);

    let read_root = std::env::var_os("SF_MAP_READ").map_or_else(|| mw_bake::default_cache_root().expect("cache root"), PathBuf::from);
    let write_root = PathBuf::from(std::env::var_os("SF_MAP_OUT").expect("SF_MAP_OUT: the folder the map is written into (never the profile's store)"));
    assert_ne!(read_root, write_root, "the map must not be written into the store it reads");
    let read = Store::open(&read_root).expect("profile store");
    let manifest = read.load_manifest(&mw_bake::profile_name(&install)).expect("manifest");
    println!("profile manifest: {} products", manifest.products.len());
    let view = ProductView { store: read, manifest };
    let write = Store::open(&write_root).expect("map store");

    let layer = MapLayerId::new("mw.map.layer.exterior");
    let styles = [RecordId::new("mw.map.style.painted"), RecordId::new("mw.map.style.relief")];
    let out = PathBuf::from(std::env::var_os("SF_MAP_PNG").unwrap_or_else(|| "shots/map".into()));
    let long_side: u32 = std::env::var("SF_MAP_LONG_SIDE").ok().and_then(|v| v.parse().ok()).unwrap_or(4096);
    let reports: Vec<MapReport> = bake_map(write.clone(), Arc::new(NoFiles), Arc::new(db), &view, &layer, &styles).expect("map bakes");
    for r in &reports {
        println!("{r}");
        let (w, h, rgba) = assemble_image(&write, &r.manifest, &layer, &RecordId::new(&r.style), &r.index, long_side).expect("assemble");
        let mut distinct = std::collections::HashSet::new();
        let mut sum = [0f64; 3];
        for px in rgba.chunks_exact(4) {
            distinct.insert([px[0] >> 3, px[1] >> 3, px[2] >> 3]);
            for c in 0..3 {
                sum[c] += f64::from(px[c]);
            }
        }
        let n = (w * h) as f64;
        let mean = sum.map(|s| s / n);
        let var: f64 = rgba.chunks_exact(4).map(|px| (0..3).map(|c| (f64::from(px[c]) - mean[c]).powi(2)).sum::<f64>()).sum::<f64>() / n;
        println!("  picture {w}x{h}, {} distinct colours (5-bit), mean rgb {:.0}/{:.0}/{:.0}, std {:.1}", distinct.len(), mean[0], mean[1], mean[2], var.sqrt());
        assert!(distinct.len() > 16 && var > 1.0, "the picture is empty or one colour");
        let path = out.join(format!("{}.png", r.style.replace('.', "_")));
        write_png(&path, w, h, rgba).expect("png");
        println!("  wrote {}", path.display());
    }
}
