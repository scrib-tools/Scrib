//! Who is missing from the herds of the world, and since when.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// World, herd ([`crate::place::Home::id`]), the moment of each loss in game milliseconds. Times and spans are the caller's clock.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Losses(BTreeMap<String, BTreeMap<u64, Vec<u64>>>);

impl Losses {
    /// One of `herd` died `now`.
    pub fn lose(&mut self, world: &str, herd: u64, now: u64) {
        self.0.entry(world.to_owned()).or_default().entry(herd).or_default().push(now);
    }

    /// How many of `herd` have not grown back.
    #[must_use]
    pub fn missing(&self, world: &str, herd: u64, now: u64, regrow: u64) -> u32 {
        let lost = self.0.get(world).and_then(|w| w.get(&herd));
        lost.map_or(0, |l| u32::try_from(l.iter().filter(|at| now.saturating_sub(**at) < regrow).count()).unwrap_or(u32::MAX))
    }

    /// Forgets whoever has grown back.
    pub fn grow(&mut self, now: u64, regrow: u64) {
        for herds in self.0.values_mut() {
            for l in herds.values_mut() {
                l.retain(|at| now.saturating_sub(*at) < regrow);
            }
            herds.retain(|_, l| !l.is_empty());
        }
        self.0.retain(|_, w| !w.is_empty());
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
