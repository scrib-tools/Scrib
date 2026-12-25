//! The sun's glare over what stands before it (`docs/specs/sun-glare.md`): what the host binds, and the
//! numbers a renderer needs. The glow in the sky itself is [`crate::SunDiskLook::glare`]; this one is made in the lens, so trees, roofs
//! and ridges have it too, as far as the disk is seen.

use glam::{Mat4, Vec2, Vec3};
use sf_tunables::{AnyDef, Cost, Def, Effect, FeatureSwitch, Group, Source, Unit, def};

/// `sky.sun_glare.enabled`.
// spec: superfargoth/docs/specs/sun-glare.md
pub const ENABLED: Def<bool> = def!(bool "sky.sun_glare.enabled" = false)
    .help("The sun's glare bleeds over trees, roofs and ridges before it (off until the owner passed its look and its cost)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `sky.sun_glare.strength`.
pub const STRENGTH: Def<f32> = def!(float "sky.sun_glare.strength" = 0.5)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Sun glare: how bright the wide part is, times the sky beside the sun")
    .source(Source::Guess)
    .group(Group::Effects);

/// `sky.sun_glare.spread_deg`.
pub const SPREAD: Def<f32> = def!(float "sky.sun_glare.spread_deg" = 6.0)
    .range(0.5, 30.0)
    .unit(Unit::Degrees)
    .help("Sun glare: how far the wide part reaches from the sun")
    .source(Source::Industry("renzora engine, crates/api/renzora_world_api/src/sun.rs `default_glare_size` (commit b16ad202f)"))
    .group(Group::Effects);

/// `sky.sun_glare.settle_s`.
pub const SETTLE: Def<f32> = def!(float "sky.sun_glare.settle_s" = 0.1)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("Sun glare: how slowly it follows the sun going behind something and coming out (0 = at once)")
    .source(Source::Industry("renzora engine, crates/renzora_atmosphere/src/glare.rs: about a tenth of a second (commit b16ad202f)"))
    .group(Group::Effects);

/// `sky.sun_glow.enabled`: the player's switch (owner, 2026-12-25).
// spec: superfargoth/docs/specs/sun-glare.md
pub const GLOW_ENABLED: Def<bool> = def!(bool "sky.sun_glow.enabled" = true)
    .help("The glow round the sun, in the sky and wherever the sun glares")
    .source(Source::Guess)
    .group(Group::Effects);

/// `sky.sun_glow.strength`.
pub const GLOW_STRENGTH: Def<f32> = def!(float "sky.sun_glow.strength" = 1.0)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("How strong the glow round the sun is, times the weather's own (0 = none, 1 = as the weather gives it)")
    .source(Source::Guess)
    .group(Group::Effects);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &STRENGTH, &SPREAD, &SETTLE, &GLOW_ENABLED, &GLOW_STRENGTH];

/// The feature switch on [`ENABLED`].
// spec: superfargoth/docs/specs/sun-glare.md
pub const SWITCH: FeatureSwitch = FeatureSwitch::new(&ENABLED).label("Sun glare over silhouettes").effect(Effect::Skips).cost(&[Cost::Gpu("sun_glare")]).at(file!(), line!());

/// Where a direction lands in a picture, from -1 to 1 both ways; none behind the eye. `clip_from_view` is a perspective of any kind.
#[must_use]
pub fn in_picture(clip_from_view: &Mat4, toward: Vec3) -> Option<Vec2> {
    let clip = *clip_from_view * toward.extend(0.0);
    (clip.w > 1e-5).then(|| clip.truncate().truncate() / clip.w)
}

/// Whether any of a disk of `radius` radians round `toward` can be in the picture, or was a moment ago: `margin` half pictures more.
#[must_use]
pub fn may_glare(clip_from_view: &Mat4, toward: Vec3, radius: f32, margin: f32) -> bool {
    let room = Vec2::ONE + Vec2::splat(margin) + radius.tan() * Vec2::new(clip_from_view.x_axis.x, clip_from_view.y_axis.y).abs();
    in_picture(clip_from_view, toward).is_some_and(|at| at.abs().cmple(room).all())
}

/// How much of a new measurement goes into the settled one after `dt` seconds.
#[must_use]
pub fn settled(dt: f32, settle_s: f32) -> f32 {
    if settle_s > 0.0 { 1.0 - (-dt.max(0.0) / settle_s).exp() } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens() -> Mat4 {
        glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 16.0 / 9.0, 0.1)
    }

    #[test]
    fn the_sun_glares_while_its_disk_can_be_seen() {
        let sees = |toward: Vec3, margin| may_glare(&lens(), toward.normalize(), 0.02, margin);
        assert!(sees(Vec3::NEG_Z, 0.0), "straight ahead");
        assert!(!sees(Vec3::Z, 10.0), "behind the eye");
        // The upper edge of the picture is 0.5 rad up.
        let up = |a: f32| Vec3::new(0.0, a.sin(), -a.cos());
        assert!(sees(up(0.51), 0.0), "half the disk is over the edge");
        assert!(!sees(up(0.56), 0.0) && sees(up(0.56), 0.25), "just out: only with the margin");
        assert_eq!(in_picture(&lens(), Vec3::NEG_Z), Some(Vec2::ZERO));
    }

    #[test]
    fn it_settles_at_the_same_speed_at_any_frame_rate() {
        let left = |frames: u16, dt: f32| (0..frames).fold(1.0_f32, |l, _| l * (1.0 - settled(dt, 0.1)));
        assert!((left(30, 1.0 / 30.0) - left(120, 1.0 / 120.0)).abs() < 1e-5);
        assert!((settled(0.01, 0.0) - 1.0).abs() < f32::EPSILON, "0 = at once");
        assert!(settled(0.0, 0.1).abs() < f32::EPSILON, "no time, no change");
    }
}
