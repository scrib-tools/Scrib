//! Bake steps: `model.info`, `mesh.cook`, `mesh.rest` and `mesh.rig`. Subjects are model paths.

use std::sync::Arc;

use sf_bake::{BakeError, Decoded, DecodeStats, PlanCx, ProductKey, ProductSource, RunCx, Step};

use crate::cooked::KEY_FORMAT;
use crate::{
    CookSettings, Cooked, CookedModel, CookedSkinned, Material, Model, ModelImporter, ModelInfo, cook_rest_with, cook_rig_with, cook_with,
};

/// The registered importers, chosen by file extension.
#[derive(Clone, Default)]
pub struct Importers(Vec<Arc<dyn ModelImporter>>);

impl Importers {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an importer; later ones win for the same extension.
    #[must_use]
    pub fn with(mut self, importer: Arc<dyn ModelImporter>) -> Self {
        self.0.push(importer);
        self
    }

    pub fn for_path(&self, path: &str) -> Option<&Arc<dyn ModelImporter>> {
        let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
        self.0.iter().rev().find(|i| i.extensions().contains(&ext.as_str()))
    }

    fn import(&self, step: &'static str, path: &str, cx: &mut RunCx<'_>) -> Result<Model, BakeError> {
        let key = || ProductKey::new(step, path);
        let importer = self.for_path(path).ok_or_else(|| BakeError::step(&key(), "no importer for this extension"))?;
        let bytes = cx.read_file(path)?;
        importer.import(path, &bytes).map_err(|e| BakeError::step(&key(), e))
    }

    fn plan(&self, path: &str, cx: &mut PlanCx) {
        cx.file(path);
        let version = self.for_path(path).map_or(0, |i| i.version());
        cx.param("importer", version.to_le_bytes().to_vec());
    }
}

/// Which materials of a model get a tangent basis, so the mesh steps give their
/// submeshes `MikkTSpace` tangents (a game may pick every material: one vertex
/// layout for all its statics, the UE convention). An adapter hook: the rule that pairs a base
/// texture with its normal map is the game's (a suffix convention, a material
/// record, ...), not the framework's. Asked once per material while a step
/// runs: check files through `cx` ([`RunCx::file_exists`]) so they become the
/// product's dependencies, and a pack that adds a normal map re-cooks only
/// the models whose materials it pairs with.
#[derive(Clone)]
pub struct TangentRule {
    /// Bump when the rule changes: it is part of the bake key.
    pub version: u32,
    pub wants: Arc<TangentFn>,
}

/// [`TangentRule::wants`]: true when `material` gets tangents.
pub type TangentFn = dyn Fn(&Material, &mut RunCx<'_>) -> Result<bool, BakeError> + Send + Sync;

impl TangentRule {
    fn plan(rule: Option<&Self>, cx: &mut PlanCx) {
        cx.param("tangents", rule.map_or(0, |r| u64::from(r.version) + 1).to_le_bytes().to_vec());
    }

    /// Per material of `model`: whether it gets tangents (all false without a rule).
    fn materials(rule: Option<&Self>, model: &Model, cx: &mut RunCx<'_>) -> Result<Vec<bool>, BakeError> {
        let Some(rule) = rule else { return Ok(Vec::new()) };
        model.materials.iter().map(|m| (rule.wants)(m, cx)).collect()
    }
}

/// Bounds and counts of a model (postcard [`ModelInfo`]).
pub struct ModelInfoStep {
    pub importers: Importers,
}

impl ModelInfoStep {
    pub const ID: &'static str = "model.info";

    pub fn decode(bytes: &[u8]) -> Result<ModelInfo, postcard::Error> {
        postcard::from_bytes(bytes)
    }
}

impl Step for ModelInfoStep {
    fn id(&self) -> &'static str {
        Self::ID
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        self.importers.plan(subject, cx);
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let model = self.importers.import(Self::ID, subject, cx)?;
        postcard::to_stdvec(&ModelInfo::of(&model)).map_err(|e| BakeError::Other(e.to_string()))
    }
}

