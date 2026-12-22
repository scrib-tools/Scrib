//! IN-CARRY-KEYS: while an action-driven character carries, its attack press throws and its guard
//! press puts down, and neither reaches the chooser (`carry_commands`). A real grab: a 2 kg box a
//! metre in front of a camera-style holder on the same entity as the character.

use std::time::Duration;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use sf_action::{ActionClass, ActionState, CharacterId, CharacterParams, RuleKey};
use sf_action_bevy::ActionCharacter;
use sf_coords::WorldTransform;
use sf_physics::{BodyDesc, BodyKind, HolderLimits, Layer, ShapeRef};
use sf_physics_bevy::{CarryFeedback, CarryInput, CarryOutcome, Holder, Physics, PhysicsBody, PhysicsPlugin};
use sf_world::WorldspaceId;
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{ActiveWorldspace, from_grid};

use super::carry_commands;

const EYE: f32 = 1.6;

#[derive(Resource, Default)]
struct Outcomes(Vec<CarryOutcome>);

fn outcomes(mut seen: ResMut<Outcomes>, mut feedback: MessageReader<CarryFeedback>) {
    seen.0.extend(feedback.read().map(|f| f.outcome));
}

/// The rig with the box held: (app, the character's entity).
fn holding() -> (App, Entity) {
    let ws = WorldspaceId::new("carry");
    let mut app = App::new();
    app.add_plugins((TimePlugin, PhysicsPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .init_resource::<Outcomes>()
        .add_systems(FixedUpdate, carry_commands)
        .add_systems(bevy_app::Last, outcomes);
    let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let body = app.world_mut().spawn((Holder::new(HolderLimits::default()), CellCoord::default(), Transform::from_xyz(0.0, EYE, 0.0), character)).id();
    let at = WorldTransform { pos: from_grid(&CellCoord::default(), &Transform::from_xyz(0.0, EYE, -1.0)), ..WorldTransform::IDENTITY };
    let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: false }, at, ShapeRef::Box(Vec3::splat(0.1)), Layer::DEBRIS);
    desc.mass = Some(2.0);
    let id = app.world_mut().resource_mut::<Physics>().insert(&ws, &desc);
    app.world_mut().spawn((PhysicsBody { worldspace: ws, id }, CellCoord::default(), Transform::default()));
    for _ in 0..3 {
        app.update();
    }
    app.world_mut().write_message(CarryInput::Grab(body));
    app.update();
    assert!(matches!(app.world().resource::<Outcomes>().0[..], [CarryOutcome::Grabbed { .. }]), "{:?}", app.world().resource::<Outcomes>().0);
    assert!(holds(&app, body));
    (app, body)
}

fn holds(app: &App, body: Entity) -> bool {
    app.world().get::<Holder>(body).is_some_and(|h| h.carrier.held().is_some())
}

/// Presses `class` in the character's command (no sampler here: it stays until the next press),
/// runs a frame and returns what the command kept of it.
fn press(app: &mut App, body: Entity, class: ActionClass) -> (bool, bool) {
    let mut character = app.world_mut().get_mut::<ActionCharacter>(body).expect("a character");
    character.command.buttons.pressed.insert(class);
    character.command.buttons.held.insert(class);
    character.command.hold_ticks[class as usize] = 1;
    app.update();
    let c = &app.world().get::<ActionCharacter>(body).expect("a character").command;
    (c.pressed(class) || c.held(class), c.hold_ticks[class as usize] > 0)
}

#[test]
fn attack_throws_what_is_carried_and_never_swings() {
    let (mut app, body) = holding();
    assert_eq!(press(&mut app, body, ActionClass::Light), (false, false), "the attack never reaches the chooser");
    assert!(!holds(&app, body), "thrown");
    assert!(app.world().resource::<Outcomes>().0.iter().any(|o| matches!(o, CarryOutcome::Thrown { .. })));
    // Empty hands: the next attack is an attack again.
    assert_eq!(press(&mut app, body, ActionClass::Light), (true, true));
}

