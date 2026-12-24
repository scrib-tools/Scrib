//! Creation as one window after another: which window comes next, from the stage reached. Pure state, no game and no
//! words; the host opens what a [`WalkStep`] names.
//!
//! Ported from `OpenMW`, `apps/openmw/mwgui/charactercreation.{hpp,cpp}` @ `00c983a732bc910914db6693f82f9d4a0664ba89`
//! (GPL-3.0): the stage `CSE`, `spawnDialog`, `handleDialogDone`, `onReviewDialogBack`, `onReviewActivateDialog`.
//! There the windows are five fixed ones; here they are the flow's list, and the last one is where going through ends
//! (there: the review).
//!
//! - **The stage** is how many windows are done. Opening a window means those before it are; it never falls by that.
//! - **Done** opens the next window when this one was done before, else it only closes (a script opens the next one). A
//!   walk that is [`ChargenWalk::chained`] starts with all of them done, so one follows the other.
//! - **Reopened** from another window (the review's buttons), Done comes back to that one, also after steps back.

/// What to do after a [`ChargenWalk`] was told something; windows by their place in the flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalkStep {
    Open(usize),
    /// The window closes and nothing follows until something opens a window.
    Closed,
    /// Done in the last window: the character is complete.
    Finished,
}

/// The state of going through `count` windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChargenWalk {
    count: usize,
    at: usize,
    /// Windows done.
    stage: usize,
    /// The window whose button reopened one: Done returns there.
    home: Option<usize>,
}

impl ChargenWalk {
    /// Nothing done yet: each Done closes, until its window was done once.
    #[must_use]
    pub fn scripted(count: usize) -> Self {
        Self { count, at: 0, stage: 0, home: None }
    }

    /// One window follows the other.
    #[must_use]
    pub fn chained(count: usize) -> Self {
        Self { stage: count, ..Self::scripted(count) }
    }

    /// The window that is open, or was last.
    #[must_use]
    pub fn at(&self) -> usize {
        self.at
    }

    /// Window `window` opens (clamped).
    pub fn open(&mut self, window: usize) -> WalkStep {
        self.at = window.min(self.count.saturating_sub(1));
        self.stage = self.stage.max(self.at);
        WalkStep::Open(self.at)
    }

    /// The window's Done.
    pub fn done(&mut self) -> WalkStep {
        if self.at + 1 >= self.count {
            return WalkStep::Finished;
        }
        if let Some(home) = self.home {
            return self.open(home);
        }
        if self.stage > self.at {
            return self.open(self.at + 1);
        }
        self.stage = self.at + 1;
        WalkStep::Closed
    }

    /// The window's Back; `None` on the first window, which has none.
    pub fn back(&mut self) -> Option<WalkStep> {
        let before = self.at.checked_sub(1)?;
        if self.home == Some(self.at) {
            self.home = None;
        }
        Some(self.open(before))
    }

    /// The open window's button for `window`.
    pub fn reopen(&mut self, window: usize) -> WalkStep {
        self.home = Some(self.at);
        self.stage = self.count;
        self.open(window)
    }

    /// Done says that something follows ("Next", not "OK").
    #[must_use]
    pub fn next(&self) -> bool {
        self.at + 1 < self.count && self.stage > self.at
    }

    /// Leaving from here gives up the whole creation: the first window, and no window to come back to.
    #[must_use]
    pub fn at_start(&self) -> bool {
        self.at == 0 && self.home.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::WalkStep::{Closed, Finished, Open};
    use super::*;

    // Four windows: moniker, kin, omen, summary.
    const SUMMARY: usize = 3;

    #[test]
    fn a_chained_walk_goes_through_all_and_back() {
        let mut w = ChargenWalk::chained(4);
        assert_eq!(w.open(0), Open(0));
        assert!(w.next() && w.at_start());
        assert_eq!(w.back(), None, "the first window has no Back");
        assert_eq!([w.done(), w.done()], [Open(1), Open(2)]);
        assert_eq!([w.back(), w.back()], [Some(Open(1)), Some(Open(0))]);
        assert_eq!([w.done(), w.done(), w.done()], [Open(1), Open(2), Open(SUMMARY)]);
        assert!(!w.next(), "nothing follows the last");
        assert_eq!(w.done(), Finished);
    }

    #[test]
    fn a_scripted_walk_closes_until_a_window_was_done_once() {
        let mut w = ChargenWalk::scripted(4);
        w.open(0);
        assert!(!w.next());
        assert_eq!(w.done(), Closed);
        assert_eq!(w.open(1), Open(1), "a script opens the next");
        assert_eq!(w.back(), Some(Open(0)));
        assert!(w.next(), "it was done");
        assert_eq!(w.done(), Open(1));
        assert!(!w.next());
        assert_eq!(w.done(), Closed);
        // Opened out of turn: the windows before it count as done.
        let mut w = ChargenWalk::scripted(4);
        w.open(2);
        assert!(!w.next());
        assert_eq!(w.back(), Some(Open(1)));
        assert_eq!(w.done(), Open(2));
        assert_eq!(w.done(), Closed);
        assert_eq!(w.open(SUMMARY), Open(SUMMARY));
        assert_eq!(w.done(), Finished);
    }

    #[test]
    fn a_window_reopened_from_the_summary_returns_to_it() {
        for mut w in [ChargenWalk::chained(4), ChargenWalk::scripted(4)] {
            w.open(SUMMARY);
            for window in 0..SUMMARY {
                assert_eq!(w.reopen(window), Open(window));
                assert!(w.next() && !w.at_start());
                assert_eq!(w.done(), Open(SUMMARY));
            }
            // Back out of a reopened window: the one before it, whose Done still returns to the summary.
            w.reopen(1);
            assert_eq!(w.back(), Some(Open(0)));
            assert_eq!(w.done(), Open(SUMMARY));
            // The summary's own Back ends that: from the window before it Done goes on to the summary.
            assert_eq!(w.back(), Some(Open(2)));
            assert_eq!(w.back(), Some(Open(1)));
            assert_eq!([w.done(), w.done()], [Open(2), Open(SUMMARY)]);
        }
    }
}
