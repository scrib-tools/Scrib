//! Where a lamp hangs, for its shadow by day (`docs/specs/local-shadows.md` 3.8). The day gate drops a lamp's shadow map
//! where the sun drowns the shadow; without this it takes every lamp to hang in the open, so one under a roof loses a
//! shadow an eye would see.
//!
//! [`LampPlacePlugin`] writes [`ShadowPlace`] on the lights of [`LampsAskingPlace`] (the gate's candidates while it
//! compares by sight under a sky; empty otherwise, and then nothing runs). Per lamp, with the host's ground probe:
//!
//! 1. five rays from the lamp, down and level: the nearest thing its shadows can fall on, and the ground under it;
//! 2. places on that ground, under the lamp and [`PLACE_SPREAD`] around, those the lamp reaches;
//! 3. from each a ray to the sun and five to the sky. The darkest place counts: the lamp's shadows show best there.
//!
//! A place is looked at again every [`PLACE_REFRESH`] seconds, which is how the sun's way, a carried lamp and a house
//! that streams in later reach it: no list of what moved. At most [`PLACE_PER_FRAME`] lamps a frame, new ones first.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::marker::PhantomData;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_light::PointLight;
use bevy_time::Time;
use glam::Vec3;
use sf_controller::{GroundHit, GroundProbe, ProbeQuery};
use sf_coords::WorldPos;
use sf_sky::SkyState;
use sf_sky::lamp_sight::{DayAccess, LampPlace};
use sf_sky::sun_gate::level_direct;
use sf_sky_bevy::{CurrentSky, LampsAskingPlace, ShadowPlace, ShadowReach};
use sf_tunables::{AnyDef, Def, Group, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world_bevy::WorldPosOf;

/// `shadow.lamp.day_gate.place.refresh_s`: [`LampPlaceSettings::refresh_s`].
pub const PLACE_REFRESH: Def<f32> = def!(float "shadow.lamp.day_gate.place.refresh_s" = 2.0)
    .range(0.1, 60.0)
    .unit(Unit::Seconds)
    .help("How often a lamp's place (roof, walls, ground) is looked at again for the day gate by sight")
    .source(Source::Guess)
    .group(Group::Shadows);

/// `shadow.lamp.day_gate.place.per_frame`: [`LampPlaceSettings::per_frame`].
pub const PLACE_PER_FRAME: Def<usize> = def!("shadow.lamp.day_gate.place.per_frame" = 2_usize)
    .range(1, 64)
    .unit(Unit::Count)
    .help("Lamps whose place is looked at in one frame at most (up to 40 rays each)")
    .source(Source::Guess)
    .group(Group::Shadows);

/// `shadow.lamp.day_gate.place.reach_m`: [`LampPlaceSettings::reach_m`].
pub const PLACE_REACH: Def<f32> = def!(float "shadow.lamp.day_gate.place.reach_m" = 60.0)
    .range(1.0, 1000.0)
    .unit(Unit::Meters)
    .help("How far a roof or a house can stand and still take the sun or the sky from a lamp's place")
    .source(Source::Guess)
    .group(Group::Shadows);

/// `shadow.lamp.day_gate.place.spread_m`: [`LampPlaceSettings::spread_m`].
pub const PLACE_SPREAD: Def<f32> = def!(float "shadow.lamp.day_gate.place.spread_m" = 1.5)
    .range(0.1, 20.0)
    .unit(Unit::Meters)
    .help("How far around the ground under a lamp its place is looked at (the darkest spot counts)")
    .source(Source::Guess)
    .group(Group::Shadows);

/// This crate's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&PLACE_REFRESH, &PLACE_PER_FRAME, &PLACE_REACH, &PLACE_SPREAD];

/// Bound from [`TUNABLES`] (units and ranges there).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LampPlaceSettings {
    pub refresh_s: f32,
    pub per_frame: usize,
    pub reach_m: f32,
    pub spread_m: f32,
}

impl Default for LampPlaceSettings {
    fn default() -> Self {
        Self {
            refresh_s: PLACE_REFRESH.default_value(),
            per_frame: PLACE_PER_FRAME.default_value(),
            reach_m: PLACE_REACH.default_value(),
            spread_m: PLACE_SPREAD.default_value(),
        }
    }
}

/// Writes [`ShadowPlace`] with the rays of `G`, the host's ground probe (module docs). Needs `sf_sky_bevy`'s shadow budget.
pub struct LampPlacePlugin<G>(PhantomData<fn() -> G>);

impl<G> Default for LampPlacePlugin<G> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<G: GroundProbe + Resource> Plugin for LampPlacePlugin<G> {
    fn build(&self, app: &mut App) {
        app.init_resource::<LampPlaceSettings>()
            .init_resource::<LampsAskingPlace>()
            .add_systems(Update, look_around::<G>.run_if(|asking: Res<LampsAskingPlace>| !asking.0.is_empty()));
        let _ = app.add_tunable(&PLACE_REFRESH).bind_resource(|s: &mut LampPlaceSettings, v| s.refresh_s = v);
        let _ = app.add_tunable(&PLACE_PER_FRAME).bind_resource(|s: &mut LampPlaceSettings, v| s.per_frame = v);
        let _ = app.add_tunable(&PLACE_REACH).bind_resource(|s: &mut LampPlaceSettings, v| s.reach_m = v);
        let _ = app.add_tunable(&PLACE_SPREAD).bind_resource(|s: &mut LampPlaceSettings, v| s.spread_m = v);
    }
}

