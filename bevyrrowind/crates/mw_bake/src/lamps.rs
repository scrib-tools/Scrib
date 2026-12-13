//! Lamp emitters (`mw.lamp.emitters`, BG-119; `superfargoth/docs/specs/local-shadows.md` §3.7).
//!
//! One product (subject [`SUBJECT`]): for every lamp model (the mesh of a `LIGH` record), where its
//! light shines from and which of its nodes are its *enclosure* (the glowing part: flame, glass,
//! shade, and whatever sits inside it), keyed by model path. The game reads it at spawn
//! (`mw_assets::lights`): the light goes to [`LampEmitter::light_at`] when the model has no
//! authored `AttachLight` node, and only the enclosure is left out of the light's own shadow (the
//! holder, bracket and chain cast it; framework input `sf_sky_bevy::LampEnclosure`).
//!
//! **Detection** ([`detect`]): the glowing geometry is every visible mesh whose surface glows as the
//! asset layer draws it ([`mw_nif::glows`]: an emissive color or glow map, or unlit emissive vertex
//! colors) and the emitters of its particle flames (Morrowind's candles, chain lamps, sconces and
//! chandeliers burn particle flames over plain wax); the light goes to the middle of their bounds. The enclosure is those meshes plus every
//! visible mesh lying wholly inside their bounds (a lantern's frame around its glass). `OpenMW`
//! leaves such a light at the model root (`components/sceneutil/lightutil.cpp` `addLight`: the
//! `AttachLight` node, else the root; 388d36cd, read 2026-11-30); we differ on purpose (owner
//! 2026-11-30, DECISIONS): a hanging lantern's root is its hook. A model with no glowing mesh keeps
//! the root and its whole model as the enclosure (the arm before BG-119).
//!
//! **Overrides** (data, as the detection can miss): [`OVERRIDES_BUILTIN_PATH`] (shipped,
//! `bevyrrowind/base/bake/lamp_emitters.ron`, a VFS file a mod can replace) under the mod-provided VFS file [`OVERRIDES_PATH`] (same format; a mod's
//! entry replaces the builtin one for its model). An entry names the emitter node (its subtree is
//! the enclosure, the light at its meshes' middle, or its origin without meshes) and/or an offset
//! added to the light position. Both files are plan inputs: editing one re-bakes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mw_nif::glam::{Affine3A, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sf_bake::{BakeError, Baker, PlanCx, ProductKey, RunCx, Step};
use sf_records::RecordDb;

/// The step id.
pub const LAMP_EMITTERS: &str = "mw.lamp.emitters";
/// The one subject: every lamp model.
pub const SUBJECT: &str = "all";
/// The mod override file in the VFS ([`Overrides`] in RON).
pub const OVERRIDES_PATH: &str = "scrib/lamp_emitters.ron";
/// The shipped overrides in the VFS (`bevyrrowind/base/bake/lamp_emitters.ron`; a mod's layer of the same path replaces it).
pub const OVERRIDES_BUILTIN_PATH: &str = "bake/lamp_emitters.ron";
/// [`OVERRIDES_BUILTIN_PATH`]'s shipped text, for tests and viewers (read from the game's base folder at run time).
pub static OVERRIDES_BUILTIN: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text(OVERRIDES_BUILTIN_PATH));

/// How a lamp's emitter was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EmitterSource {
    /// The model's own `AttachLight` node holds the light; the enclosure is its glowing geometry.
    Authored,
    /// No `AttachLight`: the light at the middle of the glowing geometry.
    Glow,
    /// An override entry.
    Override,
    /// No `AttachLight` and nothing glows: the light at the root, the whole model its enclosure.
    NoGlow,
}

/// One lamp model's emitter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LampEmitter {
    /// Where the light goes, in model space (meters, the model's node axes); `None`: the authored
    /// `AttachLight` node, or the root ([`EmitterSource::NoGlow`]).
    pub light_at: Option<[f32; 3]>,
    /// Node indices (`mw_nif::Model::nodes`) whose subtrees are the enclosure, left out of the
    /// light's own shadow. Empty: the whole model.
    pub enclosure: Vec<u32>,
    pub source: EmitterSource,
}

