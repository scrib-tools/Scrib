//! The ground from the sketch: uplift against erosion on a coarse grid (stream power on varied rock, stopped young),
//! refined on the output grid, then the landform operators.

use rayon::prelude::*;

use super::recipe::RegionLook;
use super::sketch::Sketch;
use crate::geology::{BaseGrid, GeologyParams, GeologyTable};
use crate::guide::RegionMap;
use crate::lem::{LemParams, MfdLaw, Stop, evolve};
use crate::perturb::value_noise;
use crate::resample::bicubic;
use crate::{Error, Grid, Result};

/// A grid's place in the world: sample (0, 0) is the north-west corner.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub spacing_m: f64,
    pub origin_m: [f64; 2],
}

impl Frame {
    /// A grid over `extent_m` (plus `margin_m` on every side) centred on (0, 0).
    pub fn new(extent_m: [f64; 2], margin_m: f64, spacing_m: f64) -> Self {
        let n = extent_m.map(|e| ((e + 2.0 * margin_m) / spacing_m).round() as usize + 1);
        let half = n.map(|n| 0.5 * (n - 1) as f64 * spacing_m);
        Self { w: n[0], h: n[1], spacing_m, origin_m: [-half[0], half[1]] }
    }

    pub fn at(&self, i: usize) -> [f64; 2] {
        [self.origin_m[0] + (i % self.w) as f64 * self.spacing_m, self.origin_m[1] - (i / self.w) as f64 * self.spacing_m]
    }

    pub fn map<T: Send>(&self, f: impl Fn([f64; 2]) -> T + Sync) -> Vec<T> {
        (0..self.w * self.h).into_par_iter().map(|i| f(self.at(i))).collect()
    }
}

/// The region map of a frame (one pixel per sample; index 0 = no region).
pub fn regions(sk: &Sketch<'_>, f: &Frame) -> RegionMap {
    let mut names = vec![String::new(); 256];
    for (i, r) in sk.recipe.region.iter().enumerate() {
        names[i + 1].clone_from(&r.name);
    }
    RegionMap { w: f.w, h: f.h, cell_m: f.spacing_m, index: f.map(|p| sk.paint(p, |_, _| {})), names }
}

/// A painted number: the ground's own, with every region's value (none = what lies under it) blended over it.
fn painted(sk: &Sketch<'_>, p: [f64; 2], get: impl Fn(&RegionLook) -> Option<f64>, none: f64) -> f64 {
    let mut v = get(&sk.recipe.ground).unwrap_or(none);
    sk.paint(p, |look, w| {
        if let Some(t) = get(look) {
            v += (t - v) * w;
        }
    });
    v
}

/// Numbers of the erosion runs.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct GroundReport {
    /// Reached p95 height over the target per region ("" = outside every region), after the last calibration round.
    pub calibration: Vec<(String, f64)>,
    pub young_steps: usize,
    pub young_reached: bool,
}

/// Per-sample erosion inputs of one frame.
struct Fields {
    wet: Vec<bool>,
    /// Erodibility (rock unit x region).
    k: Vec<f64>,
    relief: Vec<f64>,
    /// Uplift pattern around 1 (noise and ridges).
    lift: Vec<f64>,
}

fn fields(sk: &Sketch<'_>, f: &Frame, table: &GeologyTable, gp: &GeologyParams, reg: &RegionMap) -> Result<Fields> {
    // The unit map reads no heights (only its bed datum does), so the flat sheet gives the final map's rock.
    let flat = vec![0.0; f.w * f.h];
    let base = BaseGrid { heights: &flat, w: f.w, h: f.h, spacing_m: f.spacing_m, origin_m: f.origin_m, regions: Some(reg) };
    let geo = crate::geology::build(&base, table, gp)?;
    let v = sk.v;
    let region_k = f.map(|p| painted(sk, p, |l| l.erodibility, 1.0));
    Ok(Fields {
        wet: f.map(|p| sk.sea_bed_m(p).is_some()),
        k: region_k.iter().zip(&geo.unit).map(|(k, &u)| k * geo.units[usize::from(u)].k).collect(),
        relief: f.map(|p| painted(sk, p, |l| l.relief_m, 1.0)),
        lift: f.map(|p| {
            let n = value_noise(p, v.uplift_wave_m, sk.seed ^ 0x21) + 0.5 * value_noise(p, 0.4 * v.uplift_wave_m, sk.seed ^ 0x22);
            (1.0 + v.uplift_noise * n).max(0.05) + sk.ridge_gain(p)
        }),
    })
}

/// One erosion run at time step `dt` (1 = a calibration step).
fn erode(sk: &Sketch<'_>, g: &mut Grid, fl: &Fields, up: &[f64], dt: f64, cap: usize, stop: Stop) -> Result<crate::landscape::LandscapeStats> {
    let v = sk.v;
    let k: Vec<f64> = fl.k.iter().map(|k| k * v.k_dt * dt).collect();
    let u: Vec<f64> = up.iter().map(|u| u * dt).collect();
    let d: Vec<f64> = u.iter().map(|u| u * v.hillslope_m).collect();
    let talus = vec![v.talus_deg.to_radians().tan(); g.len()];
    evolve(
        g,
        &LemParams {
            m: v.stream_m,
            // tunables: const (the linear law: the calibration needs relief linear in uplift)
            n: 1.0,
            k_dt: &k,
            uplift_dt: &u,
            diffusion_dt: &d,
            tan_talus: &talus,
            fixed: None,
            // tunables: const (Veloren erosion.rs get_multi_rec, as recipe values mfd_exp_* of `run`)
            mfd: MfdLaw { base: 0.5, slope_coef: 0.6 },
            nonlinear_max_ratio: 0.0,
            sea_level: sk.recipe.sea_level_m,
            max_iterations: cap,
            stop,
        },
    )
}

