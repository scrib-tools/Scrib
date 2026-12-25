//! What a shot leaves in the body that took it (combat-delivery.md "Stick, in a body"): its look on the body, and whose thing the piece
//! is now.
//!
//! - **Switch**: `combat.ranged.stick.bodies.enabled`, and `combat.ranged.enabled` with it. Off: the shot is gone.
//! - **Whether**: a hit carries its flight's token ([`crate::stick::Stopping::strike`]); the combat step says whether the body took it,
//!   unguarded ([`ShotTaken`]). It says so on the tick it gets the hit ([`BodyShots::delivered`]) or never, so the look of the flight is
//!   held for exactly as long as the hit is ([`HeldLooks`]).
//! - **Kept** ([`settle`]): the game says whose things the piece is among now ([`ShotItems::keep`](crate::ShotItems::keep)), and what it is drawn as.
//! - **Look** ([`hang`]): the model that flew leaves its look and becomes a [`Lodged`] thing on a joint, the same entity
//!   ([`Bodies::take`]); a flight nobody saw gets one now. It is drawn in the body's own layers. How far the model reaches ahead is
//!   asked for as the shot leaves ([`measure`]); one still not known holds its look up until it is.
//! - **Clear** (another place, a load): nothing waits any more and every look is gone; the looks are not saved.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_asset::AssetServer;
use bevy_camera::visibility::RenderLayers;
use bevy_color::LinearRgba;
use bevy_ecs::message::MessageCursor;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::info;
use bevy_math::Vec3;
use bevy_transform::components::Transform;
use sf_anim_bevy::{Animator, SkeletonBinding};
use sf_character_bevy::{CharacterBody, Dressed};
use sf_combat::projectile::Impacts;
use sf_combat_bevy::CombatSystems;
use sf_combat_bevy::lodge::{LodgeJoint, LodgeProjectile, Lodged, ShotTaken};
use sf_combat_bevy::projectile::ClearProjectiles;
use sf_controller_bevy::Mover;
use sf_physics_bevy::PhysicsBodySource;
use sf_records::RecordId;
use sf_rpg::{ActorKey, Attrs};

use crate::ItemsShot;
use crate::look::{Bodies, HeldLooks, StandIn, drawable};
use crate::stick::{Front, Fronts, StickSettings, front};

/// What a shot without a model is drawn as: a stick as long as a war arrow, thick enough to be seen, wood.
// tunables: const (stand-in for a missing model, a fault the log names)
pub const STICK: StandIn = StandIn::Stick { length: 0.75, thick: 0.02, color: LinearRgba::rgb(0.25, 0.13, 0.05) };

/// How far a model without a body reaches, m: half the stand-in's length.
// tunables: const (stand-in for a missing shape)
const FRONT_M: f32 = 0.375;

/// A shot that struck a body.
#[derive(Clone, Debug)]
struct Struck {
    ammo: RecordId,
    /// The piece that was shot, until it is known whose it is.
    piece: Option<Attrs>,
    /// Whose things it is among, once it is.
    kept_by: Option<ActorKey>,
    /// What it is drawn as, once it is taken.
    model: Option<String>,
    /// What it is drawn as without one.
    stand_in: StandIn,
    /// How far it reaches, if the game says so.
    bounds: Option<[Vec3; 2]>,
    /// What it is to physics, which else knows how far it reaches ([`Front`]).
    body_model: Option<String>,
    stage: Stage,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    /// Its hit waits for a body that can take it.
    Waits,
    /// This tick's combat step has its hit, or nobody takes it any more.
    Delivered,
    Taken(ShotTaken),
}

/// The shots that struck a body and are not in it yet, by token (host state, not saved: a load clears them as it does the flights).
#[derive(Resource, Clone, Debug, Default)]
pub struct BodyShots(BTreeMap<u64, Struck>);

impl BodyShots {
    pub(crate) fn strike(&mut self, token: u64, ammo: RecordId, piece: Option<Attrs>) {
        self.0.insert(token, Struck { ammo, piece, kept_by: None, model: None, stand_in: STICK, bounds: None, body_model: None, stage: Stage::Waits });
    }

    /// The hit of `token` went to this tick's combat step, or was dropped.
    pub fn delivered(&mut self, token: u64) {
        if let Some(shot) = self.0.get_mut(&token) {
            shot.stage = Stage::Delivered;
        }
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether [`settle`] has something to do.
    fn due(&self) -> bool {
        self.0.values().any(|s| !matches!(s.stage, Stage::Waits))
    }
}

/// On a [`Lodged`] thing whose piece can be got back: whose things it is among, and as what.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct KeptPiece {
    pub by: ActorKey,
    pub item: RecordId,
}

/// Registers what stays in bodies ([`crate::SfShotsPlugin`] calls it).
pub(crate) fn add(app: &mut App) {
    let due = |shots: Res<BodyShots>| shots.due();
    app.init_resource::<BodyShots>()
        .add_message::<ShotTaken>()
        .add_message::<LodgeProjectile>()
        .add_systems(FixedUpdate, (settle.run_if(due), hang.run_if(due).run_if(drawable)).chain().after(CombatSystems::Taken).before(CombatSystems::Lodge))
        .add_systems(FixedUpdate, clear.after(CombatSystems::Lodge).run_if(on_message::<ClearProjectiles>));
}

