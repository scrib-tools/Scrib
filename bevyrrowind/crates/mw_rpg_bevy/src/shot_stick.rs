//! What a shot leaves in the world it hit (combat-delivery.md "C8a, first slice", "Stick"): one ordinary item placement at
//! its flight angle, which the normal prompt takes.
//!
//! - **Switch**: `mw.combat.ranged.stick.enabled`, and `mw.combat.ranged.enabled` with it. Off: the arrow is gone, as before.
//! - **What is left**: the projectile record's `impact` ([`sf_combat::stuck`]). [`crate::shot::land`] queues what stays
//!   ([`Stopping::stop`]); [`stick`] places it, and only runs while something is queued.
//! - **The piece** is the one that was shot: its condition, charge and other properties lie with it ([`LooseItem`]). One whose
//!   properties a loose item cannot carry breaks.
//! - **Tip**: the front bound of the model's body shape, read on the task pool, once a model; the shot waits for it. Without a
//!   shape nobody could take it, so it breaks.
//! - **Lies as** a placement without a `physics` blob, asleep where it is until something touches it, or one that falls. Both count as
//!   small ([`SMALL_STATE_OWNER`]): feet and later shots pass them. Not owned by anybody, and `Ephemeral` like a spill.
//! - **Cap**: `mw.combat.ranged.stick.max` over all places, by the number in the [`MARK`] blob, so it survives a load. One whose
//!   entity is still to come (its model or its cell loads) is not removed before it is there: it would come back as a ghost.
//! - **Clear** (another place, a load): what is queued is gone, as the flights are.

use std::collections::BTreeMap;
use std::sync::PoisonError;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::info;
use bevy_tasks::{AsyncComputeTaskPool, Task, block_on};
use bevy_transform::components::Transform;
use mw_combat::ranged;
use mw_interaction::{LooseItem, spill_draw};
use mw_player_bevy::combat::CombatTuning;
use sf_combat::projectile::{Ended, Impacts};
use sf_combat::stuck::{Rest, over_cap};
use sf_controller::{SurfaceId, SurfaceNames};
use sf_controller_bevy::Surfaces;
use sf_coords::WorldTransform;
use sf_physics_bevy::{PhysicsBodySource, SMALL_STATE_OWNER};
use sf_records::RecordId;
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{PlacementId, PlacementOverlay, ResetClass, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, OverlayReset, Streaming, WorldOverlay};

use crate::breakable::{lay_loose, place_loose, remove_broken, spawn_live};
use crate::inventory::ItemRecords;

/// The overlay owner of a shot's mark: its number, `u64` LE, one more than the highest in the world.
// content: code (save format word)
pub(crate) const MARK: &str = "mw.shot";

/// The live values of `mw.combat.ranged.stick.*`.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StickSettings {
    pub enabled: bool,
    pub max: u32,
}

impl Default for StickSettings {
    fn default() -> Self {
        Self { enabled: ranged::STICK_ENABLED.default_value(), max: ranged::STICK_MAX.default_value() }
    }
}

/// What a shot carries for where it ends ([`crate::shot::Flying`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Spent {
    /// Its projectile record's.
    pub impact: Impacts,
    /// Of the flying sphere, m.
    pub radius: f32,
    /// The piece that was shot; `None`: it breaks, for it says something a loose item cannot.
    pub piece: Option<LooseItem>,
}

/// A shot that stays, on its way to its placement.
#[derive(Clone, Debug)]
struct Stopped {
    ammo: RecordId,
    piece: LooseItem,
    rest: Rest,
    worldspace: WorldspaceId,
}

/// How far a model reaches ahead of its origin.
enum Front {
    Loading(Task<Option<f32>>),
    Meters(f32),
    /// It has no body.
    NoBody,
}

/// The shots that wait for [`stick`] (host state, not saved: a load clears them as it does the flights).
#[derive(Resource, Default)]
pub struct StoppedShots {
    queue: Vec<Stopped>,
    /// More lie in the world than may, and could not go yet.
    over: bool,
    /// By model path.
    fronts: BTreeMap<String, Front>,
}

impl StoppedShots {
    /// Whether [`stick`] has something to do.
    #[must_use]
    pub fn waits(&self) -> bool {
        self.over || !self.queue.is_empty()
    }
}

pub(crate) fn add(app: &mut App) {
    app.init_resource::<StickSettings>().init_resource::<StoppedShots>().add_systems(
        FixedUpdate,
        stick.after(crate::shot::land).run_if(|stopped: Res<StoppedShots>| stopped.waits()),
    );
    let _ = app.add_tunable(&ranged::STICK_ENABLED).bind_resource(|s: &mut StickSettings, v| s.enabled = v);
    let _ = app.add_tunable(&ranged::STICK_MAX).bind_resource(|s: &mut StickSettings, v| s.max = v);
}

/// Both switches are on.
fn on(settings: StickSettings, tuning: Option<&CombatTuning>) -> bool {
    settings.enabled && tuning.is_some_and(|t| t.ranged)
}

/// What [`crate::shot::land`] hands a shot over with.
#[derive(SystemParam)]
pub(crate) struct Stopping<'w> {
    settings: Res<'w, StickSettings>,
    tuning: Option<Res<'w, CombatTuning>>,
    surfaces: Option<Res<'w, Surfaces>>,
    active: Option<Res<'w, ActiveWorldspace>>,
    stopped: ResMut<'w, StoppedShots>,
}

