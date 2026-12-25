// spec: superfargoth/docs/specs/wildlife.md
//! Wild animals in the running world. The host hands in a [`Wildlife`] (its file, minds, ground and, for a generated world, its
//! climate) and marks whom they may notice ([`Noticed`]); this crate wakes the herds near the player, steps them on the fixed tick
//! and draws a plain stand-in for each animal.
//!
//! - **Near:** the floating origin of the animals' worldspace (the player or the camera). A herd wakes within `wildlife.wake_m` of its
//!   home and is dropped past `wildlife.sleep_m`: no entity, no step. The nearest herds have a place, up to `wildlife.max_animals`.
//! - **Off** (`wildlife.enabled`), or without a [`Wildlife`]: nothing runs and nothing stands.
//! - **Not here:** a bite, damage and death, bodies in the physics, models. Animals pass through trees and each other.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_math::DVec2;
use bevy_time::{Fixed, Time};
use sf_ids::GameClock;
use sf_tunables_bevy::TunablesAppExt;
use sf_wildlife::herd::{Body, Herd, Land, Manner};
use sf_wildlife::kinds::WildlifeFile;
use sf_wildlife::mind::{Act, Minds};
use sf_wildlife::place::{Habitat, Home, SQUARE_M, herds_by_hand, herds_in, square_of};
use sf_wildlife::settings as s;
use sf_world::WorldspaceId;
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{WorldPosOf, WorldspaceRegistry};

pub mod level;
mod stand_in;

#[cfg(test)]
mod tests;

pub use sf_wildlife;
pub use stand_in::WildAnimal;

/// The animals of one worldspace. Putting in another drops those that stand.
#[derive(Resource, Clone)]
pub struct Wildlife {
    pub worldspace: WorldspaceId,
    pub file: Arc<WildlifeFile>,
    pub minds: Arc<Minds>,
    pub land: Arc<dyn Land + Send + Sync>,
    /// The world's seed and climate; `None`: only the herds the file puts down by hand.
    pub wild: Option<(u64, Arc<dyn Habitat + Send + Sync>)>,
    /// Game milliseconds in a day.
    pub day_ms: u64,
}

/// Somebody animals may notice, by what they fear or hunt (the player: `person`).
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct Noticed(pub Vec<String>);

/// What the player and the budget set (bound from the tunables by the plugin).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WildlifeSettings {
    pub enabled: bool,
    pub wake_m: f32,
    pub sleep_m: f32,
    pub max_animals: usize,
    pub manner: Manner,
    pub stride: f32,
    pub swing_deg: f32,
    pub settle_s: f32,
}

impl Default for WildlifeSettings {
    fn default() -> Self {
        Self {
            enabled: s::WILDLIFE_ENABLED.default_value(),
            wake_m: s::WILDLIFE_WAKE_M.default_value(),
            sleep_m: s::WILDLIFE_SLEEP_M.default_value(),
            max_animals: count(s::WILDLIFE_MAX_ANIMALS.default_value()),
            manner: Manner {
                think_s: s::WILDLIFE_THINK_S.default_value().into(),
                drink_s: s::WILDLIFE_DRINK_S.default_value().into(),
                graze_s: s::WILDLIFE_GRAZE_S.default_value().into(),
                turn_rps: s::WILDLIFE_TURN_RPS.default_value().into(),
                straggle_s: s::WILDLIFE_STRAGGLE_S.default_value().into(),
            },
            stride: s::WILDLIFE_STRIDE.default_value(),
            swing_deg: s::WILDLIFE_SWING_DEG.default_value(),
            settle_s: s::WILDLIFE_SETTLE_S.default_value(),
        }
    }
}

fn count(v: i64) -> usize {
    usize::try_from(v).unwrap_or(0)
}

/// What lives now.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WildlifeStats {
    pub herds: usize,
    pub animals: usize,
    /// Herds that flee, hunt or drink.
    pub fleeing: usize,
    pub hunting: usize,
    pub drinking: usize,
}

/// Where a member stood after a fixed tick.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stood {
    at: DVec2,
    height: f64,
    yaw: f64,
}

struct Living {
    herd: Herd,
    /// Each member before and after the last tick, and its stand-in.
    members: Vec<(Stood, Stood, Entity)>,
}

/// The herds that are awake, by their own numbers.
#[derive(Resource, Default)]
struct Herds {
    living: BTreeMap<u64, Living>,
    /// The herds at home in the squares near the player.
    squares: HashMap<(i32, i32), Vec<Home>>,
    /// Seconds to the next look at who is near.
    look: f64,
}

/// Wild animals. After `TunablesPlugin` and the worldspaces' plugin.
pub struct WildlifePlugin;

