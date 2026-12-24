//! `lod.policy` over `lod.texture`: the bytes of the way before (each model decoded each of its textures whole), what
//! an edited or added texture makes again, and nothing made twice.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use glam::{DVec3, Quat, Vec3, Vec4};
use sf_bake::{BakeError, Baker, Digest, PlanCx, ProductKey, RunCx, Step, StepStats, Store};
use sf_coords::{WorldPos, WorldTransform};
use sf_model::steps::{Importers, MeshCookStep, MeshRestStep, ModelInfoStep};
use sf_model::{AlphaMode, CookSettings, Material, Model, Node};
use sf_vfs::VfsPath;
use sf_world::bake::WorldBake;
use sf_world::{IndexParams, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, RegionId, WorldspaceId};

use super::Rng;
use super::bake::{Files, PostcardImporter, Source, box_mesh};
use crate::bake::{FarBake, POLICY_STEP, PolicyProduct, PolicyStep, TEXTURE_STEP, cooked};
use crate::{FarBakeSettings, FarPolicy, FarSource, ModelSummary, TextureDecoder, TextureImage, default_policy};

/// The policy step as it was: every texture of every model decoded, its mean taken here.
struct OldPolicyStep(Arc<FarBake>);

fn old_linear(c: u8) -> f32 {
    let s = f32::from(c) / 255.0;
    if s <= 0.040_45 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn old_average(img: &TextureImage, cutoff: Option<f32>) -> Vec4 {
    let (mut sum, mut weight, mut seen) = ([0f64; 3], 0f64, 0u64);
    let step = (img.rgba.len() / 4 / 65_536).max(1);
    for px in img.rgba.as_chunks::<4>().0.iter().step_by(step) {
        seen += 1;
        let a = match cutoff {
            Some(cutoff) if f32::from(px[3]) / 255.0 < cutoff => continue,
            Some(_) => 1.0,
            None if px[3] == 0 => continue,
            None => f64::from(px[3]) / 255.0,
        };
        for c in 0..3 {
            sum[c] += f64::from(old_linear(px[c])) * a;
        }
        weight += a;
    }
    if weight <= 0.0 {
        return Vec4::new(0.5, 0.5, 0.5, 0.0);
    }
    let avg = |s: f64| (s / weight) as f32;
    Vec4::new(avg(sum[0]), avg(sum[1]), avg(sum[2]), (weight / seen.max(1) as f64) as f32)
}

impl Step for OldPolicyStep {
    fn id(&self) -> &'static str {
        POLICY_STEP
    }
    fn version(&self) -> u32 {
        PolicyStep(self.0.clone()).version()
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        PolicyStep(self.0.clone()).plan(subject, cx)
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let product = match cooked(cx, subject)? {
            Some(model) => {
                let summary = ModelSummary::of(&model);
                let policy = crate::DefaultFarSource.policy(subject, &summary).unwrap_or_else(|| default_policy(&summary));
                let textures = self.0.material_textures(cx, &model)?;
                let albedo = model
                    .materials
                    .iter()
                    .zip(&textures)
                    .map(|(m, t)| {
                        let tex = t.as_ref().map_or(Vec4::ONE, |t| match m.alpha {
                            AlphaMode::Blend => old_average(t, None),
                            AlphaMode::Mask(c) => old_average(t, Some(c.max(0.01))),
                            AlphaMode::Opaque => old_average(t, Some(0.01)),
                        });
                        (Vec4::from_array(m.base_color) * Vec4::new(tex.x, tex.y, tex.z, 1.0)).truncate().extend(tex.w).to_array()
                    })
                    .collect();
                PolicyProduct { policy, summary, albedo }
            }
            None => PolicyProduct { policy: FarPolicy::Drop, summary: ModelSummary::default(), albedo: Vec::new() },
        };
        postcard::to_stdvec(&product).map_err(|e| BakeError::Other(e.to_string()))
    }
}

/// `[edge / 16, rgba…]`; `better/<path>` stands in for `<path>`.
struct Squares;

impl TextureDecoder for Squares {
    fn version(&self) -> u32 {
        1
    }
    fn candidates(&self, path: &str) -> Vec<String> {
        vec![format!("better/{path}"), path.to_owned()]
    }
    fn decode(&self, _: &str, bytes: &[u8]) -> Option<TextureImage> {
        let (&edge, rgba) = bytes.split_first()?;
        let edge = u32::from(edge) * 16;
        (rgba.len() == (edge * edge * 4) as usize).then(|| TextureImage { width: edge, height: edge, rgba: rgba.to_vec() })
    }
}

