//! What the far field's texture averages cost on made-up content: `lod.policy` as it was (each model decodes each of
//! its textures whole) against `lod.texture` with and without the averages baked ahead of the nodes.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use glam::{DVec3, Quat, Vec3};
use mw_bake::far::MwTextures;
use sf_bake::{BakeError, Baker, Digest, Input, Inputs, PlanCx, ProductKey, RunCx, Step, Store};
use sf_coords::{WorldPos, WorldTransform};
use sf_lod::bake::{FarBake, L1_STEP, POLICY_STEP, PolicyProduct, TEXTURE_STEP};
use sf_lod::{FarBakeSettings, FarPolicy, FarSource, ModelSummary, TextureDecoder};
use sf_model::steps::{Importers, MeshCookStep, MeshRestStep, ModelInfoStep};
use sf_model::{CookSettings, Cooked, ImportError, Material, MeshData, Model, ModelImporter, Node};
use sf_texture::{BlockFormat, write_ktx2};
use sf_vfs::VfsPath;
use sf_world::bake::WorldBake;
use sf_world::{Fingerprint, IndexParams, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, RegionId, WorldSource, WorldspaceId};

const MODELS: usize = 200;
const TEXTURES: usize = 40;
const EDGE: u32 = 2048;

struct Files(HashMap<String, Vec<u8>>);

impl Inputs for Files {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        // The host remembers hashes; here the length and the name do.
        Ok(self.0.get(path).map(|b| Digest::of(format!("{path} {}", b.len()).as_bytes())))
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        self.0.get(path).cloned().ok_or_else(|| BakeError::MissingInput(Input::File(path.into())))
    }
    fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
}

struct PostcardImporter;

impl ModelImporter for PostcardImporter {
    fn extensions(&self) -> &[&str] {
        &["mdl"]
    }
    fn version(&self) -> u32 {
        1
    }
    fn import(&self, path: &str, bytes: &[u8]) -> Result<Model, ImportError> {
        postcard::from_bytes(bytes).map_err(|e| ImportError { path: path.into(), message: e.to_string() })
    }
}

struct World(Vec<Placement>);

impl WorldSource for World {
    fn regions(&self, _: &WorldspaceId, out: &mut dyn FnMut(RegionId, Fingerprint)) {
        out(RegionId(1), Fingerprint::of(b"1"));
    }
    fn placements(&self, _: &WorldspaceId, _: RegionId, out: &mut dyn FnMut(Placement)) {
        self.0.iter().cloned().for_each(out);
    }
}

/// Every model merges: the costs here are the textures'.
struct AllMerge;

impl FarSource for AllMerge {
    fn fingerprint(&self) -> [u8; 32] {
        [1; 32]
    }
    fn policy(&self, _: &str, _: &ModelSummary) -> Option<FarPolicy> {
        Some(FarPolicy::Merge)
    }
}

/// `lod.policy` as it was, for opaque models.
struct OldPolicy;

impl Step for OldPolicy {
    fn id(&self) -> &'static str {
        POLICY_STEP
    }
    fn version(&self) -> u32 {
        4
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        cx.product(MeshCookStep::ID, subject);
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let bytes = cx.product(MeshCookStep::ID, subject)?;
        let Ok(Cooked::Static(model)) = Cooked::from_bytes(&bytes) else { panic!("{subject} is static") };
        let mut albedo = Vec::new();
        for path in model.materials.iter().filter_map(|m| m.base_color_texture.as_deref()) {
            for candidate in MwTextures.candidates(path) {
                if cx.file_exists(&candidate)? {
                    let image = MwTextures.decode(&candidate, &cx.read_file(&candidate)?).expect("decodes");
                    albedo.push(image.mean_texels().average(0.01).to_array());
                    break;
                }
            }
        }
        let product = PolicyProduct { policy: FarPolicy::Merge, summary: ModelSummary::of(&model), albedo };
        postcard::to_stdvec(&product).map_err(|e| BakeError::Other(e.to_string()))
    }
}

