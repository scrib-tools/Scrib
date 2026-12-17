//! The spray of falling water (`water-river-flow.md` RF-6): droplets torn off the sheet and thrown up where it lands, and the mist
//! that stands over the foot and goes with the wind. GPU particles ([`bevy_hanabi`]); the numbers come from
//! [`sf_water::network::spray`].
//!
//! The host spawns one [`FallSpray`] for each sheet, at the middle of its foot and turned by [`facing`]. Near the camera it gets its
//! two effects as children, out of reach they go. Presentation only.
//!
//! Lit on the CPU, a fall at a time: the directional lights toward the eye (water lets light through forward) and the sky's share.
//! What the land keeps of a light comes from the host ([`FallShade`]); other shadows do not reach the spray. Fogged like every
//! translucent, from [`TranslucentFog`] (not the water's own fog: with the eye right at the waterline the spray takes the air's).

mod effects;
mod settings;

#[cfg(test)]
mod app_tests;
#[cfg(test)]
mod tests;

use bevy_app::{App, Plugin, Update};
use bevy_asset::{Assets, Handle};
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_ecs::prelude::*;
use bevy_hanabi::{EffectAsset, EffectMaterial, EffectProperties, EffectSpawner, HanabiPlugin, ParticleEffect, SpawnerSettings};
use bevy_light::{AmbientLight, GlobalAmbientLight};
use bevy_math::{DVec2, DVec3, Quat, Vec3, Vec4};
use bevy_transform::components::{GlobalTransform, Transform};
use sf_render_order_bevy::{DrawBand, RenderOrderPlugin, TranslucentFog};
use sf_water::network::spray::{Spray, nearest, share_of_cap};
use sf_water::underwater::sun_term;
use sf_water::waterline::Drive;
use sf_water_bevy::{LightItem, WaterCamera, WaterMedium, WaterMediumSettings, WaterQuality, WaterWind, light_pairs, view_ambient};

use effects::{CAPACITY, Kind, Look};
pub use settings::*;

/// Particles of each kind for a metre of lip and a second, at a churn of 1 and an amount of 1 (droplets, mist cards).
const PER_M: [f64; 2] = [150.0, 2.0]; // tunables: const (units: what `water.fall.spray.amount` 1 means)
/// A droplet card's width at size 1, metres: a clump of drops, not one.
const DROP_M: f32 = 0.035; // tunables: const (units: what `water.fall.spray.size` 1 means)
/// Falls that can spray at once.
const FALLS: usize = 16; // tunables: const (capacity: each has its slab of GPU memory)
/// How fast a clump of drops, and a wisp of mist, takes up the air's speed, 1/s.
const DRAG: [f32; 2] = [0.7, 1.2]; // tunables: const (physics: the air's drag, by order of magnitude)
/// The wind a couple of metres over the ground as a share of the wind at 10 m.
const WIND_LOW: f32 = 0.6; // tunables: const (physics: the log profile, ln(1.5 / 0.1) / ln(10 / 0.1))
/// Opacity of a droplet card's middle.
const DROP_OPACITY: f32 = 0.5; // tunables: const (units: what `water.fall.spray.amount` 1 means)
/// A fall with more water than its slab can show gets wider cards instead, up to this much.
const WIDEST: f64 = 3.0; // tunables: const (maths: bound of the compensation)
/// The share of the reach over which spray fades out.
const FADE: f32 = 0.25; // tunables: const (maths: no popping at the reach)

/// One sheet of falling water that can spray: at the middle of its foot, turned by [`facing`].
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(Transform, Visibility, Shaded)]
pub struct FallSpray(pub Spray);

/// How far toward a light the land is searched, and at how many places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadeMarch {
    pub reach_m: f32,
    pub steps: u32,
}

/// How much of a light that comes from `toward` (unit, world) the land lets through to this fall, 0 to 1.
pub type ShadeFn = std::sync::Arc<dyn Fn(Vec3, ShadeMarch) -> f32 + Send + Sync>;

/// Beside a [`FallSpray`]: what the land does to its light, asked for each directional light. Without it nothing shades the fall.
#[derive(Component, Clone)]
pub struct FallShade(pub ShadeFn);

/// What [`FallShade`] last said: asked again only once the light has turned.
#[derive(Component, Clone, Default)]
struct Shaded {
    march: Option<ShadeMarch>,
    lights: Vec<(Vec3, f32)>,
}

