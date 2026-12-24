//! The creation screen's host over the real records and the shipped flow: what the screen shows is what the game starts.

use sf_ui_screens::ChargenPart;

use super::*;
use crate::chargen::tests::{db, game, known, stat};

fn ui(edit: impl Fn(String) -> String) -> Option<App> {
    let mut app = game(db(edit)?);
    app.insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens())).init_resource::<ScreenStackRes>();
    add(&mut app);
    Some(app)
}

fn open_screen(app: &mut App, new_game: bool) -> Entity {
    app.world_mut().write_message(OpenChargen { new_game, show: None });
    app.update();
    app.world_mut().query_filtered::<Entity, With<ChargenHost>>().single(app.world()).unwrap()
}

fn send(app: &mut App, screen: Entity, intent: ChargenIntent) {
    app.world_mut().write_message(ChargenScreenEvent { screen, intent });
    app.update();
}

/// The step `id`'s tab and the option named `name`.
fn pick(app: &mut App, screen: Entity, id: &str, name: &str) {
    let host = app.world().get::<ChargenHost>(screen).unwrap();
    let tab = host.flow.steps.iter().position(|s| s.id == id).unwrap();
    let option = host.options[tab].iter().position(|o| o.1.name == name).unwrap_or_else(|| panic!("no {id} {name}"));
    send(app, screen, ChargenIntent::Pick { tab, option });
}

fn shown(app: &App, screen: Entity) -> ChargenScreenModel {
    app.world().get::<ChargenScreen>(screen).unwrap().model.clone()
}

/// The review's answers and numbers, a line each.
fn review(model: &ChargenScreenModel) -> Vec<String> {
    let review = model.tabs.iter().find_map(|t| if let ChargenBody::Review { rows, facts } = &t.body { Some((rows, facts)) } else { None });
    let (rows, facts) = review.expect("a review");
    let rows = rows.iter().map(|r| format!("{} {}", r.label, r.value));
    rows.chain(facts.iter().flat_map(|f| &f.lines).map(|(words, value)| format!("{words} {value}"))).collect()
}

#[test]
fn the_chargen_screen_lists_the_playable_records_and_its_review_is_the_character_confirmed() {
    let Some(mut app) = ui(|t| t) else { return };
    let screen = open_screen(&mut app, false);
    let host = app.world().get::<ChargenHost>(screen).unwrap().clone();
    let counts: Vec<usize> = host.options.iter().map(Vec::len).collect();
    println!("options per step {counts:?}");
    assert!(counts[2] > 1 && counts[3] > 1, "heads and hairs of the default race and sex");
    assert_eq!([&counts[..2], &counts[4..]].concat(), [10, 2, 21, 13, 0, 0], "races, sexes, classes, birthsigns, review, name");
    let model = shown(&app, screen);
    assert!(model.ready, "the defaults are a character: {}", model.note);
    for tab in &model.tabs {
        if let ChargenBody::Options { options, picked } = &tab.body {
            assert!(picked.is_some(), "{} opens on the default", tab.title);
            assert!(options.iter().all(|o| !o.name.is_empty()));
        }
    }
    pick(&mut app, screen, "race", "High Elf");
    pick(&mut app, screen, "class", "Mage");
    let model = shown(&app, screen);
    let lines = review(&model);
    println!("{lines:#?}");
    for line in ["chargen-step-race High Elf", "chargen-step-class Mage", "Destruction 45"] {
        assert!(lines.iter().any(|l| l == line), "{line}: {lines:?}");
    }
    let magicka = lines.iter().find_map(|l| l.strip_prefix("chargen-magicka ")).unwrap().parse::<f32>().unwrap();
    send(&mut app, screen, ChargenIntent::Confirm);
    app.update();
    assert!(!app.world().resource::<ScreenStackRes>().0.is_open(CHARGEN));
    assert_eq!(app.world().resource::<PlayerIdentity>().class, RecordId::new("Mage"));
    assert!((stat(&mut app, "magicka").1 - magicka).abs() < 0.5, "the review was the result");
    assert!(!known(&mut app).is_empty());
}

#[test]
fn a_blank_name_blocks_confirm_and_a_suggestion_fits_the_race() {
    let Some(mut app) = ui(|t| t) else { return };
    let screen = open_screen(&mut app, true);
    let tab = app.world().get::<ChargenHost>(screen).unwrap().flow.steps.iter().position(|s| s.id == "name").unwrap();
    send(&mut app, screen, ChargenIntent::Text { tab, value: "  ".into() });
    let model = shown(&app, screen);
    assert!(!model.ready && model.tabs[tab].missing);
    assert!(review(&model).iter().any(|l| l.starts_with("Strength")), "the sheet still shows");
    let mut names = Vec::new();
    for _ in 0..8 {
        send(&mut app, screen, ChargenIntent::Suggest { tab });
        let ChargenBody::Text { value, .. } = shown(&app, screen).tabs[tab].body.clone() else { panic!() };
        names.push(value);
    }
    println!("suggested {names:?}");
    names.sort();
    names.dedup();
    assert!(names.len() >= 7 && names.iter().all(|n| !n.trim().is_empty()));
    let confirm = |app: &mut App| app.world_mut().get_mut::<ChargenScreen>(screen).unwrap().activate(ChargenPart::Confirm, false);
    assert_eq!(confirm(&mut app), None, "the name was never open: Begin leads there first");
    assert_eq!(confirm(&mut app), Some(ChargenIntent::Confirm));
    let before = app.world().resource::<PlayerIdentity>().clone();
    send(&mut app, screen, ChargenIntent::Confirm);
    assert_eq!(app.world().resource::<PlayerIdentity>(), &before, "a new game is the main menu's to start");
    let confirmed: Vec<ChargenConfirmed> = app.world_mut().resource_mut::<Messages<ChargenConfirmed>>().drain().collect();
    assert!(confirmed.len() == 1 && confirmed[0].new_game && names.contains(&confirmed[0].identity.name));
}

#[test]
fn a_flow_with_fewer_steps_shows_fewer_tabs() {
    // The file decides: no review step, the class asked first.
    let edit = |t: String| t.replace("    (id: \"review\", title: \"chargen-step-review\", question: Some(\"chargen-question-review\"), kind: review),\n", "").replace('\r', "");
    let Some(mut app) = ui(edit) else { return };
    let screen = open_screen(&mut app, true);
    assert_eq!(shown(&app, screen).tabs.len(), 7);
}
