//! `pipeline.catalog` over small synthetic models baked through `mesh.cook` / `mesh.rig`.

use std::collections::HashMap;
use std::sync::Arc;

use sf_bake::{BakeError, Baker, Digest, Inputs, ProductKey, Store};

use super::*;
use crate::steps::{Importers, MeshCookStep, MeshRigStep};
use crate::{CookSettings, ImportError, MeshData, Model, ModelImporter, Node};

/// Test importer: the file is a postcard-serialized `Model`.
struct PostcardImporter;
impl ModelImporter for PostcardImporter {
    fn extensions(&self) -> &[&str] {
        &["pcm"]
    }
    fn version(&self) -> u32 {
        1
    }
    fn import(&self, path: &str, bytes: &[u8]) -> Result<Model, ImportError> {
        postcard::from_bytes(bytes).map_err(|e| ImportError { path: path.into(), message: e.to_string() })
    }
}

struct Files(HashMap<String, Vec<u8>>);
impl Inputs for Files {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        Ok(self.0.get(path).map(|b| Digest::of(b)))
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        self.0.get(path).cloned().ok_or_else(|| BakeError::Other(format!("missing {path}")))
    }
    fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
}

fn triangle(material: u32) -> MeshData {
    MeshData {
        positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        normals: Some(vec![[0.0, 0.0, 1.0]; 3]),
        indices: vec![0, 1, 2],
        material,
        ..MeshData::default()
    }
}

/// One node, one triangle, one material.
fn prop(material: Material) -> Model {
    let mut root = Node::new("root");
    root.mesh = Some(0);
    Model { nodes: vec![root], meshes: vec![triangle(0)], materials: vec![material] }
}

/// Two rigid parts under two transform nodes: `mesh.rig` skins it, `mesh.cook` keeps it static.
fn segmented() -> Model {
    let body = Node::new("body");
    let mut leg = Node::new("leg");
    leg.parent = Some(0);
    leg.translation = [0.0, 2.0, 0.0];
    let mut torso = Node::new("torso shape");
    torso.parent = Some(0);
    torso.mesh = Some(0);
    let mut shin = Node::new("shin shape");
    shin.parent = Some(1);
    shin.mesh = Some(1);
    Model { nodes: vec![body, leg, torso, shin], meshes: vec![triangle(0), triangle(0)], materials: vec![Material::default()] }
}

struct Source(Vec<CatalogModel>);
impl CatalogSource for Source {
    fn fingerprint(&self) -> [u8; 32] {
        [7; 32]
    }
    fn models(&self) -> &[CatalogModel] {
        &self.0
    }
    fn builtins(&self) -> Vec<String> {
        vec!["water".into(), "terrain".into(), "water".into()]
    }
}

const STATIC: EntityFlags = EntityFlags { shadow_caster: true, crossfade: true };

fn model(step: &str, subject: &str) -> CatalogModel {
    CatalogModel { step: step.into(), subject: subject.into(), flags: STATIC }
}

fn files() -> Arc<Files> {
    let masked = Material { alpha: AlphaMode::Mask(0.5), ..Material::default() };
    let tinted = Material { name: "tinted".into(), base_color: [0.5, 0.2, 0.1, 1.0], ..Material::default() };
    let mut files = HashMap::new();
    for (path, m) in [
        ("meshes/a.pcm", prop(Material::default())),
        // Same class and layout as `a`, other per-material data: one specimen.
        ("meshes/b.pcm", prop(tinted)),
        ("meshes/c.pcm", prop(masked)),
        ("meshes/body.pcm", segmented()),
    ] {
        files.insert(path.to_owned(), postcard::to_stdvec(&m).unwrap());
    }
    Arc::new(Files(files))
}