impl Shaded {
    /// A light turned by less than this moves no shadow a fall could show: 4 cm a hundred metres from what casts it.
    const SAME: f32 = 4e-4; // tunables: const (maths: cache tolerance, radians)

    fn of(&mut self, shade: &ShadeFn, march: ShadeMarch, lights: &[(Vec3, Vec3)]) -> Vec<f32> {
        if self.march != Some(march) || self.lights.len() != lights.len() {
            *self = Self { march: Some(march), lights: vec![(Vec3::ZERO, 1.0); lights.len()] };
        }
        for ((seen, share), (_, toward)) in self.lights.iter_mut().zip(lights) {
            if seen.distance(*toward) > Self::SAME {
                (*seen, *share) = (*toward, shade(*toward, march).clamp(0.0, 1.0));
            }
        }
        self.lights.iter().map(|(_, share)| *share).collect()
    }
}

/// The turn of a [`FallSpray`]: its own +Z is the way the water leaves the lip (world XZ).
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn facing(along: DVec2) -> Quat {
    Quat::from_rotation_y(along.x.atan2(along.y) as f32)
}

/// One of a fall's two effects.
#[derive(Component, Clone, Copy, Debug)]
struct Cards(Kind);

/// Adds `bevy_hanabi` if nobody has, and gives the [`FallSpray`]s their effects.
pub struct WaterFxPlugin;

impl Plugin for WaterFxPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<HanabiPlugin>() {
            app.add_plugins(HanabiPlugin);
        }
        // Holds `TranslucentFog`.
        if !app.is_plugin_added::<RenderOrderPlugin>() {
            app.add_plugins(RenderOrderPlugin);
        }
        app.init_resource::<WaterSpraySettings>().add_systems(Update, spray);
    }
}

/// What one fall does this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Plan {
    pub fall: usize,
    /// Born each second: droplets, mist cards.
    pub rates: [f64; 2],
    /// How much wider their cards are, for what had no room.
    pub grow: [f64; 2],
}

/// How long a droplet flies, seconds, in the mean: those from the sheet less than its fall, those from the foot a little.
fn flight(s: &Spray) -> f64 {
    (0.6 * s.time).clamp(0.15, 3.0)
}

/// The falls that spray, nearest first, and how much: `sprays` and `eye` in one frame.
pub(crate) fn plan(sprays: &[Spray], eye: DVec3, set: &WaterSpraySettings) -> Vec<Plan> {
    if !set.on || set.amount <= 0.0 {
        return Vec::new();
    }
    let near = nearest(sprays, eye, f64::from(set.reach_m), FALLS);
    let lives = |s: &Spray| [flight(s), f64::from(set.mist_life_s.max(0.1))];
    let wanted = |s: &Spray| PER_M.map(|per_m| s.rate(per_m * f64::from(set.amount)));
    let room = CAPACITY.map(|c| f64::from(c) * 0.9);
    let held = |s: &Spray| {
        let (rates, lives) = (wanted(s), lives(s));
        [0, 1].map(|k| rates[k].min(room[k] / lives[k]))
    };
    let alive: f64 = near.iter().map(|i| held(&sprays[*i]).iter().zip(lives(&sprays[*i])).map(|(r, l)| r * l).sum::<f64>()).sum();
    #[allow(clippy::cast_precision_loss)] // a count of thousands
    let share = share_of_cap(alive, set.cap as f64);
    near.into_iter()
        .map(|fall| {
            let rates = held(&sprays[fall]).map(|r| r * share);
            let wanted = wanted(&sprays[fall]);
            Plan { fall, rates, grow: [0, 1].map(|k| if rates[k] > 0.0 { (wanted[k] / rates[k]).sqrt().clamp(1.0, WIDEST) } else { 1.0 }) }
        })
        .collect()
}

