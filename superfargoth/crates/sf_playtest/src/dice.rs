//! The test player's own dice.

use sf_action::{CharacterId, Tick};

/// Keeps the test player's rolls apart from the foes', which come from the same seed.
const SALT: u64 = 0x706c_6179; // "play"

/// A seeded row of rolls ([`sf_combat::roll`]): the same seed and stream give the same row.
#[derive(Clone, Debug)]
pub struct Dice {
    seed: u64,
    stream: CharacterId,
    drawn: u32,
}

impl Dice {
    /// One row per `stream` of a seed: each step has its own, so one more step before it changes none of its rolls.
    #[must_use]
    pub fn new(seed: u64, stream: u64) -> Self {
        Self { seed: seed ^ SALT, stream: CharacterId(stream), drawn: 0 }
    }

    /// The next roll, 0 to 1 (1 not reached).
    #[allow(clippy::cast_possible_truncation)] // a fraction
    pub fn unit(&mut self) -> f32 {
        self.drawn = self.drawn.wrapping_add(1);
        (f64::from(sf_combat::roll(self.seed, self.stream, Tick(self.drawn)) >> 8) / f64::from(1_u32 << 24)) as f32
    }

    /// Whether something of this chance (0 to 1) happens.
    pub fn chance(&mut self, chance: f32) -> bool {
        self.unit() < chance
    }

    /// An error of up to `most` either way.
    pub fn error(&mut self, most: f32) -> f32 {
        (self.unit() * 2.0 - 1.0) * most
    }

    /// `ticks`, give or take `spread`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // counts of ticks a person waits
    pub fn ticks(&mut self, ticks: u32, spread: u32) -> u32 {
        (ticks as f32 + self.error(spread as f32)).round().max(0.0) as u32
    }
}