/// Bakes the catalog in a fresh store; returns its bytes.
fn bake(models: Vec<CatalogModel>) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let importers = Importers::new().with(Arc::new(PostcardImporter));
    let mut baker = Baker::new(Store::open(dir.path()).unwrap(), files());
    baker
        .register(MeshCookStep { importers: importers.clone(), settings: CookSettings::default(), tangents: None })
        .register(MeshRigStep { importers, settings: CookSettings::default(), tangents: None })
        .register(CatalogStep(Arc::new(Source(models))));
    let key = ProductKey::new(CATALOG_STEP, CATALOG_SUBJECT);
    let report = baker.bake(std::slice::from_ref(&key));
    assert_eq!(report.failures().count(), 0, "{:?}", report.products);
    let catalog = load_catalog(baker.store(), &baker.manifest()).expect("the catalog loads back");
    let bytes = baker.store().get(&baker.product(&key).unwrap()).unwrap();
    assert_eq!(Catalog::decode(&bytes).unwrap(), catalog);
    bytes
}

fn models() -> Vec<CatalogModel> {
    vec![
        model("mesh.cook", "meshes/a.pcm"),
        model("mesh.cook", "meshes/b.pcm"),
        model("mesh.cook", "meshes/c.pcm"),
        model("mesh.cook", "meshes/body.pcm"),
        model("mesh.rig", "meshes/body.pcm"),
        // Not in the files: counted as failed, not fatal.
        model("mesh.cook", "meshes/missing.pcm"),
    ]
}

#[test]
fn catalog_is_deterministic_deduplicated_and_splits_skinned_layouts() {
    let bytes = bake(models());
    let mut shuffled = models();
    shuffled.reverse();
    shuffled.push(model("mesh.cook", "meshes/a.pcm"));
    assert_eq!(bake(shuffled), bytes, "same input in any order: byte-identical catalog");

    let catalog = Catalog::decode(&bytes).unwrap();
    assert_eq!(catalog.format, CATALOG_FORMAT);
    let opaque = default_signature(&Material::default());
    let statics: Vec<&CatalogEntry> = catalog.entries.iter().filter(|e| !e.layout.skinned).collect();
    let shared: Vec<&&CatalogEntry> = statics.iter().filter(|e| e.material == opaque).collect();
    assert_eq!(shared.len(), 1, "a, b and the body's static cook share class and layout: one specimen");
    let expected = Representative { step: "mesh.cook".into(), model: "meshes/a.pcm".into(), lod: 0, submesh: 0, material: 0 };
    assert_eq!(shared[0].representative, expected, "the first model in sorted order represents it");
    assert!(shared[0].uses >= 3, "a, b and the body share it: {}", shared[0].uses);
    assert!(statics.iter().any(|e| e.material.fields["alpha"] == "mask"), "the masked material is its own specimen");
    assert_eq!(statics.len(), 2);

    let skinned: Vec<&CatalogEntry> = catalog.entries.iter().filter(|e| e.layout.skinned).collect();
    assert_eq!(skinned.len(), 1, "the rig's skinned layout is a distinct entry");
    assert_eq!(skinned[0].material, opaque, "same material as the static specimen, other layout");
    assert_eq!(skinned[0].representative.step, "mesh.rig");
    assert_eq!(catalog.builtins, ["terrain", "water"]);
    assert_eq!(catalog.stats.failed, 1);
    assert_eq!(catalog.stats.models, 5);
    println!(
        "pipeline.catalog (synthetic): {} specimens ({} skinned), {} builtins; models {}, submeshes {}, skipped {}, failed {}, excluded {}",
        catalog.entries.len(),
        catalog.skinned(),
        catalog.builtins.len(),
        catalog.stats.models,
        catalog.stats.submeshes,
        catalog.stats.skipped,
        catalog.stats.failed,
        catalog.stats.excluded,
    );
}

