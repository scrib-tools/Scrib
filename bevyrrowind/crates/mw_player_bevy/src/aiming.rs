//! Whether the player aims a shot, and how far it is drawn (superfargoth combat-delivery.md "Ranged sheet", "Aim"): what the
//! camera, the body's facing, the shot's aim ([`crate::shot_aim`]) and the reticle ([`crate::hud`]) go by, decided once a frame.
//!
//! - **Drawing**: a draw move runs, or the loose it let go into, so the camera does not swing between two quick shots. Without a
//!   lock the body faces the view and the camera goes over the shoulder; with one both stay the lock's.
//! - **Aiming**: Guard held with a launcher out, drawing or not. The view decides, over a held lock, which stays and is back
//!   once Guard is let go; a shot let loose while aiming keeps its aim until it has left.
//! - Dead, sheathed, another weapon or `mw.combat.ranged.enabled` off: neither.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use mw_combat::sf_tunables::Def;
use sf_action::{ActionClass, ClockTime};
use sf_action_bevy::{ActionCharacter, LockAim, PlayerInput};
use sf_camera::{AimParams, AimStage};
use sf_camera_bevy::{AIM_TUNABLES, PlayerCamera};
use sf_character::Readiness;
use sf_combat::HitSource;
use sf_combat_bevy::Combatant;
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesAppExt};

use crate::PlayerBody;
use crate::combat::{ArmedClass, CombatTuning, PlayerCombat, Stance, Wielded, face_view};

/// What the followed player body does with its launcher this frame.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerAim {
    pub stage: AimStage,
    /// The draw's share, 0 (not drawn) to 1 (full). A launcher that is loaded again after each shot
    /// (`sf_combat::DrawDef::reload`): how far that is, 1 ready.
    pub drawn: f32,
    /// It is being loaded again.
    pub reloading: bool,
    /// A lock has the shot, the body and the camera ([`AimStage::Draw`] only).
    pub locked: bool,
}

impl PlayerAim {
    /// What the camera and the body do: nothing of their own while the lock has them.
    #[must_use]
    pub fn by_view(&self) -> AimStage {
        if self.locked { AimStage::Off } else { self.stage }
    }

    /// The reticle's share, while there is one: a shot is aimed or drawn, or the launcher is being loaded again.
    #[must_use]
    pub fn reticle(&self) -> Option<f32> {
        (self.stage != AimStage::Off || self.reloading).then_some(self.drawn)
    }
}

pub(crate) fn add(app: &mut App) {
    app.init_resource::<PlayerAim>()
        .register_tunables(AIM_TUNABLES)
        .add_systems(Update, tune)
        .add_systems(RunFixedMainLoop, decide.in_set(sf_action_bevy::ActionSystems::Gather).before(face_view));
}

/// The store's `camera.aim.*` onto every player camera (one spawned later too).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn tune(tunables: Option<Res<Tunables>>, mut cameras: Query<&mut PlayerCamera>) {
    let read = |d: &Def<f32>| tunables.as_ref().and_then(|t| t.id_of(d).ok().map(|id| t.read(id))).unwrap_or(d.default_value());
    let aim = AimParams::from_values(read);
    for mut cam in &mut cameras {
        if cam.params.aim != aim {
            cam.params.aim = aim;
        }
    }
}

/// A weapon that shoots is out or coming out.
pub(crate) fn launcher_out<'a>(combat: Option<&'a PlayerCombat>, wielded: &Wielded, stance: &Stance) -> Option<&'a ArmedClass> {
    let out = match stance {
        Stance::Drawn => true,
        Stance::Changing(change) => change.to == Readiness::Drawn,
        Stance::Sheathed => false,
    };
    combat.filter(|_| out)?.classes.get(wielded.class).filter(|c| c.shoots())
}

type Aimer = (&'static mut PlayerInput, &'static ActionCharacter, &'static Combatant, &'static Wielded, &'static Stance, Option<&'static LockAim>);

/// [`PlayerAim`], then the camera's stage and the command's `aim_view` by it.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn decide(
    tuning: Option<Res<CombatTuning>>,
    combat: Option<Res<PlayerCombat>>,
    mut cameras: Query<&mut PlayerCamera>,
    mut bodies: Query<Aimer, With<PlayerBody>>,
    mut aim: ResMut<PlayerAim>,
) {
    let mut next = PlayerAim::default();
    for mut cam in &mut cameras {
        let mut own = PlayerAim::default();
        if let Ok((mut input, character, combatant, wielded, stance, lock)) = bodies.get_mut(cam.follow) {
            let on = tuning.as_ref().is_some_and(|t| t.ranged) && !combatant.fighter.dead();
            if let Some(class) = launcher_out(combat.as_deref(), wielded, stance).filter(|_| on) {
                let mov = class.sheet.moves.moves.get(&character.state.mov);
                let draw = mov.and_then(|m| m.draw);
                let shot = mov.and_then(|m| m.hits.iter().find(|h| h.source == HitSource::Shot));
                let leaving = shot.is_some_and(|h| character.state.clock.elapsed < h.start);
                if input.sampler.holds(ActionClass::Guard) || (leaving && aim.stage == AimStage::Aim) {
                    own.stage = AimStage::Aim;
                } else if draw.is_some() || shot.is_some() {
                    own.stage = AimStage::Draw;
                    own.locked = lock.is_some_and(|l| l.0.is_some());
                }
                let held = combatant.fight.draw.filter(|(m, _)| *m == character.state.mov);
                let loading = combatant.fight.reload(class.sheet.key);
                own.reloading = loading.is_some();
                own.drawn = match loading {
                    Some(r) => r.share(),
                    None if class.sheet.moves.moves.values().any(|m| m.draw.is_some_and(|d| d.reload > ClockTime::ZERO)) => 1.0,
                    None => draw.zip(held).map_or(0.0, |(d, (_, held))| d.share(held)),
                };
            }
            input.sampler.set_aim_view(own.by_view() != AimStage::Off);
            next = own;
        }
        if cam.aim != own.by_view() {
            cam.aim = own.by_view();
        }
    }
    aim.set_if_neq(next);
}
