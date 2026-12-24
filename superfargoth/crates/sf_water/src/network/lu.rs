//! Sparse LU for the level equations: rows ordered by nested dissection (a river or a lake is cut by short lines of
//! cells), no pivoting. That is safe here: what leaves a cell enters its neighbour, so every column is diagonally
//! dominant. Two halves that do not touch are factorised side by side, then the rows of the line between them, which
//! first take what they need from the halves, each row on its own. Each row's arithmetic is the same whatever the pool.

use std::cell::RefCell;
use std::ops::Range;

use rayon::prelude::*;

/// Largest piece that is not cut further.
const LEAF: usize = 48; // tunables: const (maths: where cutting stops paying)
/// Cuts whose halves are factorised side by side.
const SPLITS: usize = 5; // tunables: const (maths: more pieces than threads, so that they even out)
/// Rows of a line handed out together.
const ROWS: usize = 4; // tunables: const (maths: as above)

/// The order and the filled pattern of one grid.
pub(super) struct Pattern {
    /// Row -> cell and cell -> row.
    order: Vec<u32>,
    row: Vec<u32>,
    /// Columns right of the diagonal of each row, ascending (the pattern is symmetric: also the rows below it).
    upper_at: Vec<usize>,
    upper: Vec<u32>,
    /// Columns left of the diagonal of each row, ascending.
    lower_at: Vec<usize>,
    lower: Vec<u32>,
    tree: Part,
}

/// Rows that read nothing outside themselves while they are factorised.
struct Part {
    rows: Range<usize>,
    /// Two parts that do not touch, at the start of `rows`.
    halves: Option<Box<[Part; 2]>>,
}

thread_local! {
    /// The row being worked on, spread over all columns: one a thread for the life of the pool, all zero between two rows
    /// (each row takes out what it put in).
    static WORK: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
}

/// Runs `f` with this thread's row of `n` zeros. `f` hands nothing out to the pool: another piece of work could then start here.
fn with_work<T>(n: usize, f: impl FnOnce(&mut [f64]) -> T) -> T {
    WORK.with_borrow_mut(|work| {
        if work.len() < n {
            work.resize(n, 0.0);
        }
        f(&mut work[..n])
    })
}

/// The factors, by rows of the pattern.
#[derive(Default)]
pub(super) struct Factors {
    upper: Vec<f64>,
    lower: Vec<f64>,
    diagonal: Vec<f64>,
}

/// The matrix: a cell's diagonal, and through `put(neighbour, value)` the rest of its row.
pub(super) type Rows<'a> = &'a (dyn Fn(usize, &mut dyn FnMut(usize, f64)) -> f64 + Sync);

/// The upper, lower and diagonal values of some rows in a row.
struct Values<'a> {
    upper: &'a mut [f64],
    lower: &'a mut [f64],
    diagonal: &'a mut [f64],
}

struct Dissection<'a> {
    position: &'a [[i64; 2]],
    neighbours: &'a dyn Fn(usize) -> &'a [u32],
    order: Vec<u32>,
    side: Vec<u32>,
    stamp: u32,
}

