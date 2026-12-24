//! How the test player gets somewhere in one step (`travel: Jump`): the travel a door asks for ([`StartTravel`]), so cells load, scripts
//! run and followers come.
//!
//! A name is a person's or thing's record, `ref:<content file>#<index>` (one reference), `door:<worldspace>` (behind a door to it), or `front:<worldspace>` (before
//! that door, on the side it is opened from).
//! Who is loaded where the player is counts as they stand; else the overlay (moved, brought by a script), else the world index, which
//! is read whole once, at the first name that needs it.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{OnceLock, PoisonError};

use bevy_ecs::prelude::*;
use bevy_transform::components::GlobalTransform;
use glam::{DVec3, EulerRot, Quat, Vec3};
use mw_game_core::doors::{ARRIVAL_EYE_M, DoorUser};
use sf_action_bevy::{ActionBody, PlayerControls};
use sf_coords::WorldPos;
use sf_physics_bevy::PhysicsStreaming;
use sf_playtest::Spot;
use sf_playtest_bevy::Jumps;
use sf_world::{CellDirectory, IndexPage, Location, PlacementClass, PlacementId, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, DoorLinks, FadeTransition, StartTravel, Streaming, WorldIndexSource, WorldOverlay, WorldspaceRecords, WorldspaceRegistry};

use crate::{DOOR, FRONT, locked};
use crate::rule::fell;

/// The ground around a place that must be there before a free spot is looked for, m.
const AROUND_M: f32 = 4.0; // tunables: const (farther than any `near` of a talk)

pub(crate) const JUMPS: Jumps = Jumps { find, here, loaded, waits, go };

type Placed = (PlacementId, WorldspaceId, DVec3);

/// Everything placed but the statics, by record.
#[derive(Resource, Default)]
pub(crate) struct Index(OnceLock<HashMap<String, Vec<Placed>>>);

fn read(world: &World) -> HashMap<String, Vec<Placed>> {
    let mut all: HashMap<String, Vec<Placed>> = HashMap::new();
    let (Some(source), Some(spaces)) = (world.get_resource::<WorldIndexSource>(), world.get_resource::<WorldspaceRecords>()) else { return all };
    for ws in spaces.0.keys() {
        let Some(directory) = source.0.directory(ws).ok().flatten().and_then(|b| CellDirectory::from_bytes(&b).ok()) else { continue };
        for page in &directory.pages {
            let Some(page) = source.0.page(ws, page.page).ok().flatten().and_then(|b| IndexPage::from_bytes(&b).ok()) else { continue };
            for p in page.cells.iter().flat_map(|c| &c.placements).map(|p| &p.placement).filter(|p| p.class != PlacementClass::Static) {
                all.entry(p.base.id.as_str().to_owned()).or_default().push((p.id, ws.clone(), p.transform.pos.to_f64()));
            }
        }
    }
    all
}

fn active(world: &World) -> Option<&WorldspaceId> {
    world.get_resource::<ActiveWorldspace>()?.0.as_ref()
}

fn here(world: &World) -> String {
    active(world).map_or_else(String::new, |w| w.as_str().to_owned())
}

/// The nearest body of this name in the player's worldspace, and the way to it: others are loaded too, behind doors, over the same ground. The living
/// come first; `living`: only they count.
pub(crate) fn nearest(world: &World, name: &str, living: bool) -> Option<(Entity, Vec3)> {
    let root = world.get_resource::<WorldspaceRegistry>()?.get(active(world)?)?.root;
    let mut player = world.try_query_filtered::<&GlobalTransform, With<PlayerControls>>()?;
    let from = player.iter(world).next()?.translation();
    let mut named = world.try_query::<(Entity, &Name, &GlobalTransform)>()?;
    let inside = |e: Entity| std::iter::successors(Some(e), |e| world.get::<ChildOf>(*e).map(ChildOf::parent)).any(|e| e == root);
    let there = named.iter(world).filter(|(e, n, _)| n.as_str() == name && inside(*e)).map(|(e, _, at)| (fell(world, e), e, at.translation() - from));
    let first = there.filter(|(dead, ..)| !(living && *dead)).min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.length().total_cmp(&b.2.length())));
    first.map(|(_, e, to)| (e, to))
}

