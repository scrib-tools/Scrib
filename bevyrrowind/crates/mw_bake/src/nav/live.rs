//! Walking tiles made while the game runs (`superfargoth/docs/specs/nav.md` "Runtime rebuild", NV10c): [`tile_builder`] opens
//! a finished bake and builds any of its tiles with the bake's own `nav.tiles` step.
//!
//! What a tile needs besides the cooked collision, the terrain and the nav cells is in two products [`super::bake_nav`]
//! stores: `mw.nav.space` per worldspace ([`SpaceFacts`]: its extent, so also which tiles exist at all, and its water) and one
//! `mw.nav.agents` (what each walking agent's tiles are built with, links included). So nothing here needs the records or
//! the world source, and a run whose settings differ from the bake's still builds the bake's tiles.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use glam::Vec2;
use rayon::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sf_bake::{BakeError, Baker, Manifest, NoInputs, PlanCx, ProductKey, RunCx, Step, Store};
use sf_controller::steps::COLLISION_COOK;
use sf_nav::{BuildConfig, NavError};
use sf_nav_bake::{NavBake, NavBakeConfig, NavRegion, TileBuilder};
use sf_terrain::bake::TILE_STEP;
use sf_world::WorldspaceId;

use super::{CELL_STEP, MwNavSource, NavSpace, NavWorld, REGION, REGION_ORIGIN, areas};

/// What a tile needs of its worldspace ([`SpaceFacts`]), subject `<worldspace>`.
pub const SPACE_STEP: &str = "mw.nav.space";
/// What the tiles of every walking agent are built with, subject [`AGENTS_SUBJECT`].
pub const AGENTS_STEP: &str = "mw.nav.agents";
pub const AGENTS_SUBJECT: &str = "all";
/// The folder under the bake store for [`tile_builder`]'s `live` store: apart, so a bake that runs meanwhile and the game never
/// write the same log.
pub const LIVE_DIR: &str = "nav-live";
/// Bump when the layout of either product changes, [`BuildConfig`] included: it leads their bytes, so an older bake is told apart.
const FORMAT: u32 = 1; // tunables: const (a file format number)

/// A worldspace as `mw.nav.space` stores it (region-local meters).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpaceFacts {
    min: [f32; 2],
    max: [f32; 2],
    pub water: Option<f32>,
    /// The game setting: how deep a body wades before it swims.
    pub swim_height_scale: f32,
}

impl SpaceFacts {
    pub(super) fn of(space: &NavSpace, swim_height_scale: f32) -> Self {
        Self { min: space.min.to_array(), max: space.max.to_array(), water: space.water, swim_height_scale }
    }

    /// The worldspace's nav region: which tiles there are.
    pub fn region(&self) -> NavRegion {
        let (min, max) = self.extent();
        NavRegion { region: REGION, origin: REGION_ORIGIN, min, max }
    }

    /// The XZ extent the tiles cover: every tile that exists is over it.
    pub fn extent(&self) -> (Vec2, Vec2) {
        (self.min.into(), self.max.into())
    }
}

/// The agents' product: which backend and settings their tiles are of.
#[derive(Serialize, Deserialize)]
struct BakedAgents {
    backend_tag: String,
    classes: Vec<BuildConfig>,
}

fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    postcard::to_stdvec(&(FORMAT, value)).expect("plain data serializes")
}

/// `None`: another layout.
fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<Option<T>, postcard::Error> {
    let (format, rest) = postcard::take_from_bytes::<u32>(bytes)?;
    if format == FORMAT { postcard::from_bytes(rest).map(Some) } else { Ok(None) }
}

/// `mw.nav.space`, from the plan (its bytes are the plan parameter, as a nav cell's).
pub(super) struct SpaceStep(pub Arc<NavWorld>);

