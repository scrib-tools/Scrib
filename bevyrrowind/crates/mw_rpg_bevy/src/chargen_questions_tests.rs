//! The questions that find a class: the shipped results against the original's code, and the way through them over made-up
//! questions, from the class's menu to the review.

use std::collections::BTreeMap;

use bevy_app::App;
use mw_install::MorrowindIni;
use sf_records::RecordId;
use sf_rpg::chargen::Questionnaire;
use sf_ui_screens::ChargenWindowsPart::Item;
use sf_ui_screens::{ChargenWindowPart, ChargenWindowsIntent, ChargenWindowsModel};

use super::*;
use crate::chargen_screen::{ChargenConfirmed, ChargenHost};
use crate::chargen_ways::tests::{at_menu_with, labels};
use crate::chargen_windows::tests::{back, done, records, send, shown};

/// `showClassQuestionDialog` of `OpenMW` @ `00c983a7` (GPL-3.0), `charactercreation.cpp:554-648`, line by line.
#[expect(clippy::match_same_arms, reason = "the original's cases, one for one")]
fn original(combat: u32, magic: u32, stealth: u32) -> &'static str {
    if combat > 7 {
        return "Warrior";
    } else if magic > 7 {
        return "Mage";
    } else if stealth > 7 {
        return "Thief";
    }
    match combat {
        4 => "Rogue",
        5 if stealth == 3 => "Scout",
        5 => "Archer",
        6 if stealth == 1 => "Barbarian",
        6 if stealth == 3 => "Crusader",
        6 => "Knight",
        7 => "Warrior",
        _ => match magic {
            4 => "Spellsword",
            5 => "Witchhunter",
            6 if combat == 2 => "Sorcerer",
            6 if combat == 3 => "Healer",
            6 => "Battlemage",
            7 => "Mage",
            _ => match stealth {
                3 if magic == 3 => "Bard",
                3 => "Warrior",
                5 if magic == 3 => "Monk",
                5 => "Pilgrim",
                6 if magic == 1 => "Agent",
                6 if magic == 3 => "Assassin",
                6 => "Acrobat",
                7 => "Thief",
                _ => "Warrior",
            },
        },
    }
}

#[test]
fn the_shipped_results_are_the_originals_for_every_tally_of_ten_answers() {
    let db = records(|t| t);
    let record = db.get::<Questionnaire>(&RecordId::new("class_questions")).unwrap();
    assert_eq!(record.problem(&made_up().0), None);
    let mut seen = 0;
    for combat in 0..=10 {
        for magic in 0..=10 - combat {
            let stealth = 10 - combat - magic;
            let tallies: BTreeMap<String, u32> = [("combat", combat), ("magic", magic), ("stealth", stealth)].map(|(k, n)| (k.to_owned(), n)).into();
            assert_eq!(record.result(&tallies), original(combat, magic, stealth), "{combat} {magic} {stealth}");
            seen += 1;
        }
    }
    assert_eq!(seen, 66);
}

/// An ini with ten questions, the answers of each `Fight`, `Conjure` and `Hide` with its number, and `edit` over its text.
fn ini(edit: impl Fn(String) -> String) -> IniQuestions {
    let question = |n| format!("[Question {n}]\r\nQuestion=Riddle {n}?\r\nAnswerOne=Fight {n}\r\nAnswerTwo=\"Conjure {n}\"\r\nAnswerThree=Hide {n}\r\n");
    let text = format!("[General]\r\nQuestion=none of these\r\n{}", (1..=10).map(question).collect::<String>());
    let ini = MorrowindIni::parse(&edit(text).chars().map(|c| u8::try_from(c).expect("one byte a letter")).collect::<Vec<u8>>());
    IniQuestions::from_ini(|section, key| ini.get(section, key))
}

pub(crate) fn made_up() -> IniQuestions {
    ini(|t| t)
}

#[test]
fn the_questions_are_the_players_ini() {
    let IniQuestions(questions) = ini(|t| t.replace("Riddle 3?", "\"Un caf\u{e9}, or \"tea\"?\""));
    assert_eq!(questions.len(), 10);
    assert_eq!(questions[9].answers, ["Fight 10", "Conjure 10", "Hide 10"], "quotes around a value are not in it");
    assert_eq!(questions[2].text, "Un caf\u{e9}, or \"tea\"?", "those in it are");
    assert_eq!(questions[2].voice.as_deref(), Some("vo/misc/chargen qa3.wav"));
    assert_eq!(IniQuestions::from_ini(|_, _| None), IniQuestions::default());
}

