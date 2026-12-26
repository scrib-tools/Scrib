//! The build and skin of a people (`docs/specs/human-races.md`): an old body of a few hundred triangles is measured with the tape of
//! [`measures`](crate::measures), the sliders that give the ready-made human the same measures are solved together, and the tones of the
//! skin are read off its picture. Off the game, once for each people; the result is a record ([`Race`]) that a person can read and change.

mod old;
mod page;
mod record;
mod solve;
mod tones;

#[cfg(test)]
mod tests;

pub use old::{OldBody, OldBodyError, OldJoint, OldPart};
pub use page::{RaceRow, page};
pub use record::{RACE_RECORDS, Race, RaceMember, RaceRule, Races, Region, SkinTones, apply_race_records, race_rule_of, register_race_kinds};
pub use solve::{Built, RaceFitter, RaceWish, Reached};
pub(crate) use tones::light;
pub use tones::{ReadTones, Tint, read_tones, skin_factors, tint, tone_spread};
