//! What a shot leaves in the body that took it (combat-delivery.md "Stick, in a body", the game's half): its look on the body, and for
//! a share of them the piece among the things of the dead.
//!
//! - **Switch**: `mw.combat.ranged.stick.bodies.enabled`, and `mw.combat.ranged.enabled` with it. Off: the shot is gone, as before.
//! - **Whether**: [`crate::shot::land`] gives a hit its flight's token ([`crate::shot_stick::Stopping::strike`]); the combat step says
//!   whether the body took it, unguarded ([`ShotTaken`]). It says so on the tick it gets the hit ([`BodyShots::delivered`]) or never, so
//!   the look of the flight is held for exactly as long as the hit is ([`HeldLooks`]).
//! - **Look** ([`hang`]): the model that flew leaves its look and becomes a [`Lodged`] thing on a joint, the same entity
//!   ([`Bodies::take`]); a flight nobody saw gets one now. It is drawn in the body's own layers. How far the model reaches ahead is
//!   asked for as the shot leaves ([`Measuring`]); one still not known holds its look up until it is.
//! - **Got back** ([`Keeping`]): `fProjectileThrownStoreChance` percent times `mw.combat.ranged.recover.body_mult`, drawn from the
//!   token. Never one with an enchantment, never a piece a loose item cannot carry.
//! - **Aside until death**: who lives would sell, wear or shoot what is in its store, and a fighter's quiver is counted from it. So the
//!   pieces wait in the [`LODGED_BLOB`] of the body's placement, which is saved, and go into the store as it dies ([`hand_over`]). A
//!   body without a place shows the shot and keeps nothing.
//! - **Taken** ([`take_out`]): pieces taken from the body take as many of these looks along.
//! - **The player**: hit, they show and keep nothing. Their body is drawn part by part for the eye that looks (`sf_character_bevy`
//!   `PartRole`), which a thing on a joint is not: one in the head would hang before the first-person eye.
//! - **Clear** (another place, a load): nothing waits any more and every look is gone; the looks are not saved, the pieces are.

use std::collections::BTreeMap;
use std::sync::PoisonError;

use bevy_app::{App, FixedUpdate, Update};
use bevy_camera::visibility::RenderLayers;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::{info, warn};
use bevy_math::Vec3;
use bevy_transform::components::Transform;
use mw_actors::equip::gmst;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_combat::ranged;
use mw_interaction::{LooseItem, spill_draw};
use mw_player_bevy::npc_fighters::Dressed;
use mw_walkers_bevy::physics::Dead;
use sf_anim_bevy::{Animator, SkeletonBinding};
use sf_character_bevy::{Character, CharacterBody, CharacterPlacement};
use sf_combat_bevy::CombatSystems;
use sf_combat_bevy::lodge::{LodgeJoint, LodgeProjectile, Lodged, ShotTaken};
use sf_combat_bevy::projectile::ClearProjectiles;
use sf_controller_bevy::Mover;
use sf_physics_bevy::PhysicsBodySource;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, Holder};
use sf_shots_bevy::look::{Bodies, HeldLooks, drawable};
use sf_tunables_bevy::TunablesAppExt;
use sf_world_bevy::WorldOverlay;
use tes3::esp::Weapon;

use crate::body_loot::body_store;
use crate::breakable::loose_attrs;
use crate::dialogue::Rpg;
use crate::inventory::{ItemRecords, ItemsTaken, TakenSource};
use crate::shot::Flying;
use crate::shot_look::STICK;
use crate::shot_stick::{Front, Fronts, StickSettings, front, model_of};

/// The overlay state blob of somebody alive with shots in them to be got back: `postcard` of `(record, LooseItem::encode)` each.
// content: code (save format word)
pub const LODGED_BLOB: &str = "mw.lodged";

/// The draw of [`spill_draw`] that says whether a shot can be got back; 0 is the world's (`crate::shot_stick`).
// tunables: const (draw stream index)
const RECOVER_DRAW: u64 = 1;

/// How far a model without a body reaches, m: half the stand-in's length.
// tunables: const (stand-in for a missing shape)
const FRONT_M: f32 = 0.375;

/// The live value of `mw.combat.ranged.recover.body_mult`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct RecoverSettings {
    pub body_mult: f32,
}

impl Default for RecoverSettings {
    fn default() -> Self {
        Self { body_mult: ranged::RECOVER_MULT.default_value() }
    }
}

