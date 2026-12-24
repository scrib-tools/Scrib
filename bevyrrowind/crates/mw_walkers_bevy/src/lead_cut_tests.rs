//! A body taken from an NPC while it moves its chair (BG-260), headless on the harness of [`super::lead_in_tests`] with the
//! animation runtime: a fight and a knockdown, at every point of the pull and of the push. Exact: about a second
//! later nothing of the use is left on it (no montage, no weight on its hands, no claim, no use), the chair is at rest, and
//! the same NPC, its own again, goes and sits as if nothing had been.

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::components::Transform;
use sf_ai_bevy::{AiSightPlugin, AiThinking};
use sf_anim::fixtures::{biped, gait};
use sf_anim::{ClipRules, CookSettings, Event, cook_clip};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_controller_bevy::{Held, MoveIntent, Mover};
use sf_ids::GameInstant;
use sf_interaction_bevy::{ActiveUse, Furniture, PieceState};
use sf_physics_bevy::ImpactOnCharacter;
use sf_physics_bevy::sf_physics::BodyId;
use sf_sky_bevy::GameClock;
use sf_world::PlacementId;

use super::activity_tests::{demote, mortal, promote};
use super::drive_tests::{Floor, Thinks};
use super::lead_in_tests::{OPEN_MIN, PULL, PUSH, UNTIL_MIN, chair_at, holds_claim, setup, spawn_user_with};
use super::slot_use_tests::{HZ, LOOP, using};
use crate::physics::KNOCKDOWN_IMPULSE;
use crate::slot_use::WalkerSlotUse;

/// The two uses of a chair, and the clip each plays.
const MOVES: [(&str, &str); 2] = [("chair.pull_out", PULL), ("chair.push_in", PUSH)];
/// The weights a use of the hands leaves on the graph.
const WEIGHTS: [&str; 4] = ["hand_ik_l", "hand_ik_r", "hand_body_l", "hand_body_r"];

/// What takes the body.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cut {
    Fight,
    Knockdown,
}

struct Clips(sf_anim::Clip);

