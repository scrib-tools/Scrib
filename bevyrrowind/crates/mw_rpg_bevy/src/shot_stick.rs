//! What a shot leaves in the world it hit (combat-delivery.md "C8a, first slice", "Stick"): one ordinary item placement at
//! its flight angle, which the normal prompt takes.
//!
//! - **Switch**: `mw.combat.ranged.stick.enabled`, and `mw.combat.ranged.enabled` with it. Off: the arrow is gone, as before.
//! - **What is left**: the projectile record's `impact` ([`sf_combat::stuck`]). [`crate::shot::land`] queues what stays
//!   ([`Stopping::stop`]); [`stick`] places it, and only runs while something is queued.
//! - **The piece** is the one that was shot: its condition, charge and other properties lie with it ([`LooseItem`]). One whose
//!   properties a loose item cannot carry breaks.
//! - **Tip**: the front bound of the model's body shape (its box also says how far off the wall a bounce starts), read on the task pool, once a model; the shot waits for it. Without a
//!   shape nobody could take it, so it breaks.
//! - **Lies as** a placement without a `physics` blob, asleep where it is until something touches it, or one that falls, or one that
//!   leaves the wall with the velocity and spin of its bounce ([`ItemMotion`]): from there it is physics' own. All count as small ([`SMALL_STATE_OWNER`]): feet and later shots pass them. Not owned by anybody, and `Ephemeral` like a spill.
//! - **On what moves**: with `mw.combat.ranged.stick.movers.enabled` what sticks in a placement rides it ([`sf_physics_bevy::Ride`]): it
//!   goes along with a door or a crate, and falls when that is gone. Its place is told from where the thing was on the tick of the hit,
//!   for the item can come later. Any placement carries one, also a wall: it may break. Off, or in a mover that is no placement: it falls.
//! - **Kept**: what the player would miss (the spill's own question, [`missed`]) lies with no reset stamp and no [`MARK`]: neither time
//!   nor the cap takes it.
//! - **Cap**: `mw.combat.ranged.stick.max` over all places, by the number in the [`MARK`] blob, so it survives a load. One whose
//!   entity is still to come (its model or its cell loads) is not removed before it is there: it would come back as a ghost.
//! - **Hand-over**: the arrow drawn in the air stays until the item is drawn ([`HeldLooks`]), at most `mw.combat.ranged.stick.handoff_s`
//!   once it is placed. One that leaves nothing after all takes its look along on that tick.
//! - **Clear** (another place, a load): what is queued is gone, as the flights are, and every held look with it.

use std::collections::BTreeMap;
use std::sync::PoisonError;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::info;
use bevy_math::Vec3;
use bevy_tasks::{AsyncComputeTaskPool, Task, block_on};
use bevy_transform::components::Transform;
use mw_combat::ranged;
use mw_interaction::{LooseItem, spill_draw};
use mw_player_bevy::combat::CombatTuning;
use sf_action::ClockTime;
use sf_combat::projectile::{Ended, Impacts};
use sf_combat::stuck::{Leaves, Rest, over_cap};
use sf_controller::{SurfaceId, SurfaceNames};
use sf_controller_bevy::Surfaces;
use sf_coords::WorldTransform;
use sf_physics_bevy::sf_physics::BodyId;
use sf_physics_bevy::{ItemMotion, Physics, PhysicsBodySource, PhysicsStreaming, RIDES_STATE_OWNER, RideHost, SMALL_STATE_OWNER, STATE_OWNER};
use sf_records::{RecordDb, RecordId};
use sf_shots_bevy::look::{FlightLook, HeldLooks};
use sf_tunables_bevy::TunablesAppExt;
use sf_vfs::VfsPath;
use sf_world::{PlacementId, PlacementOverlay, ResetClass, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, OverlayReset, Streaming, WorldOverlay};

use crate::breakable::{lay_loose, loose_attrs, missed, remove_broken, spawn_live};
use crate::inventory::ItemRecords;
use crate::shot_body::BodyShots;

/// The overlay owner of a shot's mark: its number, `u64` LE, one more than the highest in the world.
// content: code (save format word)
pub(crate) const MARK: &str = "mw.shot";