/// A shot that struck a body.
#[derive(Clone, Debug)]
struct Struck {
    ammo: RecordId,
    /// The piece that was shot, until it is known whose it is.
    piece: Option<LooseItem>,
    /// Whose things it is among, once it is.
    kept_by: Option<ActorKey>,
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
pub(crate) struct BodyShots(BTreeMap<u64, Struck>);

impl BodyShots {
    pub(crate) fn strike(&mut self, token: u64, ammo: RecordId, piece: Option<LooseItem>) {
        self.0.insert(token, Struck { ammo, piece, kept_by: None, stage: Stage::Waits });
    }

    /// The hit of `token` went to this tick's combat step, or was dropped.
    pub(crate) fn delivered(&mut self, token: u64) {
        if let Some(shot) = self.0.get_mut(&token) {
            shot.stage = Stage::Delivered;
        }
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.len()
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

/// Registers what stays in bodies ([`crate::shot_stick::add`] calls it).
pub(crate) fn add(app: &mut App) {
    let due = |shots: Res<BodyShots>| shots.due();
    app.init_resource::<BodyShots>()
        .init_resource::<RecoverSettings>()
        .add_message::<ShotTaken>()
        .add_message::<LodgeProjectile>()
        .add_message::<ItemsTaken>()
        .add_systems(FixedUpdate, (settle.run_if(due), hang.run_if(due).run_if(drawable)).chain().after(CombatSystems::Taken).before(CombatSystems::Lodge))
        .add_systems(FixedUpdate, clear.after(CombatSystems::Lodge).run_if(on_message::<ClearProjectiles>))
        .add_systems(Update, take_out.run_if(on_message::<ItemsTaken>))
        .add_observer(hand_over);
    let _ = app.add_tunable(&ranged::RECOVER_MULT).bind_resource(|s: &mut RecoverSettings, v| s.body_mult = v);
}

/// Asks for the reach of a model as its shot leaves, so that it is known when it lands.
#[derive(SystemParam)]
pub(crate) struct Measuring<'w> {
    settings: Res<'w, StickSettings>,
    fronts: ResMut<'w, Fronts>,
    shapes: Option<Res<'w, PhysicsBodySource>>,
}

impl Measuring<'_> {
    pub(crate) fn ask(&mut self, db: &RecordDb, shot: &Flying) {
        if self.settings.bodies
            && shot.spent.impact.body.depth_m > 0.0
            && let (Some(shapes), Some(model)) = (&self.shapes, model_of(db, &shot.ammo))
        {
            self.fronts.of(shapes, model.as_str());
        }
    }
}

/// Puts the pieces that can be got back where they belong (module docs, "Got back").
#[derive(SystemParam)]
struct Keeping<'w, 's> {
    settings: Res<'w, RecoverSettings>,
    records: Res<'w, ItemRecords>,
    live: Option<Res<'w, LiveRecords>>,
    rpg: Option<ResMut<'w, Rpg>>,
    overlay: Option<Res<'w, WorldOverlay>>,
    people: Query<'w, 's, (&'static CharacterPlacement, &'static Character, Has<Dead>)>,
}

impl Keeping<'_, '_> {
    /// Keeps the `piece` of `ammo` that `taken` tells of; whose it is now, `None`: gone.
    fn keep(&mut self, taken: &ShotTaken, ammo: &RecordId, piece: &LooseItem) -> Option<ActorKey> {
        let db = &self.records.0;
        let (placement, Character::Record { kind, id, .. }, dead) = self.people.get(taken.who).ok()? else { return None };
        if db.get::<Weapon>(ammo).is_none_or(|w| !w.enchanting.is_empty()) {
            return None;
        }
        let (name, default) = ranged::RECOVER_GMST;
        let percent = gmst(self.live.as_ref().map_or(&**db, |l| &*l.0), name, default);
        if !ranged::recovered(percent, self.settings.body_mult, spill_draw(taken.token, 0, RECOVER_DRAW)) {
            return None;
        }
        let key = ActorKey(placement.0.0);
        if dead {
            give(self.rpg.as_mut()?, db, (key, kind, id), ammo, piece);
        } else {
            let mut overlay = self.overlay.as_ref()?.0.write().unwrap_or_else(PoisonError::into_inner);
            let mut aside = overlay.state(placement.0, LODGED_BLOB).map(read).unwrap_or_default();
            aside.push((ammo.as_str().to_owned(), piece.encode()));
            // Ids and bytes into a growing buffer: nothing in it can fail.
            overlay.set_state(placement.0, LODGED_BLOB, postcard::to_allocvec(&aside).unwrap_or_default());
        }
        Some(key)
    }
}

/// What a [`LODGED_BLOB`] says.
fn read(blob: &[u8]) -> Vec<(String, Vec<u8>)> {
    postcard::from_bytes(blob).unwrap_or_else(|e| {
        warn!("shot: what waits in a body cannot be read: {e}");
        Vec::new()
    })
}

/// Puts `piece`, one of `ammo`, among the things of the body `(key, kind, id)`.
fn give(rpg: &mut Rpg, db: &RecordDb, (key, kind, id): (ActorKey, &str, &RecordId), ammo: &RecordId, piece: &LooseItem) {
    let store = body_store(&mut rpg.state, db, key, kind, id);
    if let Err(e) = store.loadout.add(ammo.clone(), piece.count, loose_attrs(piece)) {
        warn!("shot: {ammo} does not go among the things of {id}: {e:?}");
    }
}

/// Somebody who dies has among their things what was shot into them (module docs, "Aside until death").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn hand_over(
    dies: On<Add<Dead>>,
    people: Query<(&CharacterPlacement, &Character)>,
    records: Option<Res<ItemRecords>>,
    rpg: Option<ResMut<Rpg>>,
    overlay: Option<Res<WorldOverlay>>,
) {
    let (Some(records), Some(mut rpg), Some(overlay)) = (records, rpg, overlay) else { return };
    let Ok((placement, Character::Record { kind, id, .. })) = people.get(dies.entity) else { return };
    let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
    let Some(aside) = overlay.state(placement.0, LODGED_BLOB).map(read) else { return };
    overlay.clear_state(placement.0, LODGED_BLOB);
    for (ammo, piece) in aside {
        if let Some(piece) = LooseItem::decode(&piece) {
            give(&mut rpg, &records.0, (ActorKey(placement.0.0), kind, id), &RecordId::new(&ammo), &piece);
        }
    }
}

