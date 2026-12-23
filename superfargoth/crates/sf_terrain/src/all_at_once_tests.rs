//! Every terrain product in one bake, the layer arrays beside the tiles, against the stages it replaced (kept here only).

use super::*;

/// The land of [`Synthetic`] under the layers of a [`Pack`].
struct Both(Host, PackInputs);

impl Inputs for Both {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        self.1.file_fingerprint(path)
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        self.1.read_file(path)
    }
    fn record_fingerprint(&self, kind: &str, id: &str) -> Result<Option<Digest>, BakeError> {
        if kind == SOURCE_TILE_KIND { self.0.record_fingerprint(kind, id) } else { self.1.record_fingerprint(kind, id) }
    }
}

/// A source with one tile that cannot be read.
struct Holed(Arc<Synthetic>, Option<u64>);

impl TerrainSource for Holed {
    fn tiles(&self, ws: &WorldspaceId, out: &mut dyn FnMut(SourceTileInfo)) {
        self.0.tiles(ws, out);
    }
    fn read(&self, ws: &WorldspaceId, tile: SourceTileId) -> Option<SourceTile> {
        if self.1 == Some(tile.0) { None } else { self.0.read(ws, tile) }
    }
}

/// The bake as it was: table, arrays, each level of tiles, then what is made from the tiles.
fn in_stages(bake: &TerrainBake, baker: &Baker, edge: u32) -> Vec<(ProductKey, Arc<BakeError>)> {
    let products = bake.products(&ws(), edge);
    let stage = |k: &ProductKey| match k.step.as_str() {
        LAYER_TABLE_STEP => 0,
        LAYERS_STEP => 1,
        TILE_STEP | PYRAMID_STEP => 2 + usize::from(parse_tile_subject(&k.subject).unwrap().1.level),
        _ => usize::MAX,
    };
    let mut failed = Vec::new();
    for keys in products.chunk_by(|a, b| stage(a) == stage(b)) {
        failed.extend(baker.bake(keys).failures().map(|(k, e)| (k.clone(), e.clone())));
    }
    failed
}

/// The products, the failures in their order, and the seconds.
fn bake(pack: &Arc<Pack>, hole: Option<u64>, edge: u32, stages: bool) -> (sf_bake::Manifest, Vec<String>, f64) {
    let dir = tempfile::tempdir().unwrap();
    let land = Synthetic::new();
    let source = Arc::new(Holed(land.clone(), hole));
    let bake = TerrainBake::new(source, Arc::new(NoFootprints), pack.clone(), crate::GroundShapes::default(), config());
    let mut baker = Baker::new(Store::open(dir.path()).unwrap(), Arc::new(Both(Host { source: land }, PackInputs(pack.clone()))));
    bake.register(&mut baker);
    let start = std::time::Instant::now();
    let failed = if stages { in_stages(&bake, &baker, edge) } else { bake.bake(&baker, &ws(), edge) };
    let seconds = start.elapsed().as_secs_f64();
    (baker.manifest(), failed.iter().map(|(k, e)| format!("{k}: {e}")).collect(), seconds)
}

#[test]
fn one_bake_makes_and_refuses_what_the_stages_did() {
    let whole = full_pack(9, |k| (1 << (k % 7), 3 + k as u32));
    let mut damaged = full_pack(9, |_| (16, 16));
    damaged.raw("n4.raw", vec![1]);
    let mut missing = full_pack(9, |_| (16, 16));
    missing.files.remove("a2.raw");
    // A damaged map fails the arrays; a missing albedo the table, and what reads it; a hole the tiles over it and upwards.
    for (pack, hole, least) in [(whole, None, 0), (damaged, None, 1), (missing, Some(7), 10)] {
        let pack = Arc::new(pack);
        for threads in [1, 5] {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            let (old, new) = pool.install(|| (bake(&pack, hole, 32, true), bake(&pack, hole, 32, false)));
            assert!(old.1.len() >= least && old.1.is_empty() == (least == 0), "{:?}", old.1);
            assert_eq!((&new.0, &new.1), (&old.0, &old.1), "{threads} threads");
        }
    }
}

/// `cargo test -p sf_terrain --features bake --lib -- --ignored --nocapture one_bake_time`
#[test]
#[ignore = "measurement: every terrain product in stages and in one bake"]
fn one_bake_time() {
    let mut pack = full_pack(4, |_| (1024, 1024));
    let four = pack.layers.clone();
    for k in 4..9 {
        pack.layers.push((RecordId::new(&format!("layer {k}")), four[k % 4].1.clone()));
    }
    let pack = Arc::new(pack);
    let mut times = [Vec::new(), Vec::new()];
    for i in 0..10 {
        let (_, failed, seconds) = bake(&pack, None, 1024, i % 2 == 0);
        assert!(failed.is_empty(), "{failed:?}");
        times[i % 2].push(seconds);
    }
    for t in &mut times {
        t.sort_by(f64::total_cmp);
    }
    let [old, new] = times.map(|t| format!("{:.2} s ({:.2}-{:.2})", t[2], t[0], t[4]));
    println!("9 layers of 1024², {} threads, median of 5: stages {old}, one bake {new}", rayon::current_num_threads());
}
