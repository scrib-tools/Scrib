//! **The rocks and plants of a world folder** (WG-G1 part B; `docs/specs/worldgen.md` "World from a sketch",
//! `worldgen-scatter.md` "Design"): the scatter v2 passes over a guide folder's own products, with one species file
//! and no learned models. Rocks first, then canopy (calibrated to each class's stems), understorey, ground.
//!
//! [`bake`] reads the folder (guide, `geology/`, `climate/`, `scatter_species.toml`, and when present `water.json`,
//! `sites.json` / `roads.json` clearings, `landuse.json` fields, stamps and layers) and writes `scatter/`; the same inputs read it back.
//! [`WorldScatter::load`] is the reader: poses in the guide frame (x east, y north, z up, m).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use crate::climate_map::ClimateMap;
use crate::geology::GeologyGrid;
use crate::landuse::LandUse;
use crate::reach::VALID_FILE;
use crate::scatter::{Candidate, CandidateKey, CandidateRules, CanopyTargets, LayerWinners, M2_PER_HA, Params, RockLayer, WaterMask, budget_cut_load, mix, unit};
use crate::scatter_calib::{self, Calibration};
use crate::scatter_fields::{Fields, GridFields, Suitability};
use crate::scatter_product::{self, InputsHash};
use crate::scatter_rocks::{RockCandidate, RockGround, RockKey, RockRules, RockValues, normal_of, norm3, pick, tier_at, tilted};
use crate::scatter_species::{Layer, RockContext, RockEntry, SpeciesFile};
use crate::scatter_stand::StandRules;
use crate::sites::clearings::{ClearingValues, Clearings};
use crate::sites::SitesFile;
use crate::stamps::{StampIndex, StampSet};
use crate::tiles::GuideTiles;
use crate::water::GuideWater;
use super::models::{Models, PlantModel};
use crate::{Error, Result};

/// The species file inside a world folder.
// tunables: const (file name)
pub const SPECIES_FILE: &str = "scatter_species.toml";

/// Version of what this stage feeds the passes (part of the inputs hash).
// tunables: const (format)
const VERSION: u32 = 1;

/// Files hashed as bytes: they move the ground, the water, the clearings or the rock (absent and empty differ).
// tunables: const (file names)
const INPUT_FILES: [&str; 15] = [
    SPECIES_FILE, "stamps.json", "stamps.f32", "layers.json", "layers.u16", "layers.tint", "filter.toml", "water.json",
    VALID_FILE, "sites.json", "roads.json", "geology/geology.json", "geology/unit.u8", "geology/cliff.u8",
    crate::landuse::FILE,
];

/// Files other tools add to a baked world, part of its hash from then on.
// tunables: const (file names)
const LATER_FILES: [&str; 10] = ["layers.json", "layers.u16", crate::landuse::FILE, "water.json", crate::buildings::FILE, "sites.json", VALID_FILE, "roads.json", "stamps.json", "stamps.f32"];

/// Edge of the plots the open share counts, m.
// tunables: const (a report's measuring grid, no product)
const PLOT_M: f64 = 32.0;

/// Salts of the scatter seed and the plant poses.
// tunables: const (hash salts)
const SEED_SALT: u64 = 0x5ca7_7e12_0000_0004;
// tunables: const (hash salt)
const PASTURE_SALT: u64 = 0x7a57_0000_0000_11e5;
// tunables: const (hash salt)
const POSE_SALT: u64 = 0x90fe_0000_0000_6b01;

/// The scatter seed of a world's seed.
#[must_use]
pub fn scatter_seed(world: u64) -> u64 {
    mix(world ^ SEED_SALT)
}

/// Ground a caller keeps free (clearings, roads); `digest` names it in the inputs hash and must change with it.
#[derive(Clone, Copy)]
pub struct Exclusion<'a> {
    pub digest: &'a [u8],
    pub contains: &'a (dyn Fn(f64, f64) -> bool + Sync),
}

/// A world folder's ground, rock, climate, water and clearings, as the passes read them.
struct Folder {
    tiles: GuideTiles,
    geology: GeologyGrid,
    fields: GridFields,
    water: WaterMask,
    clearings: Option<Clearings>,
    /// The stamps that keep plants and rocks out (kept places and pads; a river's banks do not).
    kept: Option<StampIndex>,
    /// Fields, pastures and gardens.
    worked: Option<LandUse>,
    file: SpeciesFile,
    /// `[x0, y0, x1, y1]`, m.
    rect: [f64; 4],
}

