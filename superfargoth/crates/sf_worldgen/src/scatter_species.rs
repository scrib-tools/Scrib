//! Scatter v2 species file (spec `worldgen-scatter.md` "Adapter data" and "Tunables"; slice WG-E2a).
//!
//! A TOML file with six parts:
//!
//! - `[params]`: the scatter-wide v2 values (stand mosaic, edge band, competition, light, caps), each a
//!   `{ v, unit, min, max, source }` entry of a name declared in [`declared`]; a name left out keeps its declared
//!   default, an unknown name is refused.
//! - `[columns]`: unit, range and source of every species column the rows use (the climate file's
//!   `[override_columns]` pattern). A column's unit is fixed ([`SPECIES_COLUMNS`]); the range of a numeric column
//!   must lie inside its declared one ([`species_declared`]); a hat column's range bounds all four hat values.
//! - `[classes."<class name>"]`: canopy stems per hectare of one biome class (`stems_per_ha`, a full entry); a
//!   class left out keeps its default ([`class_defaults`]). Optional `size_max_m` (a full entry, m, 1-40): the cap
//!   of the canopy size mark in that class (spec "Counts per biome class", "Ceiling"; unset = the rows' range).
//! - `[[species]]`: one row per species: `name`, `layer` (`canopy`, `understorey`, `ground`), optional `model`,
//!   `size_law` (`reverse_j`, `weibull`), optional `classes`, numeric column values and hats
//!   (`hat_<driver> = [e_min, i_min, i_max, e_max]`). A value is allowed only in a declared column and must lie in
//!   its range; a numeric value left out takes the column's declared default, which must then lie in the file's
//!   range when the column is declared. A hat left out is open (no constraint on that driver).
//!
//! - `[rocks.<context>]` (`talus`, `outcrop`, `field`; slice WG-E3a): the row of one rock context: `size_min_m`
//!   and `size_max_m` (longest axis, required, checked in the species columns of those names), optional
//!   `sink_small`, `sink_large`, `align` (resolved as species values are). Instead of the two sizes, a list of size
//!   tiers `[[rocks.<context>.tier]]`, largest first: the first is the one leading rock of a group, the others the
//!   stones round it. Each has `size_m = [min, max]` (checked in the columns `size_min_m` and `size_max_m`); a
//!   follower also `count_mean`, `ring = [near, far]` (the gap between the edges of the two rocks, in radii of the
//!   leading one) and `downslope` (the share of the stones above it that lie below it instead). Tiers may not overlap.
//!   `keep = true` on any tier: the placement budget never cuts its rocks, at whatever count.
//!   `[rocks.outcrop]` may have `hat_slope_deg`: the slopes a leading rock and its group stand on.
//! - `[rock_units."<unit>"]`: one rock unit (a geology unit name of the adapter): optional `field_stone_per_ha`,
//!   `rockfall`, `size_scale` (every size of the unit's rocks times this), and per context (`talus`, `outcrop`, `field`) a list of weighted entries,
//!   `{ kind = "class", class, weight }` (a library class by name) or
//!   `{ kind = "model", model, axis_m, scale_min, scale_max, weight }` (a pack model with its longest axis and
//!   allowed scale range). Weights are finite and positive. An entry may say where it belongs ([`EntryPlace`]):
//!   `hat_water_distance_m`, `hat_slope_deg`, `hat_altitude_m` (multiply the weight at the rock's own point) and
//!   `size_m = [min, max]`, the longest axis BEFORE the unit's `size_scale`, as the tiers' `size_m` are (so a tier's
//!   numbers pick its rocks in every unit). Entries of one context differ in name or in place.
//! - `[rock_regimes]` (slice RG-9j, `rockgen.md` "(e) Typology"): weathering regimes, `"<climate class>" =
//!   "<regime>"`, each class one of the file's classes. The framework's map for its own class table is
//!   `rock_regimes.toml` ([`default_rock_regimes`]); a game on that table copies it. No table: no regime anywhere.
//! - `[rock_units."<unit>".regime."<regime>"]`: a unit's overrides in one regime (a name `[rock_regimes]` maps
//!   to): optional `field_stone_per_ha` and per context an entry list that replaces the unit's (an empty list:
//!   none of that context in this regime).
//!
//! Canopy species share a class's stems by `(rank x suitability)^scatter.dominance` (both 1: an even mix).
//!
//! [`SpeciesFile::to_toml`] writes every value explicitly (`scatter.dominance` only when a file changes it), so a written file parses back to the same
//! [`SpeciesFile`]. Nothing here names a game: species, models and classes are the adapter's data.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::filter::Declared;
use crate::{Error, Result};

#[cfg(test)]
#[path = "tests_scatter_species.rs"]
mod tests;

/// The columns a file may declare, with their fixed units (species numeric columns, rock row and rock unit
/// columns, then the six hats).
// tunables: const (format: the column names and units of the species rows)
pub const SPECIES_COLUMNS: &[(&str, &str)] = &[
    ("parent_per_ha", "1/ha"),
    ("cluster_sigma_m", "m"),
    ("offspring_mean", "count"),
    ("background_fraction", "ratio"),
    ("rank", "ratio"),
    ("size_shape", "ratio"),
    ("size_min_m", "m"),
    ("size_max_m", "m"),
    ("crown_a_m", "m"),
    ("crown_b", "ratio"),
    ("crown_k", "ratio"),
    ("shade_tolerance", "ratio"),
    ("footprint_ratio", "ratio"),
    ("align", "ratio"),
    ("tilt_jitter_deg", "deg"),
    ("offset_m", "m"),
    ("sink_small", "ratio"),
    ("sink_large", "ratio"),
    ("field_stone_per_ha", "1/ha"),
    ("rockfall", "ratio"),
    ("size_scale", "ratio"),
    ("count_mean", "count"),
    ("ring", "ratio"),
    ("downslope", "ratio"),
    ("hat_temperature_c", "C"),
    ("hat_precipitation_mm", "mm/yr"),
    ("hat_moisture", "ratio"),
    ("hat_slope_deg", "deg"),
    ("hat_altitude_m", "m"),
    ("hat_water_distance_m", "m"),
];

/// The scatter-wide v2 values (spec "Tunables"; `tunables.md` "Definition": value, unit, range, source), then the
/// rock layer's `scatter.rock.*` values ([`crate::scatter_rocks::declared`]).
#[must_use]
pub fn declared() -> Vec<Declared> {
    let mut v = vegetation_declared();
    v.extend(crate::scatter_rocks::declared());
    v
}

// tunables: const (format: the name of a declared value)
const DOMINANCE: &str = "scatter.dominance";

/// A value newer than the bakes a file's text names, at its default: the text leaves it out.
fn is_unset(d: &Declared) -> bool {
    d.name == DOMINANCE && vegetation_declared().contains(d)
}

/// The vegetation part of [`declared`].
fn vegetation_declared() -> Vec<Declared> {
    let d = |name, v, unit, min, max, source: &str, help| Declared { name, v, unit, min, max, source: source.into(), help };
    vec![
        d("scatter.stand_wavelength_m", 250.0, "m", 50.0, 1000.0, "Guess",
          "lattice spacing of the stand mosaic's value noise D(x)"),
        d("scatter.stand_clearing_threshold", 0.35, "ratio", 0.0, 1.0, "Guess", "D below this is a clearing"),
        d("scatter.stand_sparse_threshold", 0.5, "ratio", 0.0, 1.0, "Guess",
          "D below this (and above the clearing threshold) is a sparse stand"),
        d("scatter.stand_inner_threshold", 0.7, "ratio", 0.0, 1.0, "Guess",
          "D from this up is an inner stand; between sparse and inner is the edge"),
        d("scatter.edge_band_m", 25.0, "m", 5.0, 60.0, "Guess", "width of the regrowth fringe round every clearing"),
        d("scatter.edge_size_ratio", 0.6, "ratio", 0.2, 1.0, "Guess",
          "size quantile scale in the edge band (big trees in the core)"),
        d("scatter.edge_boost", 1.0, "ratio", 0.0, 4.0, "Guess",
          "lower layers' intensity x (1 + this) in the edge band"),
        d("scatter.field_step_m", 4.0, "m", 1.0, 16.0, "Guess",
          "grid step of the clearing distance field over a tile and its halo"),
        d("scatter.competition_rounds", 3.0, "count", 1.0, 6.0, "Guess",
          "fixed rounds of the competition; round 1 is Matern II"),
        d("scatter.shade_per_crown", 1.0, "ratio", 0.2, 3.0, "Guess",
          "optical depth a canopy crown adds over the ground below it (light = exp(-sum))"),
        d("scatter.region_prior_max", 3.0, "ratio", 1.0, 10.0, "Guess",
          "upper bound of a learned region prior on parent intensity"),
        d("scatter.census_step_m", 16.0, "m", 4.0, 128.0, "Guess",
          "grid step of the class census (class land area and canopy weight mean)"),
        d("scatter.calib_area_ha", 200.0, "ha", 10.0, 2000.0, "Guess",
          "class land of the canopy calibration's pilot sample, tiles in one hashed world order"),
        d("scatter.calib_iters", 4.0, "count", 1.0, 8.0, "Guess",
          "most fixed-point steps of the canopy calibration per class"),
        d("scatter.calib_tol", 0.05, "ratio", 0.01, 0.25, "Guess",
          "calibration stops when winners per ha are this close to the class target"),
        d("scatter.calib_saturation", 0.25, "ratio", 0.0, 1.0, "Guess",
          "a raise of the competition scale by f that raises winners by less than this x f is the crown ceiling"),
        d("scatter.calib_z", 2.0, "ratio", 1.0, 3.0, "Reference(Cochran 1977 Sampling Techniques, t = 2)",
          "standard errors of the calibration's winners per ha that the sample size keeps within calib_tol"),
        d("scatter.calib_tiles_min", 30.0, "count", 10.0, 100.0,
          "Reference(Cochran 1977 Sampling Techniques, large-sample ratio variance)",
          "fewest parent tiles holding the class in the calibration's pilot sample"),
        d("scatter.calib_tiles_max", 400.0, "count", 50.0, 4000.0, "Guess",
          "most parent tiles of a class's sized calibration sample (cost bound)"),
        d("scatter.intensity_scale_max", 16.0, "ratio", 1.0, 40.0, "Guess",
          "bound of the canopy class multiplier g / m"),
        d(DOMINANCE, 1.0, "ratio", 1.0, 16.0, "Guess",
          "canopy share of a species = (rank x suitability)^this over the sum: 1 mixes evenly, higher lets the best one lead"),
    ]
}

