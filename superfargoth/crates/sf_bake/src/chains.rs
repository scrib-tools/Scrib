//! Chains of steps side by side, each on a thread of its own outside the rayon pool (bake.md "Execution"). All chains share
//! the pool, so their number changes when a product is made, never what it is.

use std::any::Any;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::{Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use sf_tunables::{AnyDef, Def, Lifetime, Source, def};

/// `bake.chains_at_once`: how many chains a host lets [`run_chains`] run at once. No product and no key depends on it.
pub const CHAINS_AT_ONCE: Def<u32> = def!(count "bake.chains_at_once" = 4)
    .range(1, 16)
    .help("How many independent parts of a bake run at once; 1: one after another. The products are the same")
    .source(Source::Guess)
    .lifetime(Lifetime::Restart);

/// The bake's tunables. None of them changes a product: a host leaves them out of its stamp ([`crate::InputStamp`]).
pub const TUNABLES: &[&dyn AnyDef] = &[&CHAINS_AT_ONCE];

/// A chain's own code gets the stack a main thread has on most systems; the default for a spawned one is a quarter.
// tunables: const (address space, not memory in use)
const STACK_BYTES: usize = 8 << 20;

/// A named piece of work that waits for others of the same call.
pub struct Chain<'s, R = ()> {
    name: &'static str,
    after: &'static [&'static str],
    work: Box<dyn FnOnce() -> R + Send + 's>,
}

impl<'s, R> Chain<'s, R> {
    /// `after`: the chains that must have ended first, by name: those whose products or steps this one reads, or that must
    /// not hold their memory beside it. They stand before it in the list.
    pub fn new(name: &'static str, after: &'static [&'static str], work: impl FnOnce() -> R + Send + 's) -> Self {
        Self { name, after, work: Box::new(work) }
    }
}

impl<'s> Chain<'s> {
    /// Left undone when `stopped` says so at its turn; the chains after it take theirs. For a `stopped` that never goes back.
    #[must_use]
    pub fn unless(self, stopped: impl Fn() -> bool + Send + 's) -> Self {
        let Self { name, after, work } = self;
        Self::new(name, after, move || {
            if !stopped() {
                work();
            }
        })
    }
}

/// When a chain ran, counted from the start of the call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainTime {
    pub name: &'static str,
    pub start: Duration,
    pub end: Duration,
}

/// The wall time of one [`run_chains`] and of each chain in it; the chains' overlap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainTimes {
    pub limit: usize,
    pub wall: Duration,
    pub chains: Vec<ChainTime>,
}

impl fmt::Display for ChainTimes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1} s:", self.wall.as_secs_f64())?;
        for (i, c) in self.chains.iter().enumerate() {
            let comma = if i == 0 { "" } else { "," };
            write!(f, "{comma} {} {:.1} (from {:.1})", c.name, c.end.saturating_sub(c.start).as_secs_f64(), c.start.as_secs_f64())?;
        }
        Ok(())
    }
}

enum State<'s, R> {
    Waits(Chain<'s, R>),
    Runs,
    Ended(R),
    Panicked(Box<dyn Any + Send>),
    /// What it waits for never ended.
    Left,
}

/// Runs `chains`, at most `limit` at once, the first in the list that waits for nothing first: with a limit of 1 in the
/// order of the list, on the calling thread. Returns their results in that order. When one panics, those that wait for it
/// do not run, the others end, then the panic goes on (the first in the list). Call it outside the rayon pool: a chain
/// that waits blocks its thread.
pub fn run_chains<R: Send>(limit: usize, chains: Vec<Chain<'_, R>>) -> (Vec<R>, ChainTimes) {
    let names: Vec<&'static str> = chains.iter().map(|c| c.name).collect();
    let needs: Vec<Vec<usize>> = chains
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let place = |n: &&str| names[..i].iter().position(|m| m == n).unwrap_or_else(|| panic!("{}: no chain {n} before it", c.name));
            c.after.iter().map(place).collect()
        })
        .collect();
    let (limit, begun) = (limit.max(1), Instant::now());
    let times: Mutex<Vec<ChainTime>> = Mutex::new(names.iter().map(|&name| ChainTime { name, start: Duration::ZERO, end: Duration::ZERO }).collect());
    let states = Mutex::new(chains.into_iter().map(State::Waits).collect::<Vec<_>>());
    let changed = Condvar::new();
    // The next chain that may run; `None` once none is left to start.
    let next = || {
        let mut all = states.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let mut waits = false;
            for i in 0..all.len() {
                if !matches!(all[i], State::Waits(_)) {
                    continue;
                }
                if needs[i].iter().any(|&n| matches!(all[n], State::Panicked(_) | State::Left)) {
                    all[i] = State::Left;
                } else if needs[i].iter().all(|&n| matches!(all[n], State::Ended(_))) {
                    let State::Waits(chain) = std::mem::replace(&mut all[i], State::Runs) else { unreachable!() };
                    return Some((i, chain));
                } else {
                    waits = true;
                }
            }
            if !waits {
                return None;
            }
            // What it waits for stands before it and runs now.
            all = changed.wait(all).unwrap_or_else(PoisonError::into_inner);
        }
    };
    let worker = || {
        while let Some((i, chain)) = next() {
            let start = begun.elapsed();
            let ended = catch_unwind(AssertUnwindSafe(chain.work)).map_or_else(State::Panicked, State::Ended);
            let time = &mut times.lock().unwrap_or_else(PoisonError::into_inner)[i];
            (time.start, time.end) = (start, begun.elapsed());
            states.lock().unwrap_or_else(PoisonError::into_inner)[i] = ended;
            changed.notify_all();
        }
    };
    thread::scope(|s| {
        for i in 1..limit.min(names.len()) {
            // No thread to be had: the chains take their turn on the others.
            let _ = thread::Builder::new().name(format!("bake chain {i}")).stack_size(STACK_BYTES).spawn_scoped(s, worker);
        }
        worker();
    });
    let mut results = Vec::with_capacity(names.len());
    let mut panic = None;
    for state in states.into_inner().unwrap_or_else(PoisonError::into_inner) {
        match state {
            State::Ended(r) => results.push(r),
            State::Panicked(p) if panic.is_none() => panic = Some(p),
            _ => {}
        }
    }
    if let Some(p) = panic {
        resume_unwind(p);
    }
    (results, ChainTimes { limit, wall: begun.elapsed(), chains: times.into_inner().unwrap_or_else(PoisonError::into_inner) })
}

#[cfg(test)]
#[path = "chains_tests.rs"]
mod tests;
