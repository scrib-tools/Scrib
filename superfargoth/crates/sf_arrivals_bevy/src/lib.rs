//! [`ArrivalGate`]: loaded assets reach the renderer under a byte budget per frame.
//!
//! Bevy hands every load that finished since the last frame over at once, and the render world uploads all of it
//! in the frame it arrives. Bevy's own limiter (`RenderAssetBytesPerFrame`, `bevy_render/src/render_asset.rs`)
//! defers *after* that, in the render world: an entity can then be collected with a mesh or material that is not
//! there yet, and in Bevy 0.20 it stays that way (streaming.md, "Upload"). This gate stands one step earlier. The
//! asset loader awaits [`ArrivalGate::admit`] with the asset's bytes before it returns, so a held asset is simply
//! still loading, a state every user of an asset handles already. The budget rule is the limiter's: soft, an
//! item starts while the frame's use is below the budget, so one oversized asset still gets through.
//!
//! The owner calls [`ArrivalGate::next_frame`] once a frame. With no budget (the default, or behind a loading
//! screen) nothing waits. First come, first served; a load dropped while it waits leaves the line.

// spec: superfargoth/docs/specs/arrival-gate.md

use std::collections::{HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

use bevy_ecs::resource::Resource;

/// The gate; clones share one line (see the module docs).
#[derive(Resource, Clone, Debug, Default)]
pub struct ArrivalGate(Arc<Mutex<State>>);

#[derive(Debug, Default)]
struct State {
    /// Bytes a frame; `None`: nothing waits.
    budget: Option<u64>,
    used: u64,
    next: u64,
    line: VecDeque<Waiting>,
    /// Let in, not yet noticed by their futures.
    admitted: HashSet<u64>,
}

#[derive(Debug)]
struct Waiting {
    ticket: u64,
    bytes: u64,
    waker: Waker,
}

impl State {
    fn has_room(&self) -> bool {
        self.budget.is_none_or(|b| self.used < b)
    }
}

/// One reading of the gate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArrivalStats {
    /// Bytes let in since the last [`ArrivalGate::next_frame`].
    pub admitted_bytes: u64,
    pub waiting: usize,
    pub waiting_bytes: u64,
}

impl ArrivalGate {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until this frame's budget has room for `bytes`.
    pub fn admit(&self, bytes: u64) -> Admission {
        Admission { gate: self.clone(), bytes, ticket: None }
    }

    /// Starts a frame's budget (`None`: no limit) and lets in from the front of the line. Returns what the frame
    /// before let in.
    pub fn next_frame(&self, budget: Option<u64>) -> u64 {
        let mut wake = Vec::new();
        let mut s = self.state();
        let before = std::mem::take(&mut s.used);
        s.budget = budget;
        while s.has_room()
            && let Some(w) = s.line.pop_front()
        {
            s.used += w.bytes;
            s.admitted.insert(w.ticket);
            wake.push(w.waker);
        }
        // A waker may poll at once, which locks.
        drop(s);
        wake.into_iter().for_each(Waker::wake);
        before
    }

    pub fn stats(&self) -> ArrivalStats {
        let s = self.state();
        ArrivalStats { admitted_bytes: s.used, waiting: s.line.len(), waiting_bytes: s.line.iter().map(|w| w.bytes).sum() }
    }
}

/// The future of [`ArrivalGate::admit`].
#[derive(Debug)]
pub struct Admission {
    gate: ArrivalGate,
    bytes: u64,
    /// Its place in line, while it has one.
    ticket: Option<u64>,
}

impl Future for Admission {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let gate = self.gate.clone();
        let mut s = gate.state();
        if let Some(ticket) = self.ticket {
            if s.admitted.remove(&ticket) {
                self.ticket = None;
                return Poll::Ready(());
            }
            if let Some(w) = s.line.iter_mut().find(|w| w.ticket == ticket) {
                w.waker.clone_from(cx.waker());
            }
            return Poll::Pending;
        }
        // Never past someone who waits.
        if s.line.is_empty() && s.has_room() {
            s.used += self.bytes;
            return Poll::Ready(());
        }
        let ticket = s.next;
        s.next += 1;
        s.line.push_back(Waiting { ticket, bytes: self.bytes, waker: cx.waker().clone() });
        self.ticket = Some(ticket);
        Poll::Pending
    }
}