/// The way's button is there when all ten can be asked; else the menu is as without it.
#[test]
fn without_whole_questions_the_menu_does_not_offer_them() {
    let ways = |questions: IniQuestions| {
        let (app, screen) = at_menu_with(|t| t, questions);
        labels(&app, screen, 0)
    };
    assert_eq!(ways(made_up()), ["sClassChoiceMenu1", "sClassChoiceMenu2", "sClassChoiceMenu3"]);
    for broken in [IniQuestions::default(), ini(|t| t.replace("AnswerTwo=\"Conjure 7\"", "")), ini(|t| t.replace("[Question 4]", "[Quest]"))] {
        assert_eq!(ways(broken), ["sClassChoiceMenu2", "sClassChoiceMenu3"]);
    }
}

/// The menu with the questions, the order of the answers a fixed one; the result for five, three and two is in the data.
fn asked() -> (App, Entity) {
    let (mut app, screen) = at_menu_with(|t| t.replace("\"Monk\"", "\"Weaver\""), made_up());
    app.world_mut().get_mut::<ChargenHost>(screen).unwrap().ways.seed = 7;
    (app, screen)
}

fn enter(app: &mut App, screen: Entity) {
    send(app, screen, ChargenWindowsIntent::Open { part: 0, link: 0 });
    assert_eq!(shown(app, screen).window, "class/0/0");
    assert_eq!(shown(app, screen).detail, "Riddle 1?", "from the first");
}

/// Back from question to question until they are left.
pub(crate) fn leave(app: &mut App, screen: Entity) {
    for at in (0..shown(app, screen).window.rsplit('/').next().unwrap().parse().unwrap()).rev() {
        assert_eq!(back(app, screen), format!("class/0/{at}"));
    }
    send(app, screen, ChargenWindowsIntent::Back);
}

/// Answers the open questions with the answers that begin with these words.
pub(crate) fn reply(app: &mut App, screen: Entity, words: &[(&str, usize)]) {
    for word in words.iter().flat_map(|(word, n)| std::iter::repeat_n(*word, *n)) {
        let place = labels(app, screen, 0).iter().position(|l| l.starts_with(word)).unwrap();
        send(app, screen, ChargenWindowsIntent::Open { part: 0, link: place });
    }
}

fn class_of(app: &App, screen: Entity) -> String {
    app.world().get::<ChargenHost>(screen).unwrap().choices().get("class").unwrap().to_owned()
}

#[test]
fn ten_answers_find_a_class_and_ok_goes_on_with_it() {
    let (mut app, screen) = asked();
    let app = &mut app;
    enter(app, screen);
    let first = shown(app, screen);
    assert_eq!((first.done, first.back.as_deref(), first.start, first.parts.len()), (None, Some("Return"), None, 1));
    reply(app, screen, &[("Hide", 5), ("Conjure", 3), ("Fight", 1)]);
    assert_eq!((shown(app, screen).window.as_str(), shown(app, screen).detail.as_str()), ("class/0/9", "Riddle 10?"));
    reply(app, screen, &[("Fight", 1)]);
    let result = shown(app, screen);
    assert_eq!((result.window.as_str(), result.parts.len()), ("class/0/10", 0));
    assert_eq!(result.detail, "chargen-found\n\nWeaver");
    assert_eq!((result.back.as_deref(), result.done.as_deref()), (Some("chargen-back"), Some("chargen-ok")), "without the game's own words");
    assert_eq!(class_of(app, screen), "miller", "not before it is taken");
    assert_eq!(done(app, screen), "birthsign");
    assert_eq!(done(app, screen), "review");
    let ChargenWindowPart::Links(links) = shown(app, screen).parts[0].clone() else { panic!("the review") };
    assert_eq!(links[2].value, "Weaver");
    // From the review the menu again, and its result back to the review.
    send(app, screen, ChargenWindowsIntent::Open { part: 0, link: 2 });
    assert_eq!(shown(app, screen).window, "class");
    enter(app, screen);
    reply(app, screen, &[("Fight", 2), ("Conjure", 3), ("Hide", 5)]);
    assert_eq!(done(app, screen), "review");
    send(app, screen, ChargenWindowsIntent::Done);
    let taken = app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().last().expect("confirmed");
    assert_eq!((taken.identity.class, taken.made), (RecordId::new("weaver"), None));
}

#[test]
fn back_leads_to_the_menu_from_the_first_question_and_from_the_result_and_the_next_time_starts_anew() {
    let (mut app, screen) = asked();
    let app = &mut app;
    enter(app, screen);
    reply(app, screen, &[("Fight", 4)]);
    leave(app, screen);
    assert_eq!(shown(app, screen).window, "class");
    assert_eq!((shown(app, screen).start, class_of(app, screen).as_str()), (Some(Item(0, 0)), "miller"), "nothing is taken");
    // The four are forgotten: these ten alone count.
    enter(app, screen);
    reply(app, screen, &[("Hide", 5), ("Conjure", 3), ("Fight", 2)]);
    assert_eq!(shown(app, screen).detail, "chargen-found\n\nWeaver");
    assert_eq!(back(app, screen), "class");
    assert_eq!(class_of(app, screen), "Weaver", "Back takes it, as in the original");
    // Another order of the answers now and then.
    let mut orders = std::collections::BTreeSet::new();
    for _ in 0..30 {
        enter(app, screen);
        orders.insert(labels(app, screen, 0));
        back(app, screen);
    }
    assert_eq!(orders.len(), 6);
    assert_eq!(back(app, screen), "race");
}

