//! A river's current solved from its bed (RF-1, `water-river-flow.md`): slow along the banks and over shallows,
//! fast in narrow and deep parts, round bars and islands, with the same water passing every section.
//!
//! The unknown is the normalised streamfunction `psi` (the share of the discharge on one side of a point): 0 on
//! one bank, 1 on the other, so nothing crosses the banks and nothing is lost whatever the bed does. It minimises
//! `∫ |∇psi|² / K` with Manning's conveyance per metre of width `K = depth^(5/3) / roughness`, the outside of a
//! bend favoured. Speeds are the discharge times the differences of `psi`, over the depth.
//!
//! After Sierra Water `src/hydro.js` at `f154e61` (MIT, © 2026 Rehan and Sierra Water contributors;
//! `updateConveyance`, `solve`): the conveyance, the bend's bias, the kept-increasing `psi` and the depth floor.
//! Ours differs: each row is solved exactly against its neighbours (a tridiagonal system), swept until it settles,
//! instead of five point sweeps; rows may be unevenly spaced. `psi` only increases from bank to bank, so no water
//! runs backwards: eddies are RF-2's.

use glam::DVec2;
use sf_tunables::{Def, Group, Lifetime, Scope, Source, Unit, def};

use crate::body_mesh::{RiverMeshParams, RiverSample, river_samples};
use crate::records::RiverPoint;

/// Conveyance of a dry cell: psi stays defined across an island.
const DRY_CONVEYANCE: f64 = 4e-4; // tunables: const (maths: a non-zero floor; Sierra Water's)
/// Weakest conveyance a bend leaves on its inside, as a share.
const BEND_FLOOR: f64 = 0.2; // tunables: const (maths: keeps the conveyance positive at the range's end)
/// Depth where nothing is known about the bed: only ratios across a section count.
const UNKNOWN_DEPTH_M: f64 = 1.0; // tunables: const (maths: any uniform depth gives the same shares)

/// `water.flow.columns`: [`FlowFieldSettings::columns`].
pub const FLOW_COLUMNS: Def<u32> = def!("water.flow.columns" = 24_u32)
    .range(4, 64)
    .unit(Unit::Count)
    .help("River current from the bed: cells across the river")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.flow.bend`: [`FlowFieldSettings::bend`].
pub const FLOW_BEND: Def<f64> = def!("water.flow.bend" = 1.5_f64)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("River current from the bed: how much a bend pushes the current to its outside (0 = not at all)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.flow.film_m`: [`FlowFieldSettings::film_m`].
pub const FLOW_FILM_M: Def<f64> = def!("water.flow.film_m" = 0.18_f64)
    .range(0.01, 1.0)
    .unit(Unit::Meters)
    .help("River current from the bed: water shallower than this slows to a stop at the dry edge")
    .source(Source::Industry("Sierra Water f154e61 src/hydro.js solve(): the 0.18 m depth floor and edge fade"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.flow.solve_tolerance`: [`FlowFieldSettings::tolerance`].
pub const FLOW_SOLVE_TOLERANCE: Def<f64> = def!("water.flow.solve_tolerance" = 1e-4_f64)
    .range(1e-8, 1e-2)
    .unit(Unit::Ratio)
    .help("River current from the bed: the solve stops once a sweep moves no more than this share of the water")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.flow.solve_sweeps`: [`FlowFieldSettings::sweeps`].
pub const FLOW_SOLVE_SWEEPS: Def<u32> = def!("water.flow.solve_sweeps" = 400_u32)
    .range(1, 10_000)
    .unit(Unit::Count)
    .help("River current from the bed: most sweeps a river gets")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// How a river's current is solved ([`FlowField::solve`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowFieldSettings {
    /// Cells across the water.
    pub columns: u32,
    /// Push to a bend's outside, per unit of width over bend radius.
    pub bend: f64,
    /// Depth under which the current fades out, metres.
    pub film_m: f64,
    /// Largest change of `psi` in the last sweep.
    pub tolerance: f64,
    pub sweeps: u32,
    /// Fastest current, m/s: a nearly dry section would shoot up without it.
    pub max_mps: f64,
}

impl FlowFieldSettings {
    /// The tunables' defaults, with the host's speed limit.
    #[must_use]
    pub fn new(max_mps: f64) -> Self {
        Self {
            columns: FLOW_COLUMNS.default_value(),
            bend: FLOW_BEND.default_value(),
            film_m: FLOW_FILM_M.default_value(),
            tolerance: FLOW_SOLVE_TOLERANCE.default_value(),
            sweeps: FLOW_SOLVE_SWEEPS.default_value(),
            max_mps,
        }
    }
}

/// A river's current on its ribbon: a row per [`river_samples`] sample, cells across the water's width.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowField {
    columns: usize,
    rows: Vec<Row>,
    /// Across (towards the +normal side) and downstream speed per cell, m/s, `[row * columns + column]`.
    velocity: Vec<[f32; 2]>,
    /// The row each input point sits on.
    control: Vec<usize>,
    /// Water passing every section, m³/s.
    pub discharge: f64,
    /// Sweeps the solve took.
    pub sweeps: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    tangent: DVec2,
    half: f64,
}

