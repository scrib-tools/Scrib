//! The gait lab (scene `level-gait-lab`; `docs/specs/test-levels.md` "Gait lab", check ANIM-20): flat ground and the player
//! in third person, to judge the walk, jog and sprint. Its kit (`levels/gait-lab.kit.ron`) switches the clips on their
//! tunable; the one action here is `pace`: what moving does, so each gait can be watched without holding a button. It edits
//! the tick's command ([`apply_pace`]): the same gaits the stick and the sprint button give.

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use sf_action::ActionClass;
use sf_action_bevy::{ActionCharacter, ActionSystems};
use sf_level::Level;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;

/// The level's name: the lab's action runs in it.
pub const LEVEL: &str = "gait-lab";
/// The walk pace's stick, share of the run threshold (a full walk).
// tunables: const (fixture of a test level)
const WALK_STICK: f32 = 0.99;

/// What moving does in the lab.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pace {
    Walk,
    #[default]
    Jog,
    Sprint,
}

impl Pace {
    /// The kit's options, in order.
    pub const ALL: [Self; 3] = [Self::Walk, Self::Jog, Self::Sprint];
}

/// Adds the pace to the gait lab; nothing in another level.
pub fn add(app: &mut App, level: &Level) {
    if level.name != LEVEL {
        return;
    }
    app.init_resource::<Pace>().add_systems(FixedUpdate, apply_pace.in_set(ActionSystems::Command));
    app.kit_action("pace", |world, value| {
        if let Some(KitValue::Index(i)) = value {
            world.insert_resource(Pace::ALL[i % Pace::ALL.len()]);
        }
        String::new()
    })
    .kit_value("pace", |world| {
        let pace = world.get_resource::<Pace>()?;
        Pace::ALL.iter().position(|p| p == pace).map(KitValue::Index)
    });
}

/// The tick's command at the lab's pace: the stick's direction kept, its length and the sprint button set.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn apply_pace(pace: Res<Pace>, mut players: Query<&mut ActionCharacter, With<PlayerBody>>) {
    for mut character in &mut players {
        let threshold = character.params.run_threshold;
        let command = &mut character.command;
        let Some(dir) = command.stick.try_normalize() else { continue };
        command.stick = dir * if *pace == Pace::Walk { threshold * WALK_STICK } else { 1.0 };
        if *pace == Pace::Sprint {
            command.buttons.held.insert(ActionClass::Sprint);
        } else {
            command.buttons.held.remove(ActionClass::Sprint);
        }
    }
}

#[cfg(test)]
#[path = "gait_lab_tests.rs"]
mod tests;
