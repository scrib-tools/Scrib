//! Dying and coming back: by a creature's blows, with the keys and the pad, and over the edge of the level.

use sf_action_bevy::PhysicsHeld;
use sf_combat_bevy::Combatant;
use sf_sample::{Belongings, Creature, Held, Story, StorySave};
use sf_ui_screens::{DeathScreen, SheetScreen};
use sf_ui_bevy::ScreenStackRes;
use sf_rpg::rules::DialogueTick;
use sf_world_bevy::WorldOverlay;

use super::*;

impl Run {
    /// Whether the death screen takes a choice.
    fn dead_and_asked(&self) -> bool {
        let world = self.app.world();
        world.resource::<ScreenStackRes>().0.is_open("death")
            && world.iter_entities().any(|e| e.get::<DeathScreen>().is_some_and(|s| s.focus().is_some()))
    }

    fn kept(&self) -> (Belongings, Vec<u8>, StorySave) {
        let world = self.app.world();
        let overlay = world.resource::<WorldOverlay>().0.read().expect("free").to_bytes();
        (world.resource::<Belongings>().clone(), overlay, world.resource::<Story>().save(DialogueTick(0)))
    }

    fn whole(&self) -> bool {
        let vitals = self.app.world().get::<Combatant>(self.player).expect("they fight").fighter.vitals;
        vitals.health.cur.to_bits() == vitals.health.max.to_bits() && vitals.stamina.cur.to_bits() == vitals.stamina.max.to_bits()
    }

    fn held_seen(&mut self) -> Option<bool> {
        let world = self.app.world_mut();
        world.query_filtered::<&Visibility, With<Held>>().iter(world).next().map(|v| *v != Visibility::Hidden)
    }
}

/// The level with the start this far in front of the brute, the stone at the start's feet and the post beside it.
pub(super) fn at_the_brute(gap: f32) -> Content {
    let z = gap - 22.0;
    let mut text = BASE.text("assets/levels/start.ron");
    for (from, to) in [
        ("at: (0.0, 0.2, 8.0)", format!("at: (0.0, 0.2, {z:.1})")),
        ("(id: \"sample/stone\", at: (-1.5, 0.0, 8.0))", format!("(id: \"sample/stone\", at: (0.0, 0.0, {:.1}))", z - 0.8)),
    ] {
        assert!(text.contains(from));
        text = text.replacen(from, &to, 1);
    }
    let mut content = Content::load("start").expect("the sample's files load");
    content.level = Level::parse(&text).expect("the level parses");
    content
}

#[test]
fn one_dies_comes_back_with_what_one_had_and_is_hurt_again() {
    let mut run = Run::new(at_the_brute(6.0));
    run.frames(30);
    let (brute, post) = (run.creature(Vec3::new(0.0, 0.0, -22.0)), run.creature(Vec3::new(-2.5, 0.0, -1.0)));
    let (home, start, full) = (run.at(brute), run.feet(), run.health(brute));
    run.tap(KeyCode::KeyE);
    for key in [KeyCode::KeyI, KeyCode::Enter, KeyCode::KeyI] {
        run.tap(key);
    }
    assert_eq!(run.held_seen(), Some(true));
    // One of them is dead, the other hurt.
    run.app.world_mut().get_mut::<Combatant>(post).expect("it fights").fighter.vitals.health.cur = 0.0;
    run.app.world_mut().get_mut::<Combatant>(brute).expect("it fights").fighter.vitals.health.cur = full * 0.5;
    let kept = run.kept();

    let old = run.player;
    assert!(run.until(&[], 7200, |r| r.health(old) <= 0.0), "{} left", run.health(old));
    assert!(run.app.world().get::<PhysicsHeld>(old).is_some() && run.held_seen() == Some(false));
    let there = run.feet();
    // No list, no swing, no step, nothing put down: before the screen and behind it.
    for _ in 0..2 {
        for key in [KeyCode::KeyI, KeyCode::KeyE, KeyCode::KeyW, KeyCode::Space] {
            run.tap(key);
        }
        assert!(!run.swing(), "the dead swing");
        let world = run.app.world_mut();
        assert_eq!(world.query::<&SheetScreen>().iter(world).count(), 0, "the dead look at their things");
        assert!(run.until(&[], 600, Run::dead_and_asked), "no screen");
    }
    assert!(run.prompt().is_none() && run.feet().distance(there) < 1e-3 && run.kept() == kept);
    run.frames(600);
    assert!(run.dead_and_asked() && run.player == old, "the screen waits");

    run.tap(KeyCode::Enter);
    assert!(run.player != old && !run.dead_and_asked() && run.whole());
    let camera = { let world = run.app.world_mut(); world.query_filtered::<&Transform, With<sf_camera_bevy::PlayerCamera>>().single(world).expect("one camera").translation };
    assert!((run.feet() - start).with_y(0.0).length() < 0.1 && camera.distance(start) < 6.0, "at {}, seen from {camera}", run.feet());
    assert!(run.kept() == kept, "they have {:?}", run.kept().0);
    assert_eq!(run.held_seen(), Some(true));
    assert!(run.health(post) <= 0.0, "the dead stay dead");
    let brute = run.creature(home);
    assert!((run.health(brute) - full).abs() < 1e-3 && run.at(brute).distance(home) < 1.0, "it is as at the start");
    let world = run.app.world_mut();
    assert_eq!(world.query::<&Creature>().iter(world).count(), 2, "one body each");

    assert!(run.until(&[KeyCode::KeyS], 60, |r| r.feet().distance(start) > 0.5), "they cannot walk");
    assert!(run.swing(), "they cannot swing");
    let player = run.player;
    assert!(run.until(&[], 3600, |r| !r.whole()), "it does not notice them again: {} of {} away", run.at(brute), run.health(player));
}

#[test]
fn who_walks_over_the_edge_dies_and_the_pad_brings_them_back() {
    let mut content = Content::load("start").expect("the sample's files load");
    let text = BASE.text("assets/levels/start.ron").replacen("at: (0.0, 0.2, 8.0), yaw: 0.0", "at: (0.0, 0.2, 38.0), yaw: 180.0", 1);
    content.level = Level::parse(&text).expect("the level parses");
    let mut run = Run::new(content);
    run.frames(30);
    let start = run.feet();
    assert!(run.until(&[KeyCode::KeyW], 300, |r| !r.grounded()), "no edge at {}", run.feet());
    assert!(run.until(&[], 900, Run::dead_and_asked), "falling at {}", run.feet());
    let deep = run.feet().y;
    run.frames(60);
    assert!((run.feet().y - deep).abs() < 1e-3, "they fall on");

    // Pad South is the choice; held on, it is no jump of the one who is back, nor is a held click a swing.
    let jumps = |r: &mut Run, most: u32| (0..most).any(|_| {
        r.frames(1);
        r.feet().y > start.y + 0.3
    });
    run.pad(GamepadButton::DPadDown);
    run.mouse(true);
    run.pad_down(GamepadButton::South, true);
    assert!(!jumps(&mut run, 20) && !run.blade_seen(), "a held button is the game's");
    assert!(!jumps(&mut run, 40) && run.whole() && run.feet().distance(start) < 0.1, "at {}", run.feet());
    run.pad_down(GamepadButton::South, false);
    run.mouse(false);
    run.frames(5);
    run.pad_down(GamepadButton::South, true);
    assert!(jumps(&mut run, 60), "they cannot jump");
}
