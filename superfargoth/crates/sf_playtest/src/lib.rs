//! The Bevy-free half of the test player (spec: `superfargoth/docs/specs/playtest.md`): a player inside the game that sees what
//! a person sees, presses what a person presses, and is played by a file.
//!
//! - [`Playthrough`] (`playtests/<name>.ron`): where it starts, its seed, whose [`Skill`] plays, and [`Step`]s. A step names a
//!   verb, by the name a crate registered it under, with arguments only that verb reads.
//! - [`Runner`]: which step is on, its limit in ticks, and what it expects at its end.
//! - [`EventLog`]: hits, deaths, screens and their words. Two runs of one file agree when [`EventLog::difference`] finds none.
//! - [`Report`]: the page about a failed step. [`Frames`]: the page about what the frames cost, per step.
//! - The decisions of the verbs, once per tick, [`Sight`] in, [`Hands`] out: [`Fight`]; [`GoTo`], [`LookAt`] and [`Use`], which look
//!   for things through [`Eyes`]; [`JumpTo`], `go_to` in one step, over a [`Land`]; [`Choose`], [`Press`], [`WaitFor`] and [`Ask`] (`save`, `load`), which read the [`Screen`].
//!
//! `sf_playtest_bevy` fills the sight from the running game and gives the hands to the player's input.

mod dice;
mod fight;
mod file;
mod frames;
mod jump;
mod log;
mod report;
mod run;
mod screen;
mod sight;
mod skill;
#[cfg(test)]
mod tests;
mod walk;

pub use dice::Dice;
pub use fight::{Fight, FightArgs};
pub use file::{Expect, FileError, Playthrough, Start, Step, Travel, Words, plain_name};
pub use frames::{About, Frame, Frames, STAGES, Target};
pub use jump::{JumpTo, Land, Spot};
pub use log::{Difference, Event, EventLog, What, Who};
pub use report::Report;
pub use run::{Failure, Progress, Runner, State};
pub use screen::{Ask, AskArgs, Choose, ChooseArgs, Line, Press, PressArgs, Row, Screen, Tap, WaitFor};
pub use sight::{Count, Doing, Eyes, Hands, Key, Me, Seen, Sight, Way};
pub use skill::{Defence, How, Skill, Swings};
pub use walk::{GoTo, GoToArgs, LookAt, LookAtArgs, Place, Use, UseArgs};
