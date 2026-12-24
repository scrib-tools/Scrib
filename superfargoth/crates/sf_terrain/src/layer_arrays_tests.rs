//! `terrain.layers` made only at the size a load keeps, and read in chunks: against the largest arrays cut at load and the
//! step that read every file first (kept here only).

use super::*;
use crate::{DEFAULT_LAYER_BUDGET, LAYER_ARRAY_MAX_EDGE, LayerCap};

#[path = "all_at_once_tests.rs"]
mod all_at_once_tests;

/// The five texture presets: their caps, weakest first.
const PRESETS: [Option<u32>; 5] = [Some(256), Some(512), Some(1024), Some(2048), None];

fn table(layers: usize, source_edge: u32) -> LayerTable {
    let info = LayerInfo {
        id: layer_id("made up"),
        record: "made up".to_owned(),
        tiling_m: 1.0,
        triplanar: false,
        displacement_m: 0.0,
        mean_albedo: [0.0; 3],
        mean_height: 0.0,
        p90_height: 0.0,
        source_edge,
    };
    LayerTable { layers: vec![info; layers], ..LayerTable::default() }
}

/// What a game under `preset` bakes, with a floor of 1024.
fn baked_edge(layers: usize, source_edge: u32, preset: Option<u32>) -> u32 {
    LayerCap::preset(preset).at_least(1024).edge(&table(layers, source_edge), LAYER_ARRAY_MAX_EDGE)
}

#[test]
fn the_edge_to_bake_follows_the_preset_the_budget_and_the_sources() {
    let edges = |layers, source| PRESETS.map(|p| baked_edge(layers, source, p));
    assert_eq!(edges(8, 2048), [1024, 1024, 1024, 2048, 2048], "few layers: the preset decides, not under the floor");
    // Three arrays of a 2048² slice are 16 MiB and a few blocks: 1 GiB holds 63 layers.
    assert_eq!(edges(63, 2048), [1024, 1024, 1024, 2048, 2048]);
    assert_eq!(edges(64, 2048), [1024; 5], "many layers: the budget decides for every preset");
    assert_eq!(edges(142, 4096), [1024; 5]);
    assert_eq!(edges(600, 2048), [512; 5], "the budget goes under the floor");
    assert_eq!(edges(8, 256), [256; 5], "small sources are never enlarged");
    assert_eq!(edges(8, 700), [1024; 5]);
    assert_eq!(edges(8, 8192), [1024, 1024, 1024, 2048, 2048]);
    assert_eq!(edges(0, 2048), [4; 5], "no layers, no sources");
    // The floor is the tunable's; presets that need the same arrays ask for the same.
    assert_eq!(LayerCap::preset(Some(256)).at_least(512).edge(&table(8, 2048), LAYER_ARRAY_MAX_EDGE), 512);
    let asked = PRESETS.map(|p| LayerCap::preset(p).at_least(1024));
    assert!(asked[0] == asked[1] && asked[1] == asked[2] && asked[2] != asked[3] && asked[3] == asked[4], "{asked:?}");
}

#[test]
fn every_preset_loads_the_same_size_as_from_the_largest_arrays() {
    for layers in [1, 8, 63, 64, 142, 255, 256, 600] {
        for source in [1, 256, 700, 1024, 2048, 4096] {
            for (n, chosen) in PRESETS.into_iter().enumerate() {
                let baked = baked_edge(layers, source, chosen);
                let largest = table(layers, source).array_edge(LAYER_ARRAY_MAX_EDGE);
                // The preset of the bake and every lower one.
                for played in PRESETS.into_iter().take(n + 1) {
                    let left = |edge: u32| edge >> LayerCap::preset(played).skip(edge, edge.trailing_zeros() + 1, layers);
                    assert_eq!(left(baked), left(largest), "{layers} layers of {source}², baked for {chosen:?}, played at {played:?}");
                }
            }
        }
    }
}

/// The step as it was: every file read before any is decoded.
struct AllAtOnceStep(Arc<TerrainBake>, Arc<Pack>);