impl Folder {
    fn open(dir: &Path, prm: &Params) -> Result<Self> {
        let tiles = GuideTiles::open(dir, sf_world::WorldspaceId::new("worldgen")).map_err(|e| Error::Invalid(format!("scatter: {}: {e}", dir.display())))?;
        let g = tiles.guide();
        let fields = GridFields::from_products(g, &ClimateMap::read(dir)?)?;
        let geology = GeologyGrid::read(dir)?;
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-6 * b.abs().max(1.0);
        if [geology.w, geology.h] != [g.w, g.h] || !same(geology.spacing_m, g.spacing_m) || !(0..2).all(|k| same(geology.origin_m[k], g.origin_m[k])) {
            return Err(Error::Invalid("scatter: the geology product is not on the guide's grid".into()));
        }
        let water = match GuideWater::read(dir)? {
            Some(w) => WaterMask::new(&w, prm.water_margin_m),
            None => WaterMask::sea(g.sea_level_m, prm.water_margin_m),
        };
        let sites = match [dir.join(VALID_FILE), dir.join("sites.json")].into_iter().find(|p| p.exists()) {
            Some(p) => SitesFile::read(&p)?.sites,
            None => Vec::new(),
        };
        let roads = crate::roads::RoadNetwork::read(dir)?;
        let clearings = Some(Clearings::new(&sites, roads.as_ref(), &ClearingValues::default())).filter(|c| !c.is_empty());
        let kept: Vec<_> = tiles.stamps().map_or(&[][..], |s| &s.set().stamps).iter().filter(|s| !crate::water_beds::is_bed(s)).cloned().collect();
        let kept = (!kept.is_empty()).then(|| StampIndex::new(StampSet { stamps: kept }));
        let file = SpeciesFile::parse_toml(&std::fs::read_to_string(dir.join(SPECIES_FILE))?)?;
        let (x0, y1) = (g.origin_m[0], g.origin_m[1]);
        let rect = [x0, y1 - (g.h - 1) as f64 * g.spacing_m, x0 + (g.w - 1) as f64 * g.spacing_m, y1];
        Ok(Self { tiles, geology, fields, water, clearings, kept, worked: LandUse::read(dir)?, file, rect })
    }

    /// Off the map, stamped or cleared.
    fn excluded(&self, x: f64, y: f64) -> bool {
        let r = self.rect;
        !(x >= r[0] && x < r[2] && y >= r[1] && y < r[3])
            || self.kept.as_ref().and_then(|s| s.sample(x, y)).is_some_and(|(_, w)| w > 0.0)
            || self.clearings.as_ref().is_some_and(|c| c.contains(x, y))
            || self.worked.as_ref().and_then(|w| w.cover_at(x, y)).is_some_and(|c| c.clear)
    }

    /// Whether wild plant `c` is one its land's farmers left standing (a pasture keeps few trees and shrubs).
    fn left_standing(&self, c: &Candidate, seed: u64) -> bool {
        let trees = self.worked.as_ref().and_then(|w| w.cover_at(c.pos[0], c.pos[1])).map_or(1.0, |c| c.trees);
        c.key.layer == Layer::Ground || trees >= 1.0 || crate::scatter::budget_rank(seed ^ PASTURE_SALT, &c.key) < trees
    }

    fn inputs(&self, dir: &Path, prm: &Params, exclude: Option<&Exclusion<'_>>) -> Result<String> {
        let mut h = InputsHash::new();
        h.value("world.version", f64::from(VERSION))
            .guide(self.tiles.guide())
            .fields(&self.fields)
            .seed(prm.seed)
            .value("tile_m", prm.tile_m)
            .value("water_margin_m", prm.water_margin_m)
            .bytes("tiles.filter", format!("{:?}", self.tiles.params()).as_bytes())
            .bytes("tiles.settings", format!("{:?}", self.tiles.settings()).as_bytes())
            .bytes("clearing.values", format!("{:?}", ClearingValues::default()).as_bytes())
            // The declared defaults a file may leave out.
            .bytes("species", format!("{:?}", self.file).as_bytes());
        match exclude {
            Some(e) => h.bytes("exclude", e.digest),
            None => h.bytes("exclude.none", &[]),
        };
        for name in INPUT_FILES {
            match std::fs::read(dir.join(name)) {
                Ok(b) => h.bytes(&format!("file {name}"), &b),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => h.bytes(&format!("absent {name}"), &[]),
                Err(e) => return Err(e.into()),
            };
        }
        Ok(h.finish())
    }

