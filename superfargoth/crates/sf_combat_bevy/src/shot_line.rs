//! What is between a shooter and its target (combat-delivery.md "Ranged fighters (C8e)", "Line"): the fight brain
//! ([`crate::npc`]) has no world, so [`crate::projectile::SfProjectilePlugin`] looks for it, against the same ground probe and the same
//! bodies its flights run into.
//!
//! - **Who**: every fighter with a [`Launcher`] and a target, every `combat.delivery.ranged.los_every_ticks`, staggered by its id; at
//!   once when it has no line to this target yet. So what steps in is noticed that many ticks late at most.
//! - **The line**: straight from the muzzle to the target's core, as thick as the shot for the world. The arc's sag is left out
//!   (about 0.15 m at 30 m).
//! - **Allies**: every living body but the two, bystanders included ([`ProjectileTargets`]), nearer than
//!   `combat.delivery.ranged.ally_clear_m` to it.
//! - **What it means** is the brain's: no draw starts without a clear line.

use bevy_ecs::prelude::*;
use sf_action::CharacterId;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionTick};
use sf_combat::lead::{ALLY_CLEAR_M, LOS_EVERY_TICKS};
use sf_combat::{HurtShape, projectile::entry};
use sf_controller::{GroundProbe, ProbeQuery};
use sf_coords::WorldPos;

use crate::Combatant;
use crate::npc::NpcEngage;
use crate::npc_shot::Launcher;
use crate::projectile::{FieldsDue, ProjectileTargets, Projectiles};

/// What stands in the way of a shooter's shot at `to`.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShotLine {
    pub to: CharacterId,
    pub world: bool,
    pub ally: bool,
}

impl ShotLine {
    #[must_use]
    pub fn blocked(&self) -> bool {
        self.world || self.ally
    }
}

/// The live tunables; there while somebody looks for lines at all.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ShotLineSettings {
    pub every_ticks: u32,
    pub ally_clear_m: f32,
}

impl Default for ShotLineSettings {
    fn default() -> Self {
        Self { every_ticks: LOS_EVERY_TICKS.default_value(), ally_clear_m: ALLY_CLEAR_M.default_value() }
    }
}

type Shooter = (Entity, &'static ActionCharacter, &'static ActionBody, &'static NpcEngage, &'static Launcher, Option<&'static ShotLine>);

fn is_due(settings: ShotLineSettings, tick: u32, me: CharacterId, target: CharacterId, line: Option<&ShotLine>) -> bool {
    line.is_none_or(|l| l.to != target) || (u64::from(tick) + me.0).is_multiple_of(u64::from(settings.every_ticks.max(1)))
}

/// Some line is looked for this tick (the host is asked for its bodies then).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn due(settings: Res<ShotLineSettings>, tick: Option<Res<ActionTick>>, shooters: Query<Shooter>) -> bool {
    let Some(tick) = tick else { return false };
    shooters.iter().any(|(_, c, _, engage, _, line)| engage.target.is_some_and(|t| is_due(*settings, tick.0.0, c.id, t, line)))
}

/// Looks along the lines that are due (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn look<G: GroundProbe + Resource>(
    mut commands: Commands,
    (settings, tick, ground): (Res<ShotLineSettings>, Option<Res<ActionTick>>, Option<Res<G>>),
    others: Res<ProjectileTargets>,
    shooters: Query<Shooter>,
    bodies: Query<(Entity, &ActionCharacter, &ActionBody, Option<&Combatant>)>,
) {
    // Without the action layer nobody shoots, though spells may fly.
    let Some(tick) = tick else { return };
    if !shooters.iter().any(|(_, c, _, engage, _, line)| engage.target.is_some_and(|t| is_due(*settings, tick.0.0, c.id, t, line))) {
        return;
    }
    let mut living: Vec<(CharacterId, WorldPos, f32, HurtShape)> = bodies
        .iter()
        .filter(|(e, .., combatant)| !others.skip.contains(e) && combatant.is_none_or(|k| !k.fighter.dead()))
        .map(|(_, c, body, k)| {
            let hurt = k.map_or_else(|| HurtShape::from_capsule(body.params.radius, body.params.height), Combatant::hurt);
            let (feet, yaw) = k.map_or((body.loco.position, body.loco.motion.yaw), |k| k.place(body));
            (c.id, feet, yaw, hurt)
        })
        .collect();
    living.extend(others.extra.iter().filter(|t| !bodies.contains(t.entity)).map(|t| (t.id, t.feet, t.yaw, t.hurt)));
    for (body, me, stands, engage, launcher, line) in &shooters {
        let Some(to) = engage.target.filter(|t| is_due(*settings, tick.0.0, me.id, *t, line)) else { continue };
        let Some(&(_, feet, yaw, hurt)) = living.iter().find(|b| b.0 == to) else { continue };
        let muzzle = launcher.muzzle(stands.loco.position);
        let core = feet.offset(hurt.core(bevy_math::Vec3::ZERO, yaw));
        let way = muzzle.delta_f32(core);
        let Ok(dir) = bevy_math::Dir3::new(way) else { continue };
        let world = ground.as_ref().is_some_and(|g| g.probe_one(ProbeQuery::sphere(muzzle, *dir, way.length(), launcher.radius)).is_some());
        let ally = living.iter().filter(|b| b.0 != me.id && b.0 != to).any(|(_, feet, yaw, hurt)| {
            entry(hurt, *yaw, feet.delta_f32(muzzle), feet.delta_f32(core), settings.ally_clear_m).is_some()
        });
        let next = ShotLine { to, world, ally };
        if line != Some(&next) {
            commands.entity(body).insert(next);
        }
    }
}

/// Nothing to shoot with or at: no line.
#[allow(clippy::type_complexity, clippy::needless_pass_by_value)] // system parameters
pub(crate) fn forget(mut commands: Commands, lines: Query<(Entity, Option<&NpcEngage>, Has<Launcher>), With<ShotLine>>) {
    for (body, engage, launcher) in &lines {
        if !launcher || engage.is_none_or(|e| e.target.is_none()) {
            commands.entity(body).remove::<ShotLine>();
        }
    }
}

/// The host's bodies are the flights'; asked for the lines alone, they are not kept for a later tick.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn drop_targets(projectiles: Res<Projectiles>, fields: Res<FieldsDue>, mut others: ResMut<ProjectileTargets>) {
    if projectiles.0.is_empty() && fields.0.is_empty() && !(others.extra.is_empty() && others.skip.is_empty()) {
        *others = ProjectileTargets::default();
    }
}
