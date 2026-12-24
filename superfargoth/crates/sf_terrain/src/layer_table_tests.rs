//! `terrain.layer_table` against the serial loop it replaced (kept here only): the same bytes, and the
//! same error when files are missing or damaged.

use sf_bake::{PlanCx, ProductKey, RunCx, Step};

use super::*;
use crate::{LayerInfo, layer_id};

#[path = "layer_arrays_tests.rs"]
mod layer_arrays_tests;

/// Made-up layers over made-up files: width and height (LE), then RGBA8.
#[derive(Default)]
struct Pack {
    layers: Vec<(RecordId, TerrainLayer)>,
    files: HashMap<String, (Digest, Vec<u8>)>,
}

impl Pack {
    fn file(&mut self, path: &str, width: u32, height: u32, seed: u32) {
        let mut bytes = [width.to_le_bytes(), height.to_le_bytes()].concat();
        let mut x = seed.wrapping_mul(2_654_435_761) | 1;
        for _ in 0..width * height {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            bytes.extend(x.to_le_bytes());
        }
        self.raw(path, bytes);
    }
    fn raw(&mut self, path: &str, bytes: Vec<u8>) {
        self.files.insert(path.to_owned(), (Digest::of(&bytes), bytes));
    }
    fn add_layer(&mut self, id: &str, albedo: &str, height: Option<&str>) {
        let k = self.layers.len() as f32;
        let layer = TerrainLayer {
            albedo_height: albedo.to_owned(),
            normal: None,
            arm: None,
            height: height.map(str::to_owned),
            tiling_m: 1.5 + k,
            triplanar: self.layers.len().is_multiple_of(3),
            displacement_m: 0.01 * k,
            surface: None,
        };
        self.layers.push((RecordId::new(id), layer));
    }
}

impl LayerSource for Pack {
    fn layers(&self) -> Vec<RecordId> {
        self.layers.iter().map(|(id, _)| id.clone()).collect()
    }
    fn layer(&self, id: &RecordId) -> Option<TerrainLayer> {
        self.layers.iter().find(|(i, _)| i == id).map(|(_, l)| l.clone())
    }
    fn decode(&self, path: &str, bytes: &[u8], file: LayerFile) -> Result<LayerImage, String> {
        let Some((head, rgba)) = bytes.split_first_chunk::<8>() else { return Err(format!("damaged {path} as {file:?}")) };
        let edge = |k: usize| u32::from_le_bytes([head[k], head[k + 1], head[k + 2], head[k + 3]]);
        Ok(LayerImage { width: edge(0), height: edge(4), rgba: rgba.to_vec() })
    }
}

struct PackInputs(Arc<Pack>);

impl Inputs for PackInputs {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        Ok(self.0.files.get(path).map(|(d, _)| *d))
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        self.0.files.get(path).map(|(_, b)| b.clone()).ok_or_else(|| BakeError::Other(format!("no {path}")))
    }
    fn record_fingerprint(&self, _: &str, id: &str) -> Result<Option<Digest>, BakeError> {
        Ok(Some(Digest::of(id.as_bytes())))
    }
}

/// The step as it was: one layer after the other, `powf` per texel.
struct SerialStep(Arc<TerrainBake>, Arc<Pack>);

fn serial_mean_color(img: &LayerImage) -> ([f32; 3], f32) {
    let mut sum = [0.0f64; 4];
    for px in img.rgba.as_chunks::<4>().0 {
        for a in 0..3 {
            sum[a] += f64::from(srgb_to_linear(px[a]));
        }
        sum[3] += f64::from(px[3]) / 255.0;
    }
    let n = (img.rgba.len() / 4).max(1) as f64;
    let m = sum.map(|s| (s / n) as f32);
    ([m[0], m[1], m[2]], m[3])
}

impl Step for SerialStep {
    fn id(&self) -> &'static str {
        LAYER_TABLE_STEP
    }
    fn version(&self) -> u32 {
        LayerTableStep(self.0.clone()).version()
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        LayerTableStep(self.0.clone()).plan(subject, cx)
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let err = |e: String| BakeError::step(&ProductKey::new(LAYER_TABLE_STEP, subject), e);
        let src = &*self.1;
        let mut table = LayerTable { fill_height: config().fill_height, ..LayerTable::default() };
        for id in src.layers() {
            cx.record(LAYER_KIND, id.as_str())?;
            let layer = src.layer(&id).ok_or_else(|| err(format!("terrain layer {id:?} is missing")))?;
            let bytes = cx.read_file(&layer.albedo_height)?;
            let mut img = src.decode(&layer.albedo_height, &bytes, LayerFile::AlbedoHeight).map_err(err)?;
            if let Some(path) = &layer.height {
                let bytes = cx.read_file(path)?;
                let height = src.decode(path, &bytes, LayerFile::Height).map_err(|e| err(format!("{path}: {e}")))?;
                img = img.with_height(&height);
            }
            let (mean_albedo, mean_height) = serial_mean_color(&img);
            let p90_height = height_percentile(&img, 0.9);
            let lid = layer_id(id.as_str());
            if let Some(other) = table.layers.iter().find(|l| l.id == lid) {
                return Err(err(format!("layers {} and {id:?} hash to the same id", other.record)));
            }
            table.layers.push(LayerInfo {
                record: id.as_str().to_owned(),
                id: lid,
                tiling_m: quantize_tiling(layer.tiling_m),
                triplanar: layer.triplanar,
                displacement_m: layer.displacement_m,
                mean_albedo,
                mean_height,
                p90_height,
                source_edge: img.width.max(img.height),
            });
        }
        let fill = layer_id(&config().default_layer);
        table.fill_layer = table.layers.iter().any(|l| l.id == fill).then_some(fill);
        Ok(table.to_bytes())
    }
}

