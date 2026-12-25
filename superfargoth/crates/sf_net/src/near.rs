//! Which games are open on the same network. Who looks asks everybody there; an open game answers whoever asked. The asker
//! needs no fixed port, so several players on one computer can look at once.
//!
//! Anybody on the network may say anything here, so: an answer carries the number of the question, is never longer than the
//! question ([`ASK_BYTES`]: nobody can use a host to flood somebody else), its words are cut, and the list has an end.

use std::net::SocketAddr;

use serde::{Deserialize, Serialize};
use sf_ids::{MAX_PLAYERS, PlayerId};

use crate::wire::{decode, encode, tidy_name};

/// In front of both messages. It changes only with their layout, not with [`crate::wire::PROTOCOL`]: a game of another version is
/// still seen, and says why one cannot join it.
const MARK: [u8; 8] = *b"SFNEAR01"; // tunables: const (a format's name)
/// How long a question is; shorter ones get no answer.
pub const ASK_BYTES: usize = 512; // tunables: const (a format)
/// The longest word in an answer: with all four at this length it still fits.
const LETTERS: usize = 24; // tunables: const (a format's limit)
/// More games than this are not listed.
const MOST: usize = 32; // tunables: const (a capacity)

/// An open game, as it tells of itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// This opening of it: a game heard over two ways is one.
    pub id: u64,
    /// Its host's name.
    pub name: String,
    pub level: String,
    /// The program's version.
    pub build: String,
    /// How many play, the host too, and how many can.
    pub here: u8,
    pub most: u8,
    pub port: u16,
}

/// The question "who is open?" for the game `game`, with a number of one's own.
#[must_use]
pub fn ask(game: &str, number: u64) -> Vec<u8> {
    let mut said = [MARK.to_vec(), encode(&(number, short(game)))].concat();
    said.resize(ASK_BYTES, 0);
    said
}

/// The number of a question for `game`; `None` for anything else.
#[must_use]
pub fn asked(said: &[u8], game: &str) -> Option<u64> {
    let rest = said.strip_prefix(&MARK).filter(|_| said.len() >= ASK_BYTES)?;
    decode::<(u64, String)>(rest).filter(|(_, theirs)| *theirs == short(game)).map(|(number, _)| number)
}

/// What an open game answers to question `number`.
#[must_use]
pub fn answer(number: u64, notice: &Notice) -> Vec<u8> {
    let notice = Notice { name: short(&notice.name), level: short(&notice.level), build: short(&notice.build), ..notice.clone() };
    [MARK.to_vec(), encode(&(number, notice))].concat()
}

/// The game that answered question `number`; `None` for anything else.
#[must_use]
pub fn answered(said: &[u8], number: u64) -> Option<Notice> {
    let (to, mut notice) = decode::<(u64, Notice)>(said.strip_prefix(&MARK)?)?;
    if to != number || notice.port == 0 {
        return None;
    }
    notice.name = short(&tidy_name(&notice.name, PlayerId::HOST));
    (notice.level, notice.build) = (short(&notice.level), short(&notice.build));
    notice.most = notice.most.clamp(1, MAX_PLAYERS);
    notice.here = notice.here.clamp(1, notice.most);
    Some(notice)
}

fn short(words: &str) -> String {
    words.chars().filter(|c| !c.is_control()).take(LETTERS).collect()
}

/// A game one can go to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NearGame {
    pub address: SocketAddr,
    pub notice: Notice,
}

/// The open games heard of, by name.
#[derive(Clone, Debug, Default)]
pub struct NearList {
    games: Vec<NearGame>,
    /// How long ago each was heard, s; beside `games`.
    silent: Vec<f32>,
}

impl NearList {
    #[must_use]
    pub fn games(&self) -> &[NearGame] {
        &self.games
    }

