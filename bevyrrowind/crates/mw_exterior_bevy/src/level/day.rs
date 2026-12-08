//! The day of a test level, as its scene kit sets it (`levels/village.kit.ron`; `docs/specs/test-levels.md` "Village"). The
//! kit's rows name the actions, the level's AI data (`ai/labs/<level>.ron`, [`LabDay`], put in [`Day`] by `ai_lab::wire`) says
//! what they do, so one more hour or speed is a row in each file:
//! - `day.speed` (a choice): the clock runs at the speed of that index;
//! - `day.<name>` (a button): forward to the next time it is that hour, as the AI lab does, and every thing lying about in the
//!   level is fresh again and back where it belongs ([`Refill`]): nothing else refills a cup. One somebody is at waits
//!   until it is put down; one in the player's hands stays there.

use std::collections::BTreeSet;

use bevy::prelude::*;
use mw_ai::lab::LabDay;
use mw_walkers_bevy::activity::{Filled, LifeProps, WalkerActivity};
use mw_walkers_bevy::walkers::Walker;
use sf_coords::WorldTransform;
use sf_interaction_bevy::Homes;
use sf_physics_bevy::sf_physics::BodyId;
use sf_physics_bevy::{Holder, ItemPivot, Physics, PhysicsStreaming};
use sf_scenekit_bevy::sf_scenekit::{Bind, KitValue};
use sf_scenekit_bevy::{ActiveKit, KitAppExt};
use sf_sky_bevy::GameClock;
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::WorldOverlay;

use super::ai_lab::skip_to_hour;

/// The choice of the clock's speed.
const SPEED: &str = "day.speed";
/// The hours' actions: this and the hour's name.
const HOUR: &str = "day.";

/// The level's hours and speeds.
#[derive(Resource, Clone, Debug, Default)]
pub struct Day(pub LabDay);

/// The things still to be put back fresh, in this worldspace.
#[derive(Resource, Debug)]
pub struct Refill {
    worldspace: WorldspaceId,
    waiting: BTreeSet<PlacementId>,
}

/// Registers the `day.*` actions the level's kit names (none: nothing); after `kit::add`.
pub fn add(app: &mut App, worldspace: &WorldspaceId) {
    let Some(kit) = app.world().get_resource::<ActiveKit>() else { return };
    let action = |r: &sf_scenekit_bevy::sf_scenekit::Row| if let Ok(Bind::Action(a)) = r.bind() { Some(a.to_owned()) } else { None };
    let actions: BTreeSet<String> = kit.kit.rows().filter_map(action).filter(|a| a.starts_with(HOUR)).collect();
    if actions.is_empty() {
        return;
    }
    app.insert_resource(Refill { worldspace: worldspace.clone(), waiting: BTreeSet::new() })
        .add_systems(Update, due.pipe(put_back).run_if(|r: Res<Refill>| !r.waiting.is_empty()));
    for id in actions {
        if id == SPEED {
            app.kit_action(SPEED, |world, value| set_speed(world, value.as_ref()));
            app.kit_value(SPEED, |world| {
                let at = world.get_resource::<GameClock>()?.time_scale;
                world.get_resource::<Day>()?.0.speeds.iter().position(|s| s.to_bits() == at.to_bits()).map(KitValue::Index)
            });
        } else {
            let name = id[HOUR.len()..].to_owned();
            app.kit_action(&id, move |world, _| go_to(world, &name));
        }
    }
}

fn set_speed(world: &mut World, value: Option<&KitValue>) -> String {
    let speeds = world.get_resource::<Day>().map(|d| d.0.speeds.clone()).unwrap_or_default();
    let speed = if let Some(KitValue::Index(i)) = value { speeds.get(*i).copied() } else { None };
    let (Some(speed), Some(mut clock)) = (speed, world.get_resource_mut::<GameClock>()) else { return "no such day speed".to_owned() };
    clock.time_scale = speed;
    clock.paused = false;
    format!("The day runs {speed} times as fast as real time")
}

fn go_to(world: &mut World, name: &str) -> String {
    let Some(hour) = world.get_resource::<Day>().and_then(|d| d.0.hours.get(name).copied()) else { return format!("the level names no hour {name:?}") };
    let said = skip_to_hour(world, hour);
    let mut things = world.query::<&ItemPivot>();
    let ws = world.resource::<Refill>().worldspace.clone();
    let waiting = things.iter(world).filter(|p| p.worldspace == ws).map(|p| p.id).collect();
    world.resource_mut::<Refill>().waiting = waiting;
    said
}

/// A thing, its body, and where it goes; `None`: it is there (never woken: a lantern hangs because it sleeps).
type Due = (PlacementId, BodyId, Option<WorldTransform>);

/// What may be put back now: a thing nobody holds and nobody's activity has. What the player holds waits no more.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn due(
    mut refill: ResMut<Refill>,
    homes: Homes,
    (streaming, physics): (Option<Res<PhysicsStreaming>>, Option<Res<Physics>>),
    things: Query<(Entity, &ItemPivot)>,
    (holders, running): (Query<(&Holder, Has<Walker>)>, Query<&WalkerActivity>),
) -> Vec<Due> {
    let (Some(streaming), Some(physics)) = (streaming, physics) else { return Vec::new() };
    let Refill { worldspace, waiting } = &mut *refill;
    let mut out = Vec::new();
    waiting.retain(|id| {
        let Some((entity, body)) = things.iter().find(|(_, p)| p.id == *id).and_then(|(e, _)| Some((e, streaming.body(worldspace, *id)?))) else { return false };
        if let Some((_, npc)) = holders.iter().find(|(h, _)| h.carrier.held() == Some(body)) {
            return npc;
        }
        if running.iter().any(|a| a.filled().contains(&Filled::Prop(entity))) {
            return true;
        }
        let now = physics.worlds.get(worldspace).and_then(|w| w.pose(body));
        let away = |home: &WorldTransform| now.is_some_and(|n| n.pos.delta_f32(home.pos).length() > homes.near_m());
        out.push((*id, body, homes.item(worldspace, *id).filter(away)));
        false
    });
    out
}

/// Each back where it belongs, at rest, its quantities forgotten (the next start fills it).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn put_back(
    In(due): In<Vec<Due>>,
    refill: Res<Refill>,
    mut physics: ResMut<Physics>,
    mut life: ResMut<LifeProps>,
    overlay: Option<Res<WorldOverlay>>,
) {
    for (id, body, home) in &due {
        if let (Some(home), Some(w)) = (home, physics.worlds.get_mut(&refill.worldspace)) {
            w.set_pose(*body, *home);
            w.set_velocity(*body, Vec3::ZERO, Vec3::ZERO);
            w.wake(*body);
        }
        life.forget(overlay.as_deref(), *id);
    }
    if !due.is_empty() {
        info!("level day: {} things fresh and back in their places, {} still in use", due.len(), refill.waiting.len());
    }
}
