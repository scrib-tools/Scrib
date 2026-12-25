//! Pushed bodies catch themselves with steps, or fall (feature `controller`; stumble.md): the host of
//! [`sf_controller::balance`] for [`Mover`]s.
//!
//! A game asks [`Footing`] of a push ([`Footings::ask`]) and sends a [`Shove`] for one the body can take. While it steps,
//! the mover goes at the speed of the body's weight, facing as before; what its driver wants is put aside for the tick and
//! given back after it. A body that runs out of steps is a [`LostBalance`]: what a fall is stays the game's.
//! Off ([`balance::ENABLED`]): nothing moves, a stumble under way ends.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::{Vec2, Vec3};
use sf_controller::LocomotionIntent;
use sf_controller::balance::{self, Balance, BalanceParams, Footing};
use sf_controller_bevy::{ControllerSystems, Dormant, MoveIntent, Mover, MoverMode};
use sf_tunables_bevy::{Tunables, TunablesAppExt};

/// Pushes a mover's body, N·s, world. Only the level part moves it.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Shove {
    pub entity: Entity,
    pub push: Vec3,
}

/// A stumbling body can't catch itself any more.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct LostBalance {
    pub entity: Entity,
    /// The way it goes and how hard, N·s: what a fall starts with.
    pub push: Vec3,
}

/// A body catching itself. Taken off once it stands.
#[derive(Component, Clone, Debug, Default)]
pub struct Stumbling {
    balance: Balance,
    /// The driver's own intent, while this tick's is the stumble's.
    own: Option<LocomotionIntent>,
}

/// The tunables as the rule takes them.
#[derive(SystemParam)]
pub struct Footings<'w> {
    tunables: Option<Res<'w, Tunables>>,
}

impl Footings<'_> {
    /// `None`: switched off.
    #[must_use]
    pub fn params(&self) -> Option<BalanceParams> {
        let t = self.tunables.as_deref()?;
        if !t.read(t.id_of(&balance::ENABLED).ok()?) {
            return None;
        }
        let float = |d: &sf_tunables::Def<f32>| t.id_of(d).map_or(d.default_value(), |id| t.read(id));
        Some(BalanceParams {
            mass: float(&balance::MASS_KG),
            foot: float(&balance::FOOT_M),
            step: float(&balance::STEP_M),
            step_time: float(&balance::STEP_S),
            steps_max: t.id_of(&balance::STEPS_MAX).map_or(balance::STEPS_MAX.default_value(), |id| t.read(id)),
            downhill: float(&balance::DOWNHILL),
            ..BalanceParams::default()
        })
    }

    /// What `push` would do to this body, as it stands or stumbles now. `None`: switched off, or it has no feet on the ground.
    #[must_use]
    pub fn ask(&self, mover: &Mover, now: Option<&Stumbling>, push: Vec3) -> Option<Footing> {
        let params = self.params()?;
        let mut balance = on_feet(mover).then(|| now.map(|s| s.balance).unwrap_or_default())?;
        let push = level(push);
        Some(balance.push(push, mover.params.height, drop_along(mover, push), &params))
    }
}

fn level(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

fn on_feet(m: &Mover) -> bool {
    m.loco.mode == MoverMode::Ground && m.loco.grounded.is_some()
}

/// How much the ground falls per metre along `way` (negative: it rises).
fn drop_along(m: &Mover, way: Vec2) -> f32 {
    let normal = m.loco.grounded.as_ref().map_or(Vec3::Y, |g| g.normal);
    level(normal).dot(way.normalize_or_zero()) / normal.y.max(0.1)
}

pub(crate) fn add(app: &mut App) {
    app.register_tunables(balance::TUNABLES)
        .add_message::<Shove>()
        .add_message::<LostBalance>()
        .add_systems(FixedUpdate, (shoves.run_if(on_message::<Shove>), lead).chain().after(ControllerSystems::Drive).before(ControllerSystems::Step))
        .add_systems(FixedUpdate, give_back.after(ControllerSystems::Step));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn shoves(footings: Footings, mut shoves: MessageReader<Shove>, mut bodies: Query<(&Mover, Option<&mut Stumbling>), Without<Dormant>>, mut lost: MessageWriter<LostBalance>, mut commands: Commands) {
    let Some(params) = footings.params() else {
        shoves.clear();
        return;
    };
    // One that starts now is on the entity only after this system: its further shoves add up here.
    let mut fresh: Vec<(Entity, Stumbling)> = Vec::new();
    for s in shoves.read() {
        let Ok((mover, stumbling)) = bodies.get_mut(s.entity) else { continue };
        if !on_feet(mover) {
            continue;
        }
        let push = level(s.push);
        let mut now = stumbling;
        let balance = if let Some(b) = now.as_mut() {
            &mut b.balance
        } else {
            let at = fresh.iter().position(|f| f.0 == s.entity).unwrap_or_else(|| {
                fresh.push((s.entity, Stumbling::default()));
                fresh.len() - 1
            });
            &mut fresh[at].1.balance
        };
        if balance.push(push, mover.params.height, drop_along(mover, push), &params) == Footing::Falls {
            lost.write(LostBalance { entity: s.entity, push: s.push });
            fresh.retain(|f| f.0 != s.entity);
            commands.entity(s.entity).try_remove::<Stumbling>();
        }
    }
    for (entity, stumbling) in fresh {
        commands.entity(entity).try_insert(stumbling);
    }
}

/// The stumble's speed instead of the driver's, for this tick.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn lead(
    time: Res<bevy_time::Time>,
    footings: Footings,
    mut bodies: Query<(Entity, &mut Mover, &mut MoveIntent, &mut Stumbling, Has<Dormant>)>,
    mut lost: MessageWriter<LostBalance>,
    mut commands: Commands,
) {
    if bodies.is_empty() {
        return;
    }
    let params = footings.params();
    for (entity, mut mover, mut intent, mut stumbling, dormant) in &mut bodies {
        let Some(params) = params.filter(|_| !dormant && on_feet(&mover)) else {
            commands.entity(entity).try_remove::<Stumbling>();
            continue;
        };
        let way = level(mover.loco.motion.velocity);
        let (footing, v) = stumbling.balance.step(time.delta_secs(), mover.params.height, drop_along(&mover, way), &params);
        let v = Vec3::new(v.x, 0.0, v.y);
        match footing {
            Footing::Steps => {
                mover.loco.motion.velocity = v;
                mover.loco.motion.acceleration = Vec3::ZERO;
                stumbling.own = Some(intent.0);
                intent.0 = LocomotionIntent { desired_velocity: v, desired_facing: Some(mover.loco.motion.yaw), gait: intent.0.gait, stop: None };
            }
            Footing::Stands => {
                commands.entity(entity).try_remove::<Stumbling>();
            }
            Footing::Falls => {
                lost.write(LostBalance { entity, push: v * params.mass });
                commands.entity(entity).try_remove::<Stumbling>();
            }
        }
    }
}

fn give_back(mut bodies: Query<(&mut MoveIntent, &mut Stumbling)>) {
    for (mut intent, mut stumbling) in &mut bodies {
        if let Some(own) = stumbling.own.take() {
            intent.0 = own;
        }
    }
}

#[cfg(test)]
#[path = "stumble_tests.rs"]
mod tests;