    /// Calibration, then every layer over every tile.
    fn passes(&self, prm: &Params, exclude: Option<&Exclusion<'_>>) -> Result<(LayerWinners, Calibration, [f64; 2])> {
        let names = self.fields.class_names();
        let suit: Vec<Suitability> = self.file.species.iter().map(|s| Suitability::new(s, names)).collect();
        let canopy: Vec<Suitability> =
            self.file.species.iter().filter(|s| s.layer == Layer::Canopy).map(|s| Suitability::new(s, names)).collect();
        let rock_rules = RockRules {
            file: &self.file,
            values: RockValues::from_declared(&self.file.declared)?,
            seed: prm.seed,
            tile_m: prm.tile_m,
            prior: None,
        };
        // No source to learn a region's density from: every species at its authored intensity.
        let prior = |_: usize, _: f64, _: f64| 1.0;
        let height = |x: f64, y: f64| self.height_m(x, y);
        let excluded = |x: f64, y: f64| self.excluded(x, y) || exclude.is_some_and(|e| (e.contains)(x, y));
        let stand = StandRules { values: &self.file.values, seed: prm.seed, canopy: &canopy };
        let none = CanopyTargets::uncalibrated(&self.file, names);
        let mut rules = CandidateRules {
            file: &self.file,
            suitability: &suit,
            seed: prm.seed,
            tile_m: prm.tile_m,
            prior: &prior,
            water: &self.water,
            height: &height,
            rocks: Some(RockLayer { rules: &rock_rules, ground: self }),
            canopy: &none,
        };
        let t0 = Instant::now();
        let census = scatter_calib::census(&rules, &stand, &self.fields, &excluded, self.rect);
        let cal = scatter_calib::calibrate(&rules, &stand, &self.fields, &excluded, &census);
        let t1 = Instant::now();
        let targets = cal.targets();
        rules.canopy = &targets;
        let mut won = rules.run_tiles(&self.fields, &stand, &excluded, &rules.tiles(self.rect));
        won.plants.retain(|c| self.left_standing(c, prm.seed));
        Ok((won, cal, [(t1 - t0).as_secs_f64(), t1.elapsed().as_secs_f64()]))
    }
}

impl RockGround for Folder {
    fn height_m(&self, x: f64, y: f64) -> f64 {
        // Engine z runs south.
        f64::from(self.tiles.height(x, -y, 0))
    }
    fn slope_aspect_deg(&self, x: f64, y: f64) -> (f64, f64) {
        let s = self.fields.sample(x, y);
        (s.slope_deg, s.aspect_deg)
    }
    fn cliff(&self, x: f64, y: f64) -> bool {
        self.geology.cliff_at(x, y)
    }
    fn unit(&self, x: f64, y: f64) -> Option<&str> {
        self.geology.unit_at(x, y)
    }
    fn altitude_m(&self, x: f64, y: f64) -> f64 {
        self.height_m(x, y) - self.tiles.guide().sea_level_m
    }
    fn water_distance_m(&self, x: f64, y: f64, cap: f64) -> f64 {
        let sea = self.fields.sample(x, y).water_distance_m;
        self.water.distance_within_m(x, y, sea.min(cap)).unwrap_or(sea)
    }
}

/// One climate class's trees.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct ClassStats {
    pub land_ha: f64,
    /// Asked for and kept (whole land of the class), stems per ha.
    pub target_per_ha: f64,
    pub canopy_per_ha: f64,
    pub understorey_per_ha: f64,
    pub ground_per_ha: f64,
    /// The crowns do not fit the target (the calibration's flag).
    pub ceiling: bool,
    /// Share of 32 m plots without a tree.
    pub open_share: f64,
    /// Canopy species by share of the class's trees.
    pub mix: BTreeMap<String, f64>,
}

/// One rock context.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct RockStats {
    pub count: usize,
    pub per_ha: f64,
    /// Longest axis: p10, p50, p90, p99, max, m.
    pub size_m: [f64; 5],
    /// Rocks per size tier, largest first; empty without tiers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tiers: Vec<usize>,
}

/// Measured counts of a product (a function of the folder alone).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct ScatterStats {
    pub land_ha: f64,
    pub classes: BTreeMap<String, ClassStats>,
    pub rocks: BTreeMap<String, RockStats>,
    /// Rocks per ha of each rock unit's land.
    pub rock_units_per_ha: BTreeMap<String, f64>,
    pub species: BTreeMap<String, usize>,
    /// The species file's and the calibration's own notes (targets the crowns or the climate do not allow).
    pub warnings: Vec<String>,
}

