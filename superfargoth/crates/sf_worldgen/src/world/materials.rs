//! **The ground of a world folder** (`docs/specs/worldgen-ground.md`): one TOML file says which material lies where, by
//! climate, rock, slope, water, roads, houses and worked land; [`bake`] writes it as the guide's ground layers
//! ([`crate::layers`]), after everything it reads is in the folder.
//!
//! ```toml
//! format = 1
//! cell_m = 4                       # one texel
//! blend_m = 5                      # how far neighbours run into each other
//! wander = { m = 14, scale_m = 60 } # borders of climates and rocks stray this far
//! default = "heath"
//! [material.heath]
//! color = [0.30, 0.31, 0.18]       # sRGB, 0 to 1: what a game without a texture for it shows
//! [[ground]]                       # the first row that fits a point counts; all that a row names must hold
//! material = "river gravel"
//! classes = ["taiga"]              # climate classes
//! rocks = ["till"]
//! cliff = true                     # on (or, false, off) a mapped cliff
//! slope_deg = [0, 30]
//! water_m = [-1, 2]                # from the nearest lake or river; below 0: in it
//! sea_m = [-500, 1.5]              # height over the sea
//! road_m = 1.5                     # on a road, or this near its edge
//! house_m = 3                      # under a house, or this near it
//! land = ["field"]                 # kinds of worked land
//! patches = { share = 0.3, scale_m = 25 } # only in patches that cover this share
//! ```

use std::collections::BTreeMap;
use std::path::Path;

use rayon::prelude::*;
use serde::Deserialize;

use crate::buildings::Buildings;
use crate::climate_map::ClimateMap;
use crate::geology::GeologyGrid;
use crate::guide::Guide;
use crate::landuse::LandUse;
use crate::layers::{GuideLayerGrid, GuideLayers};
use crate::perturb::value_noise;
use crate::roads::RoadNetwork;
use crate::scatter::{WaterMask, mix};
use crate::sites::clearings::{ClearingValues, Clearings};
use crate::sites::{Site, SitesFile};
use crate::water::GuideWater;
use crate::{Error, Result};

/// The file inside a world folder.
// tunables: const (file name)
pub const FILE: &str = "materials.toml";
// tunables: const (format version)
const FORMAT: u32 = 1;
/// The largest distance a row may ask for, m: how far the search for water goes.
// tunables: const (format: bound of `water_m`, `road_m`, `house_m`)
const REACH_M: f64 = 60.0;
/// Most texels of a world (128 MB on disk).
// tunables: const (format: bound against a slip of the pen in `cell_m`)
const MAX_TEXELS: f64 = 67_108_864.0;
/// Points the threshold of a patch noise is read from.
// tunables: const (maths: 1 % of a share)
const QUANTILE_POINTS: u32 = 10_000;

/// A material by its look alone.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    /// sRGB, 0 to 1.
    pub color: [f32; 3],
}

/// Noise: how far, and over what length.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wander {
    pub m: f64,
    pub scale_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patches {
    pub share: f64,
    pub scale_m: f64,
}

/// Where a material lies (module docs).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub material: String,
    #[serde(default)]
    pub classes: Vec<String>,
    #[serde(default)]
    pub rocks: Vec<String>,
    pub cliff: Option<bool>,
    pub slope_deg: Option<[f64; 2]>,
    pub water_m: Option<[f64; 2]>,
    pub sea_m: Option<[f64; 2]>,
    pub road_m: Option<f64>,
    pub house_m: Option<f64>,
    #[serde(default)]
    pub land: Vec<String>,
    pub patches: Option<Patches>,
}

/// The parsed file.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialsFile {
    pub format: u32,
    pub cell_m: f64,
    pub blend_m: f64,
    pub wander: Option<Wander>,
    pub default: String,
    pub material: BTreeMap<String, Material>,
    #[serde(default, rename = "ground")]
    pub rows: Vec<Row>,
}

/// What a bake did.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub dims: [usize; 2],
    /// Share of the dry land per material, largest first.
    pub shares: Vec<(String, f64)>,
}

/// [`bake`] for a world folder that stands (`world.json`): after water, roads, houses or fields came in.
///
/// # Errors
/// As [`bake`]; a folder without `world.json`.
pub fn rebake(dir: &Path) -> Result<Option<Report>> {
    let seed = super::scatter::seed(dir)?.ok_or_else(|| bad(format!("{} is no world folder (no world.json)", dir.display())))?;
    bake(dir, seed)
}

