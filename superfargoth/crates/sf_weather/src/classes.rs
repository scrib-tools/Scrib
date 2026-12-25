//! The climates of a generated world: every place has a climate class ("taiga"), a text file says which climate record
//! each class has ([`ClassClimates`]), and the raster takes the class most common in each square and the height of its ground.
//! The world's makers and the weather know each other through the classes' names only.

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec2;
use serde::Deserialize;
use sf_records::RecordId;

use crate::book::{ClimateIx, WeatherBook};
use crate::frame::BORDER_BAND_M;
use crate::map::ClimateRaster;

/// Which climate each class of a generated world has.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassClimates {
    /// Side of a weather square, meters.
    pub cell_m: f64,
    /// Most squares along a side: a larger world gets larger squares.
    pub most_squares: u32,
    /// Squares of sea around the world, where weather is born that drifts in.
    pub margin: u32,
    /// The climate record of a class that `climates` does not name.
    pub other: String,
    /// Class name to climate record.
    pub climates: BTreeMap<String, String>,
}

/// A world's classes and heights, a sample each, row by row from north to south and west to east.
#[derive(Clone, Copy, Debug)]
pub struct ClassGrid<'a> {
    /// World X, Z of sample (0, 0), meters.
    pub origin: DVec2,
    pub spacing_m: f64,
    pub width: usize,
    /// Index into `names`.
    pub classes: &'a [u8],
    pub names: &'a [String],
    /// Meters; a sample lower than `sea_m` is water.
    pub heights: &'a [f32],
    pub sea_m: f32,
}

impl ClassClimates {
    /// The file's text (RON).
    pub fn parse(text: &str) -> Result<Self, String> {
        ron::from_str(text).map_err(|e| e.to_string())
    }

    /// The raster of `world` over `book`'s climates, with its heights, and the classes on its land that took `other`.
    /// `Err`: a climate the book lacks, squares of no size, or a grid without land or of uneven parts.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn raster(&self, book: &WeatherBook, world: &ClassGrid<'_>) -> Result<(ClimateRaster, Vec<String>), String> {
        let n = world.classes.len();
        if world.width == 0 || n == 0 || !n.is_multiple_of(world.width) || world.heights.len() != n || world.spacing_m.is_nan() || world.spacing_m <= 0.0 {
            return Err(format!("{n} classes and {} heights in rows of {}, {} m apart", world.heights.len(), world.width, world.spacing_m));
        }
        if !(self.cell_m.is_finite() && self.cell_m > 0.0 && self.most_squares > 0) {
            return Err(format!("at most {} squares of {} m", self.most_squares, self.cell_m));
        }
        let climate = |id: &str| book.climate(&RecordId::new(id)).ok_or_else(|| format!("no climate {id}"));
        let other = climate(&self.other)?;
        let mut of_class = Vec::with_capacity(world.names.len());
        for name in world.names {
            of_class.push(self.climates.get(name).map(|id| climate(id).map_err(|e| format!("{name}: {e}"))).transpose()?);
        }
        let size = DVec2::new(world.width as f64, (n / world.width) as f64) * world.spacing_m;
        let cell = self.cell_m.max(size.max_element() / f64::from(self.most_squares));
        let inner = (size / cell).ceil().max(DVec2::ONE).as_uvec2();
        let margin = self.margin as usize;
        let (w, h) = (inner.x as usize + 2 * margin, inner.y as usize + 2 * margin);
        // Per square: samples of land and water, land samples per climate, the sum of heights over the sea.
        let mut squares = vec![(0_u32, 0_u32, BTreeMap::<ClimateIx, u32>::new(), 0.0_f64); w * h];
        let mut unnamed = BTreeSet::new();
        for (i, (&class, &height)) in world.classes.iter().zip(world.heights).enumerate() {
            let at = DVec2::new((i % world.width) as f64 + 0.5, (i / world.width) as f64 + 0.5) * world.spacing_m / cell;
            let square = &mut squares[margin + at.x as usize + (margin + at.y as usize) * w];
            if height < world.sea_m || height.is_nan() {
                square.1 += 1;
                continue;
            }
            let known = of_class.get(usize::from(class)).copied().flatten();
            if known.is_none() {
                unnamed.insert(usize::from(class));
            }
            square.0 += 1;
            *square.2.entry(known.unwrap_or(other)).or_default() += 1;
            square.3 += f64::from(height - world.sea_m);
        }
        // Half water or more is sea; equal shares go to the lower climate.
        let owner = |s: &(u32, u32, BTreeMap<ClimateIx, u32>, f64)| {
            let most = s.2.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)));
            most.filter(|_| s.0 > s.1).map(|(c, _)| *c)
        };
        let cells: Vec<_> = squares.iter().map(owner).collect();
        // Samples stand in the middle of their piece of ground.
        let corner = world.origin - DVec2::splat(world.spacing_m * 0.5) - DVec2::splat(cell * f64::from(self.margin));
        let mut raster = ClimateRaster::new(corner, cell, w as u32, h as u32, &cells, BORDER_BAND_M).ok_or("no land")?;
        raster.set_heights(|p| {
            let at = ((p - corner) / cell).floor().max(DVec2::ZERO);
            let s = &squares[(at.x as usize).min(w - 1) + (at.y as usize).min(h - 1) * w];
            (s.3 / f64::from((s.0 + s.1).max(1))) as f32
        });
        let unnamed = unnamed.into_iter().map(|c| world.names.get(c).cloned().unwrap_or_else(|| format!("class {c}"))).collect();
        Ok((raster, unnamed))
    }
}
