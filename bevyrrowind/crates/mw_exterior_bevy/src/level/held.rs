//! A level's boxes that a character holds (`held:` on an object, `sf_level::Held`; `docs/specs/test-levels.md` "Map hold"): the kit
//! action `hold` starts each box's use on its holder (the player's body, or the level actor at the named spawn) and stops it.
//!
//! The box has no physics body, so nothing of the game's carry runs: the shared held host
//! (`mw_walkers_bevy::held_host`) samples the holder and writes where the use has the thing ([`HeldAttach`]); [`draw`] puts
//! the box there, and back where the level has it once the use is over.

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_walkers_bevy::held_host::{self, HUMANOID_FAMILY, HeldHost, UseSpace};
use sf_anim_bevy::AnimSystems;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::sf_interaction::object_use::Bounds;
use sf_interaction_bevy::{ActiveUse, HolderBones, ObjectUser, StartUse, StopUse, UseClock};
use sf_level::{Level, Object, Shape};
use sf_physics_bevy::HeldAttach;
use sf_records::RecordId;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::to_grid;

use super::ActiveLevel;
use super::actors::LevelActor;

/// The kit's action: hold (on) or let go (off).
pub const HOLD: &str = "hold";

/// A level box that `use_id` holds.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct LevelHeld {
    pub use_id: RecordId,
    /// The holder's spawn; `None`: the player.
    pub by: Option<String>,
    /// The box in its own frame (origin at the middle of its bottom).
    pub bounds: Bounds,
    /// Where the level has it.
    pub home: WorldTransform,
    /// The body its use was last asked of.
    pub holder: Option<Entity>,
}

impl LevelHeld {
    /// `object` as a held box, if it is one.
    #[must_use]
    pub fn of(object: &Object) -> Option<Self> {
        let (held, Shape::Box { size }) = (object.held.as_ref()?, &object.shape) else { return None };
        let (half, home) = (Vec3::new(0.5 * size.x, 0.0, 0.5 * size.z), WorldPos::from_f64(object.at.as_dvec3()));
        Some(Self {
            use_id: RecordId::new(&held.use_id),
            by: held.by.clone(),
            bounds: Bounds { min: -half, max: half.with_y(size.y) },
            home: WorldTransform { pos: home, rotation: object.rotation(), scale: Vec3::ONE },
            holder: None,
        })
    }
}

/// Adds the action and the drawing when `level` has a held box.
pub fn add(app: &mut App, level: &Level) {
    if level.objects.iter().all(|o| o.held.is_none()) {
        return;
    }
    app.add_message::<StartUse>()
        .add_message::<StopUse>()
        .add_systems(PostUpdate, draw.after(held_host::place).before(AnimSystems::Apply));
    app.kit_action(HOLD, |world, value| {
        let on = if let Some(KitValue::Bool(on)) = value { on } else { !held(world) };
        if on { hold(world) } else { let_go(world) }
    })
    .kit_value(HOLD, |world| Some(KitValue::Bool(held(world))));
}

/// Whether `world` runs the use of any held box.
fn held(world: &World) -> bool {
    world.try_query::<(Entity, &LevelHeld)>().is_some_and(|mut q| q.iter(world).any(|(e, h)| runs(world, e, h).is_some()))
}

/// The holder of `sheet` while its use runs.
fn runs(world: &World, sheet: Entity, held: &LevelHeld) -> Option<Entity> {
    held.holder.filter(|h| world.get::<ActiveUse>(*h).is_some_and(|u| u.prop == sheet))
}

/// The body that is to hold a box: the player's, or the level actor's at spawn `by`.
fn holder(world: &mut World, by: Option<&str>) -> Option<Entity> {
    let Some(by) = by else {
        return world.query_filtered::<Entity, With<PlayerBody>>().iter(world).next();
    };
    let actors = world.get_resource::<ActiveLevel>()?.0.actors.clone();
    let at = |a: &LevelActor| actors.get(a.index).is_some_and(|s| s.def.spawn.eq_ignore_ascii_case(by));
    world.query::<(Entity, &LevelActor)>().iter(world).find(|(_, a)| at(a)).map(|(e, _)| e)
}

/// Every box not held yet into its holder's hands.
fn hold(world: &mut World) -> String {
    let sheets: Vec<(Entity, LevelHeld)> = world.query::<(Entity, &LevelHeld)>().iter(world).map(|(e, h)| (e, h.clone())).collect();
    let (mut started, mut missing) = (0, Vec::new());
    for (sheet, held) in sheets {
        if runs(world, sheet, &held).is_some() {
            continue;
        }
        let Some(body) = holder(world, held.by.as_deref()) else {
            missing.push(held.by.unwrap_or_else(|| "player".to_owned()));
            continue;
        };
        // Something else is in its hands, as the map: the use would be refused, and its inputs here are that one's.
        if world.get::<ActiveUse>(body).is_some() {
            continue;
        }
        start(world, sheet, &held, body);
        started += 1;
    }
    if missing.is_empty() { format!("Hold: {started}") } else { format!("Hold: {started}, no body for {}", missing.join(", ")) }
}

/// Asks `body` to run `held`'s use on `sheet`: the host's inputs (as `lead_in` for a piece of furniture), then the request.
fn start(world: &mut World, sheet: Entity, held: &LevelHeld, body: Entity) {
    let mut e = world.entity_mut(body);
    e.insert((UseSpace::new(held.home.pos), HolderBones::default(), UseClock::default()));
    e.insert_if_new((HeldHost::default(), HeldAttach(None)));
    #[allow(clippy::default_trait_access, reason = "the tags' SmallVec is not a dependency here")]
    e.insert_if_new(ObjectUser { skeleton: HUMANOID_FAMILY.into(), right_handed: true, tags: Default::default() });
    if let Some(mut h) = world.get_mut::<LevelHeld>(sheet) {
        h.holder = Some(body);
    }
    let prop_world = Frame { translation: Vec3::ZERO, rotation: held.home.rotation };
    world.write_message(StartUse { holder: body, prop: sheet, use_id: held.use_id.clone(), prop_world, bounds: held.bounds, place: None, travel: None });
}

/// Every held box out of the hands.
fn let_go(world: &mut World) -> String {
    let holders: Vec<Entity> = world.query::<(Entity, &LevelHeld)>().iter(world).filter_map(|(e, h)| runs(world, e, h)).collect();
    for &holder in &holders {
        world.write_message(StopUse { holder });
    }
    format!("Let go: {}", holders.len())
}

/// Each box where its use has it this frame, else where the level has it.
fn draw(mut sheets: Query<(Entity, &LevelHeld, &mut CellCoord, &mut Transform)>, bodies: Query<(&ActiveUse, &HeldAttach)>) {
    for (sheet, held, mut cell, mut transform) in &mut sheets {
        let used = held.holder.and_then(|h| bodies.get(h).ok()).filter(|(u, _)| u.prop == sheet).and_then(|(_, at)| at.0);
        let at = used.unwrap_or(held.home);
        let (c, mut t) = to_grid(at.pos);
        t.rotation = at.rotation;
        cell.set_if_neq(c);
        transform.set_if_neq(t);
    }
}

#[cfg(test)]
#[path = "held_tests.rs"]
mod tests;