impl Pattern {
    /// `position`: the cells' centres; `neighbours(cell)`: the cells it shares a face with.
    #[allow(clippy::cast_possible_truncation)]
    pub fn new<'a>(position: &'a [[i64; 2]], neighbours: &'a dyn Fn(usize) -> &'a [u32]) -> Self {
        let n = position.len();
        let mut cut = Dissection { position, neighbours, order: Vec::with_capacity(n), side: vec![0; n], stamp: 0 };
        let tree = cut.run((0..n as u32).collect(), 0);
        let order = cut.order;
        let mut row = vec![0_u32; n];
        for (r, &c) in order.iter().enumerate() {
            row[c as usize] = r as u32;
        }
        // A column holds its own neighbours below, and what its children in the elimination tree hold.
        let mut columns: Vec<Vec<u32>> = vec![Vec::new(); n];
        let mut children: Vec<Vec<u32>> = vec![Vec::new(); n];
        let mut mark = vec![u32::MAX; n];
        for k in 0..n {
            let mut column = Vec::new();
            let own = neighbours(order[k] as usize).iter().map(|&c| row[c as usize]);
            let inherited = children[k].iter().flat_map(|&child| columns[child as usize].iter().copied());
            for r in own.chain(inherited) {
                if r as usize > k && mark[r as usize] != k as u32 {
                    mark[r as usize] = k as u32;
                    column.push(r);
                }
            }
            column.sort_unstable();
            if let Some(&parent) = column.first() {
                children[parent as usize].push(k as u32);
            }
            columns[k] = column;
        }
        let mut upper_at = vec![0; n + 1];
        let mut lower_at = vec![0; n + 1];
        for (k, column) in columns.iter().enumerate() {
            upper_at[k + 1] = upper_at[k] + column.len();
            for &r in column {
                lower_at[r as usize + 1] += 1;
            }
        }
        for k in 0..n {
            lower_at[k + 1] += lower_at[k];
        }
        let mut next = lower_at.clone();
        let mut lower = vec![0; lower_at[n]];
        for (k, column) in columns.iter().enumerate() {
            for &r in column {
                lower[next[r as usize]] = k as u32;
                next[r as usize] += 1;
            }
        }
        Self { order, row, upper_at, upper: columns.concat(), lower_at, lower, tree }
    }

    /// Factorises on the pool this runs in.
    pub fn factorise(&self, rows: Rows<'_>, f: &mut Factors) {
        f.upper.resize(self.upper.len(), 0.0);
        f.lower.resize(self.lower.len(), 0.0);
        f.diagonal.resize(self.order.len(), 0.0);
        self.part(rows, &self.tree, Values { upper: &mut f.upper, lower: &mut f.lower, diagonal: &mut f.diagonal });
    }

    /// The values of the rows before `row` and of those from there on, for values that start at row `base`.
    fn split<'v>(&self, values: Values<'v>, base: usize, row: usize) -> (Values<'v>, Values<'v>) {
        let (upper, upper_rest) = values.upper.split_at_mut(self.upper_at[row] - self.upper_at[base]);
        let (lower, lower_rest) = values.lower.split_at_mut(self.lower_at[row] - self.lower_at[base]);
        let (diagonal, diagonal_rest) = values.diagonal.split_at_mut(row - base);
        (Values { upper, lower, diagonal }, Values { upper: upper_rest, lower: lower_rest, diagonal: diagonal_rest })
    }

    /// `values`: those of the part's rows.
    fn part(&self, rows: Rows<'_>, part: &Part, values: Values<'_>) {
        let (start, n) = (part.rows.start, self.order.len());
        let Some(halves) = &part.halves else {
            let (none, mut own) = self.split(values, start, start);
            return with_work(n, |work| {
                let mut rest = self.split(Values { upper: &mut *own.upper, lower: &mut *own.lower, diagonal: &mut *own.diagonal }, start, start).1;
                for i in part.rows.clone() {
                    let (row, after) = self.split(rest, i, i + 1);
                    self.begin(rows, i, start, start, &none, row, work);
                    rest = after;
                }
                self.finish(part.rows.clone(), &mut own, work);
            });
        };
        let line = halves[1].rows.end;
        let (done, mut own) = self.split(values, start, line);
        {
            let all = Values { upper: &mut *done.upper, lower: &mut *done.lower, diagonal: &mut *done.diagonal };
            let (first, second) = self.split(all, start, halves[1].rows.start);
            rayon::join(|| self.part(rows, &halves[0], first), || self.part(rows, &halves[1], second));
        }
        let mut each = Vec::with_capacity(part.rows.end - line);
        let mut rest = Values { upper: &mut *own.upper, lower: &mut *own.lower, diagonal: &mut *own.diagonal };
        for i in line..part.rows.end {
            let (row, after) = self.split(rest, i, i + 1);
            each.push((i, row));
            rest = after;
        }
        each.into_par_iter().with_min_len(ROWS).for_each(|(i, row)| with_work(n, |work| self.begin(rows, i, start, line, &done, row, work)));
        with_work(n, |work| self.finish(line..part.rows.end, &mut own, work));
    }

    /// Row `i` with the rows `start..line`, which are `done`, taken out of it; what is left of it stays in `row`.
    #[allow(clippy::too_many_arguments)] // one inner loop
    fn begin(&self, rows: Rows<'_>, i: usize, start: usize, line: usize, done: &Values<'_>, row: Values<'_>, work: &mut [f64]) {
        let own = rows(self.order[i] as usize, &mut |cell, value| work[self.row[cell] as usize] += value);
        work[i] += own;
        for (&k, lower) in self.lower[self.lower_at[i]..self.lower_at[i + 1]].iter().zip(row.lower) {
            let k = k as usize;
            *lower = std::mem::take(&mut work[k]);
            if k < line && *lower != 0.0 {
                *lower /= done.diagonal[k - start];
                self.take_out(k, *lower, done.upper, start, work);
            }
        }
        row.diagonal[0] = std::mem::take(&mut work[i]);
        for (&c, upper) in self.upper[self.upper_at[i]..self.upper_at[i + 1]].iter().zip(row.upper) {
            *upper = std::mem::take(&mut work[c as usize]);
        }
    }

    /// Takes `by` times row `k` out of `work`; `upper` starts at row `base`.
    fn take_out(&self, k: usize, by: f64, upper: &[f64], base: usize, work: &mut [f64]) {
        let span = self.upper_at[k]..self.upper_at[k + 1];
        let values = &upper[span.start - self.upper_at[base]..span.end - self.upper_at[base]];
        for (&c, &v) in self.upper[span].iter().zip(values) {
            work[c as usize] -= by * v;
        }
    }

    /// The `range` [`Self::begin`] left, each row with those before it in the range taken out.
    fn finish(&self, range: Range<usize>, values: &mut Values<'_>, work: &mut [f64]) {
        let base = range.start;
        for i in range {
            let lower = self.lower_at[i]..self.lower_at[i + 1];
            let first = lower.start + self.lower[lower.clone()].partition_point(|&k| (k as usize) < base);
            let (lower, upper) = (first..lower.end, self.upper_at[i]..self.upper_at[i + 1]);
            let (lower_base, upper_base) = (self.lower_at[base], self.upper_at[base]);
            for at in lower.clone() {
                work[self.lower[at] as usize] = values.lower[at - lower_base];
            }
            work[i] = values.diagonal[i - base];
            for at in upper.clone() {
                work[self.upper[at] as usize] = values.upper[at - upper_base];
            }
            for at in lower {
                let k = self.lower[at] as usize;
                let by = std::mem::take(&mut work[k]) / values.diagonal[k - base];
                values.lower[at - lower_base] = by;
                if by != 0.0 {
                    self.take_out(k, by, values.upper, base, work);
                }
            }
            values.diagonal[i - base] = std::mem::take(&mut work[i]);
            for at in upper {
                values.upper[at - upper_base] = std::mem::take(&mut work[self.upper[at] as usize]);
            }
        }
    }

    /// Solves for `b` (by cell) in place.
    pub fn solve(&self, f: &Factors, b: &mut [f64]) {
        let n = self.order.len();
        let mut x: Vec<f64> = self.order.iter().map(|&c| b[c as usize]).collect();
        let gather = |x: &[f64], columns: &[u32], values: &[f64]| -> f64 { columns.iter().zip(values).map(|(&k, v)| v * x[k as usize]).sum() };
        for i in 0..n {
            let span = self.lower_at[i]..self.lower_at[i + 1];
            x[i] -= gather(&x, &self.lower[span.clone()], &f.lower[span]);
        }
        for i in (0..n).rev() {
            let span = self.upper_at[i]..self.upper_at[i + 1];
            x[i] = (x[i] - gather(&x, &self.upper[span.clone()], &f.upper[span])) / f.diagonal[i];
        }
        for (&c, v) in self.order.iter().zip(x) {
            b[c as usize] = v;
        }
    }
}

