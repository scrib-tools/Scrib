//! What a click with the dev console open selects in the game (BG-107; `superfargoth/docs/specs/console.md` "Pick and
//! inspect"). Outfits and cooked models are uploaded for rendering only, so the console's own mesh cast cannot see them:
//! this picker sends the click's ray through what the player's focus meets ([`Aimable`]), far and through the cursor, and
//! names the entity that stands for it. Unlike the focus, the ground blocks it: what is behind a hill is not clicked.
//!
//! - **An actor**: the entity with its `CharacterPlacement` (and `AiActor`: `ai.use`, `ai.sendto`). Not the player.
//! - **A streamed thing**: the entity its class is found by when a script hides it
//!   ([`mw_walkers_bevy::hidden::HiddenClasses`]). A static is drawn without one: its record and placement are named.
//! - **A level's own object**: its mesh ([`BodyVisual`], or the `PhysicsBody` of a loose one).

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use bevy_shape::Ray3d;
use bevy_transform::components::GlobalTransform;
use mw_walkers_bevy::hidden::HiddenClasses;
use sf_console_bevy::sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_console_bevy::{ConsoleAppExt, PickHit};
use sf_physics::{BodyId, Layer};
use sf_physics_bevy::PhysicsBody;
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::WorldPosOf;

use sf_interaction_bevy::aim::{self, AIM_LAYERS, Met};

use crate::{Aimable, LastOwner};

/// `console.pick.reach_m`: how far from the camera a click with the console open selects.
pub const REACH_M: Def<f32> = def!(float "console.pick.reach_m" = 300.0)
    .range(1.0, 5000.0)
    .unit(Unit::Meters)
    .help("How far from the camera a click with the console open selects a person or an object")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

pub const TUNABLES: &[&dyn AnyDef] = &[&REACH_M];

/// This entity shows the body `id`, which nothing else says: a fixed body no placement owns (a level's own object).
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct BodyVisual {
    pub worldspace: WorldspaceId,
    pub id: BodyId,
}

pub(crate) fn add(app: &mut App) {
    app.register_tunables(TUNABLES).add_console_picker(pick);
}

/// What the click met.
struct Clicked {
    distance: f32,
    placement: Option<PlacementId>,
    record: Option<String>,
    /// The entity of a body that belongs to no placement, or whose placement has none.
    visual: Option<Entity>,
}

/// The picker (module docs).
fn pick(In(ray): In<Ray3d>, world: &mut World) -> Option<PickHit> {
    let clicked = world.run_system_cached_with(cast, ray).unwrap_or_else(|e| {
        warn!("console click: {e}");
        None
    })?;
    let finders = world.get_resource::<HiddenClasses>().cloned().unwrap_or_default();
    let root = clicked.placement.and_then(|id| finders.0.iter().find_map(|(_, find)| find(world, id)));
    let label = clicked.record.zip(clicked.placement).map(|(record, id)| format!("{record}, placement {:032x}", id.0));
    Some(PickHit { entity: root.or(clicked.visual), distance: clicked.distance, label })
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn cast(
    In(ray): In<Ray3d>,
    tunables: Option<Res<Tunables>>,
    cams: Query<(Entity, &GlobalTransform), With<mw_doors_bevy::DoorUser>>,
    positions: WorldPosOf,
    aimable: Aimable,
    loose: Query<(Entity, &PhysicsBody)>,
    fixed: Query<(Entity, &BodyVisual)>,
) -> Option<Clicked> {
    // Render space hangs on the floating origin: the ray's start is measured from the camera, whose place in the world is known.
    let (cam, eye) = cams.single().ok()?;
    let mut here = positions.location(cam)?;
    here.pos = here.pos.offset(ray.origin - eye.translation());
    let reach = tunables.and_then(|t| t.id_of(&REACH_M).ok().map(|id| t.read(id))).unwrap_or(REACH_M.default_value());
    let (shapes, _) = aimable.actor_shapes(&here, reach + 2.0);
    let ws = &here.worldspace;
    let (met, distance) = aim::first_met(aimable.physics.world(ws), AIM_LAYERS | Layer::TERRAIN, here.pos, *ray.direction, reach, &shapes)?;
    let (handle, visual) = match met {
        Met::Character(handle) => (Some(handle), None),
        Met::Body(body) => {
            let visual = loose.iter().find(|(_, b)| b.id == body && b.worldspace == *ws).map(|(e, _)| e);
            let visual = visual.or_else(|| fixed.iter().find(|(_, b)| b.id == body && b.worldspace == *ws).map(|(e, _)| e));
            (aimable.owner(ws, body, &mut LastOwner::default(), || {}), visual)
        }
    };
    let placement = handle.map(|h| PlacementId(h.0));
    let listed = placement.and_then(|id| aimable.listed.of(ws, id)).map(|b| b.record.clone());
    let record = listed.or_else(|| handle.and_then(|h| aimable.placements.loaded.get(&h)).map(|p| p.record.clone()));
    Some(Clicked { distance, placement, record, visual })
}
