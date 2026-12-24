//! Scripts that ask the player something with buttons, saved before they hear the answer and loaded again (`mw/questions`,
//! [`crate::questions`]).

#![allow(clippy::float_cmp)] // whole counts

use std::path::Path;

use sf_save_bevy::sf_save::{SaveFile, SectionKey};

use super::game::{Content, Game, Records};

const LEVER: &str = "zq_lever";
const CHARM: &str = "zq_charm";
/// Reads answers, asks nothing.
const EAR: &str = "zq_ear";
const CLERK: &str = "zq_clerk";

/// Writes the button, from 1, behind what the number `out` holds: 1, then 2 are 12.
fn hears(out: &str) -> String {
    format!("set b to GetButtonPressed\nif ( b != -1 )\nset {out} to {out} * 10 + b + 1\nendif")
}

/// Asks once in its life, by itself.
fn asks_once(text: &str, out: &str) -> String {
    format!("short b\nshort asked\nif ( asked == 0 )\nset asked to 1\nMessageBox \"{text}\" \"Yes\" \"No\"\nendif\n{}", hears(out))
}

/// Asks when it is used.
fn asks_when_used(text: &str, out: &str) -> String {
    format!("short b\nif ( OnActivate == 1 )\nMessageBox \"{text}\" \"Yes\" \"No\"\nendif\n{}", hears(out))
}

fn numbers(c: &mut Content) {
    for n in ["lever", "clerk", "charm", "ear"] {
        c.number(n);
    }
}

/// A lever that asks when it is used, and a person whose line asks for the script that only listens.
fn a_lever() -> Records {
    let mut c = Content::new();
    numbers(&mut c);
    c.thing(LEVER, &asks_when_used("Pull it?", "lever"));
    c.thing(EAR, &format!("short b\n{}", hears("ear")));
    c.person(CLERK);
    c.greeting(CLERK, &[], "An offer.");
    c.line("offer", CLERK, &[], "Well?", "MessageBox \"Take it?\" \"Yes\" \"No\"");
    c.finish()
}

/// The charm, with that script, is in the player's bag from the start.
fn given(c: &mut Content, script: Option<String>) {
    c.item_with(CHARM, script);
    c.at_the_start("zq_giver", &format!("player->AddItem \"{CHARM}\" 1\nStopScript zq_giver_script"));
}

/// What [`Game::asked`] gives for that box.
#[allow(clippy::unnecessary_wraps)]
fn asked(text: &str) -> Option<(String, Vec<String>)> {
    Some((text.into(), vec!["Yes".into(), "No".into()]))
}

fn has_section(save: &Path) -> bool {
    let file = SaveFile::open(std::fs::read(save).unwrap()).unwrap();
    file.entry(&SectionKey::new(crate::OWNER, crate::questions::QUESTIONS).unwrap()).is_some()
}

/// Its script asks a single time and remembers that: the box comes back by itself, and it wakes for the answer. In the game
/// started again and in the running one.
#[test]
fn an_open_question_is_asked_again_after_a_load() {
    let saves = tempfile::tempdir().unwrap();
    let records = a_lever();
    let mut game = Game::new(&records, saves.path());
    game.use_on(LEVER);
    assert_eq!(game.asked(), asked("Pull it?"));
    let save = game.save();
    assert_eq!(game.asked(), asked("Pull it?"), "a save changes nothing");

    // The running game goes on, answers and loads: the answer was the other game's.
    game.choose(0);
    game.wait();
    assert_eq!((game.number("lever"), game.asked()), (1.0, None));
    for mut game in [game, Game::new(&records, saves.path())] {
        game.load(&save);
        assert_eq!((game.asked(), game.number("lever")), (asked("Pull it?"), 0.0));
        game.wait();
        assert!(game.asleep() > 0, "nothing to hear yet");
        game.choose(1);
        game.wait();
        assert_eq!((game.asked(), game.number("lever")), (None, 2.0), "heard once");
        game.use_on(LEVER);
        assert_eq!(game.asked(), asked("Pull it?"), "and it can ask again");
    }
}

/// Saved in the frame of the click, before the script's next tick.
#[test]
fn an_unread_answer_comes_back() {
    let saves = tempfile::tempdir().unwrap();
    let records = a_lever();
    let mut game = Game::new(&records, saves.path());
    game.use_on(LEVER);
    game.choose(1);
    let save = game.save();
    assert_eq!((game.asked(), game.number("lever")), (None, 0.0), "not read yet");
    assert!(has_section(&save));
    game.wait();
    assert_eq!(game.number("lever"), 2.0);

    let mut game = Game::continued(&records, saves.path(), &save);
    assert_eq!((game.asked(), game.number("lever")), (None, 2.0));
    let later = game.save();
    assert!(!has_section(&later), "read once, nothing left to save");
}

/// A save from before the section looks like one with nothing asked. It is loaded over a game whose box is up.
#[test]
fn a_save_without_the_section_asks_nothing() {
    let saves = tempfile::tempdir().unwrap();
    let records = a_lever();
    let mut game = Game::new(&records, saves.path());
    let save = game.save();
    assert!(!has_section(&save));
    game.use_on(LEVER);
    assert!(game.asked().is_some());
    game.load(&save);
    assert_eq!((game.asked(), game.number("lever")), (None, 0.0));
    game.use_on(LEVER);
    game.choose(0);
    game.wait();
    assert_eq!(game.number("lever"), 1.0);
}

