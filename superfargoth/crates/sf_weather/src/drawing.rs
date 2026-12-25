//! A world's climates drawn as letters in a text file: one letter is one square. For a level or a small made-up world;
//! a big one builds its [`ClimateRaster`] from its own data.

use std::collections::BTreeMap;

use glam::DVec2;
use serde::Deserialize;
use sf_records::RecordId;

use crate::book::WeatherBook;
use crate::map::ClimateRaster;
use crate::frame::BORDER_BAND_M;

/// Which climate lies where.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClimateDrawing {
    /// Side of a square, meters.
    pub cell_m: f64,
    /// World X, Z of the first letter's outer corner (north-west), meters.
    #[serde(default)]
    pub corner: (f64, f64),
    /// The climate record of each letter. A space is sea.
    pub legend: BTreeMap<char, String>,
    /// Rows from north to south, letters from west to east; short rows end in sea.
    pub squares: Vec<String>,
}

impl ClimateDrawing {
    /// A drawing file's text (RON).
    pub fn parse(text: &str) -> Result<Self, String> {
        ron::from_str(text).map_err(|e| e.to_string())
    }

    /// The drawing over `book`'s climates. `Err`: a letter without a climate, a climate the book lacks, or no land.
    pub fn raster(&self, book: &WeatherBook) -> Result<ClimateRaster, String> {
        if !(self.cell_m.is_finite() && self.cell_m > 0.0) {
            return Err(format!("squares of {} m", self.cell_m));
        }
        let mut climates = BTreeMap::new();
        for (letter, id) in &self.legend {
            climates.insert(*letter, book.climate(&RecordId::new(id)).ok_or_else(|| format!("{letter:?}: no climate {id}"))?);
        }
        let width = self.squares.iter().map(|r| r.chars().count()).max().unwrap_or(0);
        let mut cells = Vec::with_capacity(width * self.squares.len());
        for row in &self.squares {
            for letter in row.chars().chain(std::iter::repeat(' ')).take(width) {
                cells.push(match climates.get(&letter) {
                    Some(c) => Some(*c),
                    None if letter == ' ' => None,
                    None => return Err(format!("the letter {letter:?} is not in the legend")),
                });
            }
        }
        let size = |n: usize| u32::try_from(n).map_err(|_| "too many squares".to_owned());
        ClimateRaster::new(DVec2::from(self.corner), self.cell_m, size(width)?, size(self.squares.len())?, &cells, BORDER_BAND_M).ok_or_else(|| "no land".to_owned())
    }
}
