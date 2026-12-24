//! The water on a grid: levels in the cells, speeds on the faces, stepped until nothing moves.

use glam::DVec2;
use rayon::prelude::*;

use super::NetworkSettings;
use super::grid::{Face, Grid};
use super::lu::{Factors, Pattern};

const GRAVITY: f64 = 9.81; // tunables: const (physics)
/// Water shallower than this does not flow.
pub(super) const DRY: f64 = 1e-7; // tunables: const (maths: guards the divisions by the depth)
/// Longest step of a face's speed, where the water hardly moves.
const STEP_MAX: f64 = 1e5; // tunables: const (maths: the resting state does not depend on it)
/// The same without inertia: long against friction's response.
const STEP_LEVELS: f64 = 1e3; // tunables: const (maths: a first guess only)
const NEWTON: u32 = 8; // tunables: const (maths: the next step goes on where this one stops)
/// A cell whose depth changes by more than this factor in one correction is solved on its own.
const ALONE: f64 = 2.0; // tunables: const (maths: only the way to the same answer)
/// ...if no more than one in so many is: where everything still moves, one by one is slow and no help.
const FEW: usize = 32; // tunables: const (maths: as above)
/// A correction that moves less than this changes nothing any more, metres.
const STILL: f64 = 1e-12; // tunables: const (maths: rounding)
/// Largest share of its depth a cell loses in one Newton correction.
const DRAIN: f64 = 0.9; // tunables: const (maths: keeps depths positive on the way)

/// Levels this near to their solution are solved, metres.
const SOLVED: f64 = 1e-6; // tunables: const (maths: a guard, far under anything seen)
/// Water the cells together may still miss or gain at the end of a step, as a share of the inflow.
const LEAK: f64 = 1e-6; // tunables: const (maths: every section carries the same water as exactly as this)

pub(super) struct Flow<'a> {
    pub grid: &'a Grid,
    pattern: Pattern,
    factors: Factors,
    /// Water level by cell, at the bed where dry.
    pub level: Vec<f64>,
    /// Speed along its axis and discharge by face.
    pub speed: Vec<f64>,
    pub discharge: Vec<f64>,
    /// Inflow by cell, m³/s.
    pub source: Vec<f64>,
    /// How long the last step was round each cell, seconds: the shortest of its faces'.
    pub pace: Vec<f64>,
}

/// How far the last step still moved things.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Change {
    /// The level equations were solved, not only approached.
    pub solved: bool,
}

/// A face's discharge, speed, and the derivatives of the discharge by the two levels.
#[derive(Clone, Copy, Default)]
struct Passing {
    discharge: f64,
    speed: f64,
    by: [f64; 2],
}

/// What a face brings into the level equations: its speed before gravity and friction, and its own step.
#[derive(Clone, Copy, Default)]
struct Push {
    speed: f64,
    step: f64,
}

impl Passing {
    /// The speed after the step solves `u (1 + k |u|) = push + step g slope`, Manning's friction at the new speed: closed
    /// form, stable for any film. The depth is the upstream one over the sill.
    fn new(f: &Face, level: [f64; 2], push: Push, roughness: f64) -> Self {
        if let Some(up) = f.fall {
            return Self::over(f, up, level[up] - f.sill, push.speed);
        }
        let pull = push.step * GRAVITY / f.distance;
        let drive = push.speed + pull * (level[0] - level[1]);
        let up = usize::from(drive < 0.0);
        let depth = level[up] - f.sill;
        if depth <= DRY || drive == 0.0 {
            return Self::default();
        }
        let k = push.step * GRAVITY * roughness * roughness / (depth * depth.cbrt());
        let root = (1.0 + 4.0 * k * drive.abs()).sqrt();
        let speed = 2.0 * drive / (1.0 + root);
        let by_depth = speed + 4.0 / 3.0 * k * speed * speed.abs() / root;
        let by_slope = depth * pull / root;
        let mut by = [by_slope * f.width, -by_slope * f.width];
        by[up] += by_depth * f.width;
        Self { discharge: speed * depth * f.width, speed, by }
    }