impl Plugin for WildlifePlugin {
    fn build(&self, app: &mut App) {
        bind(app);
        let on = |s: Res<WildlifeSettings>| s.enabled;
        app.init_resource::<Herds>().init_resource::<WildlifeStats>().init_resource::<WorldspaceRegistry>();
        app.add_systems(FixedUpdate, (wake, step).chain().run_if(resource_exists::<Wildlife>).run_if(on))
            .add_systems(
                Update,
                (
                    clear.run_if(resource_exists_and_changed::<Wildlife>.or_else(resource_removed::<Wildlife>).or_else(|s: Res<WildlifeSettings>| s.is_changed() && !s.enabled)),
                    stand_in::draw.run_if(resource_exists::<Wildlife>).run_if(on),
                )
                    .chain(),
            );
    }
}

fn bind(app: &mut App) {
    use WildlifeSettings as S;
    app.init_resource::<S>();
    let _enabled = app.add_tunable(&s::WILDLIFE_ENABLED).bind_resource(|s: &mut S, v| s.enabled = v);
    let _wake = app.add_tunable(&s::WILDLIFE_WAKE_M).bind_resource(|s: &mut S, v| s.wake_m = v);
    let _sleep = app.add_tunable(&s::WILDLIFE_SLEEP_M).bind_resource(|s: &mut S, v| s.sleep_m = v);
    let _most = app.add_tunable(&s::WILDLIFE_MAX_ANIMALS).bind_resource(|s: &mut S, v| s.max_animals = count(v));
    let _think = app.add_tunable(&s::WILDLIFE_THINK_S).bind_resource(|s: &mut S, v: f32| s.manner.think_s = v.into());
    let _drink = app.add_tunable(&s::WILDLIFE_DRINK_S).bind_resource(|s: &mut S, v: f32| s.manner.drink_s = v.into());
    let _graze = app.add_tunable(&s::WILDLIFE_GRAZE_S).bind_resource(|s: &mut S, v: f32| s.manner.graze_s = v.into());
    let _turn = app.add_tunable(&s::WILDLIFE_TURN_RPS).bind_resource(|s: &mut S, v: f32| s.manner.turn_rps = v.into());
    let _straggle = app.add_tunable(&s::WILDLIFE_STRAGGLE_S).bind_resource(|s: &mut S, v: f32| s.manner.straggle_s = v.into());
    let _stride = app.add_tunable(&s::WILDLIFE_STRIDE).bind_resource(|s: &mut S, v| s.stride = v);
    let _swing = app.add_tunable(&s::WILDLIFE_SWING_DEG).bind_resource(|s: &mut S, v| s.swing_deg = v);
    let _settle = app.add_tunable(&s::WILDLIFE_SETTLE_S).bind_resource(|s: &mut S, v| s.settle_s = v);
    app.add_feature_switch(&s::WILDLIFE);
}

fn clear(mut commands: Commands, mut herds: ResMut<Herds>, mut stats: ResMut<WildlifeStats>) {
    for (_, _, entity) in herds.living.values().flat_map(|l| &l.members) {
        commands.entity(*entity).try_despawn();
    }
    *herds = Herds::default();
    *stats = WildlifeStats::default();
}

/// The herds whose home may be within `reach` of `at`.
fn homes(squares: &mut HashMap<(i32, i32), Vec<Home>>, wildlife: &Wildlife, at: DVec2, reach: f64) -> Vec<Home> {
    let mut out = herds_by_hand(&wildlife.file);
    if let Some((seed, world)) = &wildlife.wild {
        let (low, high) = (square_of(at - reach), square_of(at + reach));
        // One square more than asked is kept, so that a step to and fro over an edge draws nothing anew.
        squares.retain(|q, _| (low.0 - 1..=high.0 + 1).contains(&q.0) && (low.1 - 1..=high.1 + 1).contains(&q.1));
        for q in (low.0..=high.0).flat_map(|x| (low.1..=high.1).map(move |z| (x, z))) {
            out.extend(squares.entry(q).or_insert_with(|| herds_in(&wildlife.file, *seed, &**world, q)).iter().cloned());
        }
    }
    debug_assert!(reach <= 4.0 * SQUARE_M, "wildlife.wake_m has a range");
    out
}