/// Takes this stage's files out of `dir`: the recipe names no materials any more.
pub(super) fn clear(dir: &Path) -> Result<()> {
    if dir.join(FILE).exists() {
        for name in [FILE, "layers.json", "layers.u16"] {
            match std::fs::remove_file(dir.join(name)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
    }
    Ok(())
}

fn bad(what: String) -> Error {
    Error::Invalid(format!("{FILE}: {what}"))
}

impl MaterialsFile {
    /// Parses and checks what the file says of itself; classes and rocks are the world's ([`bake`]).
    pub fn parse_toml(text: &str) -> Result<Self> {
        let f: Self = crate::recipe::numbers_toml(text).map_err(|e| bad(e.to_string()))?;
        if f.format != FORMAT {
            return Err(bad(format!("format {} (v{FORMAT} expected)", f.format)));
        }
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let none_or_more = |v: f64| v.is_finite() && v >= 0.0;
        if !positive(f.cell_m) || !none_or_more(f.blend_m) {
            return Err(bad("cell_m over 0 and blend_m of 0 or more expected".into()));
        }
        if f.wander.is_some_and(|w| !positive(w.scale_m) || !none_or_more(w.m)) {
            return Err(bad("wander: m of 0 or more and scale_m over 0 expected".into()));
        }
        if let Some((n, _)) = f.material.iter().find(|(_, m)| m.color.iter().any(|c| !(0.0..=1.0).contains(c))) {
            return Err(bad(format!("material {n:?}: a colour from 0 to 1 expected")));
        }
        for (i, r) in f.rows.iter().enumerate() {
            let no = i + 1;
            if !f.material.contains_key(&r.material) {
                return Err(bad(format!("ground row {no}: no [material] is called {:?}", r.material)));
            }
            let spans = [r.slope_deg, r.water_m, r.sea_m];
            if spans.into_iter().flatten().any(|[a, b]| !(a.is_finite() && b.is_finite() && a <= b)) {
                return Err(bad(format!("ground row {no}: a range from low to high expected")));
            }
            let far = [r.water_m.map(|w| w[1]), r.road_m, r.house_m];
            if far.into_iter().flatten().any(|m| !(0.0..=REACH_M).contains(&m)) {
                return Err(bad(format!("ground row {no}: distances to water, roads and houses go from 0 to {REACH_M} m")));
            }
            if r.patches.is_some_and(|p| !positive(p.scale_m) || !(0.0..=1.0).contains(&p.share)) {
                return Err(bad(format!("ground row {no}: patches: a share from 0 to 1 and scale_m over 0 expected")));
            }
        }
        if !f.material.contains_key(&f.default) {
            return Err(bad(format!("no [material] is called {:?}, the default", f.default)));
        }
        Ok(f)
    }
}

/// A row with its names and noises found in the world.
struct Rule<'a> {
    row: &'a Row,
    material: u16,
    classes: Option<[bool; 256]>,
    rocks: Option<[bool; 256]>,
    road: Option<Clearings>,
    house: Option<Clearings>,
    /// Patch noise: wavelength, seed, and the value it must exceed.
    patches: Option<(f64, u64, f64)>,
}

/// The maps a point is looked up in.
struct Maps {
    guide: Guide,
    climate: ClimateMap,
    rock: GeologyGrid,
    water: WaterMask,
    land: Option<LandUse>,
    wander: Option<(Wander, [u64; 2])>,
}

/// Writes the ground layers of `dir` from its `materials.toml` and what else the folder holds; `None` without the file.
/// `seed` is the world's: another seed, other patches.
///
/// # Errors
/// A file that does not hold, a class or rock the world does not have, a map that does not read.
pub fn bake(dir: &Path, seed: u64) -> Result<Option<Report>> {
    let text = match std::fs::read_to_string(dir.join(FILE)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let file = MaterialsFile::parse_toml(&text)?;
    let guide = Guide::read(dir)?;
    let (climate, rock) = (ClimateMap::read(dir)?, GeologyGrid::read(dir)?);
    if [climate.w, climate.h] != [guide.w, guide.h] || [rock.w, rock.h] != [guide.w, guide.h] {
        return Err(bad("heights, climate and rock are not on one grid".into()));
    }
    let names: Vec<&String> = file.material.keys().collect();
    let index = |name: &str| names.iter().position(|n| *n == name).and_then(|i| u16::try_from(i).ok()).expect("checked by the parser");
    let rules = rules(&file, dir, &climate.class_names, &rock.units, seed, &index)?;
    let water = GuideWater::read(dir)?.map_or_else(WaterMask::default, |w| WaterMask::new(&w, 0.0));
    let wander = file.wander.map(|w| (w, [mix(seed ^ 0x77a1), mix(seed ^ 0x77a2)]));
    let maps = Maps { guide, climate, rock, water, land: LandUse::read(dir)?, wander };

    let g = &maps.guide;
    let across = |n: usize| ((n - 1) as f64 * g.spacing_m / file.cell_m).ceil();
    if across(g.w) * across(g.h) > MAX_TEXELS {
        return Err(bad(format!("cell_m {} makes {:.0} x {:.0} cells", file.cell_m, across(g.w), across(g.h))));
    }
    let dims = [across(g.w) as usize, across(g.h) as usize];
    let default = index(&file.default);
    let at = |c: usize, r: usize| [g.origin_m[0] + (c as f64 + 0.5) * file.cell_m, g.origin_m[1] - (r as f64 + 0.5) * file.cell_m];
    let texels: Vec<u16> = (0..dims[1])
        .into_par_iter()
        .flat_map_iter(|r| (0..dims[0]).map(move |c| at(c, r)))
        .map(|p| maps.first(&rules, p).unwrap_or(default))
        .collect();

    let mut count = vec![0usize; names.len()];
    let mut dry = 0usize;
    for (i, &t) in texels.iter().enumerate() {
        if maps.height(at(i % dims[0], i / dims[0])) >= g.sea_level_m {
            count[usize::from(t)] += 1;
            dry += 1;
        }
    }
    let mut shares: Vec<(String, f64)> = names.iter().zip(&count).map(|(n, &k)| ((*n).clone(), k as f64 / dry.max(1) as f64)).collect();
    shares.sort_by(|a, b| b.1.total_cmp(&a.1));

    let layers = GuideLayers {
        palette: names.iter().map(|n| (*n).clone()).collect(),
        default_layer: file.default.clone(),
        global: GuideLayerGrid { origin_m: g.origin_m, dims, spacing_m: file.cell_m, blend_m: file.blend_m, texels, tint: None },
        stamps: Vec::new(),
        colors: file.material.iter().map(|(n, m)| (n.clone(), m.color)).collect(),
    };
    layers.write(dir)?;
    Ok(Some(Report { dims, shares }))
}

fn rules<'a>(file: &'a MaterialsFile, dir: &Path, classes: &[String], rocks: &[String], seed: u64, index: &dyn Fn(&str) -> u16) -> Result<Vec<Rule<'a>>> {
    let sites = match [dir.join(crate::reach::VALID_FILE), dir.join("sites.json")].into_iter().find(|p| p.exists()) {
        Some(p) => SitesFile::read(&p)?.sites,
        None => Vec::new(),
    };
    // Only the houses: a place's whole extent is no yard.
    let built = Buildings::read(dir)?;
    let ids: std::collections::HashSet<&str> = built.iter().flat_map(|b| &b.all).map(|b| b.id.as_str()).collect();
    let houses: Vec<Site> = built.as_ref().map_or_else(Vec::new, |b| b.apart(sites)).into_iter().filter(|s| ids.contains(s.key.as_str())).collect();
    let roads = RoadNetwork::read(dir)?;
    let pick = |what: &str, wanted: &[String], known: &[String]| -> Result<Option<[bool; 256]>> {
        if let Some(n) = wanted.iter().find(|n| !known.contains(n)) {
            return Err(bad(format!("no {what} {n:?} in this world; it has {known:?}")));
        }
        Ok((!wanted.is_empty()).then(|| std::array::from_fn(|i| known.get(i).is_some_and(|k| wanted.contains(k)))))
    };
    let rule = |(i, row): (usize, &'a Row)| {
        let house = row.house_m.map(|m| {
            let grown: Vec<Site> = houses.iter().map(|s| Site { clearing_m: m, ..s.clone() }).collect();
            Clearings::new(&grown, None, &ClearingValues::default())
        });
        let road = row.road_m.map(|road_m| Clearings::new(&[], roads.as_ref(), &ClearingValues { road_m, ..ClearingValues::default() }));
        let patches = row.patches.map(|p| {
            let seed = mix(seed ^ 0x9a7c_0000 ^ i as u64);
            (p.scale_m, seed, threshold(p, seed))
        });
        Ok(Rule {
            row,
            material: index(&row.material),
            classes: pick("climate class", &row.classes, classes)?,
            rocks: pick("rock", &row.rocks, rocks)?,
            road,
            house,
            patches,
        })
    };
    file.rows.iter().enumerate().map(rule).collect()
}