/// The declared defaults of the numeric species columns (hats have none: a hat left out is open).
#[must_use]
pub fn species_declared() -> Vec<Declared> {
    let d = |name, v, unit, min, max, source: &str, help| Declared { name, v, unit, min, max, source: source.into(), help };
    vec![
        d("parent_per_ha", 4.0, "1/ha", 0.0, 500.0, "Guess", "cluster parents per hectare at full suitability"),
        d("cluster_sigma_m", 12.0, "m", 2.0, 40.0, "Guess", "Gaussian spread of a cluster's offspring (Thomas)"),
        d("offspring_mean", 12.0, "count", 1.0, 60.0, "Guess", "mean offspring per parent at full suitability"),
        d("background_fraction", 0.2, "ratio", 0.0, 0.5, "Guess", "share of candidates from a uniform background"),
        d("rank", 1.0, "ratio", 0.0, 1.0, "Guess", "canopy only: how a species stands against the others where both would grow"),
        d("size_shape", 1.2, "ratio", 0.5, 6.0, "Guess", "shape of the size law (reverse-J rate or Weibull k)"),
        d("size_min_m", 1.0, "m", 0.2, 40.0, "Guess", "smallest size mark (height)"),
        d("size_max_m", 10.0, "m", 0.2, 40.0, "Guess", "largest size mark (height)"),
        d("crown_a_m", 0.75, "m", 0.0, 5.0, "Reference(Brack and Wood crown width form)",
          "crown radius at zero height: r = a + b h"),
        d("crown_b", 0.2, "ratio", 0.0, 0.5, "Reference(Brack and Wood crown width form)",
          "crown radius per metre of height: r = a + b h"),
        d("crown_k", 0.8, "ratio", 0.3, 1.2, "Guess", "conflict distance R_ij = k (r_i + r_j)"),
        d("shade_tolerance", 0.3, "ratio", 0.0, 1.0, "Industry(Makowski 2019 stol form)",
          "intensity kept in full shade: x lerp(stol, 1, light)"),
        d("footprint_ratio", 0.01, "ratio", 0.0, 0.5, "Guess",
          "stem footprint radius per metre of size mark: a hard obstacle for later layers"),
        d("align", 0.0, "ratio", 0.0, 1.0, "Guess", "up axis blended toward the ground normal (0 upright)"),
        d("tilt_jitter_deg", 0.0, "deg", 0.0, 30.0, "Guess", "random tilt of the up axis"),
        d("offset_m", 0.0, "m", -5.0, 5.0, "Guess", "height above the ground per unit scale"),
    ]
}

/// The declared defaults of the rock columns: sinks of a rock row, a rock unit's values, then a size tier's (spec
/// "Tunables").
/// A rock row's `size_min_m` and `size_max_m` use the species columns of those names and are required.
#[must_use]
pub fn rock_declared() -> Vec<Declared> {
    let d = |name, v, unit, min, max, source: &str, help| Declared { name, v, unit, min, max, source: source.into(), help };
    vec![
        d("sink_small", 0.35, "ratio", 0.0, 0.6, "Guess",
          "share of the short axis sunk into the ground for the smallest rock of the row"),
        d("sink_large", 0.15, "ratio", 0.0, 0.6, "Guess",
          "share of the short axis sunk into the ground for the largest rock of the row"),
        d("field_stone_per_ha", 20.0, "1/ha", 0.0, 500.0, "Guess", "field stones per hectare of a rock unit"),
        d("rockfall", 1.0, "ratio", 0.0, 4.0, "Guess", "talus parent intensity factor of a rock unit"),
        d("size_scale", 1.0, "ratio", 0.3, 3.0, "Guess", "every rock size of a rock unit times this"),
        d("count_mean", 6.0, "count", 0.0, 60.0, "Guess", "mean stones of a size tier per leading rock"),
        d("ring", 1.0, "ratio", 0.0, 8.0, "Guess",
          "gap between a stone's edge and its leading rock's, in radii of the leading rock (left out: 0 to this)"),
        d("downslope", 0.0, "ratio", 0.0, 1.0, "Guess",
          "share of a tier's stones above the leading rock that lie below it instead (1: none above)"),
    ]
}

/// Default canopy stems per hectare per biome class (spec "Counts per biome class"; class names of the shipped
/// class table `climate_classes.toml`).
#[must_use]
pub fn class_defaults() -> Vec<(&'static str, f64)> {
    vec![
        ("desert", 0.0),
        ("cold desert", 0.0),
        ("tundra", 5.0),
        ("grassland", 5.0),
        ("shrubland", 10.0),
        ("savanna", 20.0),
        ("woodland", 60.0),
        ("taiga", 250.0),
        ("temperate forest", 150.0),
        ("seasonal forest", 150.0),
        ("temperate rainforest", 250.0),
        ("rainforest", 300.0),
    ]
}

/// Declared bounds of a class's stems per hectare.
fn class_declared(v: f64) -> Entry {
    // tunables: const (the declaration of `class.<name>.stems_per_ha`: unit 1/ha, range 0-2000, spec "Tunables")
    Entry { v, unit: "1/ha".into(), min: 0.0, max: 2000.0, source: "Guess".into(), help: String::new() }
}

/// Declared bounds of a class's canopy size cap.
fn class_size_declared(v: f64) -> Entry {
    // tunables: const (the declaration of `class.<name>.size_max_m`: unit m, range 1-40, spec "Tunables")
    Entry { v, unit: "m".into(), min: 1.0, max: 40.0, source: "Guess".into(), help: String::new() }
}

/// One `{ v, unit, min, max, source }` entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub v: f64,
    pub unit: String,
    pub min: f64,
    pub max: f64,
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub help: String,
}

/// Unit, range and source of one species column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnDecl {
    pub unit: String,
    pub min: f64,
    pub max: f64,
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub help: String,
}

/// Which layer of the passes a species belongs to (spec "Design": canopy, then understorey, then ground).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    Canopy,
    Understorey,
    Ground,
}

/// The size mark's law (spec "Design" 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeLaw {
    /// Truncated exponential in height (de Liocourt's reverse J).
    ReverseJ,
    /// Weibull of shape `size_shape`.
    Weibull,
}

/// A suitability hat `[e_min, i_min, i_max, e_max]`: 0 outside, 1 inside, linear between (spec "Design" 2).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "[f64; 4]", into = "[f64; 4]")]
pub struct Hat {
    pub e_min: f64,
    pub i_min: f64,
    pub i_max: f64,
    pub e_max: f64,
}

impl Hat {
    fn from_array(a: [f64; 4]) -> Self {
        Self { e_min: a[0], i_min: a[1], i_max: a[2], e_max: a[3] }
    }

    fn to_array(self) -> [f64; 4] {
        [self.e_min, self.i_min, self.i_max, self.e_max]
    }
}

impl From<[f64; 4]> for Hat {
    fn from(a: [f64; 4]) -> Self {
        Self::from_array(a)
    }
}