/// Three decimals: stable text, no false precision.
fn r3(v: f64) -> f64 {
    (v * 1e3).round() / 1e3
}

fn measure(f: &Folder, won: &LayerWinners, cal: &Calibration, exclude: Option<&Exclusion<'_>>) -> ScatterStats {
    let names = f.fields.class_names();
    let class = |x: f64, y: f64| f.fields.sample(x, y).class.map(usize::from).filter(|&c| c < names.len());
    let g = f.tiles.guide();
    let cell_ha = g.spacing_m * g.spacing_m / M2_PER_HA;
    let mut land = vec![0.0; names.len()];
    let mut unit_land: BTreeMap<&str, f64> = BTreeMap::new();
    for (i, &z) in g.heights.iter().enumerate() {
        let (x, y) = (g.origin_m[0] + (i % g.w) as f64 * g.spacing_m, g.origin_m[1] - (i / g.w) as f64 * g.spacing_m);
        if f.water.wet(x, y, f64::from(z)) || f.excluded(x, y) || exclude.is_some_and(|e| (e.contains)(x, y)) {
            continue;
        }
        if let Some(c) = class(x, y) {
            land[c] += cell_ha;
        }
        if let Some(u) = f.geology.unit_at(x, y) {
            *unit_land.entry(u).or_default() += cell_ha;
        }
    }
    let mut stems = vec![[0usize; 3]; names.len()];
    let mut mix_n: Vec<BTreeMap<&str, usize>> = vec![BTreeMap::new(); names.len()];
    let mut out = ScatterStats { land_ha: r3(land.iter().sum()), ..Default::default() };
    out.warnings = f.file.warnings();
    out.warnings.extend(cal.warnings.iter().cloned());
    for s in &f.file.species {
        out.species.insert(s.name.clone(), 0);
    }
    let plot = |p: [f64; 2]| ((p[0] / PLOT_M).floor() as i64, (p[1] / PLOT_M).floor() as i64);
    let mut treed = std::collections::HashSet::new();
    for c in &won.plants {
        let name = f.file.species[c.key.species as usize].name.as_str();
        *out.species.entry(name.to_owned()).or_default() += 1;
        if c.key.layer == Layer::Canopy {
            treed.insert(plot(c.pos));
        }
        let Some(k) = class(c.pos[0], c.pos[1]) else { continue };
        stems[k][c.key.layer as usize] += 1;
        if c.key.layer == Layer::Canopy {
            *mix_n[k].entry(name).or_default() += 1;
        }
    }
    let mut plots = vec![[0usize; 2]; names.len()];
    let [x0, y0, x1, y1] = f.rect;
    let (lo, hi) = (plot([x0, y0]), plot([x1, y1]));
    for py in lo.1..hi.1 {
        for px in lo.0..hi.0 {
            let (x, y) = ((px as f64 + 0.5) * PLOT_M, (py as f64 + 0.5) * PLOT_M);
            if let Some(k) = class(x, y).filter(|_| !f.excluded(x, y) && !f.water.wet(x, y, f.height_m(x, y))) {
                plots[k][0] += 1;
                plots[k][1] += usize::from(!treed.contains(&(px, py)));
            }
        }
    }
    for (k, name) in names.iter().enumerate().filter(|&(k, _)| land[k] > 0.0) {
        let c = cal.classes.iter().find(|c| &c.name == name);
        let [canopy, under, ground] = stems[k].map(|n| r3(n as f64 / land[k]));
        out.classes.insert(name.clone(), ClassStats {
            land_ha: r3(land[k]),
            target_per_ha: c.map_or(0.0, |c| c.stems_per_ha),
            canopy_per_ha: canopy,
            understorey_per_ha: under,
            ground_per_ha: ground,
            ceiling: c.is_some_and(|c| c.ceiling),
            open_share: r3(plots[k][1] as f64 / plots[k][0].max(1) as f64),
            mix: mix_n[k].iter().map(|(n, &v)| ((*n).to_owned(), r3(v as f64 / stems[k][0].max(1) as f64))).collect(),
        });
    }
    for (context, name) in [(RockContext::Talus, "talus"), (RockContext::Outcrop, "outcrop"), (RockContext::Field, "field")] {
        let mut s: Vec<f64> = won.rocks.iter().filter(|r| r.key.context == context).map(|r| r.size_m).collect();
        let size_m = [0.1, 0.5, 0.9, 0.99, 1.0].map(|q| r3(super::quantile(&mut s, q)));
        let mut tiers = Vec::new();
        if let Some(row) = f.file.rocks.get(&context) {
            tiers = vec![0; row.tiers.len()];
            for t in won.rocks.iter().filter(|r| r.key.context == context).filter_map(|r| tier_at(&f.file, f, r)) {
                tiers[t] += 1;
            }
        }
        out.rocks.insert(name.into(), RockStats { count: s.len(), per_ha: r3(s.len() as f64 / out.land_ha.max(1e-9)), size_m, tiers });
    }
    for (u, ha) in unit_land {
        let n = won.rocks.iter().filter(|r| f.geology.unit_at(r.pos[0], r.pos[1]) == Some(u)).count();
        out.rock_units_per_ha.insert(u.to_owned(), r3(n as f64 / ha));
    }
    out
}

