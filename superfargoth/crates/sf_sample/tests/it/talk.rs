//! Talking: walked up to, asked, answered with a choice that takes and gives, remembered; one more person, topic and choice.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use sf_records::{RecordFormat, apply_record_file};
use sf_rpg::rules::DialogueTick;
use sf_sample::{Belongings, Standing, Story, StorySave};
use sf_rpg::talk::{TalkCause, TalkClosed};
use sf_tunables::SetBy;
use sf_tunables_bevy::SetTunable;
use sf_ui_screens::DialogueScreen;

use super::*;

const WALK: KeyCode = KeyCode::CapsLock;

/// The last line, the choices (words, can be picked), the topics.
pub(super) type Window = (String, Vec<(String, bool)>, Vec<String>);

impl Run {
    /// The open window.
    pub(super) fn window(&mut self) -> Option<Window> {
        let world = self.app.world_mut();
        let mut screen = world.query::<&mut DialogueScreen>().iter_mut(world).next()?;
        let view = &mut screen.view;
        let line = view.entries().rev().find_map(|e| if let sf_rpg_ui::EntryKind::Line(l) = &e.kind { Some(l.text()) } else { None });
        let topics = view.topic_order().to_vec().iter().filter_map(|t| view.topics().get(t).map(|r| r.name.clone())).collect();
        Some((line.unwrap_or_default(), view.options().iter().map(|o| (o.text(), o.enabled)).collect(), topics))
    }

    pub(super) fn line(&mut self) -> String {
        self.window().expect("the window is open").0
    }

    pub(super) fn bag(&self) -> Vec<String> {
        self.app.world().resource::<Belongings>().0.loadout.inventory().stacks().iter().map(|s| s.item.to_string()).collect()
    }

    pub(super) fn walk_to(&mut self, key: KeyCode, prompt: &str) {
        assert!(self.until(&[key, WALK], 600, |r| r.prompt() == Some(("E", prompt))), "{:?} at {}", self.prompt(), self.feet());
    }

    /// A number key as the window reads it: a real key event, pressed and released.
    pub(super) fn digit(&mut self, key: KeyCode) {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            let logical_key = Key::Unidentified(NativeKey::Unidentified);
            self.app.world_mut().write_message(KeyboardInput { key_code: key, logical_key, state, text: None, repeat: false, window: Entity::PLACEHOLDER });
            self.frames(4);
        }
    }

    pub(super) fn pad(&mut self, button: GamepadButton) {
        for down in [true, false] {
            self.pad_down(button, down);
            self.frames(5);
        }
    }

    pub(super) fn pad_down(&mut self, button: GamepadButton, down: bool) {
        let world = self.app.world_mut();
        let pad = world.query_filtered::<Entity, With<Gamepad>>().iter(world).next().unwrap_or_else(|| world.spawn(Gamepad::default()).id());
        let mut pad = world.get_mut::<Gamepad>(pad).expect("a pad");
        pad.analog_mut().set(button, f32::from(u8::from(down)));
        if down { pad.digital_mut().press(button) } else { pad.digital_mut().release(button) }
    }
}

pub(super) fn with(placed: &str, records: &str) -> Content {
    let mut content = Content::load("start").expect("the sample's files load");
    let text = BASE.text("assets/levels/start.ron").replacen("placed: [", &format!("placed: [{placed}"), 1);
    content.level = Level::parse(&text).expect("the level parses");
    let source = content.records.add_source("test", &[]);
    let read = apply_record_file(&mut content.records, source, records, RecordFormat::Ron).expect("the records parse");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    content
}