/// Looks at the places of the lamps whose turn it is.
#[allow(clippy::needless_pass_by_value)]
fn look_around<G: GroundProbe + Resource>(
    mut commands: Commands,
    asking: Res<LampsAskingPlace>,
    settings: Res<LampPlaceSettings>,
    time: Res<Time>,
    (probe, sky): (Option<Res<G>>, Option<Res<CurrentSky>>),
    positions: WorldPosOf,
    mut lamps: Query<(&PointLight, Option<&ShadowReach>, Option<&mut ShadowPlace>)>,
    mut looked: Local<HashMap<Entity, f64>>,
) {
    let (Some(probe), Some(sky)) = (probe, sky) else { return };
    let now = time.elapsed_secs_f64();
    let mut due: Vec<(Entity, Option<f64>)> = asking
        .0
        .iter()
        .map(|e| (*e, looked.get(e).copied()))
        .filter(|(_, at)| at.is_none_or(|at| now - at >= f64::from(settings.refresh_s)))
        .collect();
    if due.is_empty() {
        return;
    }
    // Never looked at first (`None` sorts first), then the longest ago; the entity breaks ties.
    due.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal).then(a.0.cmp(&b.0)));
    due.truncate(settings.per_frame.max(1));
    if looked.len() > 2 * asking.0.len() {
        looked.retain(|e, _| asking.0.contains(e));
    }
    let beam = beam_direction(&sky.0);
    for (entity, _) in due {
        looked.insert(entity, now);
        let (Some(at), Ok((light, reach, place))) = (positions.get(entity), lamps.get_mut(entity)) else { continue };
        let range = reach.map_or(light.range, |r| r.shadowed);
        let Some(found) = place_of(&*probe, at, range, beam, &settings) else { continue };
        match place {
            Some(mut place) => {
                place.set_if_neq(ShadowPlace(found));
            }
            None => {
                commands.entity(entity).insert(ShadowPlace(found));
            }
        }
    }
}

/// Toward the brighter of sun and moon; `None` while neither lights the ground.
fn beam_direction(sky: &SkyState) -> Option<Vec3> {
    let [sun, moon] = [&sky.sun, &sky.moon].map(|l| level_direct(l, 1.0));
    let light = if sun >= moon { &sky.sun } else { &sky.moon };
    (sun.max(moon) > 0.0).then_some(light.direction)
}

/// Down first, then level: a lamp's nearest surfaces.
const AROUND: [Vec3; 5] = [Vec3::NEG_Y, Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];

/// Five looks at the sky: straight up and four halfway down, each standing for a fifth of it.
const SKYWARD: [Vec3; 5] = {
    const S: f32 = std::f32::consts::FRAC_1_SQRT_2;
    [Vec3::Y, Vec3::new(S, S, 0.0), Vec3::new(-S, S, 0.0), Vec3::new(0.0, S, S), Vec3::new(0.0, S, -S)]
};

/// Places are looked at from this high over the ground, so that a step or a slope is not a wall.
const LIFT_M: f32 = 0.3; // tunables: const (fixture: clears a step, below any furniture)

/// A ray that stops this near the lamp has met the lamp's own model: the place is lit.
const FIXTURE_M: f32 = 0.5; // tunables: const (fixture: the size of a lantern)

/// The [`LampPlace`] of a lamp at `at` that reaches `range` metres (module docs), `beam` toward the sun. `None`: nothing
/// near it for a shadow to fall on.
#[must_use]
pub fn place_of(probe: &impl GroundProbe, at: WorldPos, range: f32, beam: Option<Vec3>, settings: &LampPlaceSettings) -> Option<LampPlace> {
    let cast = |rays: &[ProbeQuery]| {
        let mut hits: Vec<Option<GroundHit>> = vec![None; rays.len()];
        probe.probe(rays, &mut hits);
        hits
    };
    let near = cast(&AROUND.map(|dir| ProbeQuery::ray(at, dir, range)));
    let nearest_m = near.iter().flatten().map(|h| h.distance).reduce(f32::min)?;
    let foot = near[0].map_or_else(|| at.offset(Vec3::NEG_Y * nearest_m), |h| h.point).offset(Vec3::Y * LIFT_M);

    let ring = AROUND[1..].iter().map(|side| foot.offset(*side * settings.spread_m));
    let ring: Vec<(WorldPos, Vec3)> = ring.map(|p| (p, p.delta_f32(at))).collect();
    let to_lamp: Vec<ProbeQuery> = ring.iter().map(|(p, d)| ProbeQuery::ray(*p, d.normalize_or(Vec3::Y), d.length())).collect();
    let lit = ring
        .iter()
        .zip(cast(&to_lamp))
        .filter(|((_, d), hit)| hit.is_none_or(|h| h.distance >= d.length() - FIXTURE_M))
        .map(|((p, _), _)| *p);
    let places: Vec<WorldPos> = std::iter::once(foot).chain(lit).collect();

    // Per place: the sky's rays, then the beam's.
    let per_place = SKYWARD.len() + usize::from(beam.is_some());
    let up: Vec<ProbeQuery> =
        places.iter().flat_map(|p| SKYWARD.into_iter().chain(beam).map(|dir| ProbeQuery::ray(*p, dir, settings.reach_m))).collect();
    let hits = cast(&up);
    LampPlace::darkest(
        nearest_m,
        hits.chunks_exact(per_place).map(|hits| {
            let (skyward, beam) = hits.split_at(SKYWARD.len());
            #[allow(clippy::cast_precision_loss)]
            let sky = skyward.iter().filter(|h| h.is_none()).count() as f32 / SKYWARD.len() as f32;
            DayAccess { beam: beam.first().is_some_and(Option::is_none), sky }
        }),
    )
}

#[cfg(test)]
mod tests;
