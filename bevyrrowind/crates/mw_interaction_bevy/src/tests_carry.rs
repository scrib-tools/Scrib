//! IN-CARRY-KEYS headless tests (`carry.rs` module docs): a loose item prompts Take and Carry, the
//! Carry verb grabs into the body's hands instead of activating (Q; E on an owned item, whose Take
//! is held on Q), and with a real grab the focus hides and interact puts the object down. Attack
//! throws and guard puts down: `mw_walkers_bevy` `physics_carry_tests.rs`.

use std::time::Duration;

use bevy_app::{App, FixedUpdate, Last, Update};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use mw_game_core::player::{PlayerBody, PlayerMode};
use sf_player_bevy::{ButtonEdges, InteractButtons};
use mw_player_bevy::{Focus, FocusHit, FocusTarget, PromptExtras};
use sf_coords::WorldTransform;
use sf_interaction::{Button, ChangeOwner, GestureInput, TagId};
use sf_interaction_bevy::{ActivateCommand, ChangeOwners, ChangeOwnership};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, HolderLimits, Layer, ShapeRef};
use sf_physics_bevy::{CarryFeedback, CarryInput, CarryOutcome, Holder, Physics, PhysicsBody, PhysicsPlugin};
use sf_script_bevy::sf_script::Handle;
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{ActiveWorldspace, from_grid};

use crate::carry::{class_second, hide_focus, put_down};
use sf_player_bevy::InteractLatch;
use crate::tests::{app, tick};

/// A def-less loose item.
const BOTTLE: PlacementId = PlacementId(70);

#[derive(Resource, Default)]
struct Seen {
    commands: Vec<ActivateCommand>,
    carry: Vec<CarryInput>,
}

fn gather(mut seen: ResMut<Seen>, mut commands: MessageReader<ActivateCommand>, mut carry: MessageReader<CarryInput>) {
    seen.commands.extend(commands.read().cloned());
    seen.carry.extend(carry.read().copied());
}

const TAP: ButtonEdges = ButtonEdges { down: false, pressed: true, released: true };
const PRESS: ButtonEdges = ButtonEdges { down: true, pressed: true, released: false };

fn frame(app: &mut App, buttons: InteractButtons) {
    *app.world_mut().resource_mut::<InteractButtons>() = buttons;
    app.update();
    tick(app, 1);
}

/// The interaction app with a player body (no holder: its grabs are only messages here), aimed at
/// the bottle's `activatable` prompt ("Take").
fn item_app() -> (App, Entity) {
    let mut app = app();
    app.init_resource::<Seen>().add_systems(FixedUpdate, gather.after(crate::input::commands));
    let body = app.world_mut().spawn(PlayerBody).id();
    app.insert_resource(PlayerMode { on: true, paused: false, body: Some(body), last_ground: None });
    let mut focus = app.world_mut().resource_mut::<Focus>();
    focus.hit = Some(FocusHit { handle: Handle(BOTTLE.0), distance: 1.0 });
    focus.target = Some(FocusTarget {
        handle: Handle(BOTTLE.0),
        record: "misc_com_bottle_01".into(),
        name: "Bottle".into(),
        verb: Some("Take".into()),
        distance: 1.0,
        extras: PromptExtras::default(),
    });
    frame(&mut app, InteractButtons::default());
    frame(&mut app, InteractButtons::default());
    (app, body)
}

fn shown(app: &App) -> (String, String, bool) {
    let t = app.world().resource::<Focus>().target.clone().expect("a prompt");
    (t.verb.unwrap_or_default().to_lowercase(), t.extras.secondary.unwrap_or_default().to_lowercase(), t.extras.commit)
}

/// The activations and the grabs (by holder; `None` for another carry input) since the last call.
fn drained(app: &mut App) -> (usize, Vec<Option<Entity>>) {
    let mut seen = app.world_mut().resource_mut::<Seen>();
    let grabs = std::mem::take(&mut seen.carry).into_iter().map(|c| if let CarryInput::Grab(e) = c { Some(e) } else { None }).collect();
    (std::mem::take(&mut seen.commands).len(), grabs)
}

#[test]
fn only_loose_items_get_carry() {
    let carry = Some(TagId::of("carry"));
    assert_eq!(class_second(Some(TagId::of("take"))), carry);
    assert_eq!(class_second(Some(TagId::of("read"))), carry, "a book");
    for other in ["open", "talk", "use"] {
        assert_eq!(class_second(Some(TagId::of(other))), None, "{other}");
    }
    assert_eq!(class_second(None), None);
}

#[test]
fn a_loose_item_prompts_take_and_carry_and_q_grabs_instead_of_taking() {
    let (mut app, body) = item_app();
    assert_eq!(shown(&app), ("take".into(), "carry".into(), false));
    drained(&mut app);
    frame(&mut app, InteractButtons { secondary: PRESS, ..InteractButtons::default() });
    assert_eq!(drained(&mut app), (0, vec![Some(body)]), "Q grabs, no activation");
    frame(&mut app, InteractButtons { use_btn: TAP, ..InteractButtons::default() });
    assert_eq!(drained(&mut app), (1, vec![]), "E still takes");
}

