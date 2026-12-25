//! The world recipe (TOML text; module docs of [`super`] list its words).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::cliffs::{CliffStroke, RegionProfile};
use crate::filter::Declared;
use crate::placed::RegionKnobs;
use crate::{Error, Result};

/// The recipe format this module reads.
// tunables: const (format version)
pub const FORMAT: u32 = 1;

/// What a region (or the land outside every region) asks of the ground, the rock and the weather.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionLook {
    /// Target p95 height above the sea, m.
    pub relief_m: Option<f64>,
    /// Multiplies the rock units' erodibility.
    pub erodibility: Option<f64>,
    /// Rock unit shares (names of the geology table); none: the table's own.
    #[serde(default)]
    pub rocks: BTreeMap<String, f64>,
    #[serde(default)]
    pub climate: ClimateShift,
    pub faults: Option<RegionKnobs>,
    pub cliffs: Option<RegionProfile>,
}

/// A region's shift of the climate fields.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClimateShift {
    pub t_add_c: Option<f64>,
    pub p_scale: Option<f64>,
}

/// A painted region: a polygon in metres; later regions paint over earlier ones.
#[derive(Debug, Clone, Deserialize)]
pub struct Region {
    pub name: String,
    pub polygon: Vec<[f64; 2]>,
    /// Width over which the region's numbers blend into what lies under it, m.
    pub blend_m: f64,
    #[serde(flatten)]
    pub look: RegionLook,
}

/// The coast: closed outlines of open sea, their line broken up by the `world.coast_*` values.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coast {
    #[serde(default)]
    pub sea: Vec<Vec<[f64; 2]>>,
}

/// A line along which the ground rises faster.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ridge {
    pub name: String,
    pub points: Vec<[f64; 2]>,
    /// Distance at which the extra uplift has fallen to 1/e, m.
    pub width_m: f64,
    /// Uplift added on the line, as a share of the ground's own.
    pub gain: f64,
}

/// A glacial trough (a fjord where its floor lies under the sea).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trough {
    pub name: String,
    /// `[x, y, floor_m, half_width_m]`.
    pub points: Vec<[f64; 4]>,
    /// Height of the wall above the floor at the half width, m.
    pub wall_m: f64,
    /// Exponent of the cross-section; none: `world.trough_exponent`.
    pub exponent: Option<f64>,
}

/// A hard bed: a plane (gently warped) under which the ground breaks off in a cliff and above which it lies flat.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bed {
    pub name: String,
    /// Height of the bed's top at the world's centre, m.
    pub top_m: f64,
    /// Cliff height, m.
    pub cliff_m: f64,
    #[serde(default)]
    pub dip_deg: f64,
    /// Compass azimuth the bed dips toward.
    #[serde(default)]
    pub dip_azimuth_deg: f64,
}

/// A parsed world recipe.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldRecipe {
    pub format: u32,
    pub name: String,
    pub seed: u64,
    /// `[east-west, north-south]`, m, centred on (0, 0).
    pub extent_m: [f64; 2],
    pub spacing_m: f64,
    pub sea_level_m: f64,
    /// The geology table's file, beside the recipe.
    pub geology: String,
    /// The species file, beside the recipe (`sf_worldgen::scatter_species`); none: bare ground, no `scatter/`.
    pub species: Option<String>,
    /// The grass file, beside the recipe ([`super::cover`]); none: no grass.
    pub cover: Option<String>,
    /// What the ground is made of, beside the recipe ([`super::materials`]); none: one look everywhere.
    pub materials: Option<String>,
    /// What carries roads over water, beside the recipe ([`crate::bridges`]); none: a road stops at a river.
    pub bridges: Option<String>,
    /// Where a player might start (moved to the nearest gentle dry ground).
    pub start_m: Option<[f64; 2]>,
    /// Declared values by full name (`world.*`, `cliffs.*`, `place.*`, `geology.*`, `climate.*`, `scatter.*`).
    #[serde(default)]
    pub values: BTreeMap<String, f64>,
    /// The land outside every region.
    pub ground: RegionLook,
    #[serde(default)]
    pub coast: Coast,
    #[serde(default)]
    pub region: Vec<Region>,
    #[serde(default)]
    pub ridge: Vec<Ridge>,
    #[serde(default)]
    pub trough: Vec<Trough>,
    #[serde(default)]
    pub bed: Vec<Bed>,
    #[serde(default)]
    pub scarp: Vec<CliffStroke>,
}

