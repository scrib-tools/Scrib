//! Who has which place, which places are closed, and whose search runs.

use std::collections::BTreeMap;

use sf_coords::WorldPos;
use sf_ids::ActorKey;

use super::search::{CoverSearch, CoverWorld, Searched};
use super::{CoverConfig, CoverPlace, flat_m};

/// The claimed and the closed places of one world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverBook {
    claims: BTreeMap<ActorKey, CoverPlace>,
    /// Closed places and the tick each opens again.
    closed: Vec<(WorldPos, u64)>,
}

impl CoverBook {
    /// `place` is `who`'s now; the one it had is free.
    pub fn claim(&mut self, who: ActorKey, place: CoverPlace) {
        self.claims.insert(who, place);
    }

    pub fn release(&mut self, who: ActorKey) {
        self.claims.remove(&who);
    }

    #[must_use]
    pub fn claim_of(&self, who: ActorKey) -> Option<CoverPlace> {
        self.claims.get(&who).copied()
    }

    /// Nobody takes `at` before tick `until`.
    pub fn close(&mut self, at: WorldPos, until: u64) {
        self.closed.push((at, until));
    }

    /// Forgets the closed places that are open again at `now`.
    pub fn expire(&mut self, now: u64) {
        self.closed.retain(|c| c.1 > now);
    }

    /// How far the nearest place of somebody else is from `at`, m.
    #[must_use]
    pub fn nearest_other(&self, who: ActorKey, at: WorldPos) -> f32 {
        self.claims.iter().filter(|c| *c.0 != who).map(|(_, p)| flat_m(p.hide, at).min(flat_m(p.out, at))).fold(f32::INFINITY, f32::min)
    }

    /// Whether `who` may take a place at `at` at tick `now`.
    #[must_use]
    pub fn free(&self, who: ActorKey, at: WorldPos, spacing_m: f32, now: u64) -> bool {
        self.nearest_other(who, at) >= spacing_m && !self.closed.iter().any(|c| c.1 > now && flat_m(c.0, at) < spacing_m)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.claims.is_empty() && self.closed.is_empty()
    }
}

/// The book, and the one search that runs over all fighters.
#[derive(Clone, Debug, Default)]
pub struct CoverDesk {
    pub book: CoverBook,
    /// Who waits for a search, by the tick since when.
    waiting: BTreeMap<ActorKey, u64>,
    running: Option<(ActorKey, CoverSearch)>,
}

impl CoverDesk {
    /// `who` wants a place since `now`, or still does.
    pub fn wants(&mut self, who: ActorKey, now: u64) {
        self.waiting.entry(who).or_insert(now);
    }

    /// `who` is gone or needs none: its claim, its turn and its search go.
    pub fn drop_out(&mut self, who: ActorKey) {
        self.book.release(who);
        self.unask(who);
    }

    /// `who` needs no search any more.
    pub fn unask(&mut self, who: ActorKey) {
        self.waiting.remove(&who);
        if self.running.as_ref().is_some_and(|r| r.0 == who) {
            self.running = None;
        }
    }

    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.waiting.is_empty() && self.running.is_none()
    }

    /// Goes on with the search of the longest waiting, `rays` at most; answers go to `found` (`None`: there is no place). Returns the
    /// rays cast.
    pub fn tick(&mut self, cfg: &CoverConfig, now: u64, rays: u32, world: &mut impl CoverWorld, mut found: impl FnMut(ActorKey, Option<(CoverPlace, f32)>)) -> u32 {
        let mut left = rays;
        self.book.expire(now);
        while left > 0 {
            let Some(who) = self.running.as_ref().map(|r| r.0).or_else(|| self.waiting.iter().min_by_key(|w| (*w.1, *w.0)).map(|w| *w.0)) else { break };
            // Asked every tick: the host answers the rays for this body from here on.
            let Some(ask) = world.turn(who) else {
                self.unask(who);
                continue;
            };
            let (_, search) = self.running.get_or_insert_with(|| (who, CoverSearch::new(ask)));
            let answer = match search.go_on(cfg, now, &self.book, world, &mut left) {
                Searched::NotYet => break,
                Searched::Nothing => None,
                Searched::Found(place, cost) => Some((place, cost)),
            };
            self.unask(who);
            if let Some((place, _)) = answer {
                self.book.claim(who, place);
            }
            found(who, answer);
        }
        rays - left
    }
}
