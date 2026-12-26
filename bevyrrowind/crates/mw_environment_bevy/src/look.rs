//! The image's look on the managed views (`sf_sky_bevy::ViewQualityCamera`), as live tunables (spec
//! `superfargoth/docs/specs/exposure-tonemap.md` "Look"): the tonemapper (`render.tonemap`), the grade (`render.grade.*`,
//! Bevy `ColorGrading`), sharpening (`render.sharpen`, Bevy `ContrastAdaptiveSharpening`), how the eye sees at night
//! (`render.night_vision.*`) and steady highlights on small shiny things (`render.specular_aa.*`). [`LookPlugin`] registers them
//! and writes the views when one changes or a view appears, as `render.bloom` does ([`crate::quality_tunables`]).
//!
//! They name no game: they belong beside the views in `sf_sky_bevy`, which is over the crate size limit and may not grow
//! (`tools/crate-graph.mjs size`); they move there with its split. Every default is Bevy's own (`TonyMcMapface`, an identity
//! grade, no sharpening): nothing changes until a value is set.

use bevy_anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_math::Vec4;
use bevy_render::view::{ColorGrading, SpecularAntialiasing, Tonemapping};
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

/// `render.night_vision.enabled`: `ColorGradingGlobal::night_vision` (vendored `tonemapping/night_vision.wesl`).
// spec: superfargoth/docs/specs/exposure-tonemap.md
pub const NIGHT_VISION: Def<bool> = def!(bool "render.night_vision.enabled" = false)
    .help("Night as the eye sees it: in little light everything turns bluer and red things stay dark beside the rest; off: colours as by day")
    .source(Source::Industry("https://advances.realtimerendering.com/s2021/jpatry_advances2021.pdf"))
    .group(Group::Post);

/// `render.night_vision.strength`.
pub const NIGHT_VISION_STRENGTH: Def<f32> = def!(float "render.night_vision.strength" = 1.0)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Night vision: how much of it (1: as the model has it, 0: none)")
    .source(Source::Guess)
    .group(Group::Post);

/// `render.night_vision.unit_nits`: the scale between the picture's light and the model's.
pub const NIGHT_VISION_UNIT: Def<f32> = def!(float "render.night_vision.unit_nits" = 1.0)
    .range(0.1, 100.0)
    .help("Night vision: the light (cd/m2) the model counts as 1; higher: brighter things turn blue too")
    .source(Source::Guess)
    .group(Group::Post);

/// `render.night_vision.full_ev`.
pub const NIGHT_VISION_FULL: Def<f32> = def!(float "render.night_vision.full_ev" = 5.0)
    .range(-4.0, 14.0)
    .help("Night vision: there in full when the eye is set for this exposure value (EV100) or a darker one")
    .source(Source::Guess)
    .group(Group::Post);

/// `render.night_vision.none_ev`.
pub const NIGHT_VISION_NONE: Def<f32> = def!(float "render.night_vision.none_ev" = 7.0)
    .range(-4.0, 16.0)
    .help("Night vision: gone when the eye is set for this exposure value (EV100) or a brighter one, so lamp-lit rooms keep their colours")
    .source(Source::Guess)
    .group(Group::Post);

/// `render.specular_aa.enabled`: [`SpecularAntialiasing`] on the views (vendored `apply_pbr_lighting`).
// spec: superfargoth/docs/specs/textures.md
pub const SPECULAR_AA: Def<bool> = def!(bool "render.specular_aa.enabled" = false)
    .help("Steady highlights: small, thin and bumpy shiny things stop glittering as the camera moves; off: they sparkle")
    .source(Source::Industry("https://www.jcgt.org/published/0010/02/02/paper.pdf"))
    .group(Group::Post);

