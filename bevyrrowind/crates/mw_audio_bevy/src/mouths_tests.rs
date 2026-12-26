//! The mouth takes the loudness of its line, at the switch and the slider of the talk lab's panel.

use bevy_app::App;
use bevy_ecs::prelude::*;
use mw_actors_bevy::faces::Talking;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::mouths;
use crate::voices::LipSync;

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable { name: name.into(), value: value.into(), layer: SetBy::Console, note: None });
    app.update();
    app.update();
}

fn mouth(app: &App, e: Entity) -> Option<f32> {
    app.world().get::<Talking>(e).map(|t| t.0)
}

#[test]
fn the_mouth_follows_the_voice_and_closes_with_it() {
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    mouths::add(&mut app);
    let speaker = app.world_mut().spawn(LipSync { level: 0.5 }).id();
    let other = app.world_mut().spawn((LipSync { level: 0.5 }, Talking(0.9))).id();
    app.update();
    app.update();
    assert_eq!(mouth(&app, speaker), None, "off by default: the mouth stays shut");
    set(&mut app, "audio.mouth.enabled", "true");
    assert_eq!(mouth(&app, speaker), Some(0.5));
    assert_eq!(mouth(&app, other), Some(0.9), "a mouth somebody else moves is left alone");
    app.world_mut().get_mut::<LipSync>(speaker).unwrap().level = 0.25;
    set(&mut app, "audio.mouth.gain", "2");
    assert_eq!(mouth(&app, speaker), Some(0.5), "the slider opens it wider");
    app.world_mut().entity_mut(speaker).remove::<LipSync>();
    app.update();
    assert_eq!(mouth(&app, speaker), None, "the line is over: it closes and the face blinks again");
    app.world_mut().entity_mut(speaker).insert(LipSync { level: 1.0 });
    app.update();
    app.update();
    assert!(mouth(&app, speaker).is_some());
    set(&mut app, "audio.mouth.enabled", "false");
    assert_eq!((mouth(&app, speaker), mouth(&app, other)), (None, Some(0.9)), "switched off in the middle of a line");
}
