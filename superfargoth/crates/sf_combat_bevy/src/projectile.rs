//! Projectiles in flight (combat-delivery.md "C8a, first slice"): the shell of [`sf_combat::projectile`].
//!
//! - **In**: [`LaunchProjectile`]; [`ClearProjectiles`] ends every flight, launches of the same tick included (the host
//!   sends it for another place or a load).
//! - **Tick**, after [`CombatSystems::Step`]: [`CombatSystems::Launch`] takes the messages, [`CombatSystems::Targets`]
//!   is the host's (what else can be hit, [`ProjectileTargets`]; it runs only while something flies),
//!   [`CombatSystems::Delivery`] steps every flight against the bodies and the ground probe `G`.
//! - **Targets**: every [`ActionBody`] but the dead and those the host lists in `skip`, and the host's `extra` bodies
//!   (characters outside the action layer). An entity that is both is one target, its action body.
//! - **Out**: [`ProjectileSpawned`], then exactly one [`ProjectileEnded`] with the same token. Between them the flight is in
//!   [`Projectiles`].
//! - **Tokens**: whoever launches takes its token from [`ProjectileTokens`], one count for all of them, so each finds its own
//!   flights in its own store by the token alone.
//! - A target's last feet come from its body's tick poses, which a teleport resets: a body that jumps across the map is
//!   not swept over it.

use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use sf_action::{CharacterId, HitMask, TICK_HZ};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_combat::projectile::{End, Ended, Launch, MAX_LIVE, ProjectileId, ProjectileSet, Target};
use sf_combat::HurtShape;
use sf_controller::{GroundProbe, ProbeQuery, TickPose};
use sf_coords::WorldPos;
use sf_tunables_bevy::TunablesAppExt;

use crate::{CombatData, CombatSystems, Combatant};

/// Puts a projectile in the air on this tick's [`CombatSystems::Launch`]; its token comes from [`ProjectileTokens`].
#[derive(Message, Clone, Debug, PartialEq)]
pub struct LaunchProjectile(pub Launch);

/// Ends every flight, launches still pending included ([`End::Cleared`]).
#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClearProjectiles;

/// A projectile took off (presentation; [`Projectiles`] has where it is).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ProjectileSpawned {
    pub id: ProjectileId,
    pub launch: Launch,
}

/// A flight ended.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct ProjectileEnded {
    pub ended: Ended,
    /// The entity hit, for [`End::Character`].
    pub hit: Option<Entity>,
}

/// Hands out the token of every launch, whoever launches (module docs, "Tokens"). Host state, not saved: no flight is either.
#[derive(Resource, Clone, Debug, Default)]
pub struct ProjectileTokens(u64);

impl ProjectileTokens {
    /// A token nobody else has.
    #[must_use]
    pub fn take(&mut self) -> u64 {
        let token = self.0;
        self.0 += 1;
        token
    }
}

/// Every projectile in the air (host state).
#[derive(Resource, Clone, Debug, Default)]
pub struct Projectiles(pub ProjectileSet);

/// The live tunables (`combat.delivery.projectile.*`).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectileSettings {
    /// At most this many in the air; past it the oldest expires.
    pub max_live: u32,
}

impl Default for ProjectileSettings {
    fn default() -> Self {
        Self { max_live: MAX_LIVE.default_value() }
    }
}

/// A body a projectile can hit that is no [`ActionBody`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyTarget {
    pub entity: Entity,
    /// Breaks ties and stays the same through a flight: no id of an action character.
    pub id: CharacterId,
    pub feet: WorldPos,
    pub prev_feet: WorldPos,
    pub yaw: f32,
    pub hurt: HurtShape,
}

/// The host's word on who can be hit this tick, written in [`CombatSystems::Targets`] and emptied by the step.
#[derive(Resource, Clone, Debug, Default)]
pub struct ProjectileTargets {
    pub extra: Vec<BodyTarget>,
    /// Action bodies that are not here (another worldspace, a corpse).
    pub skip: Vec<Entity>,
}

/// Projectiles against the ground probe `G` (the one `SfActionPlugin` uses). Needs `SfCombatPlugin`.
pub struct SfProjectilePlugin<G> {
    _ground: PhantomData<fn() -> G>,
}

impl<G> Default for SfProjectilePlugin<G> {
    fn default() -> Self {
        Self { _ground: PhantomData }
    }
}

