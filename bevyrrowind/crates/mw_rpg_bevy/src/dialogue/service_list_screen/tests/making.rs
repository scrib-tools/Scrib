//! Having a spell made over the dialogue, headless, with the real effects layer and the seller of `spells.rs`.

use bevy::input::gamepad::{Gamepad, GamepadButton};
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_ui_screens::{ComposeIntent, ComposePart, ComposeScreen, ComposeScreenModel, ComposeValue};
use tes3::esp::{EffectId, EffectSchool, MagicEffect, MagicEffectData, MagicEffectFlags};

use super::spells::{casts, knows, learn, seller_of};
use super::*;
use crate::created::CreatedRecords;
use crate::dialogue::spellmaking_screen::SPELLMAKING;
use crate::dialogue::spellmaking::{self, Maker, Refusal, SpellmakingEvent, SpellmakingRequest, row};
use crate::effects::test_records::{HEAL_SPELL, RACE_POWER, TOUCH_SPELL};

const HEAL: u64 = 75; // the MGEF index
const FORTIFY: u64 = 79;

/// A spellmaker, and a player who knows a heal and a Fortify Strength.
fn maker(gold: u32) -> (App, Entity) {
    let (mut app, dialogue) = seller_of(ServiceFlags::OFFERS_SPELLMAKING, gold, &[], |db| {
        let later = db.add_source("spellmaking", &[]);
        for (id_, effect_id) in [("restorehealth", EffectId::RestoreHealth), ("fortifyattribute", EffectId::FortifyAttribute)] {
            let flags = MagicEffectFlags::from_bits_truncate(mw_effects::flag::ALLOW_SPELLMAKING);
            let data = MagicEffectData { base_cost: 5.0, school: EffectSchool::Restoration, flags, ..Default::default() };
            db.define(later, id(id_), MagicEffect { effect_id, data, ..Default::default() }).unwrap();
        }
    });
    let db = app.world().resource::<MwStats>().db.clone();
    app.insert_resource(CreatedRecords::new(db.clone())).insert_resource(crate::inventory::ItemRecords(db)).insert_resource(words());
    learn(&mut app, StatOwner::Player(HOST_KEY), &[HEAL_SPELL, TOUCH_SPELL, RACE_POWER]);
    switch(&mut app, true);
    (app, dialogue)
}

fn switch(app: &mut App, on: bool) {
    app.world_mut().write_message(SetTunable::new("spellmaking.enabled", on.to_string(), SetBy::Console));
    for _ in 0..3 {
        app.update();
    }
}

fn offered(app: &App, dialogue: Entity) -> bool {
    let actions = app.world().get::<DialogueScreen>(dialogue).unwrap().view.actions();
    actions.iter().any(|a| a.id == ActionId::new(MwService::Spellmaking.id()))
}

fn open(app: &mut App, dialogue: Entity) {
    say(app, dialogue, DialogueRequest::Action { action: ActionId::new(MwService::Spellmaking.id()), option: None });
    app.update();
}

fn shown(app: &mut App) -> Option<ComposeScreenModel> {
    use bevy_ecs::system::RunSystemOnce;
    app.world_mut().run_system_once(|maker: Maker| spellmaking::model(&maker)).unwrap()
}

/// What a screen sends, all in one frame.
fn ask(app: &mut App, intents: &[ComposeIntent]) -> Vec<SpellmakingEvent> {
    for intent in intents {
        let fx = app.world().resource::<crate::effects::MwEffectsRes>().0.clone();
        let request = spellmaking::asks(app.world().resource::<Rpg>().making().unwrap(), &fx, intent).expect("means something");
        app.world_mut().write_message::<SpellmakingRequest>(request);
    }
    app.world_mut().resource_mut::<Messages<SpellmakingEvent>>().clear();
    app.update();
    app.world_mut().resource_mut::<Messages<SpellmakingEvent>>().drain().collect()
}

fn total(m: &ComposeScreenModel, label: &str) -> String {
    m.totals.iter().find(|t| t.label == label).map(|t| t.value.clone()).unwrap_or_default()
}

#[test]
fn the_switch_offers_the_service() {
    let (mut app, dialogue) = maker(100);
    assert!(offered(&app, dialogue));
    switch(&mut app, false);
    assert!(!offered(&app, dialogue));
    open(&mut app, dialogue);
    assert_eq!(app.world().resource::<Rpg>().making(), None);
}