#[test]
fn an_owned_item_carries_on_e_and_holds_take_on_q() {
    let (mut app, body) = item_app();
    let ownership = ChangeOwnership { owner: Some(ChangeOwner::Group(TagId::of("census"))), home: None };
    app.world_mut().resource_mut::<ChangeOwners>().insert(BOTTLE, ownership);
    frame(&mut app, InteractButtons::default());
    app.update();
    assert_eq!(shown(&app), ("carry".into(), "take".into(), true), "moving is not theft; taking is held");
    drained(&mut app);
    frame(&mut app, InteractButtons { use_btn: TAP, ..InteractButtons::default() });
    assert_eq!(drained(&mut app), (0, vec![Some(body)]));
}

#[derive(Resource, Default)]
struct Outcomes(Vec<CarryOutcome>);

fn outcomes(mut seen: ResMut<Outcomes>, mut feedback: MessageReader<CarryFeedback>) {
    seen.0.extend(feedback.read().map(|f| f.outcome));
}

fn holds(app: &App, body: Entity) -> bool {
    app.world().get::<Holder>(body).is_some_and(|h| h.carrier.held().is_some())
}

#[test]
fn while_carrying_the_focus_hides_and_interact_puts_down() {
    let ws = WorldspaceId::new("carry");
    let mut app = App::new();
    app.add_plugins((TimePlugin, PhysicsPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .init_resource::<Focus>()
        .init_resource::<InteractLatch>()
        .init_resource::<Outcomes>()
        .add_systems(Update, hide_focus)
        .add_systems(FixedUpdate, put_down)
        .add_systems(Last, outcomes);
    let body = app.world_mut().spawn((PlayerBody, Holder::new(HolderLimits::default()), CellCoord::default(), Transform::from_xyz(0.0, 1.6, 0.0))).id();
    app.insert_resource(PlayerMode { on: true, paused: false, body: Some(body), last_ground: None });
    let at = WorldTransform { pos: from_grid(&CellCoord::default(), &Transform::from_xyz(0.0, 1.6, -1.0)), ..WorldTransform::IDENTITY };
    let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: false }, at, ShapeRef::Box(Vec3::splat(0.1)), Layer::DEBRIS);
    desc.mass = Some(2.0);
    let id = app.world_mut().resource_mut::<Physics>().insert(&ws, &desc);
    app.world_mut().spawn((PhysicsBody { worldspace: ws, id }, CellCoord::default(), Transform::default()));
    for _ in 0..3 {
        app.update();
    }
    // The Carry verb's grab (the command side is the test above).
    app.world_mut().write_message(CarryInput::Grab(body));
    app.update();
    assert!(holds(&app, body), "{:?}", app.world().resource::<Outcomes>().0);
    app.world_mut().resource_mut::<Focus>().hit = Some(FocusHit { handle: Handle(BOTTLE.0), distance: 1.0 });
    app.update();
    let focus = app.world().resource::<Focus>();
    assert!(focus.carrying && focus.hit.is_none() && focus.target.is_none(), "carrying hides the focus: {focus:?}");
    let press = Button { down: true, pressed: true, released: false };
    app.world_mut().resource_mut::<InteractLatch>().0 = GestureInput { use_btn: press, ..GestureInput::default() };
    app.update();
    assert!(!holds(&app, body), "interact put it down");
    assert!(app.world().resource::<Outcomes>().0.contains(&CarryOutcome::Dropped));
    assert!(!app.world().resource::<InteractLatch>().0.use_btn.pressed, "the press went to the carry, not the shell");
    app.update();
    assert!(!app.world().resource::<Focus>().carrying);
}

/// BG-525: the bottle under the third-person camera's crosshair is beside the ray from the body's eyes; Carry takes
/// it all the same, because it grabs the prompt's target.
#[test]
fn carry_takes_the_target_the_bodys_own_ray_misses() {
    let ws = WorldspaceId::new("carry");
    let mut app = App::new();
    app.add_plugins((TimePlugin, PhysicsPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .init_resource::<Focus>()
        .init_resource::<sf_physics_bevy::PhysicsStreaming>()
        .init_resource::<Outcomes>()
        .add_systems(Last, outcomes);
    let holder = app.world_mut().spawn((PlayerBody, Holder::new(HolderLimits::default()), CellCoord::default(), Transform::from_xyz(0.0, 1.6, 0.0))).id();
    app.insert_resource(PlayerMode { on: true, paused: false, body: Some(holder), last_ground: None });
    let at = WorldTransform { pos: from_grid(&CellCoord::default(), &Transform::from_xyz(0.4, 1.6, -1.0)), ..WorldTransform::IDENTITY };
    let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: false }, at, ShapeRef::Box(Vec3::splat(0.05)), Layer::DEBRIS);
    desc.mass = Some(0.5);
    let bottle = app.world_mut().resource_mut::<Physics>().insert(&ws, &desc);
    app.world_mut().resource_mut::<sf_physics_bevy::PhysicsStreaming>().insert_placed(&ws, BOTTLE, bottle);
    for _ in 0..3 {
        app.update();
    }
    app.world_mut().write_message(CarryInput::Grab(holder));
    app.update();
    assert!(!holds(&app, holder), "the body's own ray passes it by");
    let press = |mode: Res<PlayerMode>, aimed: crate::carry::Aimed, mut out: MessageWriter<CarryInput>| {
        assert!(crate::carry::grab(Some(TagId::of("carry")), BOTTLE, Some(&mode), &aimed, &mut out));
    };
    app.world_mut().run_system_cached(press).expect("runs");
    app.update();
    assert!(holds(&app, holder), "{:?}", app.world().resource::<Outcomes>().0);
}
