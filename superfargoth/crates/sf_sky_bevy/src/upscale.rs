//! Temporal resolve on the raster path ([`UpscalingSetting`] →
//! [`ActiveUpscaling`]): Bevy's TAA at native resolution, or DLSS Super
//! Resolution (cargo feature `dlss`, NVIDIA RTX), which falls back to TAA
//! where it isn't available, or FSR 3.1 (`sf_upscale_bevy`, every GPU) where
//! [`UpscalerChoice`] lets it. `Upscaling::Off` keeps MSAA (the Low preset).
//! On the ray-traced path DLSS Ray Reconstruction (`path.rs`) denoises and
//! upscales instead, at the same quality.
//!
//! All need jittered rendering, a depth prepass and motion vectors
//! (`TemporalAntiAliasing`, `Dlss` and `FsrUpscaling` require `TemporalJitter`, `MipBias`,
//! `DepthPrepass`, `MotionVectorPrepass`) and MSAA off. Turning one on
//! snapshots what the camera had; going back to `Off` (a settings change)
//! restores that. The motion vector prepass also gives every opaque prepass
//! draw a fragment stage, so Bevy 0.20's `VisibilityRange` dither works in
//! the prepass (a depth-only prepass has none: far-field.md "Bevy 0.20
//! pitfalls").

use bevy_anti_alias::taa::TemporalAntiAliasing;
use bevy_app::{App, Update};
use bevy_camera::Camera;
use bevy_core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass};
use bevy_ecs::prelude::*;
use bevy_light::ShadowFilteringMethod;
use bevy_render::camera::{MipBias, TemporalJitter};
use bevy_render::view::Msaa;

use crate::{ActiveRenderPath, RenderPathCamera, SkySystems};
use sf_sky::{RenderPath, Upscaler, Upscalers, Upscaling};
use sf_upscale_bevy::{FsrSupport, FsrUpscaling, FsrUpscalingPlugin};

/// The upscaling the player asked for (a graphics setting; change it at
/// runtime to switch).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpscalingSetting(pub Upscaling);

/// Which upscaler serves the qualities of [`UpscalingSetting`] (tunable `render.upscaler`), live.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpscalerChoice(pub Upscaler);

/// How much FSR sharpens, 0 to 1 (tunable `render.fsr.sharpness`), live.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct FsrSharpness(pub f32);

/// The network DLSS Super Resolution runs (tunable `render.dlss.model`), as NVIDIA's preset number; 0 = its own choice
/// for the mode. Changing it rebuilds the DLSS context, live.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DlssModel(u32);

impl DlssModel {
    /// The preset letters of `nvsdk_ngx_defs.h` that still name a network; anything else is the default.
    pub fn parse(letter: &str) -> Self {
        // tunables: const (external contract: NVSDK_NGX_DLSS_Hint_Render_Preset's numbers)
        Self(match letter {
            "e" => 5,
            "f" => 6,
            "j" => 10,
            "k" => 11,
            "l" => 12,
            "m" => 13,
            _ => 0,
        })
    }

    pub fn preset(self) -> u32 {
        self.0
    }
}

/// The temporal resolve actually running on the raster path:
/// [`UpscalingSetting`] by the upscaler this build and GPU support (else
/// TAA). On the ray-traced path it reports what the denoiser uses.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveUpscaling(pub Upscaling);

/// Set `reset` to drop the temporal history this frame (camera cuts,
/// teleports, floating-origin shifts whose motion vectors are wrong).
/// The plugin clears it after use.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TemporalHistory {
    pub reset: bool,
}

/// What this build and GPU support (filled once the renderer is up).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpscalingSupport {
    /// DLSS Super Resolution.
    pub dlss_super_resolution: bool,
    /// DLSS Ray Reconstruction (the ray-traced path's denoiser).
    pub dlss_ray_reconstruction: bool,
    /// FSR 3.1; goes back to false when it fails while it runs.
    pub fsr: bool,
}

impl UpscalingSupport {
    /// What the raster path can choose from.
    fn raster(self) -> Upscalers {
        Upscalers { dlss: self.dlss_super_resolution, fsr: self.fsr }
    }

    /// What the ray-traced path can: only DLSS denoises.
    fn ray_traced(self) -> Upscalers {
        Upscalers { dlss: self.dlss_ray_reconstruction, fsr: false }
    }
}

pub(crate) fn build(app: &mut App) {
    app.add_plugins(FsrUpscalingPlugin);
    init(app);
}