impl Drop for Admission {
    fn drop(&mut self) {
        if let Some(ticket) = self.ticket {
            let mut s = self.gate.state();
            s.admitted.remove(&ticket);
            s.line.retain(|w| w.ticket != ticket);
        }
    }
}

#[cfg(test)]
mod tests {
    use futures_lite::future::{block_on, poll_once};

    use super::*;

    fn ready(a: &mut Pin<Box<Admission>>) -> bool {
        block_on(poll_once(a.as_mut())).is_some()
    }

    fn line(gate: &ArrivalGate, bytes: &[u64]) -> Vec<Pin<Box<Admission>>> {
        bytes.iter().map(|b| Box::pin(gate.admit(*b))).collect()
    }

    /// Polls those still waiting; the indices let in.
    fn let_in(waiting: &mut [Option<Pin<Box<Admission>>>]) -> Vec<usize> {
        let mut got = Vec::new();
        for (i, w) in waiting.iter_mut().enumerate() {
            if w.as_mut().is_some_and(ready) {
                *w = None;
                got.push(i);
            }
        }
        got
    }

    #[test]
    fn without_a_budget_nothing_waits() {
        let gate = ArrivalGate::default();
        assert!(line(&gate, &[u64::MAX / 4, 1, 7]).iter_mut().all(ready));
        assert_eq!(gate.stats().waiting, 0);
    }

    #[test]
    fn a_burst_comes_in_over_frames_in_order() {
        let gate = ArrivalGate::default();
        gate.next_frame(Some(100));
        let mut w: Vec<_> = line(&gate, &[60, 60, 60, 500, 10, 10]).into_iter().map(Some).collect();
        assert_eq!(let_in(&mut w), [0, 1], "an item starts while the use is below the budget");
        assert_eq!(gate.stats(), ArrivalStats { admitted_bytes: 120, waiting: 4, waiting_bytes: 580 });
        assert_eq!(let_in(&mut w), [], "nothing more in the same frame");
        assert_eq!(gate.next_frame(Some(100)), 120);
        assert_eq!(let_in(&mut w), [2, 3], "one larger than the budget still gets through");
        gate.next_frame(Some(100));
        assert_eq!(let_in(&mut w), [4, 5]);
        assert_eq!(gate.stats().waiting, 0);
    }

    #[test]
    fn lifting_the_budget_empties_the_line() {
        let gate = ArrivalGate::default();
        gate.next_frame(Some(1));
        let mut w: Vec<_> = line(&gate, &[5; 20]).into_iter().map(Some).collect();
        assert_eq!(let_in(&mut w).len(), 1);
        gate.next_frame(None);
        assert_eq!(let_in(&mut w).len(), 19);
    }

    #[test]
    fn a_dropped_load_leaves_the_line() {
        let gate = ArrivalGate::default();
        gate.next_frame(Some(1));
        let mut w: Vec<_> = line(&gate, &[5, 5, 5]).into_iter().map(Some).collect();
        assert_eq!(let_in(&mut w), [0]);
        w[1] = None;
        assert_eq!(gate.stats().waiting, 1);
        gate.next_frame(Some(1));
        assert_eq!(let_in(&mut w), [2]);
        // Let in and dropped before it noticed: nothing stays behind.
        let mut late = line(&gate, &[5]);
        assert!(!ready(&mut late[0]));
        gate.next_frame(Some(1));
        drop(late);
        assert!(gate.state().admitted.is_empty());
    }

    #[test]
    fn a_waiting_load_is_woken() {
        let gate = ArrivalGate::default();
        gate.next_frame(Some(1));
        block_on(gate.admit(1));
        let other = gate.clone();
        let load = std::thread::spawn(move || block_on(other.admit(1)));
        while gate.stats().waiting == 0 {
            std::thread::yield_now();
        }
        gate.next_frame(Some(1));
        load.join().unwrap();
    }
}