/// Three askers of every kind, and a load over a game that asks something else: only the save's boxes, in their order, each
/// answer to its own.
#[test]
fn every_asker_of_the_save_gets_its_answer_and_no_other_box_stays() {
    let saves = tempfile::tempdir().unwrap();
    let mut c = Content::new();
    numbers(&mut c);
    c.thing(LEVER, &asks_when_used("Pull it?", "lever"));
    c.thing(EAR, "if ( OnActivate == 1 )\nMessageBox \"Something else?\" \"A\" \"B\" \"C\"\nendif");
    let script = c.script(CHARM, &asks_once("Keep the charm?", "charm"));
    given(&mut c, Some(script));
    c.at_the_start(CLERK, &asks_once("Sign here?", "clerk"));
    let records = c.finish();
    let mut game = Game::new(&records, saves.path());
    game.use_on(LEVER);
    let save = game.save();

    // The first box is answered, the next one is up, and one more was asked since.
    game.choose(0);
    game.wait();
    game.use_on(EAR);
    for mut game in [game, Game::new(&records, saves.path())] {
        game.load(&save);
        for (text, index) in [("Sign here?", 1), ("Keep the charm?", 0), ("Pull it?", 1)] {
            assert_eq!(game.asked(), asked(text));
            game.choose(index);
            game.wait();
        }
        assert_eq!(["clerk", "charm", "lever"].map(|n| game.number(n)), [2.0, 1.0, 2.0]);
        assert_eq!(game.asked(), None);
    }
}

/// The player walked away from what asked: it waits, through two loads, and hears the answer when they come back.
#[test]
fn a_question_of_a_thing_out_of_reach_comes_back() {
    let saves = tempfile::tempdir().unwrap();
    let records = a_lever();
    let mut game = Game::new(&records, saves.path());
    game.use_on(LEVER);
    game.walk(true);
    let save = game.save();
    game.load(&save);
    assert_eq!(game.asked(), asked("Pull it?"));
    game.choose(1);
    game.wait();
    assert_eq!((game.asked(), game.number("lever")), (None, 0.0), "too far to hear");
    let save = game.save();
    game.load(&save);
    assert_eq!((game.asked(), game.number("lever")), (None, 0.0));
    game.walk(false);
    assert_eq!(game.number("lever"), 2.0);
}

/// A line of a talk asks, and a script that never asks itself hears it.
#[test]
fn a_question_of_a_talk_comes_back() {
    let saves = tempfile::tempdir().unwrap();
    let records = a_lever();
    let mut game = Game::new(&records, saves.path());
    game.use_on(CLERK);
    game.ask("offer");
    assert_eq!(game.asked(), asked("Take it?"));
    let save = game.save();
    let mut game = Game::continued(&records, saves.path(), &save);
    assert_eq!(game.asked(), asked("Take it?"));
    game.choose(0);
    game.wait();
    assert_eq!((game.asked(), game.number("ear"), game.number("lever")), (None, 1.0, 0.0));
}

/// Other content than the save's: the scripts that asked are gone, or their things have another one. Nothing breaks, no box is
/// left of a script that is gone, and nobody hears an answer to what they did not ask.
#[test]
fn a_question_of_a_script_that_is_gone_is_dropped() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Scripts {
        Old,
        Other,
        None,
    }
    let content = |scripts: Scripts| {
        let mut c = Content::new();
        numbers(&mut c);
        let old = [c.script(LEVER, &asks_when_used("Pull it?", "lever")), c.script(CHARM, &asks_once("Keep the charm?", "charm"))];
        let other = ["lever", "charm"].map(|n| c.script(&format!("zq_other_{n}"), &asks_when_used("Push it?", n)));
        let [lever, charm] = match scripts {
            Scripts::Old => old.map(Some),
            Scripts::Other => other.map(Some),
            Scripts::None => [None, None],
        };
        c.thing_with(LEVER, lever);
        given(&mut c, charm);
        if scripts == Scripts::Old {
            c.at_the_start(CLERK, &asks_once("Sign here?", "clerk"));
        }
        c.finish()
    };
    let saves = tempfile::tempdir().unwrap();
    let before = content(Scripts::Old);
    let mut game = Game::new(&before, saves.path());
    game.use_on(LEVER);
    game.walk(true);
    let open = game.save();
    // All answered: the clerk has read it, the charm had no time to, the lever is too far away.
    game.choose(0);
    game.wait();
    assert_eq!((game.number("clerk"), game.asked()), (1.0, asked("Keep the charm?")));
    game.choose(0);
    game.choose(0);
    let answered = game.save();
    assert!(has_section(&answered));

    for scripts in [Scripts::Other, Scripts::None] {
        let after = content(scripts);
        for save in [&open, &answered] {
            let mut game = Game::continued(&after, saves.path(), save);
            while let Some((text, _)) = game.asked() {
                assert_ne!(text, "Sign here?");
                game.choose(0);
                game.wait();
            }
            assert_eq!((game.number("lever"), game.number("charm")), (0.0, 0.0), "{scripts:?}");
            game.use_on(LEVER);
            assert_eq!(game.asked(), if scripts == Scripts::Other { asked("Push it?") } else { None }, "the new script asks as ever");
        }
    }
}