/// What [`bake`] did.
#[derive(Debug, Clone)]
pub struct Baked {
    /// The product was there, of these inputs.
    pub reused: bool,
    pub stats: ScatterStats,
    /// (stage, s): calibration and passes 0 when read.
    pub times_s: [(&'static str, f64); 3],
}

/// Places the rocks and plants of the world folder `dir` with the world seed `seed`, and writes `scatter/` (or reads
/// it when it is of the same inputs). `exclude`: ground to keep free besides the folder's own water and clearings.
///
/// # Errors
/// A product of the folder that is missing, unreadable or on another grid, or a species file that does not hold.
pub fn bake(dir: &Path, seed: u64, exclude: Option<&Exclusion<'_>>) -> Result<Baked> {
    let start = Instant::now();
    let prm = Params { seed: scatter_seed(seed), ..Params::default() };
    let f = Folder::open(dir, &prm)?;
    let inputs = f.inputs(dir, &prm, exclude)?;
    // A damaged product of these inputs is built again, like a stale one.
    if let (Ok(Some(won)), Ok(mut cal)) = (scatter_product::cached(dir, &inputs), Calibration::read(dir)) {
        cal.warnings = warnings(&cal);
        let stats = measure(&f, &won, &cal, exclude);
        return Ok(Baked { reused: true, stats, times_s: [("calibrate", 0.0), ("place", 0.0), ("scatter io", start.elapsed().as_secs_f64())] });
    }
    let (won, mut cal, [a, b]) = f.passes(&prm, exclude)?;
    cal.write(dir)?;
    scatter_product::write(dir, &inputs, &won)?;
    cal.warnings = warnings(&cal);
    let stats = measure(&f, &won, &cal, exclude);
    Ok(Baked { reused: false, stats, times_s: [("calibrate", a), ("place", b), ("scatter io", start.elapsed().as_secs_f64() - a - b)] })
}

/// The notes of a calibration, from what its file keeps (so a read gives the same ones).
fn warnings(cal: &Calibration) -> Vec<String> {
    cal.classes
        .iter()
        .filter(|c| c.area_ha > 0.0 && (c.ceiling || c.low_weight))
        .map(|c| {
            let why = if c.low_weight { "too little suitable ground" } else { "the crowns do not fit" };
            format!("{}: {:.0} of {:.0} stems/ha, {why}", c.name, c.reached_per_ha, c.stems_per_ha)
        })
        .collect()
}

/// Where a walk through the world of folder `dir` starts (`world.json` `start_m`: x east, y north, the guide's height,
/// m); `None` when the recipe names no start or the folder has no `world.json`.
///
/// # Errors
/// A `world.json` that does not read.
pub fn start_m(dir: &Path) -> Result<Option<[f64; 3]>> {
    Ok(world_json(dir)?.map(|w| serde_json::from_value(w["start_m"].clone())).transpose()?.flatten())
}

/// The seed folder `dir` was made with; `None` without a `world.json`.
///
/// # Errors
/// As [`start_m`].
pub fn seed(dir: &Path) -> Result<Option<u64>> {
    Ok(world_json(dir)?.and_then(|w| w["seed"].as_u64()))
}

/// The name of the world in folder `dir`; `None` without a `world.json`.
///
/// # Errors
/// As [`start_m`].
pub fn name(dir: &Path) -> Result<Option<String>> {
    Ok(world_json(dir)?.and_then(|w| w["name"].as_str().map(str::to_owned)))
}

fn world_json(dir: &Path) -> Result<Option<serde_json::Value>> {
    match std::fs::read_to_string(dir.join("world.json")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        t => Ok(Some(serde_json::from_str(&t?)?)),
    }
}

/// One placed plant, guide frame (x east, y north, z up, m).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plant {
    pub key: CandidateKey,
    /// Index in [`WorldScatter::file`]'s species.
    pub species: u32,
    /// Height, m.
    pub size_m: f64,
    /// Crown radius; of a model, its reach.
    pub crown_m: f64,
    /// Its base; of a model, the model's origin.
    pub pos: [f64; 3],
    pub yaw_rad: f64,
    pub up: [f64; 3],
    /// 64 hashed bits of its own (which variant).
    pub variant: u64,
    /// `None`: the species' stand-in.
    pub model: Option<PlantModel>,
}

/// What a placed rock is.
#[derive(Debug, Clone, PartialEq)]
pub enum RockMesh {
    /// Rock library class; the reader takes `variant` modulo its variants.
    Class { class: String, variant: u64 },
    /// A model of [`WorldScatter::models`], at a uniform scale.
    Model { model: String, scale: f64 },
}

/// One placed rock, guide frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Rock {
    pub key: RockKey,
    pub mesh: RockMesh,
    /// Longest axis, m.
    pub size_m: f64,
    /// Of a library rock on the ground (the reader sinks the mesh by `sink`); of a model, its origin.
    pub pos: [f64; 3],
    pub yaw_rad: f64,
    pub up: [f64; 3],
    /// Share of the mesh's short axis below the ground.
    pub sink: f64,
}

