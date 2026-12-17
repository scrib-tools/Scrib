//! Where a waterfall lands (RF-6, the foot): foam is born along the foot line and the pool's water is pushed down in pulses, so
//! rings spread from the plunge. The host hands over the falls' feet once ([`WaterFallFeet`], from `sf_water::network::foot`) and
//! adds [`feed_feet`] after whatever fills [`WaterBodies`] and before [`crate::WaterSystems::Drive`]; the water does the rest
//! (`foam_field`, `reactive`). Presentation only.

use bevy_ecs::prelude::*;
use bevy_math::{DVec3, Vec3};
use bevy_transform::components::GlobalTransform;
use sf_tunables::{def, Def, Group, Source, Unit};
use sf_water::network::foot::Foot;

use crate::fall::WaterFallSettings;
use crate::foam_field::{origin_of, FoamFieldSettings, FoamSource, WaterFoamSources, FIELD_PX};
use crate::reactive::{WaterBodies, WaterBody, WaterReactiveSettings};
use crate::{WaterCamera, WaterFrame, WaterQuality};

/// `water.fall.foam`.
pub const WATER_FALL_FOAM: Def<f32> = def!(float "water.fall.foam" = 1.0)
    .range(0.0, 8.0)
    .unit(Unit::Ratio)
    .help("Waterfalls: how much foam the water makes where it lands (0 = none; more water and a longer fall make more)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.plunge`.
pub const WATER_FALL_PLUNGE: Def<f32> = def!(float "water.fall.plunge" = 0.5)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Waterfalls: how hard the landing water stirs the pool, as rings (0 = still pool)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.pulse_s`.
pub const WATER_FALL_PULSE_S: Def<f32> = def!(float "water.fall.pulse_s" = 1.2)
    .range(0.2, 6.0)
    .unit(Unit::Seconds)
    .help("Waterfalls: seconds between the landing water's pushes on the pool (the rings' spacing follows it)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.foam_width`.
pub const WATER_FALL_FOAM_WIDTH: Def<f32> = def!(float "water.fall.foam_width" = 1.0)
    .range(0.1, 5.0)
    .unit(Unit::Ratio)
    .help("Waterfalls: how wide the foam lies where the water lands (1 = as its thickness and height make it)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.near`.
pub const WATER_FALL_NEAR: Def<i64> = def!(int "water.fall.near" = 6)
    .range(0, 32)
    .unit(Unit::Count)
    .help("Waterfalls: how many falls near the camera make foam and rings at their foot (the nearest ones)")
    .source(Source::Guess)
    .group(Group::Water);

/// This module's tunables.
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&WATER_FALL_FOAM, &WATER_FALL_FOAM_WIDTH, &WATER_FALL_PLUNGE, &WATER_FALL_PULSE_S, &WATER_FALL_NEAR];

/// The falls' foot settings (bound from [`TUNABLES`] by the host; live both ways).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WaterFootSettings {
    pub foam: f32,
    /// Times [`Foot::radius`].
    pub foam_width: f32,
    pub plunge: f32,
    pub pulse_s: f32,
    pub near: usize,
}

impl Default for WaterFootSettings {
    fn default() -> Self {
        Self {
            foam: WATER_FALL_FOAM.default_value(),
            foam_width: WATER_FALL_FOAM_WIDTH.default_value(),
            plunge: WATER_FALL_PLUNGE.default_value(),
            pulse_s: WATER_FALL_PULSE_S.default_value(),
            near: usize::try_from(WATER_FALL_NEAR.default_value()).unwrap_or(1),
        }
    }
}

/// The feet of every sheet, one list a sheet (`sf_water::network::foot::feet`). Set once by the host when the falls are known.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct WaterFallFeet(pub Vec<Vec<Foot>>);

/// Where the foam field and the reacting window reach this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootReach {
    /// The camera, world; the foam field's far grid reaches `foam_m` from it (`None`: no foam).
    pub eye: DVec3,
    pub foam_m: Option<f64>,
    /// The reacting window's middle and its reach, and the places left in the list of bodies (`None`: no rings).
    pub focus: Option<(DVec3, f64)>,
    pub room: usize,
}

