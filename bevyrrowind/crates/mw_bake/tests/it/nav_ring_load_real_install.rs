//! Where a navmesh ring load's time goes (nav.md "Streaming"; the 2026-12-06 walk stutter, ledger nav): the humanoid `nav.tiles`
//! within 256 m of Balmora's street tile (-16, 9), read from the last bake as `sf_nav_bevy`'s
//! residency does (store read and `BakedTile::decode` on the IO pool, `RecastBackend::add_tile` on
//! the main thread in the scheduler's activate budget), each part timed per tile,
//! nearest first, into one backend (so `add_tile` links neighbours as in the game). Then every
//! tile removed. Prints totals, means and the worst tile per part; asserts nothing on time.
//! Uses the default bake cache (or `SF_SCENE_CACHE=<dir>`); `MORROWIND_DIR` or the detected install.
//!
//! `cargo test -p mw_bake --test it nav_ring_load_real_install:: -- --ignored --nocapture`
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, reason = "a few hundred tiles, printed")]

use std::time::{Duration, Instant};

use mw_bake::nav::{HUMANOID, REGION, base_classes};
use mw_install::MorrowindInstall;
use sf_bake::Store;
use sf_nav::{BakedTile, NavBackend, TileKey};
use sf_nav_bake::{TILES, tile_subject};
use sf_nav_recast::{RecastBackend, RecastConfig};

const CENTRE: (i32, i32) = (-16, 9);
const RADIUS_M: f32 = 256.0;

#[derive(Default)]
struct Part {
    total: Duration,
    worst: Duration,
}

impl Part {
    fn add(&mut self, d: Duration) {
        self.total += d;
        self.worst = self.worst.max(d);
    }
    fn line(&self, name: &str, n: usize) -> String {
        format!(
            "{name}: total {:.1} ms, mean {:.3} ms, worst {:.3} ms",
            self.total.as_secs_f64() * 1e3,
            self.total.as_secs_f64() * 1e3 / n.max(1) as f64,
            self.worst.as_secs_f64() * 1e3
        )
    }
}

#[test]
#[ignore = "measurement: needs a Morrowind install and its last bake"]
fn nav_ring_load_cost_around_balmora() {
    let explicit = std::env::var_os("MORROWIND_DIR").map(std::path::PathBuf::from);
    let (install, _) = MorrowindInstall::detect(explicit.as_deref()).expect("Morrowind install");
    let root = std::env::var_os("SF_SCENE_CACHE")
        .map_or_else(|| mw_bake::default_cache_root().expect("cache root"), std::path::PathBuf::from);
    let store = Store::open(&root).expect("store");
    let manifest = store.load_manifest(&mw_bake::profile_name(&install)).expect("manifest");
    let cfg = base_classes().into_iter().find(|c| c.class.id == HUMANOID).expect("humanoid class");
    let size = cfg.cell_size * f32::from(cfg.tile_cells);
    let reach = (RADIUS_M / size).ceil() as i32;
    let mut keys: Vec<(f32, TileKey)> = Vec::new();
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            let d = (dx as f32).hypot(dz as f32) * size;
            if d <= RADIUS_M {
                let key = TileKey {
                    ws: mw_bake::world::exterior(),
                    class: HUMANOID,
                    region: REGION,
                    x: CENTRE.0 + dx,
                    z: CENTRE.1 + dz,
                };
                keys.push((d, key));
            }
        }
    }
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut backend = RecastBackend::new(RecastConfig::new(base_classes())).expect("backend");
    let (mut read, mut decode, mut add) = (Part::default(), Part::default(), Part::default());
    let (mut unbaked, mut empty, mut resident, mut bytes) = (0, 0, 0, 0usize);
    let mut sizes: Vec<usize> = Vec::new();
    for (_, key) in &keys {
        let Some(digest) = manifest.get(TILES, &tile_subject(key)) else {
            unbaked += 1;
            continue;
        };
        let t = Instant::now();
        let raw = store.get(&digest).expect("store read");
        read.add(t.elapsed());
        bytes += raw.len();
        let t = Instant::now();
        let tile = BakedTile::decode(&raw).expect("decode");
        decode.add(t.elapsed());
        let Some(tile) = tile else {
            empty += 1;
            continue;
        };
        sizes.push(tile.blob.len());
        let t = Instant::now();
        backend.add_tile(key.clone(), &tile.blob).expect("add_tile");
        add.add(t.elapsed());
        resident += 1;
    }
    let mut remove = Part::default();
    for (_, key) in &keys {
        let t = Instant::now();
        let _ = backend.remove_tile(key);
        remove.add(t.elapsed());
    }
    sizes.sort_unstable();
    let read_n = keys.len() - unbaked;
    println!(
        "nav ring load around ({}, {}) within {RADIUS_M} m: {} tiles planned, {unbaked} unbaked, {empty} empty, \
         {resident} resident; {:.1} MiB read; blob median {} B, max {} B",
        CENTRE.0,
        CENTRE.1,
        keys.len(),
        bytes as f64 / (1024.0 * 1024.0),
        sizes.get(sizes.len() / 2).copied().unwrap_or(0),
        sizes.last().copied().unwrap_or(0),
    );
    println!("{}", read.line("store read", read_n));
    println!("{}", decode.line("decode", read_n));
    println!("{}", add.line("add_tile", resident));
    println!("{}", remove.line("remove_tile", keys.len()));
    assert!(resident > 0, "the bake has humanoid tiles around Balmora");
}
