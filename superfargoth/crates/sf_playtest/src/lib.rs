//! The Bevy-free half of the test player (spec: `superfargoth/docs/specs/playtest.md`): a player inside the game that sees what
//! a person sees, presses what a person presses, and is played by a file.
//!
//! - [`Playthrough`] (`playtests/<name>.ron`): where it starts, its seed, whose [`Skill`] plays, and [`Step`]s. A step names a
//!   verb, by the name a crate registered it under, with arguments only that verb reads.
//! - [`Runner`]: which step is on, its limit in ticks, and what it expects at its end.
//! - [`EventLog`]: hits, deaths and screens. Two runs of one file agree when [`EventLog::difference`] finds none.
//! - [`Fight`]: the decisions of the verb `fight`: [`Sight`] in, [`Hands`] out, once per tick.
//!
//! `sf_playtest_bevy` fills the sight from the running game and gives the hands to the player's input.

mod dice;
mod fight;
mod file;
mod log;
mod run;
mod sight;
mod skill;
#[cfg(test)]
mod tests;

pub use dice::Dice;
pub use fight::{Fight, FightArgs};
pub use file::{Expect, FileError, Playthrough, Start, Step};
pub use log::{Difference, Event, EventLog, What, Who};
pub use run::{Failure, Progress, Runner, State};
pub use sight::{Doing, Hands, Me, Seen, Sight};
pub use skill::{Defence, How, Skill, Swings};