/// The combat step's answers to this tick's hits: what was taken goes on to [`hang`], the look of the rest goes.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn settle(mut shots: ResMut<BodyShots>, mut taken: MessageReader<ShotTaken>, mut keeping: Keeping, mut held: ResMut<HeldLooks>, server: Option<Res<bevy_asset::AssetServer>>) {
    for t in taken.read() {
        let Some(shot) = shots.0.get_mut(&t.token) else { continue };
        shot.kept_by = shot.piece.take().and_then(|piece| keeping.keep(t, &shot.ammo, &piece));
        info!("shot: {} stays in {}{}", shot.ammo, t.who, if shot.kept_by.is_some() { ", to be got back" } else { "" });
        shot.stage = Stage::Taken(*t);
    }
    shots.0.retain(|token, shot| {
        let stays = match shot.stage {
            Stage::Waits => true,
            Stage::Delivered => false,
            // Where nothing is drawn nothing hangs.
            Stage::Taken(_) => server.is_some(),
        };
        if !stays {
            held.let_go(*token);
        }
        stays
    });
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
    (records, live): (Res<ItemRecords>, Option<Res<LiveRecords>>),
    drawn: Drawn,
    mut bodies: Bodies,
    mut held: ResMut<HeldLooks>,
    mut out: MessageWriter<LodgeProjectile>,
) {
    shots.0.retain(|token, shot| {
        let Stage::Taken(taken) = shot.stage else { return true };
        let measured = shapes.as_ref().zip(model_of(&records.0, &shot.ammo)).map(|(s, model)| fronts.of(s, model.as_str()));
        let front = match measured {
            Some(Front::Loading(_)) => return true,
            Some(Front::Fills(bounds)) => front(*bounds),
            Some(Front::NoBody) | None => FRONT_M,
        };
        held.let_go(*token);
        if let Some((joints, turn, layers)) = drawn.of(taken.who) {
            let model = crate::item_pictures::model(live.as_ref().map_or(&*records.0, |l| &*l.0), &shot.ammo);
            let thing = bodies.take(&mut commands, *token, model, STICK, layers);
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

/// Pieces taken from a body leave it as seen, too (module docs, "Taken").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn take_out(mut commands: Commands, mut taken: MessageReader<ItemsTaken>, kept: Query<(Entity, &KeptPiece)>) {
    for t in taken.read() {
        let TakenSource::Holder(Holder::Actor(from)) = &t.from else { continue };
        let of_these = kept.iter().filter(|(_, k)| k.by == *from && k.item == t.item);
        for (thing, _) in of_these.take(t.count as usize) {
            commands.entity(thing).try_despawn();
        }
    }
}