impl Dissection<'_> {
    /// Orders `cells`: two halves that do not touch, then the line of cells between them.
    fn run(&mut self, mut cells: Vec<u32>, depth: usize) -> Part {
        let start = self.order.len();
        let mut halves = None;
        if cells.len() <= LEAF {
            self.order.extend(cells);
        } else {
            let (mut lo, mut hi) = ([i64::MAX; 2], [i64::MIN; 2]);
            for &c in &cells {
                for a in 0..2 {
                    lo[a] = lo[a].min(self.position[c as usize][a]);
                    hi[a] = hi[a].max(self.position[c as usize][a]);
                }
            }
            let axis = usize::from(hi[1] - lo[1] > hi[0] - lo[0]);
            let position = self.position;
            cells.sort_unstable_by_key(|&c| (position[c as usize][axis], position[c as usize][1 - axis], c));
            let right = cells.split_off(cells.len() / 2);
            self.stamp += 1;
            for &c in &right {
                self.side[c as usize] = self.stamp;
            }
            let (line, left): (Vec<u32>, Vec<u32>) =
                cells.into_iter().partition(|&c| (self.neighbours)(c as usize).iter().any(|&o| self.side[o as usize] == self.stamp));
            let parts = [self.run(left, depth + 1), self.run(right, depth + 1)];
            halves = (depth < SPLITS).then(|| Box::new(parts));
            self.order.extend(line);
        }
        Part { rows: start..self.order.len(), halves }
    }
}
