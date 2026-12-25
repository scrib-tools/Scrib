//! **The grass of a world folder**: one TOML file says which grass grows in which climate class on which rock, how
//! dense and how it looks. It is read when the world opens; nothing is baked (`docs/specs/groundcover.md` GC-6).
//!
//! ```toml
//! format = 1
//! road_m = 0.4                     # bare edge beside a road
//! [[style]]                        # sf_groundcover::styles::BladeStyleDef
//! name = "heath"
//! base = "meadow"
//! [[plant]]
//! name = "heath"
//! style = "heath"
//! per_m2 = 90                      # blades per square metre at weight 1
//! slope_deg = [0, 38]
//! shore_m = 0.4                    # least height over (or distance from) water
//! [[grow]]                         # the first row that names a point's class and rock counts
//! classes = ["taiga"]              # empty: every class
//! rocks = ["till"]                 # empty: every rock
//! plants = { heath = 0.6 }
//! ```
//!
//! [`CoverFields`] answers a point: per row, the bilinear share of the grid's four samples whose class and rock take
//! it, so one kind of grass thins out as the next begins. Mapped cliffs, water, roads, building sites
//! (each house, where the folder knows them) and worked fields ([`crate::landuse`]) grow nothing. The slope limit is read off the shown ground by the scatter itself.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;
use sf_groundcover::styles::BladeStyleDef;
use sf_groundcover::{ChannelRule, GroundFields, GroundSample, Groundcover, RangeClass, RenderKind, RuleTable, ShadowClass, Span, Species, WeightedSpecies};

use crate::buildings::Buildings;
use crate::climate_map::ClimateMap;
use crate::geology::GeologyGrid;
use crate::landuse::LandUse;
use crate::reach::VALID_FILE;
use crate::scatter::WaterMask;
use crate::sites::SitesFile;
use crate::sites::clearings::{ClearingValues, Clearings};
use crate::water::GuideWater;
use crate::{Error, Result};

/// The grass file inside a world folder.
// tunables: const (file name)
pub const FILE: &str = "cover.toml";

// tunables: const (format version)
const FORMAT: u32 = 1;

/// How far a point asks for the next bank, m; beyond it no plant's `shore_m` can matter.
// tunables: const (the largest `shore_m` a file may give)
const SHORE_MAX_M: f64 = 50.0;

/// No row grows here.
// tunables: const (sentinel)
const BARE: u16 = u16::MAX;

/// One kind of grass.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plant {
    pub name: String,
    pub style: String,
    pub per_m2: f32,
    pub slope_deg: Option<[f32; 2]>,
    pub altitude_m: Option<[f32; 2]>,
    /// Least height over the sea and distance from inland water, m.
    #[serde(default)]
    pub shore_m: f32,
}

/// Where plants grow, and their share of `per_m2` there.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grow {
    #[serde(default)]
    pub classes: Vec<String>,
    #[serde(default)]
    pub rocks: Vec<String>,
    pub plants: BTreeMap<String, f32>,
}

/// The parsed file.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverFile {
    pub format: u32,
    /// Bare ground beside a road, m.
    #[serde(default)]
    pub road_m: f64,
    #[serde(default, rename = "style")]
    pub styles: Vec<BladeStyleDef>,
    #[serde(default, rename = "plant")]
    pub plants: Vec<Plant>,
    #[serde(default)]
    pub grow: Vec<Grow>,
}

fn bad(what: String) -> Error {
    Error::Invalid(format!("{FILE}: {what}"))
}