impl From<Hat> for [f64; 4] {
    fn from(h: Hat) -> Self {
        h.to_array()
    }
}

/// The six hats of a species (`None`: open, the driver doesn't constrain it).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hats {
    pub temperature_c: Option<Hat>,
    pub precipitation_mm: Option<Hat>,
    pub moisture: Option<Hat>,
    pub slope_deg: Option<Hat>,
    pub altitude_m: Option<Hat>,
    pub water_distance_m: Option<Hat>,
}

/// One species row with every numeric value resolved (given or declared default).
#[derive(Clone, PartialEq)]
pub struct Species {
    pub name: String,
    pub layer: Layer,
    pub model: Option<String>,
    pub size_law: SizeLaw,
    /// Biome classes the species lives in; empty = any.
    pub classes: Vec<String>,
    pub parent_per_ha: f64,
    pub cluster_sigma_m: f64,
    pub offspring_mean: f64,
    pub background_fraction: f64,
    /// Canopy only: factor of its suitability in the canopy share ([`ScatterValues::dominance`]).
    pub rank: f64,
    pub size_shape: f64,
    pub size_min_m: f64,
    pub size_max_m: f64,
    pub crown_a_m: f64,
    pub crown_b: f64,
    pub crown_k: f64,
    pub shade_tolerance: f64,
    /// Stem footprint radius per metre of size mark (a hard obstacle for later layers).
    pub footprint_ratio: f64,
    pub align: f64,
    pub tilt_jitter_deg: f64,
    pub offset_m: f64,
    pub hats: Hats,
    /// How a stand-in is drawn ([`crate::standin`]); `None` = the layer's.
    pub look: Option<crate::standin::StandinLook>,
}

/// As [`RockRow`]'s: a species of the default rank prints as it did before there was one.
impl std::fmt::Debug for Species {
    #[allow(clippy::float_cmp)] // exact: the default itself
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            name, layer, model, size_law, classes, parent_per_ha, cluster_sigma_m, offspring_mean,
            background_fraction, size_shape, size_min_m, size_max_m, crown_a_m, crown_b, crown_k,
            shade_tolerance, footprint_ratio, align, tilt_jitter_deg, offset_m, hats, look, rank,
        } = self;
        let mut d = f.debug_struct("Species");
        d.field("name", name).field("layer", layer).field("model", model).field("size_law", size_law);
        d.field("classes", classes).field("parent_per_ha", parent_per_ha).field("cluster_sigma_m", cluster_sigma_m);
        d.field("offspring_mean", offspring_mean).field("background_fraction", background_fraction);
        d.field("size_shape", size_shape).field("size_min_m", size_min_m).field("size_max_m", size_max_m);
        d.field("crown_a_m", crown_a_m).field("crown_b", crown_b).field("crown_k", crown_k);
        d.field("shade_tolerance", shade_tolerance).field("footprint_ratio", footprint_ratio).field("align", align);
        d.field("tilt_jitter_deg", tilt_jitter_deg).field("offset_m", offset_m).field("hats", hats);
        d.field("look", look);
        if *rank != 1.0 {
            d.field("rank", rank);
        }
        d.finish()
    }
}

/// The scatter-wide v2 values (see [`declared`] for units and meaning).
#[derive(Clone, Copy, PartialEq)]
pub struct ScatterValues {
    pub stand_wavelength_m: f64,
    pub stand_clearing_threshold: f64,
    pub stand_sparse_threshold: f64,
    pub stand_inner_threshold: f64,
    pub edge_band_m: f64,
    pub edge_size_ratio: f64,
    pub edge_boost: f64,
    pub field_step_m: f64,
    pub competition_rounds: u32,
    pub shade_per_crown: f64,
    pub region_prior_max: f64,
    pub census_step_m: f64,
    pub calib_area_ha: f64,
    pub calib_iters: u32,
    pub calib_tol: f64,
    pub calib_saturation: f64,
    pub calib_z: f64,
    pub calib_tiles_min: u32,
    pub calib_tiles_max: u32,
    pub intensity_scale_max: f64,
    pub dominance: f64,
}

/// As [`RockRow`]'s: the default dominance is left out.
impl std::fmt::Debug for ScatterValues {
    #[allow(clippy::float_cmp)] // exact: the default itself
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            stand_wavelength_m, stand_clearing_threshold, stand_sparse_threshold, stand_inner_threshold,
            edge_band_m, edge_size_ratio, edge_boost, field_step_m, competition_rounds, shade_per_crown,
            region_prior_max, census_step_m, calib_area_ha, calib_iters, calib_tol, calib_saturation,
            calib_z, calib_tiles_min, calib_tiles_max, intensity_scale_max, dominance,
        } = self;
        let mut d = f.debug_struct("ScatterValues");
        d.field("stand_wavelength_m", stand_wavelength_m).field("stand_clearing_threshold", stand_clearing_threshold);
        d.field("stand_sparse_threshold", stand_sparse_threshold);
        d.field("stand_inner_threshold", stand_inner_threshold).field("edge_band_m", edge_band_m);
        d.field("edge_size_ratio", edge_size_ratio).field("edge_boost", edge_boost);
        d.field("field_step_m", field_step_m).field("competition_rounds", competition_rounds);
        d.field("shade_per_crown", shade_per_crown).field("region_prior_max", region_prior_max);
        d.field("census_step_m", census_step_m).field("calib_area_ha", calib_area_ha);
        d.field("calib_iters", calib_iters).field("calib_tol", calib_tol).field("calib_saturation", calib_saturation);
        d.field("calib_z", calib_z).field("calib_tiles_min", calib_tiles_min);
        d.field("calib_tiles_max", calib_tiles_max).field("intensity_scale_max", intensity_scale_max);
        if *dominance != 1.0 {
            d.field("dominance", dominance);
        }
        d.finish()
    }
}

impl ScatterValues {
    /// Builds the values from declared entries (ranges, the thresholds' order and the integer round count checked).
    pub fn from_declared(d: &[Declared]) -> Result<Self> {
        let get = |name: &str| -> Result<f64> {
            let p = d
                .iter()
                .find(|p| p.name == name)
                .ok_or_else(|| Error::Invalid(format!("scatter species: value {name} not declared")))?;
            crate::recipe::check_range(name, p.v, p.min, p.max)?;
            Ok(p.v)
        };
        let (c, s, i) = (
            get("scatter.stand_clearing_threshold")?,
            get("scatter.stand_sparse_threshold")?,
            get("scatter.stand_inner_threshold")?,
        );
        if !(c < s && s < i) {
            return Err(Error::Invalid(format!(
                "scatter species: stand thresholds clearing {c} < sparse {s} < inner {i} do not hold"
            )));
        }
        let whole = |name: &str| -> Result<f64> {
            let n = get(name)?;
            if n.fract() != 0.0 {
                return Err(Error::Invalid(format!("scatter species: {name} = {n} is not a whole count")));
            }
            Ok(n)
        };
        let rounds = whole("scatter.competition_rounds")?;
        let iters = whole("scatter.calib_iters")?;
        let (tiles_min, tiles_max) = (whole("scatter.calib_tiles_min")?, whole("scatter.calib_tiles_max")?);
        if tiles_min > tiles_max {
            return Err(Error::Invalid(format!(
                "scatter species: calib_tiles_min {tiles_min} above calib_tiles_max {tiles_max}"
            )));
        }
        Ok(Self {
            stand_wavelength_m: get("scatter.stand_wavelength_m")?,
            stand_clearing_threshold: c,
            stand_sparse_threshold: s,
            stand_inner_threshold: i,
            edge_band_m: get("scatter.edge_band_m")?,
            edge_size_ratio: get("scatter.edge_size_ratio")?,
            edge_boost: get("scatter.edge_boost")?,
            field_step_m: get("scatter.field_step_m")?,
            // Whole and inside 1..=6 (checked above).
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            competition_rounds: rounds as u32,
            shade_per_crown: get("scatter.shade_per_crown")?,
            region_prior_max: get("scatter.region_prior_max")?,
            census_step_m: get("scatter.census_step_m")?,
            calib_area_ha: get("scatter.calib_area_ha")?,
            // Whole and inside 1..=8 (checked above).
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            calib_iters: iters as u32,
            calib_tol: get("scatter.calib_tol")?,
            calib_saturation: get("scatter.calib_saturation")?,
            calib_z: get("scatter.calib_z")?,
            // Whole and inside 10..=100 / 50..=4000 (checked above).
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            calib_tiles_min: tiles_min as u32,
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            calib_tiles_max: tiles_max as u32,
            intensity_scale_max: get("scatter.intensity_scale_max")?,
            dominance: get(DOMINANCE)?,
        })
    }
}

impl Default for ScatterValues {
    fn default() -> Self {
        Self::from_declared(&declared()).expect("defaults are valid")
    }
}