/// Asks for the reach of a model as its shot leaves, so that it is known when it lands: `body_model` as
/// [`ShotItems::body_model`](crate::ShotItems::body_model), of a shot that leaves what `impact` says; `None`: there is nothing to ask.
pub(crate) fn measure(world: &mut World, impact: &Impacts, body_model: impl FnOnce(&World) -> Option<String>) {
    if !world.resource::<StickSettings>().bodies || impact.body.depth_m <= 0.0 || !world.contains_resource::<PhysicsBodySource>() {
        return;
    }
    let Some(model) = body_model(world) else { return };
    world.resource_scope(|world, mut fronts: Mut<Fronts>| _ = fronts.of(world.resource::<PhysicsBodySource>(), &model));
}

/// The combat step's answers to this tick's hits: what was taken is the game's to keep and goes on to [`hang`], the look of the rest goes.
fn settle(world: &mut World, mut told: Local<MessageCursor<ShotTaken>>) {
    let taken: Vec<ShotTaken> = told.read(world.resource::<Messages<ShotTaken>>()).copied().collect();
    let items = world.get_resource::<ItemsShot>().cloned();
    // Where nothing is drawn nothing hangs.
    let hangs = world.contains_resource::<AssetServer>();
    let mut shots = std::mem::take(&mut *world.resource_mut::<BodyShots>());
    for t in &taken {
        let Some(shot) = shots.0.get_mut(&t.token) else { continue };
        if let Some(ItemsShot(items)) = &items {
            shot.kept_by = shot.piece.take().and_then(|piece| items.keep(world, t, &shot.ammo, &piece));
            if hangs {
                (shot.model, shot.stand_in) = (items.model(world, &shot.ammo), items.stand_in(world, &shot.ammo));
                (shot.bounds, shot.body_model) = (items.bounds(world, &shot.ammo), items.body_model(world, &shot.ammo));
            }
        }
        info!("shot: {} stays in {}{}", shot.ammo, t.who, if shot.kept_by.is_some() { ", to be got back" } else { "" });
        shot.stage = Stage::Taken(*t);
    }
    let mut held = world.resource_mut::<HeldLooks>();
    shots.0.retain(|token, shot| {
        let stays = match shot.stage {
            Stage::Waits => true,
            Stage::Delivered => false,
            Stage::Taken(_) => hangs,
        };
        if !stays {
            held.let_go(*token);
        }
        stays
    });
    *world.resource_mut::<BodyShots>() = shots;
}

/// The body as drawn.
#[derive(SystemParam)]
struct Drawn<'w, 's> {
    dressed: Dressed<'w, 's>,
    parts: Query<'w, 's, (&'static CharacterBody, Option<&'static RenderLayers>)>,
    rigs: Query<'w, 's, (&'static Animator, &'static SkeletonBinding)>,
    movers: Query<'w, 's, &'static Mover>,
}

impl Drawn<'_, '_> {
    /// The joints of `who`, how far it is turned as drawn, and the layers it is drawn in.
    fn of(&self, who: Entity) -> Option<(Vec<LodgeJoint>, f32, RenderLayers)> {
        let (dressed, _) = self.dressed.of(who)?;
        let (parts, layers) = self.parts.get(dressed).ok()?;
        let (animator, binding) = self.rigs.get(parts.body).ok()?;
        let skeleton = &animator.asset.skeleton;
        // As the outfit's own skin finds its joints (`SkeletonBinding::find`): whatever the case.
        let skinned = |name: &str| parts.outfit.joints.iter().any(|j| j.eq_ignore_ascii_case(name));
        let joints = binding.joints.iter().zip(skeleton.names()).enumerate();
        let joints = joints.map(|(i, (&entity, name))| LodgeJoint { entity, parent: skeleton.parent(i), flesh: skinned(name) }).collect();
        Some((joints, self.movers.get(who).map_or(0.0, Mover::drawn_turn), layers.cloned().unwrap_or_default()))
    }
}

/// Hangs what was taken on its body, once its model is measured (module docs, "Look").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn hang(
    mut commands: Commands,
    mut shots: ResMut<BodyShots>,
    (mut fronts, shapes): (ResMut<Fronts>, Option<Res<PhysicsBodySource>>),
    drawn: Drawn,
    mut bodies: Bodies,
    mut held: ResMut<HeldLooks>,
    mut out: MessageWriter<LodgeProjectile>,
) {
    shots.0.retain(|token, shot| {
        let Stage::Taken(taken) = shot.stage else { return true };
        let measured = shapes.as_ref().zip(shot.body_model.as_deref()).filter(|_| shot.bounds.is_none()).map(|(s, model)| fronts.of(s, model));
        let front = match (shot.bounds, measured) {
            (Some(bounds), _) | (None, Some(&Front::Fills(bounds))) => front(bounds),
            (None, Some(Front::Loading(_))) => return true,
            (None, Some(Front::NoBody) | None) => FRONT_M,
        };
        held.let_go(*token);
        if let Some((joints, turn, layers)) = drawn.of(taken.who) {
            let thing = bodies.take(&mut commands, *token, shot.model.take(), shot.stand_in.clone(), layers);
            if let Some(by) = shot.kept_by {
                commands.entity(thing).insert(KeptPiece { by, item: shot.ammo.clone() });
            }
            out.write(LodgeProjectile { taken, thing, fit: Transform::from_translation(Vec3::Z * front), joints, turn });
        }
        false
    });
}

/// Another place or a load: no shot stays in anybody (module docs, "Clear").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn clear(mut commands: Commands, lodged: Query<Entity, With<Lodged>>) {
    for thing in &lodged {
        commands.entity(thing).try_despawn();
    }
}