#[test]
fn excluded_materials_and_entity_flags() {
    let reader = |m: &Material| (m.alpha != AlphaMode::Blend).then(|| default_signature(m));
    let mut model_data = prop(Material { alpha: AlphaMode::Blend, ..Material::default() });
    model_data.materials.push(Material::default());
    model_data.meshes.push(triangle(1));
    let mut second = Node::new("second");
    second.parent = Some(0);
    second.mesh = Some(1);
    model_data.nodes.push(second);
    let Cooked::Static(cooked) = crate::cook(&model_data, &CookSettings::default()).unwrap() else { panic!("static") };
    let bytes = Cooked::Static(cooked).to_bytes();
    let actor = EntityFlags { shadow_caster: true, crossfade: false };
    let models = [model("mesh.cook", "x"), CatalogModel { flags: actor, ..model("mesh.cook", "y") }];
    let (found, stats, unread) = CatalogStep::enumerate(&models, &reader, |_| Some(bytes.clone()));
    assert!(unread.is_empty());
    assert!(stats.excluded > 0, "the blended submesh is kept out");
    assert_eq!(found.len(), 2, "other entity flags: another specimen of the same submesh");
    assert!(found.keys().all(|(_, m, _)| m.fields["alpha"] == "opaque"));
}

/// The step as it was: one model after the other, each read through `cx.product`.
struct SerialStep(Arc<dyn CatalogSource>);

fn serial_enumerate(
    models: &[CatalogModel],
    read: &MaterialReader<'_>,
    mut cook: impl FnMut(&CatalogModel) -> Result<Vec<u8>, BakeError>,
) -> (Specimens, CatalogStats) {
    let mut found = Specimens::new();
    let mut stats = CatalogStats::default();
    for entry in models {
        let Ok(bytes) = cook(entry) else {
            stats.failed += 1;
            continue;
        };
        let Ok(cooked) = Cooked::from_bytes(&bytes) else {
            stats.failed += 1;
            continue;
        };
        let (model, skin) = match &cooked {
            Cooked::Static(model) => (model, None),
            Cooked::Skinned(skinned) => (&skinned.model, Some(skinned)),
            Cooked::Skipped { .. } => {
                stats.skipped += 1;
                continue;
            }
        };
        stats.models += 1;
        let signatures: Vec<Option<MaterialSignature>> = model.materials.iter().map(read).collect();
        for (lod, level) in model.lods.iter().enumerate() {
            for (index, sub) in level.submeshes.iter().enumerate() {
                stats.submeshes += 1;
                let Some(Some(signature)) = signatures.get(sub.material as usize) else {
                    stats.excluded += 1;
                    continue;
                };
                let morphs = skin
                    .and_then(|s| s.streams.get(lod).and_then(|l| l.get(index)))
                    .is_some_and(|streams| !streams.targets.is_empty());
                let key = (layout(model, sub.has_tangents(), skin.is_some(), morphs), signature.clone(), entry.flags);
                let representative = Representative {
                    step: entry.step.clone(),
                    model: entry.subject.clone(),
                    lod: u32::try_from(lod).unwrap(),
                    submesh: u32::try_from(index).unwrap(),
                    material: sub.material,
                };
                found.entry(key).or_insert((representative, 0)).1 += 1;
            }
        }
    }
    (found, stats)
}

impl Step for SerialStep {
    fn id(&self) -> &'static str {
        CATALOG_STEP
    }
    fn version(&self) -> u32 {
        CatalogStep(self.0.clone()).version()
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        CatalogStep(self.0.clone()).plan(subject, cx)
    }
    fn run(&self, _: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let models = sorted_models(&*self.0);
        let read = self.0.reader(cx)?;
        let (found, stats) = serial_enumerate(&models, &*read, |m| {
            cx.product(&m.step, &m.subject).inspect_err(|_| {
                let _ = cx.file_fingerprint(&m.subject);
            })
        });
        let mut builtins = self.0.builtins();
        builtins.sort();
        builtins.dedup();
        let entries = found
            .into_iter()
            .map(|((layout, material, flags), (representative, uses))| CatalogEntry { layout, material, flags, representative, uses })
            .collect();
        Ok(postcard::to_stdvec(&Catalog { format: CATALOG_FORMAT, entries, builtins, stats }).unwrap())
    }
}