/// Which herds are near: wakes and drops them.
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)] // system parameters
fn wake(
    mut commands: Commands,
    time: Res<Time<Fixed>>,
    wildlife: Res<Wildlife>,
    settings: Res<WildlifeSettings>,
    registry: Res<WorldspaceRegistry>,
    origins: Query<Entity, With<FloatingOrigin>>,
    standing: Query<(), With<WildAnimal>>,
    at: WorldPosOf,
    mut herds: ResMut<Herds>,
    mut shapes: stand_in::Shapes,
) {
    let herds = &mut *herds;
    herds.look -= time.delta_secs_f64();
    if herds.look > 0.0 {
        return;
    }
    herds.look = settings.manner.think_s;
    // A world that was left took its animals along.
    herds.living.retain(|_, l| l.members.iter().all(|m| standing.contains(m.2)));
    let here = origins.iter().filter_map(|e| at.location(e)).find(|l| l.worldspace == wildlife.worldspace);
    let (Some(entry), Some(here)) = (registry.get(&wildlife.worldspace), here) else { return };
    let here = here.pos.to_f64();
    let here = DVec2::new(here.x, here.z);
    let (wake, sleep) = (f64::from(settings.wake_m), f64::from(settings.sleep_m.max(settings.wake_m)));

    herds.living.retain(|_, l| {
        let stays = here.distance(l.herd.home.at).min(here.distance(l.herd.middle())) <= sleep;
        if !stays {
            for (_, _, entity) in &l.members {
                commands.entity(*entity).try_despawn();
            }
        }
        stays
    });
    let mut near = homes(&mut herds.squares, &wildlife, here, wake);
    near.retain(|h| here.distance(h.at) <= wake && !herds.living.contains_key(&h.id));
    near.sort_by(|a, b| here.distance_squared(a.at).total_cmp(&here.distance_squared(b.at)));
    let mut room = settings.max_animals.saturating_sub(herds.living.values().map(|l| l.members.len()).sum());
    for home in near {
        let kind = &wildlife.file.kinds[home.kind];
        let newcomer = Herd::new(home, kind, &*wildlife.land);
        if newcomer.members.len() > room {
            break;
        }
        room -= newcomer.members.len();
        let members = stood(&newcomer, &*wildlife.land).map(|now| (now, now, shapes.spawn(&mut commands, entry, kind, now))).collect();
        herds.living.insert(newcomer.home.id, Living { herd: newcomer, members });
    }
}

fn stood<'a>(herd: &'a Herd, land: &'a dyn Land) -> impl Iterator<Item = Stood> + 'a {
    herd.members.iter().map(|m| Stood { at: m.at, height: land.height(m.at).unwrap_or(0.0), yaw: m.yaw })
}

/// One tick of every herd that is awake.
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)] // system parameters
fn step(
    time: Res<Time<Fixed>>,
    clock: Option<Res<GameClock>>,
    wildlife: Res<Wildlife>,
    settings: Res<WildlifeSettings>,
    seen: Query<(Entity, &Noticed)>,
    at: WorldPosOf,
    mut herds: ResMut<Herds>,
    mut stats: ResMut<WildlifeStats>,
) {
    if herds.living.is_empty() {
        stats.set_if_neq(WildlifeStats::default());
        return;
    }
    let dt = time.delta_secs_f64();
    let clock = clock.map_or_else(GameClock::default, |c| *c);
    let hours = if clock.paused { 0.0 } else { dt * f64::from(clock.time_scale.max(0.0)) / 3600.0 };
    let hour = clock.now.hour_of_day(wildlife.day_ms);
    let mut bodies: Vec<Body> = herds.living.values().map(|l| Body { at: l.herd.middle(), tags: wildlife.file.kinds[l.herd.home.kind].tags.clone() }).collect();
    bodies.extend(seen.iter().filter_map(|(e, n)| {
        let here = at.location(e).filter(|l| l.worldspace == wildlife.worldspace)?.pos.to_f64();
        Some(Body { at: DVec2::new(here.x, here.z), tags: n.0.clone() })
    }));
    let mut now = WildlifeStats { herds: herds.living.len(), ..WildlifeStats::default() };
    for (i, living) in herds.living.values_mut().enumerate() {
        // Nobody notices their own herd.
        let own = std::mem::take(&mut bodies[i].tags);
        let kind = &wildlife.file.kinds[living.herd.home.kind];
        living.herd.step(dt, hours, hour, kind, &wildlife.minds, &settings.manner, &bodies, &*wildlife.land);
        bodies[i].tags = own;
        for (m, now) in living.members.iter_mut().zip(stood(&living.herd, &*wildlife.land)) {
            (m.0, m.1) = (m.1, now);
        }
        now.animals += living.members.len();
        match living.herd.act {
            Act::Flee => now.fleeing += 1,
            Act::Chase => now.hunting += 1,
            Act::Drink => now.drinking += 1,
            Act::Rest | Act::Wander => {}
        }
    }
    stats.set_if_neq(now);
}
