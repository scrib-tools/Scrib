//! `lod.l1` and `lod.near` over shared decoded models against the way before: each node read and decoded its models, and
//! each placement its submeshes.

use std::path::Path;
use std::time::Instant;

use sf_bake::{BakeError, Baker, PlanCx, ProductKey, RunCx, Step, StepStats, Store};
use sf_model::AlphaMode;
use sf_model::steps::{
    CookedModels, Importers, MeshCookStep, MeshRestStep, ModelInfoStep, TangentRule,
};
use sf_world::bake::{DIR_STEP, PAGE_STEP, WorldBake, page_subject, worldspace_subject};
use sf_world::{CellDirectory, IndexPage, IndexParams, RegionId, WorldspaceId};
use std::collections::{BTreeMap, HashMap};

use super::bake::{Files, PostcardImporter, Source};
use super::*;
use crate::bake::{
    FarBake, L1_STEP, NEAR_STEP, NearStep, NodeStep, POLICY_STEP, PolicyProduct, decode_policy,
    node_key,
};
use crate::build::{build_l1_keeping, nodes_of};
use crate::near::build_near_keeping;
use crate::products::{node_subject, parse_node};
use crate::{DefaultFarSource, NearCombine};

/// The step of the way before under the same id; `inner` plans.
struct Before<S>(S);

fn page_of(cx: &mut RunCx<'_>, step: &str, subject: &str) -> Result<(IVec3, IndexPage), BakeError> {
    let (ws, key) = parse_node(1, subject).expect("subject");
    let bytes = cx.product(
        PAGE_STEP,
        &page_subject(&ws, Partition::page_of(key.index())),
    )?;
    Ok((
        key.index(),
        IndexPage::from_bytes(&bytes)
            .map_err(|e| BakeError::step(&ProductKey::new(step, subject), e))?,
    ))
}

fn cooked(cx: &mut RunCx<'_>, step: &str, model: &str) -> Result<Cooked, BakeError> {
    Cooked::from_bytes(&cx.product(step, model)?)
        .map_err(|e| BakeError::step(&ProductKey::new(step, model), e))
}

impl Step for Before<NodeStep> {
    fn id(&self) -> &'static str {
        L1_STEP
    }
    fn version(&self) -> u32 {
        self.0.version()
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        self.0.plan(subject, cx)
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let (cell, page) = page_of(cx, L1_STEP, subject)?;
        let placements = page
            .cell(cell)
            .map(|c| c.placements.clone())
            .unwrap_or_default();
        let mut models: BTreeMap<VfsPath, FarModel> = BTreeMap::new();
        for p in placements
            .iter()
            .filter(|p| crate::far_eligible(&p.placement))
        {
            let Some(path) = &p.placement.model else {
                continue;
            };
            if models.contains_key(path) {
                continue;
            }
            let Ok(bytes) = cx.product(POLICY_STEP, path.as_str()) else {
                continue;
            };
            let PolicyProduct {
                policy,
                summary,
                albedo,
            } = decode_policy(&bytes).expect("decodes");
            let mut model = None;
            if policy == FarPolicy::Merge {
                model = match cooked(cx, MeshCookStep::ID, path.as_str())? {
                    Cooked::Static(m) => Some(Arc::new(m)),
                    _ => match cooked(cx, MeshRestStep::ID, path.as_str())? {
                        Cooked::Static(m) => Some(Arc::new(m)),
                        _ => None,
                    },
                };
            }
            models.insert(
                path.clone(),
                FarModel {
                    policy,
                    summary,
                    cooked: model,
                    albedo,
                },
            );
        }
        let settings = FarBakeSettings::default();
        let blob = build_l1_keeping(
            0,
            page.partition,
            cell,
            &placements,
            &|m| models.get(m).cloned(),
            &DefaultFarSource,
            &settings,
        );
        Ok(blob.expect("builds").to_bytes())
    }
}

