//! "I am stuck" of the pause menu (BG-421): the player's body goes to the nearest free ground (`sf_nav_bevy::free_place`: the
//! navmesh's, on an open way from where it is, with room for it). None there: where it last stood, if that is not here, else
//! where the player came in, as after a fall ([`crate::guard_fall`]). Not while dead or with a fight on (the menu's entry is
//! grey then, `mw_exterior_bevy::pause_menu`).

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use sf_action_bevy::ActionBody;
use sf_nav::QueryFilter;
use sf_nav_bevy::{FreePlaceSettings, NavMeshes, StuckBody, WalkMesh, nearest_free_place};
use sf_physics::Layer;
use sf_physics_bevy::Physics;
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_world_bevy::ActiveWorldspace;

/// Marks a dead player, for the menu that offers the way out.
pub use sf_death_bevy::Dead;

use crate::{ArrivalSpot, PlayerBody, PlayerMode, await_ground, guard_fall, put_back};

/// The player asked to be freed.
#[derive(Message, Clone, Copy, Debug, Default)]
pub struct FreePlayer;

/// What a body needs room from: the fixed world, items that block, people. The ground is the casts' matter.
const SOLID: Layer = Layer::STATIC.union(Layer::PROP).union(Layer::CHARACTER);

pub(crate) fn add(app: &mut App) {
    app.add_message::<FreePlayer>();
    sf_nav_bevy::free_place::add(app);
    app.add_systems(Update, free_player.after(guard_fall).before(await_ground::<Physics>).run_if(on_message::<FreePlayer>));
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub(crate) fn free_player(
    mut commands: Commands,
    mut asked: MessageReader<FreePlayer>,
    mode: Res<PlayerMode>,
    spot: Res<ArrivalSpot>,
    physics: Res<Physics>,
    active: Res<ActiveWorldspace>,
    meshes: Option<Res<NavMeshes>>,
    settings: Res<FreePlaceSettings>,
    mut bodies: Query<&mut ActionBody, (With<PlayerBody>, Without<Dead>)>,
    (toasts, localizer): (Option<ResMut<Toasts>>, Option<Res<UiLocalizer>>),
) {
    if asked.read().count() == 0 {
        return;
    }
    let Some(entity) = mode.body else { return };
    let Ok(mut body) = bodies.get_mut(entity) else { return };
    let Some((space, world)) = active.0.as_ref().and_then(|ws| Some((ws, physics.world(ws)?))) else { return };
    let feet = body.loco.position;
    let yaw = body.loco.motion.yaw;
    let own = world.probe(SOLID);
    let blocked = |middle, radius, half| own.capsule_overlaps(middle, radius, half);
    let stuck = StuckBody { feet, params: &body.params, probe: &*physics, blocked: &blocked };
    let filter = QueryFilter::for_class(&mw_walkers_bevy::nav::areas(), mw_walkers_bevy::nav::HUMANOID);
    let mesh = meshes.as_deref().map(|m| WalkMesh { nav: &*m.0, class: mw_walkers_bevy::nav::HUMANOID, filter: &filter });
    let elsewhere = |at: &sf_coords::WorldPos| feet.delta_f32(*at).length() >= settings.least_m && stuck.fits(*at);
    let to = nearest_free_place(&stuck, space, mesh, &settings)
        .map(|at| (at, yaw))
        .or_else(|| mode.last_ground.filter(elsewhere).map(|at| (at, yaw)))
        .or_else(|| spot.0.filter(|(at, _)| elsewhere(at)));
    if let Some(to) = to {
        info!("player: stuck at {:.1?} in {}; to {:.1?}", feet.to_f64(), space.as_str(), to.0.to_f64());
        put_back(&mut commands, entity, &mut body, to);
        return;
    }
    warn!("player: stuck at {:.1?} in {}, and no free place found", feet.to_f64(), space.as_str());
    if let (Some(mut toasts), Some(localizer)) = (toasts, localizer) {
        toasts.push(localizer.0.format("stuck-no-place", None).into_owned().as_str());
    }
}