/// The live values of `mw.combat.ranged.stick.*` (`bodies`: [`crate::shot_body`]).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct StickSettings {
    pub enabled: bool,
    pub bodies: bool,
    pub movers: bool,
    pub max: u32,
    pub handoff_s: f32,
}

impl StickSettings {
    /// How many ticks a look waits for its item; 0 only for no time at all.
    fn handoff(self) -> u32 {
        ClockTime::from_secs(self.handoff_s).0.div_ceil(ClockTime::TICK.0)
    }
}

impl Default for StickSettings {
    fn default() -> Self {
        Self {
            enabled: ranged::STICK_ENABLED.default_value(),
            bodies: ranged::STICK_BODIES.default_value(),
            movers: ranged::STICK_MOVERS.default_value(),
            max: ranged::STICK_MAX.default_value(),
            handoff_s: ranged::STICK_HANDOFF_S.default_value(),
        }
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
    /// Its flight's.
    token: u64,
    ammo: RecordId,
    piece: LooseItem,
    rest: Rest,
    /// What it sticks in, as that was at the hit.
    host: Option<RideHost>,
    worldspace: WorldspaceId,
}

/// How far a model reaches about its origin.
pub(crate) enum Front {
    Loading(Task<Option<[Vec3; 2]>>),
    /// From min to max.
    Fills([Vec3; 2]),
    /// It has no body.
    NoBody,
}

/// How far ahead of its origin a model of `bounds` reaches: models face -Z ([`sf_shots_bevy::look`]).
pub(crate) fn front(bounds: [Vec3; 2]) -> f32 {
    -bounds[0].z
}

/// What became of a shot on its way.
enum Fate {
    /// Its model is not measured yet.
    Waits,
    /// Broken for want of something.
    Breaks,
    Lies(PlacementId, WorldTransform),
}

/// The shots that wait for [`stick`] (host state, not saved: a load clears them as it does the flights).
#[derive(Resource, Default)]
pub struct StoppedShots {
    queue: Vec<Stopped>,
    /// More lie in the world than may, and could not go yet.
    over: bool,
}

/// The [`Front`]s asked for so far, by model path.
#[derive(Resource, Default)]
pub(crate) struct Fronts(BTreeMap<String, Front>);

impl Fronts {
    /// [`Front`] of `model` as far as it is known now; the first time asks for it.
    pub(crate) fn of(&mut self, bodies: &PhysicsBodySource, model: &str) -> &Front {
        let front = self.0.entry(model.to_owned()).or_insert_with(|| {
            let (loader, model) = (bodies.loader.clone(), model.to_owned());
            Front::Loading(AsyncComputeTaskPool::get().spawn(async move { loader(&model).map(|shape| shape.aabb.map(Vec3::from)) }))
        });
        if let Front::Loading(task) = front
            && task.is_finished()
        {
            *front = block_on(task).map_or(Front::NoBody, Front::Fills);
        }
        front
    }
}

/// The model of a piece of `ammo`, the one that lies in the world.
pub(crate) fn model_of(db: &RecordDb, ammo: &RecordId) -> Option<VfsPath> {
    VfsPath::new(&mw_world::source::resolve_base(db, ammo.as_str())?.model?).ok()
}

impl StoppedShots {
    /// Whether [`stick`] has something to do.
    #[must_use]
    pub fn waits(&self) -> bool {
        self.over || !self.queue.is_empty()
    }
}

pub(crate) fn add(app: &mut App) {
    sf_shots_bevy::look::add(app);
    crate::shot_body::add(app);
    app.init_resource::<StickSettings>().init_resource::<StoppedShots>().init_resource::<Fronts>().add_systems(
        FixedUpdate,
        stick.after(crate::shot::land).before(sf_shots_bevy::look::follow_flights).run_if(|stopped: Res<StoppedShots>| stopped.waits()),
    );
    let _ = app.add_tunable(&ranged::STICK_ENABLED).bind_resource(|s: &mut StickSettings, v| s.enabled = v);
    let _ = app.add_tunable(&ranged::STICK_BODIES).bind_resource(|s: &mut StickSettings, v| s.bodies = v);
    let _ = app.add_tunable(&ranged::STICK_MOVERS).bind_resource(|s: &mut StickSettings, v| s.movers = v);
    let _ = app.add_tunable(&ranged::STICK_MAX).bind_resource(|s: &mut StickSettings, v| s.max = v);
    let _ = app.add_tunable(&ranged::STICK_HANDOFF_S).bind_resource(|s: &mut StickSettings, v| s.handoff_s = v);
}

/// Both switches are on.
fn on(settings: StickSettings, tuning: Option<&CombatTuning>) -> bool {
    settings.enabled && tuning.is_some_and(|t| t.ranged)
}

/// What [`crate::shot::land`] hands a shot over with.
#[derive(SystemParam)]
pub(crate) struct Stopping<'w, 's> {
    settings: Res<'w, StickSettings>,
    tuning: Option<Res<'w, CombatTuning>>,
    surfaces: Option<Res<'w, Surfaces>>,
    active: Option<Res<'w, ActiveWorldspace>>,
    physics: Option<Res<'w, Physics>>,
    streamed: Option<Res<'w, PhysicsStreaming>>,
    overlay: Option<Res<'w, WorldOverlay>>,
    stopped: ResMut<'w, StoppedShots>,
    looks: Query<'w, 's, &'static FlightLook>,
    held: ResMut<'w, HeldLooks>,
    bodies: ResMut<'w, BodyShots>,
}

impl Stopping<'_, '_> {
    /// Every shot on its way is gone, and what is still seen of one that lies.
    pub(crate) fn clear(&mut self) {
        if self.stopped.waits() {
            self.stopped.queue.clear();
        }
        self.bodies.clear();
        self.held.clear();
    }

