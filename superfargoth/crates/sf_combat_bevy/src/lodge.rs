//! Projectiles that stay in the bodies they struck (combat-delivery.md "Stick, in a body"): the shell of [`sf_combat::lodge`].
//!
//! - **Which**: a flight that ends on a body, with a spec that says so (`Impacts::body`), waits until its hit is accepted: a
//!   [`HitLanded`] with its token on that body, which can come ticks later. No guard met it: [`ShotTaken`]. Guarded, or never
//!   accepted (dodged, spared, gone): nothing. A shot has its launch's token only if the host wrote it there (`Shot::token`).
//! - **The host**, between [`CombatSystems::Taken`] and [`CombatSystems::Lodge`]: answers a [`ShotTaken`] with a
//!   [`LodgeProjectile`]: the thing (its own entity: an item, the look of the flight) and the body's joints. It may as well not.
//! - **Out**: the thing is a child of its joint, so it follows it by itself, alive, as a ragdoll and into the despawn of the body,
//!   and carries [`Lodged`]. Over the caps (`combat.delivery.projectile.max_lodged*`) the oldest are despawned, and so is at once a
//!   thing that cannot stay (no limb, no body any more).
//! - **When one goes**, whatever the reason, its [`Lodged`] is removed: an observer of `Remove<Lodged>` still reads it.
//! - Nothing here runs on a tick without a blow that a flight waits for, a [`LodgeProjectile`] or a changed setting.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_math::{Affine3A, Quat, Vec3};
use bevy_transform::components::{GlobalTransform, Transform};
use sf_combat::lodge::{self, BodyJoint, FLESH_M, Lodging, MAX_LODGED, MAX_LODGED_PER_BODY, OFF_AXIS};
use sf_combat::projectile::{End, Ended, Touch};
use sf_combat::stuck::over_cap;
use sf_combat::{GuardResult, SocketSource};
use sf_tunables_bevy::TunablesAppExt;

use crate::{CombatData, CombatSystems, Combatant, HitLanded};

/// A body really took a shot whose spec stays in bodies.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct ShotTaken {
    /// The launch's.
    pub token: u64,
    pub who: Entity,
    /// The blow's attacker.
    pub by: Entity,
    pub touch: Touch,
}

/// A joint of the body as drawn, with a `GlobalTransform`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LodgeJoint {
    pub entity: Entity,
    /// Its place in [`LodgeProjectile::joints`]; `None`: the root.
    pub parent: Option<usize>,
    /// The body's skin hangs on it: no helper joint, no cloth.
    pub flesh: bool,
}

/// The host's answer to a [`ShotTaken`]: `thing` stays in the body.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct LodgeProjectile {
    pub taken: ShotTaken,
    /// Becomes a child of a joint; its `Transform` is written once.
    pub thing: Entity,
    /// Where the thing is from its own tip: that is the origin here, -Z the flight and +Y up. A model that points along -Z with
    /// its tip `front` m ahead of its origin: `Transform::from_translation(Vec3::Z * front)`.
    pub fit: Transform,
    /// Every joint, in the skeleton's order (the one the rig's `HurtSet::joints` counts in).
    pub joints: Vec<LodgeJoint>,
    /// How far the drawn root is turned off the way the body faces, rad about +Y (a body that turns in place).
    pub turn: f32,
}

/// On a thing that stays in a body.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[component(immutable)]
pub struct Lodged {
    pub who: Entity,
    pub joint: Entity,
    /// The launch's token.
    pub token: u64,
    /// Grows with each.
    n: u64,
}

/// The live tunables (`combat.delivery.projectile.{max_lodged,max_lodged_per_body,lodge_*}`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LodgeSettings {
    pub max: u32,
    pub max_per_body: u32,
    /// Share of a limb's radius.
    pub off_axis: f32,
    pub flesh_m: f32,
}

