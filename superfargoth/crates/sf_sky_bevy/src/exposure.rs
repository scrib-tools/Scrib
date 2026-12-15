//! The one owner of the camera's exposure (exposure-tonemap.md "Exposure", `sf_sky::exposure`): every
//! camera that shows the sky ([`crate::SkyCamera`]) or states its place ([`CameraPlace`]).
//!
//! `Exposure` is always the place's reference EV100 (or the fixed one). In the `auto` mode the camera
//! also carries Bevy's `AutoExposure`, anchored: the GPU adapts around that reference, the view renders
//! at what it reads back, and `AutoExposureState` has the value. No `AutoExposure`, no metering pass:
//! `schedule` and `fixed` cost and draw what they did without this module.
//!
//! **Cuts** reset the adaptation: the meter's first reading is taken as it is, in the same frame, so
//! nothing ramps and the reference never shows. A cut is: the screen black in a transition (door, travel, load;
//! every frame, so the reading is the arrival's), another place, a reference that jumps (hours skipped),
//! a mode change (the component is new), or [`ExposureCut`] from the app.

use bevy_app::{App, Update};
use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_camera::{Camera3d, Exposure};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_post_process::auto_exposure::{AutoExposure, AutoExposureAnchor, AutoExposurePlugin, AutoExposureState};
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sf_sky::exposure::{self, Anchor, ExposureMode, ExposurePlace, ExposureSettings, meter_weight};
use sf_sky::{ExposureRange, RenderPath};
use sf_tunables_bevy::TunablesAppExt;
use sf_world_bevy::{FadePhase, FadeTransition};

use crate::{ActiveRenderPath, CurrentSky, SkyCamera, SkyConfig, SkySystems};

/// Where a camera stands, for its exposure. The app states it as the camera changes place; a
/// [`SkyCamera`] without one is under the sky.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
#[require(Exposure, ExposureReadout)]
pub enum CameraPlace {
    /// The sun's schedule.
    #[default]
    Sky,
    /// A place with its own light: its data, or the indoor tunables.
    Indoors(ExposurePlace),
}

/// The exposure settings, from their tunables.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraExposureConfig(pub ExposureSettings);

/// Ask for a cut: the next frame's adaptation starts at what it meters. Cleared after use.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExposureCut(pub bool);

/// Whether the renderer has the metering pass (`AutoExposurePlugin`); without it `auto` is `schedule`.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoExposureSupport(pub bool);

/// What the camera's exposure is made of this frame, for debugging ([`Self::describe`]). Never for
/// gameplay: the adapted value depends on the view and the frame rate.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ExposureReadout {
    /// What runs (`auto` without the metering pass runs the schedule).
    pub mode: ExposureMode,
    pub place: CameraPlace,
    /// The place's reference EV100 and the reading expected there.
    pub anchor: Anchor,
    /// What the meter read, 1-3 frames ago; `None` outside `auto` and until a readback after a cut.
    pub metered_ev100: Option<f32>,
    /// The exposure on screen.
    pub camera_ev100: f32,
    /// Frames that asked for a reset since the start.
    pub cuts: u32,
}

impl ExposureReadout {
    /// How far the scene meters off what its place expects, stops (positive: brighter).
    pub fn departure(&self) -> Option<f32> {
        self.metered_ev100.map(|m| m - self.anchor.expected_ev100)
    }

    /// One line: the `exposure` console command and the log after a cut.
    pub fn describe(&self) -> String {
        let place = match self.place {
            CameraPlace::Sky => "sky",
            CameraPlace::Indoors(_) => "indoors",
        };
        let (Some(metered), Some(departure)) = (self.metered_ev100, self.departure()) else {
            return format!("exposure: {} ({place}): camera EV100 {:.2}, reference {:.2}, no reading", self.mode.name(), self.camera_ev100, self.anchor.reference_ev100);
        };
        format!(
            "exposure: {} ({place}): metered EV100 {metered:.2}, expected {:.2}, departure {departure:+.2}, reference {:.2}, camera {:.2}",
            self.mode.name(),
            self.anchor.expected_ev100,
            self.anchor.reference_ev100,
            self.camera_ev100
        )
    }
}