/// The cooked `.sfmesh` (a [`crate::Cooked`]). Mods can ship
/// `cooked/<model path>.sfmesh` to replace it.
pub struct MeshCookStep {
    pub importers: Importers,
    pub settings: CookSettings,
    /// Which materials get tangents; `None`: none.
    pub tangents: Option<TangentRule>,
}

impl MeshCookStep {
    pub const ID: &'static str = "mesh.cook";
}

impl Step for MeshCookStep {
    fn id(&self) -> &'static str {
        Self::ID
    }
    fn version(&self) -> u32 {
        3
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        self.importers.plan(subject, cx);
        cx.param("settings", self.settings.key_bytes()).param("format", KEY_FORMAT.to_le_bytes().to_vec());
        TangentRule::plan(self.tangents.as_ref(), cx);
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let model = self.importers.import(Self::ID, subject, cx)?;
        let tangents = TangentRule::materials(self.tangents.as_ref(), &model, cx)?;
        let cooked = cook_with(&model, &self.settings, &tangents).map_err(|e| BakeError::step(&ProductKey::new(Self::ID, subject), e))?;
        Ok(cooked.to_bytes())
    }
    fn override_path(&self, subject: &str) -> Option<String> {
        Some(format!("cooked/{subject}.sfmesh"))
    }
}

/// The model frozen in its rest pose (a [`crate::Cooked`] from
/// [`cook_rest`]), for far-field use of models `mesh.cook` skips because
/// something animates (weather.md bug B2). Static models don't need it:
/// their `mesh.cook` product is the same thing. Request it only after
/// `mesh.cook` came back skipped; register it wherever [`MeshCookStep`] is.
pub struct MeshRestStep {
    pub importers: Importers,
    pub settings: CookSettings,
    /// Which materials get tangents; `None`: none.
    pub tangents: Option<TangentRule>,
}

impl MeshRestStep {
    pub const ID: &'static str = "mesh.rest";
}

impl Step for MeshRestStep {
    fn id(&self) -> &'static str {
        Self::ID
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        self.importers.plan(subject, cx);
        cx.param("settings", self.settings.key_bytes()).param("format", KEY_FORMAT.to_le_bytes().to_vec());
        TangentRule::plan(self.tangents.as_ref(), cx);
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let model = self.importers.import(Self::ID, subject, cx)?;
        let tangents = TangentRule::materials(self.tangents.as_ref(), &model, cx)?;
        let cooked = cook_rest_with(&model, &self.settings, &tangents).map_err(|e| BakeError::step(&ProductKey::new(Self::ID, subject), e))?;
        Ok(cooked.to_bytes())
    }
}

/// A character body cooked for a rig ([`cook_rig`], a [`crate::Cooked`]):
/// rigid meshes become single-joint parts of their nearest transform node,
/// so models animated per node (no skin) take the same skinned path as
/// skinned ones. Request it for the models an adapter uses as character
/// bodies; their `mesh.cook` product stays what the world path uses.
pub struct MeshRigStep {
    pub importers: Importers,
    pub settings: CookSettings,
    /// Which materials get tangents; `None`: none.
    pub tangents: Option<TangentRule>,
}

impl MeshRigStep {
    pub const ID: &'static str = "mesh.rig";
}

impl Step for MeshRigStep {
    fn id(&self) -> &'static str {
        Self::ID
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        self.importers.plan(subject, cx);
        cx.param("settings", self.settings.key_bytes()).param("format", KEY_FORMAT.to_le_bytes().to_vec());
        TangentRule::plan(self.tangents.as_ref(), cx);
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let model = self.importers.import(Self::ID, subject, cx)?;
        let tangents = TangentRule::materials(self.tangents.as_ref(), &model, cx)?;
        let cooked = cook_rig_with(&model, &self.settings, &tangents).map_err(|e| BakeError::step(&ProductKey::new(Self::ID, subject), e))?;
        Ok(cooked.to_bytes())
    }
}

