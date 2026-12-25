//! What a ship is (`docs/specs/ships.md`), as data: boxes one stands on, one box that displaces water, rooms that stay dry,
//! what sails, steers and holds it ([`Sail`], [`Rudder`], [`Anchor`]), and where that is worked by hand ([`Station`]).
//! The ship's own frame: metres, the bow toward -z, y up, the origin at the keel's middle.

use std::f32::consts::PI;

use glam::Vec3;
use serde::{Deserialize, Serialize};

mod alone;
mod sail;
mod station;
#[cfg(test)]
mod tests_sail;

pub use sail::{Anchor, Controls, Glide, Motion, Push, Rudder, Sail, Trim};
pub use station::{Control, Push as StickPush, Station, Work};

/// Most cells of a hull's floating box: each asks the water once a tick.
pub const MAX_CELLS: u32 = 64; // tunables: const (a guard against a typing error in a file)

/// A box, its place the middle of its bottom.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub size: Vec3,
    pub at: Vec3,
}

impl Part {
    /// Its middle.
    #[must_use]
    pub fn center(&self) -> Vec3 {
        self.at + Vec3::Y * 0.5 * self.size.y
    }

    /// Its eight corners.
    #[must_use]
    pub fn corners(&self) -> Vec<Vec3> {
        let half = 0.5 * self.size;
        (0..8).map(|i| self.center() + half * Vec3::new(side(i & 1), side(i & 2), side(i & 4))).collect()
    }

    fn sound(&self) -> bool {
        self.size.is_finite() && self.at.is_finite() && self.size.min_element() > 0.0
    }
}

fn side(bit: u32) -> f32 {
    if bit == 0 { -1.0 } else { 1.0 }
}

/// The space of the hull that displaces water, cut into `cells` along x, y and z.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Displaces {
    pub size: Vec3,
    pub at: Vec3,
    pub cells: [u32; 3],
}

/// One cell of [`Displaces`]: a ball of water it can push away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub center: Vec3,
    pub radius: f32,
    pub volume: f32,
}

/// A ship. One more is one more of these in a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipDef {
    /// All of it, ballast and rigging too, kg.
    pub mass_kg: f32,
    /// What one stands on and walks against. Their middle is where the ship's weight sits.
    pub parts: Vec<Part>,
    pub displaces: Displaces,
    /// Rooms without water, however deep they lie.
    #[serde(default)]
    pub dry: Vec<Part>,
    #[serde(default)]
    pub glide: Glide,
    #[serde(default)]
    pub sails: Vec<Sail>,
    /// 0 to 1: a set sail pulls ahead by at least this share of what a following wind would, however badly it is turned.
    #[serde(default)]
    pub forgiving: f32,
    #[serde(default)]
    pub rudder: Option<Rudder>,
    #[serde(default)]
    pub anchor: Option<Anchor>,
    #[serde(default)]
    pub stations: Vec<Station>,
}

impl ShipDef {
    /// The cells that carry it; their volumes add up to the whole box.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn cells(&self) -> Vec<Cell> {
        let d = &self.displaces;
        let [nx, ny, nz] = d.cells;
        let step = d.size / Vec3::new(nx as f32, ny as f32, nz as f32);
        let low = d.at - Vec3::new(0.5 * d.size.x, 0.0, 0.5 * d.size.z);
        let volume = step.x * step.y * step.z;
        let radius = (3.0 * volume / (4.0 * PI)).cbrt();
        let index = (0..nx).flat_map(|x| (0..ny).flat_map(move |y| (0..nz).map(move |z| (x, y, z))));
        index.map(|(x, y, z)| Cell { center: low + step * (Vec3::new(x as f32, y as f32, z as f32) + 0.5), radius, volume }).collect()
    }

    /// Its weight over the water it can displace, kg/m3: under the water's own it floats.
    #[must_use]
    pub fn density(&self) -> f32 {
        let s = self.displaces.size;
        self.mass_kg / (s.x * s.y * s.z)
    }

    /// What is wrong with it.
    #[must_use]
    pub fn problem(&self) -> Option<&'static str> {
        let d = &self.displaces;
        if !(self.mass_kg.is_finite() && self.mass_kg > 0.0) {
            Some("mass_kg must be > 0")
        } else if self.parts.is_empty() || !self.parts.iter().chain(&self.dry).all(Part::sound) {
            Some("needs parts, and every size > 0")
        } else if !(Part { size: d.size, at: d.at }).sound() {
            Some("displaces: every size must be > 0")
        } else if d.cells.iter().try_fold(1_u32, |n, c| n.checked_mul(*c)).is_none_or(|n| n == 0 || n > MAX_CELLS) {
            Some("displaces: between 1 and 64 cells")
        } else {
            self.rigging_problem()
        }
    }

    fn rigging_problem(&self) -> Option<&'static str> {
        let good = |v: f32| v.is_finite() && v >= 0.0;
        if !(good(self.glide.ahead) && good(self.glide.across)) {
            Some("glide: both must be >= 0")
        } else if !(0.0..=1.0).contains(&self.forgiving) {
            Some("forgiving: between 0 and 1")
        } else if !self.sails.iter().all(|s| s.at.is_finite() && s.yard.is_finite() && good(s.area_m2) && good(s.drawn_m2) && (0.0..=90.0).contains(&s.swing_deg)) {
            Some("sails: area_m2 >= 0, swing_deg between 0 and 90")
        } else if !self.rudder.is_none_or(|r| r.at.is_finite() && good(r.area_m2) && (0.0..=90.0).contains(&r.swing_deg)) {
            Some("rudder: area_m2 >= 0, swing_deg between 0 and 90")
        } else if !self.anchor.is_none_or(|a| a.at.is_finite() && good(a.chain_m) && good(a.slack_m) && good(a.holds_n)) {
            Some("anchor: chain_m, slack_m and holds_n must be >= 0")
        } else {
            self.stations_problem()
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn raft() -> ShipDef {
        let hull = Part { size: Vec3::new(4.0, 2.0, 10.0), at: Vec3::ZERO };
        ShipDef { mass_kg: 40_000.0, parts: vec![hull], displaces: Displaces { size: hull.size, at: hull.at, cells: [2, 1, 5] }, dry: Vec::new(), glide: Glide::default(), sails: Vec::new(), forgiving: 0.0, rudder: None, anchor: None, stations: Vec::new() }
    }

    #[test]
    fn the_cells_fill_the_box_and_balance_about_its_middle() {
        let cells = raft().cells();
        assert_eq!(cells.len(), 10);
        assert!((cells.iter().map(|c| c.volume).sum::<f32>() - 80.0).abs() < 1e-3);
        let middle = cells.iter().map(|c| c.center).sum::<Vec3>() / 10.0;
        assert!(middle.distance(Vec3::Y) < 1e-4, "{middle}");
        assert!((raft().density() - 500.0).abs() < 1e-3);
    }

    #[test]
    fn a_ship_that_cannot_be_is_named() {
        assert_eq!(raft().problem(), None);
        let cells = |c| ShipDef { displaces: Displaces { cells: c, ..raft().displaces }, ..raft() }.problem();
        assert!(cells([0, 1, 1]).is_some() && cells([9, 9, 9]).is_some() && cells([u32::MAX, 2, 1]).is_some());
        assert!(ShipDef { parts: Vec::new(), ..raft() }.problem().is_some());
        assert!(ShipDef { mass_kg: 0.0, ..raft() }.problem().is_some());
    }
}