impl Step for AllAtOnceStep {
    fn id(&self) -> &'static str {
        LAYERS_STEP
    }
    fn version(&self) -> u32 {
        LayersStep(self.0.clone()).version()
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        LayersStep(self.0.clone()).plan(subject, cx)
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let err = |e: String| BakeError::step(&ProductKey::new(LAYERS_STEP, subject), e);
        let table = LayerTable::from_bytes(&cx.product(LAYER_TABLE_STEP, "")?).unwrap();
        let size = table.array_edge(subject.parse().unwrap());
        let mut jobs = Vec::new();
        for info in &table.layers {
            cx.record(LAYER_KIND, &info.record)?;
            let l = self.1.layer(&RecordId::new(&info.record)).unwrap();
            let mut read = |p: Option<String>| p.map(|p| Ok::<_, BakeError>((p.clone(), cx.read_file(&p)?))).transpose();
            jobs.push([read(Some(l.albedo_height))?, read(l.normal)?, read(l.arm)?, read(l.height)?]);
        }
        let mips = size.trailing_zeros() + 1;
        let mut arrays = LayerArrays { table, size, mips, albedo_height: vec![], normal: vec![], ao_roughness: vec![] };
        for files in jobs {
            let mut decoded = [LayerFile::AlbedoHeight, LayerFile::Normal, LayerFile::Arm, LayerFile::Height].into_iter().zip(files).map(|(role, f)| {
                f.map(|(path, bytes)| self.1.decode(&path, &bytes, role).map_err(|e| err(format!("{path}: {e}")))).transpose()
            });
            let mut next = || decoded.next().unwrap();
            let (a, mut n, r, h) = (next()?, next()?, next()?, next()?);
            if let Some(n) = &mut n {
                normal_to_array_frame(&mut n.rgba);
            }
            let a = a.map(|a| if let Some(h) = &h { a.with_height(h) } else { a });
            let [a, n, r] = encode_layer(a.as_ref(), n.as_ref(), r.as_ref(), size);
            arrays.albedo_height.extend(a);
            arrays.normal.extend(n);
            arrays.ao_roughness.extend(r);
        }
        Ok(arrays.to_bytes())
    }
}

/// A store with `pack`'s arrays under `cap`: the bytes of the product and the trace log, or the error; and the seconds.
struct Arrays {
    dir: tempfile::TempDir,
    baked: Baked,
    manifest: sf_bake::Manifest,
    seconds: f64,
}

fn bake_arrays(pack: &Arc<Pack>, edge: impl Fn(&TerrainBake, &Baker) -> u32, old: bool) -> Arrays {
    let dir = tempfile::tempdir().unwrap();
    let bake =
        TerrainBake::new(Synthetic::new(), Arc::new(NoFootprints), pack.clone(), crate::GroundShapes::default(), config());
    let mut baker = Baker::new(Store::open(dir.path()).unwrap(), Arc::new(PackInputs(pack.clone())));
    baker.register(LayerTableStep(bake.clone()));
    if old {
        baker.register(AllAtOnceStep(bake.clone(), pack.clone()));
    } else {
        baker.register(LayersStep(bake.clone()));
    }
    let edge = edge(&bake, &baker);
    let start = std::time::Instant::now();
    let digest = baker.product(&ProductKey::new(LAYERS_STEP, edge.to_string()));
    let seconds = start.elapsed().as_secs_f64();
    let result = digest
        .map(|d| (baker.store().get(&d).unwrap(), std::fs::read(dir.path().join("traces.log")).unwrap()))
        .map_err(|e| e.to_string());
    let manifest = baker.manifest();
    Arrays { dir, baked: result, manifest, seconds }
}

/// Layers with every map: albedo with height, normal, ARM; `edge` gives each layer's size.
fn full_pack(layers: usize, edge: impl Fn(usize) -> (u32, u32)) -> Pack {
    let mut pack = Pack::default();
    for k in 0..layers {
        let (w, h) = edge(k);
        for (m, name) in ["a", "n", "r", "h"].into_iter().enumerate() {
            pack.file(&format!("{name}{k}.raw"), w, h, (10 * k + m) as u32);
        }
        pack.add_layer(&format!("layer {k}"), &format!("a{k}.raw"), (k % 3 == 0).then_some(format!("h{k}.raw")).as_deref());
        let layer = &mut pack.layers[k].1;
        layer.normal = (k % 4 != 1).then(|| format!("n{k}.raw"));
        layer.arm = (k % 5 != 2).then(|| format!("r{k}.raw"));
    }
    pack
}

#[test]
fn reading_in_chunks_gives_the_same_bytes_inputs_and_first_error() {
    let compare = |pack: Pack| -> Baked {
        let pack = Arc::new(pack);
        let old = bake_arrays(&pack, |_, _| 32, true).baked;
        for threads in [1, 3, 40] {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            assert_eq!(pool.install(|| bake_arrays(&pack, |_, _| 32, false).baked), old, "{threads} threads");
        }
        old
    };
    let pack = || full_pack(37, |k| (1 << (k % 7), 3 + k as u32 % 20));
    let (bytes, _) = compare(pack()).unwrap();
    assert_eq!(LayerArrays::from_bytes(&bytes).unwrap().table.layers.len(), 37);
    // Missing and damaged files, near and chunks apart: a missing one is named first wherever it stands, then the first
    // damaged one. (The table reads albedo and height before this step.)
    let missing: fn(&mut Pack, &str) = |p, f| drop(p.files.remove(f));
    let damaged: fn(&mut Pack, &str) = |p, f| p.raw(f, vec![1]);
    for (faults, named) in [
        ([(damaged, "n3.raw"), (missing, "r35.raw")], "r35.raw"),
        ([(damaged, "r36.raw"), (damaged, "n4.raw")], "n4.raw"),
        ([(missing, "n36.raw"), (missing, "r4.raw")], "r4.raw"),
        ([(damaged, "n4.raw"), (damaged, "r4.raw")], "n4.raw"),
    ] {
        let mut p = pack();
        for (fault, file) in faults {
            fault(&mut p, file);
        }
        let said = compare(p).unwrap_err();
        assert!(said.contains(named), "{named}: {said}");
    }
}