impl SpaceStep {
    fn bytes(&self, subject: &str) -> Result<Vec<u8>, BakeError> {
        let space = self.0.spaces.get(&WorldspaceId::new(subject));
        let space = space.ok_or_else(|| BakeError::step(&ProductKey::new(SPACE_STEP, subject), "no such worldspace"))?;
        Ok(encode(&SpaceFacts::of(space, self.0.swim_height_scale)))
    }
}

impl Step for SpaceStep {
    fn id(&self) -> &'static str {
        SPACE_STEP
    }
    fn version(&self) -> u32 {
        FORMAT
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        cx.param("space", self.bytes(subject)?);
        Ok(())
    }
    fn run(&self, subject: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        self.bytes(subject)
    }
}

/// `mw.nav.agents`, from the plan.
pub(super) struct AgentsStep(Vec<u8>);

impl AgentsStep {
    pub fn new(cfg: &NavBakeConfig) -> Self {
        Self(encode(&BakedAgents { backend_tag: cfg.backend_tag.clone(), classes: cfg.classes.clone() }))
    }
}

impl Step for AgentsStep {
    fn id(&self) -> &'static str {
        AGENTS_STEP
    }
    fn version(&self) -> u32 {
        FORMAT
    }
    fn plan(&self, _: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        cx.param("agents", self.0.clone());
        Ok(())
    }
    fn run(&self, _: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        Ok(self.0.clone())
    }
}

/// Why no tile can be built over a bake. The tiles the bake has are still good, but for [`Self::OtherTiles`].
#[derive(Debug)]
pub enum CannotBuild {
    /// The bake stored no such product: it is of a build that made every tile ahead, or had no navmesh pass.
    OlderBake { missing: &'static str },
    /// The bake's tiles are of another navmesh version, so new ones would not fit beside them.
    OtherVersion { bake: String },
    /// A product is there and can't be read.
    Damaged { product: ProductKey, why: String },
    Config(NavError),
    /// The records now cut a walking agent's tiles in another size than the bake did, so a place has another tile number
    /// and the bake's own tiles don't fit a mesh of now either.
    OtherTiles { agent: u8, now: f32, baked: f32 },
}

impl fmt::Display for CannotBuild {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("cannot build walking tiles here: ")?;
        match self {
            Self::OlderBake { missing } => write!(f, "the bake has no {missing}; a new bake adds it"),
            Self::OtherVersion { bake } => write!(f, "the bake is of another version ({bake}); bake again"),
            Self::Damaged { product, why } => write!(f, "{product} of the bake: {why}"),
            Self::Config(e) => write!(f, "{e}"),
            Self::OtherTiles { agent, now, baked } => {
                write!(f, "tiles of walking agent {agent} are {now} m now and {baked} m in the bake; bake again")
            }
        }
    }
}

impl std::error::Error for CannotBuild {}

/// The worldspaces in `products` and what the bake says of each.
fn spaces(products: &Manifest, bake: &Store) -> Result<BTreeMap<WorldspaceId, SpaceFacts>, CannotBuild> {
    let first = ProductKey::new(SPACE_STEP, "");
    let listed: Vec<_> = products.products.range(first..).take_while(|(k, _)| k.step == SPACE_STEP).collect();
    if listed.is_empty() {
        return Err(CannotBuild::OlderBake { missing: SPACE_STEP });
    }
    let facts = |(key, _): &(&ProductKey, _)| Ok((WorldspaceId::new(&key.subject), read(products, bake, key)?));
    listed.par_iter().map(facts).collect()
}

fn read<T: DeserializeOwned>(products: &Manifest, bake: &Store, key: &ProductKey) -> Result<T, CannotBuild> {
    let damaged = |why: String| CannotBuild::Damaged { product: key.clone(), why };
    let digest = products.products.get(key).ok_or_else(|| damaged("not in the bake".into()))?;
    let bytes = bake.get(digest).map_err(|e| damaged(e.to_string()))?;
    let value = decode(&bytes).map_err(|e| damaged(e.to_string()))?;
    value.ok_or_else(|| CannotBuild::OtherVersion { bake: format!("another layout of {}", key.step) })
}