/// A rock context: one candidate stream of the rock layer (spec "Rocks (WG-E3)", three contexts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RockContext {
    /// Blocks fallen from a scarp.
    Talus,
    /// A parent block and its debris.
    Outcrop,
    /// Small clumped stones on open ground.
    Field,
}

/// One size class of a rock group (`[[rocks.<context>.tier]]`), every value resolved.
#[derive(Clone, Copy, PartialEq)]
pub struct RockTier {
    /// Longest axis, smallest and largest, m.
    pub size_m: [f64; 2],
    /// Mean stones per group (the leading tier: 1).
    pub count_mean: f64,
    /// Gap between the leading rock's edge and the stone's, nearest and farthest, in radii of the leading rock.
    pub ring: [f64; 2],
    /// Share of the stones above the leading rock that lie below it instead.
    pub downslope: f64,
    /// Never cut by the placement budget (`scatter::budget_cut_load`).
    pub keep: bool,
}

/// As [`RockRow`]'s: a tier the budget may cut prints as it did before one could be kept.
impl std::fmt::Debug for RockTier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { size_m, count_mean, ring, downslope, keep } = self;
        let mut d = f.debug_struct("RockTier");
        d.field("size_m", size_m).field("count_mean", count_mean).field("ring", ring).field("downslope", downslope);
        if *keep {
            d.field("keep", keep);
        }
        d.finish()
    }
}

/// The row of one rock context: its size range (longest axis), sink and up blend, every value resolved.
#[derive(Clone, PartialEq)]
pub struct RockRow {
    pub size_min_m: f64,
    pub size_max_m: f64,
    pub sink_small: f64,
    pub sink_large: f64,
    pub align: f64,
    /// The size classes of a group, largest first (the sizes above are then theirs); empty: one size law.
    pub tiers: Vec<RockTier>,
    /// `[rocks.outcrop]` only: the slopes its leading rocks stand on, deg; `None`: any.
    pub hat_slope_deg: Option<Hat>,
}

/// A file's text form names a product's inputs (`world::scatter`), so a row without tiers or a hat prints as it did
/// before there were any, and its bakes stay valid.
impl std::fmt::Debug for RockRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { size_min_m, size_max_m, sink_small, sink_large, align, tiers, hat_slope_deg } = self;
        let mut d = f.debug_struct("RockRow");
        d.field("size_min_m", size_min_m).field("size_max_m", size_max_m);
        d.field("sink_small", sink_small).field("sink_large", sink_large).field("align", align);
        if !tiers.is_empty() {
            d.field("tiers", tiers);
        }
        if let Some(h) = hat_slope_deg {
            d.field("hat_slope_deg", h);
        }
        d.finish()
    }
}

impl RockRow {
    /// Mean rocks of a group of the tiers, its leading one counted.
    #[must_use]
    pub fn group_mean(&self) -> f64 {
        self.tiers.iter().map(|t| t.count_mean).sum()
    }

    /// The tier of a rock of `size_m` before its unit's `size_scale`; `None` without tiers.
    #[must_use]
    pub fn tier_of(&self, size_m: f64) -> Option<usize> {
        // Maths: a size scaled and scaled back may lose its last bits.
        self.tiers.iter().position(|t| size_m >= t.size_m[0] * (1.0 - 1e-9))
    }
}

/// Where a rock entry belongs, all optional: hats multiply its weight at the rock's own point, `size_m` limits the
/// rocks it carries.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct EntryPlace {
    /// Distance to the sea, a lake or a river, m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hat_water_distance_m: Option<Hat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hat_slope_deg: Option<Hat>,
    /// Height above the sea, m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hat_altitude_m: Option<Hat>,
    /// Longest axis, smallest and largest, m, before the unit's `size_scale`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_m: Option<[f64; 2]>,
}

impl EntryPlace {
    /// Asks for nothing.
    #[must_use]
    pub fn is_open(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a rock of `size_m` before its unit's `size_scale` is of the entry's sizes.
    #[must_use]
    pub fn takes(&self, size_m: f64) -> bool {
        // Maths: a size scaled and scaled back may lose its last bits.
        self.size_m.is_none_or(|[lo, hi]| size_m >= lo * (1.0 - 1e-9) && size_m <= hi * (1.0 + 1e-9))
    }

    fn check(&self, owner: &str, columns: &BTreeMap<String, ColumnDecl>) -> Result<()> {
        let hats = [
            ("hat_water_distance_m", self.hat_water_distance_m),
            ("hat_slope_deg", self.hat_slope_deg),
            ("hat_altitude_m", self.hat_altitude_m),
        ];
        for (col, h) in hats {
            if let Some(h) = h {
                hat_value(owner, col, h.to_array(), columns)?;
            }
        }
        if let Some(size) = self.size_m {
            rock_sizes(owner, size, columns, &[])?;
        }
        Ok(())
    }
}

/// One weighted mesh entry of a rock unit's context (spec "Mesh pick").
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RockEntry {
    /// A generated library class, by name (it fits any size).
    Class {
        class: String,
        weight: f64,
        #[serde(flatten)]
        place: EntryPlace,
    },
    /// A pack's own model: eligible only when the size lies in `axis_m x [scale_min, scale_max]`.
    Model {
        model: String,
        axis_m: f64,
        scale_min: f64,
        scale_max: f64,
        weight: f64,
        #[serde(flatten)]
        place: EntryPlace,
    },
}

/// As [`RockRow`]'s: an entry for any place prints as it did before it could name one.
impl std::fmt::Debug for RockEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut d = match self {
            Self::Class { class, weight, place: _ } => {
                let mut d = f.debug_struct("Class");
                d.field("class", class).field("weight", weight);
                d
            }
            Self::Model { model, axis_m, scale_min, scale_max, weight, place: _ } => {
                let mut d = f.debug_struct("Model");
                d.field("model", model).field("axis_m", axis_m).field("scale_min", scale_min);
                d.field("scale_max", scale_max).field("weight", weight);
                d
            }
        };
        if !self.place().is_open() {
            d.field("place", self.place());
        }
        d.finish()
    }
}

impl RockEntry {
    /// The entry's weight.
    #[must_use]
    pub fn weight(&self) -> f64 {
        match self {
            Self::Class { weight, .. } | Self::Model { weight, .. } => *weight,
        }
    }

    /// Where the entry belongs.
    #[must_use]
    pub fn place(&self) -> &EntryPlace {
        match self {
            Self::Class { place, .. } | Self::Model { place, .. } => place,
        }
    }

    /// The entry's kind and name.
    fn name(&self) -> (&'static str, &str) {
        match self {
            Self::Class { class, .. } => ("class", class),
            Self::Model { model, .. } => ("model", model),
        }
    }
}

/// A rock unit's overrides in one weathering regime (`[rock_units."<unit>".regime."<regime>"]`, RG-9j).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RegimeOverride {
    /// Field stones per hectare in the regime; `None` keeps the unit's.
    pub field_stone_per_ha: Option<f64>,
    /// Entry lists replacing the unit's, per context given (an empty list: none of that context in the regime).
    pub entries: BTreeMap<RockContext, Vec<RockEntry>>,
}

/// One rock unit (a geology unit of the adapter): its values and the mesh entries of each context.
#[derive(Clone, PartialEq)]
pub struct RockUnit {
    pub field_stone_per_ha: f64,
    pub rockfall: f64,
    /// Every size of the unit's rocks times this (the unit at the parent).
    pub size_scale: f64,
    /// Entries per context; a context with none is left out.
    pub entries: BTreeMap<RockContext, Vec<RockEntry>>,
    /// Overrides per regime name (RG-9j); empty: the unit is the same in every regime.
    pub regimes: BTreeMap<String, RegimeOverride>,
}

/// As [`RockRow`]'s: a unit of scale 1 prints as it did before there was one.
impl std::fmt::Debug for RockUnit {
    #[allow(clippy::float_cmp)] // the default itself
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { field_stone_per_ha, rockfall, size_scale, entries, regimes } = self;
        let mut d = f.debug_struct("RockUnit");
        d.field("field_stone_per_ha", field_stone_per_ha).field("rockfall", rockfall);
        if *size_scale != 1.0 {
            d.field("size_scale", size_scale);
        }
        d.field("entries", entries).field("regimes", regimes).finish()
    }
}

impl RockUnit {
    /// The entries of one context (empty when none are given).
    #[must_use]
    pub fn entries(&self, context: RockContext) -> &[RockEntry] {
        self.entries.get(&context).map_or(&[], Vec::as_slice)
    }

    /// The entries of one context in `regime`: the regime's list when it gives one, else the unit's.
    #[must_use]
    pub fn entries_in(&self, context: RockContext, regime: Option<&str>) -> &[RockEntry] {
        regime
            .and_then(|r| self.regimes.get(r))
            .and_then(|o| o.entries.get(&context))
            .map_or_else(|| self.entries(context), Vec::as_slice)
    }