impl CompileSource for Clips {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, sf_anim::Clip), String> {
        let mut clip = self.0.clone();
        if [PULL, PUSH].contains(&reference) {
            clip.events = [(0.1, "attach"), (0.2, "contact.left"), (0.2, "contact.right"), (0.8, "release")].map(|(at, name)| Event::point(at, name)).to_vec();
        }
        Ok((ProductKey::new("anim.cook", reference), clip))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// [`super::lead_in_tests::asset`] with the hands' weights.
fn asset() -> Arc<AnimAsset> {
    let skeleton = biped();
    let src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let mut source = Clips(cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).unwrap());
    let params: Vec<String> = WEIGHTS.iter().map(|w| format!("(name: {w:?}, kind: Float(0.0))")).collect();
    let ron = format!(
        r#"(params: [{}], nodes: {{"walk": Clip(clip: "walk"), "full_slot": Slot(slot: "{}", input: "upper_slot"), "upper_slot": Slot(slot: "{}", input: "walk")}}, layers: [(node: "full_slot")], slot_clips: [{LOOP:?}, {PULL:?}, {PUSH:?}])"#,
        params.join(", "),
        mw_graphs::names::slots::FULL,
        mw_graphs::names::slots::UPPER,
    );
    let graph = compile_str("npc", &ron, &skeleton, &mut source).unwrap();
    let clips = graph.clips.iter().map(|c| Arc::new(source.clip(&c.reference).unwrap().1)).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// The harness, its NPC on its way to the chair, and what draws it.
fn stage() -> (App, BodyId, Entity, Entity) {
    let (mut app, chair) = setup();
    app.add_plugins((AiSightPlugin::<Floor>::default(), SfAnimPlugin));
    let npc = spawn_user_with(&mut app, (Transform::default(), Animator::new(asset()), AnimLod::forced(AnimTier::A0)));
    let drawn = app.world().get::<Mover>(npc).unwrap().animator.unwrap();
    mortal(&mut app, npc);
    (app, chair, npc, drawn)
}

fn animator(app: &App, drawn: Entity) -> &Animator {
    app.world().get::<Animator>(drawn).unwrap()
}

fn weights(app: &App, drawn: Entity) -> [f32; 4] {
    let a = animator(app, drawn);
    WEIGHTS.map(|w| a.instance.params.get(a.param(w).unwrap())[0])
}

/// What plays on the body, all of it or its upper half.
fn on_the_body(app: &App, drawn: Entity) -> Option<String> {
    let a = animator(app, drawn);
    [mw_graphs::names::slots::FULL, mw_graphs::names::slots::UPPER].into_iter().find_map(|name| {
        let slot = a.asset.graph.slot(name).unwrap();
        a.instance.montage(slot).map(|m| format!("{name}: {:?} at {:.2} s", a.instance.montage_clip(slot), m.time))
    })
}

fn piece(app: &App) -> PieceState {
    app.world().resource::<Furniture>().get(PlacementId(1)).unwrap().state
}

fn runs(app: &App, npc: Entity, use_id: &str) -> bool {
    app.world().get::<ActiveUse>(npc).is_some_and(|a| a.use_id.as_str() == use_id)
}

/// Runs until `use_id` is `ticks` ticks under way (0: the tick it starts on).
fn until_moving(app: &mut App, npc: Entity, use_id: &str, ticks: usize) {
    assert!((0..60 * HZ).any(|_| {
        app.update();
        if use_id == MOVES[1].0 && using(app, npc).is_some() {
            app.world_mut().resource_mut::<GameClock>().now = GameInstant::from_minutes(UNTIL_MIN + 1);
        }
        runs(app, npc, use_id)
    }), "{use_id} never started");
    for _ in 0..ticks {
        app.update();
    }
    assert!(runs(app, npc, use_id), "{use_id} is over after {ticks} ticks");
}

fn cut(app: &mut App, npc: Entity, how: Cut) {
    match how {
        Cut::Fight => promote(app, npc),
        Cut::Knockdown => {
            let point = app.world().get::<Mover>(npc).unwrap().loco.position;
            app.world_mut().write_message(ImpactOnCharacter { entity: npc, by: None, impulse: KNOCKDOWN_IMPULSE + 5.0, point, direction: Vec3::X, shape: None });
        }
    }
}

/// BG-260: whatever takes the body, whenever, nothing of the use stays on it, and the chair is nobody's and at rest.
#[test]
fn a_body_taken_while_it_moves_its_chair_keeps_nothing_of_it() {
    for how in [Cut::Fight, Cut::Knockdown] {
        for (use_id, clip) in MOVES {
            // Before its bones and clock, before the grasp, with the chair moving, and as it lets go.
            for ticks in [0, 1, 2, 3, 12, 30, 50, 70] {
                let at = format!("{how:?}, {ticks} ticks into {use_id}");
                let (mut app, chair, npc, drawn) = stage();
                until_moving(&mut app, npc, use_id, ticks);
                if ticks > 3 {
                    assert!(on_the_body(&app, drawn).is_some(), "{at}: {clip} is not on the body");
                }
                cut(&mut app, npc, how);
                for _ in 0..HZ {
                    app.update();
                }
                if how == Cut::Knockdown {
                    assert!(app.world().get::<Held>(npc).is_some() || app.world().get::<Mover>(npc).is_some(), "{at}");
                }
                assert_eq!(on_the_body(&app, drawn), None, "{at}: still played");
                assert!(!runs(&app, npc, use_id), "{at}: the use still runs");
                assert!(app.world().get::<WalkerSlotUse>(npc).is_none() && !holds_claim(&app), "{at}: it has the chair still");
                let was = chair_at(&app, chair);
                for _ in 0..HZ / 2 {
                    app.update();
                }
                // A body still a walker's lets go on its spring (`interact.use.let_go_halflife_s`).
                let left = weights(&app, drawn);
                assert!(left.iter().all(|w| *w < 0.01), "{at}: {WEIGHTS:?} {left:?}");
                assert_eq!(chair_at(&app, chair), was, "{at}: the chair moves by itself");
                assert!(!matches!(piece(&app), PieceState::Promoted { .. } | PieceState::Moving { .. }), "{at}: the chair is left {:?}", piece(&app));
            }
        }
    }
}

/// `ai.run off` while it pulls its chair out: the piece comes to rest, and so does its body, with nobody left to steer it.
#[test]
fn a_body_stands_once_its_chair_is_out_though_nobody_thinks() {
    let (mut app, _, npc, _) = stage();
    until_moving(&mut app, npc, MOVES[0].0, 12);
    app.world_mut().resource_mut::<Thinks>().0 = false;
    assert!((0..10 * HZ).any(|_| {
        app.update();
        !runs(&app, npc, MOVES[0].0)
    }), "the chair is never out");
    for _ in 0..HZ {
        app.update();
    }
    assert_eq!(app.world().get::<MoveIntent>(npc).unwrap().0.desired_velocity, Vec3::ZERO);
    let at = app.world().get::<Mover>(npc).unwrap().loco.position;
    for _ in 0..HZ {
        app.update();
    }
    let slid = app.world().get::<Mover>(npc).unwrap().loco.position.delta_f32(at).length();
    assert!(slid < 0.01, "it slid {slid} m");
}

/// `ai.run off` for longer than a stuck walk may last, once its chair is out: it stands where it is and does not get into the
/// seat from there. On again, it walks round the chair and sits.
#[test]
fn a_body_waits_behind_its_chair_while_nobody_thinks_and_then_walks_round_it() {
    let (mut app, _, npc, _) = stage();
    let think = |app: &mut App, on: bool| {
        app.world_mut().resource_mut::<Thinks>().0 = on;
        app.insert_resource(AiThinking(on));
    };
    let at = |app: &App| app.world().get::<Mover>(npc).unwrap().loco.position;
    until_moving(&mut app, npc, MOVES[0].0, 12);
    think(&mut app, false);
    assert!((0..10 * HZ).any(|_| {
        app.update();
        !runs(&app, npc, MOVES[0].0)
    }), "the chair is never out");
    for _ in 0..HZ {
        app.update();
    }
    let stood = at(&app);
    for _ in 0..10 * HZ {
        app.update();
        assert_eq!(using(&app, npc), None, "it sat down with nobody thinking");
    }
    let slid = at(&app).delta_f32(stood).length();
    assert!(slid < 0.01, "it went {slid} m");
    assert!(app.world().get::<WalkerSlotUse>(npc).is_some_and(|u| u.round_intent().is_some()), "its way round is kept");

    think(&mut app, true);
    let mut walked = 0.0_f32;
    let mut was = stood;
    assert!((0..20 * HZ).any(|_| {
        app.update();
        let now = at(&app);
        if app.world().get::<WalkerSlotUse>(npc).is_some_and(|u| u.round_intent().is_some()) {
            walked += now.delta_f32(was).length();
        }
        was = now;
        using(&app, npc).is_some()
    }), "it never sat");
    assert!(walked > 0.5, "it sat after {walked} m round the chair");
}

/// The hands' and the trunk's reach goes with the walker's hand feed, whatever the body was at: here a plain `UseNear` sitter's, set on the
/// frame the fight takes it (this biped has no hands of its own to reach with).
#[test]
fn a_fighter_keeps_no_weight_of_the_walkers_hands() {
    let (mut app, _, npc, drawn) = stage();
    until_moving(&mut app, npc, MOVES[0].0, 13);
    let mut a = app.world_mut().get_mut::<Animator>(drawn).unwrap();
    for w in WEIGHTS {
        a.set_float(w, 0.7);
    }
    cut(&mut app, npc, Cut::Fight);
    app.update();
    assert!(weights(&app, drawn).iter().all(|w| *w == 0.0), "{WEIGHTS:?} {:?}", weights(&app, drawn));
}

/// The NPC a fight took from its chair is a walker again: it walks, moves the chair and sits.
#[test]
fn after_the_fight_it_goes_back_and_sits() {
    for (use_id, _) in MOVES {
        for ticks in [0, 2, 12, 50] {
            let (mut app, _, npc, drawn) = stage();
            until_moving(&mut app, npc, use_id, ticks);
            cut(&mut app, npc, Cut::Fight);
            for _ in 0..HZ {
                app.update();
            }
            demote(&mut app, npc, drawn);
            app.world_mut().resource_mut::<GameClock>().now = GameInstant::from_minutes(OPEN_MIN);
            let mut walked = 0.0_f32;
            let mut was = app.world().get::<Mover>(npc).unwrap().loco.position;
            let sat = (0..60 * HZ).any(|_| {
                app.update();
                let now = app.world().get::<Mover>(npc).unwrap().loco.position;
                walked += now.delta_f32(was).length();
                was = now;
                using(&app, npc).is_some()
            });
            assert!(walked > 0.3, "{ticks} ticks into {use_id}: it stands where it stood ({walked} m)");
            // The window is over once the push began: it wanders instead.
            assert!(sat || use_id == MOVES[1].0, "{ticks} ticks into {use_id}: never sat again");
        }
    }
}