/// A made-up mesh step: the file is its product.
struct AsIs;
impl Step for AsIs {
    fn id(&self) -> &'static str {
        "made.up"
    }
    fn version(&self) -> u32 {
        1
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        cx.read_file(subject)
    }
}

/// A source whose reader reads a product of its own and keeps blended materials out.
struct Picky(Vec<CatalogModel>);
impl CatalogSource for Picky {
    fn fingerprint(&self) -> [u8; 32] {
        [8; 32]
    }
    fn models(&self) -> &[CatalogModel] {
        &self.0
    }
    fn reader<'a>(&'a self, cx: &mut RunCx<'_>) -> Result<Box<MaterialReader<'a>>, BakeError> {
        let suffix = String::from_utf8(cx.product("made.up", "suffix")?).unwrap();
        Ok(Box::new(move |m| {
            (m.alpha != AlphaMode::Blend).then(|| default_signature(m).with("name", format!("{}{suffix}", m.name)))
        }))
    }
}

/// The catalog's bytes, the trace log (every recorded input of every product, in the order they were
/// made), and the seconds the catalog took once the models were baked. `lost`: models whose stored
/// object is deleted before the catalog reads it.
fn bake_made_up(files: &Arc<Files>, models: &[CatalogModel], lost: &[&str], serial: bool) -> (Vec<u8>, Vec<u8>, f64) {
    let dir = tempfile::tempdir().unwrap();
    let mut baker = Baker::new(Store::open(dir.path()).unwrap(), files.clone());
    let source = Arc::new(Picky(models.to_vec()));
    baker.register(AsIs);
    if serial {
        baker.register(SerialStep(source));
    } else {
        baker.register(CatalogStep(source));
    }
    for m in models {
        let digest = baker.product(&ProductKey::new(&m.step, &m.subject));
        if lost.contains(&m.subject.as_str()) {
            let hex = digest.unwrap().hex();
            std::fs::remove_file(dir.path().join("objects").join(&hex[..2]).join(&hex[2..])).unwrap();
        }
    }
    let start = std::time::Instant::now();
    let digest = baker.product(&ProductKey::new(CATALOG_STEP, CATALOG_SUBJECT)).unwrap();
    let seconds = start.elapsed().as_secs_f64();
    (baker.store().get(&digest).unwrap(), std::fs::read(dir.path().join("traces.log")).unwrap(), seconds)
}