    /// Field stones per hectare in `regime`: the regime's value when it gives one, else the unit's.
    #[must_use]
    pub fn field_stone_in(&self, regime: Option<&str>) -> f64 {
        regime
            .and_then(|r| self.regimes.get(r))
            .and_then(|o| o.field_stone_per_ha)
            .unwrap_or(self.field_stone_per_ha)
    }

    /// The largest field-stone density of the unit over its regimes (the parent intensity bound).
    #[must_use]
    pub fn field_stone_max(&self) -> f64 {
        self.regimes.values().filter_map(|o| o.field_stone_per_ha).fold(self.field_stone_per_ha, f64::max)
    }
}

/// A parsed species file.
#[derive(Clone, PartialEq)]
pub struct SpeciesFile {
    pub values: ScatterValues,
    /// The scatter-wide values with the file's v, min, max and source (for a product's provenance).
    pub declared: Vec<Declared>,
    /// The file's `[columns]` table.
    pub columns: BTreeMap<String, ColumnDecl>,
    /// Canopy stems per hectare per class name (defaults, then the file's entries).
    pub classes: BTreeMap<String, Entry>,
    /// The canopy size cap per class name, m (only the classes whose entry sets `size_max_m`).
    pub class_size_max: BTreeMap<String, Entry>,
    /// In file order; names unique.
    pub species: Vec<Species>,
    /// The `[rocks.<context>]` rows given (a context without a row has no rocks).
    pub rocks: BTreeMap<RockContext, RockRow>,
    /// The `[rock_units."<unit>"]` tables, by unit name.
    pub rock_units: BTreeMap<String, RockUnit>,
    /// The `[rock_regimes]` table: regime name per climate class name (RG-9j).
    pub rock_regimes: BTreeMap<String, String>,
    /// The distinct regime names of `rock_regimes`, sorted: a regime id (`u8`) is an index here.
    pub rock_regime_names: Vec<String>,
}

/// As [`RockRow`]'s: a declared value newer than the text is left out while it is the default.
impl std::fmt::Debug for SpeciesFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            values, declared, columns, classes, class_size_max, species, rocks, rock_units,
            rock_regimes, rock_regime_names
        } = self;
        let declared: Vec<&Declared> = declared.iter().filter(|d| !is_unset(d)).collect();
        let mut d = f.debug_struct("SpeciesFile");
        d.field("values", values).field("declared", &declared).field("columns", columns).field("classes", classes);
        d.field("class_size_max", class_size_max).field("species", species).field("rocks", rocks);
        d.field("rock_units", rock_units).field("rock_regimes", rock_regimes);
        d.field("rock_regime_names", rock_regime_names);
        d.finish()
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    #[serde(default)]
    params: BTreeMap<String, Entry>,
    #[serde(default)]
    columns: BTreeMap<String, ColumnDecl>,
    #[serde(default)]
    classes: BTreeMap<String, RawClass>,
    #[serde(default)]
    species: Vec<RawSpecies>,
    #[serde(default, skip_serializing_if = "RawRocks::is_empty")]
    rocks: RawRocks,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    rock_units: BTreeMap<String, RawRockUnit>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    rock_regimes: BTreeMap<String, String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRocks {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    talus: Option<RawRockRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    outcrop: Option<RawRockRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    field: Option<RawRockRow>,
}

impl RawRocks {
    fn is_empty(&self) -> bool {
        self.talus.is_none() && self.outcrop.is_none() && self.field.is_none()
    }