/// The table's bytes and the trace log (every recorded input), or the error.
type Baked = Result<(Vec<u8>, Vec<u8>), String>;

fn bake_table(pack: &Arc<Pack>, serial: bool) -> (Baked, f64) {
    let dir = tempfile::tempdir().unwrap();
    let bake =
        TerrainBake::new(Synthetic::new(), Arc::new(NoFootprints), pack.clone(), crate::GroundShapes::default(), config());
    let mut baker = Baker::new(Store::open(dir.path()).unwrap(), Arc::new(PackInputs(pack.clone())));
    if serial {
        baker.register(SerialStep(bake, pack.clone()));
    } else {
        baker.register(LayerTableStep(bake));
    }
    let start = std::time::Instant::now();
    let digest = baker.product(&ProductKey::new(LAYER_TABLE_STEP, ""));
    let seconds = start.elapsed().as_secs_f64();
    let result = digest
        .map(|d| (baker.store().get(&d).unwrap(), std::fs::read(dir.path().join("traces.log")).unwrap()))
        .map_err(|e| e.to_string());
    (result, seconds)
}

/// Old and new on one, three and forty threads.
fn assert_same(pack: Pack) -> Baked {
    let pack = Arc::new(pack);
    let (old, _) = bake_table(&pack, true);
    for threads in [1, 3, 40] {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        let (new, _) = pool.install(|| bake_table(&pack, false));
        assert_eq!(new, old, "{threads} threads");
    }
    old
}

/// 37 layers (more than one chunk at any thread count) of mixed sizes, two of three with a companion.
fn mixed() -> Pack {
    let mut pack = Pack::default();
    for k in 0..37u32 {
        let (albedo, height) = (format!("a{k}.raw"), format!("h{k}.raw"));
        pack.file(&albedo, 1 << (k % 7), 1 << ((k + 2) % 6), k);
        pack.file(&height, 3 + k % 20, 1 << (k % 5), 100 + k);
        let id = if k == 20 { "grass".to_owned() } else { format!("layer {k}") };
        pack.add_layer(&id, &albedo, (k % 3 != 0).then_some(height.as_str()));
    }
    pack
}

#[test]
fn the_parallel_layer_table_has_the_serial_ones_bytes_and_inputs() {
    let (bytes, _) = assert_same(mixed()).unwrap();
    let table = LayerTable::from_bytes(&bytes).unwrap();
    assert_eq!(table.layers.len(), 37);
    assert_eq!(table.fill_layer, Some(layer_id("grass")));
}

#[test]
fn the_first_layer_at_fault_names_the_error() {
    let mut said = BTreeSet::new();
    // Two faults a chunk apart, in one chunk and in one layer: every order of the three kinds.
    let faults: [fn(&mut Pack, usize); 5] = [
        |p, k| drop(p.files.remove(&format!("a{k}.raw"))),
        |p, k| p.raw(&format!("a{k}.raw"), vec![1]),
        |p, k| drop(p.files.remove(&format!("h{k}.raw"))),
        |p, k| p.raw(&format!("h{k}.raw"), vec![1]),
        |p, k| p.layers[k].0 = p.layers[0].0.clone(),
    ];
    for first in faults {
        for second in faults {
            for (a, b) in [(4, 4), (4, 5), (1, 2), (2, 35)] {
                let mut pack = mixed();
                second(&mut pack, b);
                first(&mut pack, a);
                said.insert(assert_same(pack).unwrap_err());
            }
        }
    }
    assert!(said.len() >= 10, "the faults say different things: {said:?}");
}

/// `cargo test -p sf_terrain --features bake --lib -- --ignored --nocapture layer_table_time`
#[test]
#[ignore = "measurement: terrain.layer_table seconds, serial and parallel, on made-up 2048² layers"]
fn layer_table_time() {
    let mut pack = Pack::default();
    for k in 0..4 {
        pack.file(&format!("a{k}.raw"), 2048, 2048, k);
        pack.file(&format!("h{k}.raw"), 2048, 2048, 10 + k);
    }
    for k in 0..48 {
        let height = format!("h{}.raw", k % 4);
        pack.add_layer(&format!("layer {k}"), &format!("a{}.raw", k % 4), (k % 2 == 0).then_some(height.as_str()));
    }
    let pack = Arc::new(pack);
    let (new, new_s) = bake_table(&pack, false);
    let (old, old_s) = bake_table(&pack, true);
    assert_eq!(new, old);
    println!(
        "terrain.layer_table, 48 made-up layers of 2048², half with a height companion, {} threads: serial {old_s:.2} s, now {new_s:.2} s",
        rayon::current_num_threads()
    );
}