impl Step for Before<NearStep> {
    fn id(&self) -> &'static str {
        NEAR_STEP
    }
    fn version(&self) -> u32 {
        self.0.version()
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        self.0.plan(subject, cx)
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let (cell, page) = page_of(cx, NEAR_STEP, subject)?;
        let placements = page
            .cell(cell)
            .map(|c| c.placements.clone())
            .unwrap_or_default();
        let mut models: BTreeMap<VfsPath, Option<Arc<CookedModel>>> = BTreeMap::new();
        for p in placements
            .iter()
            .filter(|p| p.placement.class == PlacementClass::Static)
        {
            let Some(path) = &p.placement.model else {
                continue;
            };
            if models.contains_key(path) {
                continue;
            }
            let model = match cooked(cx, MeshCookStep::ID, path.as_str())? {
                Cooked::Static(m) => Some(Arc::new(m)),
                _ => None,
            };
            models.insert(path.clone(), model);
        }
        let near = build_near_keeping(
            0,
            page.partition,
            cell,
            &placements,
            &|m| models.get(m).cloned().flatten(),
            &|_| false,
        );
        Ok(near
            .expect("builds")
            .unwrap_or(NearCombine {
                center: [0.0; 3],
                buckets: Vec::new(),
            })
            .to_bytes())
    }
}