impl Stopping<'_> {
    /// Every shot on its way is gone.
    pub(crate) fn clear(&mut self) {
        if self.stopped.waits() {
            self.stopped.queue.clear();
        }
    }

    /// The shot of `ammo` `ended`: if the world keeps it, it is placed next.
    pub(crate) fn stop(&mut self, ammo: &RecordId, spent: Spent, ended: &Ended) {
        if !on(*self.settings, self.tuning.as_deref()) {
            return;
        }
        let surface = self.surfaces.as_ref().map_or(SurfaceNames::DEFAULT, |s| s.0.name(SurfaceId(ended.surface)));
        let Some(rest) = Rest::of(&spent.impact, ended, spent.radius, surface, spill_draw(ended.token, 0, 0)) else { return };
        let (Some(piece), Some(worldspace)) = (spent.piece, self.active.as_ref().and_then(|a| a.0.clone())) else { return };
        self.stopped.queue.push(Stopped { ammo: ammo.clone(), piece, rest, worldspace });
    }
}

/// Places the queued shots whose model is measured, then removes the first ones over the cap (module docs).
pub(crate) fn stick(world: &mut World) {
    let settings = *world.resource::<StickSettings>();
    let mut stopped = std::mem::take(&mut *world.resource_mut::<StoppedShots>());
    if on(settings, world.get_resource::<CombatTuning>()) {
        let max = settings.max as usize;
        stopped.queue.retain(|shot| max > 0 && !place(world, &mut stopped.fronts, shot));
        stopped.over = remove_first(world, max);
    } else {
        stopped.queue.clear();
        stopped.over = false;
    }
    *world.resource_mut::<StoppedShots>() = stopped;
}

/// `shot` is in the world, or broken for want of something; `false`: its model is not measured yet.
fn place(world: &mut World, fronts: &mut BTreeMap<String, Front>, shot: &Stopped) -> bool {
    let (Some(db), Some(bodies), Some(overlay)) =
        (world.get_resource::<ItemRecords>().map(|r| r.0.clone()), world.get_resource::<PhysicsBodySource>(), world.get_resource::<WorldOverlay>())
    else {
        return true;
    };
    let Some(model) = mw_world::source::resolve_base(&db, shot.ammo.as_str()).and_then(|b| sf_vfs::VfsPath::new(&b.model?).ok()) else { return true };
    let front = match front_of(fronts, bodies, model.as_str()) {
        Front::Loading(_) => return false,
        Front::NoBody => {
            info!("shot: {} breaks: {model} has no body, so it could not be taken", shot.ammo);
            return true;
        }
        Front::Meters(front) => *front,
    };
    let mut facing = Transform::IDENTITY;
    crate::flight_look::face(&mut facing, shot.rest.dir);
    let transform = WorldTransform { pos: shot.rest.origin(front), rotation: facing.rotation, ..WorldTransform::IDENTITY };
    let put = if shot.rest.stuck { lay_loose } else { place_loose };
    let placement = {
        let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
        let number = marks(&overlay).map(|(n, _)| n).max().map_or(0, |n| n + 1);
        let Some(placement) = put(&mut overlay, &db, &shot.worldspace, &shot.ammo, &shot.piece, transform) else { return true };
        overlay.set_state(placement.id, SMALL_STATE_OWNER, Vec::new());
        overlay.set_state(placement.id, MARK, number.to_le_bytes().to_vec());
        if let Some(reset) = world.get_resource::<OverlayReset>() {
            reset.stamp(&mut overlay, placement.id, ResetClass::Ephemeral);
        }
        placement
    };
    info!("shot: {} {} as {:032x}", shot.ammo, if shot.rest.stuck { "sticks" } else { "falls" }, placement.id.0);
    spawn_live(world, &shot.worldspace, vec![placement]);
    true
}

/// [`Front`] of `model` as far as it is known now; the first time asks for it.
fn front_of<'a>(fronts: &'a mut BTreeMap<String, Front>, bodies: &PhysicsBodySource, model: &str) -> &'a Front {
    let front = fronts.entry(model.to_owned()).or_insert_with(|| {
        let (loader, model) = (bodies.loader.clone(), model.to_owned());
        // Models face -Z (`crate::flight_look`).
        Front::Loading(AsyncComputeTaskPool::get().spawn(async move { loader(&model).map(|shape| -shape.aabb[0][2]) }))
    });
    if let Front::Loading(task) = front
        && task.is_finished()
    {
        *front = block_on(task).map_or(Front::NoBody, Front::Meters);
    }
    front
}

/// The shots in the world, by number.
fn marks(overlay: &PlacementOverlay) -> impl Iterator<Item = (u64, PlacementId)> {
    overlay.states_of(MARK).filter_map(|(id, blob)| Some((u64::from_le_bytes(blob.try_into().ok()?), id)))
}

/// Removes the first shots over `max`. Whether some could not go yet.
fn remove_first(world: &mut World, max: usize) -> bool {
    let Some(overlay) = world.get_resource::<WorldOverlay>() else { return false };
    let excess = {
        let overlay = overlay.0.read().unwrap_or_else(PoisonError::into_inner);
        let streaming = world.get_resource::<Streaming>();
        over_cap(marks(&overlay).collect(), max, |id| {
            streaming.is_some_and(|s| {
                let loads = |(ws, p): (&WorldspaceId, &sf_world::Placement)| s.in_flight(ws, s.partition(ws).cell_of(p.transform.pos));
                s.is_pending_spawn(id) || overlay.placed(id).is_some_and(loads)
            })
        })
    };
    for id in excess.go {
        remove_broken(world, id);
    }
    excess.waits
}

#[cfg(test)]
#[path = "shot_stick_tests.rs"]
mod tests;
