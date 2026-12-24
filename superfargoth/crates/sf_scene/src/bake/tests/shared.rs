//! `scene.cells` and `texture.demand` over shared decoded models against the way before: each cell read and decoded its own.

use std::collections::HashMap;
use std::sync::Mutex;

use glam::DVec3;
use sf_bake::StepStats;
use sf_model::steps::CookedModels;
use sf_model::uv_density::{MeshUvDensityStep, UvDensity};

use super::*;
use crate::demand::DEMAND_STEP;
use crate::demand::bake::{
    BaseTextures, DemandBake, DemandStep, build_cell_demand, model_demand, wants_demand,
};
use crate::demand::tests::bake::{Files, TempStore, baker, placement as placed, ws};

/// The step of the way before under the same id; `inner` plans.
struct Before<S>(S);

/// The cell's placements that `wants` takes and each one's model, read and decoded for this cell.
fn cell(
    cx: &mut RunCx<'_>,
    subject: &str,
    wants: fn(&Placement) -> bool,
) -> (IVec3, Vec<Placement>, BTreeMap<String, Cooked>) {
    let (ws, cell) = parse_cell_subject(subject).unwrap();
    let page = IndexPage::from_bytes(
        &cx.product(PAGE_STEP, &page_subject(&ws, Partition::page_of(cell)))
            .unwrap(),
    )
    .unwrap();
    let placements: Vec<Placement> = page
        .cell(cell)
        .unwrap()
        .placements
        .iter()
        .map(|p| p.placement.clone())
        .filter(wants)
        .collect();
    let mut models = BTreeMap::new();
    for path in placements.iter().filter_map(|p| p.model.as_ref()) {
        let model =
            || Cooked::from_bytes(&cx.product(MeshCookStep::ID, path.as_str()).unwrap()).unwrap();
        models.entry(path.as_str().to_owned()).or_insert_with(model);
    }
    (page.partition.cell_origin(cell).cell, placements, models)
}

impl Step for Before<CellsStep> {
    fn id(&self) -> &'static str {
        CELLS_STEP
    }
    fn version(&self) -> u32 {
        self.0.version()
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        self.0.plan(subject, cx)
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let (origin, placements, cooked) = cell(cx, subject, |_| true);
        let with_parts: BTreeMap<&str, (&CookedModel, Vec<Option<Sphere>>)> = cooked
            .iter()
            .map(|(k, c)| {
                let Cooked::Static(m) = c else {
                    panic!("static")
                };
                (k.as_str(), (m, part_spheres(m).unwrap()))
            })
            .collect();
        let models: Vec<CellModel<'_>> = placements
            .iter()
            .map(|p| {
                let (path, (model, parts)) = with_parts
                    .get_key_value(p.model.as_ref().unwrap().as_str())
                    .unwrap();
                CellModel::Static { path, model, parts }
            })
            .collect();
        let table = build_cell_table(
            &Rules,
            &SceneSettings::default(),
            origin,
            f32::NEG_INFINITY,
            &placements,
            &models,
        )
        .unwrap();
        Ok(table.write().unwrap())
    }
    fn compress(&self) -> bool {
        false
    }
}

impl Step for Before<DemandStep> {
    fn id(&self) -> &'static str {
        DEMAND_STEP
    }
    fn version(&self) -> u32 {
        self.0.version()
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        self.0.plan(subject, cx)
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let (origin, placements, cooked) = cell(cx, subject, wants_demand);
        let mut demands = BTreeMap::new();
        for (path, c) in &cooked {
            let Cooked::Static(m) = c else {
                panic!("static")
            };
            let density = UvDensity::from_bytes(&cx.product(MeshUvDensityStep::ID, path)?).unwrap();
            demands.insert(path.as_str(), model_demand(&BaseTextures, m, &density));
        }
        let slots: Vec<_> = placements
            .iter()
            .map(|p| demands.get(p.model.as_ref().unwrap().as_str()))
            .collect();
        Ok(build_cell_demand(origin, &placements, &slots)
            .write()
            .unwrap())
    }
}

type Baked = (BTreeMap<ProductKey, Vec<u8>>, [StepStats; 2], u64);

/// Every cell's table and demand (one thread), the counters of both steps, and how many cooks were decoded to share.
fn bake(store: &TempStore, files: &HashMap<String, Vec<u8>>, before: bool) -> Baked {
    let names: Vec<String> = (0..files.len()).map(|k| format!("m{k}.quad")).collect();
    let world: Vec<Placement> = (0..240u32)
        .map(|i| {
            let pos = DVec3::new(f64::from(i % 60) * 8.0, 0.0, f64::from(i / 60) * 30.0);
            placed(
                u64::from(i),
                &names[(i % 60 / 16 + i % 5) as usize],
                pos,
                [1.0, 2.0, 3.0][(i % 3) as usize],
            )
        })
        .collect();
    let mut b = baker(store, Arc::new(Files(Mutex::new(files.clone()))), world);
    let scene = Arc::new(
        SceneBake::new(Arc::new(Rules), SceneSettings::default()).with_land_tiles(ws(), []),
    );
    scene.register(&mut b);
    if before {
        let demand = Arc::new(DemandBake::new(Arc::new(BaseTextures)));
        b.register(Before(CellsStep(scene)))
            .register(Before(DemandStep(demand)));
    }
    let mut keys = SceneBake::cell_keys(&b, &[ws()]).unwrap();
    keys.extend(DemandBake::cell_keys(&b, &[ws()]).unwrap());
    let products = keys
        .into_iter()
        .map(|k| (k.clone(), b.store().get(&b.product(&k).unwrap()).unwrap()))
        .collect();
    let steps = b.step_stats();
    (
        products,
        [steps[CELLS_STEP], steps[DEMAND_STEP]],
        b.shared::<CookedModels>().stats().decoded,
    )
}

#[test]
fn shared_models_give_the_bytes_and_the_rebuilds_of_the_way_before() {
    let mut files: HashMap<String, Vec<u8>> = (0..8)
        .map(|k| {
            (
                format!("m{k}.quad"),
                format!("{} {} textures/t{}.dds", k + 1, k % 3 + 1, k % 4).into_bytes(),
            )
        })
        .collect();
    let (old_store, new_store) = (TempStore::new("shared_old"), TempStore::new("shared_new"));
    let counts = |s: &[StepStats; 2]| s.map(|s| (s.built, s.hits));
    let (old, old_stats, _) = bake(&old_store, &files, true);
    let (new, new_stats, decoded) = bake(&new_store, &files, false);
    assert!(
        old.len() >= 8 && old == new,
        "the same bytes of {} products",
        old.len()
    );
    assert_eq!(counts(&old_stats), counts(&new_stats));
    assert_eq!(
        decoded, 8,
        "each model once for the tables, the densities and the demand"
    );
    // The products of the way before are still good.
    let (_, stats, _) = bake(&old_store, &files, false);
    assert!(
        stats.iter().all(|s| s.built == 0 && s.hits > 0),
        "{stats:?}"
    );
    // A changed model makes again the same cells either way.
    files.insert("m0.quad".into(), b"9 5 textures/new.dds".to_vec());
    let (old, old_stats, _) = bake(&old_store, &files, true);
    let (new, new_stats, _) = bake(&new_store, &files, false);
    assert_eq!(old, new);
    assert_eq!(counts(&old_stats), counts(&new_stats));
    assert!(
        new_stats.iter().all(|s| s.built > 0 && s.hits > 0),
        "{new_stats:?}"
    );
}
