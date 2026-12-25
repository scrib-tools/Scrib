//! Which herds live in one square of the world.
//!
//! Each kind draws for itself, by its name: a kind added to or taken out of the file moves no other kind's herds.

use glam::DVec2;

use crate::kinds::{Hat, Kind, WildlifeFile};
use crate::{mix, unit};

/// Side of the squares herds are drawn in, m.
// tunables: const (the lattice of the draw: another value is another world, not another look)
pub const SQUARE_M: f64 = 512.0;

const M2_PER_KM2: f64 = 1e6;

/// What the ground is like at a point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spot {
    pub class: Option<String>,
    pub temperature_c: f64,
    pub slope_deg: f64,
    pub altitude_m: f64,
    pub water_distance_m: f64,
    /// Share of the ground near it under trees, 0 to 1.
    pub woods: f64,
}

/// The world as placement asks it.
pub trait Habitat {
    /// `None`: water, a road, a settlement, off the map: nobody lives there.
    fn spot(&self, at: DVec2) -> Option<Spot>;
}

/// A herd at home.
#[derive(Clone, Debug, PartialEq)]
pub struct Home {
    /// Its own number: the same herd has the same one each time.
    pub id: u64,
    /// Index into [`WildlifeFile::kinds`].
    pub kind: usize,
    pub at: DVec2,
    pub count: u32,
}

/// The square a point lies in.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // a world's squares fit
pub fn square_of(at: DVec2) -> (i32, i32) {
    ((at.x / SQUARE_M).floor() as i32, (at.y / SQUARE_M).floor() as i32)
}

fn hat(h: Option<Hat>, x: f64) -> f64 {
    let Some([none_below, full_from, full_to, none_above]) = h else { return 1.0 };
    if x < none_below || x > none_above {
        0.0
    } else if x < full_from {
        (x - none_below) / (full_from - none_below)
    } else if x > full_to {
        (none_above - x) / (none_above - full_to)
    } else {
        1.0
    }
}

/// How well `spot` suits `kind`, 0 to 1.
#[must_use]
pub fn suits(kind: &Kind, spot: &Spot) -> f64 {
    if !kind.classes.is_empty() && !spot.class.as_ref().is_some_and(|c| kind.classes.contains(c)) {
        return 0.0;
    }
    hat(kind.hat_temperature_c, spot.temperature_c)
        * hat(kind.hat_slope_deg, spot.slope_deg)
        * hat(kind.hat_altitude_m, spot.altitude_m)
        * hat(kind.hat_water_distance_m, spot.water_distance_m)
        * hat(kind.hat_woods, spot.woods)
}

/// The herds whose home lies in `square`.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn herds_in(file: &WildlifeFile, seed: u64, world: &dyn Habitat, square: (i32, i32)) -> Vec<Home> {
    let mut out = Vec::new();
    let corner = DVec2::new(f64::from(square.0), f64::from(square.1)) * SQUARE_M;
    for (index, kind) in file.kinds.iter().enumerate() {
        let name = kind.name.bytes().fold(mix(seed), |h, b| mix(h ^ u64::from(b)));
        let here = mix(mix(name ^ u64::from(square.0.cast_unsigned())) ^ u64::from(square.1.cast_unsigned()));
        // As many tries as herds would live here if all of it suited them; the rest of the number by chance.
        let mean = kind.herds_per_km2 * SQUARE_M * SQUARE_M / M2_PER_KM2;
        let tries = (mean + unit(here)).floor() as u64;
        for t in 0..tries {
            let id = mix(here ^ (t + 1));
            let draw = |k: u64| unit(mix(id ^ k));
            let at = corner + DVec2::new(draw(1), draw(2)) * SQUARE_M;
            if world.spot(at).is_some_and(|s| suits(kind, &s) > draw(3)) {
                let [fewest, most] = kind.herd;
                let count = fewest + (draw(4) * f64::from(most - fewest + 1)) as u32;
                out.push(Home { id, kind: index, at, count });
            }
        }
    }
    out
}

/// The herds a file puts down by hand.
#[must_use]
pub fn herds_by_hand(file: &WildlifeFile) -> Vec<Home> {
    (1u64..)
        .zip(&file.herds)
        .filter_map(|(n, h)| Some(Home { id: mix(n), kind: file.kind(&h.kind)?, at: h.at.into(), count: h.count }))
        .collect()
}