pub(crate) fn build(app: &mut App) {
    type Config = CameraExposureConfig;
    app.init_resource::<CameraExposureConfig>().init_resource::<ExposureCut>().init_resource::<AutoExposureSupport>();
    let _b = app.add_tunable(&exposure::MODE).bind_resource(|c: &mut Config, v| c.0.mode = ExposureMode::parse(v).unwrap_or_default());
    let _b = app.add_tunable(&exposure::FIXED).bind_resource(|c: &mut Config, v| c.0.fixed_ev100 = v);
    let _b = app.add_tunable(&exposure::MAX).bind_resource(|c: &mut SkyConfig, v| c.0.exposure_range.max_ev100 = v);
    let _b = app.add_tunable(&exposure::DARK_NEAR).bind_resource(|c: &mut Config, v| c.0.adaptation.dark_near = v);
    let _b = app.add_tunable(&exposure::DARK_FAR).bind_resource(|c: &mut Config, v| c.0.adaptation.dark_far = v);
    let _b = app.add_tunable(&exposure::BRIGHT_NEAR).bind_resource(|c: &mut Config, v| c.0.adaptation.bright_near = v);
    let _b = app.add_tunable(&exposure::BRIGHT_FAR).bind_resource(|c: &mut Config, v| c.0.adaptation.bright_far = v);
    let _b = app.add_tunable(&exposure::KNEE).bind_resource(|c: &mut Config, v| c.0.adaptation.knee_stops = v);
    let _b = app.add_tunable(&exposure::SPEED_BRIGHT).bind_resource(|c: &mut Config, v| c.0.speeds.bright = v);
    let _b = app.add_tunable(&exposure::SPEED_DARK).bind_resource(|c: &mut Config, v| c.0.speeds.dark = v);
    let _b = app.add_tunable(&exposure::EASE).bind_resource(|c: &mut Config, v| c.0.speeds.ease_stops = v);
    let _b = app.add_tunable(&exposure::CUT).bind_resource(|c: &mut Config, v| c.0.cut_stops = v);
    let _b = app.add_tunable(&exposure::TRIM_DARK).bind_resource(|c: &mut Config, v| c.0.trim[0] = v);
    let _b = app.add_tunable(&exposure::TRIM_BRIGHT).bind_resource(|c: &mut Config, v| c.0.trim[1] = v);
    let _b = app.add_tunable(&exposure::CENTRE).bind_resource(|c: &mut Config, v| c.0.centre = v);
    let _b = app.add_tunable(&exposure::EXPECTED_NIGHT).bind_resource(|c: &mut Config, v| c.0.expected.night = v);
    let _b = app.add_tunable(&exposure::EXPECTED_HORIZON).bind_resource(|c: &mut Config, v| c.0.expected.horizon = v);
    let _b = app.add_tunable(&exposure::EXPECTED_DAY).bind_resource(|c: &mut Config, v| c.0.expected.day = v);
    let _b = app.add_tunable(&exposure::INDOOR).bind_resource(|c: &mut Config, v| c.0.indoor_ev100 = v);
    let _b = app.add_tunable(&exposure::INDOOR_EXPECTED).bind_resource(|c: &mut Config, v| c.0.indoor_expected = v);
    let _b = app.add_tunable(&exposure::COMPENSATION).bind_resource(|c: &mut Config, v| c.0.compensation_stops = v);
    app.add_systems(Update, drive.after(crate::evaluate_sky).in_set(SkySystems::Apply));
}

pub(crate) fn finish(app: &mut App) {
    app.insert_resource(AutoExposureSupport(app.is_plugin_added::<AutoExposurePlugin>()));
}

/// Width and height of the metering mask, texels (the shader reads the nearest one).
const MASK: (u16, u16) = (64, 36); // tunables: const (layout: 16:9, a fifth of the shader's 16 weight steps per texel)

/// The centre weight as the meter's mask.
fn metering_mask(centre: f32) -> Image {
    let (w, h) = MASK;
    let texel = |i: u16, n: u16| (f32::from(i) + 0.5) / f32::from(n);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a weight in 0..=1")]
    let data = (0..h).flat_map(|y| (0..w).map(move |x| (meter_weight(texel(x, w), texel(y, h), centre) * 255.0).round() as u8)).collect();
    let size = Extent3d { width: u32::from(w), height: u32::from(h), depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, data, TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD)
}

/// The GPU adaptation around `anchor` (vendored `AutoExposure`).
fn auto_exposure(s: &ExposureSettings, anchor: Anchor, range: ExposureRange, mask: Handle<Image>, pre_exposure: bool) -> AutoExposure {
    let a = &s.adaptation;
    let reference = anchor.reference_ev100;
    AutoExposure {
        filter: s.trim[0]..=1.0 - s.trim[1],
        speed_brighten: s.speeds.bright,
        speed_darken: s.speeds.dark,
        exponential_transition_distance: s.speeds.ease_stops,
        metering_mask: mask,
        // Relative to the camera's `Exposure`, positive brighter.
        correction_range: reference - range.max_ev100.max(range.min_ev100)..=reference - range.min_ev100,
        anchor: Some(AutoExposureAnchor {
            expected_ev100: anchor.expected_ev100,
            dark: [a.dark_near, a.dark_far],
            bright: [a.bright_near, a.bright_far],
            knee_stops: a.knee_stops,
        }),
        pre_exposure,
        ..AutoExposure::default()
    }
}