#[test]
fn the_parallel_catalog_has_the_serial_ones_bytes_stats_and_inputs() {
    let mut files = HashMap::from([("suffix".to_owned(), b"!".to_vec())]);
    let mut models = Vec::new();
    for k in 0..60usize {
        // Five names over sixty models: most specimens come again, in later models.
        let named = |n: usize| Material { name: format!("m{}", n % 5), double_sided: n.is_multiple_of(4), ..Material::default() };
        let mut made = if k % 7 == 3 { segmented() } else { prop(named(k)) };
        made.materials[0] = named(k);
        // Its own bytes, so its own object in the store.
        made.meshes[0].positions[1][0] = 1.0 + f32::from(u8::try_from(k).unwrap());
        made.materials.push(Material { alpha: AlphaMode::Blend, ..Material::default() });
        made.meshes.push(triangle(1));
        let mut second = Node::new("second");
        second.parent = Some(0);
        second.mesh = Some(u32::try_from(made.meshes.len() - 1).unwrap());
        made.nodes.push(second);
        let bytes = match k {
            // Bytes no `Cooked` has, a model the cook skipped, a product that fails (no file).
            10 => vec![0xff; 9],
            20 | 21 => Cooked::Skipped { reason: format!("animated {k}") }.to_bytes(),
            30 => Vec::new(),
            _ if k % 7 == 3 => crate::cook_rig(&made, &CookSettings::default()).unwrap().to_bytes(),
            _ => crate::cook(&made, &CookSettings::default()).unwrap().to_bytes(),
        };
        let subject = format!("meshes/{k:02}.pcm");
        if k != 30 {
            files.insert(subject.clone(), bytes);
        }
        models.push(CatalogModel { flags: EntityFlags { shadow_caster: true, crossfade: k % 2 == 0 }, ..model("made.up", &subject) });
        if k == 12 {
            models.push(models[12].clone());
        }
    }
    let files = Arc::new(Files(files));
    // Lost after its bake: recorded, then unreadable.
    let lost = ["meshes/41.pcm"];
    let (old, old_log, _) = bake_made_up(&files, &models, &lost, true);
    for threads in [1, 3, 16] {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        let (new, log, _) = pool.install(|| bake_made_up(&files, &models, &lost, false));
        assert_eq!(new, old, "{threads} threads: the catalog's bytes");
        assert_eq!(log, old_log, "{threads} threads: the recorded inputs");
    }
    let catalog = Catalog::decode(&old).unwrap();
    println!("{:?}, {} specimens", catalog.stats, catalog.entries.len());
    assert_eq!((catalog.stats.failed, catalog.stats.skipped, catalog.stats.models), (3, 2, 55));
    assert!(catalog.stats.excluded > 0);
    assert!(catalog.entries.iter().any(|e| e.layout.skinned) && catalog.entries.iter().any(|e| e.uses > 3));
}

/// `cargo test -p sf_model --lib -- --ignored --nocapture catalog_time`
#[test]
#[ignore = "measurement: pipeline.catalog seconds, serial and parallel, on made-up models"]
fn catalog_time() {
    time_catalog(3000, 65);
    time_catalog(600, 257);
}

/// Prints the seconds for `count` models: a bumpy grid of `n` x `n` vertices with its LODs.
fn time_catalog(count: u16, n: u32) {
    let mut mesh = MeshData::default();
    for (y, x) in (0..n).flat_map(|y| (0..n).map(move |x| (y, x))) {
        #[allow(clippy::cast_precision_loss)]
        let (x, y) = (x as f32, y as f32);
        mesh.positions.push([x, (x * 0.7).sin() * (y * 0.9).cos() * 2.0, y]);
    }
    for (y, x) in (0..n - 1).flat_map(|y| (0..n - 1).map(move |x| (y, x))) {
        let a = y * n + x;
        mesh.indices.extend([a, a + n, a + 1, a + 1, a + n, a + n + 1]);
    }
    let made = Model { meshes: vec![mesh], ..prop(Material::default()) };
    let mut cooked = crate::cook(&made, &CookSettings::default()).unwrap();
    let mut files = HashMap::from([("suffix".to_owned(), Vec::new())]);
    let mut models = Vec::new();
    let mut bytes = 0;
    for k in 0..count {
        let Cooked::Static(cooked_model) = &mut cooked else { panic!("static") };
        // Its own object in the store; forty distinct specimens.
        cooked_model.materials[0].name = format!("m{}", k % 40);
        cooked_model.bounds.max[0] = 64.0 + f32::from(k);
        let subject = format!("meshes/{k:04}.pcm");
        let file = cooked.to_bytes();
        bytes += file.len();
        files.insert(subject.clone(), file);
        models.push(model("made.up", &subject));
    }
    let files = Arc::new(Files(files));
    let (new, new_log, new_s) = bake_made_up(&files, &models, &[], false);
    let (old, old_log, old_s) = bake_made_up(&files, &models, &[], true);
    assert!(new == old && new_log == old_log);
    println!(
        "pipeline.catalog, {count} made-up models, {} KB each, files cached, {} threads: serial {old_s:.2} s, now {new_s:.2} s",
        bytes / 1000 / usize::from(count),
        rayon::current_num_threads()
    );
}
