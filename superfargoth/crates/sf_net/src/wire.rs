//! What two machines say to each other, and whether they can play together at all.
//!
//! The first thing a guest says is a [`Hello`]; the host answers with a [`Welcome`] or a [`Refusal`]. Both are led by the
//! speaker's [`PROTOCOL`] in two plain bytes that never move, so builds that share nothing else still tell each other that.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sf_action::{Command, Tick};
use sf_coords::WorldPos;
use sf_ids::{MAX_PLAYERS, PlayerId, PlayerKey};

use crate::pose::Pose;

/// Goes up with every change of what is said here.
pub const PROTOCOL: u16 = 2; // tunables: const (a format's version)
/// A longer name is cut.
pub const NAME_LETTERS: usize = 32; // tunables: const (a format's limit)

/// One mod, or whatever a game's content comes in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Module {
    pub name: String,
    pub version: String,
    /// Of what of it decides the game.
    pub hash: u64,
}

/// The level or world, by name and by what is in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageName {
    pub name: String,
    pub hash: u64,
}

/// What has to be the same on every machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    /// The program's own version.
    pub build: String,
    /// In load order.
    pub content: Vec<Module>,
    pub level: StageName,
}

/// Who asks to join, and with what.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub stage: Stage,
    pub name: String,
    /// The same at every visit: by it the host knows who comes back.
    pub key: PlayerKey,
}

/// Where somebody stands: feet, and yaw as the mover has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub feet: WorldPos,
    pub yaw: f32,
}

/// Come in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Welcome {
    /// Who the guest is from now on.
    pub player: PlayerId,
    pub start: Place,
    /// Everybody else, the host first.
    pub others: Vec<(PlayerId, String)>,
}

/// How a guest's content differs from the host's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difference {
    /// Only the host has it.
    Missing(String),
    /// Only the guest has it.
    Extra(String),
    Version { name: String, host: String, guest: String },
    /// The same version, but its files are not the same.
    Files(String),
    /// Everything is the same but the order they load in.
    Order,
}

/// Why nobody comes in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    /// The two programs do not speak alike.
    Protocol { host: u16, guest: u16 },
    Build { host: String, guest: String },
    Content(Vec<Difference>),
    /// The host plays this one, or another state of it.
    Level { host: String, changed: bool },
    Full,
    /// Somebody with this key is in the game.
    AlreadyHere,
    /// What was said makes no sense.
    Garbled,
}

/// Who is in the game, for [`Stage::admit`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    pub player: PlayerId,
    pub key: PlayerKey,
}

impl Stage {
    /// Whether `hello` may join a game on this stage with `taken` in it (the host too), and as whom.
    ///
    /// # Errors
    /// Why not: the first of program, content, level and room that stands in the way.
    pub fn admit(&self, hello: &Hello, taken: &[Taken]) -> Result<PlayerId, Refusal> {
        let theirs = &hello.stage;
        if theirs.build != self.build {
            return Err(Refusal::Build { host: self.build.clone(), guest: theirs.build.clone() });
        }
        let differences = differences(&self.content, &theirs.content);
        if !differences.is_empty() {
            return Err(Refusal::Content(differences));
        }
        if theirs.level != self.level {
            return Err(Refusal::Level { host: self.level.name.clone(), changed: theirs.level.name == self.level.name });
        }
        if taken.iter().any(|t| t.key == hello.key) {
            return Err(Refusal::AlreadyHere);
        }
        let free = (0..MAX_PLAYERS).filter_map(PlayerId::new).find(|p| taken.iter().all(|t| t.player != *p));
        free.ok_or(Refusal::Full)
    }
}