/// The agents the bake made tiles for, as it made them. Those `now` must have tiles of the same size.
fn baked_agents(products: &Manifest, bake: &Store, now: &[BuildConfig]) -> Result<Vec<BuildConfig>, CannotBuild> {
    let agents = ProductKey::new(AGENTS_STEP, AGENTS_SUBJECT);
    if !products.products.contains_key(&agents) {
        return Err(CannotBuild::OlderBake { missing: AGENTS_STEP });
    }
    let BakedAgents { backend_tag, classes } = read(products, bake, &agents)?;
    // Before the version: tiles of another size are not even good to read.
    for (now, baked) in now.iter().filter_map(|n| Some((n, classes.iter().find(|b| b.class.id == n.class.id)?))) {
        let (now, size) = (now.tile_size(), baked.tile_size());
        if now.to_bits() != size.to_bits() {
            return Err(CannotBuild::OtherTiles { agent: baked.class.id.0, now, baked: size });
        }
    }
    if backend_tag != sf_nav_recast::BAKE_TAG {
        return Err(CannotBuild::OtherVersion { bake: backend_tag });
    }
    Ok(classes)
}

/// Whether [`tile_builder`] can add to this bake the tiles a run with the agents `now` asks for; the agents as the bake has
/// them. Cheap enough for a start: one small file, and no worldspace is looked at (a damaged one shows in [`space_of`]).
///
/// # Errors
/// [`CannotBuild`].
pub fn can_build(products: &Manifest, bake: &Store, now: &[BuildConfig]) -> Result<Vec<BuildConfig>, CannotBuild> {
    let space = products.products.range(ProductKey::new(SPACE_STEP, "")..).next();
    if space.is_none_or(|(k, _)| k.step != SPACE_STEP) {
        return Err(CannotBuild::OlderBake { missing: SPACE_STEP });
    }
    baked_agents(products, bake, now)
}

/// What the bake says of one worldspace (one small file); `None` when it has no navmesh there.
///
/// # Errors
/// [`CannotBuild::Damaged`] and [`CannotBuild::OtherVersion`].
pub fn space_of(products: &Manifest, bake: &Store, ws: &WorldspaceId) -> Result<Option<SpaceFacts>, CannotBuild> {
    let key = ProductKey::new(SPACE_STEP, ws.as_str());
    if products.products.contains_key(&key) { read(products, bake, &key).map(Some) } else { Ok(None) }
}

/// Builds the walking tiles of a finished bake one by one: `products` is its manifest, `bake` its store (only read), `live`
/// the store new tiles are kept in ([`LIVE_DIR`]). Every tile is the one the bake would make, byte for byte.
///
/// Slow (one file per worldspace, on rayon's pool): not for a frame. What it returns is `Send + Sync`.
///
/// # Errors
/// [`CannotBuild`]: a bake of an older build, or a damaged one.
pub fn tile_builder(products: Arc<Manifest>, bake: Store, live: Store) -> Result<TileBuilder, CannotBuild> {
    let source = MwNavSource::baked(spaces(&products, &bake)?);
    let classes = baked_agents(&products, &bake, &[])?;
    let recast = sf_nav_recast::RecastConfig::new(classes.clone());
    let backend = sf_nav_recast::RecastBackend::new(recast).map_err(CannotBuild::Config)?;
    let cfg = NavBakeConfig { classes, areas: areas(), backend_tag: sf_nav_recast::BAKE_TAG.into() };
    let nav = NavBake::new(Arc::new(source), Arc::new(backend), cfg).map_err(CannotBuild::Config)?;
    let mut baker = Baker::new(live, Arc::new(NoInputs));
    baker.pin([SPACE_STEP, CELL_STEP, COLLISION_COOK, TILE_STEP], products.clone(), bake.clone());
    Ok(TileBuilder::new(baker, nav, (products, bake)))
}
