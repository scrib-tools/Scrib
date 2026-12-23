//! Local players' input: `bevy_enhanced_input` actions → [`InputSampler`] at frame rate → one
//! [`sf_action::Command`] per player and fixed tick. Bindings are the host's (keybind settings);
//! this module defines the actions and the context only.

use bevy_app::{App, Plugin, RunFixedMainLoop};
use bevy_ecs::prelude::*;
use bevy_ecs::relationship::RelationshipTarget;
use bevy_enhanced_input::prelude::*;
use bevy_math::Vec2;
use sf_action::{ActionClass, InputSampler, PlayerId, TapHold};

use crate::{ActionCharacter, ActionSystems, ActionTick};

/// The `bevy_enhanced_input` context of a local player's character (one per local player).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct PlayerControls;

/// A local player's character: its id on commands and the frame-rate half of sampling. The
/// camera (D1) calls `sampler.set_view` each frame.
#[derive(Component, Clone, Debug)]
pub struct PlayerInput {
    pub player: PlayerId,
    pub sampler: InputSampler,
    /// The sampler's shared Dodge/Sprint button (`TapHold::DODGE_SPRINT`: tap = roll on release, hold
    /// = sprint, from the press when already moving; mid-move, while the move buffers Dodge, roll on
    /// press), fed by [`PlayerAction::DodgeSprint`].
    pub dodge_sprint: usize,
    /// [`PlayerAction::Walk`] is down: a sampled stick stays under the run threshold.
    pub walk: bool,
}

impl PlayerInput {
    pub fn new(player: PlayerId) -> Self {
        let mut sampler = InputSampler::new();
        let dodge_sprint = sampler.bind(TapHold::DODGE_SPRINT);
        Self { player, sampler, dodge_sprint, walk: false }
    }
}

/// Something else than the devices feeds this player's sampler (a test player, a replay): the devices' stick and buttons are
/// not gathered while it is there. Whoever inserts it removes it.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct InputTaken;

/// Tags each spawned action entity with what it feeds, so one query reads them all.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerAction {
    /// The move stick (WASD or the left stick), `Vec2`, length up to 1.
    Stick,
    /// A button class (never [`ActionClass::Move`]: that is the stick).
    Button(ActionClass),
    /// One button for Dodge and Sprint ([`PlayerInput::dodge_sprint`]): tap rolls on release, hold
    /// sprints. A host binds either this or the separate Dodge and Sprint buttons.
    DodgeSprint,
    /// Walk while held (keys have no half-way): the stick is capped just under
    /// [`sf_action::CharacterParams::run_threshold`], so it is the same walk a light analog stick asks for.
    /// Sprint and sneak keep their own gait.
    Walk,
}

macro_rules! player_actions {
    ($($ty:ident => $class:ident;)*) => {
        $(
            #[derive(InputAction)]
            #[action_output(bool)]
            pub struct $ty;
        )*

        fn insert_button(entity: &mut EntityCommands<'_>, class: ActionClass) {
            match class {
                $(ActionClass::$class => { entity.insert(Action::<$ty>::new()); })*
                ActionClass::Move => {}
            }
        }
    };
}

player_actions! {
    PlayerLight => Light;
    PlayerHeavy => Heavy;
    PlayerOffhand => Offhand;
    PlayerDodge => Dodge;
    PlayerJump => Jump;
    PlayerUp => Up;
    PlayerDown => Down;
    PlayerGuard => Guard;
    PlayerInteract => Interact;
    PlayerItem => Item;
    PlayerSprint => Sprint;
    PlayerSneak => Sneak;
    PlayerCast => Cast;
}

/// The shared Dodge/Sprint button.
#[derive(InputAction)]
#[action_output(bool)]
pub struct PlayerDodgeSprint;

/// The walk button.
#[derive(InputAction)]
#[action_output(bool)]
pub struct PlayerWalk;

/// The move stick action.
#[derive(InputAction)]
#[action_output(Vec2)]
pub struct PlayerMove;

/// Spawns the player's action entities on `context` (an entity with [`PlayerControls`]),
/// unbound. Returns them with their tags so the host can attach bindings.
pub fn spawn_player_actions(commands: &mut Commands, context: Entity) -> Vec<(PlayerAction, Entity)> {
    let mut out = Vec::with_capacity(ActionClass::ALL.len());
    let stick = commands.spawn((ActionOf::<PlayerControls>::new(context), PlayerAction::Stick, Action::<PlayerMove>::new())).id();
    out.push((PlayerAction::Stick, stick));
    for class in ActionClass::ALL {
        if class == ActionClass::Move {
            continue;
        }
        let mut entity = commands.spawn((ActionOf::<PlayerControls>::new(context), PlayerAction::Button(class)));
        insert_button(&mut entity, class);
        out.push((PlayerAction::Button(class), entity.id()));
    }
    let shared = commands.spawn((ActionOf::<PlayerControls>::new(context), PlayerAction::DodgeSprint, Action::<PlayerDodgeSprint>::new())).id();
    out.push((PlayerAction::DodgeSprint, shared));
    let walk = commands.spawn((ActionOf::<PlayerControls>::new(context), PlayerAction::Walk, Action::<PlayerWalk>::new())).id();
    out.push((PlayerAction::Walk, walk));
    out
}

