//! When the particles of one emitter are born, and how many of them are left.

use std::collections::VecDeque;

use crate::{EmitterDef, Spawn};

/// Births closer together than this are counted as one.
const TOGETHER_S: f32 = 0.05; // tunables: const (maths: resolution of the count of the living)

/// One running emitter's count: what is owed, and who still lives (by the longest life, so never too few).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Emission {
    owed: f32,
    burst: bool,
    /// (seconds left, particles), oldest first.
    alive: VecDeque<(f32, u32)>,
}

impl Emission {
    /// How many are born in a frame of `dt` seconds in which it moved `moved_m`, `amount` times what the record says; never more
    /// than its capacity has room for.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // counts of thousands
    pub fn tick(&mut self, def: &EmitterDef, amount: f32, dt: f32, moved_m: f32) -> u32 {
        self.age(dt);
        let amount = amount.max(0.0);
        self.owed += match def.spawn {
            Spawn::Burst(n) if !self.burst => {
                self.burst = true;
                (n as f32 * amount).round()
            }
            Spawn::Burst(_) | Spawn::Stays => 0.0,
            Spawn::Rate(per_s) => per_s * amount * dt.max(0.0),
            Spawn::PerMetre(per_m) => per_m * amount * moved_m.max(0.0),
        };
        let whole = self.owed.max(0.0).floor();
        self.owed -= whole;
        let born = (whole as u32).min(def.capacity.saturating_sub(self.alive()));
        if born > 0 {
            let life = def.longest_s();
            match self.alive.back_mut() {
                Some((left, n)) if life - *left < TOGETHER_S => (*left, *n) = (life.max(*left), *n + born),
                _ => self.alive.push_back((life, born)),
            }
        }
        born
    }

    /// `dt` seconds in which nothing is born.
    pub fn age(&mut self, dt: f32) {
        for (left, _) in &mut self.alive {
            *left -= dt.max(0.0);
        }
        self.alive.retain(|(left, _)| *left > 0.0);
    }

    /// Particles that may still live.
    #[must_use]
    pub fn alive(&self) -> u32 {
        self.alive.iter().map(|(_, n)| n).sum()
    }

    /// A burst that has gone off: nothing more will be born.
    #[must_use]
    pub fn is_over(&self, spawn: Spawn) -> bool {
        spawn.is_burst() && self.burst
    }
}