/// The product.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LampEmitters {
    /// By model path (lowercase, `meshes/...`).
    pub models: BTreeMap<String, LampEmitter>,
    /// `(model, why)`: missing or unparsable models.
    pub failed: Vec<(String, String)>,
}

impl LampEmitters {
    /// Models per [`EmitterSource`].
    pub fn count(&self, source: EmitterSource) -> usize {
        self.models.values().filter(|e| e.source == source).count()
    }
}

/// An override entry: the emitter node by name and/or an offset (model space, meters).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Override {
    #[serde(default)]
    pub node: Option<String>,
    #[serde(default)]
    pub offset: Option<[f32; 3]>,
}

/// Override entries by model path (lowercase).
pub type Overrides = BTreeMap<String, Override>;

/// Parses an override file (RON map `"model path": (node: Some("..."), offset: Some((x, y, z)))`).
///
/// # Errors
/// The RON error, as text.
pub fn parse_overrides(text: &str) -> Result<Overrides, String> {
    let raw: Overrides = ron::from_str(text).map_err(|e| e.to_string())?;
    Ok(raw.into_iter().map(|(k, v)| (k.replace('\\', "/").to_ascii_lowercase(), v)).collect())
}

/// Every lamp model: the mesh of each `LIGH` record (lowercase `meshes/...` paths).
pub fn lamp_models(db: &RecordDb) -> BTreeSet<String> {
    db.iter::<tes3::esp::Light>().filter_map(|(_, light)| crate::model_path(&light.mesh)).collect()
}

/// Model-space transforms and visibility (a node and all its parents shown) of every node.
fn nodes(model: &mw_nif::Model) -> (Vec<Affine3A>, Vec<bool>) {
    let world = mw_nif::world_transforms(model);
    let mut shown: Vec<bool> = Vec::with_capacity(model.nodes.len());
    for node in &model.nodes {
        let visible = node.visible && node.parent.is_none_or(|p| shown[p]);
        shown.push(visible);
    }
    (world, shown)
}

/// A visible render mesh's model-space bounds.
fn mesh_bounds(model: &mw_nif::Model, world: &[Affine3A], shown: &[bool], node: usize) -> Option<(Vec3, Vec3)> {
    let mesh = &model.meshes[model.nodes[node].mesh?];
    if !shown[node] || mesh.collision {
        return None;
    }
    mesh.positions.iter().map(|p| world[node].transform_point3(Vec3::from_array(*p))).fold(None, |b, p| {
        Some(b.map_or((p, p), |(lo, hi): (Vec3, Vec3)| (lo.min(p), hi.max(p))))
    })
}

#[allow(clippy::unnecessary_wraps)] // a fold step over `Option` bounds
fn union(a: Option<(Vec3, Vec3)>, b: (Vec3, Vec3)) -> Option<(Vec3, Vec3)> {
    Some(a.map_or(b, |(lo, hi)| (lo.min(b.0), hi.max(b.1))))
}

/// Whether `node` is `root` or under it.
fn under(model: &mw_nif::Model, node: usize, root: usize) -> bool {
    std::iter::successors(Some(node), |n| model.nodes[*n].parent).any(|n| n == root)
}

/// Slack of the "inside the glowing bounds" test (meters): a frame flush with its glass.
const INSIDE_SLACK_M: f32 = 0.005; // tunables: const (fixture: float tolerance of a containment test)

/// A lamp model's glowing parts.
struct Glow<'a> {
    /// Visible render meshes whose surface glows ([`mw_nif::glows`]).
    glowing: Vec<usize>,
    /// Visible particle systems: flames (Morrowind's candles, chain lamps, sconces, chandeliers).
    flames: Vec<&'a mw_nif::particles::ParticleSystem>,
    /// Model-space bounds of the glowing meshes and the flames' emitters.
    bounds: Option<(Vec3, Vec3)>,
}

