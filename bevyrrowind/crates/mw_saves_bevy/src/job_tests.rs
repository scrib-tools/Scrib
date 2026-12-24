//! Jobs played from the first word to the pay, over made-up records, through the game's own plugins.
//!
//! A second job: its records with [`Content`], its story with [`Game`].

mod game;
mod questions;

use game::{Content, Game, If, Records};
use mw_rpg_bevy::inventory::GOLD;
use sf_ui_bevy::ReaderAction;

const FERRYMAN: &str = "zq_ferryman";
const NOTE: &str = "zq_note";
const LAMP: &str = "zq_lamp";
/// The job, and the other one the ferryman has.
const DROWNED: &str = "zq_drowned";
const BELLS: &str = "zq_bells";

/// The ferryman wants the lamp of his drowned boat back; a note says where it lies. Two coins fall out of the note, once: the
/// journal takes a stage it has already only once, whatever the script remembers.
fn the_drowned_lamp() -> Records {
    let mut c = Content::new();
    c.person(FERRYMAN);
    c.note(
        NOTE,
        "It lies below the pier.<BR>",
        "short PCSkipEquip\nshort done\nif ( PCSkipEquip == 1 )\nif ( done == 0 )\nJournal \"zq_drowned\" 20\nPlayer->AddItem \"gold_001\" 2\nset done to 1\nendif\nset PCSkipEquip to 0\nendif",
    );
    c.thing(LAMP, "if ( OnActivate == 1 )\nJournal \"zq_drowned\" 30\nActivate\nendif");
    c.quest(DROWNED, "The Drowned Lamp", &[(10, "He wants his lamp."), (20, "It is below the pier."), (30, "I have it."), (100, "He paid me.")], true);
    c.quest(BELLS, "The Quiet Bells", &[(10, "The bells are quiet.")], false);
    c.greeting(FERRYMAN, &[If::Stage(DROWNED, 100)], "My friend.");
    c.greeting(FERRYMAN, &[If::Stage(DROWNED, 10)], "Any news of my lost lamp?");
    c.greeting(FERRYMAN, &[], "I lost a boat, and a lost lamp with it. And the quiet bells...");
    c.line("lost lamp", FERRYMAN, &[If::Stage(DROWNED, 100)], "It burns again.", "");
    let pay = "Player->RemoveItem \"zq_lamp\" 1\nPlayer->AddItem \"gold_001\" 40\nJournal \"zq_drowned\" 100";
    c.line("lost lamp", FERRYMAN, &[If::Has(LAMP)], "That is the one. Here.", pay);
    c.line("lost lamp", FERRYMAN, &[If::Stage(DROWNED, 10)], "Read the note.", "");
    c.line("lost lamp", FERRYMAN, &[], "Bring it to me. Take that note.", "Journal \"zq_drowned\" 10");
    c.line("quiet bells", FERRYMAN, &[], "Nobody rings them.", "Journal \"zq_bells\" 10");
    c.finish()
}