/// What a white cloud of drops sends to the eye (`to_eye`: unit, from the fall), before exposure: each light scattered all round, with
/// a forward lobe (the sun behind it makes it shine), and the sky's light. `shares`: what the land lets through of each light; the
/// sky's light comes from all round and stays.
pub(crate) fn light_of(lights: &[(Vec3, Vec3)], shares: &[f32], ambient: Vec3, sky_fill: f32, to_eye: Vec3) -> Vec3 {
    const G: f32 = 0.7; // tunables: const (physics: Henyey-Greenstein of water drops, after many scatterings)
    let scattered = |(k, &(light, toward)): (usize, &(Vec3, Vec3))| {
        // A light at the horizon goes out over a degree or so, not in one frame.
        let up = (toward.y / 0.02).clamp(0.0, 1.0);
        let forward = -toward.dot(to_eye);
        let lobe = (1.0 - G * G) / (4.0 * std::f32::consts::PI * (1.0 + G * G - 2.0 * G * forward).max(1e-3).powf(1.5));
        light * shares.get(k).copied().unwrap_or(1.0) * up * (0.5 * std::f32::consts::FRAC_1_PI + 0.25 * lobe)
    };
    lights.iter().enumerate().map(scattered).sum::<Vec3>() + ambient + lights.iter().map(|&(light, toward)| sun_term(light, toward)).sum::<Vec3>() * sky_fill.max(0.0)
}

/// The look of one kind at one fall, in its air: the wind in its own frame, the fog's params.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn look(kind: Kind, s: &Spray, grow: f64, set: &WaterSpraySettings, light: Vec3, seen: f32, (wind, fog): (Vec3, Vec4)) -> Look {
    let rise = s.rise() as f32 * set.mist_height.max(0.0);
    let size = set.size.max(0.05) * grow as f32;
    let (size, life, alpha) = match kind {
        Kind::Drops => (DROP_M * size, flight(s) as f32 * 2.0, DROP_OPACITY),
        Kind::Mist => ((0.4 + 0.7 * rise) * size, set.mist_life_s.max(0.1), set.mist_opacity.clamp(0.0, 1.0)),
    };
    let k = kind as usize;
    Look { shape: Vec4::new(s.width as f32, s.drop as f32, s.run as f32, s.time as f32), light, seen, wind: wind * WIND_LOW, drag: DRAG[k], size, life, alpha, rise, fog }
}

/// Where the particles of `look` can be, in the fall's frame.
pub(crate) fn bounds(kind: Kind, look: &Look) -> Aabb {
    let [width, drop, run, time] = look.shape.to_array();
    let landing = 2.0 * drop / time.max(0.05);
    let carried = look.wind.abs() * look.life;
    let (aside, up) = match kind {
        Kind::Drops => (0.5 * landing * look.life.min(time.max(0.3)) + 0.5, drop + 0.5),
        Kind::Mist => (0.3 * landing / look.drag + 1.6 * look.size, 1.7 * look.rise + 1.6 * look.size),
    };
    let side = Vec3::new(0.5 * width + aside + carried.x, 0.0, aside + carried.z);
    Aabb::from_min_max(Vec3::new(-side.x, -0.5, -run - side.z), Vec3::new(side.x, up, side.z))
}

type Eyes<'w, 's> =
    Query<'w, 's, (&'static GlobalTransform, Option<&'static RenderLayers>, Option<&'static AmbientLight>, Option<&'static WaterMedium>), With<WaterCamera>>;