fn glow<'a>(model: &'a mw_nif::Model, world: &[Affine3A], shown: &[bool]) -> Glow<'a> {
    let glowing: Vec<usize> = (0..model.nodes.len())
        .filter(|n| {
            model.nodes[*n].mesh.is_some_and(|m| model.materials.get(model.meshes[m].material).is_some_and(mw_nif::glows))
                && mesh_bounds(model, world, shown, *n).is_some()
        })
        .collect();
    let flames: Vec<&mw_nif::particles::ParticleSystem> = model.particles.iter().filter(|p| shown[p.node]).collect();
    let bounds = glowing
        .iter()
        .filter_map(|n| mesh_bounds(model, world, shown, *n))
        .chain(flames.iter().map(|p| Vec3::from(world[p.emitter].translation)).map(|at| (at, at)))
        .fold(None, union);
    Glow { glowing, flames, bounds }
}

/// Model-space bounds of a lamp model's glowing geometry: its glowing meshes and the emitters of
/// its particle flames, `(min, max)`.
pub fn glow_bounds(model: &mw_nif::Model) -> Option<([f32; 3], [f32; 3])> {
    let (world, shown) = nodes(model);
    glow(model, &world, &shown).bounds.map(|(lo, hi)| (lo.to_array(), hi.to_array()))
}

/// The emitter of one lamp model ([`EmitterSource`]), with `over` applied when given.
pub fn detect(model: &mw_nif::Model, over: Option<&Override>) -> LampEmitter {
    let (world, shown) = nodes(model);
    let authored = model.nodes.iter().any(|n| n.name.eq_ignore_ascii_case("AttachLight"));
    let u32_of = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    if let Some(node) = over.and_then(|o| o.node.as_deref()) {
        let offset = Vec3::from_array(over.and_then(|o| o.offset).unwrap_or_default());
        if let Some(root) = model.nodes.iter().position(|n| n.name.eq_ignore_ascii_case(node)) {
            let bounds = (0..model.nodes.len())
                .filter(|n| under(model, *n, root))
                .filter_map(|n| mesh_bounds(model, &world, &shown, n))
                .fold(None, union);
            let at = bounds.map_or(world[root].translation.into(), |(lo, hi)| (lo + hi) * 0.5) + offset;
            return LampEmitter { light_at: Some(at.to_array()), enclosure: vec![u32_of(root)], source: EmitterSource::Override };
        }
    }
    let Glow { glowing, flames, bounds: glow } = glow(model, &world, &shown);
    let offset = over.and_then(|o| o.offset).map(Vec3::from_array);
    let Some((lo, hi)) = glow else {
        let light_at = offset.filter(|_| !authored).map(|v| v.to_array());
        let source = if authored { EmitterSource::Authored } else { EmitterSource::NoGlow };
        return LampEmitter { light_at, enclosure: Vec::new(), source };
    };
    let slack = Vec3::splat(INSIDE_SLACK_M);
    let enclosure: Vec<u32> = (0..model.nodes.len())
        .filter(|n| {
            glowing.contains(n)
                || flames.iter().any(|p| p.node == *n)
                || mesh_bounds(model, &world, &shown, *n).is_some_and(|(a, b)| a.cmpge(lo - slack).all() && b.cmple(hi + slack).all())
        })
        .map(u32_of)
        .collect();
    if authored {
        return LampEmitter { light_at: None, enclosure, source: EmitterSource::Authored };
    }
    let at = (lo + hi) * 0.5 + offset.unwrap_or_default();
    let source = if offset.is_some() { EmitterSource::Override } else { EmitterSource::Glow };
    LampEmitter { light_at: Some(at.to_array()), enclosure, source }
}

/// The product from the parsed models (path -> model or why none) and the overrides.
pub fn lamp_emitters(models: &BTreeMap<String, Result<mw_nif::Model, String>>, overrides: &Overrides) -> LampEmitters {
    let mut out = LampEmitters::default();
    for (path, model) in models {
        match model {
            Ok(m) => {
                out.models.insert(path.clone(), detect(m, overrides.get(path)));
            }
            Err(e) => out.failed.push((path.clone(), e.clone())),
        }
    }
    out
}

/// Decodes the product.
///
/// # Errors
/// Bytes that are not a [`LampEmitters`].
pub fn decode_lamp_emitters(bytes: &[u8]) -> Result<LampEmitters, postcard::Error> {
    postcard::from_bytes(bytes)
}