    /// A free overfall: at the speed of its own waves, or faster where it arrives faster (`arrives`). See `falls.rs`.
    fn over(f: &Face, up: usize, depth: f64, arrives: f64) -> Self {
        if depth <= DRY {
            return Self::default();
        }
        let wave = (GRAVITY * depth).sqrt();
        let (speed, by_depth) = if arrives > wave { (arrives, arrives) } else { (wave, 1.5 * wave) };
        let way = if up == 0 { 1.0 } else { -1.0 };
        let mut by = [0.0; 2];
        by[up] = way * by_depth * f.width;
        Self { discharge: way * speed * depth * f.width, speed: way * speed, by }
    }
}

/// `f` of each of `0..n`, in order, on the pool this runs in.
fn map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync + Send) -> Vec<T> {
    const TOGETHER: usize = 1024; // tunables: const (maths: less is not worth handing out)
    (0..n).into_par_iter().with_min_len(TOGETHER).map(f).collect()
}

impl<'a> Flow<'a> {
    /// `water`: levels by cell, speeds and discharges by face.
    #[allow(clippy::cast_possible_truncation)]
    pub fn new(grid: &'a Grid, (level, speed, discharge): (Vec<f64>, Vec<f64>, Vec<f64>), source: Vec<f64>) -> Self {
        let fine = |c: &super::grid::Cell| {
            let size = i64::from(1_i32 << c.level);
            [(2 * i64::from(c.node.0) + 1) * size, (2 * i64::from(c.node.1) + 1) * size]
        };
        let position: Vec<[i64; 2]> = grid.cells.iter().map(fine).collect();
        let pattern = Pattern::new(&position, &|c| &grid.neighbour[grid.span(c)]);
        Self { grid, pattern, factors: Factors::default(), level, discharge, speed, source, pace: vec![0.0; grid.cells.len()] }
    }

    pub fn depth(&self, cell: usize) -> f64 {
        (self.level[cell] - self.grid.cells[cell].bed).max(0.0)
    }

