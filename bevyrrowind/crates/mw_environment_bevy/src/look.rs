//! The image's look on the managed views (`sf_sky_bevy::ViewQualityCamera`), as live tunables (spec
//! `superfargoth/docs/specs/exposure-tonemap.md` "Look"): the tonemapper (`render.tonemap`), the grade (`render.grade.*`,
//! Bevy `ColorGrading`) and sharpening (`render.sharpen`, Bevy `ContrastAdaptiveSharpening`). [`LookPlugin`] registers them
//! and writes the views when one changes or a view appears, as `render.bloom` does ([`crate::quality_tunables`]).
//!
//! They name no game: they belong beside the views in `sf_sky_bevy`, which is over the crate size limit and may not grow
//! (`tools/crate-graph.mjs size`); they move there with its split. Every default is Bevy's own (`TonyMcMapface`, an identity
//! grade, no sharpening): nothing changes until a value is set.

use bevy_anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_render::view::{ColorGrading, Tonemapping};
use sf_sky_bevy::ViewQualityCamera;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Group, Id, Source, Unit, def};
use sf_tunables_bevy::{Tunables, TunablesAppExt};

/// [`TONEMAP`]'s choices: all ten of Bevy 0.20 (the game's Bevy has `tonemapping_luts`, so `AgX`, `TonyMcMapface` and
/// Blender Filmic are there), in [`TONEMAPPERS`]' order.
pub const TONEMAP_NAMES: &[&str] = &[
    "none",
    "linear",
    "reinhard",
    "reinhard_luminance",
    "aces_fitted",
    "agx",
    "somewhat_boring_display_transform",
    "tony_mcmapface",
    "blender_filmic",
    "khronos_pbr_neutral",
];

/// Bevy's tonemappers, named by [`TONEMAP_NAMES`].
pub const TONEMAPPERS: [Tonemapping; 10] = [
    Tonemapping::None,
    Tonemapping::Linear,
    Tonemapping::Reinhard,
    Tonemapping::ReinhardLuminance,
    Tonemapping::AcesFitted,
    Tonemapping::AgX,
    Tonemapping::SomewhatBoringDisplayTransform,
    Tonemapping::TonyMcMapface,
    Tonemapping::BlenderFilmic,
    Tonemapping::KhronosPbrNeutral,
];

/// `render.tonemap`: Bevy's `Tonemapping` on the views.
pub const TONEMAP: Def<&'static str> = def!(choice "render.tonemap" = "tony_mcmapface")
    .choices(TONEMAP_NAMES)
    .help("Tonemapper (display transform) of the camera: Bevy's ten; `none` also drops the exposure and the grade")
    .source(Source::BevyDefault("bevy_render::view::Tonemapping::default (TonyMcMapface)"))
    .group(Group::Post);