#[test]
fn a_stone_is_given_to_her_for_a_plank_and_she_remembers() {
    let mut run = Run::start();
    run.walk_to(KeyCode::KeyD, "Talk to Ann");
    run.until(&[KeyCode::KeyD, WALK], 240, |_| false);
    assert!(run.feet().x < 4.5, "she lets the character through to {}", run.feet());
    run.tap(KeyCode::KeyE);
    assert_eq!(run.window(), Some(("Hello. I have not seen you before.".into(), vec![], vec!["The door".into(), "The stone".into()])));
    let at = run.feet();
    run.until(&[KeyCode::KeyA], 30, |_| false);
    run.tap(KeyCode::KeyI);
    assert_eq!((run.feet(), run.window().is_some()), (at, true), "the game waits");
    let world = run.app.world_mut();
    let faces = world.query::<(&Transform, &Standing)>().iter(world).find(|(_, s)| s.id.as_str() == "sample/ann").expect("she stands there").0.rotation * Vec3::Z;
    assert!(faces.x < -0.9, "she faces {faces}");

    run.tap(KeyCode::Enter);
    assert_eq!(run.line(), "It opens both ways. Mind who stands behind it.");
    run.tap(KeyCode::ArrowDown);
    run.tap(KeyCode::Enter);
    let choices = run.window().expect("open").1;
    assert_eq!(choices, [("[Stone 0/1] Here is a stone for you.".to_owned(), false), ("Maybe later.".to_owned(), true)]);
    run.digit(KeyCode::Digit1);
    assert_eq!(run.line(), "There is a stone lying west of here. I could use it.", "a greyed choice does nothing");
    run.digit(KeyCode::Digit2);
    assert_eq!(run.line(), "No hurry.");
    run.tap(KeyCode::Escape);
    assert_eq!(run.window(), None);

    run.walk_to(KeyCode::KeyA, "Pick up Stone");
    run.tap(KeyCode::KeyE);
    run.walk_to(KeyCode::KeyD, "Talk to Ann");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.line(), "Hello again.");
    run.tap(KeyCode::ArrowDown);
    run.tap(KeyCode::Enter);
    run.digit(KeyCode::Digit1);
    assert_eq!((run.line().as_str(), run.bag()), ("Just right. Take this plank for it.", vec!["sample/plank".to_owned()]));

    // Written as a save writes it and read back, she still knows.
    let save = run.app.world().resource::<Story>().save(DialogueTick(500));
    let read = sf_save::decode::<StorySave>(&sf_save::encode(&save)).expect("it is read");
    assert_eq!(read, save);
    run.app.insert_resource(Story::load(read, DialogueTick(500)));
    run.tap(KeyCode::Escape);
    run.tap(KeyCode::KeyE);
    run.tap(KeyCode::ArrowDown);
    run.tap(KeyCode::Enter);
    assert_eq!(run.window().map(|w| (w.0, w.1.len())), Some(("It holds my papers down. Thank you.".into(), 0)));
}

/// The pad does it all, and the button that says goodbye does not make the character jump.
#[test]
fn the_pad_talks_too() {
    let mut run = Run::start();
    run.walk_to(KeyCode::KeyD, "Talk to Ann");
    run.pad(GamepadButton::West);
    run.pad(GamepadButton::South);
    assert_eq!(run.line(), "It opens both ways. Mind who stands behind it.");
    run.pad(GamepadButton::DPadDown);
    run.pad(GamepadButton::DPadDown);
    run.pad(GamepadButton::South);
    assert_eq!(run.window(), None);
    assert!(run.grounded(), "it jumped");
}