/// How `guest`'s content differs from `host`'s.
#[must_use]
pub fn differences(host: &[Module], guest: &[Module]) -> Vec<Difference> {
    let named = |list: &'_ [Module], name: &str| list.iter().position(|m| m.name == name);
    let mut found = Vec::new();
    for ours in host {
        match named(guest, &ours.name).map(|i| &guest[i]) {
            None => found.push(Difference::Missing(ours.name.clone())),
            Some(theirs) if theirs.version != ours.version => {
                found.push(Difference::Version { name: ours.name.clone(), host: ours.version.clone(), guest: theirs.version.clone() });
            }
            Some(theirs) if theirs.hash != ours.hash => found.push(Difference::Files(ours.name.clone())),
            Some(_) => {}
        }
    }
    found.extend(guest.iter().filter(|m| named(host, &m.name).is_none()).map(|m| Difference::Extra(m.name.clone())));
    if found.is_empty() && host != guest {
        found.push(Difference::Order);
    }
    found
}

/// What the host says later, for sure and in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum News {
    Came { player: PlayerId, name: String },
    Left { player: PlayerId },
}

/// Where everybody is, at one tick of the host's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Poses {
    pub tick: Tick,
    pub people: Vec<(PlayerId, Pose)>,
}

/// `message` as it is sent.
///
/// # Panics
/// Never: the messages here hold nothing postcard cannot write.
#[must_use]
pub fn encode<T: Serialize>(message: &T) -> Vec<u8> {
    postcard::to_allocvec(message).expect("plain data")
}

/// What was sent; `None` for anything else.
#[must_use]
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    postcard::from_bytes(bytes).ok()
}

/// A [`Hello`] or the host's answer to it, behind the protocol's number.
#[must_use]
pub fn encode_first<T: Serialize>(message: &T) -> Vec<u8> {
    [PROTOCOL.to_le_bytes().to_vec(), encode(message)].concat()
}

/// Reads what [`encode_first`] wrote.
///
/// # Errors
/// The other side's protocol, where it is another one; `None` where it is not even that.
pub fn decode_first<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Option<u16>> {
    let (theirs, rest) = bytes.split_first_chunk().ok_or(None)?;
    let theirs = u16::from_le_bytes(*theirs);
    if theirs != PROTOCOL {
        return Err(Some(theirs));
    }
    decode(rest).ok_or(None)
}

/// A name as it is shown to others: one line, not too long, never empty.
#[must_use]
pub fn tidy_name(name: &str, player: PlayerId) -> String {
    let words: Vec<_> = name.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect();
    let name: String = words.join(" ").chars().take(NAME_LETTERS).collect();
    let name = name.trim_end();
    if name.is_empty() { format!("{}", player.index() + 1) } else { name.to_owned() }
}