/// Ground of `f`, m, with its region map (before geology-placed faults).
///
/// # Errors
/// A world with no land, or fields the solver refuses.
pub fn build(sk: &Sketch<'_>, f: &Frame, table: &GeologyTable, gp: &GeologyParams, reg: &RegionMap) -> Result<(Vec<f64>, GroundReport)> {
    let (v, sea) = (sk.v, sk.recipe.sea_level_m);
    let c = Frame::new(sk.recipe.extent_m, v.margin_m, v.coarse_m);
    let creg = regions(sk, &c);
    let fl = fields(sk, &c, table, gp, &creg)?;
    let rough = |p: [f64; 2]| 0.5 * v.rough_m * (1.0 + value_noise(p, v.rough_wave_m, sk.seed ^ 0x31));
    let start: Vec<f64> = c.map(|p| sk.sea_bed_m(p).unwrap_or_else(|| sea + 1.0 + rough(p)));
    let grid = |data: Vec<f64>| Grid { w: c.w, h: c.h, spacing: c.spacing_m, data };
    let mut rep = GroundReport::default();

    // Calibration: at n = 1 the steady relief is linear in the uplift, so each round rescales a region's by its miss.
    let mut miss = [1.0f64; 256];
    let blend = |miss: &[f64; 256]| -> Vec<f64> {
        c.map(|p| {
            let (mut m, mut i) = (miss[0], 0);
            sk.paint(p, |look, w| {
                i = sk.recipe.region.iter().position(|r| std::ptr::eq(&raw const r.look, look)).map_or(i, |i| i + 1);
                m += (miss[i] - m) * w;
            });
            m
        })
    };
    let uplift = |m: &[f64]| -> Vec<f64> { (0..m.len()).map(|i| fl.relief[i] / v.rise_steps * fl.lift[i] * m[i]).collect() };
    let mut up = uplift(&blend(&miss));
    let mut g = grid(start.clone());
    if !fl.wet.iter().any(|w| !w) {
        return Err(Error::Invalid("world recipe: no land".into()));
    }
    for _ in 0..v.calib_rounds {
        erode(sk, &mut g, &fl, &up, 1.0, v.calib_steps, Stop::Steady { rel: v.steady_rel })?;
        let mut over: Vec<Vec<f64>> = vec![Vec::new(); 256];
        for i in (0..g.len()).filter(|&i| !fl.wet[i] && !g.is_border(i)) {
            over[usize::from(creg.index[i])].push((g.data[i] - sea) / fl.relief[i]);
        }
        rep.calibration.clear();
        for (i, o) in over.iter_mut().enumerate().filter(|(_, o)| !o.is_empty()) {
            let r = super::quantile(o, 0.95).max(1e-3);
            miss[i] /= r;
            rep.calibration.push((creg.names[i].clone(), r));
        }
        up = uplift(&blend(&miss));
    }

    // The young run: a rough start, more uplift than the steady state needs, stopped when the relief is there.
    let mut land: Vec<f64> = g.data.iter().zip(&fl.wet).filter(|(_, w)| !**w).map(|(h, _)| h - sea).collect();
    let target_m = super::quantile(&mut land, 0.95);
    let fast: Vec<f64> = up.iter().map(|u| u / v.young).collect();
    let mut g = grid(start);
    let st = erode(sk, &mut g, &fl, &fast, v.young_dt, v.young_steps, Stop::LandP95 { target_m })?;
    (rep.young_steps, rep.young_reached) = (st.iterations, st.converged);

    // Refine on the output grid: the coast comes from the sketch again, a few more steps cut the small valleys.
    let ffl = fields(sk, f, table, gp, reg)?;
    let on = |src: &[f64], p: [f64; 2]| {
        let (x, y) = ((p[0] - c.origin_m[0]) / c.spacing_m, (c.origin_m[1] - p[1]) / c.spacing_m);
        let (i, j) = ((x as usize).min(c.w - 2), (y as usize).min(c.h - 2));
        let (a, b) = (x - i as f64, y - j as f64);
        let at = |i: usize, j: usize| src[j * c.w + i];
        (at(i, j) * (1.0 - a) + at(i + 1, j) * a) * (1.0 - b) + (at(i, j + 1) * (1.0 - a) + at(i + 1, j + 1) * a) * b
    };
    let dry_floor = sea + 0.5; // tunables: const (land stands at least this far above the sea: the wet/dry rule)
    let mut fine = Grid {
        w: f.w,
        h: f.h,
        spacing: f.spacing_m,
        data: f.map(|p| {
            sk.sea_bed_m(p).unwrap_or_else(|| {
                let (x, y) = ((p[0] - c.origin_m[0]) / c.spacing_m, (c.origin_m[1] - p[1]) / c.spacing_m);
                let n = v.fine_rough_m * value_noise(p, 6.0 * f.spacing_m, sk.seed ^ 0x32);
                (bicubic(&g, x, y) + n).max(dry_floor)
            })
        }),
    };
    if v.refine_steps > 0 {
        let up = f.map(|p| on(&fast, p));
        erode(sk, &mut fine, &ffl, &up, v.young_dt, v.refine_steps, Stop::Steps)?;
    }

    // Landforms: ice troughs, then the hard beds.
    let cut: Vec<f64> = (0..fine.len())
        .into_par_iter()
        .map(|i| {
            let (p, h) = (f.at(i), fine.data[i]);
            if ffl.wet[i] { h } else { sk.bedded_m(p, h.min(sk.trough_m(p)).max(dry_floor)).max(dry_floor) }
        })
        .collect();
    Ok((cut, rep))
}