/// Instances per budget group (rocks, canopy, understorey, ground plants): what the load cut takes from a bake.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CutCounts {
    /// In the product.
    pub baked: [usize; 4],
    /// Left by the stand cap and `scatter.budget`; the rocks of a `keep` tier always.
    pub kept: [usize; 4],
    /// Of those kept, the ones within the full radius of the focus, kept whatever the budget says.
    pub inside: [usize; 4],
}

/// A world folder's `scatter/` product, ready to pose.
pub struct WorldScatter {
    pub won: LayerWinners,
    folder: Folder,
    models: Models,
}

impl WorldScatter {
    /// Reads the product of `dir` (written by [`bake`]).
    ///
    /// # Errors
    /// No product, or a file that does not hold.
    pub fn load(dir: &Path) -> Result<Self> {
        let folder = Folder::open(dir, &Params::default())?;
        let won = scatter_product::read(dir)?.1;
        if won.plants.iter().any(|c| c.key.species as usize >= folder.file.species.len()) {
            return Err(Error::Invalid("scatter: the product names a species the file does not have".into()));
        }
        Ok(Self { won, folder, models: Models::default() })
    }

    /// The same product posed on the ground of filter values `prm` (a viewer that shows the world with others than the
    /// folder's own: plants stand on the ground that is drawn).
    #[must_use]
    pub fn on_ground_of(mut self, prm: crate::filter::FilterParams) -> Self {
        self.folder.tiles = self.folder.tiles.with_params(prm);
        self
    }

    /// The shown ground at a guide point, m.
    #[must_use]
    pub fn ground_m(&self, x: f64, y: f64) -> f64 {
        self.folder.height_m(x, y)
    }

    /// The worked land, when the folder has some.
    #[must_use]
    pub fn worked(&self) -> Option<&LandUse> {
        self.folder.worked.as_ref()
    }

    /// Water, a place or a road is here: no crop and no wall.
    #[must_use]
    pub fn taken(&self, x: f64, y: f64) -> bool {
        self.folder.water.wet(x, y, self.folder.height_m(x, y)) || self.folder.clearings.as_ref().is_some_and(|c| c.contains(x, y))
    }

    /// The water the passes kept clear of.
    #[must_use]
    pub fn water(&self) -> &WaterMask {
        &self.folder.water
    }

    #[must_use]
    pub fn file(&self) -> &SpeciesFile {
        &self.folder.file
    }

    pub(super) fn file_mut(&mut self) -> &mut SpeciesFile {
        &mut self.folder.file
    }

    /// The game's models it uses ([`WorldScatter::with_models`]); none until then.
    #[must_use]
    pub fn models(&self) -> &Models {
        &self.models
    }

    pub(super) fn models_mut(&mut self) -> &mut Models {
        &mut self.models
    }