/// Whether `command` is one a player's machine can have made: a guest may send anything.
#[must_use]
pub fn sound(command: &Command) -> bool {
    let turned = |v: f32| v.is_finite();
    command.stick.is_finite()
        && command.stick.length_squared() <= 1.0 + 1e-3
        && turned(command.view.yaw)
        && turned(command.view.pitch)
        && command.swing_pitch.is_none_or(turned)
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use super::*;

    fn module(name: &str, version: &str, hash: u64) -> Module {
        Module { name: name.into(), version: version.into(), hash }
    }

    fn stage() -> Stage {
        Stage { build: "1.0".into(), content: vec![module("base", "1", 7), module("more", "2", 8)], level: StageName { name: "hill".into(), hash: 5 } }
    }

    fn hello(key: u128) -> Hello {
        Hello { stage: stage(), name: "Ann".into(), key: PlayerKey(key) }
    }

    fn taken(ids: &[u8]) -> Vec<Taken> {
        ids.iter().map(|&i| Taken { player: PlayerId::new(i).unwrap(), key: PlayerKey(100 + u128::from(i)) }).collect()
    }

    #[test]
    fn who_brings_the_same_gets_the_first_free_place() {
        assert_eq!(stage().admit(&hello(1), &taken(&[0])), Ok(PlayerId::new(1).unwrap()));
        assert_eq!(stage().admit(&hello(1), &taken(&[0, 2])), Ok(PlayerId::new(1).unwrap()));
        assert_eq!(stage().admit(&hello(1), &taken(&[0, 1, 3])), Ok(PlayerId::new(2).unwrap()));
    }

    #[test]
    fn every_other_guest_hears_why_not() {
        let refused = |change: &dyn Fn(&mut Hello), ids: &[u8]| {
            let mut hello = hello(1);
            change(&mut hello);
            stage().admit(&hello, &taken(ids)).unwrap_err()
        };
        assert_eq!(refused(&|h| h.stage.build = "0.9".into(), &[0]), Refusal::Build { host: "1.0".into(), guest: "0.9".into() });
        assert_eq!(refused(&|h| h.stage.level.name = "cave".into(), &[0]), Refusal::Level { host: "hill".into(), changed: false });
        assert_eq!(refused(&|h| h.stage.level.hash = 6, &[0]), Refusal::Level { host: "hill".into(), changed: true });
        assert_eq!(refused(&|_| {}, &[0, 1, 2, 3]), Refusal::Full);
        assert_eq!(refused(&|h| h.key = PlayerKey(102), &[0, 2]), Refusal::AlreadyHere);
        // Another content is told before the level that comes with it.
        assert_eq!(refused(&|h| (h.stage.content[0].hash, h.stage.level.hash) = (0, 0), &[0]), Refusal::Content(vec![Difference::Files("base".into())]));
    }

    #[test]
    fn different_mods_are_told_by_name() {
        let host = [module("base", "1", 7), module("more", "2", 8), module("trees", "1", 9)];
        let guest = [module("base", "1", 6), module("more", "3", 8), module("cats", "1", 1)];
        assert_eq!(
            differences(&host, &guest),
            [
                Difference::Files("base".into()),
                Difference::Version { name: "more".into(), host: "2".into(), guest: "3".into() },
                Difference::Missing("trees".into()),
                Difference::Extra("cats".into()),
            ]
        );
        assert_eq!(differences(&host, &host), []);
        let turned: Vec<_> = host.iter().rev().cloned().collect();
        assert_eq!(differences(&host, &turned), [Difference::Order]);
    }

    #[test]
    fn a_foreign_protocol_is_known_by_its_number_alone() {
        let first = encode_first(&hello(1));
        assert_eq!(decode_first::<Hello>(&first), Ok(hello(1)));
        assert_eq!(decode_first::<Hello>(&[9, 1, 255, 255]), Err(Some(265)));
        assert_eq!(decode_first::<Hello>(&first[..10]), Err(None));
        assert_eq!(decode_first::<Hello>(&[1]), Err(None));
        let answer: Result<Welcome, Refusal> = Err(Refusal::Full);
        assert_eq!(decode_first(&encode_first(&answer)), Ok(answer));
    }

    #[test]
    fn a_name_is_one_short_line() {
        let p = PlayerId::new(1).unwrap();
        assert_eq!(tidy_name("  Ann\n of\tthe\u{7} hill ", p), "Ann of the hill");
        assert_eq!(tidy_name("\n", p), "2");
        assert_eq!(tidy_name(&"é".repeat(100), p).chars().count(), NAME_LETTERS);
    }

    #[test]
    fn a_command_no_machine_makes_is_no_command() {
        let with = |stick: Vec2| Command { stick, ..Command::default() };
        assert!(sound(&with(Vec2::Y)) && sound(&with(Vec2::ONE.normalize())));
        assert!(!sound(&with(Vec2::new(50.0, 0.0))) && !sound(&with(Vec2::NAN)));
        assert!(!sound(&Command { swing_pitch: Some(f32::INFINITY), ..Command::default() }));
    }

    /// A guest's bytes never bring the host down.
    #[test]
    fn a_place_outside_the_world_cannot_be_read() {
        let aimed = |cell: [i32; 3], local: [f32; 3]| (Tick(1), cell, local);
        let read = |bytes: &[u8]| decode::<(Tick, WorldPos)>(bytes);
        assert!(read(&encode(&aimed([1, -2, 3], [0.5; 3]))).is_some());
        for wrong in [aimed([i32::MAX; 3], [0.0; 3]), aimed([i32::MIN; 3], [0.0; 3]), aimed([0; 3], [f32::INFINITY; 3]), aimed([0; 3], [f32::NAN; 3]), aimed([0; 3], [1e30; 3])] {
            assert_eq!(read(&encode(&wrong)), None);
        }
    }
}
