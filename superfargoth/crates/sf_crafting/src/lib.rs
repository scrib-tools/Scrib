//! Making things (`docs/specs/crafting.md`): a player throws things together, and something always comes out.
//!
//! - [`data`]: the four text records. What a thing is ([`Traits`]), where things are thrown together ([`Way`]), what can
//!   come out ([`Outcome`]) and what it can do ([`Power`]). Food, potions, arrows and bombs differ only in these files.
//! - [`mix`]: [`Making`] works a mix out. Pure: the same things and the same maker give the same result.
//! - [`session`]: [`Staged`], the things a player has picked so far. Staging moves nothing.
//! - [`make`]: carries a staged mix out: takes the pieces, adds the result with its powers, writes the page. And a taste.
//! - [`pot`]: [`Pot`], the same without a window: what is thrown in lies there until it is made.
//! - [`notebook`]: [`Notebook`], what a player has learned: by tasting, by mixing, from pages found.
//!
//! Bevy-free. The game says what an item and a power mean to it, and moves the items.

pub mod data;
pub mod make;
pub mod mix;
pub mod notebook;
pub mod pot;
pub mod session;

pub use data::{Boost, Combine, CraftIssue, Need, Outcome, Page, Per, Power, Source, Traits, Way, What, register_kinds};
pub use make::Done;
pub use mix::{Made, Maker, Making};
pub use notebook::{Expected, Notebook, Written};
pub use pot::Pot;
pub use session::{Refusal, Staged, Stock};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_make;
