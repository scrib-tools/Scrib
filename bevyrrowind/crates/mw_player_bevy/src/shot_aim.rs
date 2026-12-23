//! Where the player's shots are aimed (superfargoth combat-delivery.md "Ranged sheet", "Aim"): the input shell of
//! `Command::aim`, filled at frame rate with what the drawn picture shows.
//!
//! - **When**: a weapon that shoots (`combat::ArmedClass::shoots`) is out or coming out; else there is no aim.
//! - **Locked**: the locked target's lock point (`sf_action_bevy::LockAim`), wherever the camera looks. It is not led. Not while
//!   the player aims ([`crate::aiming`]): then the screen's middle decides.
//! - **Else** the point the middle of the screen covers ([`sf_combat::shot::aim_point`]), first person and third alike: a ray from
//!   the drawn eye, which starts as deep as the shooter is, so nothing between the camera and the body is ever aimed at. It
//!   meets the ground probe `G` and everyone but the shooter: fighters by their hurt shape, walkers by their capsule, as a
//!   flight does. The dead and other worldspaces are not there.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use mw_combat::ranged::HEIGHT_FRAC;
use mw_walkers_bevy::physics::Dead;
use mw_walkers_bevy::walkers::ActorSpace;
use sf_action_bevy::{ActionBody, LockAim, PlayerInput};
use sf_camera::AimStage;
use sf_camera_bevy::PlayerCamera;
use sf_combat::HurtShape;
use sf_combat::shot::{AimBody, TRACE_MAX, aim_point};
use sf_combat_bevy::Combatant;
use sf_console_bevy::sf_tunables_bevy::TunablesAppExt;
use sf_controller::{GroundProbe, ProbeQuery};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_world_bevy::ActiveWorldspace;

use crate::PlayerBody;
use crate::aiming::{PlayerAim, launcher_out};
use crate::combat::{PlayerCombat, Stance, Wielded, face_view};

/// The live values of `combat.delivery.aim.trace_max_m` and `mw.combat.ranged.height_frac`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ShotAimSettings {
    pub trace_max_m: f32,
    /// Where a shot leaves its shooter, share of its height ([`Self::muzzle`]).
    pub height_frac: f32,
}

impl Default for ShotAimSettings {
    fn default() -> Self {
        Self { trace_max_m: TRACE_MAX.default_value(), height_frac: HEIGHT_FRAC.default_value() }
    }
}

impl ShotAimSettings {
    /// Where a shot leaves `body`: on its axis, so no wall is ever between the two.
    #[must_use]
    pub fn muzzle(&self, body: &ActionBody) -> WorldPos {
        body.loco.position.offset(Vec3::Y * self.muzzle_m(body))
    }

    /// How far over `body`'s feet that is, m.
    #[must_use]
    pub fn muzzle_m(&self, body: &ActionBody) -> f32 {
        body.params.height * self.height_frac
    }
}

/// The aim is in this app.
#[derive(Resource)]
struct Added;

/// Adds the aim over the ground probe `G`, once: `combat::add` calls it with the game's, a run over another one before that.
pub fn add<G: GroundProbe + Resource>(app: &mut App) {
    if app.world().contains_resource::<Added>() {
        return;
    }
    crate::aiming::add(app);
    app.insert_resource(Added)
        .init_resource::<ShotAimSettings>()
        .add_systems(RunFixedMainLoop, aim_shots::<G>.in_set(sf_action_bevy::ActionSystems::Gather).after(face_view));
    let _ = app.add_tunable(&TRACE_MAX).bind_resource(|s: &mut ShotAimSettings, v| s.trace_max_m = v);
    let _ = app.add_tunable(&HEIGHT_FRAC).bind_resource(|s: &mut ShotAimSettings, v| s.height_frac = v);
}

/// What [`aim_shots`] reads of a shooter.
type Shooter = (&'static mut PlayerInput, &'static ActionBody, &'static Wielded, &'static Stance, Option<&'static LockAim>);

/// The aim of every followed player body (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments)] // system parameters
fn aim_shots<G: GroundProbe + Resource>(
    settings: Res<ShotAimSettings>,
    (combat, aiming): (Option<Res<PlayerCombat>>, Res<PlayerAim>),
    ground: Option<Res<G>>,
    active: Option<Res<ActiveWorldspace>>,
    cameras: Query<&PlayerCamera>,
    mut shooters: Query<Shooter, With<PlayerBody>>,
    fighters: Query<(Entity, &ActionBody, Option<&Combatant>, Option<&ActorSpace>), Without<Dead>>,
    walkers: Query<(&Mover, Option<&ActorSpace>), (Without<ActionBody>, Without<Dead>)>,
) {
    for cam in &cameras {
        let Ok((mut input, body, wielded, stance, lock)) = shooters.get_mut(cam.follow) else { continue };
        let aim = if launcher_out(combat.as_deref(), wielded, stance).is_none() {
            None
        } else if let Some(to) = lock.and_then(|l| l.0).filter(|_| aiming.stage != AimStage::Aim) {
            Some(body.loco.position.offset(to))
        } else {
            cam.pose().map(|pose| {
                let active = active.as_ref().and_then(|a| a.0.as_ref());
                let here = |space: Option<&ActorSpace>| space.is_none_or(|s| active.is_none_or(|a| s.0 == *a));
                let fighters = fighters
                    .iter()
                    .filter(|(e, _, fighter, space)| *e != cam.follow && here(*space) && !fighter.is_some_and(|f| f.fighter.dead()))
                    .map(|(_, b, fighter, _)| AimBody {
                        feet: b.loco.position,
                        yaw: b.loco.motion.yaw,
                        hurt: fighter.map_or_else(|| HurtShape::from_capsule(b.params.radius, b.params.height), |f| f.fighter.hurt),
                    });
                let walkers = walkers.iter().filter(|(_, space)| here(*space)).map(|(m, _)| AimBody {
                    feet: m.loco.position,
                    yaw: m.loco.motion.yaw,
                    hurt: HurtShape::from_capsule(m.params.radius, m.params.height),
                });
                let world = |from, dir, max| ground.as_ref()?.probe_one(ProbeQuery::ray(from, dir, max)).map(|h| h.distance);
                aim_point(pose.eye, pose.rotation * Vec3::NEG_Z, settings.muzzle(body), settings.trace_max_m, world, fighters.chain(walkers))
            })
        };
        input.sampler.set_aim(aim);
    }
}