impl Default for LodgeSettings {
    fn default() -> Self {
        Self { max: MAX_LODGED.default_value(), max_per_body: MAX_LODGED_PER_BODY.default_value(), off_axis: OFF_AXIS.default_value(), flesh_m: FLESH_M.default_value() }
    }
}

/// Flights that struck a body and whose hit is not accepted yet, by token (host state).
#[derive(Resource, Clone, Debug, Default)]
pub struct Struck(BTreeMap<u64, (Entity, Touch)>);

impl Struck {
    /// Their tokens, the oldest first.
    pub fn waiting(&self) -> impl Iterator<Item = u64> {
        self.0.keys().copied()
    }

    /// Keeps `ended` if it struck a body it can stay in; past `max` the oldest are forgotten (a hit that never came).
    pub(crate) fn keep(&mut self, ended: &Ended, hit: Option<Entity>, max: usize) {
        if let (End::Character(_), Some(who), Some(touch)) = (ended.end, hit, ended.touch.filter(|t| t.depth_m > 0.0)) {
            self.0.insert(ended.token, (who, touch));
            while self.0.len() > max.max(1) {
                self.0.pop_first();
            }
        }
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<LodgeSettings>()
        .init_resource::<Struck>()
        .add_message::<ShotTaken>()
        .add_message::<LodgeProjectile>()
        .configure_sets(FixedUpdate, (CombatSystems::Apply, CombatSystems::Taken, CombatSystems::Lodge).chain())
        .add_systems(FixedUpdate, take.in_set(CombatSystems::Taken).run_if((|s: Res<Struck>| !s.0.is_empty()).and_then(on_message::<HitLanded>)))
        .add_systems(FixedUpdate, lodge_things.in_set(CombatSystems::Lodge).run_if(on_message::<LodgeProjectile>.or_eager(resource_changed::<LodgeSettings>)));
    let _ = app.add_tunable(&MAX_LODGED).bind_resource(|s: &mut LodgeSettings, v| s.max = v);
    let _ = app.add_tunable(&MAX_LODGED_PER_BODY).bind_resource(|s: &mut LodgeSettings, v| s.max_per_body = v);
    let _ = app.add_tunable(&OFF_AXIS).bind_resource(|s: &mut LodgeSettings, v| s.off_axis = v);
    let _ = app.add_tunable(&FLESH_M).bind_resource(|s: &mut LodgeSettings, v| s.flesh_m = v);
}

/// Accepted hits to the flights they came from.
pub(crate) fn take(mut struck: ResMut<Struck>, mut hits: MessageReader<HitLanded>, mut out: MessageWriter<ShotTaken>) {
    for h in hits.read() {
        // A burst lands on others with the same token.
        let Some(token) = h.token else { continue };
        let Some(&(who, touch)) = struck.0.get(&token).filter(|(who, _)| *who == h.defender) else { continue };
        struck.0.remove(&token);
        if h.guard == GuardResult::Unguarded {
            out.write(ShotTaken { token, who, by: h.attacker, touch });
        }
    }
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn lodge_things(
    mut commands: Commands,
    settings: Res<LodgeSettings>,
    data: Option<Res<CombatData>>,
    mut asked: MessageReader<LodgeProjectile>,
    bodies: Query<(&GlobalTransform, Option<&Combatant>)>,
    drawn: Query<&GlobalTransform>,
    chain: Query<(Option<&ChildOf>, Has<Visibility>)>,
    lodged: Query<(Entity, &Lodged)>,
    mut count: Local<u64>,
) {
    let mut kept: BTreeMap<Entity, Vec<(u64, Entity)>> = BTreeMap::new();
    for (thing, l) in &lodged {
        kept.entry(l.who).or_default().push((l.n, thing));
    }
    for ask in asked.read() {
        let who = ask.taken.who;
        let place = bodies.get(who).ok().and_then(|(root, combatant)| {
            let hurt = data.as_deref().zip(combatant).and_then(|(d, k)| d.sockets.limbs(k.fighter.moveset));
            let scale = combatant.map_or(1.0, |k| k.fighter.hurt.rig_scale);
            place(ask, root, &drawn, |joints| lodge::limbs(joints, hurt, scale, settings.flesh_m), settings.off_axis)
        });
        let Ok(mut thing) = commands.get_entity(ask.thing) else { continue };
        let Some((joint, at)) = place else {
            bevy_log::debug!("a projectile finds no limb to stay in on {who}");
            thing.try_despawn();
            continue;
        };
        *count += 1;
        thing.try_insert((at, Lodged { who, joint, token: ask.taken.token, n: *count }, ChildOf(joint)));
        show_through(&mut commands, &chain, joint, who);
        kept.entry(who).or_default().push((*count, ask.thing));
    }
    let mut all = Vec::new();
    for of_body in kept.into_values() {
        let over = over_cap(of_body.clone(), settings.max_per_body as usize, |_| false).go;
        all.extend(of_body.into_iter().filter(|(_, thing)| !over.contains(thing)));
        for thing in over {
            commands.entity(thing).try_despawn();
        }
    }
    for thing in over_cap(all, settings.max as usize, |_| false).go {
        commands.entity(thing).try_despawn();
    }
}

/// The joint `ask` ends on and the thing's place under it.
fn place(
    ask: &LodgeProjectile,
    root: &GlobalTransform,
    drawn: &Query<&GlobalTransform>,
    limbs: impl FnOnce(&[BodyJoint<usize>]) -> Vec<lodge::Limb<usize>>,
    off_axis: f32,
) -> Option<(Entity, Transform)> {
    // The frame of the touch: the drawn feet, and the way the body faces there.
    let (_, turned, feet) = root.to_scale_rotation_translation();
    let frame = Affine3A::from_rotation_translation(Quat::from_rotation_y(-ask.turn) * turned, feet).inverse();
    let joints: Vec<_> = ask
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| BodyJoint { joint: i, pose: drawn.get(j.entity).ok().map(|g| frame * g.affine()), parent: j.parent, flesh: j.flesh })
        .collect();
    let lodging = lodge::lodge(&limbs(&joints), &ask.taken.touch, off_axis)?;
    Some((ask.joints[lodging.joint].entity, hung(joints[lodging.joint].pose?, &lodging)? * ask.fit))
}

/// The frame of the tip (-Z along the flight) under a joint placed at `joint`. A joint may be scaled, also unevenly (a body's
/// proportions): the tip, the direction and the length along it stay what they are.
fn hung(joint: Affine3A, lodging: &Lodging<usize>) -> Option<Transform> {
    let inverse = joint.inverse();
    let along = inverse.transform_vector3(lodging.dir);
    let scale = along.length();
    let (_, turn, _) = joint.to_scale_rotation_translation();
    // Out of a sheared matrix it is no unit quaternion.
    let flat = (turn.conjugate() * Transform::IDENTITY.looking_to(lodging.dir, Vec3::Y).rotation).normalize();
    let rotation = (Quat::from_rotation_arc(flat * Vec3::NEG_Z, along.try_normalize()?) * flat).normalize();
    let at = Transform { translation: inverse.transform_point3(lodging.tip), rotation, scale: Vec3::splat(scale) };
    at.is_finite().then_some(at)
}

/// Gives the joints from `joint` up to `who` a `Visibility` where they have none (a rig's have none), so what hangs there is
/// hidden with its body.
fn show_through(commands: &mut Commands, chain: &Query<(Option<&ChildOf>, Has<Visibility>)>, joint: Entity, who: Entity) {
    let mut at = joint;
    while at != who {
        let Ok((parent, has)) = chain.get(at) else { return };
        if !has {
            commands.entity(at).try_insert(Visibility::Inherited);
        }
        let Some(parent) = parent else { return };
        at = parent.parent();
    }
}