impl FlowField {
    /// Solves the current of the river on `spline`, sampled as its ribbon is (`params`). `bed`: the ground's
    /// height at a world XZ, `None` where unknown. The discharge is the median over the river's own sections of
    /// the points' speed times the section's area. `None` for a river with no length or no width, or whose
    /// spline holds points the ribbon drops (repeated ones).
    #[must_use]
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    pub fn solve(spline: &[RiverPoint], params: &RiverMeshParams, settings: &FlowFieldSettings, bed: &dyn Fn(DVec2) -> Option<f64>) -> Option<Self> {
        let samples = river_samples(spline, params, DVec2::ZERO);
        let control: Vec<usize> = samples.iter().enumerate().filter(|(_, s)| s.control.is_some()).map(|(i, _)| i).collect();
        if samples.len() < 2 || control.len() != spline.len() || samples.iter().any(|s| s.width <= 0.0) {
            return None;
        }
        let n = settings.columns.max(2) as usize;
        let depth: Vec<f64> = samples.iter().flat_map(|s| section(s, n, bed)).collect();
        let cell = |s: &RiverSample| s.width / n as f64;
        let mut flows: Vec<f64> = samples
            .iter()
            .zip(depth.chunks(n))
            .filter(|(s, _)| s.river_ness >= 1.0)
            .map(|(s, d)| s.flow_speed * cell(s) * d.iter().sum::<f64>())
            .filter(|q| *q > 0.0)
            .collect();
        flows.sort_by(f64::total_cmp);
        let discharge = flows.get(flows.len() / 2).copied().unwrap_or(0.0);

        let conveyance: Vec<f64> = (0..samples.len())
            .flat_map(|j| {
                let push = settings.bend * turn(&samples, j);
                (0..n).map(move |i| (j, i, push))
            })
            .map(|(j, i, push)| {
                // Turning towards the +normal side: the outside is the −normal one.
                let bias = (1.0 - push * (2.0 * (i as f64 + 0.5) / n as f64 - 1.0)).max(BEND_FLOOR);
                DRY_CONVEYANCE + depth[j * n + i].powf(5.0 / 3.0) * bias
            })
            .collect();
        let (psi, sweeps) = streamfunction(&samples, &conveyance, n, settings);

        let mut velocity = Vec::with_capacity(samples.len() * n);
        let film = settings.film_m.max(1e-3);
        for (j, s) in samples.iter().enumerate() {
            let (up, down) = (j.saturating_sub(1), (j + 1).min(samples.len() - 1));
            let length = (samples[down].along - samples[up].along).max(1e-6);
            let widening = (samples[down].width - samples[up].width) * 0.5 / length;
            for i in 0..n {
                let at = |row: usize| f64::midpoint(psi[row * (n + 1) + i], psi[row * (n + 1) + i + 1]);
                let d = depth[j * n + i];
                let h = d.max(film);
                let along = discharge * (psi[j * (n + 1) + i + 1] - psi[j * (n + 1) + i]) / (cell(s) * h);
                // What crosses from one side to the other, and the lines between the cells themselves spreading.
                let side = 2.0 * (i as f64 + 0.5) / n as f64 - 1.0;
                let across = discharge * (at(up) - at(down)) / (length * h) + along * side * widening;
                // The join's fade holds here too: the receiver's water takes over.
                let fade = smoothstep(d / film) * s.river_ness;
                let v = DVec2::new(across, along) * fade;
                let v = v.clamp_length_max(settings.max_mps.max(0.0));
                velocity.push([v.x as f32, v.y as f32]);
            }
        }
        let rows = samples.iter().map(|s| Row { tangent: s.tangent, half: s.width * 0.5 }).collect();
        Some(Self { columns: n, rows, velocity, control, discharge, sweeps })
    }

