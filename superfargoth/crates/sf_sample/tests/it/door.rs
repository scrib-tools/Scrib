//! The door: it blocks, opens, lets the character through, closes and waits for whoever stands in the way.

use sf_interaction_bevy::{Doors, InteractionSettings};
use sf_ui_screens::HudView;

use super::*;

/// The way into the opening from the south, and the wall's middle.
const DOOR_X: f32 = 2.5;
const WALL_Z: f32 = 1.0;

const WALK: KeyCode = KeyCode::CapsLock;

impl Run {
    /// How far each door near the start is open, 0 to 1, by its place west to east; the yard's is `yard.rs`'s.
    fn doors(&self) -> Vec<f32> {
        let mut all: Vec<_> = self.app.world().resource::<Doors>().iter().map(|(_, d)| (d.object.translation.x, d.state.t)).filter(|d| d.0 > -10.0).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|(_, open)| open).collect()
    }

    /// At the level's door, facing it, close enough to use it.
    fn at_the_door() -> Self {
        let mut run = Self::start();
        assert!(run.until(&[KeyCode::KeyD, WALK], 240, |r| r.feet().x > DOOR_X - 0.5), "at {}", run.feet());
        assert!(run.until(&[KeyCode::KeyW], 240, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
        assert!((run.feet().x - DOOR_X).abs() < 0.2, "beside the door at {}", run.feet());
        run
    }

    /// Walks north against or through the door; where it ends.
    fn north(&mut self) -> f32 {
        self.until(&[KeyCode::KeyW, WALK], 180, |_| false);
        self.feet().z
    }
}

#[test]
fn a_closed_door_blocks_an_open_one_lets_through_and_closed_again_it_blocks() {
    let mut run = Run::at_the_door();
    assert_eq!((run.prompt(), run.doors()), (Some(("E", "Open")), vec![0.0]));
    let stopped = run.north();
    assert!(stopped > WALL_Z + 0.3 && stopped < WALL_Z + 0.6, "closed, it lets the character to z {stopped}");

    run.tap(KeyCode::KeyE);
    run.frames(60);
    assert_eq!(run.doors(), [1.0], "used, it opens");
    assert!(run.until(&[KeyCode::KeyW, WALK], 240, |r| r.feet().z < WALL_Z - 1.9), "open, it still blocks at {}", run.feet());

    // Turned back to it from the far side, out of its swing.
    assert!(run.until(&[KeyCode::KeyS, KeyCode::KeyA, WALK], 90, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
    assert_eq!(run.prompt(), Some(("E", "Close")));
    run.tap(KeyCode::KeyE);
    run.frames(60);
    assert_eq!(run.doors(), [0.0], "used again, it closes");
    run.until(&[KeyCode::KeyS, WALK], 240, |_| false);
    let back = run.feet().z;
    assert!(back < WALL_Z - 0.3 && back > WALL_Z - 0.6, "closed again, it lets the character back to z {back}");
}

#[test]
fn a_door_waits_for_the_character_in_its_way() {
    let mut run = Run::at_the_door();
    run.tap(KeyCode::KeyE);
    run.frames(60);
    // Into the swing, away from the leaf (it hangs on the west side), then turned to it.
    assert!(run.until(&[KeyCode::KeyW, WALK], 240, |r| r.feet().z < WALL_Z - 0.2), "at {}", run.feet());
    assert!(run.until(&[KeyCode::KeyD, WALK], 90, |r| r.feet().x > DOOR_X + 0.4), "at {}", run.feet());
    assert!(run.until(&[KeyCode::KeyA, WALK], 90, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
    run.frames(60);
    let at = run.feet();
    run.tap(KeyCode::KeyE);
    run.frames(180);
    let held = run.doors()[0];
    println!("held {held} open, the character at {at}");
    assert!(held > 0.05 && held < 1.0, "the door is {held} open with the character at {at}");
    assert!((run.feet() - at).length() < 0.05, "it pushed the character from {at} to {}", run.feet());
    // It goes on once the way is free.
    assert!(run.until(&[KeyCode::KeyS, WALK], 240, |r| r.feet().z > WALL_Z + 1.0), "stuck at {}", run.feet());
    run.frames(60);
    assert_eq!(run.doors(), [0.0]);
    assert!(run.north() > WALL_Z + 0.3, "closed, it lets the character through to {}", run.feet());
}

/// One more line in the level's text is one more door, with its own state.
#[test]
fn a_second_door_in_the_text_works_by_itself() {
    let mut run = Run::new(with_line(r#"(name: "more", shape: Box(size: (1.2, 2.2, 0.1)), at: (0.0, 0.0, 5.0), interact: Some("sample/door")),"#));
    run.frames(120);
    let stopped = run.north();
    assert!(stopped > 5.3 && stopped < 5.6, "closed, it lets the character to z {stopped}");
    run.tap(KeyCode::KeyE);
    run.frames(60);
    assert_eq!(run.doors(), [1.0, 0.0]);
    assert!(run.north() < 4.0, "open, it still blocks at {}", run.feet());
}

#[test]
fn the_swing_time_is_the_record_s() {
    let text = BASE.text("assets/records/tunables.ron");
    assert!(text.contains(r#"id: "interact.door.swing_s", value: (value: "0.6""#));
    let run = Run::start();
    assert!((run.app.world().resource::<InteractionSettings>().0.door_swing_s - 0.6).abs() < 1e-6);
}

/// The second key does the second thing the prompt offers; a bolted door stays shut until it is unbolted.
#[test]
fn the_second_key_bolts_the_door() {
    let mut run = Run::at_the_door();
    let second = |r: &Run| r.app.world().resource::<HudView>().prompt.as_ref().and_then(|p| p.secondary.as_ref()).map(|s| s.verb.clone());
    assert_eq!((run.prompt(), second(&run).as_deref()), (Some(("E", "Open")), Some("Bolt")));
    run.tap(KeyCode::KeyQ);
    assert_eq!((run.prompt(), second(&run)), (Some(("E", "Unbolt")), None));
    run.tap(KeyCode::KeyQ);
    run.frames(60);
    assert_eq!(run.doors(), [0.0], "bolted, it opens");
    run.tap(KeyCode::KeyE);
    assert_eq!((run.prompt(), run.doors()), (Some(("E", "Open")), vec![0.0]));
    run.tap(KeyCode::KeyE);
    run.frames(60);
    assert_eq!(run.doors(), [1.0], "unbolted, it does not open");
}

/// The use key held opens the list, the arrow keys choose, letting go does it.
#[test]
fn the_use_key_held_lists_what_the_door_offers() {
    let mut run = Run::at_the_door();
    run.key(KeyCode::KeyE, true);
    run.frames(60);
    let shown = |r: &Run| r.app.world().resource::<HudView>().prompt.clone().map(|p| (p.rows, p.highlight)).expect("a prompt");
    assert_eq!(shown(&run), (vec!["Open".to_owned(), "Bolt".to_owned()], None));
    for _ in 0..2 {
        run.tap(KeyCode::ArrowDown);
    }
    assert_eq!(shown(&run).1, Some(1));
    run.key(KeyCode::KeyE, false);
    run.frames(5);
    assert_eq!((run.prompt(), run.doors()), (Some(("E", "Unbolt")), vec![0.0]));
    assert!(shown(&run).0.is_empty(), "the list stays open");
}
