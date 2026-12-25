//! The yard (`records/yard.ron`): its door is locked without the key and opens with it, the quest goes from Finn over Gwen to the
//! reward, his for the truth or hers for the lie, and counts too when she was freed first.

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
        assert_eq!(self.line(), "You opened it! But I do not want to go home. Tell Finn that the yard was empty, and my blade is yours.");
        self.tap(KeyCode::Escape);
    }

    /// Walks to Gwen through the open door and talks.
    fn gwen_says(&mut self) -> String {
        self.walk_to(KeyCode::KeyW, "Talk to Gwen");
        self.tap(KeyCode::KeyE);
        let said = self.line();
        self.tap(KeyCode::Escape);
        said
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
    assert_eq!(run.step(), "Tell Finn the truth, or what Gwen asked for");
    assert_eq!(run.ask("Finn"), ["She is free.", "The yard was empty."]);
    run.say(KeyCode::Digit1);
    assert_eq!((run.bag(), run.job()), (vec!["sample/yard_key".to_owned(), "sample/pearl".to_owned()], None));
    assert!(run.ask("Finn").is_empty(), "it is paid again");
    run.tap(KeyCode::Escape);
    assert_eq!(run.gwen_says(), "You told Finn that I am here. I had asked you not to.");
}

#[test]
fn the_lie_is_paid_by_gwen_once_and_both_remember_it() {
    let mut run = before_the_yard(true);
    run.ask("Finn");
    run.say(KeyCode::Digit1);
    run.free_her();
    run.ask("Finn");
    run.say(KeyCode::Digit2);
    assert_eq!((run.bag(), run.step()), (vec!["sample/yard_key".to_owned()], "Tell Gwen that Finn believes you".to_owned()));
    assert!(run.ask("Finn").is_empty(), "he can still be told the truth");
    run.tap(KeyCode::Escape);
    assert_eq!(run.gwen_says(), "He believed you? Then here is my blade. Thank you.");
    assert_eq!((run.bag(), run.job()), (vec!["sample/yard_key".to_owned(), "sample/blade".to_owned()], None));
    assert_eq!(run.gwen_says(), "You kept my secret. I will not forget that.");
    assert_eq!(run.bag().len(), 2, "it is paid again");
    assert!(run.ask("Finn").is_empty());
    assert_eq!(run.line(), "No word of Gwen yet. If you hear anything, tell me.");
}

#[test]
fn freed_before_finn_asked_is_paid_too() {
    let mut run = before_the_yard(true);
    run.free_her();
    assert_eq!(run.job(), None);
    assert_eq!(run.ask("Finn"), ["She is free.", "The yard was empty.", "Not now."]);
    run.say(KeyCode::Digit1);
    assert!(run.bag().contains(&"sample/pearl".to_owned()) && run.job().is_none());
}
