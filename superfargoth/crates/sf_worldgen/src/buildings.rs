//! **The houses of a world folder** (`buildings.json`, format 1; WG-G3): plain shapes for the places an offline tool laid
//! out (`worldgen-houses`), until a game puts its own models there. Generic: a look is a stand-in's
//! ([`crate::standin`]), a house its rectangle, turn and height.
//!
//! **File.** `{ "format": 1, "looks": { "<look>": StandinLook }, "buildings": [{ "id", "site", "look", "at": [x, y],
//! "yaw_deg", "size_m": [along the ridge, across], "height_m" }] }`, guide frame (x east, y north, metres);
//! `yaw_deg` turns counter-clockwise seen from above. The file knows no height over the sea: [`Buildings::seat`] stands
//! each house on the ground the caller shows.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::sites::Site;
use crate::standin::StandinLook;
use crate::{Error, Result};

/// The file inside a world folder.
// tunables: const (file name)
pub const FILE: &str = "buildings.json";
/// The format this module reads.
// tunables: const (format version)
pub const FORMAT: u32 = 1;
/// Where the floor lies between the lowest (0) and the highest (1) ground under a house's corners: cut in a little on
/// the high side, on its foundation on the low one.
// tunables: const (geometry of a stand-in, gone with the first real house)
const FLOOR: f64 = 0.65;

/// Trodden ground round a house, m.
// tunables: const (a stand-in's surroundings, gone with the first real yard)
const GRASS_GAP_M: f64 = 1.0;

/// One house.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Building {
    pub id: String,
    /// Key of its site in `sites.json`.
    pub site: String,
    /// Its look in [`Buildings::looks`].
    pub look: String,
    pub at: [f64; 2],
    #[serde(default)]
    pub yaw_deg: f64,
    /// Along the ridge, across it.
    pub size_m: [f64; 2],
    pub height_m: f64,
}

impl Building {
    /// Its corners, guide frame.
    #[must_use]
    pub fn corners(&self) -> [[f64; 2]; 4] {
        let (sin, cos) = self.yaw_deg.to_radians().sin_cos();
        let (u, v) = (0.5 * self.size_m[0], 0.5 * self.size_m[1]);
        [[u, v], [-u, v], [-u, -v], [u, -v]].map(|[a, b]| [self.at[0] + a * cos - b * sin, self.at[1] + a * sin + b * cos])
    }
}

/// The houses of a folder.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Buildings {
    pub looks: BTreeMap<String, StandinLook>,
    pub all: Vec<Building>,
}

#[derive(Deserialize)]
struct FileV1 {
    format: u32,
    looks: BTreeMap<String, StandinLook>,
    buildings: Vec<Building>,
}

impl Buildings {
    /// Reads `buildings.json` of a world folder; `None` when it is absent.
    ///
    /// # Errors
    /// A file that does not read, another format, a house without a look, area or height, an id twice.
    pub fn read(dir: &Path) -> Result<Option<Self>> {
        match std::fs::read_to_string(dir.join(FILE)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            t => Self::parse(&t?).map(Some),
        }
    }

    /// # Errors
    /// See [`Self::read`].
    pub fn parse(text: &str) -> Result<Self> {
        let f: FileV1 = serde_json::from_str(text)?;
        if f.format != FORMAT {
            return Err(Error::Invalid(format!("{FILE} format {} (v{FORMAT} expected)", f.format)));
        }
        for (name, look) in &f.looks {
            look.check(name)?;
        }
        let mut ids = std::collections::BTreeSet::new();
        for b in &f.buildings {
            let sound = b.at.iter().chain([&b.yaw_deg]).all(|v| v.is_finite()) && b.size_m.iter().chain([&b.height_m]).all(|v| v.is_finite() && *v > 0.0);
            if !sound || !f.looks.contains_key(&b.look) || !ids.insert(b.id.as_str()) {
                return Err(Error::Invalid(format!("{FILE}: house {:?}: a known look, a size over 0 and an id of its own expected", b.id)));
            }
        }
        Ok(Self { looks: f.looks, all: f.buildings })
    }

    /// `sites` with every place that has houses here taken apart into them, each house its own footprint: what grows low
    /// (grass) may stand between them, where a place's whole extent would lie bare.
    #[must_use]
    pub fn apart(&self, sites: Vec<Site>) -> Vec<Site> {
        let mut by_site: BTreeMap<&str, Vec<&Building>> = BTreeMap::new();
        for b in &self.all {
            by_site.entry(&b.site).or_default().push(b);
        }
        let split = |s: Site| match by_site.get(s.key.as_str()) {
            None => vec![s],
            Some(houses) => houses
                .iter()
                .map(|b| Site { key: b.id.clone(), centre_m: b.at, footprint: b.corners().to_vec(), clearing_m: s.clearing_m.min(GRASS_GAP_M), ..s.clone() })
                .collect(),
        };
        sites.into_iter().flat_map(split).collect()
    }

    /// Each house with the height of its floor on `ground(x, y)`.
    pub fn seat<'a>(&'a self, ground: &'a dyn Fn(f64, f64) -> f64) -> impl Iterator<Item = (&'a Building, f64)> {
        self.all.iter().map(|b| {
            let z = b.corners().map(|[x, y]| ground(x, y));
            let (lo, hi) = z.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &z| (lo.min(z), hi.max(z)));
            (b, lo + (hi - lo) * FLOOR)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"{ "format": 1, "producer": "test",
        "looks": { "plain_gable": { "shape": "gable", "color": [0.4, 0.4, 0.4], "crown_from": 0.6 } },
        "buildings": [{ "id": "a#0", "site": "a", "look": "plain_gable", "at": [100, 50], "yaw_deg": 90, "size_m": [12, 6], "height_m": 5 }] }"#;

    #[test]
    fn a_house_stands_on_its_slope() {
        let b = Buildings::parse(TEXT).unwrap();
        // Turned a quarter, the ridge runs north: 12 m along y, 6 m along x.
        let c = b.all[0].corners();
        assert!(c.iter().all(|p| (p[0] - 100.0).abs() - 3.0 < 1e-9 && (p[1] - 50.0).abs() - 6.0 < 1e-9));
        let slope = |x: f64, _: f64| 0.5 * x;
        let (_, floor) = b.seat(&slope).next().unwrap();
        assert!((floor - (48.5 + 3.0 * FLOOR)).abs() < 1e-9, "{floor}");
    }

    #[test]
    fn what_does_not_hold_is_refused() {
        for (from, to) in [("\"format\": 1", "\"format\": 2"), ("\"look\": \"plain_gable\"", "\"look\": \"none\""), ("[12, 6]", "[12, 0]")] {
            assert!(Buildings::parse(&TEXT.replacen(from, to, 1)).is_err(), "{to}");
        }
    }
}
