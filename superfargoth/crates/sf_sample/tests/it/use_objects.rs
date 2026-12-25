//! The lamp: walked to, turned on and off, one more in the text.

use sf_interaction_bevy::Lights;
use sf_records::{RecordFormat, apply_record_file};

use super::*;

impl Run {
    /// Whether each lamp is on, by its place west to east.
    pub(super) fn lamps(&self) -> Vec<bool> {
        let mut all: Vec<_> = self.app.world().resource::<Lights>().iter().map(|(_, l)| (l.at.x, l.state.lit)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|(_, lit)| lit).collect()
    }
}

/// The sample's level with one more object, a kind of usable at (0, 0, 5): straight ahead of the spawn.
fn with_object(kind: &str, change: impl FnOnce(&mut Content)) -> Run {
    let line = format!("(name: \"more\", shape: Box(size: (0.4, 1.2, 0.4)), at: (0.0, 0.0, 5.0), interact: Some(\"{kind}\")),");
    let mut content = with_line(&line);
    change(&mut content);
    let mut run = Run::new(content);
    run.frames(120);
    run
}

#[test]
fn the_lamp_of_the_level_is_walked_to_and_turned_on_and_off() {
    let mut run = Run::start();
    assert_eq!((run.prompt(), run.lamps()), (None, vec![false]), "nothing in reach at the start");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.lamps(), [false], "used from out of reach");
    // It stands two metres to the left, three ahead.
    assert!(run.until(&[KeyCode::KeyW, KeyCode::CapsLock], 240, |r| r.feet().z < 5.2), "it walks up: {}", run.feet());
    assert!(run.until(&[KeyCode::KeyA, KeyCode::CapsLock], 240, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
    assert_eq!(run.prompt(), Some(("E", "Turn on")));
    run.tap(KeyCode::KeyE);
    assert_eq!((run.prompt(), run.lamps()), (Some(("E", "Turn off")), vec![true]));
    run.tap(KeyCode::KeyE);
    assert_eq!((run.prompt(), run.lamps()), (Some(("E", "Turn on")), vec![false]));
    // Turned round on the spot, it is still in reach and no longer in front.
    run.until(&[KeyCode::KeyD], 12, |_| false);
    assert_eq!(run.prompt(), None, "facing away at {}", run.feet());
    run.tap(KeyCode::KeyE);
    assert_eq!(run.lamps(), [false], "used behind the back");
}

/// One more line in the level's text is one more lamp, with its own state.
#[test]
fn a_second_lamp_in_the_text_works_by_itself() {
    let mut run = with_object("sample/lamp", |_| {});
    assert!(run.until(&[KeyCode::KeyW], 120, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
    run.tap(KeyCode::KeyE);
    assert_eq!(run.lamps(), [false, true]);
}

/// One more record is one more kind, here one that starts lit; the prompt shows the key bound in `controls.toml`.
#[test]
fn a_new_kind_is_a_record_and_the_prompt_names_the_bound_key() {
    let mut run = with_object("test/fire", |content| {
        let source = content.records.add_source("test", &[]);
        let text = r#"[define(kind: "sf.interact.def", id: "test/fire", value: (
            slots: { "light": Some((kind: Light((radius_m: 3.0, intensity: 0.5, lit_default: true)), verb: "snuff", requires: (all: ["lit"]))) },
        ))]"#;
        let read = apply_record_file(&mut content.records, source, text, RecordFormat::Ron).expect("the record parses");
        assert!(read.errors.is_empty(), "{:?}", read.errors);
        let bound = BASE.text("assets/controls.toml").replace("key:KeyE", "key:KeyF");
        content.controls = toml::from_str(&bound).expect("the controls parse");
    });
    assert!(run.until(&[KeyCode::KeyW], 120, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
    assert_eq!(run.prompt(), Some(("F", "Turn off")));
    run.tap(KeyCode::KeyE);
    assert_eq!(run.lamps(), [false, true], "E is not bound");
    run.tap(KeyCode::KeyF);
    assert_eq!((run.lamps(), run.prompt()), (vec![false, false], None), "it has no verb to light it again");
}
