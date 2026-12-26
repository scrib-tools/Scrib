//! Splashes (superfargoth `docs/specs/particles.md` "Who asks"): one where a thing, a corpse or a person falls into water, at the
//! surface, as large as the energy of the fall (`sf.fx.water`, `base/records/water_fx.ron`, read from the live records at every
//! request). Presentation only: it asks (`sf_fx::FxRequest`) and nothing reads it back. Asks for nothing while `fx.enabled` or
//! `fx.water.enabled` (off in the game) is off.
//!
//! What counts is the speed downward, the lesser of its own and that against the surface: a wave that washes over something at rest is
//! the shore's business, and what sinks with a falling swell meets it slowly.
//!
//! - **Things** ([`things`]): every [`Floater`] by its [`EnteredWater`], items, loose bodies, corpses. The bones of a ragdoll go in one
//!   after another over several ticks, one message each, and it is one body that falls: the first that is fast enough speaks for
//!   the whole floater, with the mass of all of it, and the floater is done until it was out of the water for [`AGAIN_AFTER_S`]. One
//!   that is in the water when it is first seen (somebody died swimming) is done too.
//! - **People** ([`people`]): whoever has an [`ActionBody`] or an awake [`Mover`], on the tick the feet go under after a tick in the
//!   air. The speed is that of the tick before: on the tick itself the mover may have braked already. The mover keeps a walker on the
//!   ground down any step it can take, so wading in is never a fall. The water is only asked about who falls now or fell the tick
//!   before.
//!
//! What legs do that wade: [`crate::wading`]; what is to be seen under water: [`crate::below`].

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_time::Time;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_physics::HUMANOID_MASS;
use sf_action_bevy::{ActionBody, ActionSystems};
use sf_buoyancy_bevy::{BuoyancySystems, EnteredWater, FloatBody, Floater};
use sf_controller_bevy::{ControllerSystems, Dormant, Locomotion, Mover, MoverMode, MoverParams};
use sf_coords::WorldPos;
use sf_fx::{FX_ENABLED, FX_WATER, FxPlace, FxRequest, PlayFx, WaterFx, fall_energy_j};
use sf_physics_bevy::Physics;
use sf_physics_bevy::sf_physics::PhysicsWorld;
use sf_records::RecordDb;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Group, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_water::WaterQuery;
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use crate::water::Water;

#[cfg(test)]
#[path = "water_fx_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "water_fx_crowd_tests.rs"]
mod crowd_tests;

/// `mw.water_fx.again_after_s`.
pub const AGAIN_AFTER_S: Def<f32> = def!(float "mw.water_fx.again_after_s" = 1.0)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("Splashes: a thing or a corpse splashes again only after so long out of the water (one that bobs or skips is still the same fall)")
    .source(Source::Guess)
    .group(Group::Effects)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// This module's tunables, for the app's catalog.
pub const TUNABLES: &[&dyn AnyDef] = &[&AGAIN_AFTER_S];

/// Bound live from [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WaterFxSettings {
    pub again_after_s: f32,
}

impl Default for WaterFxSettings {
    fn default() -> Self {
        Self { again_after_s: AGAIN_AFTER_S.default_value() }
    }
}

/// The records the game was started with; [`LiveRecords`] go before them. Without either: the builtin mod's.
#[derive(Resource)]
pub(crate) struct Loaded(Arc<RecordDb>);

/// Splashes from these records (`None`: the builtin mod's), beside [`crate::water::add`].
pub struct WaterFxPlugin(pub Option<Arc<RecordDb>>);

impl Plugin for WaterFxPlugin {
    fn build(&self, app: &mut App) {
        if let Some(db) = &self.0 {
            app.insert_resource(Loaded(db.clone()));
        }
        app.add_message::<FxRequest>().add_message::<EnteredWater>().init_resource::<WaterFxSettings>().add_systems(
            FixedUpdate,
            (things.after(BuoyancySystems::Apply), people.after(ControllerSystems::Step).after(ActionSystems::Move).after(crate::water::step))
                .run_if(|tunables: Option<Res<Tunables>>| drawn(tunables, &FX_WATER))
                .run_if(resource_exists::<Water>),
        );
        crate::wading::add(app);
        crate::below::add(app);
        let _on = app.add_tunable(&FX_WATER);
        let _again = app.add_tunable(&AGAIN_AFTER_S).bind_resource(|s: &mut WaterFxSettings, v| s.again_after_s = v);
    }
}

/// `asker`'s switch, and `fx.enabled`, which who draws the effects registers: without that nobody would answer.
pub(crate) fn drawn(tunables: Option<Res<Tunables>>, asker: &Def<bool>) -> bool {
    tunables.is_some_and(|t| [&FX_ENABLED, asker].iter().all(|def| t.id_of(*def).is_ok_and(|id| t.read(id))))
}

/// The records of now.
pub(crate) fn records<'a>(live: Option<&'a LiveRecords>, loaded: Option<&'a Loaded>) -> &'a RecordDb {
    live.map(|l| &*l.0).or_else(|| loaded.map(|l| &*l.0)).unwrap_or_else(|| crate::shadow_tunables::base_records())
}

/// Asks for splashes.
#[derive(SystemParam)]
struct Asks<'w> {
    live: Option<Res<'w, LiveRecords>>,
    loaded: Option<Res<'w, Loaded>>,
    out: MessageWriter<'w, FxRequest>,
}