/// A [`Cooked`] product other steps share ([`read_cooked`]).
#[derive(Clone, Debug)]
pub enum SharedCook {
    Static(Arc<CookedModel>),
    Skipped,
    Skinned(Arc<CookedSkinned>),
}

impl SharedCook {
    /// The geometry (skinned: in bind space); `None` for a skipped cook.
    pub fn model(&self) -> Option<&CookedModel> {
        match self {
            Self::Static(m) => Some(m),
            Self::Skinned(s) => Some(&s.model),
            Self::Skipped => None,
        }
    }
}

impl From<Cooked> for SharedCook {
    fn from(cooked: Cooked) -> Self {
        match cooked {
            Cooked::Static(m) => Self::Static(Arc::new(m)),
            Cooked::Skipped { .. } => Self::Skipped,
            Cooked::Skinned(s) => Self::Skinned(Arc::new(s)),
        }
    }
}

/// What [`CookedModels`] holds at most, with the geometry still encoded.
// tunables: const (a memory bound of the build tool; a smaller one only costs second decodes)
const COOKED_LIMIT_BYTES: usize = 256 * 1024 * 1024;

/// The cooked models the steps of one baker share ([`sf_bake::Baker::shared`]); its host drops them once no later step
/// reads models ([`sf_bake::Baker::drop_shared`]).
pub struct CookedModels(Decoded<SharedCook>);

impl Default for CookedModels {
    fn default() -> Self {
        Self(Decoded::new(COOKED_LIMIT_BYTES))
    }
}

impl CookedModels {
    pub fn stats(&self) -> DecodeStats {
        self.0.stats()
    }

    /// Bytes held now.
    pub fn bytes(&self) -> usize {
        self.0.bytes()
    }
}

/// `model`'s [`Cooked`] product of `step` ([`MeshCookStep`], [`MeshRestStep`], [`MeshRigStep`]), decoded once for all steps
/// that read it while [`CookedModels`] holds it. In a step the read is a recorded dependency each time.
pub fn read_cooked(from: &mut impl ProductSource, step: &str, model: &str) -> Result<SharedCook, BakeError> {
    let models = from.shared::<CookedModels>();
    let cook = models.0.read(from, (step, model), |bytes| {
        let cooked = Cooked::from_bytes(bytes).map_err(|e| e.to_string())?;
        let size = held_bytes(&cooked, bytes.len());
        Ok((cooked.into(), size))
    })?;
    Ok((*cook).clone())
}

/// What `cooked` holds in memory: its encoded buffers as allocated, and everything small (materials, names, joints) by its
/// types' sizes plus `encoded` bytes, the length of the product it came from.
fn held_bytes(cooked: &Cooked, encoded: usize) -> usize {
    let (model, streams) = match cooked {
        Cooked::Static(m) => (m, 0),
        Cooked::Skinned(s) => {
            let streams = s.streams.iter().flatten().map(|c| c.skin.capacity() + c.morphs.as_ref().map_or(0, Vec::capacity)).sum();
            (&s.model, streams)
        }
        Cooked::Skipped { .. } => return size_of::<Cooked>(),
    };
    let submeshes = model.lods.iter().flat_map(|l| &l.submeshes);
    let (buffers, used, count) = submeshes.fold((0, 0, 0), |(held, used, n), s| {
        let buffers = [&s.vertices, &s.indices, &s.tangents];
        (held + buffers.map(Vec::capacity).iter().sum::<usize>(), used + buffers.map(Vec::len).iter().sum::<usize>(), n + 1)
    });
    let small = encoded.saturating_sub(used);
    size_of::<Cooked>() + buffers + streams + small + count * size_of::<crate::CookedSubmesh>() + model.materials.len() * size_of::<Material>()
}
