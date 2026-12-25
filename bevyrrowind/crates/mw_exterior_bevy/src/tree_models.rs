//! The bake's models as the trees of a forest (superfargoth `big-world-rendering.md` "Species and assets"): what a species
//! lists ([`TreeSpecies`]) is read from the `baked` asset source on worker threads ([`TreeKindsLoad`]) and becomes the kinds a
//! [`CanopyForest`] draws ([`TreeKinds`]). A model the bake lacks, or that can not be a tree, is named in the log and its
//! trees are stand-ins. Any forest can take its trees from here: a level's (`level::scatter`), a generated world's.

use std::path::Path;
use std::sync::Arc;

use bevy::asset::io::Reader as _;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on};
use mw_assets::SharedVfs;
use mw_bake::far::MwTextures;
use sf_bigworld_bevy::sf_bigworld::{CanopySpecies, InstanceSource, Variants, Varied};
use sf_bigworld_bevy::{CanopyForest, TreeLodScreen, TreeModel, TreeParts};
use sf_lod::{TextureDecoder as _, TextureImage};
use sf_model::steps::{MeshCookStep, MeshRestStep};
use sf_model::{Cooked, CookedModel};
use sf_model_bevy::BAKED_SOURCE;
use sf_vfs::{Vfs, VfsPath};
use sf_world_bevy::{ModelMaterials, Streaming};

/// One model of a species.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeAsk {
    /// Its path (`meshes/..`), as the bake names it.
    pub model: String,
    /// How common it is, against the species' other models.
    pub weight: f32,
    /// Metres its origin stands above the ground, at its own size.
    pub lift_m: f32,
    /// Metres it is made to stand high at scale 1; none: its own size.
    pub height_m: Option<f32>,
}

/// A species: its models, and the numbers of the stand-in for one without or whose model is missing.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeSpecies {
    pub stand_in: CanopySpecies,
    pub models: Vec<TreeAsk>,
}

/// What a forest draws: every model of every species, and which of them a tree is.
#[derive(Clone, Debug)]
pub struct TreeKinds {
    pub species: Vec<CanopySpecies>,
    pub models: Vec<Option<Arc<TreeModel>>>,
    variants: Variants,
}

impl TreeKinds {
    /// By kind: the species it is one of.
    pub fn species_of(&self) -> impl Iterator<Item = usize> {
        self.variants.kinds().iter().map(|(species, _)| *species)
    }

    /// The forest of `trees`, whose `Instance::species` names one of the species this was loaded for.
    #[must_use]
    pub fn forest(&self, trees: impl InstanceSource + 'static) -> CanopyForest {
        let source = Arc::new(Varied { source: trees, variants: self.variants.clone() });
        CanopyForest { source, species: self.species.clone(), models: self.models.clone() }
    }
}

/// What turns loaded models into assets; the asset collections are missing in an app that draws nothing.
#[derive(SystemParam)]
pub struct TreeAssets<'w> {
    server: Option<Res<'w, AssetServer>>,
    vfs: Option<Res<'w, SharedVfs>>,
    mapper: Option<Res<'w, ModelMaterials>>,
    meshes: Option<ResMut<'w, Assets<Mesh>>>,
    materials: Option<ResMut<'w, Assets<StandardMaterial>>>,
}

/// The species of a forest while their models load.
pub struct TreeKindsLoad {
    variants: Variants,
    /// By kind: its stand-in, and its model on the way.
    kinds: Vec<(CanopySpecies, Option<Loading>)>,
}

struct Loading {
    model: String,
    parts: Task<Result<TreeParts, String>>,
}

impl TreeKindsLoad {
    /// Starts reading every listed model; without a bake (or an app that draws) all are stand-ins, at once.
    #[must_use]
    pub fn start(species: &[TreeSpecies], assets: &TreeAssets) -> Self {
        let plain = || Variants::new(species.iter().map(|_| Vec::new())).unwrap_or_default();
        let variants = Variants::new(species.iter().map(|s| s.models.iter().map(|m| m.weight).collect())).unwrap_or_else(|| {
            warn!("tree models: more than 65535 of them, all trees are stand-ins");
            plain()
        });
        let listed = variants.kinds().iter().filter(|(_, model)| model.is_some()).count();
        let from = match (&assets.server, &assets.vfs) {
            (Some(server), Some(vfs)) if server.get_source(BAKED_SOURCE).is_ok() => Some((server, vfs)),
            _ => None,
        };
        if listed > 0 && from.is_none() {
            warn!("tree models: no bake to read {listed} from, their trees are stand-ins");
        }
        let kind = |(s, model): &(usize, Option<usize>)| {
            let ask = model.map(|m| species[*s].models[m].clone());
            let loading = from.zip(ask).map(|((server, vfs), ask)| {
                let (model, server, vfs) = (ask.model.clone(), AssetServer::clone(server), vfs.0.clone());
                Loading { model, parts: AsyncComputeTaskPool::get().spawn(async move { parts(&server, &vfs, &ask).await }) }
            });
            (species[*s].stand_in, loading)
        };
        Self { kinds: variants.kinds().iter().map(kind).collect(), variants }
    }

