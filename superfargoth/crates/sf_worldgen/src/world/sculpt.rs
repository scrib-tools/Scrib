//! **Ground shaped by hand, kept over a new bake** (`docs/specs/worldgen-sculpt.md`): a world's `heights.f32` may be changed in any
//! program; the next [`super::run_world`] into the same folder finds what the hand did and lays it on the new ground, before climate, cliffs,
//! rocks and plants are worked out from it.
//!
//! The idea of keeping the last build beside the ground and taking the difference is Renzora's (`renzora_terrain_graph/src/apply.rs`
//! @b16ad202f, MIT or Apache-2.0); no code was taken.
//!
//! In the world's folder, `sculpt/`:
//! - `ground.f32`: what the last bake made, without the hand, on the grid of `heights.f32`.
//! - `<x>_<y>.f32`: what the hand did, metres to add, [`TILE`] x [`TILE`] samples; tile (0, 0) begins at the grid's north-west corner.
//! - `sculpt.json`: the grid the tiles stand on. Tiles and this file alone, laid into an empty folder, shape a new bake too.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::ground::Frame;
use crate::guide::Guide;
use crate::{Error, Result};

pub const DIR: &str = "sculpt";
const INDEX: &str = "sculpt.json";
const GROUND: &str = "ground.f32";
// tunables: const (file layout: samples along a tile's edge)
const TILE: usize = 64;
// tunables: const (format: a smaller difference is what adding and rounding leave behind)
const STILL_M: f32 = 0.0005;
// tunables: const (file format version)
const FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Index {
    format: u32,
    dims: [usize; 2],
    spacing_m: f64,
    origin_m: [f64; 2],
    /// Tile places, west to east, then north to south.
    tiles: Vec<[usize; 2]>,
}

/// What a bake did with it (in `world.json`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SculptStats {
    /// Samples the hand changed.
    pub samples: usize,
    pub highest_m: f32,
    pub deepest_m: f32,
    /// How far the generated ground moved under it since the last bake, at most, and where: that place wants a look.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moved: Option<([f64; 2], f32)>,
    /// Changed samples that lie outside of the new world and are gone.
    pub outside: usize,
}

/// What the hand did, on the grid it was done on.
#[derive(Debug, Clone)]
pub struct Sculpt {
    frame: Frame,
    delta: Vec<f32>,
    /// The generated ground under it, when it is known.
    ground: Option<Vec<f32>>,
}

fn floats(path: &Path, n: usize) -> Result<Vec<f32>> {
    let raw = fs::read(path)?;
    let v: Vec<f32> = raw.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
    if raw.len() != n * 4 || v.iter().any(|z| !z.is_finite()) {
        return Err(Error::Invalid(format!("{}: {} bytes, {} expected, all of them finite numbers", path.display(), raw.len(), n * 4)));
    }
    Ok(v)
}

fn write_floats(path: &Path, v: impl Iterator<Item = f32>) -> Result<()> {
    Ok(fs::write(path, v.flat_map(f32::to_le_bytes).collect::<Vec<u8>>())?)
}

