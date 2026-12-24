#![allow(clippy::float_cmp)] // "Exactly 0" is the contract: the pass is dropped on it.

use sf_action::TagId;
use sf_ai::{ActorKey, AwarenessConfig, PerceptClock, Stimulus};
use sf_combat::{Dealt, GuardResult, Side, Tier};
use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use bevy_math::Vec2;
use sf_action_bevy::PlayerAction;

use super::*;
use crate::tests::{action, mock};
use crate::tests_combat::armed_with;

/// The real player, with a camera on it and the edge cues.
fn seen_by(view: ViewChoice) -> (App, Entity, Entity) {
    let (mut app, player) = armed_with(|app| {
        app.add_plugins(TunablesPlugin);
        systems(app);
    });
    let mut camera = PlayerCamera::new(player);
    camera.set_view(view);
    let camera = app.world_mut().spawn(camera).id();
    for _ in 0..30 {
        app.update();
    }
    (app, player, camera)
}

fn edges(app: &App, camera: Entity) -> ScreenEdges {
    *app.world().get::<ScreenEdges>(camera).expect("on the player camera")
}

fn update(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

/// A landed blow from `from`, metres from the player's feet, by nobody who has a body.
fn strike(app: &mut App, player: Entity, from: Vec3) {
    let at = app.world().get::<ActionBody>(player).unwrap().loco.position;
    app.world_mut().write_message(HitLanded {
        attacker: Entity::PLACEHOLDER,
        defender: player,
        hit: 0,
        point: at.offset(from),
        kind: TagId::of("test.hit"),
        tier: Tier::Additive,
        side: Side::default(),
        guard: GuardResult::Unguarded,
        feel: TagId::of("test.feel"),
        credit: None,
        damage: Dealt::from_packet(&[(sf_combat::DamageType::default(), 20.0)]),
        buildup: Dealt::default(),
        push: 0.0,
        note: None,
        token: None,
        raw: 0.0,
        absorbed: 0.0,
    });
    update(app, 5);
}

fn set(app: &mut App, name: &'static str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
}

#[test]
fn a_blow_reddens_its_side_in_both_views_and_an_override_reaches_the_pass() {
    for view in [ViewChoice::FirstPerson, ViewChoice::ThirdPerson] {
        let (mut app, player, camera) = seen_by(view);
        assert!(!edges(&app, camera).draws(), "a calm player has no pass");
        let right = app.world().get::<PlayerCamera>(camera).unwrap().look().right();
        strike(&mut app, player, right);
        let e = edges(&app, camera);
        assert!(e.draws() && e.tint_sides.y > 0.2 && e.tint_sides.x < 0.05, "{e:?} for {view:?}");
        update(&mut app, 120);
        assert!(!edges(&app, camera).draws(), "gone again, and the pass with it");

        // The option at 0: the same blow draws nothing.
        set(&mut app, "camera.edges.hurt", "0");
        app.update();
        strike(&mut app, player, right);
        assert!(!edges(&app, camera).draws());
        // Back, with another reach: the pass reads it.
        set(&mut app, "camera.edges.hurt", "1");
        set(&mut app, "camera.edges.hurt_reach", "0.25");
        app.update();
        strike(&mut app, player, right);
        assert!(edges(&app, camera).draws() && edges(&app, camera).tint_reach == 0.25);
    }
}

#[test]
fn low_health_stays_at_the_edges() {
    let (mut app, player, camera) = seen_by(ViewChoice::ThirdPerson);
    let health = |app: &mut App, share: f32| {
        let mut c = app.world_mut().get_mut::<Combatant>(player).unwrap();
        c.fighter.vitals.health.cur = c.fighter.vitals.health.max * share;
    };
    health(&mut app, 0.1);
    update(&mut app, 120);
    assert!(edges(&app, camera).tint_sides.min_element() > 0.0);
    health(&mut app, 1.0);
    update(&mut app, 120);
    assert!(!edges(&app, camera).draws());
}

#[test]
fn a_sprint_blurs_in_first_person_only() {
    for (view, blurs) in [(ViewChoice::FirstPerson, true), (ViewChoice::ThirdPerson, false)] {
        let (mut app, _, camera) = seen_by(view);
        let (go, sprint) = (action(&mut app, PlayerAction::Stick), action(&mut app, PlayerAction::DodgeSprint));
        mock(&mut app, go, Vec2::Y);
        mock(&mut app, sprint, true);
        update(&mut app, 60);
        assert_eq!(edges(&app, camera).blur > 0.0, blurs, "{view:?}");
    }
}

/// Sneaking past people: alone, then under the eyes of someone who does not mind the player (their
/// awareness stays 0), then of a guard growing aware.
#[test]
fn the_hidden_rim_lifts_for_anyone_who_sees_the_player() {
    let (mut app, player, camera) = seen_by(ViewChoice::ThirdPerson);
    let settings = AiPerceptionSettings::default();
    let cfg: AwarenessConfig = settings.awareness;
    app.insert_resource(settings).insert_resource(AiPerceptClock { tick: 100, tick_s: 1.0 / 60.0 });
    let sneak = |app: &mut App, frames: usize| {
        for _ in 0..frames {
            app.world_mut().get_mut::<ActionCharacter>(player).unwrap().state.mode.mode = Mode::Sneak;
            app.world_mut().run_system_cached(cue).unwrap();
        }
    };
    let meter = |gain: f32, concerned: bool| {
        let mut m = AiAwareness::default();
        let pos = sf_coords::WorldPos::ORIGIN;
        m.0.apply(&cfg, &Stimulus::Sight { target: HOST, gain, pos, velocity: Vec3::ZERO, concerned }, PerceptClock::new(100, 1.0 / 60.0));
        m
    };
    sneak(&mut app, 60);
    let alone = edges(&app, camera);
    assert!(alone.darken > 0.0 && alone.desaturate > 0.0, "{alone:?}");

    let passer_by = app.world_mut().spawn((AiActor(ActorKey(1)), meter(1.0, false))).id();
    assert_eq!(player_detection([&app.world().get::<AiAwareness>(passer_by).unwrap().0], HOST_KEY).level, 0.0, "the trap: sees, and their level stays 0");
    sneak(&mut app, 60);
    assert_eq!(edges(&app, camera).darken, 0.0);
    // The same eyes on someone who follows the player, until they turn on them.
    let follow = |who| {
        let mut stack = sf_ai::DirectiveStack::new(ActorKey(1), sf_ai::GameTime::default());
        let spec = sf_ai::DirectiveSpec::new(DirectiveKind::Follow(who), sf_ai::DirectiveSource::Quest);
        stack.push(spec, sf_ai::GameTime::default(), &mw_ai::policy::MorrowindPolicy, &mut Vec::new());
        let mut all = AiDirectives::default();
        all.insert(stack);
        all
    };
    app.insert_resource(follow(ActorKey::player(HOST_KEY)));
    sneak(&mut app, 60);
    assert_eq!(edges(&app, camera).darken, alone.darken, "a companion is no onlooker");
    app.insert_resource(follow(ActorKey(7)));
    sneak(&mut app, 60);
    assert_eq!(edges(&app, camera).darken, 0.0, "someone else's companion is");
    app.world_mut().entity_mut(passer_by).insert(Dead);
    sneak(&mut app, 60);
    assert_eq!(edges(&app, camera).darken, alone.darken, "the dead see nothing");

    app.world_mut().spawn((AiActor(ActorKey(2)), perception::AiWatchful, meter(0.25, true)));
    sneak(&mut app, 60);
    let half = edges(&app, camera).darken;
    assert!(half > 0.0 && half < alone.darken, "a guard who only suspects: {half}");
}