#[test]
fn buying_takes_the_gold_and_teaches_the_spell() {
    let (mut app, dialogue) = maker(1000);
    open(&mut app, dialogue);
    let m = shown(&mut app).expect("open");
    assert_eq!(m.options.iter().map(|o| o.key).collect::<Vec<_>>(), [FORTIFY, HEAL], "by name, no power");
    assert!(!m.ready && m.note == "Choose an effect first.");
    ask(&mut app, &[ComposeIntent::Add(HEAL)]);
    // Two steps in one frame both count.
    ask(&mut app, &[ComposeIntent::Step { row: row::LOWEST, by: 2 }, ComposeIntent::Step { row: row::LOWEST, by: 2 }, ComposeIntent::Set { row: row::DURATION, value: 3 }]);
    let m = shown(&mut app).unwrap();
    let values: Vec<_> = m.rows.iter().filter_map(|r| if let ComposeValue::Number { value, .. } = r.value { Some((r.key, value)) } else { None }).collect();
    assert_eq!(values, [(row::LOWEST, 5), (row::HIGHEST, 5), (row::DURATION, 3)], "no area on oneself");
    assert!(m.ready && m.options[1].marked && !m.name.is_empty(), "{m:?}");
    let price: u64 = total(&m, "Price").parse().unwrap();
    assert!(price > 0 && total(&m, "Chance").is_empty(), "never fails, so no chance, as in the magic window");
    // Two presses in one frame.
    let events = ask(&mut app, &[ComposeIntent::Make, ComposeIntent::Make]);
    let [SpellmakingEvent::Made { spell, .. }] = &events[..] else { panic!("{events:?}") };
    assert_eq!((gold(&app), app.world().resource::<Rpg>().services.gold(TRAINER)), (1000 - price, Some(100 + price.cast_signed())));
    assert_eq!(app.world().resource::<Rpg>().making(), None);
    app.update();
    stat_tick(&mut app);
    assert_eq!(knows(&mut app, spell.as_str()), 1);
    assert!(casts(&mut app, spell.as_str()));
    // The same again: known, nothing paid.
    open(&mut app, dialogue);
    ask(&mut app, &[ComposeIntent::Add(HEAL)]);
    ask(&mut app, &[ComposeIntent::Set { row: row::LOWEST, value: 5 }, ComposeIntent::Set { row: row::DURATION, value: 3 }]);
    assert_eq!(ask(&mut app, &[ComposeIntent::Make]), [SpellmakingEvent::Refused(Refusal::Known)]);
    assert_eq!(gold(&app), 1000 - price);
}

#[test]
fn too_little_gold_or_a_refused_record_changes_nothing() {
    let (mut app, dialogue) = maker(1);
    open(&mut app, dialogue);
    ask(&mut app, &[ComposeIntent::Add(HEAL)]);
    ask(&mut app, &[ComposeIntent::Set { row: row::LOWEST, value: 100 }]);
    let poor = Refusal::Rule(mw_crafting::spellmaking::Refusal::TooLittleGold);
    assert_eq!(ask(&mut app, &[ComposeIntent::Make]), [SpellmakingEvent::Refused(poor)]);
    assert!(app.world().resource::<CreatedRecords>().overlay().created.is_empty());
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(id(GOLD), 9999, Attrs::new()).unwrap();
    app.world_mut().remove_resource::<CreatedRecords>();
    assert_eq!(ask(&mut app, &[ComposeIntent::Make]), [SpellmakingEvent::Refused(Refusal::Impossible)]);
    assert_eq!(gold(&app), 10_000);
}

#[test]
fn an_effect_on_an_attribute_asks_which() {
    let (mut app, dialogue) = maker(100);
    open(&mut app, dialogue);
    ask(&mut app, &[ComposeIntent::Add(FORTIFY)]);
    let m = shown(&mut app).unwrap();
    assert_eq!((m.question.map(|q| q.options.len()), m.entries.len()), (Some(8), 0));
    ask(&mut app, &[ComposeIntent::Answer(0)]);
    let m = shown(&mut app).unwrap();
    assert_eq!((m.question, m.entries.len()), (None, 1));
    assert!(m.name.contains(": ") && !m.name.contains('\u{2068}'), "{:?}", m.name);
}

#[test]
fn a_load_goodbye_and_a_better_disposition() {
    let (mut app, dialogue) = maker(100);
    open(&mut app, dialogue);
    app.world_mut().resource_mut::<Rpg>().close_service_sessions(); // what a load and a new game call (`mw_saves_bevy`)
    assert_eq!(app.world().resource::<Rpg>().making(), None);
    open(&mut app, dialogue);
    ask(&mut app, &[ComposeIntent::Add(HEAL)]);
    ask(&mut app, &[ComposeIntent::Set { row: row::LOWEST, value: 100 }]);
    let price = |app: &mut App| total(&shown(app).unwrap(), "Price").parse::<u32>().unwrap();
    let before = price(&mut app);
    app.world_mut().resource_mut::<Rpg>().state.npcs.set(TRAINER, 50, 100);
    assert!(price(&mut app) < before);
    say(&mut app, dialogue, DialogueRequest::Goodbye);
    assert_eq!(app.world().resource::<Rpg>().making(), None);
}