fn square(rng: &mut Rng, edge: u8) -> Vec<u8> {
    let texels = (usize::from(edge) * 16).pow(2);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    std::iter::once(edge).chain((0..texels * 4).map(|_| (rng.next() * 256.0) as u8)).collect()
}

const TEXTURES: [&str; 6] = ["bark", "leaf", "wall", "glass", "gone", "torn"];

fn texture_of(model: usize, material: usize) -> &'static str {
    TEXTURES[(model + material * (1 + model % 3)) % TEXTURES.len()]
}

/// 24 models of four materials over six shared textures (one missing, one broken), every third with a moving part.
fn models() -> BTreeMap<String, Model> {
    let alphas = [AlphaMode::Opaque, AlphaMode::Mask(0.5), AlphaMode::Mask(0.5 + 1e-4), AlphaMode::Blend, AlphaMode::Mask(0.2), AlphaMode::Mask(1.5)];
    (0..24)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let size = 1.0 + i as f32 * 0.3;
            let mut model = Model::default();
            for (m, y) in (0..4).zip([0.0, 1.0, 2.0, 3.0]) {
                let mut mesh = box_mesh(Vec3::new(0.0, y, 0.0), Vec3::new(size, y + 0.8, size), [1.0; 4]);
                mesh.material = m;
                let mut node = Node::new(format!("part{m}"));
                node.mesh = Some(m);
                node.animated = i % 3 == 0;
                model.nodes.push(node);
                model.meshes.push(mesh);
                model.materials.push(Material {
                    alpha: alphas[(i / 2 + m as usize) % alphas.len()],
                    base_color: [0.9, 0.8, 0.7, 1.0],
                    base_color_texture: (m < 3).then(|| texture_of(i, m as usize).to_owned()),
                    ..Material::default()
                });
            }
            (format!("m{i}.mdl"), model)
        })
        .collect()
}

fn files() -> HashMap<String, Vec<u8>> {
    let mut rng = Rng(5);
    let mut files: HashMap<String, Vec<u8>> =
        models().into_iter().map(|(k, m)| (k, postcard::to_stdvec(&m).expect("serializes"))).collect();
    // 512 texels an edge: a mean looks at every fourth.
    for (name, edge) in [("bark", 1), ("leaf", 8), ("wall", 32), ("glass", 4)] {
        files.insert(name.into(), square(&mut rng, edge));
    }
    files.insert("torn".into(), vec![9; 40]);
    files
}

fn baker(dir: &Path, files: &HashMap<String, Vec<u8>>, old: bool) -> (Baker, Arc<FarBake>) {
    let mut baker = Baker::new(Store::open(dir).expect("store"), Arc::new(Files(files.clone())));
    let importers = Importers::new().with(Arc::new(PostcardImporter));
    baker.register(ModelInfoStep { importers: importers.clone() });
    baker.register(MeshCookStep { importers: importers.clone(), settings: CookSettings::default(), tangents: None });
    baker.register(MeshRestStep { importers, settings: CookSettings::default(), tangents: None });
    let far = FarBake::with_textures(Arc::new(crate::DefaultFarSource), FarBakeSettings::default(), Arc::new(Squares));
    far.register(&mut baker);
    if old {
        baker.register(OldPolicyStep(far.clone()));
    }
    (baker, far)
}

type Bytes = BTreeMap<ProductKey, Vec<u8>>;

/// Every model's policy bytes, and the counters (one thread: a product two threads make at once counts twice).
fn policies(dir: &Path, files: &HashMap<String, Vec<u8>>, old: bool) -> (Bytes, BTreeMap<&'static str, StepStats>) {
    let (baker, _) = baker(dir, files, old);
    let keys: Vec<ProductKey> = models().into_keys().map(|m| ProductKey::new(POLICY_STEP, m)).collect();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().expect("pool");
    let report = pool.install(|| baker.bake(&keys));
    let bytes = |d: Result<Digest, _>| baker.store().get(&d.expect("bakes")).expect("bytes");
    (report.products.into_iter().map(|(k, d)| (k, bytes(d))).collect(), report.steps)
}

/// The models with a part textured `texture`.
fn users(texture: &str) -> BTreeSet<String> {
    (0..24).filter(|&i| (0..3).any(|m| texture_of(i, m) == texture)).map(|i| format!("m{i}.mdl")).collect()
}