    /// Plant `c`'s pose.
    #[must_use]
    pub fn plant(&self, c: &Candidate) -> Plant {
        let k = &c.key;
        let parts = [k.layer as u64, u64::from(k.species), k.tile.0 as u64, k.tile.1 as u64, u64::from(k.parent), u64::from(k.offspring)];
        let h = parts.iter().fold(mix(c.tiebreak ^ POSE_SALT), |h, &p| mix(h ^ p));
        let sp = &self.folder.file.species[k.species as usize];
        let [x, y] = c.pos;
        let (slope, aspect) = self.folder.slope_aspect_deg(x, y);
        let n = normal_of(slope, aspect);
        let a = sp.align;
        let up = tilted(norm3([a * n[0], a * n[1], 1.0 - a + a * n[2]]), unit(mix(h ^ 2)) * sp.tilt_jitter_deg, unit(mix(h ^ 3)));
        let variant = mix(h ^ 4);
        let model = self.models.plant(k.species, c.size_m, variant);
        Plant {
            key: *k,
            species: k.species,
            size_m: c.size_m,
            crown_m: model.map_or(c.crown_m, |m| m.reach_m),
            pos: [x, y, self.folder.height_m(x, y) + sp.offset_m + model.map_or(0.0, |m| m.lift_m)],
            yaw_rad: unit(mix(h ^ 1)) * std::f64::consts::TAU,
            up,
            variant,
            model,
        }
    }

    /// Rock `c`'s class and pose; `None` when its unit lists nothing that fits it, or a model
    /// [`WorldScatter::models`] does not have.
    #[must_use]
    pub fn rock(&self, prm: &Params, c: &RockCandidate) -> Option<Rock> {
        let p = pick(&self.folder.file, prm, &self.folder, c)?;
        let ground = self.folder.height_m(c.pos[0], c.pos[1]);
        let (mesh, z) = match p.entry {
            RockEntry::Class { class, .. } => (RockMesh::Class { class: class.clone(), variant: p.variant }, ground),
            RockEntry::Model { model, .. } => {
                let f = &self.models.named(model)?.facts;
                let lift = f.lift_m.unwrap_or(-f.foot_m - p.sink * (f.top_m - f.foot_m));
                (RockMesh::Model { model: model.clone(), scale: p.scale }, ground + lift * p.scale)
            }
        };
        Some(Rock {
            key: c.key,
            mesh,
            size_m: c.size_m,
            pos: [c.pos[0], c.pos[1], z],
            yaw_rad: p.yaw_rad,
            up: p.up,
            sink: p.sink,
        })
    }

    /// Everything `prm`'s load values keep (stand cap, full radius, `scatter.budget`), posed, and the counts of that cut.
    #[must_use]
    pub fn place(&self, prm: &Params) -> (Vec<Plant>, Vec<Rock>, CutCounts) {
        let cut = budget_cut_load(&self.won, prm, Some((&self.folder.file, &self.folder)));
        let rocks = cut.rocks.iter().filter(|k| **k).count();
        let mut n = CutCounts { baked: [self.won.rocks.len(), 0, 0, 0], kept: [rocks, 0, 0, 0], inside: cut.inside };
        for (c, k) in self.won.plants.iter().zip(&cut.plants) {
            let group = 1 + c.key.layer as usize;
            n.baked[group] += 1;
            n.kept[group] += usize::from(*k);
        }
        let plants = self.won.plants.iter().zip(cut.plants).filter(|(_, k)| *k).map(|(c, _)| self.plant(c)).collect();
        let rocks = self.won.rocks.iter().zip(cut.rocks).filter(|(_, k)| *k).filter_map(|(c, _)| self.rock(prm, c)).collect();
        (plants, rocks, n)
    }

    /// [`WorldScatter::place`] with `prm.start_clear_m` of free ground round `start` (x, y): a crown or a block that
    /// reaches into it is left out, whatever the bake put there (the counts are the cut's, before that).
    #[must_use]
    pub fn place_from(&self, prm: &Params, start: Option<[f64; 2]>) -> (Vec<Plant>, Vec<Rock>, CutCounts) {
        let (mut plants, mut rocks, n) = self.place(prm);
        if let Some(s) = start {
            let free = |p: [f64; 3], r: f64| (p[0] - s[0]).hypot(p[1] - s[1]) >= r + prm.start_clear_m;
            plants.retain(|p| free(p.pos, p.crown_m));
            rocks.retain(|r| free(r.pos, r.size_m / 2.0));
        }
        (plants, rocks, n)
    }
}

