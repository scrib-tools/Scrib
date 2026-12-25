//! The player's character: [`Entrance::player`] puts it into the world, at the start of the game, after a death and on a load. It is a
//! fresh body each time, as Unreal's `RestartPlayer` gives one: whatever held the old one (a death, a blow) goes with it.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sf_action::{ActionState, CharacterId, PlayerId, RuleKey};
use sf_camera_bevy::PlayerCamera;
use sf_combat_bevy::CombatData;
use sf_coords::WorldPos;
use sf_death_bevy::DeathCycle;
use sf_interaction_bevy::InteractionSettings;
use sf_level::{Level, Spawn};
use sf_physics_bevy::PhysicsFocus;
use sf_player_bevy::{PlayerSpawn, view_of};
use sf_ui_bevy::UiKeymap;

use crate::fight::{self, Cast, Figure};
use crate::{ActiveLevel, Feel, controls, foes, usable};

/// The spawn the character starts at, and comes back to.
const START: &str = "start"; // content: code (the level format's word for the player's spawn)

/// The player's character.
#[derive(Component)]
pub struct Player;

/// Where the character starts: its feet, and its yaw as the mover has it.
///
/// # Errors
/// The level has no such spawn.
pub(crate) fn start(level: &Level) -> Result<(WorldPos, f32), String> {
    spawn(level, START)
}

/// Where the `n`th player starts, from 1: `start`, `start-2` and so on.
///
/// # Errors
/// The level has no such spawn.
#[cfg(feature = "net")]
pub(crate) fn start_of(level: &Level, n: u8) -> Result<(WorldPos, f32), String> {
    if n == 1 { start(level) } else { spawn(level, &format!("{START}-{n}")) }
}

fn spawn(level: &Level, name: &str) -> Result<(WorldPos, f32), String> {
    let Spawn { at, yaw, .. } = level.spawn(name).ok_or_else(|| format!("level {}: no spawn named `{name}`", level.name))?;
    // Level yaw: degrees, 0 faces -z; the mover's 0 faces +z.
    Ok((WorldPos::from_f64(at.as_dvec3()), yaw.to_radians() + std::f32::consts::PI))
}

/// What it takes to put the player's character into the world.
#[derive(SystemParam)]
pub(crate) struct Entrance<'w, 's> {
    commands: Commands<'w, 's>,
    feel: Res<'w, Feel>,
    controls: Res<'w, UiKeymap>,
    settings: Res<'w, InteractionSettings>,
    cast: Res<'w, Cast>,
    combat: Res<'w, CombatData>,
    focus: ResMut<'w, PhysicsFocus>,
    old: Query<'w, 's, Entity, With<Player>>,
    cameras: Query<'w, 's, &'static mut PlayerCamera>,
}

impl Entrance<'_, '_> {
    /// The player stands at `at` with this much health (`None`: whole), the camera behind them; the body they had is gone.
    pub(crate) fn player(&mut self, (at, yaw): (WorldPos, f32), health: Option<f32>) {
        for body in &self.old {
            self.commands.entity(body).despawn();
        }
        self.focus.0 = Some(at);
        let (params, mover) = self.feel.params();
        let mut state = ActionState::new(RuleKey::of("loco")); // content: code (the framework's base move)
        let armed = fight::arm(&self.cast, &self.combat, CharacterId(1), &mut state, (self.feel.radius, self.feel.height));
        let place = Transform::from_translation(WorldPos::ORIGIN.delta_f32(at)).with_rotation(Quat::from_rotation_y(yaw));
        let body = self
            .commands
            .spawn((
                Player,
                Name::new("player"),
                PlayerSpawn {
                    character: CharacterId(1),
                    player: PlayerId::new(1).expect("one is a player"),
                    state,
                    measures: params,
                    mover,
                    at: (at, yaw),
                    frame: WorldPos::ORIGIN,
                }
                .bundle(),
                usable::user(&self.settings),
                DeathCycle,
                place,
                Visibility::default(),
            ))
            .with_child((Figure, Transform::default(), Visibility::default()))
            .id();
        if let Some((mut combatant, blade)) = armed {
            let pool = &mut combatant.fighter.vitals.health;
            pool.cur = health.map_or(pool.max, |h| h.min(pool.max));
            self.commands.entity(body).insert((combatant, foes::seen(self.feel.height)));
            fight::blade(&mut self.commands, body, blade);
        }
        controls::spawn(&mut self.commands, &self.controls.0, body);
        // A fresh one too: it cuts to the new place.
        let mut camera = view_of(body, sf_camera::Look::new(yaw, 0.0));
        camera.params.orbit.distance.normal = self.feel.distance;
        if let Ok(mut old) = self.cameras.single_mut() {
            *old = camera;
        } else {
            self.commands.spawn((camera, place));
        }
    }
}

/// The player at the level's start, whole.
pub(crate) fn enter(level: Res<ActiveLevel>, mut entrance: Entrance) {
    if let Ok(start) = start(&level.0) {
        entrance.player(start, None);
    }
}