    /// The shot of `ammo` `ended` on a body: if that may keep it, its look stays until the hit is answered, and this is the token
    /// the hit needs for that ([`crate::shot_body`]).
    pub(crate) fn strike(&mut self, ammo: &RecordId, spent: Spent, ended: &Ended) -> Option<u64> {
        let on = self.settings.bodies && self.tuning.as_ref().is_some_and(|t| t.ranged);
        if !on || ended.touch.is_none_or(|t| t.depth_m <= 0.0) {
            return None;
        }
        self.held.hold(ended.token);
        self.bodies.strike(ended.token, ammo.clone(), spent.piece);
        Some(ended.token)
    }

    /// The shot of `ammo` `ended`: if the world keeps it, it is placed next.
    pub(crate) fn stop(&mut self, ammo: &RecordId, spent: Spent, ended: &Ended) {
        if !on(*self.settings, self.tuning.as_deref()) {
            return;
        }
        let surface = self.surfaces.as_ref().map_or(SurfaceNames::DEFAULT, |s| s.0.name(SurfaceId(ended.surface)));
        let worldspace = self.active.as_ref().and_then(|a| a.0.clone());
        let host = worldspace.as_ref().and_then(|ws| self.host(ws, ended));
        let Some(rest) = Rest::of(&spent.impact, ended, spent.radius, surface, spill_draw(ended.token, 0, 0), host.is_some()) else { return };
        let (Some(piece), Some(worldspace)) = (spent.piece, worldspace) else { return };
        if self.settings.handoff() > 0 && self.looks.iter().any(|l| l.token == ended.token) {
            self.held.hold(ended.token);
        }
        self.stopped.queue.push(Stopped { token: ended.token, ammo: ammo.clone(), piece, rest, host, worldspace });
    }