/// [`bake`] on a finished world folder (its `world.json` gives the seed), whose file hashes and counts it then
/// brings up to date: run it after water or roads were added.
///
/// # Errors
/// As [`bake`]; a folder without `world.json`.
pub fn rebake(dir: &Path, exclude: Option<&Exclusion<'_>>) -> Result<Baked> {
    let path = dir.join("world.json");
    let mut w: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    let seed = w["seed"].as_u64().ok_or_else(|| Error::Invalid("world.json: no seed".into()))?;
    let baked = bake(dir, seed, exclude)?;
    let mut names: Vec<String> = w["files"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    names.extend(super::product_files(dir, scatter_product::DIR, scatter_calib::FILE)?);
    names.push(SPECIES_FILE.into());
    // What other tools brought in since the bake: water, places, roads, pads.
    names.extend(LATER_FILES.iter().filter(|n| dir.join(n).exists()).map(|n| (*n).to_owned()));
    let (files, hash) = super::hash_files(dir, names)?;
    w["files"] = serde_json::to_value(files)?;
    w["hash"] = hash.into();
    w["stats"]["scatter"] = serde_json::to_value(&baked.stats)?;
    if let Some(s) = dry_start(dir, &w)? {
        w["start_m"] = serde_json::to_value(s)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&w)?)?;
    Ok(baked)
}

/// The start of a world whose water or roads came in after it was chosen: the nearest dry, gentle, open sample of the
/// guide to the old one; `None` without a start.
fn dry_start(dir: &Path, w: &serde_json::Value) -> Result<Option<[f64; 3]>> {
    let Some([x, y, _]) = serde_json::from_value::<Option<[f64; 3]>>(w["start_m"].clone())? else { return Ok(None) };
    let f = Folder::open(dir, &Params::default())?;
    let g = f.tiles.guide();
    let r = super::recipe::WorldRecipe::parse_toml(&std::fs::read_to_string(dir.join("recipe.toml"))?)?;
    let sets: Vec<(String, f64)> = serde_json::from_value(w["set"].clone()).unwrap_or_default();
    let max = super::WorldValues::from_declared(&r.declared("world", super::declared_defaults(), &sets)?).start_slope_deg;
    let at = |i: usize| [g.origin_m[0] + (i % g.w) as f64 * g.spacing_m, g.origin_m[1] - (i / g.w) as f64 * g.spacing_m];
    let far = |i: usize| (at(i)[0] - x).hypot(at(i)[1] - y);
    let good = |i: usize| {
        let ([x, y], z) = (at(i), f64::from(g.heights[i]));
        !f.water.wet(x, y, z) && f.fields.sample(x, y).slope_deg <= max && f.water.distance_within_m(x, y, g.spacing_m).is_none()
    };
    let mut near: Vec<usize> = (0..g.heights.len()).collect();
    near.sort_by(|&a, &b| far(a).total_cmp(&far(b)).then(a.cmp(&b)));
    Ok(near.into_iter().find(|&i| good(i)).map(|i| [at(i)[0], at(i)[1], f64::from(g.heights[i])]))
}

/// The counts as text.
#[must_use]
pub fn summary(s: &ScatterStats) -> String {
    use std::fmt::Write as _;
    let mut o = format!("land {:.0} ha\n{:<22}{:>8}{:>8}{:>8}{:>8}{:>8}{:>7}  trees\n", s.land_ha, "class", "ha", "target", "canopy", "under", "ground", "open");
    for (n, c) in &s.classes {
        let mut m: Vec<_> = c.mix.iter().collect();
        m.sort_by(|a, b| b.1.total_cmp(a.1));
        let m: Vec<String> = m.iter().map(|(k, v)| format!("{k} {:.0}%", *v * 100.0)).collect();
        let _ = writeln!(o, "{n:<22}{:>8.0}{:>8.0}{:>8.1}{:>8.1}{:>8.1}{:>6.0}%  {}{}", c.land_ha, c.target_per_ha, c.canopy_per_ha, c.understorey_per_ha, c.ground_per_ha, c.open_share * 100.0, m.join(", "), if c.ceiling { " [crown ceiling]" } else { "" });
    }
    for (n, r) in &s.rocks {
        let tiers = if r.tiers.is_empty() { String::new() } else { format!("  per size tier {:?}", r.tiers) };
        let _ = writeln!(o, "rocks {n:<8}{:>9} {:>7.2}/ha  size p10 {:.2} p50 {:.2} p90 {:.2} p99 {:.2} max {:.2} m{tiers}", r.count, r.per_ha, r.size_m[0], r.size_m[1], r.size_m[2], r.size_m[3], r.size_m[4]);
    }
    let _ = writeln!(o, "rocks/ha by unit {:?}\nplants {:?}", s.rock_units_per_ha, s.species);
    for w in &s.warnings {
        let _ = writeln!(o, "note: {w}");
    }
    o
}

#[cfg(test)]
#[path = "tests_scatter.rs"]
mod tests;