fn tap(app: &mut App, button: GamepadButton) {
    for down in [true, false] {
        let mut pads = app.world_mut().query::<&mut Gamepad>();
        let mut pad = pads.single_mut(app.world_mut()).unwrap();
        if down {
            pad.digital_mut().press(button);
        } else {
            pad.digital_mut().release(button);
        }
        pad.analog_mut().set(button, if down { 1.0 } else { 0.0 });
        (0..3).for_each(|_| app.update());
    }
}

/// The open screen, after `buttons`.
fn after(app: &mut App, buttons: &[GamepadButton]) -> ComposeScreen {
    for button in buttons {
        tap(app, *button);
    }
    app.world_mut().query::<&ComposeScreen>().single(app.world()).expect("the screen is open").clone()
}

/// From the conversation to the learned spell: Fortify Strength on another, with a strength of 3.
#[test]
fn a_spell_is_made_with_the_pad_alone() {
    use GamepadButton::{DPadDown, DPadLeft, DPadRight, DPadUp, South};
    let (mut app, dialogue) = maker(1000);
    app.world_mut().spawn(Gamepad::default());
    let button = DialogueFocus::Action(ActionId::new(MwService::Spellmaking.id()));
    let focused = |app: &App| app.world().get::<DialogueScreen>(dialogue).unwrap().view.focus() == Some(&button);
    for way in [DPadRight, DPadDown, DPadUp, DPadLeft].into_iter().cycle().take(12) {
        if !focused(&app) {
            tap(&mut app, way);
        }
    }
    assert!(focused(&app), "the button is reached: {:?}", app.world().get::<DialogueScreen>(dialogue).unwrap().view.focus());
    let screen = after(&mut app, &[South]);
    assert_eq!((screen.focus(), screen.model.heading.is_empty()), (Some(ComposePart::Option(FORTIFY)), false));
    assert!(!app.world().resource::<ScreenStackRes>().0.pauses_game() && is_open(&app, "dialogue"), "over the conversation");
    let screen = after(&mut app, &[South]);
    assert_eq!((screen.focus(), screen.model.entries.len()), (Some(ComposePart::Answer(0)), 0), "which attribute");
    let screen = after(&mut app, &[South]);
    assert_eq!((screen.focus(), screen.model.entries.len()), (Some(ComposePart::Value(row::RANGE)), 1), "its values");
    let screen = after(&mut app, &[DPadDown, DPadRight, DPadRight]);
    assert_eq!(screen.model.rows.iter().find(|r| r.key == row::LOWEST).unwrap().text, "3");
    // Back closes the values, not the screen; then down past the name to Buy.
    let screen = after(&mut app, &[GamepadButton::East, DPadDown, DPadDown]);
    assert_eq!((screen.focus(), screen.model.open, screen.model.ready), (Some(ComposePart::Make), None, true), "{:?}", screen.model);
    let price: u64 = total(&screen.model, "Price").parse().unwrap();
    tap(&mut app, South);
    assert!(!is_open(&app, SPELLMAKING) && is_open(&app, "dialogue"), "bought: back in the conversation");
    assert_eq!(app.world_mut().query::<&ComposeScreen>().iter(app.world()).count(), 0);
    assert_eq!(gold(&app), 1000 - price);
    stat_tick(&mut app);
    let made = app.world().resource::<CreatedRecords>().overlay().created[0].id.clone();
    assert_eq!(knows(&mut app, made.as_str()), 1);
}

/// However it ends, screen and session end together; opened again, it is empty.
#[test]
fn the_screen_and_the_session_end_together() {
    let (mut app, dialogue) = maker(1000);
    app.world_mut().spawn(Gamepad::default());
    let both = |app: &App| (is_open(app, SPELLMAKING), app.world().resource::<Rpg>().making().is_some());
    open(&mut app, dialogue);
    ask(&mut app, &[ComposeIntent::Add(HEAL)]);
    assert_eq!(both(&app), (true, true));
    tap(&mut app, GamepadButton::East);
    assert_eq!(both(&app), (true, true), "the values first");
    tap(&mut app, GamepadButton::East);
    assert_eq!((both(&app), is_open(&app, "dialogue")), ((false, false), true), "Back");
    open(&mut app, dialogue);
    assert_eq!((both(&app), shown(&mut app).unwrap().entries.len()), ((true, true), 0));
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(SPELLMAKING);
    app.update();
    assert_eq!(both(&app), (false, false), "the stack taken away");
    open(&mut app, dialogue);
    assert_eq!(both(&app), (true, true));
    // What walking away does (`walk_away.rs`).
    app.world_mut().resource_mut::<ScreenStackRes>().0.close("dialogue");
    app.update();
    app.update();
    assert_eq!(both(&app), (false, false), "walked away");
    assert_eq!(app.world_mut().query::<&ComposeScreen>().iter(app.world()).count(), 0);
    assert_eq!(gold(&app), 1000);
}