/// Two octaves, so a patch has an edge and not a rounded lattice cell.
fn patch_noise(p: [f64; 2], scale_m: f64, seed: u64) -> f64 {
    value_noise(p, scale_m, seed) + 0.5 * value_noise(p, 0.4 * scale_m, seed ^ 0x51)
}

/// The value [`patch_noise`] exceeds on `share` of the ground, read off the noise itself.
fn threshold(p: Patches, seed: u64) -> f64 {
    // Points far apart against the wavelength, off the lattice.
    let far = |i: u32, step: f64| f64::from(i) * step * p.scale_m;
    let mut v: Vec<f64> = (0..QUANTILE_POINTS).map(|i| patch_noise([far(i % 100, 3.37), far(i / 100, 2.71)], p.scale_m, seed)).collect();
    v.sort_by(f64::total_cmp);
    let k = ((1.0 - p.share) * v.len() as f64) as usize;
    if k == 0 { f64::NEG_INFINITY } else { v.get(k).copied().unwrap_or(f64::INFINITY) }
}

fn within([a, b]: [f64; 2], v: f64) -> bool {
    v >= a && v <= b
}

impl Maps {
    /// The first row that fits `p` (x east, y north). What it asks for is looked up only when a row needs it.
    fn first(&self, rules: &[Rule<'_>], p: [f64; 2]) -> Option<u16> {
        let [x, y] = p;
        let stray = match self.wander {
            Some((w, [a, b])) => [x + w.m * value_noise(p, w.scale_m, a), y + w.m * value_noise(p, w.scale_m, b)],
            None => p,
        };
        let sample = self.sample(stray);
        let (mut slope, mut water, mut land) = (None, None, None);
        rules
            .iter()
            .find(|r| {
                let row = r.row;
                r.classes.is_none_or(|c| c[usize::from(self.climate.classes[sample])])
                    && r.rocks.is_none_or(|c| c[usize::from(self.rock.unit[sample])])
                    && row.cliff.is_none_or(|c| c == (self.rock.cliff[self.sample(p)] != 0))
                    && row.slope_deg.is_none_or(|s| within(s, *slope.get_or_insert_with(|| self.slope_deg(p))))
                    && row.sea_m.is_none_or(|s| within(s, self.height(p) - self.guide.sea_level_m))
                    && row.water_m.is_none_or(|s| {
                        // On the water: far inside every range that goes below 0.
                        let d = *water.get_or_insert_with(|| self.water.distance_within_m(x, y, REACH_M).unwrap_or(f64::INFINITY));
                        if d > 0.0 { within(s, d) } else { s[0] < 0.0 }
                    })
                    && r.road.as_ref().is_none_or(|c| c.contains(x, y))
                    && r.house.as_ref().is_none_or(|c| c.contains(x, y))
                    && (row.land.is_empty()
                        || land
                            .get_or_insert_with(|| self.land.as_ref().and_then(|l| l.area_at(x, y)).map(|a| a.kind.as_str()))
                            .is_some_and(|k| row.land.iter().any(|l| l == k)))
                    && r.patches.is_none_or(|(scale, seed, over)| patch_noise(p, scale, seed) > over)
            })
            .map(|r| r.material)
    }

    /// The nearest sample's index, held inside the map.
    fn sample(&self, [x, y]: [f64; 2]) -> usize {
        let g = &self.guide;
        let col = ((x - g.origin_m[0]) / g.spacing_m).round().clamp(0.0, (g.w - 1) as f64) as usize;
        let row = ((g.origin_m[1] - y) / g.spacing_m).round().clamp(0.0, (g.h - 1) as f64) as usize;
        row * g.w + col
    }

    fn height(&self, [x, y]: [f64; 2]) -> f64 {
        let g = &self.guide;
        let u = ((x - g.origin_m[0]) / g.spacing_m).clamp(0.0, (g.w - 1) as f64);
        let v = ((g.origin_m[1] - y) / g.spacing_m).clamp(0.0, (g.h - 1) as f64);
        let (c, r) = ((u as usize).min(g.w - 2), (v as usize).min(g.h - 2));
        let (tx, ty) = (u - c as f64, v - r as f64);
        let at = |c: usize, r: usize| f64::from(g.heights[r * g.w + c]);
        let row = |r: usize| at(c, r) * (1.0 - tx) + at(c + 1, r) * tx;
        row(r) * (1.0 - ty) + row(r + 1) * ty
    }

    /// Of the guide's own ground, over one of its steps.
    fn slope_deg(&self, [x, y]: [f64; 2]) -> f64 {
        let half = 0.5 * self.guide.spacing_m;
        let dx = self.height([x + half, y]) - self.height([x - half, y]);
        let dy = self.height([x, y + half]) - self.height([x, y - half]);
        (dx.hypot(dy) / self.guide.spacing_m).atan().to_degrees()
    }
}

#[cfg(test)]
#[path = "tests_materials.rs"]
mod tests;