    /// `notice` came from `from`; whether the list is another one now.
    pub fn hear(&mut self, from: SocketAddr, notice: Notice) -> bool {
        if let Some(at) = self.games.iter().position(|g| g.notice.id == notice.id) {
            self.silent[at] = 0.0;
            // The way it was heard first stays; what it says is new.
            let changed = self.games[at].notice != notice;
            self.games[at].notice = notice;
            return changed;
        }
        if self.games.len() >= MOST {
            return false;
        }
        let game = NearGame { address: SocketAddr::new(from.ip(), notice.port), notice };
        let key = |g: &NearGame| (g.notice.name.to_lowercase(), g.notice.id);
        let at = self.games.partition_point(|g| key(g) < key(&game));
        self.games.insert(at, game);
        self.silent.insert(at, 0.0);
        true
    }

    /// `dt` seconds go by; who was not heard for `forget` seconds is gone. Whether anybody is.
    pub fn wait(&mut self, dt: f32, forget: f32) -> bool {
        let before = self.games.len();
        for at in (0..before).rev() {
            self.silent[at] += dt;
            if self.silent[at] > forget {
                self.silent.remove(at);
                self.games.remove(at);
            }
        }
        self.games.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: u64, name: &str) -> Notice {
        Notice { id, name: name.into(), level: "yard".into(), build: "1.0".into(), here: 1, most: 4, port: 700 }
    }

    fn at(last: u8) -> SocketAddr {
        ([192, 168, 1, last], 9).into()
    }

    #[test]
    fn a_question_is_answered_for_its_own_game_and_number_only() {
        let said = ask("teapots", 7);
        assert_eq!((said.len(), asked(&said, "teapots"), asked(&said, "kettles")), (ASK_BYTES, Some(7), None));
        assert_eq!(asked(&said[..ASK_BYTES - 1], "teapots"), None, "a short question would get a longer answer");
        let back = answer(7, &notice(1, "Ann"));
        assert_eq!((answered(&back, 7), answered(&back, 8)), (Some(notice(1, "Ann")), None));
        for wrong in [&b""[..], b"SFNEAR01", b"SFNEAR01\xff\xff\xff", &said] {
            assert_eq!(answered(wrong, 7), None);
        }
    }

    #[test]
    fn an_answer_is_never_longer_than_the_question_and_never_says_nonsense() {
        let long = "\u{1F980}".repeat(500);
        let loud = Notice { id: u64::MAX, level: long.clone(), build: long.clone(), here: 200, most: 255, port: u16::MAX, ..notice(1, &long) };
        let back = answer(u64::MAX, &loud);
        assert!(back.len() <= ASK_BYTES, "{}", back.len());
        let heard = answered(&back, u64::MAX).expect("a notice");
        assert_eq!((heard.here, heard.most, heard.name.chars().count()), (MAX_PLAYERS, MAX_PLAYERS, LETTERS));
        assert_eq!(answered(&answer(1, &Notice { port: 0, ..notice(1, "Ann") }), 1), None, "nobody can go there");
    }

    #[test]
    fn the_list_is_by_name_one_line_a_game_and_forgets_who_is_silent() {
        let mut list = NearList::default();
        assert!(list.hear(at(3), notice(2, "Cleo")) && list.hear(at(2), notice(1, "ann")));
        assert!(!list.hear(at(9), notice(1, "ann")), "the same game over another way");
        assert!(list.hear(at(2), Notice { here: 2, ..notice(1, "ann") }), "one more is in it");
        let seen: Vec<_> = list.games().iter().map(|g| (g.notice.name.as_str(), g.address, g.notice.here)).collect();
        assert_eq!(seen, [("ann", ([192, 168, 1, 2], 700).into(), 2), ("Cleo", ([192, 168, 1, 3], 700).into(), 1)]);
        assert!(!list.wait(2.0, 3.0));
        list.hear(at(3), notice(2, "Cleo"));
        assert!(list.wait(2.0, 3.0));
        assert_eq!(list.games().len(), 1);
        for id in 10..100 {
            list.hear(at(4), notice(id, "Dan"));
        }
        assert_eq!(list.games().len(), MOST);
    }
}