/// One made-up job through the real plugins: talk, journal, followed quest, a note taken and read, a scripted thing taken,
/// a real save, a load into a fresh app, the thing handed over, the pay, the next quest followed.
///
/// Stand-ins, because there is no window, no baked world and no player's body here:
/// - the cell's streaming (`Game::enter_cell`): the same spawners and hooks, called by hand on what the overlay leaves;
/// - the people have no bodies, and the player's cell is written by hand (`ScriptRegion`);
/// - the keys and clicks: the messages that they become (`ActivateCommand`, `DialogueRequestEvent`, `ReaderEvent`,
///   `UseItemRequest` for the bag's Use, `SaveRequest`, `LoadRequest`). The bag's own window stays shut, so the clock
///   does not stand while the note is used, as it does in the game.
#[test]
fn a_job_from_the_first_word_to_the_pay() {
    let saves = tempfile::tempdir().unwrap();
    let records = the_drowned_lamp();
    let mut game = Game::new(&records, saves.path());

    // The first word, the job, and a second one for later.
    game.use_on(FERRYMAN);
    assert_eq!(game.heard(), "I lost a boat, and a lost lamp with it. And the quiet bells...");
    assert_eq!(game.ask("lost lamp"), "Bring it to me. Take that note.");
    assert_eq!((game.quest(DROWNED), game.followed()), ((10, false), Some(DROWNED)), "the job is given and followed");
    assert_eq!(game.ask("quiet bells"), "Nobody rings them.");
    assert_eq!(game.followed(), Some(DROWNED), "the first job stays the followed one");
    game.goodbye();

    // The note: opened where it lies, taken from its page, read from the bag.
    game.use_on(NOTE);
    game.page(ReaderAction::Take);
    assert_eq!((game.has(NOTE), game.is_there(NOTE)), (1, false));
    assert_eq!(game.journal(DROWNED), [10], "taken, not yet read from the bag");
    game.use_from_bag(NOTE);
    game.page(ReaderAction::Close);
    assert_eq!(game.journal(DROWNED), [10, 20], "the note's script wrote the journal");
    assert_eq!(game.has(GOLD), 2, "and its coins fell out");

    // The lamp: its script hears the use, writes the journal and lets it be taken.
    game.use_on(LAMP);
    assert_eq!((game.has(LAMP), game.is_there(LAMP)), (1, false));
    assert_eq!(game.journal(DROWNED), [10, 20, 30]);

    let save = game.save();
    drop(game);
    let mut game = Game::continued(&records, saves.path(), &save);
    assert_eq!((game.journal(DROWNED), game.journal(BELLS)), (vec![10, 20, 30], vec![10]), "the journal came back");
    assert_eq!(game.followed(), Some(DROWNED));
    assert_eq!((game.has(NOTE), game.has(LAMP), game.has(GOLD)), (1, 1, 2));
    assert_eq!((game.is_there(NOTE), game.is_there(LAMP), game.is_there(FERRYMAN)), (false, false, true), "what was taken is gone");
    game.use_from_bag(NOTE);
    game.page(ReaderAction::Close);
    assert_eq!((game.journal(DROWNED), game.has(GOLD)), (vec![10, 20, 30], 2), "read again: its script remembers");

    // The lamp for the pay.
    game.use_on(FERRYMAN);
    assert_eq!(game.heard(), "Any news of my lost lamp?", "he remembers");
    assert_eq!(game.ask("lost lamp"), "That is the one. Here.");
    assert_eq!((game.has(LAMP), game.has(GOLD)), (0, 42), "the lamp for the pay");
    assert_eq!((game.quest(DROWNED), game.journal(DROWNED)), ((100, true), vec![10, 20, 30, 100]), "done");
    assert_eq!(game.followed(), Some(BELLS), "the other quest is next");
    assert_eq!(game.ask("lost lamp"), "It burns again.");
    assert_eq!(game.has(GOLD), 42, "paid once");
    game.goodbye();
}

/// A load in the running game of a save from before the first quest, which has no `sf/quests` section.
#[test]
fn a_save_from_before_the_job_forgets_the_followed_quest() {
    let saves = tempfile::tempdir().unwrap();
    let records = the_drowned_lamp();
    let mut game = Game::new(&records, saves.path());
    let before = game.save();
    game.use_on(FERRYMAN);
    game.ask("lost lamp");
    game.goodbye();
    game.use_on(NOTE);
    game.page(ReaderAction::Take);
    assert_eq!((game.followed(), game.has(NOTE)), (Some(DROWNED), 1));

    game.load(&before);
    assert_eq!((game.followed(), game.journal(DROWNED)), (None, vec![]), "nothing to follow yet");
    assert_eq!((game.has(NOTE), game.is_there(NOTE)), (0, true), "the note lies there again");
    game.use_on(FERRYMAN);
    game.ask("quiet bells");
    assert_eq!(game.followed(), Some(BELLS), "the first quest of this world");
}
