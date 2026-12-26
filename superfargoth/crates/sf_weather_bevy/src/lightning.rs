//! Lightning from the frame's strikes: one envelope per strike ([`sf_weather::Strokes`]) drives its bolt, the light on
//! the land, the glow in the clouds and the rain.
//!
//! - [`CallLightning`]: a strike called by a spell, a quest or a test; `evaluate` adds it to the frame's own.
//! - [`apply_lightning`]: the live strikes ([`LightningFlash`]), each kept under the flash limit
//!   ([`sf_weather::FlashBudget`]); a shadowless directional light from the strongest one's azimuth; the clouds' `glows`;
//!   the thunder `distance / 343` s later.
//! - [`draw_bolts`]: a bolt is two ribbons facing the camera (the main channel and its branches, whose light differs:
//!   later strokes run down the main channel only), additive and unlit, in the fog and the clouds in front of it
//!   (`sf_atmos_bevy::FroxelFogMaterial`). The pool's pipeline compiles behind the loading screen: outdoors, its first
//!   frames draw a black bolt.

use std::sync::Arc;

use bevy_asset::{Assets, RenderAssetUsages};
use bevy_camera::visibility::{NoFrustumCulling, Visibility};
use bevy_camera::Camera;
use bevy_color::{Color, LinearRgba};
use bevy_ecs::prelude::*;
use bevy_light::{DirectionalLight, SunDisk};
use bevy_material::AlphaMode;
use bevy_math::{DVec2, DVec3, Dir3, Vec3, Vec4};
use bevy_mesh::{Indices, Mesh, Mesh3d, PrimitiveTopology};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_platform::time::Instant;
use bevy_time::{Real, Time};
use bevy_transform::components::{GlobalTransform, Transform};
use sf_atmos_bevy::{CloudCamera, CloudsOrigin, GlowReach, FroxelFogExt, FroxelFogMaterial, FroxelVolume};
use sf_diag_bevy::DiagCounters;
use sf_precip_bevy::Precip;
use sf_render_order_bevy::DrawBand;
use sf_sky_bevy::ExposureReadout;
use sf_tunables::{Def, Group, Lifetime, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_weather::bolt::{Bolt, Channel, generate};
use sf_weather::{BoltTerms, FlashBudget, LightningStrike, StrikeLand, Strokes};

use crate::{CurrentWeather, WeatherSound};

/// Lightning light at flash 1, lux (a near strike lights the land like a
/// cloudy day for an instant).
pub const LIGHTNING_LUX: f32 = 40_000.0;
/// Cloud ambient gain at flash 1 (the clouds light up from inside).
pub const LIGHTNING_CLOUD_GAIN: f32 = 6.0;
/// Strike elevation seen from the camera, radians (the flash comes from the
/// cloud base, not the horizon).
pub const LIGHTNING_ELEVATION: f32 = 0.95;
/// In-cloud glow at flash 1 (shader units, lux-like): see `cloud_trace.wesl`.
pub const LIGHTNING_GLOW: f32 = 30_000.0;
/// A strike lights the land (flash light, rain) within this distance, fading out by the second, meters.
pub const LIGHTNING_NEAR_M: [f32; 2] = [3_000.0, 9_000.0];
/// Height of the glow in the cloud layer (fraction of its thickness) of a strike without a bolt.
pub const LIGHTNING_GLOW_HEIGHT: f32 = 0.35;
/// Bolts drawn at once.
pub const BOLTS: usize = 4; // tunables: const (a pool's capacity; the flash limit keeps fewer alive)
/// Frames a black bolt is drawn after going outdoors, so that its pipeline is asked for before the first strike.
pub(crate) const WARM_FRAMES: u32 = 8; // tunables: const (one drawn frame asks for the pipeline; the rest cover a late camera)

/// `sky.lightning.bolt_brightness`: the main channel at a stroke's peak, against the scene's white. Relative to the
/// exposure, so a bolt blooms the same at noon and at dusk.
pub const BOLT_BRIGHTNESS: Def<f32> = def!(float "sky.lightning.bolt_brightness" = 60.0)
    .range(0.0, 1_000.0)
    .unit(Unit::Ratio)
    .help("Brightness of a lightning bolt, x the white of the picture (its glow is the bloom of it)")
    .source(Source::Guess)
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.lightning.bolt_px`: thickness of the main channel beyond [`BOLT_NEAR`], pixels.
pub const BOLT_PX: Def<f32> = def!(float "sky.lightning.bolt_px" = 3.0)
    .range(0.5, 20.0)
    .unit(Unit::Pixels)
    .help("Thickness of a lightning bolt on the screen (from the next strike on)")
    .source(Source::Guess)
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.lightning.bolt_near_m`: nearer than this a bolt grows on the screen as things do.
pub const BOLT_NEAR: Def<f32> = def!(float "sky.lightning.bolt_near_m" = 250.0)
    .range(10.0, 5_000.0)
    .unit(Unit::Meters)
    .help("Lightning bolts nearer than this look thicker the closer they are; farther ones keep one thickness")
    .source(Source::Guess)
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.lightning.bolt_far_m`: no bolt is drawn past this distance (its flash still lights the clouds).
pub const BOLT_FAR: Def<f32> = def!(float "sky.lightning.bolt_far_m" = 8_000.0)
    .range(0.0, 16_000.0)
    .unit(Unit::Meters)
    .help("How far lightning bolts are drawn; farther strikes only light up the clouds")
    .source(Source::Guess)
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.lightning.cloud_glow`: light of the cloud around a bolt, x [`LIGHTNING_GLOW`].
pub const CLOUD_GLOW: Def<f32> = def!(float "sky.lightning.cloud_glow" = 2.3)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Glow inside the clouds: how much a lightning bolt lights the cloud it comes out of")
    .source(Source::Guess)
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.lightning.cloud_glow_m`: that light falls to half this far from where the bolt enters the cloud.
pub const CLOUD_GLOW_REACH: Def<f32> = def!(float "sky.lightning.cloud_glow_m" = 600.0)
    .range(50.0, 5_000.0)
    .unit(Unit::Meters)
    .help("How far the glow inside the clouds reaches around a lightning bolt")
    .source(Source::Guess)
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.lightning.flash_max`: cap on the light of a flash on the land and in the clouds, against what the camera shows as
/// white ([`white_lux`]). Without it a flash that suits dusk is 200 times too bright for an eye opened to the night.
pub const FLASH_MAX: Def<f32> = def!(float "sky.lightning.flash_max" = 2.2)
    .range(0.0, 20.0)
    .unit(Unit::Ratio)
    .help("Strongest light of a lightning flash, x what shows a white wall as white; it caps the flash from dusk to dawn")
    .source(Source::Guess)
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.lightning.max_flashes`: strokes shown in any one second.
pub const MAX_FLASHES: Def<u32> = def!(count "sky.lightning.max_flashes" = 3)
    .range(0, 20)
    .unit(Unit::Count)
    .help("Most lightning flashes in any one second; the rest only thunder")
    .source(Source::Industry("WCAG 2.3.1 Three Flashes or Below Threshold"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.lightning.reduced`: the accessibility setting for flashing light.
pub const REDUCED: Def<bool> = def!(bool "sky.lightning.reduced" = false)
    .help("Reduced flashes: lightning is dimmer and flashes less often")
    .source(Source::Industry("Xbox Accessibility Guideline 118: photosensitivity"))
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.lightning.reduced_level`: x every light of a strike while [`REDUCED`].
pub const REDUCED_LEVEL: Def<f32> = def!(float "sky.lightning.reduced_level" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Brightness of lightning with reduced flashes, x normal")
    .source(Source::Guess)
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// `sky.lightning.reduced_flashes`: [`MAX_FLASHES`] while [`REDUCED`].
pub const REDUCED_FLASHES: Def<u32> = def!(count "sky.lightning.reduced_flashes" = 1)
    .range(0, 20)
    .unit(Unit::Count)
    .help("Most lightning flashes in any one second with reduced flashes")
    .source(Source::Guess)
    .group(Group::Sky)
    .lifetime(Lifetime::Live);

/// The tunables above as the systems read them.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LightningLook {
    pub bolt_brightness: f32,
    pub bolt_px: f32,
    pub bolt_near_m: f32,
    pub bolt_far_m: f32,
    pub cloud_glow: f32,
    pub cloud_glow_m: f32,
    pub flash_max: f32,
    pub max_flashes: u32,
    pub reduced: bool,
    pub reduced_level: f32,
    pub reduced_flashes: u32,
}

impl Default for LightningLook {
    fn default() -> Self {
        Self {
            bolt_brightness: BOLT_BRIGHTNESS.default_value(),
            bolt_px: BOLT_PX.default_value(),
            bolt_near_m: BOLT_NEAR.default_value(),
            bolt_far_m: BOLT_FAR.default_value(),
            cloud_glow: CLOUD_GLOW.default_value(),
            cloud_glow_m: CLOUD_GLOW_REACH.default_value(),
            flash_max: FLASH_MAX.default_value(),
            max_flashes: MAX_FLASHES.default_value(),
            reduced: REDUCED.default_value(),
            reduced_level: REDUCED_LEVEL.default_value(),
            reduced_flashes: REDUCED_FLASHES.default_value(),
        }
    }
}

impl LightningLook {
    /// x every light of a strike.
    pub fn gain(&self) -> f32 {
        if self.reduced { self.reduced_level } else { 1.0 }
    }

    /// x the light of a strike on the land and in the clouds, for a camera at `ev100`: [`LIGHTNING_LUX`] stays within
    /// [`FLASH_MAX`].
    pub fn exposed(&self, ev100: f32) -> f32 {
        (self.flash_max * white_lux(ev100) / LIGHTNING_LUX).clamp(0.0, 1.0)
    }

    fn flashes_per_second(&self) -> usize {
        (if self.reduced { self.reduced_flashes } else { self.max_flashes }) as usize
    }
}

pub(crate) fn add_tunables(app: &mut bevy_app::App) {
    let _bound = app.add_tunable(&BOLT_BRIGHTNESS).bind_resource(|s: &mut LightningLook, v| s.bolt_brightness = v);
    let _bound = app.add_tunable(&BOLT_PX).bind_resource(|s: &mut LightningLook, v| s.bolt_px = v);
    let _bound = app.add_tunable(&BOLT_NEAR).bind_resource(|s: &mut LightningLook, v| s.bolt_near_m = v);
    let _bound = app.add_tunable(&BOLT_FAR).bind_resource(|s: &mut LightningLook, v| s.bolt_far_m = v);
    let _bound = app.add_tunable(&CLOUD_GLOW).bind_resource(|s: &mut LightningLook, v| s.cloud_glow = v);
    let _bound = app.add_tunable(&CLOUD_GLOW_REACH).bind_resource(|s: &mut LightningLook, v| s.cloud_glow_m = v);
    let _bound = app.add_tunable(&FLASH_MAX).bind_resource(|s: &mut LightningLook, v| s.flash_max = v);
    let _bound = app.add_tunable(&MAX_FLASHES).bind_resource(|s: &mut LightningLook, v| s.max_flashes = v);
    let _bound = app.add_tunable(&REDUCED).bind_resource(|s: &mut LightningLook, v| s.reduced = v);
    let _bound = app.add_tunable(&REDUCED_LEVEL).bind_resource(|s: &mut LightningLook, v| s.reduced_level = v);
    let _bound = app.add_tunable(&REDUCED_FLASHES).bind_resource(|s: &mut LightningLook, v| s.reduced_flashes = v);
}

/// The world's land for the strikes' targets, from the host. Absent until it knows it: the flashes then stay in the clouds.
#[derive(Resource, Clone)]
pub struct StrikeGroundLand(pub Arc<dyn StrikeLand>);

/// Asks for a strike now. Every co-op peer that gets the same message draws the same bolt.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct CallLightning {
    /// World X, Z.
    pub at: DVec2,
    /// Strikes exactly here at this altitude (a spell's target); `None`: the highest place around `at`.
    pub altitude: Option<f32>,
    pub seed: u64,
}

/// The light that shows a white wall as white at `ev100`, lux (Bevy's exposure: luminance / (1.2 x 2^EV100)).
pub fn white_lux(ev100: f32) -> f32 {
    std::f32::consts::PI * 1.2 * ev100.exp2()
}

/// How much a strike at `distance_m` lights the land: 1 near, 0 past the far edge.
pub fn near_factor(distance_m: f32) -> f32 {
    let t = ((distance_m - LIGHTNING_NEAR_M[0]) / (LIGHTNING_NEAR_M[1] - LIGHTNING_NEAR_M[0])).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// A strike whose light still shows.
#[derive(Clone, Debug)]
pub struct LiveStrike {
    pub strike: LightningStrike,
    /// Real seconds (the app's clock).
    pub born: f64,
    /// Its strokes that the flash limit let through.
    pub strokes: Strokes,
    /// Its bolt, from the foot up into the cloud, relative to the foot. `None`: it has no target.
    pub bolt: Option<Arc<Bolt>>,
}

impl LiveStrike {
    fn new(strike: LightningStrike, born: f64, strokes: Strokes) -> Self {
        let bolt = strike.foot.map(|f| Arc::new(generate(&strike.bolt.shape, strike.seed, Vec3::ZERO, strike.cloud_base_m + strike.bolt.into_cloud_m - f.ground)));
        Self { strike, born, strokes, bolt }
    }

    /// Where the bolt enters the cloud, in the world.
    fn entry(&self) -> Option<DVec3> {
        let foot = self.strike.foot?;
        let up = self.strike.cloud_base_m - foot.ground;
        let p = self.bolt.as_ref()?.channels.first()?.points.iter().find(|p| p.y >= up)?;
        Some(DVec3::new(foot.pos.x, f64::from(foot.ground), foot.pos.y) + p.as_dvec3())
    }

    /// Seconds after `born` from which nothing of it shows.
    fn life_s(&self) -> f64 {
        self.strokes.strokes.last().map_or(0.0, |(at, _)| at + 1.0) + 8.0 * f64::from(self.strike.fade_s.max(0.05))
    }
}

/// The strikes that show now.
#[derive(Resource, Clone, Debug, Default)]
pub struct LightningFlash {
    pub live: Vec<LiveStrike>,
    /// Their light on the land at the camera this frame (0 = none).
    pub level: f32,
    /// This frame, real seconds: a stroke's light is its mean over it.
    pub span: [f64; 2],
}

impl LightningFlash {
    /// `of` a live strike's strokes over this frame.
    fn light(&self, live: &LiveStrike, of: impl Fn(&Strokes, f64, f64) -> f64) -> f32 {
        #[expect(clippy::cast_possible_truncation, reason = "a light level")]
        let light = of(&live.strokes, self.span[0] - live.born, self.span[1] - live.born) as f32;
        light * live.strike.flash
    }
}

/// The lightning's directional light (spawned on the first strike).
#[derive(Component)]
pub struct LightningLight;

/// What a flash leaves behind it.
#[derive(Resource, Default)]
pub struct LightningDue {
    /// Thunder waiting for its sound to arrive: (due, real s; strike).
    thunder: Vec<(f64, LightningStrike)>,
    /// The clouds' ambient from before the flash that raises it.
    cloud_base: Option<f32>,
}

impl LightningDue {
    /// Plays what has arrived by `now`.
    fn play(&mut self, now: f64, sounds: &mut MessageWriter<WeatherSound>) {
        self.thunder.retain(|(due, s)| {
            if *due > now {
                return true;
            }
            if let Some(sound) = &s.thunder {
                sounds.write(WeatherSound::OneShot { sound: sound.clone(), volume: s.thunder_volume(), azimuth: s.azimuth, distance_m: s.distance_m });
            }
            false
        });
    }
}

/// The direction the lightning light shines (from the strike, high up).
pub fn lightning_direction(azimuth: f32) -> Vec3 {
    let (s, c) = azimuth.sin_cos();
    let e = LIGHTNING_ELEVATION;
    -Vec3::new(c * e.cos(), e.sin(), s * e.cos())
}

fn tint([r, g, b]: [f32; 3]) -> Color {
    Color::LinearRgba(LinearRgba::rgb(r, g, b))
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::cast_possible_truncation, clippy::many_single_char_names)]
pub fn apply_lightning(
    mut commands: Commands,
    current: Res<CurrentWeather>,
    look: Res<LightningLook>,
    real: Option<Res<Time<Real>>>,
    mut flash: ResMut<LightningFlash>,
    mut budget: Local<FlashBudget>,
    mut pending: ResMut<LightningDue>,
    origin: Option<Res<CloudsOrigin>>,
    mut sounds: MessageWriter<WeatherSound>,
    mut light: Query<(&mut DirectionalLight, &mut Transform, &mut Visibility), With<LightningLight>>,
    clouds: Option<ResMut<sf_atmos_bevy::Clouds>>,
    glow_reach: Option<ResMut<GlowReach>>,
    cameras: Query<&ExposureReadout, With<CloudCamera>>,
    mut exposed: Local<Option<f32>>,
    counters: Option<Res<DiagCounters>>,
) {
    let t0 = Instant::now();
    let (now, dt) = real.map_or((0.0, 0.0), |r| (r.elapsed_secs_f64(), r.delta_secs_f64()));
    let flash = &mut *flash;
    flash.span = [now - dt, now];
    flash.live.retain(|l| now - l.born < l.life_s());
    // The camera's exposure from before the flash, so that the eye closing on it does not raise it. No camera: uncapped.
    if flash.live.is_empty() || exposed.is_none() {
        *exposed = cameras.iter().next().map(|c| c.camera_ev100);
    }
    let cap = exposed.map_or(1.0, |ev100| look.exposed(ev100));
    if current.valid {
        for s in &current.frame.lightning {
            pending.thunder.push((now + f64::from(s.thunder_delay_s()), s.clone()));
            // It struck during this frame's step.
            let (born, mut strokes) = (now - dt, s.strokes());
            if budget.limit(&mut strokes, born, look.flashes_per_second()) {
                flash.live.push(LiveStrike::new(s.clone(), born, strokes));
            }
        }
    }
    // Their light here, and the strongest one's.
    let lights: Vec<f32> = flash
        .live
        .iter()
        .map(|l| flash.light(l, Strokes::flash) * l.strike.pos.map_or(1.0, |_| near_factor(l.strike.distance_m)) * look.gain())
        .collect();
    let level: f32 = lights.iter().sum();
    flash.level = if level > 1e-3 { level.min(look.gain()) } else { 0.0 };
    let strongest = (0..lights.len()).max_by(|a, b| lights[*a].total_cmp(&lights[*b])).map(|i| &flash.live[i].strike);
    pending.play(now, &mut sounds);
    // The light.
    let on = flash.level > 0.0;
    if let Ok((mut l, mut tf, mut vis)) = light.single_mut() {
        let lux = LIGHTNING_LUX * flash.level * cap;
        if (l.illuminance - lux).abs() > 1e-2 {
            l.illuminance = lux;
        }
        if on && let Some(s) = strongest {
            let to = Dir3::new(lightning_direction(s.azimuth)).unwrap_or(Dir3::NEG_Y);
            let want = Transform::IDENTITY.looking_to(to, Vec3::Y);
            if *tf != want {
                *tf = want;
            }
            if l.color != tint(s.bolt.tint) {
                l.color = tint(s.bolt.tint);
            }
        }
        let want = if on { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
    } else if !flash.live.is_empty() {
        commands.spawn((
            LightningLight,
            DirectionalLight { illuminance: 0.0, shadow_maps_enabled: false, ..DirectionalLight::default() },
            // No disc of it, in the sky or through cloth (none given means the sun's).
            SunDisk { intensity: 0.0, ..SunDisk::EARTH },
            Transform::IDENTITY,
            Visibility::Hidden,
            Name::new("weather/lightning"),
        ));
    }
    // Cloud glow. World-anchored strikes glow where they are (the clouds' `glows`, whatever the
    // distance: a distant storm lights up alone): softly around the place where a drawn bolt enters the cloud,
    // else through the layer at the strike's own position. A camera-relative strike raises the look's ambient
    // everywhere, restored after.
    if let Some(mut clouds) = clouds {
        let mut live: Vec<(f32, Vec4, f32)> = Vec::new();
        let o = origin.map_or(DVec3::ZERO, |o| o.0);
        let w = &clouds.settings.weather;
        let y = f64::from(w.base + w.thickness * LIGHTNING_GLOW_HEIGHT);
        for l in &flash.live {
            let g = flash.light(l, Strokes::flash) * look.gain();
            if g > 1e-3
                && let Some(p) = l.strike.pos
            {
                let entry = l.entry().filter(|_| l.strike.distance_m < look.bolt_far_m);
                let (at, g, reach) = entry.map_or((DVec3::new(p.x, y, p.y), g, sf_atmos_bevy::GLOW_REACH_M), |e| (e, g * look.cloud_glow, look.cloud_glow_m));
                live.push((g, (at - o).as_vec3().extend(g * LIGHTNING_GLOW * cap), reach));
            }
        }
        live.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut slots = [Vec4::ZERO; sf_atmos_bevy::GLOWS];
        let mut reaches = GlowReach::default();
        for (i, (_, v, reach)) in live.iter().take(slots.len()).enumerate() {
            slots[i] = *v;
            reaches.0[i] = *reach;
        }
        if clouds.glows != slots {
            clouds.glows = slots;
        }
        if let Some(mut r) = glow_reach
            && *r != reaches
        {
            *r = reaches;
        }
        if on && strongest.is_some_and(|s| s.pos.is_none()) {
            let base = *pending.cloud_base.get_or_insert(clouds.settings.look.ambient);
            clouds.settings.look.ambient = base * (1.0 + LIGHTNING_CLOUD_GAIN * flash.level);
        } else if let Some(base) = pending.cloud_base.take() {
            clouds.settings.look.ambient = base;
        }
    }
    if let Some(c) = counters {
        c.add_named("weather/fx/ms", sf_diag_bevy::sf_diag::unit::MS, t0.elapsed().as_secs_f64() * 1000.0);
    }
}

/// How a bolt's ribbons are cut for a camera.
#[derive(Clone, Copy, Debug)]
pub struct RibbonView {
    /// The camera, relative to the bolt's foot.
    pub eye: Vec3,
    /// Size of a pixel at 1 m, meters.
    pub pixel: f32,
    /// [`BOLT_PX`], [`BOLT_NEAR`].
    pub px: f32,
    pub near_m: f32,
    /// Heights above the foot between which the bolt fades into the cloud.
    pub fade: [f32; 2],
}

/// Ribbon half width against the channel's: the light falls off from the middle to the edges.
const FALLOFF: f32 = 1.25; // tunables: const (the profile's shape; the thickness is `bolt_px`)
/// A channel is drawn at least this wide and dimmed instead, so that thin branches do not break up into dots.
const MIN_PX: f32 = 1.0; // tunables: const (one pixel)

/// The channels as ribbons that face `view.eye`: three vertices a node, the light in the vertex color, full in the
/// middle and none at the edges.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub fn ribbons<'a>(channels: impl Iterator<Item = &'a Channel>, view: &RibbonView) -> Mesh {
    let (mut positions, mut colors, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for c in channels.filter(|c| c.points.len() > 1) {
        let last = c.points.len() - 1;
        for (i, p) in c.points.iter().enumerate() {
            let along = c.points[(i + 1).min(last)] - c.points[i.saturating_sub(1)];
            let to_eye = view.eye - *p;
            let side = along.cross(to_eye).try_normalize().unwrap_or(Vec3::X);
            let distance = to_eye.length();
            let wanted = view.px * c.ratio * view.pixel * distance.max(view.near_m);
            let width = wanted.max(MIN_PX * view.pixel * distance);
            // A branch thins out to its tip.
            let tip = if c.level == 0 { 1.0 } else { 1.0 - i as f32 / last as f32 };
            let cloud = ((view.fade[1] - p.y) / (view.fade[1] - view.fade[0]).max(1e-3)).clamp(0.0, 1.0);
            let light = wanted / width * c.ratio * tip * cloud * cloud;
            let base = positions.len() as u32;
            for (offset, light) in [(-1.0, 0.0), (0.0, light), (1.0, 0.0)] {
                positions.push((*p + side * (offset * FALLOFF * width)).to_array());
                colors.push([light, light, light, 1.0]);
            }
            if i > 0 {
                for k in [0, 1] {
                    let (a, b) = (base - 3 + k, base + k);
                    indices.extend([a, a + 1, b, b, a + 1, b + 1]);
                }
            }
        }
    }
    if positions.is_empty() {
        // An empty vertex buffer cannot be drawn: one point-sized triangle instead.
        positions = vec![[0.0; 3]; 3];
        colors = vec![[0.0, 0.0, 0.0, 1.0]; 3];
        indices = vec![0, 1, 2];
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
}

/// A part of a pooled bolt: the main channel (`false`) or its branches.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoltPart {
    pub slot: usize,
    pub branches: bool,
}

/// A strike's bolt in the pool.
struct Drawn {
    seed: u64,
    born: f64,
    /// World position of its foot.
    foot: DVec3,
}

#[derive(Resource, Default)]
pub struct BoltPool {
    slots: [Option<Drawn>; BOLTS],
    /// Outdoors last frame, and frames of the warm-up left.
    outdoors: bool,
    warm: u32,
    spawned: bool,
    /// The last look at the pool found no bolt and no warm-up, and hid it whole.
    hidden: bool,
}

/// Precipitation is on: the camera is outdoors.
fn is_outdoors(precip: Option<&Precip>) -> bool {
    precip.is_none_or(|p| p.enabled)
}

/// Lightning has something to do: a strike this frame, one that shows, its thunder or the clouds' light still to come back,
/// or a pool that is not hidden yet or has to warm up. After [`WeatherSystems::Evaluate`](crate::WeatherSystems::Evaluate).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn lightning_waits(current: Res<CurrentWeather>, flash: Res<LightningFlash>, due: Res<LightningDue>, pool: Res<BoltPool>, precip: Option<Res<Precip>>) -> bool {
    let struck = current.valid && !current.frame.lightning.is_empty();
    let left = !due.thunder.is_empty() || due.cloud_base.is_some();
    struck || !flash.live.is_empty() || left || !pool.hidden || pool.outdoors != is_outdoors(precip.as_deref())
}

fn black() -> StandardMaterial {
    StandardMaterial { base_color: Color::BLACK, unlit: true, alpha_mode: AlphaMode::Add, cull_mode: None, double_sided: true, fog_enabled: false, ..StandardMaterial::default() }
}

/// The ribbons of `bolt`: main channel, branches.
fn cut(bolt: &Bolt, view: &RibbonView) -> [Mesh; 2] {
    [ribbons(bolt.channels.iter().filter(|c| c.level == 0), view), ribbons(bolt.channels.iter().filter(|c| c.level > 0), view)]
}

// `born` is copied, never computed twice: its exact compare names the strike.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::type_complexity, clippy::float_cmp)]
pub fn draw_bolts(
    mut commands: Commands,
    flash: Res<LightningFlash>,
    look: Res<LightningLook>,
    precip: Option<Res<Precip>>,
    origin: Option<Res<CloudsOrigin>>,
    volume: Option<Res<FroxelVolume>>,
    cameras: Query<(&Camera, &GlobalTransform), With<CloudCamera>>,
    (meshes, materials): (Option<ResMut<Assets<Mesh>>>, Option<ResMut<Assets<FroxelFogMaterial>>>),
    mut pool: ResMut<BoltPool>,
    mut parts: Query<(&BoltPart, &Mesh3d, &MeshMaterial3d<FroxelFogMaterial>, &mut Transform, &mut Visibility)>,
) {
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else { return };
    if !pool.spawned {
        pool.spawned = true;
        for slot in 0..BOLTS {
            for branches in [false, true] {
                let extension = volume.as_deref().map(FroxelFogExt::new).unwrap_or_default();
                commands.spawn((
                    BoltPart { slot, branches },
                    Mesh3d(meshes.add(ribbons(std::iter::empty(), &RibbonView { eye: Vec3::Y, pixel: 1.0, px: 1.0, near_m: 1.0, fade: [0.0, 1.0] }))),
                    MeshMaterial3d(materials.add(FroxelFogMaterial { base: black(), extension })),
                    Transform::IDENTITY,
                    Visibility::Hidden,
                    // The warm-up must be drawn wherever the camera looks. No AABB: sorted by its foot.
                    NoFrustumCulling,
                    DrawBand::Sorted,
                    Name::new(if branches { "weather/bolt/branches" } else { "weather/bolt/channel" }),
                ));
            }
        }
        return;
    }
    let camera = cameras.iter().find(|(c, _)| c.is_active);
    let outdoors = is_outdoors(precip.as_deref());
    let pool = &mut *pool;
    if outdoors && !pool.outdoors {
        pool.warm = WARM_FRAMES;
        pool.hidden = false;
    }
    pool.outdoors = outdoors;
    let Some((camera, at)) = camera else {
        // Indoors the host may take the camera away first: the pool is put away without it, and then rests.
        if !outdoors {
            pool.slots = Default::default();
            pool.warm = 0;
            pool.hidden = true;
            for (.., mut vis) in &mut parts {
                vis.set_if_neq(Visibility::Hidden);
            }
        }
        return;
    };
    let warm = pool.warm > 0;
    pool.warm = pool.warm.saturating_sub(1);

    let origin = origin.map_or(DVec3::ZERO, |o| o.0);
    let eye = origin + at.translation().as_dvec3();
    // A pixel at 1 m: 2 tan(fov / 2) / height.
    let height = camera.physical_viewport_size().map_or(1080.0, |s| s.y.max(1) as f32);
    let pixel = 2.0 / (camera.clip_from_view().y_axis.y.abs().max(1e-3) * height);

    for drawn in &mut pool.slots {
        if drawn.as_ref().is_some_and(|d| !outdoors || !flash.live.iter().any(|l| l.strike.seed == d.seed && l.born == d.born)) {
            *drawn = None;
        }
    }
    let mut fresh: [Option<[Mesh; 2]>; BOLTS] = std::array::from_fn(|_| None);
    for l in flash.live.iter().filter(|l| outdoors && l.strike.distance_m < look.bolt_far_m) {
        let (Some(foot), Some(bolt)) = (l.strike.foot, &l.bolt) else { continue };
        if pool.slots.iter().flatten().any(|d| d.seed == l.strike.seed && d.born == l.born) {
            continue;
        }
        let Some(slot) = pool.slots.iter().position(Option::is_none) else { break };
        let at = DVec3::new(foot.pos.x, f64::from(foot.ground), foot.pos.y);
        let base = l.strike.cloud_base_m - foot.ground;
        let top = base + l.strike.bolt.into_cloud_m;
        let view = RibbonView { eye: (eye - at).as_vec3(), pixel, px: look.bolt_px, near_m: look.bolt_near_m, fade: [base.min(top), top] };
        fresh[slot] = Some(cut(bolt, &view));
        pool.slots[slot] = Some(Drawn { seed: l.strike.seed, born: l.born, foot: at });
    }
    if warm && fresh[0].is_none() && pool.slots[0].is_none() {
        let b = BoltTerms::default();
        let view = RibbonView { eye: Vec3::new(100.0, 0.0, 0.0), pixel, px: look.bolt_px, near_m: look.bolt_near_m, fade: [100.0, 200.0] };
        fresh[0] = Some(cut(&generate(&b.shape, 1, Vec3::ZERO, 200.0), &view));
    }
    pool.hidden = !warm && pool.slots.iter().all(Option::is_none);
    for (part, mesh, material, mut tf, mut vis) in &mut parts {
        if let Some(cut) = &mut fresh[part.slot] {
            let new = std::mem::replace(&mut cut[usize::from(part.branches)], Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD));
            let _ = meshes.insert(mesh.id(), new);
        }
        let drawn = pool.slots[part.slot].as_ref();
        let live = drawn.and_then(|d| flash.live.iter().find(|l| l.strike.seed == d.seed && l.born == d.born));
        let color = live.map_or(LinearRgba::BLACK, |l| {
            let level = flash.light(l, if part.branches { Strokes::branches } else { Strokes::channel }) * look.gain() * look.bolt_brightness;
            let [r, g, b] = l.strike.bolt.tint;
            LinearRgba::rgb(r * level, g * level, b * level)
        });
        let shown = drawn.is_some() && color.red.max(color.green).max(color.blue) > 1e-3;
        if shown || (warm && part.slot == 0) {
            if let Some(mut m) = materials.get_mut(material.id()) {
                m.base.base_color = Color::LinearRgba(color);
            }
            let place = drawn.map_or(at.translation(), |d| (d.foot - origin).as_vec3());
            if tf.translation != place {
                tf.translation = place;
            }
        }
        let want = if shown || (warm && part.slot == 0) { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
    }
}

/// The systems [`lightning_waits`] stands before, for the tests that count their runs.
#[cfg(test)]
pub(crate) fn resting() -> Vec<bevy_ecs::schedule::InternedSystemSet> {
    use crate::counts::of;
    vec![of(apply_lightning), of(draw_bolts)]
}

/// The next frame runs whatever happens: as if there were no condition.
#[cfg(test)]
pub(crate) fn wake(world: &mut World) {
    world.resource_mut::<BoltPool>().hidden = false;
}