    /// Cross sections: one per ribbon sample.
    #[must_use]
    pub fn sections(&self) -> usize {
        self.rows.len()
    }

    /// The current in world XZ, m/s, at section `row`, `offset` metres towards the +normal side of the centre line.
    /// Still past the banks.
    #[must_use]
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn at_section(&self, row: usize, offset: f64) -> DVec2 {
        let Some(r) = self.rows.get(row) else { return DVec2::ZERO };
        // Cell centres, with a still one past each bank.
        let x = (f64::midpoint(offset / r.half, 1.0) * self.columns as f64 + 0.5).clamp(0.0, self.columns as f64 + 1.0);
        let i = (x as usize).min(self.columns);
        let cell = |i: usize| {
            if i == 0 || i > self.columns {
                return DVec2::ZERO;
            }
            let [across, along] = self.velocity[row * self.columns + i - 1];
            DVec2::new(f64::from(across), f64::from(along))
        };
        let v = cell(i).lerp(cell(i + 1), x - i as f64);
        r.tangent.perp() * v.x + r.tangent * v.y
    }

    /// The current in world XZ, m/s, `t` (0-1) of the way from input `point` to the next one.
    #[must_use]
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn at_point(&self, point: usize, t: f64, offset: f64) -> DVec2 {
        let (Some(&first), Some(&last)) = (self.control.get(point), self.control.get(point + 1)) else { return DVec2::ZERO };
        let row = first as f64 + (last - first) as f64 * t.clamp(0.0, 1.0);
        let j = (row as usize).min(last - 1);
        self.at_section(j, offset).lerp(self.at_section(j + 1, offset), row - j as f64)
    }
}