type Falls<'w, 's> = Query<'w, 's, (Entity, &'static FallSpray, &'static GlobalTransform, Option<&'static RenderLayers>, Option<&'static Children>, Option<&'static FallShade>)>;
type Driven<'w, 's> = Query<'w, 's, (&'static Cards, &'static mut EffectProperties, Option<&'static mut EffectSpawner>, &'static mut Aabb, &'static EffectMaterial)>;

/// The resources the spray is told by.
#[derive(bevy_ecs::system::SystemParam)]
struct Around<'w> {
    set: Res<'w, WaterSpraySettings>,
    quality: Option<Res<'w, WaterQuality>>,
    medium: Option<Res<'w, WaterMediumSettings>>,
    ambient: Option<Res<'w, GlobalAmbientLight>>,
    wind: Option<Res<'w, WaterWind>>,
    fog: Res<'w, TranslucentFog>,
}

/// Gives the nearest falls their effects, takes them from the others, and tells each what to do this frame.
#[allow(clippy::cast_possible_truncation, clippy::too_many_arguments)] // system parameters
fn spray(
    mut commands: Commands,
    around: Around,
    eyes: Eyes,
    falls: Falls,
    (mut driven, mut shaded): (Driven, Query<&mut Shaded>),
    lights: Query<LightItem>,
    mut assets: ResMut<Assets<EffectAsset>>,
    mut handles: Local<Option<[Handle<EffectAsset>; 2]>>,
) {
    if falls.is_empty() {
        return;
    }
    let Ok((eye_at, layers, own_ambient, under)) = eyes.single().or_else(|_| eyes.iter().next().ok_or(())) else { return };
    let eye = eye_at.translation();
    let layers = layers.cloned().unwrap_or_default();
    // Another world's falls stand in their own space.
    let (here, elsewhere): (Vec<_>, Vec<_>) = falls.iter().partition(|(_, _, _, l, ..)| l.cloned().unwrap_or_default().intersects(&layers));
    // Left behind: their effects go, or they run on unseen.
    for child in elsewhere.iter().filter_map(|f| f.4).flatten().copied().filter(|c| driven.contains(*c)) {
        commands.entity(child).despawn();
    }
    let sprays: Vec<Spray> = here.iter().map(|(_, f, at, ..)| Spray { at: at.translation().as_dvec3(), ..f.0 }).collect();
    let none = around.quality.as_deref() == Some(&WaterQuality::Low) || under.is_some_and(|m| m.drive == Drive::Deep);
    let plans = if none { Vec::new() } else { plan(&sprays, eye.as_dvec3(), &around.set) };
    for (i, (.., children, _)) in here.iter().enumerate() {
        if !plans.iter().any(|p| p.fall == i) {
            for child in children.iter().flat_map(|c| c.iter()).filter(|c| driven.contains(*c)) {
                commands.entity(child).despawn();
            }
        }
    }
    if plans.is_empty() {
        return;
    }
    let pairs = light_pairs(lights.iter());
    let ambient = view_ambient(own_ambient, around.ambient.as_deref());
    let sky_fill = around.medium.as_ref().map_or_else(|| WaterMediumSettings::default().sky_fill, |m| m.sky_fill);
    let wind = around.wind.as_ref().and_then(|w| w.weather).unwrap_or_default();
    let wind = Vec3::new(wind.x, 0.0, wind.y);
    let march = ShadeMarch { reach_m: around.set.shade_reach_m, steps: u32::try_from(around.set.shade_steps).unwrap_or(0) };
    let handles = handles.get_or_insert_with(|| [Kind::Drops, Kind::Mist].map(|k| assets.add(effects::asset(k))));
    for p in plans {
        let (entity, fall, at, layers, children, shade) = here[p.fall];
        let to_eye = eye - at.translation();
        let reach = around.set.reach_m.max(1.0);
        let seen = ((reach - to_eye.length()) / (FADE * reach)).clamp(0.0, 1.0);
        let shares = match (shade, shaded.get_mut(entity)) {
            (Some(shade), Ok(mut shaded)) => shaded.of(&shade.0, march, &pairs),
            _ => Vec::new(),
        };
        let light = light_of(&pairs, &shares, ambient, sky_fill, to_eye.normalize_or(Vec3::Y));
        let local_wind = at.rotation().inverse() * wind;
        let looks = [Kind::Drops, Kind::Mist].map(|k| look(k, &fall.0, p.grow[k as usize], &around.set, light, seen, (local_wind, around.fog.params)));
        let mut has = false;
        for child in children.iter().flat_map(|c| c.iter()) {
            let Ok((cards, properties, spawner, mut aabb, material)) = driven.get_mut(child) else { continue };
            // The fog's owner made another volume (its grid changed). Hanabi drops an effect's properties when the material of a
            // live one changes: new effects instead.
            if material.images.first() != Some(&around.fog.volume) {
                commands.entity(child).despawn();
                continue;
            }
            has = true;
            let k = cards.0 as usize;
            looks[k].write(properties);
            aabb.set_if_neq(bounds(cards.0, &looks[k]));
            if let Some(mut spawner) = spawner {
                let rate = (p.rates[k] as f32).into();
                if spawner.settings.count() != rate {
                    spawner.settings.set_count(rate);
                }
            }
        }
        if has {
            continue;
        }
        for kind in [Kind::Drops, Kind::Mist] {
            let k = kind as usize;
            let rate = SpawnerSettings::rate((p.rates[k] as f32).into());
            commands.spawn((
                Cards(kind),
                ParticleEffect::new(handles[k].clone()),
                EffectSpawner::new(&rate),
                looks[k].properties(),
                EffectMaterial { images: vec![around.fog.volume.clone()] },
                bounds(kind, &looks[k]),
                // Blended with the other translucents, by the foot's distance.
                DrawBand::Sorted,
                layers.cloned().unwrap_or_default(),
                ChildOf(entity),
            ));
        }
    }
}