#[test]
fn guard_puts_down_and_heavy_does_nothing_while_carrying() {
    let (mut app, body) = holding();
    assert_eq!(press(&mut app, body, ActionClass::Heavy), (false, false), "no heavy swing either");
    assert!(holds(&app, body), "a heavy press keeps it");
    assert_eq!(press(&mut app, body, ActionClass::Guard), (false, false));
    assert!(!holds(&app, body), "put down");
    assert!(app.world().resource::<Outcomes>().0.contains(&CarryOutcome::Dropped));
}

/// IN35 carry gates: a held prop whose class forbids sprint and roll drops those classes from the
/// command (the moves never start) and scales every mode profile's speed; letting go restores them.
#[test]
fn a_carry_class_gates_sprint_roll_and_speed_until_put_down() {
    use sf_interaction_bevy::HeldProp;
    use sf_interaction_bevy::sf_interaction::object_use::CarryGates;

    let (mut app, body) = holding();
    let base = app.world().get::<ActionCharacter>(body).unwrap().params;
    let prop = app.world_mut().spawn_empty().id();
    let gates = CarryGates { speed_mul: 0.6, can_sprint: false, can_roll: false };
    app.world_mut().entity_mut(body).insert(HeldProp { prop, class: None, gates });
    assert_eq!(press(&mut app, body, ActionClass::Sprint), (false, false), "no sprint while carrying");
    assert_eq!(press(&mut app, body, ActionClass::Dodge), (false, false), "no roll while carrying");
    assert_eq!(press(&mut app, body, ActionClass::Jump), (true, true), "other moves still reach the chooser");
    let p = app.world().get::<ActionCharacter>(body).unwrap().params;
    for (gated, was) in [(p.normal, base.normal), (p.sneak, base.sneak), (p.free_run, base.free_run)] {
        assert!((gated.speed_scale - was.speed_scale * 0.6).abs() < 1e-6, "{gated:?} {was:?}");
    }
    // An override of the class changes the behaviour: a class that allows rolls lets the dodge through.
    app.world_mut().get_mut::<HeldProp>(body).unwrap().gates.can_roll = true;
    assert_eq!(press(&mut app, body, ActionClass::Dodge), (true, true));
    // Put down: the speed comes back, the gates go.
    assert_eq!(press(&mut app, body, ActionClass::Guard), (false, false));
    app.update();
    assert!(!holds(&app, body));
    assert_eq!(app.world().get::<ActionCharacter>(body).unwrap().params.normal, base.normal);
    assert_eq!(press(&mut app, body, ActionClass::Sprint), (true, true));
}

/// IN6: a dragged thing slows the player's body by its weight, and with its carry class once that is linked; letting go
/// gives the pace back.
#[test]
fn a_drag_slows_the_body_by_weight_and_class() {
    use sf_interaction_bevy::HeldProp;
    use sf_interaction_bevy::sf_interaction::object_use::CarryGates;

    let (mut app, body) = holding();
    let base = app.world().get::<ActionCharacter>(body).unwrap().params.normal;
    let mass = {
        app.world_mut().write_message(CarryInput::Drop(body));
        app.update();
        let mut h = app.world_mut().get_mut::<Holder>(body).unwrap();
        h.carrier.limits.carry_mass = 0.01;
        app.world_mut().write_message(CarryInput::Grab(body));
        app.update();
        app.update();
        let h = app.world().get::<Holder>(body).unwrap();
        assert!(h.carrier.held().is_some());
        h.speed_scale()
    };
    assert!(mass < 1.0);
    let scale = |app: &App| app.world().get::<ActionCharacter>(body).unwrap().params.normal.speed_scale / base.speed_scale;
    assert!((scale(&app) - mass).abs() < 1e-5, "{} {mass}", scale(&app));
    let prop = app.world_mut().spawn_empty().id();
    let gates = CarryGates { speed_mul: 0.5, can_sprint: false, can_roll: false };
    app.world_mut().entity_mut(body).insert(HeldProp { prop, class: None, gates });
    app.update();
    app.update();
    assert!((scale(&app) - 0.5 * mass).abs() < 1e-5, "{} {mass}", scale(&app));
    app.world_mut().write_message(CarryInput::Drop(body));
    app.update();
    app.update();
    assert_eq!(app.world().get::<ActionCharacter>(body).unwrap().params.normal, base);
}