/// A lumpy ball of `rings` rings, on `material`.
fn lump(rng: &mut Rng, rings: u16, radius: f32, material: u32) -> MeshData {
    let mut mesh = MeshData {
        material,
        ..MeshData::default()
    };
    let segs = rings * 2;
    for i in 0..=rings {
        for j in 0..=segs {
            let (u, v) = (
                f32::from(j) / f32::from(segs),
                f32::from(i) / f32::from(rings),
            );
            let (t, p) = (v * std::f32::consts::PI, u * std::f32::consts::TAU);
            let normal = Vec3::new(t.sin() * p.cos(), t.cos(), t.sin() * p.sin());
            #[allow(clippy::cast_possible_truncation)]
            let bump = 1.0 + 0.1 * rng.next() as f32;
            mesh.positions
                .push((normal * radius * bump + Vec3::Y * radius).to_array());
            mesh.normals
                .get_or_insert_with(Vec::new)
                .push(normal.to_array());
            mesh.uvs.get_or_insert_with(Vec::new).push([u, v]);
            mesh.colors
                .get_or_insert_with(Vec::new)
                .push([u, v, 0.4, 1.0]);
        }
    }
    let (rings, segs) = (u32::from(rings), u32::from(segs));
    for i in 0..rings {
        for j in 0..segs {
            let (a, b) = (i * (segs + 1) + j, (i + 1) * (segs + 1) + j);
            mesh.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    mesh
}

/// A model of opaque, masked, or blended parts; every seventh is animated (its far field is its rest pose).
fn made(rng: &mut Rng, k: usize, rings: u16) -> Model {
    let alpha = [
        AlphaMode::Opaque,
        AlphaMode::Opaque,
        if k.is_multiple_of(5) {
            AlphaMode::Blend
        } else {
            AlphaMode::Mask(0.5)
        },
    ];
    let r = if k.is_multiple_of(3) { 6.0 } else { 1.5 };
    let nodes = (0..3)
        .map(|i| Node {
            mesh: Some(i),
            animated: k % 7 == 6,
            ..Node::new("part")
        })
        .collect();
    let materials = alpha.map(|alpha| Material {
        alpha,
        emissive: [0.2, 0.1, 0.0],
        ..Material::default()
    });
    Model {
        nodes,
        meshes: (0..3)
            .map(|m| lump(rng, (rings >> m).max(3), r, m))
            .collect(),
        materials: materials.into(),
    }
}

struct World {
    files: HashMap<String, Vec<u8>>,
    models: usize,
    cells: u32,
    per_cell: u32,
}

impl World {
    fn new(models: usize, cells: u32, per_cell: u32, rings: &[u16]) -> Self {
        let mut rng = Rng(5);
        let files = (0..models)
            .map(|k| {
                (
                    format!("m{k}.mdl"),
                    postcard::to_stdvec(&made(&mut rng, k, rings[k % rings.len()]))
                        .expect("serializes"),
                )
            })
            .collect();
        Self {
            files,
            models,
            cells,
            per_cell,
        }
    }

    fn placements(&self) -> Source {
        let mut rng = Rng(17);
        let mut out = Vec::new();
        for cell in 0..self.cells * self.cells {
            for i in 0..self.per_cell {
                let at = |c: u32, r: &mut Rng| (f64::from(c) + r.next()) * 128.0;
                let pos = DVec3::new(
                    at(cell % self.cells, &mut rng),
                    0.0,
                    at(cell / self.cells, &mut rng),
                );
                // A cell uses a window of the models, its neighbours mostly the same one.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let model = (cell as usize * 3 + (rng.next() * 40.0) as usize) % self.models;
                let mut p = placement(i, pos, PlacementClass::Static).placement;
                p.id = PlacementId::from_key("t", &(cell * self.per_cell + i).to_le_bytes());
                p.model = Some(VfsPath::new(&format!("m{model}.mdl")).expect("path"));
                p.transform.scale = Vec3::splat(if i % 4 == 0 { -1.5 } else { 1.0 });
                out.push(p);
            }
        }
        Source(BTreeMap::from([(RegionId::from_key("0"), out)]))
    }

    /// The nodes' products and the counters, `before` or now, on one thread or all.
    fn bake(&self, dir: &Path, before: bool, threads: usize) -> Baked {
        let mut baker = Baker::new(
            Store::open(dir).expect("store"),
            Arc::new(Files(self.files.clone())),
        );
        let importers = Importers::new().with(Arc::new(PostcardImporter));
        let tangents = Some(TangentRule {
            version: 0,
            wants: Arc::new(|_, _| Ok(true)),
        });
        let settings = CookSettings::default();
        baker.register(ModelInfoStep {
            importers: importers.clone(),
        });
        baker.register(MeshCookStep {
            importers: importers.clone(),
            settings,
            tangents: tangents.clone(),
        });
        baker.register(MeshRestStep {
            importers,
            settings,
            tangents,
        });
        WorldBake::new(Arc::new(self.placements()), IndexParams::default()).register(&mut baker);
        let far = FarBake::new(Arc::new(DefaultFarSource), FarBakeSettings::default());
        far.register(&mut baker);
        if before {
            baker
                .register(Before(NodeStep {
                    far: far.clone(),
                    level: 1,
                }))
                .register(Before(NearStep(far)));
        }
        let ws = WorldspaceId::new("t/ext");
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("pool");
        pool.install(|| {
            let all = |keys: &[ProductKey]| {
                let started = Instant::now();
                let failures: Vec<String> = baker
                    .bake(keys)
                    .failures()
                    .map(|(k, e)| format!("{k}: {e}"))
                    .collect();
                assert!(failures.is_empty(), "{failures:?}");
                started.elapsed().as_secs_f64()
            };
            WorldBake::bake_worldspaces(&baker, std::slice::from_ref(&ws));
            let model = |step: &str| {
                (0..self.models)
                    .map(|k| ProductKey::new(step, format!("m{k}.mdl")))
                    .collect::<Vec<_>>()
            };
            all(&model(MeshCookStep::ID));
            all(&model(POLICY_STEP));
            baker.drop_shared();
            let dir = baker
                .product(&ProductKey::new(DIR_STEP, worldspace_subject(&ws)))
                .expect("dir");
            let dir = CellDirectory::from_bytes(&baker.store().get(&dir).expect("bytes"))
                .expect("decodes");
            let cells: Vec<IVec3> = dir.cells.iter().map(|c| c.cell).collect();
            let l1: Vec<ProductKey> = nodes_of(1, &cells)
                .into_iter()
                .map(|k| node_key(&ws, k))
                .collect();
            let near: Vec<ProductKey> = nodes_of(1, &cells)
                .into_iter()
                .map(|k| ProductKey::new(NEAR_STEP, node_subject(&ws, k)))
                .collect();
            let seconds = [all(&l1), all(&near)];
            let products = l1.iter().chain(&near).map(|k| {
                (
                    k.clone(),
                    baker
                        .store()
                        .get(&baker.product(k).expect("baked"))
                        .expect("bytes"),
                )
            });
            let models = baker.shared::<CookedModels>();
            println!(
                "  shared models: {:?}, {} bytes held",
                models.stats(),
                models.bytes()
            );
            let steps = baker.step_stats();
            Baked {
                products: products.collect(),
                l1: steps[L1_STEP],
                near: steps[NEAR_STEP],
                seconds,
                decoded: models.stats().decoded,
            }
        })
    }
}

struct Baked {
    products: BTreeMap<ProductKey, Vec<u8>>,
    l1: StepStats,
    near: StepStats,
    seconds: [f64; 2],
    decoded: u64,
}

impl Baked {
    fn built_hits(&self) -> [(u32, u32); 2] {
        [self.l1, self.near].map(|s| (s.built, s.hits))
    }
}

#[test]
fn shared_models_give_the_bytes_and_the_rebuilds_of_the_way_before() {
    let mut world = World::new(20, 3, 25, &[12, 6]);
    let (old_dir, new_dir, fresh) = (
        tempfile::tempdir().expect("tmp"),
        tempfile::tempdir().expect("tmp"),
        tempfile::tempdir().expect("tmp"),
    );
    let old = world.bake(old_dir.path(), true, 1);
    let new = world.bake(new_dir.path(), false, 1);
    assert!(old.products == new.products, "the same bytes");
    assert_eq!(
        (old.built_hits(), new.built_hits()),
        ([(9, 0); 2], [(9, 0); 2])
    );
    // 18 static cooks, 2 rest poses, and one product for both skipped cooks (they give the same reason).
    assert_eq!(
        (old.decoded, new.decoded),
        (0, 21),
        "each cook decoded once for both steps"
    );
    let of = |step: &str| {
        new.products
            .iter()
            .filter(|(k, _)| k.step == step)
            .map(|(_, b)| b.clone())
            .collect::<Vec<_>>()
    };
    let levels = |b: &Vec<u8>| {
        NearCombine::from_bytes(b)
            .expect("decodes")
            .buckets
            .iter()
            .any(|b| b.model.lods.len() > 1)
    };
    let proxies = |b: &Vec<u8>| {
        NodeBlob::from_bytes(b)
            .expect("decodes")
            .mesh
            .is_some_and(|m| m.materials.len() > 1)
    };
    assert!(
        of(NEAR_STEP).iter().any(levels),
        "precombines with more than one level"
    );
    assert!(
        of(L1_STEP).iter().any(proxies),
        "opaque and blended proxies"
    );

    // What the way before left in the store is still good, and one changed model makes again the same nodes either way.
    assert_eq!(
        world.bake(old_dir.path(), false, 1).built_hits(),
        [(0, 9); 2]
    );
    // (Its colours only: other bounds would change the page of the index, which every node here reads.)
    let mut m3: Model = postcard::from_bytes(&world.files["m3.mdl"]).expect("decodes");
    m3.meshes[0].colors = Some(vec![[0.1, 0.9, 0.2, 1.0]; m3.meshes[0].positions.len()]);
    world.files.insert(
        "m3.mdl".into(),
        postcard::to_stdvec(&m3).expect("serializes"),
    );
    let old = world.bake(old_dir.path(), true, 1);
    let new = world.bake(new_dir.path(), false, 1);
    assert_eq!(old.built_hits(), new.built_hits());
    assert!(new.l1.built > 0 && new.l1.hits > 0, "{:?}", new.l1);
    assert!(
        new.products == world.bake(fresh.path(), false, 4).products && old.products == new.products,
        "a stale copy nowhere"
    );
}

#[test]
#[ignore = "measurement: seconds of lod.l1 and lod.near with models decoded per node and submeshes per placement, and shared"]
fn how_long_the_nodes_take() {
    let world = World::new(300, 10, 150, &[24, 14, 34, 10]);
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    for before in [true, false] {
        let dir = tempfile::tempdir().expect("tmp");
        let b = world.bake(dir.path(), before, threads);
        let run = [b.l1, b.near].map(|s| s.run_time.as_secs_f64());
        println!(
            "before {before}: wall l1 {:.2} s, near {:.2} s; summed l1 {:.2} s, near {:.2} s",
            b.seconds[0], b.seconds[1], run[0], run[1]
        );
    }
}
