//! Where a solve's time goes, for the measurement tests: steps by what they are for, Newton corrections, seconds by part.

use std::cell::Cell;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Spent {
    pub cells: usize,
    /// The fine cell of its grid, metres.
    pub cell_m: f64,
    /// Steps without inertia, steps while the levels' step still grows, steps watched for rest.
    pub levels_first: u32,
    pub growing: u32,
    pub watched: u32,
    pub newton: u32,
    pub factorise: f64,
    pub solve: f64,
    /// The whole steps, the two above among them.
    pub step: f64,
}

impl Spent {
    pub fn steps(&self) -> u32 {
        self.levels_first + self.growing + self.watched
    }
}

thread_local! {
    static SPENT: Cell<Spent> = Cell::default();
}

/// One entry a grid, for the test that asks ([`told`]): it runs alone.
static TOLD: Mutex<Vec<Spent>> = Mutex::new(Vec::new());

pub(super) fn add(f: impl FnOnce(&mut Spent)) {
    let mut all = SPENT.get();
    f(&mut all);
    SPENT.set(all);
}

/// Runs `f` and counts its seconds at `to`.
pub(super) fn timed<T>(to: fn(&mut Spent) -> &mut f64, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let out = f();
    add(|s| *to(s) += t.elapsed().as_secs_f64());
    out
}

/// Closes the account of one grid; prints it when `NETWORK_SPENT` is set.
pub(super) fn tell(cells: usize, cell_m: f64) {
    let spent = Spent { cells, cell_m, ..SPENT.replace(Spent::default()) };
    if std::env::var_os("NETWORK_SPENT").is_some() {
        println!("  SPENT {spent:.3?}");
    }
    TOLD.lock().unwrap_or_else(PoisonError::into_inner).push(spent);
}

/// The grids since the last call, in order.
pub(super) fn told() -> Vec<Spent> {
    std::mem::take(&mut *TOLD.lock().unwrap_or_else(PoisonError::into_inner))
}