fn bad(what: impl Into<String>) -> Error {
    Error::Invalid(format!("world recipe: {}", what.into()))
}

impl WorldRecipe {
    /// Parses and checks a recipe.
    ///
    /// # Errors
    /// Unknown words, a size out of range, a line with too few points, a name used twice.
    pub fn parse_toml(text: &str) -> Result<Self> {
        let r: Self = crate::recipe::numbers_toml(text)?;
        if r.format != FORMAT {
            return Err(bad(format!("format {} (v{FORMAT} expected)", r.format)));
        }
        let [w, h] = r.dims();
        if !(r.spacing_m > 0.0 && w >= 16 && h >= 16 && w.saturating_mul(h) <= 1 << 26) {
            return Err(bad(format!("{w} x {h} samples at {} m", r.spacing_m)));
        }
        if r.ground.relief_m.is_none() {
            return Err(bad("[ground] needs relief_m"));
        }
        if r.ground.climate.t_add_c.is_some() || r.ground.climate.p_scale.is_some() {
            return Err(bad("[ground] takes no climate shift: set the climate.* values"));
        }
        let mut names = BTreeSet::new();
        for g in &r.region {
            if g.name.is_empty() || !names.insert(g.name.as_str()) || r.region.len() > 250 {
                return Err(bad(format!("region name {:?} empty or used twice", g.name)));
            }
            if g.polygon.len() < 3 || g.blend_m.is_nan() || g.blend_m < 0.0 {
                return Err(bad(format!("region {}: polygon or blend_m", g.name)));
            }
        }
        for look in std::iter::once(&r.ground).chain(r.region.iter().map(|g| &g.look)) {
            let ok = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
            if !ok(look.relief_m) || !ok(look.erodibility) || !ok(look.climate.p_scale) {
                return Err(bad("relief_m, erodibility and p_scale must be above 0"));
            }
        }
        if r.coast.sea.iter().any(|p| p.len() < 3) {
            return Err(bad("a sea outline needs 3 points"));
        }
        if let Some(s) = r.ridge.iter().find(|s| s.points.len() < 2 || s.width_m <= 0.0) {
            return Err(bad(format!("ridge {}", s.name)));
        }
        if let Some(t) = r.trough.iter().find(|t| {
            t.points.len() < 2 || t.wall_m <= 0.0 || t.exponent.is_some_and(|b| b < 1.0) || t.points.iter().any(|p| p[3] <= 0.0)
        }) {
            return Err(bad(format!("trough {}", t.name)));
        }
        if let Some(b) = r.bed.iter().find(|b| b.cliff_m <= 0.0 || !(0.0..45.0).contains(&b.dip_deg)) {
            return Err(bad(format!("bed {}", b.name)));
        }
        Ok(r)
    }

    /// Samples `[w, h]` of the output grid.
    pub fn dims(&self) -> [usize; 2] {
        self.extent_m.map(|e| ((e / self.spacing_m).round().max(0.0) as usize).saturating_add(1))
    }

    /// The declared values of one group (`world`, `cliffs`, ...): defaults, then `[values]`, then `sets`.
    ///
    /// # Errors
    /// An unknown name or a value outside its range.
    pub fn declared(&self, group: &str, mut d: Vec<Declared>, sets: &[(String, f64)]) -> Result<Vec<Declared>> {
        let own = self.values.iter().map(|(k, v)| (k, *v, "Recipe"));
        for (k, v, source) in own.chain(sets.iter().map(|(k, v)| (k, *v, "Input(--set)"))) {
            let Some(name) = k.strip_prefix(group).and_then(|k| k.strip_prefix('.')) else { continue };
            let p = d.iter_mut().find(|p| p.name == name).ok_or_else(|| bad(format!("unknown value {k}")))?;
            if !(v >= p.min && v <= p.max) {
                return Err(bad(format!("{k} = {v} outside [{}, {}]", p.min, p.max)));
            }
            p.v = v;
            p.source = source.into();
        }
        Ok(d)
    }
}