/// `render.grade.saturation`: `ColorGradingSection::saturation` of shadows, midtones and highlights (before the tonemapper).
pub const SATURATION: Def<f32> = def!(float "render.grade.saturation" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Grade: saturation of the whole image before the tonemapper (1: unchanged, 0: grey)")
    .source(Source::BevyDefault("bevy_render::view::ColorGradingSection::saturation"))
    .group(Group::Post);

/// `render.grade.temperature`: `ColorGradingGlobal::temperature`, a white balance shift on CIE 1931 x.
pub const TEMPERATURE: Def<f32> = def!(float "render.grade.temperature" = 0.0)
    .range(-0.2, 0.2)
    .help("Grade: white balance, CIE 1931 x shift (positive warmer, negative cooler; 0: unchanged)")
    .source(Source::BevyDefault("bevy_render::view::ColorGradingGlobal::temperature"))
    .group(Group::Post);

/// `render.grade.contrast.highlights`: `ColorGrading::highlights.contrast` (around linear 0.5, before the tonemapper).
pub const CONTRAST_HIGHLIGHTS: Def<f32> = def!(float "render.grade.contrast.highlights" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Grade: contrast of the bright part of the image (over 1: brights brighter; 1: unchanged)")
    .source(Source::BevyDefault("bevy_render::view::ColorGradingSection::contrast (highlights)"))
    .group(Group::Post);

/// `render.grade.contrast.shadows`: `ColorGrading::shadows.contrast` (around linear 0.5, before the tonemapper).
pub const CONTRAST_SHADOWS: Def<f32> = def!(float "render.grade.contrast.shadows" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Grade: contrast of the dark part of the image (over 1: shade darker; 1: unchanged)")
    .source(Source::BevyDefault("bevy_render::view::ColorGradingSection::contrast (shadows)"))
    .group(Group::Post);

/// `render.grade.gain`: `ColorGradingSection::gain` of every section (the ASC CDL slope).
pub const GAIN: Def<f32> = def!(float "render.grade.gain" = 1.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Grade: gain, a multiplier on the whole image before the tonemapper (1: unchanged)")
    .source(Source::BevyDefault("bevy_render::view::ColorGradingSection::gain"))
    .group(Group::Post);

/// `render.grade.lift`: `ColorGradingSection::lift` of every section (the ASC CDL offset).
pub const LIFT: Def<f32> = def!(float "render.grade.lift" = 0.0)
    .range(-0.5, 0.5)
    .help("Grade: lift, added to the whole image before the tonemapper (negative crushes the shade; 0: unchanged)")
    .source(Source::BevyDefault("bevy_render::view::ColorGradingSection::lift"))
    .group(Group::Post);

/// `render.sharpen`: `ContrastAdaptiveSharpening::sharpening_strength`; 0 removes the component (no pass).
pub const SHARPEN: Def<f32> = def!(float "render.sharpen" = 0.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Contrast adaptive sharpening strength (AMD FidelityFX CAS); 0: off")
    .source(Source::BevyDefault("bevy_anti_alias::contrast_adaptive_sharpening (opt-in per camera)"))
    .group(Group::Post);

/// This module's tunables, registered by [`LookPlugin`].
pub const TUNABLES: &[&dyn AnyDef] = &[&TONEMAP, &SATURATION, &TEMPERATURE, &CONTRAST_HIGHLIGHTS, &CONTRAST_SHADOWS, &GAIN, &LIFT, &SHARPEN];

/// `render.tonemap` text to Bevy's tonemapper.
pub fn tonemapping(name: &str) -> Option<Tonemapping> {
    TONEMAP_NAMES.iter().position(|n| *n == name).map(|i| TONEMAPPERS[i])
}

/// The look on the managed views follows this module's tunables.
pub struct LookPlugin;

impl Plugin for LookPlugin {
    fn build(&self, app: &mut App) {
        let ids = LookIds {
            tonemap: app.add_tunable(&TONEMAP).id(),
            grade: [&SATURATION, &TEMPERATURE, &CONTRAST_HIGHLIGHTS, &CONTRAST_SHADOWS, &GAIN, &LIFT].map(|d| app.add_tunable(d).id()),
            sharpen: app.add_tunable(&SHARPEN).id(),
        };
        app.insert_resource(ids).add_systems(Update, sync_look);
    }
}

#[derive(Resource, Clone, Copy)]
struct LookIds {
    tonemap: Id<&'static str>,
    /// Saturation, temperature, highlights contrast, shadows contrast, gain, lift.
    grade: [Id<f32>; 6],
    sharpen: Id<f32>,
}

impl LookIds {
    fn generations(&self, t: &Tunables) -> [u64; 8] {
        let generation = |id: sf_tunables_bevy::sf_tunables::TunableId| t.var(id).generation();
        let mut all = [generation(self.tonemap.untyped()); 8];
        for (slot, id) in all[1..7].iter_mut().zip(self.grade) {
            *slot = generation(id.untyped());
        }
        all[7] = generation(self.sharpen.untyped());
        all
    }

    /// `grading` with this module's fields set from the tunables; the others (midtones contrast, gamma, hue...) kept.
    fn grade(&self, t: &Tunables, mut grading: ColorGrading) -> ColorGrading {
        let [saturation, temperature, highlights, shadows, gain, lift] = self.grade.map(|id| t.read(id));
        grading.global.temperature = temperature;
        grading.highlights.contrast = highlights;
        grading.shadows.contrast = shadows;
        for section in [&mut grading.shadows, &mut grading.midtones, &mut grading.highlights] {
            section.saturation = saturation;
            section.gain = gain;
            section.lift = lift;
        }
        grading
    }
}

type View = (Entity, Option<&'static Tonemapping>, Option<&'static ColorGrading>, Option<&'static ContrastAdaptiveSharpening>);

/// Writes the tonemapper, the grade and the sharpening on the managed views when a look tunable changed or a view
/// appeared; a component already equal is left alone (a new tonemapper re-specialises the view's pipelines).
#[allow(clippy::needless_pass_by_value, clippy::float_cmp)] // exact: change detection
fn sync_look(
    mut commands: Commands,
    tunables: Res<Tunables>,
    ids: Res<LookIds>,
    views: Query<View, With<ViewQualityCamera>>,
    added: Query<(), Added<ViewQualityCamera>>,
    mut seen: Local<Option<[u64; 8]>>,
) {
    let key = ids.generations(&tunables);
    if *seen == Some(key) && added.is_empty() {
        return;
    }
    *seen = Some(key);
    let tonemap = tonemapping(tunables.read(ids.tonemap)).unwrap_or_default();
    let sharpen = tunables.read(ids.sharpen);
    for (view, have_tonemap, have_grade, have_cas) in &views {
        let mut view = commands.entity(view);
        if have_tonemap != Some(&tonemap) {
            view.insert(tonemap);
        }
        let grade = ids.grade(&tunables, have_grade.cloned().unwrap_or_default());
        if have_grade != Some(&grade) {
            view.insert(grade);
        }
        match have_cas {
            _ if sharpen <= 0.0 => {
                if have_cas.is_some() {
                    view.remove::<ContrastAdaptiveSharpening>();
                }
            }
            Some(cas) if cas.enabled && cas.sharpening_strength == sharpen => {}
            _ => {
                view.insert(ContrastAdaptiveSharpening { enabled: true, sharpening_strength: sharpen, denoise: false });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

    fn set(app: &mut App, name: &str, value: &str) {
        app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        app.update();
    }

    fn lab() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins((TunablesPlugin, LookPlugin));
        let view = app.world_mut().spawn(ViewQualityCamera).id();
        app.update();
        (app, view)
    }

    /// The defaults are Bevy's own: `TonyMcMapface`, `ColorGrading::default()` exactly (an identity grade), no sharpening.
    #[test]
    fn neutral_defaults_are_bevys_identity() {
        let (app, view) = lab();
        assert_eq!(app.world().get::<Tonemapping>(view), Some(&Tonemapping::default()));
        assert_eq!(app.world().get::<ColorGrading>(view), Some(&ColorGrading::default()), "neutral grade = Bevy's default");
        assert!(app.world().get::<ContrastAdaptiveSharpening>(view).is_none());
        assert_eq!(TONEMAP_NAMES.len(), TONEMAPPERS.len());
        for (name, t) in TONEMAP_NAMES.iter().zip(TONEMAPPERS) {
            assert_eq!(tonemapping(name), Some(t), "{name}");
        }
    }

    /// Each tunable reaches its field of the view live, and back.
    #[test]
    fn each_look_tunable_reaches_the_view() {
        let (mut app, view) = lab();
        for (name, t) in TONEMAP_NAMES.iter().zip(TONEMAPPERS) {
            set(&mut app, "render.tonemap", name);
            assert_eq!(app.world().get::<Tonemapping>(view), Some(&t), "{name}");
        }
        for (name, value) in [
            ("render.grade.saturation", "1.4"),
            ("render.grade.temperature", "0.03"),
            ("render.grade.contrast.highlights", "1.5"),
            ("render.grade.contrast.shadows", "1.3"),
            ("render.grade.gain", "1.2"),
            ("render.grade.lift", "-0.02"),
        ] {
            set(&mut app, name, value);
        }
        let g = app.world().get::<ColorGrading>(view).expect("graded").clone();
        assert!((g.global.temperature - 0.03).abs() < 1e-6 && (g.highlights.contrast - 1.5).abs() < 1e-6 && (g.shadows.contrast - 1.3).abs() < 1e-6);
        assert!((g.midtones.contrast - 1.0).abs() < 1e-6, "midtones contrast is not ours");
        for s in [g.shadows, g.midtones, g.highlights] {
            assert!((s.saturation - 1.4).abs() < 1e-6 && (s.gain - 1.2).abs() < 1e-6 && (s.lift + 0.02).abs() < 1e-6);
        }
        set(&mut app, "render.sharpen", "0.5");
        let cas = app.world().get::<ContrastAdaptiveSharpening>(view).expect("sharpening on");
        assert!(cas.enabled && (cas.sharpening_strength - 0.5).abs() < 1e-6);
        set(&mut app, "render.sharpen", "0");
        assert!(app.world().get::<ContrastAdaptiveSharpening>(view).is_none(), "0 removes it");
        app.world_mut().resource_mut::<Tunables>().clear_layer(SetBy::Console);
        app.update();
        assert_eq!(app.world().get::<Tonemapping>(view), Some(&Tonemapping::TonyMcMapface));
        assert_eq!(app.world().get::<ColorGrading>(view), Some(&ColorGrading::default()), "back to the identity");
    }

    /// A view that appears later gets the look already set.
    #[test]
    fn a_new_view_gets_the_look() {
        let (mut app, _) = lab();
        set(&mut app, "render.tonemap", "aces_fitted");
        let late = app.world_mut().spawn(ViewQualityCamera).id();
        app.update();
        assert_eq!(app.world().get::<Tonemapping>(late), Some(&Tonemapping::AcesFitted));
    }
}