#[allow(clippy::cast_precision_loss)]
fn files() -> HashMap<String, Vec<u8>> {
    let mut files = HashMap::new();
    let mut state = 7u32;
    for t in 0..TEXTURES {
        let format = if t % 2 == 0 { BlockFormat::Bc7Srgb } else { BlockFormat::Bc1Srgb };
        let blocks: Vec<u8> = (0..sf_texture::level_len(format, EDGE, EDGE))
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                state.to_be_bytes()[0]
            })
            .collect();
        files.insert(format!("textures/t{t}.dds"), write_ktx2(format, EDGE, EDGE, &[&blocks]));
    }
    for m in 0..MODELS {
        let mut model = Model::default();
        for part in 0..3u32 {
            let y = part as f32;
            let mesh = MeshData {
                positions: vec![[0.0, y, 0.0], [4.0, y, 0.0], [0.0, y + 1.0, 4.0 + m as f32 * 0.01]],
                normals: Some(vec![[0.0, 1.0, 0.0]; 3]),
                indices: vec![0, 1, 2],
                material: part,
                ..MeshData::default()
            };
            let mut node = Node::new("part");
            node.mesh = Some(part);
            model.nodes.push(node);
            model.meshes.push(mesh);
            let texture = format!("t{}.dds", (m * 7 + part as usize * 11) % TEXTURES);
            model.materials.push(Material { base_color_texture: Some(texture), ..Material::default() });
        }
        files.insert(format!("m{m}.mdl"), postcard::to_stdvec(&model).expect("serializes"));
    }
    files
}

fn world() -> World {
    let mut state = 3u32;
    let mut next = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(state >> 8) / f64::from(1 << 24) * 2500.0
    };
    let placement = |i: usize| {
        let model = format!("m{}.mdl", i % MODELS);
        Placement {
            id: PlacementId::from_key("t", &i.to_le_bytes()),
            base: RecordRef::new("t.obj", model.as_str()),
            model: Some(VfsPath::new(&model).expect("path")),
            transform: WorldTransform { pos: WorldPos::from_f64(DVec3::new(next(), 0.0, next())), rotation: Quat::IDENTITY, scale: Vec3::ONE },
            class: PlacementClass::Static,
            flags: PlacementFlags::empty(),
        }
    };
    World((0..6000).map(placement).collect())
}

#[test]
#[ignore = "measurement: seconds of the far field's texture averages, the way before and now"]
fn texture_averages_old_and_new() {
    let files = files();
    let world = Arc::new(world());
    let ws = [WorldspaceId::new("t/ext")];
    println!("made-up content: {MODELS} models of 3 materials over {TEXTURES} textures of {EDGE}² (BC7, BC1), {} threads", rayon::current_num_threads());
    for arm in ["each model decodes (before)", "averages on demand", "averages first (now)"] {
        let dir = tempfile::tempdir().expect("tmp");
        let mut baker = Baker::new(Store::open(dir.path()).expect("store"), Arc::new(Files(files.clone())));
        let importers = Importers::new().with(Arc::new(PostcardImporter));
        baker.register(ModelInfoStep { importers: importers.clone() });
        baker.register(MeshCookStep { importers: importers.clone(), settings: CookSettings::default(), tangents: None });
        baker.register(MeshRestStep { importers, settings: CookSettings::default(), tangents: None });
        WorldBake::new(world.clone(), IndexParams::default()).register(&mut baker);
        let far = FarBake::with_textures(Arc::new(AllMerge), FarBakeSettings::default(), Arc::new(MwTextures));
        far.register(&mut baker);
        if arm.contains("before") {
            baker.register(OldPolicy);
        }
        assert_eq!(baker.bake(&(0..MODELS).map(|m| ProductKey::new(MeshCookStep::ID, format!("m{m}.mdl"))).collect::<Vec<_>>()).failures().count(), 0);
        assert_eq!(WorldBake::bake_worldspaces(&baker, &ws).failures().count(), 0);
        let started = Instant::now();
        if arm.contains("first") {
            assert_eq!(far.bake_worldspaces(&baker, &ws).failures().count(), 0);
        } else {
            let dir = baker.store().get(&baker.product(&ProductKey::new("world.dir", "t/ext")).expect("dir")).expect("bytes");
            let cells = sf_world::CellDirectory::from_bytes(&dir).expect("decodes").cells;
            let nodes: Vec<ProductKey> = cells
                .iter()
                .map(|c| ProductKey::new(L1_STEP, format!("t/ext/{},{},{}", c.cell.x, c.cell.y, c.cell.z)))
                .collect();
            assert_eq!(baker.bake(&nodes).failures().count(), 0);
        }
        let wall = started.elapsed().as_secs_f64();
        let steps = baker.step_stats();
        let line = |step: &str| {
            steps.get(step).map_or(String::new(), |s| {
                format!("; {step} {:.1} s summed, {} made, {} twice", s.run_time.as_secs_f64(), s.built, s.duplicates)
            })
        };
        println!("{arm}: {wall:.1} s{}{}", line(POLICY_STEP), line(TEXTURE_STEP));
    }
}