    /// The kinds, once every model is there or known to be missing.
    pub fn finish(&mut self, assets: &mut TreeAssets) -> Option<TreeKinds> {
        if !self.kinds.iter().flat_map(|(_, l)| l).all(|l| l.parts.is_finished()) {
            return None;
        }
        // One material for all levels and models that use it.
        let mut made: Vec<(sf_model::Material, (Handle<StandardMaterial>, bool))> = Vec::new();
        let mut kinds = TreeKinds { species: Vec::new(), models: Vec::new(), variants: self.variants.clone() };
        for (stand_in, loading) in std::mem::take(&mut self.kinds) {
            let loaded = loading.and_then(|l| {
                let parts = block_on(l.parts).inspect_err(|why| warn!("tree model {}: {why}; its trees are stand-ins", l.model)).ok()?;
                let measured = parts.measured;
                Some((parts.into_model(assets.meshes.as_mut()?, |m| {
                    if let Some((_, have)) = made.iter().find(|(of, _)| of == m) {
                        return have.clone();
                    }
                    let material = match (&assets.mapper, &assets.server) {
                        (Some(mapper), Some(server)) => (mapper.0)(m, server),
                        _ => StandardMaterial::default(),
                    };
                    let leaf = material.diffuse_transmission > 0.0;
                    let material = (assets.materials.as_mut().map(|all| all.add(material)).unwrap_or_default(), leaf);
                    made.push((m.clone(), material.clone()));
                    material
                }), measured))
            });
            let (model, species) = loaded.map_or((None, stand_in), |(model, measured)| (Some(Arc::new(model)), measured));
            if let Some(m) = &model {
                let (d, triangles) = (species.dims, m.lods.iter().map(|l| l.triangles).collect::<Vec<_>>());
                info!("tree model {}: {:.1} m high, crown {:.1} m, triangles by level {triangles:?}", m.name, d.height_m, d.crown_m);
            }
            kinds.species.push(species);
            kinds.models.push(model);
        }
        Some(kinds)
    }
}

/// The model from the bake: its cooked form or, of one that moves, its rest pose.
async fn parts(server: &AssetServer, vfs: &Vfs, ask: &TreeAsk) -> Result<TreeParts, String> {
    let path = VfsPath::new(&ask.model).map_err(|e| e.to_string())?;
    let model = match cooked(server, MeshCookStep::ID, &path, Some(mw_bake::SFMESH_EXT)).await? {
        Ok(model) => model,
        Err(why) => match cooked(server, MeshRestStep::ID, &path, None).await {
            Ok(Ok(rest)) => rest,
            _ => return Err(why),
        },
    };
    TreeParts::from_cooked(path.as_str(), &model, (ask.lift_m, ask.height_m), |name| {
        let read = texture(vfs, name);
        if read.is_none() {
            warn!("tree model {path}: texture {name} is missing, the far trees show it without");
        }
        read
    })
}

/// A cooking step's product: the model, or why there is none in it.
async fn cooked(server: &AssetServer, step: &str, path: &VfsPath, ext: Option<&str>) -> Result<Result<CookedModel, String>, String> {
    let source = server.get_source(BAKED_SOURCE).map_err(|e| e.to_string())?;
    let at = ext.map_or_else(|| format!("{step}/{path}"), |ext| format!("{step}/{path}.{ext}"));
    let mut bytes = Vec::new();
    let mut reader = source.reader().read(Path::new(&at)).await.map_err(|e| format!("the bake has no such model ({e})"))?;
    reader.read_to_end(&mut bytes).await.map_err(|e| e.to_string())?;
    Ok(match Cooked::from_bytes(&bytes).map_err(|e| e.to_string())? {
        Cooked::Static(model) => Ok(model),
        Cooked::Skipped { reason } => Err(format!("the bake skipped it: {reason}")),
        Cooked::Skinned(_) => Err("it deforms".to_owned()),
    })
}

fn texture(vfs: &Vfs, name: &str) -> Option<TextureImage> {
    let read = |path: String| MwTextures.decode(&path, &vfs.read(&VfsPath::new(&path).ok()?).ok()?);
    MwTextures.candidates(name).into_iter().find_map(read)
}

/// The trees' levels change where the world's other models change theirs. For an app with a forest that can have models.
pub(crate) fn follow_lod_screen(streaming: Option<Res<Streaming>>, screen: Option<ResMut<TreeLodScreen>>) {
    if let (Some(streaming), Some(mut screen)) = (streaming, screen)
        && streaming.is_changed()
    {
        screen.set_if_neq(TreeLodScreen(streaming.config().lod));
    }
}