/// The camera this module drives, and what it writes on it.
type CameraItem = (
    Entity,
    Option<&'static SkyCamera>,
    Option<&'static CameraPlace>,
    &'static mut Exposure,
    &'static mut ExposureReadout,
    Option<&'static mut AutoExposure>,
    Option<&'static AutoExposureState>,
);

/// The cameras this module drives.
type Driven = (With<Camera3d>, Or<(With<SkyCamera>, With<CameraPlace>)>);

/// What decides the mode and the cuts.
type Inputs<'w> = (
    Res<'w, CameraExposureConfig>,
    Res<'w, SkyConfig>,
    Res<'w, CurrentSky>,
    Res<'w, ActiveRenderPath>,
    Res<'w, AutoExposureSupport>,
    Option<Res<'w, FadeTransition>>,
);

/// Writes every driven camera's exposure (module docs).
#[expect(clippy::float_cmp, reason = "exact: the mask's own input")]
fn drive(
    (config, sky_config, sky, path, support, fade): Inputs,
    mut request: ResMut<ExposureCut>,
    mut cameras: Query<CameraItem, Driven>,
    images: Option<ResMut<Assets<Image>>>,
    mut mask: Local<Option<(f32, Handle<Image>)>>,
    mut commands: Commands,
) {
    let (s, range) = (&config.0, &sky_config.0.exposure_range);
    let mode = if s.mode == ExposureMode::Auto && !support.0 { ExposureMode::Schedule } else { s.mode };
    let black = fade.is_some_and(|f| matches!(f.phase(), FadePhase::Cut | FadePhase::Hold { .. }));
    let asked = std::mem::take(&mut request.bypass_change_detection().0);
    if mode == ExposureMode::Auto
        && let Some(mut images) = images
        && mask.as_ref().is_none_or(|(centre, _)| *centre != s.centre)
    {
        *mask = Some((s.centre, images.add(metering_mask(s.centre))));
    }
    for (entity, sky_camera, place, mut exposure, mut readout, auto, state) in &mut cameras {
        if place.is_none() && sky_camera.is_some_and(|c| !c.exposure) {
            continue;
        }
        let place = place.copied().unwrap_or_default();
        let anchor = match &place {
            CameraPlace::Sky => s.outdoors(sky.0.ev100, sky.0.celestial.sun.elevation_deg()),
            CameraPlace::Indoors(p) => s.indoors(p, range),
        };
        let wanted = if mode == ExposureMode::Fixed { s.fixed() } else { anchor.reference_ev100 };
        if exposure.ev100 != wanted {
            exposure.ev100 = wanted;
        }
        let last = *readout;
        let jumped = (anchor.reference_ev100 - last.anchor.reference_ev100).abs() >= s.cut_stops;
        let cut = black || asked || jumped || place != last.place;
        let mut now = ExposureReadout { mode, place, anchor, metered_ev100: None, camera_ev100: wanted, cuts: last.cuts + u32::from(cut) };
        if mode == ExposureMode::Auto {
            let handle = mask.as_ref().map(|(_, h)| h.clone()).unwrap_or_default();
            // Ray Reconstruction isn't told a pre-exposure: there the image is corrected at tonemapping.
            let mut own = *s;
            if place == CameraPlace::Sky {
                own.adaptation = own.adaptation.dark_share(sky.0.deck.eye_dark);
            }
            let mut settings = auto_exposure(&own, anchor, *range, handle, path.0 == RenderPath::Raster);
            settings.reset = cut;
            match auto {
                Some(mut auto) => {
                    // A reset nothing has consumed yet stays (no renderer ran in between).
                    settings.reset |= auto.reset;
                    *auto = settings;
                    if !cut && let Some(AutoExposureState { ev100: Some(ev100), metered_ev100: Some(metered) }) = state {
                        now.metered_ev100 = Some(*metered);
                        now.camera_ev100 = *ev100;
                    }
                }
                None => {
                    commands.entity(entity).insert(settings);
                }
            }
        } else if auto.is_some() {
            commands.entity(entity).remove::<(AutoExposure, AutoExposureState)>();
        }
        readout.set_if_neq(now);
        // Once per cut, when the first reading is in: the line to correct `exposure.expected.*` from.
        if last.metered_ev100.is_none() && now.metered_ev100.is_some() || last.mode != now.mode {
            log::info!("{}", now.describe());
        }
    }
}
