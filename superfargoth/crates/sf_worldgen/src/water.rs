//! **Lakes and rivers of a guide, format v1**: reads the water network an offline tool writes into a guide folder
//! (`worldgen-water`). Bevy-free and generic: a lake is a polygon at a level, a river a polyline with a width and a
//! surface level per point; the game builds their meshes (`sf_water::body_mesh`).
//!
//! **File.** `<guide>/water.json`: `{ "format": 1, "sea_level_m", "lakes": [{ "id", "level_m", "outline": [[x, y],
//! ..], "holes": [[[x, y], ..]], .. }], "rivers": [{ "id", "kind", "points": [[x, y, width_m, level_m], ..], .. }],
//! .. }`, guide frame (x east, y north, metres; [`crate::guide`]). River points run upstream to downstream. The
//! join keys are kept as written ([`River::mu_id`], [`River::joins`], [`River::outlet`], [`River::clipped`],
//! [`Lake::kind`], [`Lake::from_course`]; all optional in the file); other extra keys (`frame`, `stats`, `area_m2`,
//! ...) are ignored. A river drawn by hand may give `"fall_m": [head, mouth]` instead of working out a level for each
//! point: the surface then falls evenly along it ([`River::fall_m`]). [`to_engine_xz`] maps a guide point to the engine's XZ ([`crate::tiles`] "Frames").

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use serde::Deserialize;

use crate::{Error, Result};

#[cfg(test)]
#[path = "tests_water.rs"]
mod tests;

/// The `water.json` format this module reads.
pub const FORMAT: u32 = 1;

/// A lake: a closed outline (either winding, closing point optional) with holes, at one surface level.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Lake {
    #[serde(default)]
    pub id: i64,
    /// As written: `open` (drains out), `closed` (terminal); empty when the file has none.
    #[serde(default)]
    pub kind: String,
    /// Surface level, metres.
    pub level_m: f64,
    /// Guide frame, metres.
    pub outline: Vec<[f64; 2]>,
    #[serde(default)]
    pub holes: Vec<Vec<[f64; 2]>>,
    /// Set on a lake that fills a basin a river course crosses: the [`River::id`] flowing into it.
    #[serde(default)]
    pub from_course: Option<i64>,
}

/// A river (or a lake link, a braid, a distributary: `kind` as written): its centre line upstream to downstream.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct River {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub kind: String,
    /// The network line this river is a piece of (several rivers share it when the line was cut); `None` when the
    /// file has none (lake links).
    #[serde(default)]
    pub mu_id: Option<i64>,
    /// The [`River::mu_id`] of the line this river's end flows into; negative or `None` = it joins no river.
    #[serde(default)]
    pub joins: Option<i64>,
    /// Set when the line reaches the sea (the tool's outlet cell, opaque here).
    #[serde(default)]
    pub outlet: Option<u64>,
    /// True when the line was cut at a stamp or a dropped lake (one of its ends is not a real end).
    #[serde(default)]
    pub clipped: bool,
    /// `[x, y, width_m, level_m]`, guide frame, metres.
    pub points: Vec<[f64; 4]>,
    /// `[head, mouth]` levels, metres: when set, the reader writes every point's level from it, an even fall along the
    /// course (the points' own levels are ignored).
    #[serde(default)]
    pub fall_m: Option<[f64; 2]>,
}

impl River {
    /// Writes the points' levels from [`Self::fall_m`], by distance along the course.
    fn fall(&mut self) {
        let Some([head, mouth]) = self.fall_m else { return };
        let step = |w: &[[f64; 4]]| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        let length: f64 = self.points.windows(2).map(step).sum();
        let mut at = 0.0;
        for i in 0..self.points.len() {
            if i > 0 {
                at += step(&self.points[i - 1..=i]);
            }
            self.points[i][3] = head + (mouth - head) * if length > 0.0 { at / length } else { 0.0 };
        }
    }
}

/// The water network of a guide (format v1).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GuideWater {
    pub sea_level_m: f64,
    pub lakes: Vec<Lake>,
    pub rivers: Vec<River>,
}

#[derive(Deserialize)]
struct FileV1 {
    format: u32,
    #[serde(default)]
    sea_level_m: f64,
    #[serde(default)]
    lakes: Vec<Lake>,
    #[serde(default)]
    rivers: Vec<River>,
}

impl GuideWater {
    /// Reads `water.json` from a guide folder; `None` when it is absent.
    pub fn read(dir: &Path) -> Result<Option<Self>> {
        let path = dir.join("water.json");
        if !path.exists() {
            return Ok(None);
        }
        Self::from_reader(BufReader::new(File::open(path)?)).map(Some)
    }

    /// Parses a `water.json` document.
    pub fn from_reader(r: impl std::io::Read) -> Result<Self> {
        let mut file: FileV1 = serde_json::from_reader(r)?;
        if file.format != FORMAT {
            return Err(Error::Invalid(format!("water format {} (v{FORMAT} expected)", file.format)));
        }
        file.rivers.iter_mut().for_each(River::fall);
        Ok(Self { sea_level_m: file.sea_level_m, lakes: file.lakes, rivers: file.rivers })
    }

    /// Adds another file's lakes and rivers, numbered on after these (ids stay unique).
    pub fn add(&mut self, other: Self) {
        let next = |ids: &mut dyn Iterator<Item = i64>| ids.max().map_or(0, |m| m + 1);
        let (lake, river) = (next(&mut self.lakes.iter().map(|l| l.id)), next(&mut self.rivers.iter().map(|r| r.id)));
        self.lakes.extend((lake..).zip(other.lakes).map(|(id, l)| Lake { id, ..l }));
        self.rivers.extend((river..).zip(other.rivers).map(|(id, r)| River { id, ..r }));
    }

    /// Total river centre-line length, metres (the polyline's, before any smoothing).
    #[must_use]
    pub fn river_length_m(&self) -> f64 {
        self.rivers
            .iter()
            .flat_map(|r| r.points.windows(2))
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum()
    }
}

/// A guide point `(x east, y north)` as engine `(X, Z)`: `(x, −y)` ([`crate::tiles`] "Frames").
#[must_use]
pub fn to_engine_xz(p: [f64; 2]) -> [f64; 2] {
    [p[0], -p[1]]
}