impl Sculpt {
    /// What the hand did to the world in `dir`; none when there is no world or nothing was changed.
    ///
    /// # Errors
    /// A broken file, or a world changed by hand of which no earlier ground is known: baking over it would lose the work.
    pub fn read(dir: &Path) -> Result<Option<Self>> {
        let own = dir.join(DIR);
        if dir.join("heights.f32").exists() && own.join(GROUND).exists() {
            let g = Guide::read(dir)?;
            let ground = floats(&own.join(GROUND), g.heights.len())?;
            let delta = g.heights.iter().zip(&ground).map(|(z, g)| Some(z - g).filter(|d| d.abs() > STILL_M).unwrap_or(0.0)).collect();
            return Ok(Some(Self { frame: Frame { w: g.w, h: g.h, spacing_m: g.spacing_m, origin_m: g.origin_m }, delta, ground: Some(ground) }).filter(Self::any));
        }
        if own.join(INDEX).exists() {
            return Self::from_tiles(&own).map(|s| Some(s).filter(Self::any));
        }
        // Baked before this existed: `world.json` still knows the file it wrote.
        let known = fs::read_to_string(dir.join("world.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
        if let (Some(known), Ok(now)) = (known.as_ref().and_then(|w| w["files"]["heights.f32"].as_str()), fs::read(dir.join("heights.f32")))
            && blake3::hash(&now).to_hex().as_str() != known
        {
            return Err(Error::Invalid(format!(
                "{}: heights.f32 was changed by hand, and the ground it was made from is not known, so a new bake would lose the work. Move the file away to bake without it.",
                dir.display()
            )));
        }
        Ok(None)
    }

    fn from_tiles(own: &Path) -> Result<Self> {
        let index: Index = serde_json::from_str(&fs::read_to_string(own.join(INDEX))?)?;
        let [w, h] = index.dims;
        let sound = index.format == FORMAT && index.spacing_m.is_finite() && index.spacing_m > 0.0 && index.origin_m.iter().all(|m| m.is_finite());
        if !sound || w < 2 || h < 2 || w.checked_mul(h).is_none_or(|n| n >= 1 << 31) {
            return Err(Error::Invalid(format!("{}: no grid of format {FORMAT}", own.join(INDEX).display())));
        }
        let mut delta = vec![0.0; w * h];
        for [tx, ty] in index.tiles {
            if tx >= w.div_ceil(TILE) || ty >= h.div_ceil(TILE) {
                return Err(Error::Invalid(format!("{}: tile {tx}_{ty} lies outside of its grid", own.join(INDEX).display())));
            }
            for (i, d) in floats(&own.join(format!("{tx}_{ty}.f32")), TILE * TILE)?.into_iter().enumerate() {
                let (x, y) = (tx * TILE + i % TILE, ty * TILE + i / TILE);
                if x < w && y < h {
                    delta[y * w + x] = d;
                }
            }
        }
        Ok(Self { frame: Frame { w, h, spacing_m: index.spacing_m, origin_m: index.origin_m }, delta, ground: None })
    }

    fn any(&self) -> bool {
        self.delta.iter().any(|d| *d != 0.0)
    }

    /// `v` at a place, linear between samples; none outside of the grid.
    fn at(&self, v: &[f32], p: [f64; 2]) -> Option<f32> {
        let f = &self.frame;
        let (x, y) = ((p[0] - f.origin_m[0]) / f.spacing_m, (f.origin_m[1] - p[1]) / f.spacing_m);
        // A sample on a sample is that sample, not a mix with a neighbour a rounding error away.
        let snap = |t: f64| if (t - t.round()).abs() < 1e-6 { t.round() } else { t };
        let (x, y) = (snap(x), snap(y));
        if x < 0.0 || y < 0.0 || x > (f.w - 1) as f64 || y > (f.h - 1) as f64 {
            return None;
        }
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(f.w - 1), (y0 + 1).min(f.h - 1));
        let (s, t) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
        let row = |y: usize| v[y * f.w + x0] * (1.0 - s) + v[y * f.w + x1] * s;
        Some(row(y0) * (1.0 - t) + row(y1) * t)
    }

    /// Adds it to a new ground on any grid.
    pub fn lay_on(&self, f: &Frame, heights: &mut [f64]) -> SculptStats {
        let mut s = SculptStats::default();
        for (i, z) in heights.iter_mut().enumerate() {
            let p = f.at(i);
            let Some(d) = self.at(&self.delta, p).filter(|d| *d != 0.0) else { continue };
            if let Some(old) = self.ground.as_ref().and_then(|g| self.at(g, p)) {
                let by = *z as f32 - old;
                if by.abs() > s.moved.map_or(STILL_M, |(_, m)| m.abs()) {
                    s.moved = Some((p, by));
                }
            }
            *z += f64::from(d);
            s.samples += 1;
            s.highest_m = s.highest_m.max(d);
            s.deepest_m = s.deepest_m.min(d);
        }
        let last = f.at(f.w * f.h - 1);
        s.outside = (0..self.delta.len())
            .filter(|&i| self.delta[i] != 0.0)
            .filter(|&i| {
                let p = self.frame.at(i);
                p[0] < f.origin_m[0] - 1e-6 || p[1] > f.origin_m[1] + 1e-6 || p[0] > last[0] + 1e-6 || p[1] < last[1] - 1e-6
            })
            .count();
        s
    }
}

/// Writes a bake's `heights.f32` and what the next one needs to find the hand's work again. `ground` is the bake without the hand.
/// A bake that breaks off in here loses nothing: the tiles stand before the heights change.
pub(super) fn write(dir: &Path, f: &Frame, ground: &[f32], heights: &[f32]) -> Result<()> {
    let own = dir.join(DIR);
    fs::create_dir_all(&own)?;
    let delta: Vec<f32> = heights.iter().zip(ground).map(|(z, g)| z - g).collect();
    let mut tiles = Vec::new();
    for (ty, tx) in (0..f.h.div_ceil(TILE)).flat_map(|y| (0..f.w.div_ceil(TILE)).map(move |x| (y, x))) {
        let of = |i: usize| {
            let (x, y) = (tx * TILE + i % TILE, ty * TILE + i / TILE);
            if x < f.w && y < f.h { Some(delta[y * f.w + x]).filter(|d| d.abs() > STILL_M).unwrap_or(0.0) } else { 0.0 }
        };
        if (0..TILE * TILE).any(|i| of(i) != 0.0) {
            write_floats(&own.join(format!("{tx}_{ty}.f32")), (0..TILE * TILE).map(of))?;
            tiles.push([tx, ty]);
        }
    }
    let index = Index { format: FORMAT, dims: [f.w, f.h], spacing_m: f.spacing_m, origin_m: f.origin_m, tiles };
    fs::write(own.join(INDEX), serde_json::to_string(&index)?)?;
    match fs::remove_file(own.join(GROUND)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    write_floats(&dir.join("heights.f32"), heights.iter().copied())?;
    // Last: with it there, a difference is the hand's.
    write_floats(&own.join(GROUND), ground.iter().copied())?;
    // Tiles of an earlier bake that are empty now.
    for e in fs::read_dir(&own)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let place = name.strip_suffix(".f32").and_then(|n| n.split_once('_')).and_then(|(x, y)| Some([x.parse().ok()?, y.parse().ok()?]));
        if place.is_some_and(|p| !index.tiles.contains(&p)) {
            fs::remove_file(e.path())?;
        }
    }
    Ok(())
}

/// Heights of a picture's darkest and lightest grey, and the picture's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PictureRange {
    pub low_m: f32,
    pub high_m: f32,
    pub dims: [usize; 2],
}