    /// The faces of a cell: index, the cell behind, axis, and +1 where the flow is counted as leaving.
    pub fn faces(&self, cell: usize) -> impl Iterator<Item = (usize, usize, usize, f64)> + '_ {
        self.grid.span(cell).map(move |at| {
            let (f, other) = (self.grid.face_of[at] as usize, self.grid.neighbour[at] as usize);
            let face = &self.grid.faces[f];
            (f, other, face.axis, if face.a as usize == cell { 1.0 } else { -1.0 })
        })
    }

    /// The current in a cell: what passes it, over its depth (a cell-centred momentum from the faces' discharges).
    pub fn current(&self, cell: usize) -> DVec2 {
        let depth = self.depth(cell);
        if depth <= DRY {
            return DVec2::ZERO;
        }
        let (mut through, mut most) = (DVec2::ZERO, DVec2::ZERO);
        for (f, _, axis, _) in self.faces(cell).filter(|&(f, ..)| !self.grid.faces[f].lands_in(cell)) {
            through[axis] += self.discharge[f];
            most[axis] = most[axis].max(self.speed[f].abs());
        }
        (through * 0.5 / (depth * self.grid.cells[cell].size)).clamp(-most, most)
    }

    /// What the current carries to a face along its axis (m/s²), and how many times a second the water round the face is
    /// exchanged. That water is the half of each cell beside the face; only what flows in counts, at the speed it comes
    /// with. Nothing here may jump when a speed changes sign: the water would swing for ever between the two answers.
    /// Where the current slows the mean depth keeps the momentum, where it speeds up the face's own depth the energy
    /// (Zijlema, "The role of the Rankine-Hugoniot relations in staggered finite difference schemes", note 2, after
    /// Stelling & Duinmeijer).
    fn carried(&self, face: usize, current: &[DVec2]) -> (f64, f64) {
        let f = &self.grid.faces[face];
        let own = self.speed[face];
        let ends = [(f.a as usize, 1.0), (f.b as usize, -1.0)];
        let size = ends.map(|(c, _)| self.grid.cells[c].size);
        let mean = ((self.depth(ends[0].0) * size[0] + self.depth(ends[1].0) * size[1]) / (size[0] + size[1])).max(DRY);
        let thin = if own == 0.0 { mean } else { (self.discharge[face] / (own * f.width)).clamp(DRY, mean) };
        let (mut push, mut rate) = (0.0, 0.0);
        for ((cell, side), size) in ends.into_iter().zip(size) {
            if self.grid.cells[cell].held.is_some() {
                // What comes in from outside starts from still water: without this it was pushed for nothing, over a rock at the
                // sea's edge to 20 m/s, and the whole river swung with that jet.
                rate += (side * self.discharge[face]).max(0.0) / (size * f.distance * thin);
                continue;
            }
            let (mut along, mut behind, mut width) = (0.0, 0.0, 0.0);
            for (g, other, axis, sign) in self.faces(cell) {
                if self.grid.faces[g].lands_in(cell) {
                    // Falling water brings what speed it left the lip with.
                    let into = 0.5 * self.discharge[g].abs() / (size * f.distance * mean);
                    push += into * current[other][f.axis];
                    rate += into;
                } else if axis == f.axis {
                    along += 0.5 * side * self.discharge[g];
                    if sign * side < 0.0 {
                        behind += self.speed[g] * self.grid.faces[g].width;
                        width += self.grid.faces[g].width;
                    }
                } else {
                    let into = 0.5 * (-sign * self.discharge[g]).max(0.0) / (size * f.distance * mean);
                    push += into * current[other][f.axis];
                    rate += into;
                }
            }
            if along > 0.0 {
                let behind = if width > 0.0 { behind / width } else { 0.0 };
                let faster = (4.0 * (own - behind) * own.signum() / (own.abs() + behind.abs()).max(1e-9)).clamp(0.0, 1.0);
                let into = along / (size * f.distance * (mean + faster * (thin - mean)));
                push += into * behind;
                rate += into;
            }
        }
        (push, rate)
    }

    /// How fast the water comes to the lip of a fall, along the fall's axis.
    fn arrives(&self, f: &Face, up: usize) -> f64 {
        let lip = f.ends()[up];
        let way = if up == 0 { 1.0 } else { -1.0 };
        let (mut speed, mut width) = (0.0, 0.0);
        for (g, _, axis, sign) in self.faces(lip) {
            let face = &self.grid.faces[g];
            if axis == f.axis && face.fall.is_none() && sign * way < 0.0 {
                speed += way * self.speed[g] * face.width;
                width += face.width;
            }
        }
        if width > 0.0 { speed / width } else { 0.0 }
    }

    /// One step: every face for its own short time, the levels for `seconds`. Without `inertia` only gravity and friction
    /// act (a diffusive wave), each speed at once what the slope gives.
    pub fn step(&mut self, seconds: f64, settings: &NetworkSettings, inertia: bool) -> Change {
        let (cells, faces) = (self.grid.cells.len(), self.grid.faces.len());
        let this = &*self;
        let current = map(cells, |i| this.current(i));
        let push = map(faces, |i| {
            let f = &this.grid.faces[i];
            if let Some(up) = f.fall {
                return Push { speed: if inertia { this.arrives(f, up) } else { 0.0 }, step: STEP_MAX };
            }
            if !inertia {
                return Push { speed: 0.0, step: STEP_LEVELS };
            }
            let (push, rate) = this.carried(i, &current);
            // How often a fall over the face's own drop would cross it: holds the first steps, nothing at rest.
            let fall = (2.0 * GRAVITY * (this.level[f.a as usize] - this.level[f.b as usize]).abs()).sqrt() / f.distance;
            let step = settings.courant / rate.max(fall).max(1.0 / STEP_MAX);
            // What leaves with the current is taken at the new speed, so no step is too long for it.
            let held = 1.0 + step * rate;
            Push { speed: (this.speed[i] + step * push) / held, step: step / held }
        });

        self.pace = map(cells, |i| self.grid.span(i).map(|at| push[self.grid.face_of[at] as usize].step).fold(STEP_MAX, f64::min));

        let before = self.level.clone();
        let mut solved = false;
        let mut passing = self.passing(&push, settings);
        let inflow: f64 = self.source.iter().sum();
        for _ in 0..NEWTON {
            let this = &*self;
            let storage = |i: usize| this.grid.cells[i].size.powi(2) / seconds;
            let mut missing = map(cells, |i| {
                let cell = &this.grid.cells[i];
                if cell.held.is_some() {
                    return 0.0;
                }
                let out: f64 = this.faces(i).map(|(f, _, _, sign)| sign * passing[f].discharge).sum();
                this.source[i] - out - storage(i) * (this.level[i] - before[i])
            });
            if solved && missing.iter().map(|m| m.abs()).sum::<f64>() <= LEAK * inflow.max(1e-3) {
                break;
            }
            let mut factors = std::mem::take(&mut self.factors);
            let this = &*self;
            let row = |i: usize, put: &mut dyn FnMut(usize, f64)| {
                if this.grid.cells[i].held.is_some() {
                    return 1.0;
                }
                let mut own = storage(i);
                for (f, other, _, sign) in this.faces(i) {
                    let by = passing[f].by;
                    let (mine, theirs) = if sign > 0.0 { (by[0], by[1]) } else { (-by[1], -by[0]) };
                    own += mine;
                    if this.grid.cells[other].held.is_none() {
                        put(other, theirs);
                    }
                }
                own
            };
            #[cfg(not(test))]
            {
                this.pattern.factorise(&row, &mut factors);
                this.pattern.solve(&factors, &mut missing);
            }
            #[cfg(test)]
            {
                super::spent::add(|s| s.newton += 1);
                super::spent::timed(|s| &mut s.factorise, || this.pattern.factorise(&row, &mut factors));
                super::spent::timed(|s| &mut s.solve, || this.pattern.solve(&factors, &mut missing));
            }
            self.factors = factors;
            let alone_from = inertia.then_some((&push[..], &before[..], seconds));
            let (moved, still) = self.correct(missing, alone_from, settings);
            passing = self.passing(&push, settings);
            solved = moved <= SOLVED;
            if still {
                break;
            }
        }
        for (i, p) in passing.iter().enumerate() {
            self.speed[i] = p.speed;
            self.discharge[i] = p.discharge;
        }
        Change { solved }
    }

    /// Moves the levels by one correction: the furthest one moved, and whether none did. `alone_from`: what the step came
    /// from, where cells may be solved on their own.
    fn correct(&mut self, by: Vec<f64>, alone_from: Option<(&[Push], &[f64], f64)>, settings: &NetworkSettings) -> (f64, bool) {
        let was = self.level.clone();
        let mut alone = Vec::new();
        for (i, by) in by.into_iter().enumerate() {
            let cell = &self.grid.cells[i];
            if cell.held.is_some() {
                continue;
            }
            let depth = was[i] - cell.bed;
            let next = (depth + by.min(1.0 + depth)).max(depth * (1.0 - DRAIN));
            let next = if next <= DRY { 0.0 } else { next };
            self.level[i] = cell.bed + next;
            if next > depth * ALONE || next * ALONE < depth {
                alone.push(i);
            }
        }
        if let Some((push, before, seconds)) = alone_from.filter(|_| alone.len() <= self.level.len() / FEW) {
            self.settle(alone, &was, push, before, seconds, settings);
        }
        let (mut moved, mut still) = (0.0_f64, true);
        for (i, was) in was.into_iter().enumerate() {
            let by = (self.level[i] - was).abs();
            still &= by < STILL;
            // Less than a film counts as dry, here too: it comes and goes.
            if self.level[i].max(was) - self.grid.cells[i].bed > settings.film_m {
                moved = moved.max(by);
            }
        }
        (moved, still)
    }

    /// Cells that turn wet or dry in a correction, solved one by one before the next (nonlinear elimination). What leaves
    /// a film hardly grows with its depth, so the correction throws such a cell up by decimetres, and each later one takes
    /// off only a share: one shore cell then cost a step all its corrections. From the level before, high ground first, they
    /// fill as a trickle does and overshoot nothing.
    fn settle(&mut self, mut alone: Vec<usize>, was: &[f64], push: &[Push], before: &[f64], seconds: f64, settings: &NetworkSettings) {
        alone.sort_by(|&a, &b| self.grid.cells[b].bed.total_cmp(&self.grid.cells[a].bed).then(a.cmp(&b)));
        for &i in &alone {
            self.level[i] = self.level[i].min(was[i]);
        }
        for i in alone {
            self.level[i] = self.alone(i, push, before[i], seconds, settings);
        }
    }

    /// The level that balances one cell while its neighbours stay: what leaves only grows with it.
    fn alone(&self, i: usize, push: &[Push], before: f64, seconds: f64, settings: &NetworkSettings) -> f64 {
        const HIGHEST: f64 = 1e3; // tunables: const (maths: ends the search for a level nothing leaves at)
        const HALVINGS: u32 = 40; // tunables: const (maths: more than any search needs)
        const NEAR: f64 = 1e-9; // tunables: const (maths: far under SOLVED)
        let cell = &self.grid.cells[i];
        let storage = cell.size.powi(2) / seconds;
        let missing = |level: f64| {
            let (mut missing, mut slope) = (self.source[i] - storage * (level - before), storage);
            for (f, other, _, sign) in self.faces(i) {
                let (levels, own) = if sign > 0.0 { ([level, self.level[other]], 0) } else { ([self.level[other], level], 1) };
                let p = Passing::new(&self.grid.faces[f], levels, push[f], settings.manning);
                missing -= sign * p.discharge;
                slope += sign * p.by[own];
            }
            (missing, slope)
        };
        let mut low = cell.bed;
        if missing(low).0 <= 0.0 {
            return low;
        }
        let mut high = low + 2.0 * (self.level[i] - low).max(settings.film_m);
        while missing(high).0 > 0.0 {
            (low, high) = (high, high + 2.0 * (high - cell.bed));
            if high - cell.bed > HIGHEST {
                return self.level[i];
            }
        }
        let mut level = high;
        for _ in 0..HALVINGS {
            let (m, slope) = missing(level);
            if m > 0.0 { low = level } else { high = level }
            let next = level + m / slope;
            let next = if next > low && next < high { next } else { f64::midpoint(low, high) };
            if (next - level).abs() < NEAR {
                return next;
            }
            level = next;
        }
        level
    }

    fn passing(&self, push: &[Push], settings: &NetworkSettings) -> Vec<Passing> {
        map(push.len(), |i| {
            let f = &self.grid.faces[i];
            Passing::new(f, [self.level[f.a as usize], self.level[f.b as usize]], push[i], settings.manning)
        })
    }

    /// Energy the water of a cell loses, W/kg: what its inflows bring over what leaves it, by friction on the bed, at a jump, where currents mix.
    pub fn lost(&self, cell: usize, current: &[DVec2]) -> f64 {
        let head = |i: usize| current[i].length_squared() * 0.5 + GRAVITY * self.level[i];
        let mass = self.depth(cell).max(DRY) * self.grid.cells[cell].size.powi(2);
        let gained: f64 = self.faces(cell).map(|(f, other, _, sign)| (-sign * self.discharge[f]).max(0.0) * (head(other) - head(cell))).sum();
        (gained / mass).max(0.0)
    }
}