/// The arrays a game under `preset` loads from `a`'s store.
fn load(a: &Arrays, preset: Option<u32>) -> LayerArrays {
    let tiles = BakedTerrain::new(Store::open(a.dir.path()).unwrap(), &a.manifest, ws());
    tiles.layers_capped(None, &LayerCap::preset(preset)).unwrap().unwrap()
}

/// A bake for `preset` and the largest bake, each loaded under `preset`.
fn both(pack: Pack, preset: Option<u32>) -> (LayerArrays, LayerArrays) {
    let pack = Arc::new(pack);
    let cap = LayerCap::preset(preset).at_least(1024);
    let small = bake_arrays(&pack, |bake, baker| bake.layers_edge(baker, LAYER_ARRAY_MAX_EDGE, &cap), false);
    let large = bake_arrays(&pack, |_, _| LAYER_ARRAY_MAX_EDGE, true);
    (load(&small, preset), load(&large, preset))
}

/// Sources of the largest edge: one step down is the same average either way. Sources under the floor: the same arrays.
#[test]
fn a_smaller_bake_loads_as_the_largest_one_cut_down() {
    let pack = full_pack(3, |_| (2048, 2048));
    let (new, old) = both(pack, Some(1024));
    assert_eq!((new.size, new.mips), (1024, 11));
    assert!(new == old, "2048² sources at Medium: every byte");
    let (new, old) = both(full_pack(2, |_| (256, 256)), None);
    assert!(new.size == 256 && new == old, "small sources: the same arrays");
}

/// Where the direct way differs from the cut one: a map smaller than the arrays was enlarged and averaged back, which
/// blurs it; a larger one is averaged once and not twice, which moves a value by rounding.
#[test]
fn a_smaller_bake_is_sharper_where_a_map_was_enlarged_first() {
    // The first level of each way, before the encoder: the picture at 1024² against 2048² averaged down.
    let levels = |edge: u32, kind: MapKind| {
        let mut pack = Pack::default();
        pack.file("p", edge, edge, 7);
        let img = pack.decode("p", &pack.files["p"].1, LayerFile::AlbedoHeight).unwrap();
        let direct = mip_chain(&img, 1024, kind);
        let cut = mip_chain(&img, 2048, kind).split_off(2048 * 2048 * 4);
        let most = direct.iter().zip(&cut).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        (direct[..1024 * 1024 * 4] == img.rgba, most)
    };
    assert_eq!(levels(2048, MapKind::Albedo), (false, 0));
    assert_eq!(levels(2048, MapKind::Normal), (false, 0));
    let (own_texels, most) = levels(1024, MapKind::Linear);
    assert!(own_texels && most > 20, "the source's own texels, the old way blurred them: up to {most}");
    for kind in [MapKind::Albedo, MapKind::Normal, MapKind::Linear] {
        let (_, most) = levels(4096, kind);
        println!("4096² source, {kind:?}: at most {most} of 255 apart");
        assert!(most <= 1, "{kind:?}: {most}");
    }
}

/// `cargo test -p sf_terrain --features bake --lib -- --ignored --nocapture layer_arrays_time`
#[test]
#[ignore = "measurement: terrain.layers seconds at 2048² and at 1024² on made-up 2048² layers"]
fn layer_arrays_time() {
    let mut pack = full_pack(4, |_| (2048, 2048));
    let four = pack.layers.clone();
    for k in 4..12 {
        pack.layers.push((RecordId::new(&format!("layer {k}")), four[k % 4].1.clone()));
    }
    let pack = Arc::new(pack);
    let table_first = |edge: u32| {
        move |bake: &TerrainBake, baker: &Baker| {
            bake.layers_edge(baker, LAYER_ARRAY_MAX_EDGE, &LayerCap { max_edge: Some(edge), budget: Some(DEFAULT_LAYER_BUDGET) })
        }
    };
    let before = bake_arrays(&pack, table_first(2048), false);
    let after = bake_arrays(&pack, table_first(1024), false);
    assert!(before.baked.is_ok() && after.baked.is_ok());
    println!(
        "terrain.layers, 12 made-up layers of 2048² (store included), {} threads: 2048² {:.2} s, 1024² {:.2} s",
        rayon::current_num_threads(), before.seconds, after.seconds
    );
}