/// The range leaves room above and below for the hand. It follows from the heights alone, so the way back finds the same.
fn range(g: &Guide) -> PictureRange {
    let (low, high) = g.heights.iter().fold((f32::MAX, f32::MIN), |(a, b), &z| (a.min(z), b.max(z)));
    // tunables: const (picture format: a quarter of the relief as room, at least 50 m)
    let room = ((high - low) * 0.25).max(50.0);
    PictureRange { low_m: (low - room).floor(), high_m: (high + room).ceil(), dims: [g.w, g.h] }
}

fn grey(z: f32, r: &PictureRange) -> u16 {
    ((z - r.low_m) / (r.high_m - r.low_m) * f32::from(u16::MAX)).round() as u16
}

/// The heights as a 16-bit grey PNG that sculpting and painting programs open: `sculpt/heights.png`.
///
/// # Errors
/// The folder holds no world, or the picture cannot be written.
pub fn picture_out(dir: &Path) -> Result<(PathBuf, PictureRange)> {
    let g = Guide::read(dir)?;
    let r = range(&g);
    let path = dir.join(DIR).join("heights.png");
    fs::create_dir_all(dir.join(DIR))?;
    let side = |n: usize| u32::try_from(n).map_err(|_| Error::Invalid("the world is too large for a picture".into()));
    let mut enc = png::Encoder::new(std::io::BufWriter::new(fs::File::create(&path)?), side(g.w)?, side(g.h)?);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Sixteen);
    enc.write_header()?.write_image_data(&g.heights.iter().flat_map(|&z| grey(z, &r).to_be_bytes()).collect::<Vec<u8>>())?;
    Ok((path, r))
}

/// Takes a changed `picture` of [`picture_out`] into `heights.f32`: only where its grey is another, so 16 bits cost the rest nothing.
/// Returns how many samples changed. The world is baked again afterwards.
///
/// # Errors
/// A picture of another size or without 16 bits of grey, a folder without a world, or one whose generated ground is not known.
pub fn picture_in(dir: &Path, picture: &Path) -> Result<usize> {
    let mut g = Guide::read(dir)?;
    if !dir.join(DIR).join(GROUND).exists() {
        return Err(Error::Invalid(format!("{}: baked before hand work was kept; bake it once more first", dir.display())));
    }
    let r = range(&g);
    let bad = |what: &str| Error::Invalid(format!("{}: {what}", picture.display()));
    let mut reader = png::Decoder::new(std::io::BufReader::new(fs::File::open(picture)?)).read_info().map_err(|e| bad(&e.to_string()))?;
    let (w, h) = (reader.info().width as usize, reader.info().height as usize);
    if [w, h] != r.dims {
        return Err(bad(&format!("{w} x {h} pixels, the world has {} x {}", r.dims[0], r.dims[1])));
    }
    if reader.info().bit_depth != png::BitDepth::Sixteen {
        return Err(bad("8 bits of grey are steps of metres; save it with 16"));
    }
    // Programs save grey as RGB or with an alpha channel; the first channel is the height.
    let step = reader.info().bytes_per_pixel();
    let mut px = vec![0; reader.output_buffer_size().ok_or_else(|| bad("too large"))?];
    reader.next_frame(&mut px).map_err(|e| bad(&e.to_string()))?;
    let mut changed = 0;
    for (z, p) in g.heights.iter_mut().zip(px.chunks_exact(step)) {
        let (old, new) = (grey(*z, &r), u16::from_be_bytes([p[0], p[1]]));
        if old != new {
            *z += (f32::from(new) - f32::from(old)) / f32::from(u16::MAX) * (r.high_m - r.low_m);
            changed += 1;
        }
    }
    if changed > 0 {
        let whole = dir.join("heights.f32.new");
        write_floats(&whole, g.heights.iter().copied())?;
        fs::rename(whole, dir.join("heights.f32"))?;
    }
    Ok(changed)
}