    /// The placement a shot that `ended` can ride.
    fn host(&self, worldspace: &WorldspaceId, ended: &Ended) -> Option<RideHost> {
        let body = BodyId::from_bits(ended.body.filter(|_| self.settings.movers)?);
        let overlay = self.overlay.as_ref()?.0.read().unwrap_or_else(PoisonError::into_inner);
        self.streamed.as_ref()?.host_of(self.physics.as_ref()?, &overlay, worldspace, body)
    }
}

/// Places the queued shots whose model is measured, then removes the first ones over the cap (module docs).
pub(crate) fn stick(world: &mut World) {
    let settings = *world.resource::<StickSettings>();
    let mut stopped = std::mem::take(&mut *world.resource_mut::<StoppedShots>());
    let mut fronts = std::mem::take(&mut *world.resource_mut::<Fronts>());
    if on(settings, world.get_resource::<CombatTuning>()) {
        let max = settings.max as usize;
        stopped.queue.retain(|shot| {
            let fate = place(world, &mut fronts, shot, max > 0);
            let mut held = world.resource_mut::<HeldLooks>();
            match fate {
                Fate::Waits => return true,
                Fate::Breaks => held.let_go(shot.token),
                Fate::Lies(id, at) => held.hand_over(shot.token, id, at.pos, at.rotation * Vec3::NEG_Z, settings.handoff()),
            }
            false
        });
        stopped.over = remove_first(world, max);
    } else {
        let mut held = world.resource_mut::<HeldLooks>();
        stopped.queue.drain(..).for_each(|shot| held.let_go(shot.token));
        stopped.over = false;
    }
    *world.resource_mut::<StoppedShots>() = stopped;
    *world.resource_mut::<Fronts>() = fronts;
}

/// Puts `shot` in the world, if it can. `litter`: also one nobody would miss.
fn place(world: &mut World, fronts: &mut Fronts, shot: &Stopped, litter: bool) -> Fate {
    let (Some(db), Some(bodies), Some(overlay)) =
        (world.get_resource::<ItemRecords>().map(|r| r.0.clone()), world.get_resource::<PhysicsBodySource>(), world.get_resource::<WorldOverlay>())
    else {
        return Fate::Breaks;
    };
    let kept = missed(world, &db, &shot.ammo, &loose_attrs(&shot.piece));
    if !kept && !litter {
        return Fate::Breaks;
    }
    let Some(model) = model_of(&db, &shot.ammo) else {
        return Fate::Breaks;
    };
    let bounds = match fronts.of(bodies, model.as_str()) {
        Front::Loading(_) => return Fate::Waits,
        Front::NoBody => {
            info!("shot: {} breaks: {model} has no body, so it could not be taken", shot.ammo);
            return Fate::Breaks;
        }
        Front::Fills(bounds) => *bounds,
    };
    let mut facing = Transform::IDENTITY;
    sf_shots_bevy::look::face(&mut facing, shot.rest.dir);
    let pos = shot.rest.placed(front(bounds), bounds, facing.rotation);
    let mut transform = WorldTransform { pos, rotation: facing.rotation, ..WorldTransform::IDENTITY };
    let ride = shot.host.filter(|_| shot.rest.how == Leaves::Stuck).map(|host| {
        let ride = host.ride(&transform);
        // The thing went on since the hit; if it is gone, physics lets the piece fall from where it stuck.
        if let Some(now) = world.get_resource::<Physics>().and_then(|p| p.worlds.get(&shot.worldspace)?.pose(host.body)) {
            transform = ride.place.on(&now);
        }
        ride
    });
    let (motion, does) = match shot.rest.how {
        Leaves::Stuck => (None, "sticks"),
        Leaves::Falls => (Some(ItemMotion::DROPPED), "falls"),
        Leaves::Flung(f) => (Some(ItemMotion { asleep: false, linear: f.linear, angular: f.angular }), "bounces"),
    };
    let placement = {
        let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
        let Some(placement) = lay_loose(&mut overlay, &db, &shot.worldspace, &shot.ammo, &shot.piece, transform) else { return Fate::Breaks };
        overlay.set_state(placement.id, SMALL_STATE_OWNER, Vec::new());
        if let Some(motion) = motion {
            overlay.set_state(placement.id, STATE_OWNER, motion.encode());
        }
        if let Some(ride) = ride {
            overlay.set_state(placement.id, RIDES_STATE_OWNER, ride.encode());
        }
        if !kept {
            let number = marks(&overlay).map(|(n, _)| n).max().map_or(0, |n| n + 1);
            overlay.set_state(placement.id, MARK, number.to_le_bytes().to_vec());
            if let Some(reset) = world.get_resource::<OverlayReset>() {
                reset.stamp(&mut overlay, placement.id, ResetClass::Ephemeral);
            }
        }
        placement
    };
    info!("shot: {} {} as {:032x}", shot.ammo, does, placement.id.0);
    let fate = Fate::Lies(placement.id, placement.transform);
    spawn_live(world, &shot.worldspace, vec![placement]);
    fate
}

/// The shots in the world that count for the cap, by number.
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