impl CoverFile {
    /// Parses and checks what the file says of itself; its classes and rocks are checked by [`WorldCover::load`].
    pub fn parse_toml(text: &str) -> Result<Self> {
        let f: Self = crate::recipe::numbers_toml(text).map_err(|e| bad(e.to_string()))?;
        if f.format != FORMAT {
            return Err(bad(format!("format {} (v{FORMAT} expected)", f.format)));
        }
        if !(0.0..=SHORE_MAX_M).contains(&f.road_m) {
            return Err(bad(format!("road_m {} outside 0..{SHORE_MAX_M}", f.road_m)));
        }
        for (i, s) in f.styles.iter().enumerate() {
            if f.styles[..i].iter().any(|o| o.name == s.name) {
                return Err(bad(format!("style {:?} is defined twice", s.name)));
            }
        }
        for p in &f.plants {
            if !f.styles.iter().any(|s| s.name == p.style) {
                return Err(bad(format!("plant {:?} names style {:?}, which no [[style]] defines", p.name, p.style)));
            }
            if !(0.0..=SHORE_MAX_M).contains(&f64::from(p.shore_m)) {
                return Err(bad(format!("plant {:?}: shore_m {} outside 0..{SHORE_MAX_M}", p.name, p.shore_m)));
            }
        }
        if f.grow.len() >= usize::from(BARE) {
            return Err(bad(format!("{} grow rows", f.grow.len())));
        }
        f.groundcover()?;
        Ok(f)
    }

    /// The plants as groundcover species, each `[[grow]]` row one rule channel.
    fn groundcover(&self) -> Result<Groundcover> {
        let span = |r: Option<[f32; 2]>| r.map(|[a, b]| Span::new(a, b));
        let species = self.plants.iter().map(|p| Species {
            id: p.name.clone(),
            render: RenderKind::Blade { style: p.style.clone() },
            // What only models read stays neutral.
            footprint_m: 1.0,
            density: p.per_m2,
            slope_deg: span(p.slope_deg),
            altitude_m: span(p.altitude_m),
            water_m: Some(Span::new(p.shore_m, f32::MAX)),
            scale: Span::exactly(1.0),
            yaw_deg: Span::new(0.0, 360.0),
            tint: [[1.0; 3]; 2],
            align_to_surface: Span::exactly(0.0),
            wind: 1.0,
            trample: 1.0,
            z_offset_m: 0.0,
            shadow: ShadowClass::None,
            range: RangeClass::Near,
        });
        let rule = |(channel, g): (u16, &Grow)| ChannelRule {
            channel,
            species: g.plants.iter().map(|(name, &weight)| WeightedSpecies { species: name.clone(), weight }).collect(),
        };
        let rules = RuleTable { rules: (0..).zip(&self.grow).map(rule).collect() };
        Groundcover::new(species.collect(), &rules).map_err(|e| bad(e.to_string()))
    }
}

/// What grows at a point of a world (module docs).
#[derive(Debug)]
pub struct CoverFields {
    w: usize,
    h: usize,
    spacing_m: f64,
    /// Guide frame, sample (0, 0).
    origin_m: [f64; 2],
    /// The row per sample, or [`BARE`].
    row: Vec<u16>,
    rows: usize,
    water: WaterMask,
    clearings: Option<Clearings>,
    /// Fields and gardens: crops stand there, no grass.
    worked: Option<LandUse>,
}

impl GroundFields for CoverFields {
    fn fill(&self, x: f64, z: f64, out: &mut GroundSample) {
        out.channels.clear();
        out.channels.resize(self.rows, 0.0);
        // The guide's y runs north, the engine's z south.
        let y = -z;
        let (col, row) = ((x - self.origin_m[0]) / self.spacing_m, (self.origin_m[1] - y) / self.spacing_m);
        let (cols, rows) = ((self.w - 1) as f64, (self.h - 1) as f64);
        if !(0.0..=cols).contains(&col) || !(0.0..=rows).contains(&row) || self.clearings.as_ref().is_some_and(|c| c.contains(x, y))
            || self.worked.as_ref().and_then(|w| w.cover_at(x, y)).is_some_and(|c| c.clear)
        {
            return;
        }
        if let Some(d) = self.water.distance_within_m(x, y, SHORE_MAX_M) {
            // On the water itself nothing grows, whatever the plant's `shore_m`.
            out.water_distance = out.water_distance.min(if d > 0.0 { d as f32 } else { -1.0 });
        }
        let (c0, r0) = (col.floor() as usize, row.floor() as usize);
        let (tx, ty) = (col - c0 as f64, row - r0 as f64);
        for (c, r, share) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
            let i = (r0 + r).min(self.h - 1) * self.w + (c0 + c).min(self.w - 1);
            if self.row[i] != BARE {
                out.channels[usize::from(self.row[i])] += share as f32;
            }
        }
    }
}