/// `render.specular_aa.variance`: the paper's sigma squared, 1 / (2 pi).
pub const SPECULAR_AA_VARIANCE: Def<f32> = def!(float "render.specular_aa.variance" = 0.159)
    .range(0.0, 1.0)
    .help("Steady highlights: how wide the filter is (pixels squared); more: calmer and duller")
    .source(Source::Industry("https://www.jcgt.org/published/0010/02/02/paper.pdf"))
    .group(Group::Post);

/// `render.specular_aa.threshold`: the paper's kappa.
pub const SPECULAR_AA_THRESHOLD: Def<f32> = def!(float "render.specular_aa.threshold" = 0.18)
    .range(0.0, 1.0)
    .help("Steady highlights: the most it may dull a surface (added to its squared roughness)")
    .source(Source::Industry("https://www.jcgt.org/published/0010/02/02/paper.pdf"))
    .group(Group::Post);

/// This module's tunables, registered by [`LookPlugin`].
pub const TUNABLES: &[&dyn AnyDef] = &[
    &TONEMAP,
    &SATURATION,
    &TEMPERATURE,
    &CONTRAST_HIGHLIGHTS,
    &CONTRAST_SHADOWS,
    &GAIN,
    &LIFT,
    &SHARPEN,
    &NIGHT_VISION,
    &NIGHT_VISION_STRENGTH,
    &NIGHT_VISION_UNIT,
    &NIGHT_VISION_FULL,
    &NIGHT_VISION_NONE,
    &SPECULAR_AA,
    &SPECULAR_AA_VARIANCE,
    &SPECULAR_AA_THRESHOLD,
];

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
            night_vision: app.add_tunable(&NIGHT_VISION).id(),
            night: [&NIGHT_VISION_STRENGTH, &NIGHT_VISION_UNIT, &NIGHT_VISION_FULL, &NIGHT_VISION_NONE].map(|d| app.add_tunable(d).id()),
            specular_aa: app.add_tunable(&SPECULAR_AA).id(),
            specular: [&SPECULAR_AA_VARIANCE, &SPECULAR_AA_THRESHOLD].map(|d| app.add_tunable(d).id()),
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
    night_vision: Id<bool>,
    /// Strength, unit, full EV, none EV.
    night: [Id<f32>; 4],
    specular_aa: Id<bool>,
    /// Variance, threshold.
    specular: [Id<f32>; 2],
}

/// How many tunables [`LookIds`] has.
const COUNT: usize = 16; // tunables: const (length of this module's list)

impl LookIds {
    fn generations(&self, t: &Tunables) -> [u64; COUNT] {
        let floats = self.grade.into_iter().chain([self.sharpen]).chain(self.night).chain(self.specular).map(Id::untyped);
        let ids = [self.tonemap.untyped(), self.night_vision.untyped(), self.specular_aa.untyped()].into_iter().chain(floats);
        let mut all = [0; COUNT];
        for (slot, id) in all.iter_mut().zip(ids) {
            *slot = t.var(id).generation();
        }
        all
    }

    /// `ColorGradingGlobal::night_vision`; zero when it is off, which is Bevy's own picture.
    fn night_vision(&self, t: &Tunables) -> Vec4 {
        let [strength, unit, full, none] = self.night.map(|id| t.read(id));
        // The two ends apart: a step from full to none is allowed, an empty one is no number.
        if t.read(self.night_vision) && strength > 0.0 { Vec4::new(strength, unit, full, none.max(full + 0.01)) } else { Vec4::ZERO }
    }

    /// The views' [`SpecularAntialiasing`], none when it is off.
    fn specular_aa(&self, t: &Tunables) -> Option<SpecularAntialiasing> {
        let [variance, threshold] = self.specular.map(|id| t.read(id));
        (t.read(self.specular_aa) && variance > 0.0).then_some(SpecularAntialiasing { variance, threshold })
    }