/// One more person is a record and a line; one more topic and one more choice are a record each.
#[test]
fn a_new_person_topic_and_choice_are_records() {
    let mut run = Run::new(with(
        r#"(id: "test/bo", at: (0.0, 0.0, 6.0)),"#,
        r#"[
        define(kind: "sample.person", id: "test/bo", value: (name: "Bo", interact: "sample/person", height: 1.5, radius: 0.4)),
        define(kind: "sf.dialogue.rule", id: "test/hey", value: (concept: Greeting, criteria: ["speaker.id is test/bo"],
            line: Some((topic: "greeting", response: "hey.")), options: Some("test/hey"))),
        define(kind: "sf.dialogue.rule", id: "test/well", value: (concept: Topic("well"), criteria: ["speaker.id is test/bo"],
            line: Some((topic: "well", response: "it is dry.")), effects: [Item(item: "sample/stone", count: 2)])),
        define(kind: "sf.dialogue.rule", id: "test/ask", value: (concept: Named("option.test/hey"),
            line: Some((topic: "greeting", response: "and the well?")), then: Some((concept: "ann/fine", who: Speaker)))),
        ]"#,
    ));
    run.frames(120);
    run.walk_to(KeyCode::KeyW, "Talk to Bo");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.window(), Some(("hey.".into(), vec![("and the well?".into(), true)], vec!["well".into()])), "only what is Bo's");
    run.digit(KeyCode::Digit1);
    assert_eq!(run.line(), "No hurry.");
    run.tap(KeyCode::Enter);
    assert_eq!((run.line().as_str(), run.bag()), ("it is dry.", vec!["sample/stone".to_owned()]));
}

/// `dialogue.*` set while the game runs: fewer choices under the next line, and what people remember, after a load too.
#[test]
fn the_engines_dialogue_tunables_are_obeyed() {
    let more = |id: &str| r#"define(kind: "sf.dialogue.rule", id: "test/%s", value: (concept: Named("option.ann/stone"), line: Some((topic: "greeting", response: "%s")))),"#.replace("%s", id);
    let mut run = Run::new(with("", &format!("[{}{}]", more("one"), more("two"))));
    run.frames(120);
    for (name, value) in [("dialogue.options.max", "2"), ("dialogue.memory.per_speaker", "3")] {
        run.app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    }
    run.walk_to(KeyCode::KeyD, "Talk to Ann");
    run.tap(KeyCode::KeyE);
    run.tap(KeyCode::ArrowDown);
    run.tap(KeyCode::Enter);
    let choices = run.window().expect("open").1;
    assert_eq!(choices.len(), 2, "four without the setting: {choices:?}");
    let remembered = |run: &Run| run.app.world().resource::<Story>().memory.params().per_speaker;
    assert_eq!(remembered(&run), 3);
    run.app.insert_resource(Story::load(StorySave::default(), DialogueTick(500)));
    run.frames(1);
    assert_eq!(remembered(&run), 3, "a loaded story");
}

/// However its window closes, the end of a conversation is told once, with whom it was.
#[test]
fn the_end_of_a_conversation_is_told_once() {
    #[derive(Resource, Default)]
    struct Heard(Vec<TalkClosed>);
    let content = Content::load("start").expect("the sample's files load");
    let mut run = Run::built(content, None, false, |app| {
        app.init_resource::<Heard>().add_systems(Last, |mut ends: MessageReader<TalkClosed>, mut heard: ResMut<Heard>| heard.0.extend(ends.read().copied()));
    });
    run.frames(120);
    run.walk_to(KeyCode::KeyD, "Talk to Ann");
    for ends in 1..=2 {
        run.tap(KeyCode::KeyE);
        assert!(run.window().is_some(), "she talks again");
        assert_eq!(run.app.world().resource::<Heard>().0.len(), ends - 1, "it goes on");
        run.tap(KeyCode::Escape);
        run.frames(5);
        let heard = &run.app.world().resource::<Heard>().0;
        assert_eq!((heard.len(), heard.last().map(|e| (e.cause, e.opened))), (ends, Some((TalkCause::Activate, true))));
    }
}

#[test]
fn a_rule_the_sample_cannot_run_is_refused() {
    let refused = |rest: &str| {
        let rule = format!(r#"[define(kind: "sf.dialogue.rule", id: "test/x", value: (concept: Greeting, {rest}))]"#);
        SamplePlugin::new(with("", &rule)).err().is_some_and(|e| e.contains("test/x"))
    };
    assert!(!refused(r#"criteria: ["player.item.sample/stone >= 1"]"#));
    assert!(refused(r#"criteria: ["player.item.test/none >= 1"]"#));
    assert!(refused(r#"criteria: ["player.mood = 1"]"#));
    assert!(refused("effects: [Gold(5)]"));
}