impl<G: GroundProbe + Resource> Plugin for SfProjectilePlugin<G> {
    fn build(&self, app: &mut App) {
        app.init_resource::<Projectiles>()
            .init_resource::<ProjectileTokens>()
            .init_resource::<ProjectileSettings>()
            .init_resource::<ProjectileTargets>()
            .add_message::<LaunchProjectile>()
            .add_message::<ClearProjectiles>()
            .add_message::<ProjectileSpawned>()
            .add_message::<ProjectileEnded>()
            .configure_sets(FixedUpdate, (CombatSystems::Step, CombatSystems::Launch, CombatSystems::Targets, CombatSystems::Delivery, CombatSystems::Apply).chain())
            .configure_sets(FixedUpdate, CombatSystems::Targets.run_if(in_flight))
            .add_systems(FixedUpdate, launch.in_set(CombatSystems::Launch))
            .add_systems(FixedUpdate, step::<G>.in_set(CombatSystems::Delivery).run_if(in_flight));
        let _ = app.add_tunable(&MAX_LIVE).bind_resource(|s: &mut ProjectileSettings, v| s.max_live = v);
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn in_flight(projectiles: Res<Projectiles>) -> bool {
    !projectiles.0.is_empty()
}

/// Where a body whose feet are at `feet` stood a tick ago, from its tick poses (the drawn root's, so only their difference
/// counts).
#[must_use]
pub fn prev_feet(feet: WorldPos, (prev, curr): (TickPose, TickPose)) -> WorldPos {
    feet.offset(curr.position.delta_f32(prev.position))
}

/// The tick's messages into the set.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn launch(
    settings: Res<ProjectileSettings>,
    mut projectiles: ResMut<Projectiles>,
    mut launches: MessageReader<LaunchProjectile>,
    mut clears: MessageReader<ClearProjectiles>,
    mut spawned: MessageWriter<ProjectileSpawned>,
    mut ended: MessageWriter<ProjectileEnded>,
) {
    let clear = clears.read().count() > 0;
    if launches.is_empty() && (!clear || projectiles.0.is_empty()) {
        return;
    }
    let mut out = Vec::new();
    // A launch that is cleared at once is no reason to push out the oldest: the cap holds what stays.
    let max = if clear { usize::MAX } else { settings.max_live as usize };
    for LaunchProjectile(l) in launches.read() {
        let id = projectiles.0.launch(l.clone(), max, &mut out);
        spawned.write(ProjectileSpawned { id, launch: l.clone() });
    }
    if clear {
        projectiles.0.clear(&mut out);
    }
    ended.write_batch(out.into_iter().map(|ended| ProjectileEnded { ended, hit: None }));
}

/// One tick of every flight.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn step<G: GroundProbe + Resource>(
    ground: Option<Res<G>>,
    data: Option<Res<CombatData>>,
    mut projectiles: ResMut<Projectiles>,
    mut others: ResMut<ProjectileTargets>,
    bodies: Query<(Entity, &ActionCharacter, &ActionBody, Option<&Combatant>)>,
    mut ended: MessageWriter<ProjectileEnded>,
) {
    let ProjectileTargets { extra, skip } = std::mem::take(&mut *others);
    let mut who: Vec<Entity> = Vec::new();
    let mut targets: Vec<Target> = Vec::new();
    for (e, c, body, combatant) in &bodies {
        if skip.contains(&e) || combatant.is_some_and(|k| k.fighter.dead()) {
            continue;
        }
        let spec = data.as_ref().zip(combatant).and_then(|(d, k)| d.movesets.spec(k.fighter.moveset, c.state.mov));
        let feet = body.loco.position;
        who.push(e);
        targets.push(Target {
            id: c.id,
            feet,
            prev_feet: prev_feet(feet, body.poses()),
            yaw: body.loco.motion.yaw,
            hurt: combatant.map_or_else(|| HurtShape::from_capsule(body.params.radius, body.params.height), |k| k.fighter.hurt),
            // Flags are a melee row's: a projectile has none, so any open i-frame lets it through.
            evading: spec.is_some_and(|s| s.iframes_at(c.output.clock.1).covers(HitMask::NONE)),
        });
    }
    for t in extra {
        if bodies.contains(t.entity) {
            continue;
        }
        who.push(t.entity);
        targets.push(Target { id: t.id, feet: t.feet, prev_feet: t.prev_feet, yaw: t.yaw, hurt: t.hurt, evading: false });
    }
    #[allow(clippy::cast_precision_loss)]
    let dt = 1.0 / TICK_HZ as f32;
    let probe = ground.as_deref();
    let world = |from: WorldPos, dir, len, radius| probe?.probe_one(ProbeQuery::sphere(from, dir, len, radius)).map(|h| h.distance);
    let mut out = Vec::new();
    projectiles.0.step(dt, &targets, world, &mut out);
    ended.write_batch(out.into_iter().map(|ended| {
        let hit = match ended.end {
            End::Character(id) => targets.iter().position(|t| t.id == id).map(|i| who[i]),
            _ => None,
        };
        ProjectileEnded { ended, hit }
    }));
}
