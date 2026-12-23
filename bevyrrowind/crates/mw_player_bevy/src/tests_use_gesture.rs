//! The use gesture on the real player body (headless, fixture clips): the hand's weight and target, the clip in its slot,
//! who wins.

use sf_action::ClipOutput;
use sf_anim_bevy::AnimTier;
use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;
use crate::tests::{app_setup, root};
use crate::tests_avatar::asset;

const DT: f32 = 1.0 / 60.0;

/// The player's body with the fixture graph, standing.
fn body() -> (App, Entity, Entity) {
    let (mut app, player) = app_setup(60, &mw_controls_bevy::keymap(), |app| {
        app.add_plugins(TunablesPlugin);
        add_parts(app);
        let play = |mut animators: Query<&mut Animator>| animators.iter_mut().for_each(|mut a| a.update(DT, AnimTier::A0));
        app.add_systems(PostUpdate, (run, play).chain());
    });
    let animator = app.world_mut().spawn((Animator::new(asset()), Transform::default())).id();
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    app.world_mut().entity_mut(player).insert((PlayerBody, feed, Stance::Sheathed));
    (0..30).for_each(|_| app.update());
    (app, player, animator)
}

/// Uses something `local` metres from the feet (character space: +x left, +z ahead).
fn ask(app: &mut App, player: Entity, clip: Option<&str>, local: Vec3) {
    let yaw = Mover::yaw_of(app.world().get::<Transform>(player).expect("a pose").rotation);
    let at = CharacterFrame::new(WorldPos::from_f64(root(app, player).as_dvec3()), yaw).to_world(local);
    app.world_mut().write_message(UseGestureAsked { clip: clip.map(str::to_owned), at });
    app.update();
}

fn reach(app: &App, player: Entity) -> Option<Reach> {
    app.world().get::<UseGesture>(player).expect("on every player body").reach
}

/// The reach's hand and its weights until it is over; its target stays within the arm.
fn weights(app: &mut App, player: Entity) -> (Option<usize>, Vec<f32>) {
    let (mut hand, mut all) = (None, Vec::new());
    for _ in 0..240 {
        let Some(r) = reach(app, player) else { break };
        hand = Some(r.hand);
        let shape = sf_action::BraceBody::estimate(app.world().get::<ActionBody>(player).expect("a mover").params.height);
        assert!(r.target.distance(shape.shoulders[r.hand]) <= shape.arms[r.hand] + 1e-3, "{:?}", r.target);
        all.push(r.weight);
        app.update();
    }
    assert!(reach(app, player).is_none(), "it ends");
    (hand, all)
}

/// The montage in the upper slot.
fn upper(app: &App, animator: Entity) -> Option<MontageId> {
    let a = app.world().get::<Animator>(animator).expect("an animator");
    a.instance.montage(a.asset.graph.slot("upper").expect("a slot")).map(|m| m.id)
}

const AHEAD: Vec3 = Vec3::new(-0.2, 1.1, 1.5);

#[test]
fn the_free_hand_goes_to_the_object_and_back() {
    let (mut app, player, animator) = body();
    ask(&mut app, player, None, AHEAD);
    let (hand, w) = weights(&mut app, player);
    let top = w.iter().position(|w| *w >= 1.0).expect("it gets there");
    assert_eq!(hand, Some(RIGHT), "the weapon is away");
    assert!(w[..=top].is_sorted() && w[top..].is_sorted_by(|a, b| a >= b), "{w:?}");
    assert!(w[0] < 0.1 && w[w.len() - 1] < 0.1, "no jump: {w:?}");
    assert!(upper(&app, animator).is_none());

    app.world_mut().entity_mut(player).insert(Stance::Drawn);
    ask(&mut app, player, None, AHEAD);
    assert_eq!(weights(&mut app, player).0, Some(LEFT), "the sword is in the right");
    ask(&mut app, player, None, Vec3::new(0.0, 1.1, -1.5));
    assert!(reach(&app, player).is_none(), "nothing behind the body");
}

#[test]
fn a_named_clip_plays_once_and_a_missing_one_is_logged_once_and_reaches() {
    let (mut app, player, animator) = body();
    ask(&mut app, player, Some("use.drink"), AHEAD);
    assert!(upper(&app, animator).is_some() && reach(&app, player).is_none());
    (0..240).for_each(|_| app.update());
    assert!(upper(&app, animator).is_none() && app.world().get::<UseGesture>(player).unwrap().clip.is_none(), "once");
    for _ in 0..2 {
        ask(&mut app, player, Some("no.such.clip"), AHEAD);
        assert!(weights(&mut app, player).1.iter().any(|w| *w > 0.99));
        assert_eq!(app.world().resource::<MissingClips>().0.len(), 1);
    }
}

#[test]
fn a_drink_or_an_attack_wins() {
    let (mut app, player, animator) = body();
    // Another's clip in the slot (a drink) stays.
    let drink = {
        let mut a = app.world_mut().get_mut::<Animator>(animator).unwrap();
        let asset = a.asset.clone();
        let (slot, clip) = (asset.graph.slot("upper").unwrap(), asset.graph.slot_clip("use.drink").unwrap());
        a.instance.play_slot(&asset.binding(), slot, SlotRequest { priority: 1, ..SlotRequest::new(MontageClip::Bound(clip)) }).unwrap()
    };
    ask(&mut app, player, Some("use.drink"), AHEAD);
    assert_eq!(upper(&app, animator), Some(drink));
    (0..240).for_each(|_| app.update());

    // An attack stops ours and lets the hand go; nothing starts under it.
    ask(&mut app, player, Some("use.drink"), AHEAD);
    assert!(upper(&app, animator).is_some());
    let attack = |mut c: Query<&mut ActionCharacter>| c.iter_mut().for_each(|mut c| c.output.clip = Some(ClipOutput { delta: Vec3::ZERO, yaw: 0.0, progress: 0.1 }));
    app.add_systems(PostUpdate, attack.before(run));
    app.update();
    assert!(upper(&app, animator).is_none());
    ask(&mut app, player, None, AHEAD);
    assert!(reach(&app, player).is_none());
}

#[test]
fn the_store_sets_the_time_and_switches_it_off() {
    let (mut app, player, _) = body();
    ask(&mut app, player, None, AHEAD);
    let before = weights(&mut app, player).1.len();
    let set = |app: &mut App, name: &str, value: &str| {
        app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        (0..3).for_each(|_| app.update());
    };
    set(&mut app, "mw.use_gesture.hold_s", "1.0");
    ask(&mut app, player, None, AHEAD);
    let after = weights(&mut app, player).1.len();
    assert!(after > before + 40, "{before} -> {after} frames");
    set(&mut app, "mw.use_gesture.enabled", "false");
    ask(&mut app, player, None, AHEAD);
    assert!(reach(&app, player).is_none());
}
