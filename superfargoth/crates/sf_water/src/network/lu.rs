//! Sparse LU for the level equations: rows ordered by nested dissection (a river or a lake is cut by short lines of
//! cells), no pivoting. That is safe here: what leaves a cell enters its neighbour, so every column is diagonally
//! dominant. Independent pieces are factorised on their own threads; each row's arithmetic is the same whatever
//! the thread count.

use std::ops::Range;

/// Largest piece that is not cut further.
const LEAF: usize = 48; // tunables: const (maths: where cutting stops paying)
/// Cuts done before the pieces go to threads: 2^3 pieces.
const TASK_DEPTH: usize = 3; // tunables: const (maths: fixed, so the work does not depend on the threads)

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
    /// Row ranges that read nothing outside themselves while they are factorised.
    tasks: Vec<Range<usize>>,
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

/// Rows, and their part of the upper, lower and diagonal values.
type Piece<'a> = (Range<usize>, &'a mut [f64], &'a mut [f64], &'a mut [f64]);

struct Dissection<'a> {
    position: &'a [[i64; 2]],
    neighbours: &'a dyn Fn(usize) -> &'a [u32],
    order: Vec<u32>,
    tasks: Vec<Range<usize>>,
    side: Vec<u32>,
    stamp: u32,
}

impl Pattern {
    /// `position`: the cells' centres; `neighbours(cell)`: the cells it shares a face with.
    #[allow(clippy::cast_possible_truncation)]
    pub fn new<'a>(position: &'a [[i64; 2]], neighbours: &'a dyn Fn(usize) -> &'a [u32]) -> Self {
        let n = position.len();
        let mut cut = Dissection { position, neighbours, order: Vec::with_capacity(n), tasks: Vec::new(), side: vec![0; n], stamp: 0 };
        cut.run((0..n as u32).collect(), 0);
        let Dissection { order, tasks, .. } = cut;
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
        Self { order, row, upper_at, upper: columns.concat(), lower_at, lower, tasks }
    }

    #[allow(clippy::many_single_char_names)]
    pub fn factorise(&self, rows: Rows<'_>, threads: usize, f: &mut Factors) {
        let n = self.order.len();
        f.upper.resize(self.upper.len(), 0.0);
        f.lower.resize(self.lower.len(), 0.0);
        f.diagonal.resize(n, 0.0);
        // The pieces, each with its own part of the three arrays.
        let mut pieces = Vec::new();
        let (mut upper, mut lower, mut diagonal) = (&mut f.upper[..], &mut f.lower[..], &mut f.diagonal[..]);
        let mut at = 0;
        for task in &self.tasks {
            let part = |starts: &[usize]| (starts[task.start] - starts[at], starts[task.end] - starts[task.start]);
            let (u, rest_u) = take(upper, part(&self.upper_at));
            let (l, rest_l) = take(lower, part(&self.lower_at));
            let (d, rest_d) = take(diagonal, (task.start - at, task.len()));
            (upper, lower, diagonal) = (rest_u, rest_l, rest_d);
            at = task.end;
            pieces.push((task.clone(), u, l, d));
        }
        let threads = threads.clamp(1, pieces.len().max(1));
        let mut hands: Vec<Vec<_>> = (0..threads).map(|_| Vec::new()).collect();
        for (i, piece) in pieces.into_iter().enumerate() {
            hands[i % threads].push(piece);
        }
        let run = |hand: Vec<Piece<'_>>| {
            let mut work = vec![0.0; n];
            for (task, u, l, d) in hand {
                self.eliminate(rows, task.clone(), task.start, (u, l, d), &mut work);
            }
        };
        if threads == 1 {
            hands.into_iter().for_each(run);
        } else {
            std::thread::scope(|s| {
                for hand in hands {
                    s.spawn(|| run(hand));
                }
            });
        }
        let mut work = vec![0.0; n];
        let mut at = 0;
        for task in self.tasks.iter().cloned().chain(std::iter::once(n..n)) {
            self.eliminate(rows, at..task.start, 0, (&mut f.upper, &mut f.lower, &mut f.diagonal), &mut work);
            at = task.end;
        }
    }

    /// Rows `range`; the slices (upper, lower, diagonal) start at row `base`.
    fn eliminate(&self, rows: Rows<'_>, range: Range<usize>, base: usize, (upper, lower, diagonal): (&mut [f64], &mut [f64], &mut [f64]), work: &mut [f64]) {
        let (upper_base, lower_base) = (self.upper_at[base], self.lower_at[base]);
        for i in range {
            let own = rows(self.order[i] as usize, &mut |cell, value| work[self.row[cell] as usize] += value);
            work[i] += own;
            for at in self.lower_at[i]..self.lower_at[i + 1] {
                let k = self.lower[at] as usize;
                let l = work[k] / diagonal[k - base];
                work[k] = 0.0;
                lower[at - lower_base] = l;
                if l != 0.0 {
                    let span = self.upper_at[k]..self.upper_at[k + 1];
                    let values = &upper[span.start - upper_base..span.end - upper_base];
                    for (&c, &v) in self.upper[span].iter().zip(values) {
                        work[c as usize] -= l * v;
                    }
                }
            }
            diagonal[i - base] = work[i];
            work[i] = 0.0;
            for at in self.upper_at[i]..self.upper_at[i + 1] {
                let c = self.upper[at] as usize;
                upper[at - upper_base] = work[c];
                work[c] = 0.0;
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

/// Skips, then takes: `(taken, rest)`.
fn take(values: &mut [f64], (skip, size): (usize, usize)) -> (&mut [f64], &mut [f64]) {
    values.split_at_mut(skip).1.split_at_mut(size)
}

impl Dissection<'_> {
    /// Orders `cells`: two halves that do not touch, then the line of cells between them.
    fn run(&mut self, mut cells: Vec<u32>, depth: usize) {
        let start = self.order.len();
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
            self.run(left, depth + 1);
            self.run(right, depth + 1);
            self.order.extend(line);
        }
        if depth == TASK_DEPTH && self.order.len() > start {
            self.tasks.push(start..self.order.len());
        }
    }
}