#[test]
fn policies_are_the_bytes_of_the_way_before() {
    let (a, b) = (tempfile::tempdir().expect("tmp"), tempfile::tempdir().expect("tmp"));
    let files = files();
    let (old, _) = policies(a.path(), &files, true);
    let (new, steps) = policies(b.path(), &files, false);
    assert_eq!(old, new);
    assert!(steps[TEXTURE_STEP].built > 6, "several kinds of mean: {steps:?}");

    // A store of the way before: its traces name the texture files themselves and still hold, so nothing runs ...
    let (again, steps) = policies(a.path(), &files, false);
    assert_eq!((again, steps[POLICY_STEP].built, steps.contains_key(TEXTURE_STEP)), (old, 0, false));
    // ... until a texture changes: its users run once and read the averages from then on.
    let mut edited = files.clone();
    edited.insert("leaf".into(), square(&mut Rng(77), 8));
    let (stale, steps) = policies(a.path(), &edited, false);
    let (fresh, _) = policies(b.path(), &edited, false);
    assert_eq!(stale, fresh);
    assert_eq!(steps[POLICY_STEP].built as usize, users("leaf").len());
    assert_eq!(policies(a.path(), &edited, false).1[POLICY_STEP].built, 0);
}

#[test]
fn a_texture_makes_again_only_what_used_it() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut files = files();
    let (first, _) = policies(dir.path(), &files, false);
    let mut change = |name: &str, bytes: Vec<u8>, before: &Bytes| {
        files.insert(name.into(), bytes);
        let (now, steps) = policies(dir.path(), &files, false);
        let changed: BTreeSet<String> = now.iter().filter(|(k, b)| before[*k] != **b).map(|(k, _)| k.subject.clone()).collect();
        let fresh = tempfile::tempdir().expect("tmp");
        assert_eq!(now, policies(fresh.path(), &files, true).0, "after {name}");
        (now, changed, steps[POLICY_STEP].built as usize, steps[TEXTURE_STEP].built)
    };
    let mut rng = Rng(99);
    let (now, changed, policies, textures) = change("wall", square(&mut rng, 32), &first);
    assert!(changed.is_subset(&users("wall")) && !changed.is_empty() && policies >= changed.len() && policies <= users("wall").len());
    assert!((1..=5).contains(&textures), "its own means only: {textures}");
    // A file that was missing, under its first name, then one that goes before another.
    let (now, changed, ..) = change("better/gone", square(&mut rng, 2), &now);
    assert!(!changed.is_empty() && changed.is_subset(&users("gone")));
    let (now, changed, ..) = change("better/bark", square(&mut rng, 2), &now);
    assert!(!changed.is_empty() && changed.is_subset(&users("bark")));
    // The same picture under the first name: looked at again, no policy runs.
    let glass = self::files()["glass"].clone();
    let (_, changed, policies, textures) = change("better/glass", glass, &now);
    assert_eq!((changed.len(), policies), (0, 0));
    assert!(textures > 0);
}

#[test]
fn a_world_makes_no_average_or_policy_twice() {
    let mut rng = Rng(3);
    let mut regions: BTreeMap<RegionId, Vec<Placement>> = BTreeMap::new();
    for i in 0..1500u32 {
        let model = format!("m{}.mdl", i % 24);
        regions.entry(RegionId(u64::from(i % 5))).or_default().push(Placement {
            id: PlacementId::from_key("t", &i.to_le_bytes()),
            base: RecordRef::new("t.obj", model.as_str()),
            model: Some(VfsPath::new(&model).expect("path")),
            transform: WorldTransform {
                pos: WorldPos::from_f64(DVec3::new(rng.next() * 3000.0, 0.0, rng.next() * 3000.0)),
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
            class: PlacementClass::Static,
            flags: PlacementFlags::empty(),
        });
    }
    let dir = tempfile::tempdir().expect("tmp");
    let (mut baker, far) = baker(dir.path(), &files(), false);
    WorldBake::new(Arc::new(Source(regions)), IndexParams::default()).register(&mut baker);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(8).build().expect("pool");
    let report = pool.install(|| far.bake_worldspaces(&baker, &[WorldspaceId::new("t/ext")]));
    assert_eq!(report.failures().count(), 0);
    let steps = report.steps;
    assert!(steps["lod.l1"].built > 20, "{steps:?}");
    assert_eq!((steps[POLICY_STEP].built, steps[POLICY_STEP].duplicates), (24, 0));
    assert_eq!((steps[TEXTURE_STEP].duplicates, steps[TEXTURE_STEP].hits), (0, 0));
}