#[test]
fn back_in_a_question_opens_the_one_before_and_its_answer_no_longer_counts() {
    let (mut app, screen) = asked();
    let app = &mut app;
    enter(app, screen);
    assert_eq!(shown(app, screen).progress, "chargen-question-of 1 10", "the number and how many");
    reply(app, screen, &[("Hide", 5), ("Conjure", 3)]);
    let ninth = shown(app, screen);
    let wrong = labels(app, screen, 0).iter().position(|l| l.starts_with("Conjure")).unwrap();
    reply(app, screen, &[("Conjure", 1)]);
    assert_eq!((shown(app, screen).progress.as_str(), shown(app, screen).start), ("chargen-question-of 10 10", None));
    assert_eq!(back(app, screen), "class/0/8");
    // The same question with its answers where they were, the focus on the one that was given.
    assert_eq!(shown(app, screen), ChargenWindowsModel { start: Some(Item(0, wrong)), ..ninth });
    reply(app, screen, &[("Fight", 1)]);
    assert_eq!(shown(app, screen).start, None, "the next begins at its start");
    reply(app, screen, &[("Fight", 1)]);
    let result = shown(app, screen);
    assert_eq!((result.detail.as_str(), result.progress.as_str()), ("chargen-found\n\nWeaver", ""), "as five, three and two at once");
}

/// The words of the shipped text.
#[test]
fn a_chargen_question_says_which_of_how_many() {
    let (mut app, screen) = asked();
    let en: sf_ui::LanguageIdentifier = "en".parse().unwrap();
    let words = sf_ui::L10nSource { mod_id: "base".into(), locale: en.clone(), path: "l10n/en/bevyrrowind.ftl".into(), text: mw_base::GAME.text("l10n/en/bevyrrowind.ftl") };
    let (localizer, issues) = sf_ui::Localizer::build(&[en], &[words], false);
    assert!(issues.is_empty(), "{issues:?}");
    app.insert_resource(sf_ui_bevy::UiLocalizer(localizer));
    enter(&mut app, screen);
    reply(&mut app, screen, &[("Hide", 2)]);
    assert_eq!(shown(&app, screen).progress, "3 of 10");
}

/// The answers come to a class that the player's data does not have.
#[test]
fn a_class_that_is_not_there_is_said_in_the_menu_and_not_taken() {
    let (mut app, screen) = asked();
    enter(&mut app, screen);
    reply(&mut app, screen, &[("Conjure", 10)]);
    let menu = shown(&app, screen);
    assert_eq!((menu.window.as_str(), menu.notice.as_str(), menu.start), ("class", "chargen-found-gone Mage", Some(Item(0, 0))));
    assert_eq!(class_of(&app, screen), "miller");
    enter(&mut app, screen);
    assert_eq!(shown(&app, screen).notice, "");
}

/// Two questions with two answers, written in the file: the player's own are not needed, and nothing is Rust.
#[test]
fn a_mods_questions_are_a_file() {
    let file = r#"[define(kind: "sf.chargen.questionnaire", id: "class_questions", value: (
        questions: Asked([(text: "Bread?", answers: ["Bake it.", "Eat it."]), (text: "Cloth?", answers: ["Cut it.", "Wear it."])]),
        leanings: ["maker", "taker"],
        results: [(when: [("maker", over(1))], gives: "weaver")],
        otherwise: "miller",
    ))]"#;
    let edit = |t: String| if t.contains(r#"id: "class_questions""#) { file.to_owned() } else { t };
    for (answers, found) in [([0, 0], "Weaver"), ([0, 1], "Miller")] {
        let (mut app, screen) = at_menu_with(edit, IniQuestions::default());
        send(&mut app, screen, ChargenWindowsIntent::Open { part: 0, link: 0 });
        assert_eq!((shown(&app, screen).detail.as_str(), labels(&app, screen, 0)), ("Bread?", vec!["Bake it.".to_owned(), "Eat it.".to_owned()]));
        for link in answers {
            send(&mut app, screen, ChargenWindowsIntent::Open { part: 0, link });
        }
        assert_eq!(shown(&app, screen).detail, format!("chargen-found\n\n{found}"));
    }
}