impl Asks<'_> {
    /// The splash of `mass` kg going down at `speed` m/s at `at` on the surface. Whether there was one.
    fn splash(&mut self, mass: f32, speed: f32, at: WorldPos) -> bool {
        let Some((effect, size)) = WaterFx::of(records(self.live.as_deref(), self.loaded.as_deref())).and_then(|fx| fx.splash(fall_energy_j(mass, speed))) else { return false };
        self.out.write(PlayFx { size, ..PlayFx::new(effect.clone(), FxPlace::World(at)) }.into());
        true
    }
}

/// The mass of all bodies of `floater`, kg: the real one where the host gave a density, as [`EnteredWater::mass`].
fn mass_of(floater: &Floater, world: Option<&PhysicsWorld>) -> f32 {
    let of = |b: &FloatBody| match b.density {
        Some(density) => density * b.pontoons.iter().map(|p| p.volume).sum::<f32>(),
        None => world.and_then(|w| w.mass(b.id)).unwrap_or(0.0),
    };
    floater.bodies.iter().map(of).sum()
}

/// One splash per fall of a floater (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn things(
    mut entered: MessageReader<EnteredWater>,
    floaters: Query<Ref<Floater>>,
    physics: Option<Res<Physics>>,
    settings: Res<WaterFxSettings>,
    time: Res<Time>,
    // The floaters that are done, and how many seconds they have been out of the water.
    mut done: Local<HashMap<Entity, f32>>,
    mut asks: Asks,
) {
    done.retain(|e, out_s| {
        let Ok(floater) = floaters.get(*e) else { return false };
        *out_s = if floater.bodies.iter().any(FloatBody::wet) { 0.0 } else { *out_s + time.delta_secs() };
        *out_s < settings.again_after_s
    });
    for m in entered.read() {
        let Ok(floater) = floaters.get(m.entity) else { continue };
        if done.contains_key(&m.entity) {
            continue;
        }
        let world = physics.as_ref().and_then(|p| p.world(&floater.worldspace));
        if floater.is_added() || asks.splash(mass_of(&floater, world), m.fall.min(m.speed), m.point) {
            done.insert(m.entity, 0.0);
        }
    }
}

/// Somebody who falls, with dry feet after a tick.
#[derive(Clone, Copy)]
struct Dry {
    feet: WorldPos,
    /// How fast they fall, m/s.
    fall: f32,
}

/// Somebody's mass, kg. Nothing here knows whose body it is, so it goes by the room it takes: the capsule's against that of a person of
/// [`HUMANOID_MASS`] (a rat of 0.4 m comes to 7 kg, `mw_physics` gives its corpse 6; a guar 325, 400).
fn person_mass(params: &MoverParams) -> f32 {
    let room = |p: &MoverParams| p.radius * p.radius * p.height;
    HUMANOID_MASS * room(params) / room(&MoverParams::default())
}

/// The awake movers no action body leads: one that does has a mover which only follows it, and that is one person.
type OnTheirOwn = (Without<Dormant>, Without<ActionBody>);

/// One splash per fall of a person (module docs). Only who fell and was dry the tick before is remembered: who stands or walks makes no
/// entry on the next tick, nor does somebody first seen wet, or who swims or wades. Flying is not falling, and nobody who walks on water goes in.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn people(
    water: Res<Water>,
    active: Res<ActiveWorldspace>,
    time: Res<Time>,
    bodies: Query<(Entity, &ActionBody)>,
    movers: Query<(Entity, &Mover), OnTheirOwn>,
    mut exterior: Local<Option<WorldspaceId>>,
    mut last: Local<(Option<WorldspaceId>, HashMap<Entity, Dry>)>,
    mut asks: Asks,
) {
    let ws = crate::swim::worldspace(&active, &mut exterior);
    let (was_in, before) = &mut *last;
    let was = std::mem::take(before);
    if water.world.get(ws).is_none() {
        return;
    }
    let same = was_in.as_ref() == Some(ws);
    if !same {
        *was_in = Some(ws.clone());
    }
    let all = bodies.iter().map(|(e, b)| (e, &b.loco, &b.params));
    let all = all.chain(movers.iter().map(|(e, m)| (e, &m.loco, &m.params)));
    for (e, loco, params) in all {
        if matches!(loco.mode, MoverMode::Fly { .. }) {
            continue;
        }
        let (before_that, fall) = (was.get(&e).filter(|_| same), falling(loco));
        if before_that.is_none() && fall <= 0.0 {
            continue;
        }
        let surface = water.world.sample(ws, loco.position).filter(|s| loco.water_floor.is_none() && s.height > loco.position.to_f64().y);
        let Some(surface) = surface else {
            if fall > 0.0 {
                before.insert(e, Dry { feet: loco.position, fall });
            }
            continue;
        };
        let Some(dry) = before_that else { continue };
        // Farther down than twice what the fall explains: put there, not fallen.
        let dt = time.delta_secs();
        if -dry.feet.delta_f32(loco.position).y > 2.0 * (dry.fall + params.gravity * dt) * dt {
            continue;
        }
        let at = loco.position.to_f64();
        asks.splash(person_mass(params), dry.fall.min(dry.fall + surface.velocity.y), WorldPos::from_f64(at.with_y(surface.height)));
    }
}

/// How fast somebody falls, m/s: 0 on the ground, climbing, rising.
fn falling(loco: &Locomotion) -> f32 {
    if loco.mode == MoverMode::Ground && loco.grounded.is_none() && !loco.traversing { (-loco.vertical_speed).max(0.0) } else { 0.0 }
}