/// The baked product, if the profile has it.
pub fn load_lamp_emitters(store: &sf_bake::Store, manifest: &sf_bake::Manifest) -> Option<LampEmitters> {
    let digest = manifest.get(LAMP_EMITTERS, SUBJECT)?;
    decode_lamp_emitters(&store.get(&digest).ok()?).ok()
}

/// `mw.lamp.emitters` over a fixed model list.
pub struct LampEmittersStep {
    models: BTreeSet<String>,
}

impl LampEmittersStep {
    /// Bump when the product's bytes change for the same inputs.
    pub const VERSION: u32 = 1;

    pub fn new(models: BTreeSet<String>) -> Self {
        Self { models }
    }
}

impl Step for LampEmittersStep {
    fn id(&self) -> &'static str {
        LAMP_EMITTERS
    }

    fn version(&self) -> u32 {
        Self::VERSION
    }

    fn plan(&self, _subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        let list = self.models.iter().fold(String::new(), |out, m| out + m + "\n");
        cx.param("mw.lamp.models", list.into_bytes()).file(OVERRIDES_BUILTIN_PATH);
        Ok(())
    }

    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let key = ProductKey::new(LAMP_EMITTERS, subject);
        let builtin = cx.read_file(OVERRIDES_BUILTIN_PATH)?;
        let mut overrides = parse_overrides(&String::from_utf8_lossy(&builtin)).map_err(|e| BakeError::step(&key, e))?;
        if cx.file_exists(OVERRIDES_PATH)? {
            let text = cx.read_file(OVERRIDES_PATH)?;
            overrides.extend(parse_overrides(&String::from_utf8_lossy(&text)).map_err(|e| BakeError::step(&key, e))?);
        }
        let mut bytes: Vec<(String, Result<Vec<u8>, String>)> = Vec::with_capacity(self.models.len());
        for path in &self.models {
            let read = if cx.file_exists(path)? { cx.read_file(path).map_err(|e| e.to_string()) } else { Err("missing".to_owned()) };
            bytes.push((path.clone(), read));
        }
        let models: BTreeMap<String, Result<mw_nif::Model, String>> = bytes
            .into_par_iter()
            .map(|(path, read)| (path, read.and_then(|b| mw_nif::load(&b).map_err(|e| e.to_string()))))
            .collect();
        postcard::to_stdvec(&lamp_emitters(&models, &overrides)).map_err(|e| BakeError::step(&key, e))
    }
}

/// What [`bake_lamp_emitters`] did.
#[derive(Debug, Default)]
pub struct LampEmittersReport {
    pub emitters: Option<LampEmitters>,
    pub bake: Duration,
    pub failures: Vec<(ProductKey, Arc<BakeError>)>,
}

impl fmt::Display for LampEmittersReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "lamp emitters:")?;
        if let Some(e) = &self.emitters {
            write!(
                f,
                " {} models ({} authored, {} glow, {} override, {} no glow), {} failed;",
                e.models.len(),
                e.count(EmitterSource::Authored),
                e.count(EmitterSource::Glow),
                e.count(EmitterSource::Override),
                e.count(EmitterSource::NoGlow),
                e.failed.len()
            )?;
        }
        write!(f, " bake {:.2?}, {} failed", self.bake, self.failures.len())
    }
}

/// Registers `mw.lamp.emitters` over the records' lamp models and bakes it.
pub fn bake_lamp_emitters(baker: &mut Baker, db: &RecordDb) -> LampEmittersReport {
    baker.register(LampEmittersStep::new(lamp_models(db)));
    let key = ProductKey::new(LAMP_EMITTERS, SUBJECT);
    let t = Instant::now();
    let r = baker.bake(std::slice::from_ref(&key));
    let mut report = LampEmittersReport { bake: t.elapsed(), ..LampEmittersReport::default() };
    report.failures.extend(r.failures().map(|(k, e)| (k.clone(), e.clone())));
    if let Ok(d) = baker.product(&key)
        && let Ok(bytes) = baker.store().get(&d)
    {
        report.emitters = decode_lamp_emitters(&bytes).ok();
    }
    report
}

#[cfg(test)]
#[path = "lamps_tests.rs"]
mod tests;