/// Registers the [`PlayerControls`] context and gathers its actions every frame. Needs
/// `EnhancedInputPlugin` and [`crate::SfActionPlugin`].
pub struct ActionInputPlugin;

impl Plugin for ActionInputPlugin {
    fn build(&self, app: &mut App) {
        app.add_input_context::<PlayerControls>().add_systems(RunFixedMainLoop, gather.in_set(ActionSystems::Gather));
    }
}

type Gathered = (&'static mut PlayerInput, &'static Actions<PlayerControls>, &'static ContextActivity<PlayerControls>);

/// Frame rate: action state into the sampler (edges are kept until the next tick samples them). While the context is off,
/// its buttons are lost, not let go ([`InputSampler::lose`]).
fn gather(
    mut players: Query<Gathered, Without<InputTaken>>,
    actions: Query<(&PlayerAction, &TriggerState, &ActionValue)>,
) {
    for (mut input, list, active) in &mut players {
        for entity in list.iter() {
            let Ok((tag, state, value)) = actions.get(entity) else { continue };
            match *tag {
                PlayerAction::Stick => input.sampler.set_stick(value.as_axis2d()),
                PlayerAction::Button(class) if !**active => input.sampler.lose(class),
                PlayerAction::Button(class) if *state == TriggerState::Fired => input.sampler.press(class),
                PlayerAction::Button(class) => input.sampler.release(class),
                PlayerAction::Walk => input.walk = *state == TriggerState::Fired,
                PlayerAction::DodgeSprint if *state == TriggerState::Fired => {
                    let b = input.dodge_sprint;
                    input.sampler.press_shared(b);
                }
                PlayerAction::DodgeSprint => {
                    let b = input.dodge_sprint;
                    input.sampler.release_shared(b);
                }
            }
        }
    }
}

/// The walk button's stick length as a share of the run threshold: under it whatever the rounding, and the
/// full walk speed for the eye.
const WALK_SHARE: f32 = 0.999; // tunables: const (rounding guard)

/// Fixed tick: advances the tick and samples every local player's command for it.
pub(crate) fn sample(mut tick: ResMut<ActionTick>, mut players: Query<(&mut PlayerInput, &mut ActionCharacter)>) {
    tick.0 = tick.0.next();
    for (mut input, mut character) in &mut players {
        let player = input.player;
        // The last step's buffer: mid-move, the shared Dodge/Sprint button rolls on press.
        input.sampler.set_buffering(character.output.buffering);
        // Sneaking, the press waits: a tap must roll from the crouch, not stand the body up first.
        let early = character.output.steers && character.state.mode.mode != sf_action::Mode::Sneak;
        input.sampler.set_free(early, character.params.deadzone);
        let mut command = input.sampler.sample(tick.0, Some(player));
        if input.walk {
            command.stick = command.stick.clamp_length_max(character.params.run_threshold * WALK_SHARE);
        }
        character.command = command;
    }
}

#[cfg(test)]
mod sneak_tests {
    use super::*;

    /// The walk button on a full stick (keys): just under the run threshold, so the full walk; off, untouched.
    #[test]
    fn the_walk_button_caps_the_stick_under_the_run_threshold() {
        let params = sf_action::CharacterParams::default();
        for walk in [false, true] {
            let mut world = World::new();
            world.init_resource::<ActionTick>();
            let mut input = PlayerInput::new(PlayerId::new(1).expect("a player"));
            input.sampler.set_stick(Vec2::Y);
            input.walk = walk;
            let state = sf_action::ActionState::new(sf_action::RuleKey::of("loco"));
            let e = world.spawn((input, ActionCharacter::new(sf_action::CharacterId(1), state, params))).id();
            let id = world.register_system(sample);
            world.run_system(id).unwrap();
            let stick = world.get::<ActionCharacter>(e).unwrap().command.stick.length();
            if walk {
                assert!(stick < params.run_threshold && stick > 0.99 * params.run_threshold, "{stick}");
            } else {
                assert!((stick - 1.0).abs() < 1e-6, "{stick}");
            }
        }
    }

    /// On the move a press sprints at once; sneaking it waits, and a quick release is still the dodge.
    #[test]
    fn a_press_while_sneaking_waits_for_the_tap() {
        for (mode, at_once) in [(sf_action::Mode::Normal, true), (sf_action::Mode::Sneak, false)] {
            let mut world = World::new();
            world.init_resource::<ActionTick>();
            let mut input = PlayerInput::new(PlayerId::new(1).expect("a player"));
            input.sampler.set_stick(Vec2::Y);
            let button = input.dodge_sprint;
            input.sampler.press_shared(button);
            let mut c = ActionCharacter::new(sf_action::CharacterId(1), sf_action::ActionState::new(sf_action::RuleKey::of("loco")), sf_action::CharacterParams::default());
            c.output.steers = true;
            c.state.mode.mode = mode;
            let e = world.spawn((input, c)).id();
            let id = world.register_system(sample);
            world.run_system(id).unwrap();
            assert_eq!(world.get::<ActionCharacter>(e).unwrap().command.held(ActionClass::Sprint), at_once, "{mode:?}");
            world.get_mut::<PlayerInput>(e).unwrap().sampler.release_shared(button);
            world.run_system(id).unwrap();
            assert!(world.get::<ActionCharacter>(e).unwrap().command.buttons.pressed.contains(ActionClass::Dodge), "{mode:?}");
        }
    }
}