fn smoothstep(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Water depth at the cells of one section; an unknown cell takes the mean of the known ones.
#[allow(clippy::cast_precision_loss)]
fn section(s: &RiverSample, n: usize, bed: &dyn Fn(DVec2) -> Option<f64>) -> Vec<f64> {
    let normal = s.tangent.perp();
    let depth: Vec<Option<f64>> = (0..n)
        .map(|i| {
            let side = 2.0 * (i as f64 + 0.5) / n as f64 - 1.0;
            bed(s.center + normal * (side * s.width * 0.5)).filter(|b| b.is_finite()).map(|b| (s.height - b).max(0.0))
        })
        .collect();
    let known: Vec<f64> = depth.iter().flatten().copied().collect();
    let mean = if known.is_empty() { UNKNOWN_DEPTH_M } else { known.iter().sum::<f64>() / known.len() as f64 };
    depth.into_iter().map(|d| d.unwrap_or(mean)).collect()
}

/// Width over bend radius at sample `j`, + turning towards the +normal side, at most ±1.
fn turn(samples: &[RiverSample], j: usize) -> f64 {
    let (a, b) = (&samples[j.saturating_sub(1)], &samples[(j + 1).min(samples.len() - 1)]);
    let angle = a.tangent.perp_dot(b.tangent).atan2(a.tangent.dot(b.tangent));
    (angle / (b.along - a.along).max(1e-6) * samples[j].width).clamp(-1.0, 1.0)
}

/// `psi` on the faces between the cells (`columns + 1` per row) and the sweeps it took.
#[allow(clippy::cast_precision_loss)]
fn streamfunction(samples: &[RiverSample], conveyance: &[f64], n: usize, settings: &FlowFieldSettings) -> (Vec<f64>, u32) {
    let rows = samples.len();
    let stride = n + 1;
    let resistance = |j: usize, i: usize| 1.0 / conveyance[j * n + i];
    // First guess: every section on its own.
    let mut psi = vec![0.0; rows * stride];
    for j in 0..rows {
        let total: f64 = conveyance[j * n..(j + 1) * n].iter().sum();
        let mut sum = 0.0;
        for i in 0..n {
            sum += conveyance[j * n + i];
            psi[j * stride + i + 1] = sum / total;
        }
        psi[j * stride + n] = 1.0;
    }
    // Between two rows: a face's resistance on each side (the two cells it parts), in series, over the cell it spans.
    let face = |j: usize, i: usize| {
        let (a, b) = (resistance(j, i - 1), resistance(j, i));
        2.0 * a * b / (a + b)
    };
    let link = |j: usize, i: usize| {
        let (a, b) = (&samples[j], &samples[j + 1]);
        let (length, width) = ((b.along - a.along).max(1e-6), f64::midpoint(a.width, b.width) / n as f64);
        f64::midpoint(face(j, i), face(j + 1, i)) * width / length
    };
    let links: Vec<f64> = (0..rows - 1).flat_map(|j| (0..=n).map(move |i| (j, i))).map(|(j, i)| if i == 0 || i == n { 0.0 } else { link(j, i) }).collect();
    let (mut upper, mut value) = (vec![0.0; stride], vec![0.0; stride]);
    for sweep in 1..=settings.sweeps.max(1) {
        let mut moved = 0.0_f64;
        for l in 0..rows {
            let j = if sweep % 2 == 1 { l } else { rows - 1 - l };
            let (first, last) = (j.saturating_sub(1), (j + 1).min(rows - 1));
            let reach = (samples[last].along - samples[first].along) * 0.5;
            let across = |i: usize| resistance(j, i) * reach * n as f64 / samples[j].width;
            // The row against its neighbours as they stand: tridiagonal, its ends 0 and 1 (Thomas).
            (upper[0], value[0]) = (0.0, 0.0);
            for i in 1..n {
                let (left, right) = (across(i - 1), across(i));
                let (mut centre, mut known) = (left + right, if i == n - 1 { right } else { 0.0 });
                if j > 0 {
                    let w = links[(j - 1) * stride + i];
                    (centre, known) = (centre + w, known + w * psi[(j - 1) * stride + i]);
                }
                if j + 1 < rows {
                    let w = links[j * stride + i];
                    (centre, known) = (centre + w, known + w * psi[(j + 1) * stride + i]);
                }
                let pivot = centre - left * upper[i - 1];
                upper[i] = right / pivot;
                value[i] = (known + left * value[i - 1]) / pivot;
            }
            let mut next = 1.0;
            for i in (1..n).rev() {
                let x = if i == n - 1 { value[i] } else { value[i] + upper[i] * next };
                // Never against the stream.
                next = x.clamp(0.0, next);
                let old = &mut psi[j * stride + i];
                moved = moved.max((next - *old).abs());
                *old = next;
            }
        }
        if moved <= settings.tolerance {
            return (psi, sweep);
        }
    }
    (psi, settings.sweeps.max(1))
}