/// A world folder's grass, ready for a groundcover renderer.
#[derive(Debug)]
pub struct WorldCover {
    file: CoverFile,
    cover: Groundcover,
    fields: Arc<CoverFields>,
}

impl WorldCover {
    /// Reads the folder's grass file with its climate, rock, water, roads and sites; `None` without the file.
    pub fn load(dir: &Path) -> Result<Option<Self>> {
        let text = match std::fs::read_to_string(dir.join(FILE)) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let file = CoverFile::parse_toml(&text)?;
        let (climate, rock) = (ClimateMap::read(dir)?, GeologyGrid::read(dir)?);
        if [climate.w, climate.h] != [rock.w, rock.h] {
            return Err(bad("the climate and the rock map are not on one grid".into()));
        }
        for g in &file.grow {
            for (what, names, known) in [("class", &g.classes, &climate.class_names), ("rock", &g.rocks, &rock.units)] {
                if let Some(n) = names.iter().find(|n| !known.contains(n)) {
                    return Err(bad(format!("no {what} {n:?} in this world; it has {known:?}")));
                }
            }
        }
        let takes = |names: &[String], known: &[String], id: u8| {
            names.is_empty() || known.get(usize::from(id)).is_some_and(|k| names.contains(k))
        };
        // First row per (class, rock), so a sample is a table read.
        let first = |class: u8, unit: u8| {
            let i = file.grow.iter().position(|g| takes(&g.classes, &climate.class_names, class) && takes(&g.rocks, &rock.units, unit));
            i.map_or(BARE, |i| i as u16)
        };
        let table: Vec<u16> = (0..=u8::MAX).flat_map(|c| (0..=u8::MAX).map(move |u| (c, u))).map(|(c, u)| first(c, u)).collect();
        let row = climate.classes.iter().zip(&rock.unit).zip(&rock.cliff);
        let row = row.map(|((&c, &u), &cliff)| if cliff == 0 { table[usize::from(c) * 256 + usize::from(u)] } else { BARE }).collect();
        // The sea is the host's own surface: its distance arrives with the sample.
        let water = GuideWater::read(dir)?.map_or_else(WaterMask::default, |w| WaterMask::new(&w, 0.0));
        let sites = match [dir.join(VALID_FILE), dir.join("sites.json")].into_iter().find(|p| p.exists()) {
            Some(p) => SitesFile::read(&p)?.sites,
            None => Vec::new(),
        };
        let sites = match Buildings::read(dir)? {
            Some(houses) => houses.apart(sites),
            None => sites,
        };
        let roads = crate::roads::RoadNetwork::read(dir)?;
        let values = ClearingValues { road_m: file.road_m, ..ClearingValues::default() };
        let clearings = Some(Clearings::new(&sites, roads.as_ref(), &values)).filter(|c| !c.is_empty());
        let fields = CoverFields {
            w: climate.w,
            h: climate.h,
            spacing_m: climate.spacing_m,
            origin_m: climate.origin_m,
            row,
            rows: file.grow.len(),
            water,
            clearings,
            worked: LandUse::read(dir)?,
        };
        Ok(Some(Self { cover: file.groundcover()?, file, fields: Arc::new(fields) }))
    }

    pub fn styles(&self) -> &[BladeStyleDef] {
        &self.file.styles
    }

    pub fn cover(&self) -> &Groundcover {
        &self.cover
    }

    pub fn fields(&self) -> Arc<CoverFields> {
        self.fields.clone()
    }

    /// How many `[[grow]]` rows.
    pub fn rows(&self) -> usize {
        self.fields.rows
    }
}

#[cfg(test)]
#[path = "tests_cover.rs"]
mod tests;
