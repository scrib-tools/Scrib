//! The yard (`records/yard.ron`): its door is locked without the key and opens with it, the quest goes from Finn over Gwen to the
//! reward, and counts too when she was freed first.

use sf_interaction_bevy::Doors;

use super::*;

/// The yard's door, m west of the middle.
const DOOR_X: f32 = -15.4;

/// The sample's files with the player before the yard's door, looking at it, Finn close behind, and `key` on the way or not.
fn before_the_yard(key: bool) -> Run {
    let mut text = BASE.text("assets/levels/start.ron");
    let key = if key { "placed: [(id: \"sample/yard_key\", at: (-13.4, 0.0, 8.0))," } else { "placed: [" };
    for (from, to) in [
        ("at: (0.0, 0.2, 8.0), yaw: 0.0", "at: (-12.0, 0.2, 8.0), yaw: 90.0"),
        ("\"sample/finn\", at: (-12.5, 0.0, 10.5)", "\"sample/finn\", at: (-9.5, 0.0, 8.0)"),
        ("placed: [", key),
    ] {
        assert!(text.contains(from), "{from}");
        text = text.replacen(from, to, 1);
    }
    let mut content = Content::load("start").expect("the sample's files load");
    content.level = Level::parse(&text).expect("the level parses");
    let mut run = Run::new(content);
    run.frames(30);
    run
}

impl Run {
    fn yard_door(&self) -> f32 {
        let doors = self.app.world().resource::<Doors>();
        doors.iter().find(|(_, d)| d.object.translation.x < -10.0).expect("the yard has a door").1.state.t
    }

    /// Takes the key on the way, unlocks, opens and talks to Gwen.
    fn free_her(&mut self) {
        self.walk_to(KeyCode::KeyW, "Pick up Yard key");
        self.tap(KeyCode::KeyE);
        self.walk_to(KeyCode::KeyW, "Unlock");
        assert!(self.feet().x > DOOR_X);
        self.tap(KeyCode::KeyE);
        assert_eq!((self.prompt(), self.yard_door()), (Some(("E", "Open")), 0.0), "it is not unlocked");
        self.tap(KeyCode::KeyE);
        self.frames(60);
        assert!(self.yard_door() > 0.99);
        self.walk_to(KeyCode::KeyW, "Talk to Gwen");
        self.tap(KeyCode::KeyE);
        assert_eq!(self.line(), "The door is open! Tell Finn that I am all right.");
        self.tap(KeyCode::Escape);
    }
}

#[test]
fn without_the_key_the_yard_stays_locked() {
    let mut run = before_the_yard(false);
    run.walk_to(KeyCode::KeyW, "Locked");
    run.tap(KeyCode::KeyE);
    run.frames(60);
    assert_eq!((run.prompt(), run.yard_door()), (Some(("E", "Locked")), 0.0));
    run.until(&[KeyCode::KeyW], 180, |_| false);
    assert!(run.feet().x > DOOR_X, "through a locked door to {}", run.feet());
}

#[test]
fn finn_asks_the_key_opens_and_finn_pays_once() {
    let mut run = before_the_yard(true);
    assert_eq!(run.ask("Finn"), ["I will get her out.", "Not now."]);
    run.say(KeyCode::Digit1);
    assert_eq!(run.job(), Some(("The locked yard".into(), "Take the key from the thief behind the yard".into())));
    run.free_her();
    assert_eq!(run.step(), "Tell Finn that Gwen is free");
    assert_eq!(run.ask("Finn"), ["She is free."]);
    run.say(KeyCode::Digit1);
    assert_eq!((run.bag(), run.job()), (vec!["sample/yard_key".to_owned(), "sample/pearl".to_owned()], None));
    assert!(run.ask("Finn").is_empty(), "it is paid again");
}

#[test]
fn freed_before_finn_asked_is_paid_too() {
    let mut run = before_the_yard(true);
    run.free_her();
    assert_eq!(run.job(), None);
    assert_eq!(run.ask("Finn"), ["She is free.", "Not now."]);
    run.say(KeyCode::Digit1);
    assert!(run.bag().contains(&"sample/pearl".to_owned()) && run.job().is_none());
}