/// The foam a foot makes: a band along its line, white water; `None` when `scale` or the flow is nothing.
#[must_use]
pub fn foam_of(f: &Foot, scale: f32, width: f32) -> Option<FoamSource> {
    let rate = f.foam_rate(f64::from(scale));
    (rate > 0.0).then(|| FoamSource { from: f.from, to: f.to, radius_m: f.radius() * width, rate, reach_m: 1.0, freshness: 1.0 })
}

/// The foam and the plunging bodies of the nearest falls: at most `settings.near` sheets, nearest to the eye first, each with every
/// piece of its foot on water; foam within `reach.foam_m` of the eye, bodies within the window's reach, at most `reach.room`.
pub fn gather(feet: &[Vec<Foot>], s: &WaterFootSettings, time: f64, reach: &FootReach, foam: &mut Vec<FoamSource>, bodies: &mut Vec<WaterBody>) {
    let near = |f: &Foot, from: DVec3| f.middle().distance(from);
    let mut order: Vec<(f64, usize)> = feet
        .iter()
        .enumerate()
        .filter_map(|(i, list)| {
            let to_eye = list.iter().map(|f| near(f, reach.eye)).fold(f64::MAX, f64::min);
            let in_foam = reach.foam_m.is_some_and(|m| to_eye < m);
            let in_window = reach.focus.is_some_and(|(at, m)| list.iter().any(|f| near(f, at) < m));
            (in_foam || in_window).then_some((to_eye, i))
        })
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    order.truncate(s.near);
    let mut plunges = Vec::new();
    for (_, i) in order {
        for (k, f) in feet[i].iter().enumerate() {
            if reach.foam_m.is_some_and(|m| near(f, reach.eye) < m) {
                foam.extend(foam_of(f, s.foam, s.foam_width));
            }
            if let Some((at, m)) = reach.focus.filter(|_| s.plunge > 0.0) {
                let before = plunges.len();
                f.plunges(u32::try_from(i * 64 + k.min(63)).unwrap_or(u32::MAX), time, f64::from(s.plunge), f64::from(s.pulse_s), &mut plunges);
                plunges.drain(before..).filter(|p| p.at.distance(at) < m).for_each(|p| {
                    bodies.push(WaterBody { key: p.key, at: p.at, axis: p.axis, half: p.half, draft: 0.0, velocity: Vec3::new(0.0, p.velocity_y, 0.0) });
                });
            }
        }
    }
}

/// Feeds the foam field and the reacting water from the falls' feet, every frame, while `water.falls` and the field or the window
/// are on. Order it after the system that lists the people and things ([`WaterBodies`]) and before [`crate::WaterSystems::Drive`]:
/// the plunges fill only the places they leave free, so the nearest bodies of the player's are never pushed out of the capped list.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub fn feed_feet(
    (settings, falls, field, reactive): (Res<WaterFootSettings>, Res<WaterFallSettings>, Res<FoamFieldSettings>, Res<WaterReactiveSettings>),
    (frame, quality): (Res<WaterFrame>, Res<WaterQuality>),
    feet: Res<WaterFallFeet>,
    cameras: Query<&GlobalTransform, With<WaterCamera>>,
    mut foam: ResMut<WaterFoamSources>,
    mut bodies: ResMut<WaterBodies>,
) {
    if feet.0.is_empty() || !falls.shown || settings.near == 0 {
        return;
    }
    let Some(camera) = cameras.iter().next() else { return };
    let eye = camera.translation().as_dvec3() + origin_of(&frame);
    let foam_m = field.on.then(|| 0.5 * f64::from(FIELD_PX) * f64::from(field.texel_m[1].max(0.05)));
    let window = quality.reactive(&reactive).filter(|_| reactive.on);
    let focus = bodies.focus.zip(window).map(|(at, (size, texel))| (at, 0.5 * f64::from(size) * texel));
    let room = reactive.bodies.saturating_sub(bodies.bodies.len());
    let reach = FootReach { eye, foam_m, focus: focus.filter(|_| room > 0), room };
    let mut list = Vec::new();
    gather(&feet.0, &settings, frame.time, &reach, &mut foam.0, &mut list);
    list.truncate(room);
    bodies.bodies.extend(list);
}

#[cfg(test)]
#[path = "fall_foot_tests.rs"]
mod tests;