pub(crate) fn init(app: &mut App) {
    app.init_resource::<UpscalingSetting>()
        .init_resource::<UpscalerChoice>()
        .init_resource::<FsrSharpness>()
        .init_resource::<DlssModel>()
        .init_resource::<ActiveUpscaling>()
        .init_resource::<UpscalingSupport>()
        .init_resource::<TemporalHistory>()
        .add_systems(Update, (apply, shadow_filter_follows_jitter).chain().in_set(SkySystems::RenderPath).after(crate::path::PathSystems));
}

/// A camera whose `ShadowFilteringMethod::Temporal` was parked while it had no
/// `TemporalJitter` (`shadow_filter_follows_jitter`).
#[derive(Component)]
pub(crate) struct TemporalShadowsParked;

/// Temporal shadow filtering is a per-frame dithered kernel that only a temporal
/// resolve (TAA or DLSS, i.e. `TemporalJitter`) averages out; without one it is
/// fixed-pattern grain (shadow audit 2026-11-01). Hosts pick the filter once at
/// startup from the upscaling *setting*; this keeps it in step with what actually
/// runs: a camera that loses its jitter (`--dlss off`, F4 to native) falls back to
/// Gaussian and gets Temporal back with the jitter.
/// The cameras `shadow_filter_follows_jitter` keeps in step.
type FilteredCameras<'w, 's> = Query<'w, 's, (Entity, &'static mut ShadowFilteringMethod, Has<TemporalJitter>, Has<TemporalShadowsParked>), With<RenderPathCamera>>;

fn shadow_filter_follows_jitter(mut commands: Commands, mut cameras: FilteredCameras) {
    for (entity, mut filter, jitter, parked) in &mut cameras {
        if !jitter && *filter == ShadowFilteringMethod::Temporal {
            *filter = ShadowFilteringMethod::Gaussian;
            commands.entity(entity).insert(TemporalShadowsParked);
        } else if jitter && parked {
            *filter = ShadowFilteringMethod::Temporal;
            commands.entity(entity).remove::<TemporalShadowsParked>();
        }
    }
}

pub(crate) fn finish(app: &mut App) {
    #[cfg(feature = "dlss")]
    {
        use bevy_anti_alias::dlss::{DlssRayReconstructionSupported, DlssSuperResolutionSupported};
        let world = app.world();
        let support = UpscalingSupport {
            dlss_super_resolution: world.contains_resource::<DlssSuperResolutionSupported>(),
            dlss_ray_reconstruction: world.contains_resource::<DlssRayReconstructionSupported>(),
            ..Default::default()
        };
        log::info!("upscaling support: {support:?}");
        app.insert_resource(support);
    }
    let fsr = app.world().get_resource::<FsrSupport>().is_some_and(FsrSupport::available);
    app.world_mut().resource_mut::<UpscalingSupport>().fsr = fsr;
    let support = *app.world().resource::<UpscalingSupport>();
    let requested = app.world().resource::<UpscalingSetting>().0;
    let choice = app.world().resource::<UpscalerChoice>().0;
    let runs = requested.resolve(choice, support.raster());
    if runs != requested && choice != Upscaler::Fsr {
        #[cfg(feature = "dlss")]
        let reason = if dlss_wgpu::plugin_available() {
            "on this GPU or driver"
        } else {
            "(DLSS plugin package missing: `dlss/` next to the executable or $SF_DLSS_PLUGIN_DIR)"
        };
        #[cfg(not(feature = "dlss"))]
        let reason = "in this build (no `dlss` feature)";
        log::warn!("DLSS unavailable {reason}; {} instead", runs.label());
    }
}

/// Camera state before a temporal resolve changed it.
#[derive(Component, Clone, Copy)]
#[expect(clippy::struct_excessive_bools, reason = "one flag per marker component")]
pub(crate) struct UpscaleSnapshot {
    msaa: Msaa,
    depth: bool,
    motion_vectors: bool,
    jitter: bool,
    mip_bias: bool,
}

#[cfg(feature = "dlss")]
type DlssState = dlss::State;
#[cfg(not(feature = "dlss"))]
type DlssState = ();

#[allow(clippy::type_complexity, clippy::needless_pass_by_value)]
fn apply(
    mut commands: Commands,
    (setting, choice, model, sharpness): (Res<UpscalingSetting>, Res<UpscalerChoice>, Res<DlssModel>, Res<FsrSharpness>),
    (mut support, fsr_support): (ResMut<UpscalingSupport>, Option<Res<FsrSupport>>),
    path: Res<ActiveRenderPath>,
    mut active: ResMut<ActiveUpscaling>,
    mut history: ResMut<TemporalHistory>,
    mut cameras: Query<
        (
            Entity,
            Option<&mut TemporalAntiAliasing>,
            DlssState,
            (Option<&mut FsrUpscaling>, Option<&Camera>),
            Option<&UpscaleSnapshot>,
            Option<&Msaa>,
            (Has<DepthPrepass>, Has<MotionVectorPrepass>),
            (Has<TemporalJitter>, Has<MipBias>),
        ),
        With<RenderPathCamera>,
    >,
) {
    let raster = path.0 == RenderPath::Raster;
    if let Some(fsr) = fsr_support.map(|s| s.available())
        && support.fsr != fsr
    {
        support.fsr = fsr;
    }
    let resolved = setting.0.resolve(choice.0, if raster { support.raster() } else { support.ray_traced() });
    if active.0 != resolved {
        log::info!("upscaling: {} -> {}", active.0.label(), resolved.label());
        active.0 = resolved;
    }
    let temporal = raster && resolved.is_temporal();
    let want_taa = raster && resolved == Upscaling::Taa;
    for (entity, taa, dlss_state, (fsr, camera), snapshot, msaa, (depth, motion_vectors), (jitter, mip_bias)) in &mut cameras {
        let mut e = commands.entity(entity);
        if temporal && snapshot.is_none() {
            e.insert(UpscaleSnapshot { msaa: msaa.copied().unwrap_or_default(), depth, motion_vectors, jitter, mip_bias });
        }
        match (want_taa, taa) {
            (true, Some(mut taa)) => {
                if history.reset {
                    taa.reset = true;
                }
            }
            (true, None) => {
                e.insert((TemporalAntiAliasing::default(), Msaa::Off));
            }
            (false, Some(_)) => {
                e.remove::<TemporalAntiAliasing>();
            }
            (false, None) => {}
        }
        #[cfg(feature = "dlss")]
        dlss::sync(&mut e, dlss_state, raster, resolved, (setting.0, model.preset()), history.reset);
        #[cfg(not(feature = "dlss"))]
        let ((), _) = (dlss_state, &model);
        let output = camera.and_then(Camera::physical_target_size).map(|size| size.to_array());
        let wanted = match (resolved, output) {
            (Upscaling::Fsr(quality), Some(output)) if raster => Some((quality.ratio(output), sharpness.0)),
            _ => None,
        };
        match (wanted, fsr) {
            (Some((ratio, sharpness)), Some(mut fsr)) => {
                let now = FsrUpscaling { ratio, sharpness, reset: fsr.reset || history.reset, ..*fsr };
                fsr.set_if_neq(now);
            }
            (Some((ratio, sharpness)), None) => {
                e.insert((FsrUpscaling::new(ratio, sharpness), Msaa::Off));
            }
            (None, Some(_)) => {
                e.remove::<FsrUpscaling>();
            }
            (None, None) => {}
        }
        // Back to native MSAA raster: undo what the temporal resolve added.
        // On the ray-traced path Solari owns the camera; the snapshot waits
        // for the way back.
        if raster
            && !temporal
            && let Some(s) = snapshot
        {
            e.remove::<UpscaleSnapshot>().insert(s.msaa);
            if !s.depth {
                e.remove::<DepthPrepass>();
            }
            if !s.motion_vectors {
                e.remove::<MotionVectorPrepass>();
            }
            if !s.jitter {
                e.remove::<TemporalJitter>();
            }
            if !s.mip_bias {
                e.remove::<MipBias>();
            }
        }
    }
    history.reset = false;
}

/// DLSS Super Resolution on cameras; helpers shared with `path.rs`.
#[cfg(feature = "dlss")]
pub(crate) mod dlss {
    use bevy_anti_alias::dlss::{
        Dlss, DlssPerfQualityMode, DlssRayReconstructionFeature, DlssSuperResolutionFeature,
    };
    use bevy_ecs::prelude::*;
    use bevy_render::view::Msaa;

    use sf_sky::{UpscaleQuality, Upscaling};

    /// A camera's DLSS components (query data).
    pub(crate) type State = (
        Option<&'static mut Dlss<DlssSuperResolutionFeature>>,
        Option<&'static mut Dlss<DlssRayReconstructionFeature>>,
    );

    pub(crate) fn mode(quality: UpscaleQuality) -> DlssPerfQualityMode {
        match quality {
            UpscaleQuality::Auto => DlssPerfQualityMode::Auto,
            UpscaleQuality::Native => DlssPerfQualityMode::Dlaa,
            UpscaleQuality::Quality => DlssPerfQualityMode::Quality,
            UpscaleQuality::Balanced => DlssPerfQualityMode::Balanced,
            UpscaleQuality::Performance => DlssPerfQualityMode::Performance,
            UpscaleQuality::UltraPerformance => DlssPerfQualityMode::UltraPerformance,
        }
    }

    /// The Ray Reconstruction mode for a setting: its quality, or `Auto`
    /// when DLSS upscaling is off (the denoiser still runs).
    pub(crate) fn ray_reconstruction_mode(setting: Upscaling) -> DlssPerfQualityMode {
        match setting {
            Upscaling::Off | Upscaling::Taa => DlssPerfQualityMode::Auto,
            Upscaling::Dlss(q) | Upscaling::Fsr(q) => mode(q),
        }
    }

    /// Adds, updates or removes Super Resolution on one camera, and keeps
    /// Ray Reconstruction's mode in step with the setting.
    #[allow(clippy::type_complexity)]
    pub(super) fn sync(
        e: &mut EntityCommands,
        (sr, rr): (Option<Mut<Dlss<DlssSuperResolutionFeature>>>, Option<Mut<Dlss<DlssRayReconstructionFeature>>>),
        raster: bool,
        resolved: Upscaling,
        (setting, model): (Upscaling, u32),
        reset: bool,
    ) {
        if let Some(mut rr) = rr {
            let m = ray_reconstruction_mode(setting);
            if rr.perf_quality_mode != m {
                rr.perf_quality_mode = m;
            }
            if reset {
                rr.reset = true;
            }
        }
        let wanted = match resolved {
            Upscaling::Dlss(q) if raster => Some(mode(q)),
            _ => None,
        };
        match (wanted, sr) {
            (Some(m), Some(mut sr)) => {
                if sr.perf_quality_mode != m {
                    sr.perf_quality_mode = m;
                }
                if sr.model != model {
                    sr.model = model;
                }
                if reset {
                    sr.reset = true;
                }
            }
            (Some(m), None) => {
                e.insert((Dlss::<DlssSuperResolutionFeature> { perf_quality_mode: m, model, ..Dlss::default() }, Msaa::Off));
            }
            (None, Some(_)) => {
                e.remove::<Dlss<DlssSuperResolutionFeature>>();
            }
            (None, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(setting: Upscaling) -> App {
        let mut app = App::new();
        app.insert_resource(UpscalingSetting(setting))
            .insert_resource(ActiveRenderPath(RenderPath::Raster))
            .configure_sets(Update, (SkySystems::RenderPath, crate::path::PathSystems));
        init(&mut app);
        app
    }

    /// A camera with a picture of 2560x1440, on a machine without DLSS where FSR runs.
    fn fsr_app(upscaler: Upscaler) -> (App, Entity) {
        use bevy_camera::{ComputedCameraValues, RenderTargetInfo};
        let mut app = app(Upscaling::Dlss(sf_sky::UpscaleQuality::Quality));
        app.insert_resource(UpscalerChoice(upscaler)).insert_resource(UpscalingSupport { fsr: true, ..Default::default() });
        let target_info = Some(RenderTargetInfo { physical_size: bevy_math::UVec2::new(2560, 1440), scale_factor: 1.0 });
        let camera = Camera { computed: ComputedCameraValues { target_info, ..Default::default() }, ..Default::default() };
        let camera = app.world_mut().spawn((RenderPathCamera, camera, Msaa::Sample4)).id();
        app.update();
        (app, camera)
    }

    #[test]
    fn fsr_runs_only_where_it_is_asked_for() {
        let (app, camera) = fsr_app(Upscaler::default());
        assert!(app.world().get::<FsrUpscaling>(camera).is_none(), "off until the owner has seen it");
        assert!(app.world().get::<TemporalAntiAliasing>(camera).is_some());
    }

    /// The setting's quality and sharpness reach the camera live, a cut does, and `Off` gives the camera back.
    #[test]
    fn fsr_follows_its_settings_and_gives_the_camera_back() {
        let (mut app, camera) = fsr_app(Upscaler::Auto);
        let fsr = |app: &App| app.world().get::<FsrUpscaling>(camera).copied();
        assert_eq!(fsr(&app), Some(FsrUpscaling::new(1.5, 0.0)));
        assert_eq!(app.world().get::<Msaa>(camera), Some(&Msaa::Off));
        assert_eq!(app.world().resource::<ActiveUpscaling>().0.label(), "fsr quality");
        app.insert_resource(UpscalingSetting(Upscaling::Dlss(sf_sky::UpscaleQuality::Auto)))
            .insert_resource(FsrSharpness(0.5))
            .insert_resource(TemporalHistory { reset: true });
        app.update();
        assert_eq!(fsr(&app), Some(FsrUpscaling { reset: true, ..FsrUpscaling::new(2.0, 0.5) }));
        app.insert_resource(UpscalingSetting(Upscaling::Off));
        app.update();
        let world = app.world();
        assert!(world.get::<FsrUpscaling>(camera).is_none() && world.get::<TemporalJitter>(camera).is_none());
        assert!(world.get::<MotionVectorPrepass>(camera).is_none() && world.get::<DepthPrepass>(camera).is_none());
        assert_eq!(world.get::<Msaa>(camera), Some(&Msaa::Sample4));
    }

    #[test]
    fn where_fsr_fails_taa_takes_over() {
        let (mut app, camera) = fsr_app(Upscaler::Fsr);
        // Its support resource says false from the first failure on.
        app.init_resource::<FsrSupport>();
        app.update();
        assert!(!app.world().resource::<UpscalingSupport>().fsr);
        assert!(app.world().get::<FsrUpscaling>(camera).is_none());
        assert!(app.world().get::<TemporalAntiAliasing>(camera).is_some());
        assert_eq!(app.world().get::<Msaa>(camera), Some(&Msaa::Off));
    }

    #[cfg(not(feature = "dlss"))]
    #[test]
    fn without_dlss_upscaling_falls_back_to_taa() {
        let mut app = app(Upscaling::Dlss(sf_sky::UpscaleQuality::Quality));
        app.update();
        assert_eq!(app.world().resource::<ActiveUpscaling>().0, Upscaling::Taa);
    }

    #[test]
    fn every_network_the_tunable_offers_has_its_own_preset() {
        let presets: Vec<u32> =
            ["default", "e", "f", "j", "k", "l", "m"].iter().map(|c| DlssModel::parse(c).preset()).collect();
        assert_eq!(presets, [0, 5, 6, 10, 11, 12, 13]);
    }

    #[cfg(feature = "dlss")]
    #[test]
    fn a_change_of_network_reaches_the_camera() {
        use bevy_anti_alias::dlss::{Dlss, DlssSuperResolutionFeature};
        let mut app = app(Upscaling::Dlss(sf_sky::UpscaleQuality::Performance));
        app.insert_resource(UpscalingSupport { dlss_super_resolution: true, ..Default::default() });
        let cam = app.world_mut().spawn((RenderPathCamera, Msaa::Off)).id();
        app.update();
        let model = |app: &App| app.world().get::<Dlss<DlssSuperResolutionFeature>>(cam).expect("DLSS on").model;
        assert_eq!(model(&app), 0);
        app.insert_resource(DlssModel::parse("k"));
        app.update();
        assert_eq!(model(&app), 11);
    }

    /// TAA takes over the camera (jitter, prepasses, no MSAA); `Off` gives
    /// back exactly what it had.
    #[test]
    fn taa_snapshots_and_restores_the_camera() {
        let mut app = app(Upscaling::Taa);
        let cam = app.world_mut().spawn((RenderPathCamera, Msaa::Sample4)).id();
        app.update();
        let world = app.world();
        assert!(world.get::<TemporalAntiAliasing>(cam).is_some());
        assert_eq!(world.get::<Msaa>(cam), Some(&Msaa::Off));
        assert!(world.get::<MotionVectorPrepass>(cam).is_some() && world.get::<TemporalJitter>(cam).is_some());
        app.insert_resource(UpscalingSetting(Upscaling::Off));
        app.update();
        let world = app.world();
        assert!(world.get::<TemporalAntiAliasing>(cam).is_none());
        assert_eq!(world.get::<Msaa>(cam), Some(&Msaa::Sample4));
        assert!(world.get::<MotionVectorPrepass>(cam).is_none() && world.get::<TemporalJitter>(cam).is_none());
        assert!(world.get::<UpscaleSnapshot>(cam).is_none());
    }
}