pub(crate) fn find(world: &World, name: &str) -> Option<Spot> {
    let mut players = world.try_query_filtered::<&ActionBody, With<PlayerControls>>()?;
    let me = players.iter(world).next()?.loco.position.to_f64();
    let spot = |ws: &WorldspaceId, at: DVec3| Spot { space: ws.as_str().to_owned(), at, yaw: None };
    let front = name.strip_prefix(FRONT);
    if let Some(to) = front.or_else(|| name.strip_prefix(DOOR)) {
        // From here the nearest door there, a locked one last; else any, the first of the content.
        let links = &world.get_resource::<DoorLinks>()?.0;
        let doors = || links.iter().flat_map(sf_world::DoorLink::exits);
        let far = |from: &sf_world::LinkEnd| if Some(&from.worldspace) == active(world) { from.frame.pos.to_f64().distance(me) } else { f64::INFINITY };
        let key = |from: &sf_world::LinkEnd| (far(from) == f64::INFINITY, locked(world, from), far(from));
        let (from, end) = doors().filter(|(_, end)| end.worldspace.as_str() == to).min_by(|a, b| key(a.0).partial_cmp(&key(b.0)).unwrap_or(Ordering::Equal))?;
        if front.is_some() {
            // Where one stands who comes out of it, turned round to it: the door's own place is in the wall, and either side of that is as near.
            if doors().any(|(back, out)| std::ptr::eq(back, end) && std::ptr::eq(out, from)) {
                let (feet, door) = (from.arrival.pos.to_f64(), from.frame.pos.to_f64());
                let to = (door - feet).as_vec3();
                return Some(Spot { yaw: Some(to.x.atan2(to.z)), ..spot(&from.worldspace, feet) });
            }
            return Some(spot(&from.worldspace, from.frame.pos.to_f64()));
        }
        // As `mw_doors_bevy::arrival_rotation`: the marker's heading, level. A camera looks along -Z, a body along +Z.
        let yaw = end.arrival.rotation.to_euler(EulerRot::XZY).2 + std::f32::consts::PI;
        return Some(Spot { yaw: Some(yaw), ..spot(&end.worldspace, end.arrival.pos.to_f64()) });
    }
    if let Some((_, to)) = nearest(world, name, false) {
        return Some(spot(active(world)?, me + to.as_dvec3()));
    }
    let reference = name.strip_prefix("ref:").and_then(|r| r.rsplit_once('#')).and_then(|(file, i)| Some(mw_world::ids::placement_id(file, i.parse().ok()?)));
    let overlay = world.get_resource::<WorldOverlay>().map(|o| o.0.read().unwrap_or_else(PoisonError::into_inner));
    let index = world.get_resource::<Index>()?.0.get_or_init(|| read(world));
    let mut placed: Vec<Placed> = match reference {
        Some(id) => index.values().flatten().filter(|p| p.0 == id).cloned().collect(),
        None => index.get(name).cloned().unwrap_or_default(),
    };
    if let Some(overlay) = &overlay {
        placed.retain(|p| !overlay.is_removed(p.0) && !overlay.is_disabled(p.0));
        for p in &mut placed {
            if let Some((ws, now)) = overlay.placed(p.0) {
                (p.1, p.2) = (ws.clone(), now.transform.pos.to_f64());
            }
        }
    }
    let far = |p: &Placed| if Some(&p.1) == active(world) { p.2.distance(me) } else { f64::INFINITY };
    // Two as far, or both elsewhere: always the same one.
    placed.iter().min_by(|a, b| far(a).total_cmp(&far(b)).then_with(|| (&a.1, a.0).cmp(&(&b.1, b.0)))).map(|(_, ws, at)| spot(ws, *at))
}

fn loaded(world: &World, at: DVec3) -> bool {
    let (Some(streaming), Some(ws)) = (world.get_resource::<Streaming>(), active(world)) else { return true };
    let (scheduler, at) = (streaming.scheduler(), WorldPos::from_f64(at));
    let solid = world.get_resource::<PhysicsStreaming>().is_none_or(|p| !p.collision_loading(Some(scheduler), ws, at, AROUND_M));
    streaming.has_directory(ws) && scheduler.arrival_ready(ws, at, AROUND_M) && solid
}

/// The fade is over once the place is ready: it holds the black for cells, ground and followers.
fn waits(world: &World) -> Option<String> {
    let fade = world.get_resource::<FadeTransition>().filter(|f| f.is_active())?;
    Some(if fade.is_holding() { format!("the place to load: {}", here(world)) } else { "the fade".to_owned() })
}

fn go(world: &mut World, spot: &Spot) {
    let Some(traveler) = world.query_filtered::<Entity, With<DoorUser>>().iter(world).next() else { return };
    let to = Location::new(WorldspaceId::new(&spot.space), WorldPos::from_f64(spot.at).offset(Vec3::Y * ARRIVAL_EYE_M));
    let rotation = Quat::from_rotation_y(spot.yaw.unwrap_or_default() + std::f32::consts::PI);
    world.write_message(StartTravel { traveler, to, rotation, reload: false, party: true });
}