    fn rows(&self) -> [(RockContext, Option<&RawRockRow>); 3] {
        [
            (RockContext::Talus, self.talus.as_ref()),
            (RockContext::Outcrop, self.outcrop.as_ref()),
            (RockContext::Field, self.field.as_ref()),
        ]
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRockRow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size_min_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size_max_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sink_small: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sink_large: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    align: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hat_slope_deg: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tier: Vec<RawTier>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTier {
    size_m: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    count_mean: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ring: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    downslope: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    keep: bool,
}

impl RawTier {
    /// The written form of one tier: its sizes, and the values of the columns `has` allows (a leading tier: none).
    fn of(t: &RockTier, has: &dyn Fn(&str) -> bool) -> Self {
        Self {
            size_m: t.size_m,
            count_mean: has("count_mean").then_some(t.count_mean),
            ring: has("ring").then_some(t.ring),
            downslope: has("downslope").then_some(t.downslope),
            keep: t.keep,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRockUnit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    field_stone_per_ha: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rockfall: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size_scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    talus: Vec<RockEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    outcrop: Vec<RockEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    field: Vec<RockEntry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    regime: BTreeMap<String, RawRegime>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRegime {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    field_stone_per_ha: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    talus: Option<Vec<RockEntry>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    outcrop: Option<Vec<RockEntry>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    field: Option<Vec<RockEntry>>,
}

impl RawRegime {
    /// The written form of one override: every value and list it gives, nothing else.
    fn of(o: &RegimeOverride) -> Self {
        let list = |c: RockContext| o.entries.get(&c).cloned();
        Self {
            field_stone_per_ha: o.field_stone_per_ha,
            talus: list(RockContext::Talus),
            outcrop: list(RockContext::Outcrop),
            field: list(RockContext::Field),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawClass {
    stems_per_ha: Entry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size_max_m: Option<Entry>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSpecies {
    name: String,
    layer: Layer,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    size_law: SizeLaw,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    classes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent_per_ha: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cluster_sigma_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    offspring_mean: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    background_fraction: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rank: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size_shape: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size_min_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size_max_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crown_a_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crown_b: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crown_k: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shade_tolerance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    footprint_ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    align: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tilt_jitter_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    offset_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hat_temperature_c: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hat_precipitation_mm: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hat_moisture: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hat_slope_deg: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hat_altitude_m: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hat_water_distance_m: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    look: Option<crate::standin::StandinLook>,
}

impl RawSpecies {
    fn numeric(&self) -> [(&'static str, Option<f64>); 16] {
        [
            ("parent_per_ha", self.parent_per_ha),
            ("cluster_sigma_m", self.cluster_sigma_m),
            ("offspring_mean", self.offspring_mean),
            ("background_fraction", self.background_fraction),
            ("rank", self.rank),
            ("size_shape", self.size_shape),
            ("size_min_m", self.size_min_m),
            ("size_max_m", self.size_max_m),
            ("crown_a_m", self.crown_a_m),
            ("crown_b", self.crown_b),
            ("crown_k", self.crown_k),
            ("shade_tolerance", self.shade_tolerance),
            ("footprint_ratio", self.footprint_ratio),
            ("align", self.align),
            ("tilt_jitter_deg", self.tilt_jitter_deg),
            ("offset_m", self.offset_m),
        ]
    }

    fn hats(&self) -> [(&'static str, Option<[f64; 4]>); 6] {
        [
            ("hat_temperature_c", self.hat_temperature_c),
            ("hat_precipitation_mm", self.hat_precipitation_mm),
            ("hat_moisture", self.hat_moisture),
            ("hat_slope_deg", self.hat_slope_deg),
            ("hat_altitude_m", self.hat_altitude_m),
            ("hat_water_distance_m", self.hat_water_distance_m),
        ]
    }
}

/// Checks the `[columns]` table: known names, fixed units, valid sources, finite ordered ranges, and a numeric
/// column's range inside its declared one.
fn check_columns(columns: &BTreeMap<String, ColumnDecl>) -> Result<()> {
    let mut declared = species_declared();
    declared.extend(rock_declared());
    for (name, c) in columns {
        let unit = SPECIES_COLUMNS
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, u)| *u)
            .ok_or_else(|| Error::Invalid(format!("scatter species: unknown column {name}")))?;
        if c.unit != unit {
            return Err(Error::Invalid(format!(
                "scatter species: column {name} unit {:?}, expected {unit:?}",
                c.unit
            )));
        }
        crate::recipe::check_source(name, &c.source)?;
        if !c.min.is_finite() || !c.max.is_finite() || c.min > c.max {
            return Err(Error::Invalid(format!(
                "scatter species: column {name} range [{}, {}] is not finite and ordered",
                c.min, c.max
            )));
        }
        if let Some(d) = declared.iter().find(|d| d.name == name)
            && (c.min < d.min || c.max > d.max)
        {
            return Err(Error::Invalid(format!(
                "scatter species: column {name} range [{}, {}] outside its declared [{}, {}]",
                c.min, c.max, d.min, d.max
            )));
        }
    }
    Ok(())
}

/// One hat of `owner`: its column declared, its four values in the column's range and ordered.
fn hat_value(owner: &str, col: &str, a: [f64; 4], columns: &BTreeMap<String, ColumnDecl>) -> Result<Hat> {
    let c = columns
        .get(col)
        .ok_or_else(|| Error::Invalid(format!("scatter species: {owner} gives {col}, not declared in [columns]")))?;
    for v in a {
        crate::recipe::check_range(&format!("scatter species: {owner} {col}"), v, c.min, c.max)?;
    }
    if !(a[0] <= a[1] && a[1] <= a[2] && a[2] <= a[3]) {
        return Err(Error::Invalid(format!(
            "scatter species: {owner} {col} {a:?} is not ordered e_min <= i_min <= i_max <= e_max"
        )));
    }
    Ok(Hat::from_array(a))
}

/// Resolves one species row: values only in declared columns and in range, defaults in range, hats ordered.
fn species_row(raw: &RawSpecies, columns: &BTreeMap<String, ColumnDecl>) -> Result<Species> {
    let name = &raw.name;
    if name.is_empty() {
        return Err(Error::Invalid("scatter species: empty species name".into()));
    }
    let declared = species_declared();
    let mut values = BTreeMap::new();
    for (col, given) in raw.numeric() {
        let column = columns.get(col);
        if given.is_some() && column.is_none() {
            return Err(Error::Invalid(format!(
                "scatter species: {name:?} gives {col}, not declared in [columns]"
            )));
        }
        let d = declared.iter().find(|d| d.name == col).expect("every numeric column is declared");
        let v = given.unwrap_or(d.v);
        if let Some(c) = column {
            crate::recipe::check_range(&format!("scatter species: {name:?} {col}"), v, c.min, c.max)?;
        }
        values.insert(col, v);
    }
    if values["size_min_m"] > values["size_max_m"] {
        return Err(Error::Invalid(format!(
            "scatter species: {name:?} size_min_m {} above size_max_m {}",
            values["size_min_m"], values["size_max_m"]
        )));
    }
    let mut hats = BTreeMap::new();
    for (col, given) in raw.hats() {
        let Some(a) = given else { continue };
        hats.insert(col, hat_value(&format!("{name:?}"), col, a, columns)?);
    }
    for (i, class) in raw.classes.iter().enumerate() {
        if class.is_empty() || raw.classes[..i].contains(class) {
            return Err(Error::Invalid(format!(
                "scatter species: {name:?} class {class:?} is empty or repeated"
            )));
        }
    }
    if raw.model.as_deref() == Some("") {
        return Err(Error::Invalid(format!("scatter species: {name:?} has an empty model")));
    }
    if let Some(l) = &raw.look {
        l.check(name)?;
    }
    Ok(Species {
        name: name.clone(),
        layer: raw.layer,
        model: raw.model.clone(),
        size_law: raw.size_law,
        classes: raw.classes.clone(),
        parent_per_ha: values["parent_per_ha"],
        cluster_sigma_m: values["cluster_sigma_m"],
        offspring_mean: values["offspring_mean"],
        background_fraction: values["background_fraction"],
        rank: values["rank"],
        size_shape: values["size_shape"],
        size_min_m: values["size_min_m"],
        size_max_m: values["size_max_m"],
        crown_a_m: values["crown_a_m"],
        crown_b: values["crown_b"],
        crown_k: values["crown_k"],
        shade_tolerance: values["shade_tolerance"],
        footprint_ratio: values["footprint_ratio"],
        align: values["align"],
        tilt_jitter_deg: values["tilt_jitter_deg"],
        offset_m: values["offset_m"],
        hats: Hats {
            temperature_c: hats.get("hat_temperature_c").copied(),
            precipitation_mm: hats.get("hat_precipitation_mm").copied(),
            moisture: hats.get("hat_moisture").copied(),
            slope_deg: hats.get("hat_slope_deg").copied(),
            altitude_m: hats.get("hat_altitude_m").copied(),
            water_distance_m: hats.get("hat_water_distance_m").copied(),
        },
        look: raw.look,
    })
}

/// One numeric value of a rock row or unit: given only in a declared column, else the declared default; in the
/// file's column range when the column is declared.
fn rock_value(
    owner: &str,
    col: &str,
    given: Option<f64>,
    columns: &BTreeMap<String, ColumnDecl>,
    declared: &[Declared],
) -> Result<f64> {
    let column = columns.get(col);
    if given.is_some() && column.is_none() {
        return Err(Error::Invalid(format!("scatter species: {owner} gives {col}, not declared in [columns]")));
    }
    let v = match given {
        Some(v) => v,
        None => declared.iter().find(|d| d.name == col).expect("every rock column is declared").v,
    };
    if let Some(c) = column {
        crate::recipe::check_range(&format!("scatter species: {owner} {col}"), v, c.min, c.max)?;
    }
    Ok(v)
}

/// A pair `[lo, hi]` of positive, ordered sizes, each in its column.
fn rock_sizes(owner: &str, [lo, hi]: [f64; 2], columns: &BTreeMap<String, ColumnDecl>, declared: &[Declared]) -> Result<[f64; 2]> {
    let lo = rock_value(owner, "size_min_m", Some(lo), columns, declared)?;
    let hi = rock_value(owner, "size_max_m", Some(hi), columns, declared)?;
    if !(lo > 0.0 && lo <= hi) {
        return Err(Error::Invalid(format!("scatter species: {owner} sizes [{lo}, {hi}] are not positive and ordered")));
    }
    Ok([lo, hi])
}

/// Resolves the size tiers of a rock row: the first a single leading rock, each next one wholly smaller.
fn rock_tiers(owner: &str, raw: &[RawTier], columns: &BTreeMap<String, ColumnDecl>, declared: &[Declared]) -> Result<Vec<RockTier>> {
    let mut tiers: Vec<RockTier> = Vec::with_capacity(raw.len());
    for (i, t) in raw.iter().enumerate() {
        let owner = format!("{owner} tier {}", i + 1);
        let size_m = rock_sizes(&owner, t.size_m, columns, declared)?;
        let Some(above) = tiers.last() else {
            if t.count_mean.is_some_and(|n| (n - 1.0).abs() > 0.0) || t.ring.is_some() || t.downslope.is_some() {
                return Err(Error::Invalid(format!(
                    "scatter species: {owner} is the group's one leading rock: no ring, no downslope, count_mean 1 or left out"
                )));
            }
            tiers.push(RockTier { size_m, count_mean: 1.0, ring: [0.0; 2], downslope: 0.0, keep: t.keep });
            continue;
        };
        if size_m[1] >= above.size_m[0] {
            return Err(Error::Invalid(format!(
                "scatter species: {owner} [{}, {}] m overlaps the tier above it, [{}, {}] m (largest first, with a gap)",
                size_m[0], size_m[1], above.size_m[0], above.size_m[1]
            )));
        }
        let ring = match t.ring {
            Some([near, far]) => {
                [rock_value(&owner, "ring", Some(near), columns, declared)?, rock_value(&owner, "ring", Some(far), columns, declared)?]
            }
            None => [0.0, rock_value(&owner, "ring", None, columns, declared)?],
        };
        if ring[0] > ring[1] {
            return Err(Error::Invalid(format!("scatter species: {owner} ring [{}, {}] is not ordered", ring[0], ring[1])));
        }
        tiers.push(RockTier {
            size_m,
            count_mean: rock_value(&owner, "count_mean", t.count_mean, columns, declared)?,
            ring,
            downslope: rock_value(&owner, "downslope", t.downslope, columns, declared)?,
            keep: t.keep,
        });
    }
    Ok(tiers)
}

/// Resolves one rock row: its sizes or its tiers required, positive and ordered; every value in its column.
fn rock_row(context: RockContext, raw: &RawRockRow, columns: &BTreeMap<String, ColumnDecl>) -> Result<RockRow> {
    let owner = format!("rock row {context:?}");
    let mut declared = species_declared();
    declared.extend(rock_declared());
    let tiers = rock_tiers(&owner, &raw.tier, columns, &declared)?;
    let missing = |n: &str| Error::Invalid(format!("scatter species: {owner}: missing field `{n}` (or [[tier]] tables)"));
    let [size_min_m, size_max_m] = match (tiers.first(), tiers.last()) {
        (Some(_), _) if raw.size_min_m.is_some() || raw.size_max_m.is_some() => {
            return Err(Error::Invalid(format!("scatter species: {owner} gives a size range beside its tiers")));
        }
        (Some(big), Some(small)) => [small.size_m[0], big.size_m[1]],
        _ => {
            let range = [raw.size_min_m.ok_or_else(|| missing("size_min_m"))?, raw.size_max_m.ok_or_else(|| missing("size_max_m"))?];
            rock_sizes(&owner, range, columns, &declared)?
        }
    };
    if raw.hat_slope_deg.is_some() && context != RockContext::Outcrop {
        return Err(Error::Invalid(format!("scatter species: {owner} gives hat_slope_deg, which only [rocks.outcrop] has")));
    }
    Ok(RockRow {
        size_min_m,
        size_max_m,
        sink_small: rock_value(&owner, "sink_small", raw.sink_small, columns, &declared)?,
        sink_large: rock_value(&owner, "sink_large", raw.sink_large, columns, &declared)?,
        align: rock_value(&owner, "align", raw.align, columns, &declared)?,
        tiers,
        hat_slope_deg: raw.hat_slope_deg.map(|a| hat_value(&owner, "hat_slope_deg", a, columns)).transpose()?,
    })
}

/// Checks one entry: a non-empty name, a finite positive weight, its place in the file's columns, and for a pack
/// model a finite positive axis and a finite, positive, ordered scale range.
fn check_entry(owner: &str, e: &RockEntry, columns: &BTreeMap<String, ColumnDecl>) -> Result<()> {
    let (kind, name) = e.name();
    if name.is_empty() {
        return Err(Error::Invalid(format!("scatter species: {owner} has a {kind} entry with an empty name")));
    }
    let w = e.weight();
    if !(w.is_finite() && w > 0.0) {
        return Err(Error::Invalid(format!(
            "scatter species: {owner} {kind} {name:?} weight {w} is not finite and positive"
        )));
    }
    e.place().check(&format!("{owner} {kind} {name:?}"), columns)?;
    if let RockEntry::Model { axis_m, scale_min, scale_max, .. } = e {
        if !(axis_m.is_finite() && *axis_m > 0.0) {
            return Err(Error::Invalid(format!(
                "scatter species: {owner} model {name:?} axis_m {axis_m} is not finite and positive"
            )));
        }
        if !(scale_min.is_finite() && scale_max.is_finite() && *scale_min > 0.0 && scale_min <= scale_max) {
            return Err(Error::Invalid(format!(
                "scatter species: {owner} model {name:?} scale [{scale_min}, {scale_max}] is not positive and ordered"
            )));
        }
    }
    Ok(())
}

/// Checks one entry list of `owner`: every entry valid, none repeated for the same place.
fn check_list(owner: &str, list: &[RockEntry], columns: &BTreeMap<String, ColumnDecl>) -> Result<()> {
    for (i, e) in list.iter().enumerate() {
        check_entry(owner, e, columns)?;
        if list[..i].iter().any(|p| p.name() == e.name() && p.place() == e.place()) {
            let (kind, n) = e.name();
            return Err(Error::Invalid(format!("scatter species: {owner} {kind} {n:?} repeated")));
        }
    }
    Ok(())
}

/// Resolves one rock unit: a non-empty name, its values in their columns, entries valid and not repeated, every
/// regime override of a known regime (`regimes`: the file's regime names) under the same checks.
fn rock_unit(
    name: &str,
    raw: &RawRockUnit,
    columns: &BTreeMap<String, ColumnDecl>,
    regimes: &[String],
) -> Result<RockUnit> {
    if name.is_empty() {
        return Err(Error::Invalid("scatter species: empty rock unit name".into()));
    }
    let owner = format!("rock unit {name:?}");
    let declared = rock_declared();
    let mut entries = BTreeMap::new();
    for (context, list) in [
        (RockContext::Talus, &raw.talus),
        (RockContext::Outcrop, &raw.outcrop),
        (RockContext::Field, &raw.field),
    ] {
        check_list(&format!("{owner} {context:?}"), list, columns)?;
        if !list.is_empty() {
            entries.insert(context, list.clone());
        }
    }
    let mut overrides = BTreeMap::new();
    for (r, o) in &raw.regime {
        if !regimes.contains(r) {
            return Err(Error::Invalid(format!("scatter species: {owner} regime {r:?} is not a [rock_regimes] regime")));
        }
        let owner = format!("{owner} regime {r:?}");
        let field_stone_per_ha = o
            .field_stone_per_ha
            .map(|v| rock_value(&owner, "field_stone_per_ha", Some(v), columns, &declared))
            .transpose()?;
        let mut entries = BTreeMap::new();
        for (context, list) in [
            (RockContext::Talus, &o.talus),
            (RockContext::Outcrop, &o.outcrop),
            (RockContext::Field, &o.field),
        ] {
            if let Some(list) = list {
                check_list(&format!("{owner} {context:?}"), list, columns)?;
                entries.insert(context, list.clone());
            }
        }
        overrides.insert(r.clone(), RegimeOverride { field_stone_per_ha, entries });
    }
    Ok(RockUnit {
        field_stone_per_ha: rock_value(&owner, "field_stone_per_ha", raw.field_stone_per_ha, columns, &declared)?,
        rockfall: rock_value(&owner, "rockfall", raw.rockfall, columns, &declared)?,
        size_scale: rock_value(&owner, "size_scale", raw.size_scale, columns, &declared)?,
        entries,
        regimes: overrides,
    })
}

/// The distinct regime names of a `[rock_regimes]` table, sorted: every class one of `classes`, every regime name
/// non-empty, at most [`u8::MAX`] regimes (an id is a `u8`).
fn regime_names(map: &BTreeMap<String, String>, classes: &BTreeMap<String, Entry>) -> Result<Vec<String>> {
    for (class, regime) in map {
        if !classes.contains_key(class) {
            return Err(Error::Invalid(format!("scatter species: [rock_regimes] class {class:?} is not a known class")));
        }
        if regime.is_empty() {
            return Err(Error::Invalid(format!("scatter species: [rock_regimes] class {class:?} has an empty regime")));
        }
    }
    let names: Vec<String> = map.values().cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    if names.len() > usize::from(u8::MAX) {
        return Err(Error::Invalid(format!("scatter species: {} regimes, at most {}", names.len(), u8::MAX)));
    }
    Ok(names)
}

/// [`default_rock_regimes`]'s file in the framework's base folder (`superfargoth/base/`).
pub const ROCK_REGIMES_PATH: &str = "framework/worldgen/rock_regimes.toml";
/// Its text, read at run time.
pub static ROCK_REGIMES_TEXT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| sf_base::FRAMEWORK.text(ROCK_REGIMES_PATH));

/// The framework's weathering regimes of its own climate class table (`rock_regimes.toml`; `rockgen.md` "(e)
/// Typology": frost, arid, semi-arid, temperate, wet), regime name per class name.
#[must_use]
pub fn default_rock_regimes() -> BTreeMap<String, String> {
    SpeciesFile::parse_toml(&ROCK_REGIMES_TEXT)
        .unwrap_or_else(|e| unreachable!("shipped rock_regimes.toml: {e}"))
        .rock_regimes
}

/// Checks one class entry `key` against its declaration `d`: non-empty name, the declared unit, valid source, range
/// inside the declared one, value in range.
fn check_class(name: &str, key: &str, e: &Entry, d: &Entry) -> Result<()> {
    if name.is_empty() {
        return Err(Error::Invalid("scatter species: empty class name".into()));
    }
    if e.unit != d.unit {
        return Err(Error::Invalid(format!(
            "scatter species: class {name:?} {key} unit {:?}, expected {:?}",
            e.unit, d.unit
        )));
    }
    crate::recipe::check_source(name, &e.source)?;
    if !(e.min.is_finite() && e.max.is_finite() && e.min <= e.max && e.min >= d.min && e.max <= d.max) {
        return Err(Error::Invalid(format!(
            "scatter species: class {name:?} {key} range [{}, {}] not ordered inside [{}, {}]",
            e.min, e.max, d.min, d.max
        )));
    }
    crate::recipe::check_range(&format!("scatter species: class {name:?} {key}"), e.v, e.min, e.max)
}

/// Two neighbouring rock tiers whose sizes are nearer than this read as one size.
// tunables: const (an authoring hint: it only warns, no rock depends on it)
const TIER_GAP_MIN: f64 = 2.0;

impl SpeciesFile {
    /// What holds but will likely not look as meant: rock tiers without a clear gap between their sizes.
    #[must_use]
    pub fn warnings(&self) -> Vec<String> {
        let gaps = self.rocks.iter().flat_map(|(c, r)| r.tiers.windows(2).enumerate().map(move |(i, t)| (c, i, t[0].size_m[0] / t[1].size_m[1])));
        gaps.filter(|g| g.2 < TIER_GAP_MIN)
            .map(|(c, i, gap)| {
                format!("rock row {c:?}: the smallest of tier {} is only {gap:.2} x the largest of tier {}; under {TIER_GAP_MIN} x they read as one size", i + 1, i + 2)
            })
            .collect()
    }

    /// The declared defaults, the default class table, no column and no species.
    #[must_use]
    pub fn defaults() -> Self {
        Self {
            values: ScatterValues::default(),
            declared: declared(),
            columns: BTreeMap::new(),
            classes: class_defaults().into_iter().map(|(n, v)| (n.to_owned(), class_declared(v))).collect(),
            class_size_max: BTreeMap::new(),
            species: Vec::new(),
            rocks: BTreeMap::new(),
            rock_units: BTreeMap::new(),
            rock_regimes: BTreeMap::new(),
            rock_regime_names: Vec::new(),
        }
    }

    /// The name of regime id `id` (an index of [`Self::rock_regime_names`]); `None` for no regime or an unknown id.
    #[must_use]
    pub fn regime_name(&self, id: Option<u8>) -> Option<&str> {
        id.and_then(|i| self.rock_regime_names.get(usize::from(i))).map(String::as_str)
    }

    /// The regime id of each class of `class_names` (a climate product's class list: the ids
    /// [`crate::scatter_fields::FieldSample::class`] indexes); `None` for a class `[rock_regimes]` does not map.
    #[must_use]
    pub fn regime_ids(&self, class_names: &[String]) -> Vec<Option<u8>> {
        class_names
            .iter()
            .map(|c| {
                let r = self.rock_regimes.get(c)?;
                self.rock_regime_names.iter().position(|n| n == r).and_then(|i| u8::try_from(i).ok())
            })
            .collect()
    }

    /// Parses a species file (module docs): params declared with their unit and a valid source, in range, the
    /// stand thresholds ordered; columns known with their fixed unit, a valid source and a range inside the
    /// declared one; classes with unit 1/ha in 0..2000 (an optional size cap in m, 1..40); species named uniquely,
    /// values only in declared columns and in their range, sizes ordered, hats ordered; no unknown key anywhere.
    pub fn parse_toml(text: &str) -> Result<Self> {
        let file: RawFile = toml::from_str(text)?;
        let mut declared = declared();
        for (name, p) in &file.params {
            let d = declared
                .iter_mut()
                .find(|d| d.name == name)
                .ok_or_else(|| Error::Invalid(format!("scatter species: unknown param {name}")))?;
            if p.unit != d.unit {
                return Err(Error::Invalid(format!(
                    "scatter species: {name} unit {:?}, expected {:?}",
                    p.unit, d.unit
                )));
            }
            crate::recipe::check_source(name, &p.source)?;
            if !p.min.is_finite() || !p.max.is_finite() || p.min > p.max {
                return Err(Error::Invalid(format!(
                    "scatter species: {name} range [{}, {}] is not finite and ordered",
                    p.min, p.max
                )));
            }
            d.v = p.v;
            d.min = p.min;
            d.max = p.max;
            d.source.clone_from(&p.source);
        }
        let values = ScatterValues::from_declared(&declared)?;
        check_columns(&file.columns)?;
        let mut classes: BTreeMap<String, Entry> =
            class_defaults().into_iter().map(|(n, v)| (n.to_owned(), class_declared(v))).collect();
        let mut class_size_max = BTreeMap::new();
        for (name, c) in file.classes {
            check_class(&name, "stems_per_ha", &c.stems_per_ha, &class_declared(0.0))?;
            if let Some(e) = c.size_max_m {
                check_class(&name, "size_max_m", &e, &class_size_declared(0.0))?;
                class_size_max.insert(name.clone(), e);
            }
            classes.insert(name, c.stems_per_ha);
        }
        let mut species: Vec<Species> = Vec::with_capacity(file.species.len());
        for raw in &file.species {
            if species.iter().any(|s| s.name == raw.name) {
                return Err(Error::Invalid(format!("scatter species: species {:?} repeated", raw.name)));
            }
            species.push(species_row(raw, &file.columns)?);
        }
        let mut rocks = BTreeMap::new();
        for (context, raw) in file.rocks.rows() {
            if let Some(raw) = raw {
                rocks.insert(context, rock_row(context, raw, &file.columns)?);
            }
        }
        let rock_regime_names = regime_names(&file.rock_regimes, &classes)?;
        let mut rock_units = BTreeMap::new();
        for (name, raw) in &file.rock_units {
            rock_units.insert(name.clone(), rock_unit(name, raw, &file.columns, &rock_regime_names)?);
        }
        Ok(Self {
            values,
            declared,
            columns: file.columns,
            classes,
            class_size_max,
            species,
            rocks,
            rock_units,
            rock_regimes: file.rock_regimes,
            rock_regime_names,
        })
    }

    /// Writes the file with every value explicit (params, columns, classes, each species' numeric values in its
    /// declared columns and its hats); [`Self::parse_toml`] reads it back to an equal file.
    pub fn to_toml(&self) -> Result<String> {
        let params = self
            .declared
            .iter()
            .filter(|d| !is_unset(d))
            .map(|d| {
                let e = Entry {
                    v: d.v,
                    unit: d.unit.to_owned(),
                    min: d.min,
                    max: d.max,
                    source: d.source.clone(),
                    help: String::new(),
                };
                (d.name.to_owned(), e)
            })
            .collect();
        let classes = self
            .classes
            .iter()
            .map(|(n, e)| {
                (n.clone(), RawClass { stems_per_ha: e.clone(), size_max_m: self.class_size_max.get(n).cloned() })
            })
            .collect();
        let declared_col = |c: &str| self.columns.contains_key(c);
        let opt = |c: &str, v: f64| declared_col(c).then_some(v);
        let species = self
            .species
            .iter()
            .map(|s| RawSpecies {
                name: s.name.clone(),
                layer: s.layer,
                model: s.model.clone(),
                size_law: s.size_law,
                classes: s.classes.clone(),
                parent_per_ha: opt("parent_per_ha", s.parent_per_ha),
                cluster_sigma_m: opt("cluster_sigma_m", s.cluster_sigma_m),
                offspring_mean: opt("offspring_mean", s.offspring_mean),
                background_fraction: opt("background_fraction", s.background_fraction),
                rank: opt("rank", s.rank),
                size_shape: opt("size_shape", s.size_shape),
                size_min_m: opt("size_min_m", s.size_min_m),
                size_max_m: opt("size_max_m", s.size_max_m),
                crown_a_m: opt("crown_a_m", s.crown_a_m),
                crown_b: opt("crown_b", s.crown_b),
                crown_k: opt("crown_k", s.crown_k),
                shade_tolerance: opt("shade_tolerance", s.shade_tolerance),
                footprint_ratio: opt("footprint_ratio", s.footprint_ratio),
                align: opt("align", s.align),
                tilt_jitter_deg: opt("tilt_jitter_deg", s.tilt_jitter_deg),
                offset_m: opt("offset_m", s.offset_m),
                hat_temperature_c: s.hats.temperature_c.map(Hat::to_array),
                hat_precipitation_mm: s.hats.precipitation_mm.map(Hat::to_array),
                hat_moisture: s.hats.moisture.map(Hat::to_array),
                hat_slope_deg: s.hats.slope_deg.map(Hat::to_array),
                hat_altitude_m: s.hats.altitude_m.map(Hat::to_array),
                hat_water_distance_m: s.hats.water_distance_m.map(Hat::to_array),
                look: s.look,
            })
            .collect();
        let row = |c: RockContext| {
            self.rocks.get(&c).map(|r| RawRockRow {
                size_min_m: r.tiers.is_empty().then_some(r.size_min_m),
                size_max_m: r.tiers.is_empty().then_some(r.size_max_m),
                sink_small: opt("sink_small", r.sink_small),
                sink_large: opt("sink_large", r.sink_large),
                align: opt("align", r.align),
                hat_slope_deg: r.hat_slope_deg.map(Hat::to_array),
                tier: r.tiers.iter().enumerate().map(|(i, t)| RawTier::of(t, &|c| i > 0 && declared_col(c))).collect(),
            })
        };
        let rocks = RawRocks {
            talus: row(RockContext::Talus),
            outcrop: row(RockContext::Outcrop),
            field: row(RockContext::Field),
        };
        let rock_units = self
            .rock_units
            .iter()
            .map(|(n, u)| {
                let raw = RawRockUnit {
                    field_stone_per_ha: opt("field_stone_per_ha", u.field_stone_per_ha),
                    rockfall: opt("rockfall", u.rockfall),
                    size_scale: opt("size_scale", u.size_scale),
                    talus: u.entries(RockContext::Talus).to_vec(),
                    outcrop: u.entries(RockContext::Outcrop).to_vec(),
                    field: u.entries(RockContext::Field).to_vec(),
                    regime: u.regimes.iter().map(|(r, o)| (r.clone(), RawRegime::of(o))).collect(),
                };
                (n.clone(), raw)
            })
            .collect();
        let raw = RawFile {
            params,
            columns: self.columns.clone(),
            classes,
            species,
            rocks,
            rock_units,
            rock_regimes: self.rock_regimes.clone(),
        };
        toml::to_string(&raw).map_err(|e| Error::Invalid(e.to_string()))
    }
}
