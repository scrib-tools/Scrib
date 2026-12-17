//! Where a solve's time goes, for the measurement tests: steps by what they are for, Newton corrections, seconds in the LU.

use std::cell::Cell;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Spent {
    /// Steps without inertia, steps while the levels' step still grows, steps watched for rest.
    pub levels_first: u32,
    pub growing: u32,
    pub watched: u32,
    pub newton: u32,
    pub factorise: f64,
    pub solve: f64,
    pub step: f64,
}

thread_local! {
    static SPENT: Cell<Spent> = Cell::default();
}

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

/// Prints what was spent since the last call, when `NETWORK_SPENT` is set.
pub(super) fn tell(cells: usize) {
    let spent = SPENT.replace(Spent::default());
    if std::env::var_os("NETWORK_SPENT").is_some() {
        println!("  SPENT {cells} cells, {spent:.3?}");
    }
}