    /// `grading` with this module's fields set from the tunables; the others (midtones contrast, gamma, hue...) kept.
    fn grade(&self, t: &Tunables, mut grading: ColorGrading) -> ColorGrading {
        let [saturation, temperature, highlights, shadows, gain, lift] = self.grade.map(|id| t.read(id));
        grading.global.temperature = temperature;
        grading.global.night_vision = self.night_vision(t);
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

type View = (Entity, Option<&'static Tonemapping>, Option<&'static ColorGrading>, Option<&'static ContrastAdaptiveSharpening>, Option<&'static SpecularAntialiasing>);

/// Writes the tonemapper, the grade, the sharpening and the steady highlights on the managed views when a look tunable changed or a view
/// appeared; a component already equal is left alone (a new tonemapper re-specialises the view's pipelines).
#[allow(clippy::needless_pass_by_value, clippy::float_cmp)] // exact: change detection
fn sync_look(
    mut commands: Commands,
    tunables: Res<Tunables>,
    ids: Res<LookIds>,
    views: Query<View, With<ViewQualityCamera>>,
    added: Query<(), Added<ViewQualityCamera>>,
    mut seen: Local<Option<[u64; COUNT]>>,
) {
    let key = ids.generations(&tunables);
    if *seen == Some(key) && added.is_empty() {
        return;
    }
    *seen = Some(key);
    let tonemap = tonemapping(tunables.read(ids.tonemap)).unwrap_or_default();
    let sharpen = tunables.read(ids.sharpen);
    let specular_aa = ids.specular_aa(&tunables);
    for (view, have_tonemap, have_grade, have_cas, have_aa) in &views {
        let mut view = commands.entity(view);
        if have_tonemap != Some(&tonemap) {
            view.insert(tonemap);
        }
        let grade = ids.grade(&tunables, have_grade.cloned().unwrap_or_default());
        if have_grade != Some(&grade) {
            view.insert(grade);
        }
        match specular_aa {
            Some(aa) if have_aa != Some(&aa) => {
                view.insert(aa);
            }
            None if have_aa.is_some() => {
                view.remove::<SpecularAntialiasing>();
            }
            _ => {}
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
        assert!(app.world().get::<SpecularAntialiasing>(view).is_none());
        assert_eq!(TUNABLES.len(), COUNT);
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

    /// Night vision and the steady highlights reach the view with every value of theirs, and off leaves Bevy's own.
    #[test]
    fn night_vision_and_steady_highlights_reach_the_view_and_leave_it() {
        let (mut app, view) = lab();
        let night = |app: &App| app.world().get::<ColorGrading>(view).expect("graded").global.night_vision;
        let aa = |app: &App| app.world().get::<SpecularAntialiasing>(view).copied();
        for (name, value) in [("strength", "0.5"), ("unit_nits", "2"), ("full_ev", "4"), ("none_ev", "6")] {
            set(&mut app, &format!("render.night_vision.{name}"), value);
        }
        assert_eq!(night(&app), Vec4::ZERO, "values alone switch nothing on");
        set(&mut app, "render.night_vision.enabled", "true");
        assert_eq!(night(&app), Vec4::new(0.5, 2.0, 4.0, 6.0));
        set(&mut app, "render.night_vision.full_ev", "8");
        assert!(night(&app).w > night(&app).z, "never an empty step");
        set(&mut app, "render.night_vision.enabled", "false");
        assert_eq!(app.world().get::<ColorGrading>(view), Some(&ColorGrading::default()));

        assert_eq!(aa(&app), None);
        set(&mut app, "render.specular_aa.enabled", "true");
        assert_eq!(aa(&app), Some(SpecularAntialiasing { variance: 0.159, threshold: 0.18 }));
        set(&mut app, "render.specular_aa.variance", "0.3");
        set(&mut app, "render.specular_aa.threshold", "0.1");
        assert_eq!(aa(&app), Some(SpecularAntialiasing { variance: 0.3, threshold: 0.1 }));
        set(&mut app, "render.specular_aa.enabled", "false");
        assert_eq!(aa(&app), None);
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
