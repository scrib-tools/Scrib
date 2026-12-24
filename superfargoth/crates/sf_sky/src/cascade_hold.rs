//! Far sun-cascade hold (ROADMAP 1.22 F3): the hold decision and the padded
//! cascade fit, Bevy-free. The Bevy glue (`sf_sky_bevy::cascade_hold`) writes
//! the held fit back into Bevy's `Cascades` and skips the held cascade's
//! shadow pass.
//!
//! Industry standard: far shadow cascades update at a lower rate than near
//! ones (RAGE, Decima, UE's cached CSM). A held cascade keeps the
//! light-space fit (and so the shadow map) it was last drawn with until the
//! camera moved [`CascadeHoldConfig::move_threshold`] or turned
//! [`CascadeHoldConfig::turn_threshold_deg`], the light turned
//! [`CascadeHoldConfig::sun_threshold_deg`], the map is
//! [`CascadeHoldConfig::max_age`] frames old (casters that move, NPCs in a far
//! cascade, then update at that reduced rate), the slice's shape changed
//! (cascade config, projection, map size), or the current view slice is no
//! longer inside the held box (a safety net, [`CascadeFit::covers`]).
//! SPUD (MIT, github.com/chasmlol/spud @ e5f2de4, `src/engine/app.cpp`
//! `hold_far_cascade`) holds its last cascade with the same 4 m / 3 degree
//! thresholds between world ticks; no code is taken from it.
//!
//! Coverage: a held fit must still contain the view slice of later frames.
//! [`fit_cascade`] grows Bevy's fit by [`hold_pad`] on every side: a corner of
//! the slice moves at most `move + r * turn` (`r` its distance from the
//! camera) while the camera stays within the thresholds, so the padded box
//! holds it. Held cascades use the padded fit on draw frames too, so a
//! release never changes the texel size; the box centre stays snapped to whole
//! texels (as Bevy's), so a refit moves the map by whole texels and static
//! shadows don't swim.
//!
//! [`fit_cascade`] is a port of Bevy 0.20.0's `calculate_cascade`
//! (`bevy_light/src/cascade.rs`, tag v0.20.0, MIT OR Apache-2.0) with the pad
//! added; with `pad == 0` it returns Bevy's fit exactly.
//!
//! Moving casters (shadow fix F7, BG-78): a held map shows a mover where it
//! stood at the last draw, so an animated or moving caster in a held cascade
//! stepped at the redraw rate (every `max_age` frames). With
//! [`CascadeHoldConfig::movers`] a held cascade whose texel is at most
//! [`CascadeHoldConfig::mover_max_texel_m`] is redrawn on every frame a mover
//! can shadow its slice ([`movers_shadow_slice`], [`Redraw::Mover`]). This is
//! UE's Virtual Shadow Map rule at cascade granularity: "Geometry that casts
//! shadows moving ... will invalidate any pages that overlap its bounding box
//! from the light's perspective", and skeletal animation "always invalidates
//! cached pages every frame" (dev.epicgames.com/documentation/en-us/
//! unreal-engine/virtual-shadow-maps-in-unreal-engine, read 2026-11-29).
//! Coarser cascades keep the reduced rate: a mover's step there stays under
//! about a texel.
//!
//! Turning light (BG-522): the snapped texel grid is pinned to the world's origin, so a turn slides it by
//! the distance to that origin times the angle, ~13 texels/s at 100 m under a day of 48 minutes. With
//! [`CascadeHoldConfig::anchor`] each turn moves the grid's own offset ([`turned_grid`]) so that it stays
//! put at the camera, and only the shadows' real motion and about one texel a second remain.

use glam::{Mat4, Quat, Vec2, Vec3, Vec3A, Vec3Swizzles, Vec4};
use sf_tunables::{AnyDef, Def, Effect, FeatureSwitch, Group, Source, Unit, def};

/// `shadow.sun.hold.movers` (F7, BG-78): a moving or animated caster that can shadow a held
/// cascade's slice redraws it that frame ([`CascadeHoldConfig::movers`]).
pub const MOVERS: Def<bool> = def!(bool "shadow.sun.hold.movers" = false)
    .help("Redraw a held sun cascade on every frame a moving or animated shadow caster can shadow its slice (off: movers step at the hold's redraw rate)")
    .source(Source::Owner("2026-11-29 SH-42: no visible difference from the old hold, so off until a perf ab shows the redraw is free (on = UE VSM's rule: moving casters invalidate the pages under their bounds)"))
    .group(Group::Shadows);

/// `shadow.sun.hold.mover_texel_m` (F7): the coarsest held cascade (texel size) movers redraw.
/// 0.10 m: High's cascade 1 (5.0 cm) yes, its cascade 2 (23.6 cm) no. A 3 m/s limb at 60 fps moves
/// 20 cm over a 4-frame hold, ~4 cascade-1 texels but under one cascade-2 texel.
pub const MOVER_TEXEL: Def<f32> = def!(float "shadow.sun.hold.mover_texel_m" = 0.10)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("Movers redraw held sun cascades whose texel is at most this; coarser ones keep the hold's rate")
    .source(Source::Guess)
    .group(Group::Shadows);

/// `shadow.sun.hold.spread`: the held cascades reach their age limit in different frames ([`postponed`]).
pub const SPREAD: Def<bool> = def!(bool "shadow.sun.hold.spread" = true)
    .help("Two held sun cascades at their age limit are never redrawn in the same frame: the second waits one frame (off: both every fourth frame, which makes that frame longer)")
    .source(Source::Guess)
    .group(Group::Shadows);

/// `shadow.sun.anchor` (BG-522): [`CascadeHoldConfig::anchor`].
pub const ANCHOR: Def<bool> = def!(bool "shadow.sun.anchor" = false)
    .help("As the sun turns, the texels of its shadow maps turn about the camera (off: about the world's origin, so the edges far from it crawl)")
    .source(Source::Guess)
    .group(Group::Shadows);

/// The feature switch on [`ANCHOR`].
pub const ANCHOR_SWITCH: FeatureSwitch =
    FeatureSwitch::new(&ANCHOR).label("Sun shadow texels turn about the camera").effect(Effect::Hides).at(file!(), line!());

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&MOVERS, &MOVER_TEXEL, &SPREAD, &ANCHOR];

/// When a far sun cascade keeps last frame's fit and shadow map.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Independent switches, one tunable each.
pub struct CascadeHoldConfig {
    /// Off: every cascade is fitted and drawn every frame (stock Bevy).
    pub enabled: bool,
    /// The first cascade index that may be held (0 = all, 1 = all but the nearest).
    pub hold_from: usize,
    /// Camera travel that releases a hold, meters.
    pub move_threshold: f32,
    /// Camera turn (any axis) that releases a hold, degrees.
    pub turn_threshold_deg: f32,
    /// Light turn that releases a hold, degrees.
    pub sun_threshold_deg: f32,
    /// The oldest a held map may get, in frames: at this age it is redrawn,
    /// so a far cascade redraws at least once every `max_age` frames.
    /// 0 or 1 never holds.
    pub max_age: u32,
    /// A mover that can shadow a held cascade's slice redraws it ([`MOVERS`]).
    pub movers: bool,
    /// The coarsest cascade texel, meters, that movers redraw ([`MOVER_TEXEL`]).
    pub mover_max_texel_m: f32,
    /// Age-limit redraws take turns ([`SPREAD`]).
    pub spread: bool,
    /// The texel grid of every cascade turns with the light about the camera ([`ANCHOR`]).
    pub anchor: bool,
}

impl Default for CascadeHoldConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hold_from: 1,
            move_threshold: 4.0,
            turn_threshold_deg: 3.0,
            sun_threshold_deg: 0.1,
            max_age: 4,
            movers: MOVERS.default_value(),
            mover_max_texel_m: MOVER_TEXEL.default_value(),
            spread: SPREAD.default_value(),
            anchor: ANCHOR.default_value(),
        }
    }
}

/// A cascade's light-space fit: what Bevy's `Cascade` holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CascadeFit {
    /// The light's view to world matrix, centred on the snapped near plane.
    pub world_from_cascade: Mat4,
    /// The orthographic projection (reverse Z).
    pub clip_from_cascade: Mat4,
    /// World to light clip space.
    pub clip_from_world: Mat4,
    /// Shadow map texel size, meters.
    pub texel_size: f32,
}

impl CascadeFit {
    /// Whether every point is inside this cascade's box (clip `x`, `y` in
    /// [-1, 1], `z` in [0, 1]), with a small tolerance.
    #[must_use]
    pub fn covers(&self, world_points: &[Vec3]) -> bool {
        const EPS: f32 = 1e-4;
        world_points.iter().all(|&p| {
            let c = self.clip_from_world.project_point3(p);
            c.x.abs() <= 1.0 + EPS && c.y.abs() <= 1.0 + EPS && c.z >= -EPS && c.z <= 1.0 + EPS
        })
    }
}

/// The camera and light this frame, for one cascade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoldView {
    /// The camera's view to world matrix.
    pub world_from_view: Mat4,
    /// The light's rotation.
    pub light_rotation: Quat,
    /// A moving or animated caster can shadow this cascade's slice this frame
    /// ([`movers_shadow_slice`]).
    pub movers: bool,
    /// Frames past [`CascadeHoldConfig::max_age`] this cascade may wait this frame ([`postponed`]).
    pub extra_age: u32,
}

/// [`HoldView::extra_age`] of held cascade `index` when a nearer one of the same view was (`redrawn`) redrawn this
/// frame: cascades first drawn together would else reach the age limit together for good. The wait is one frame per
/// place in the row, so each still redraws every `max_age` frames.
#[must_use]
pub fn postponed(config: &CascadeHoldConfig, index: usize, redrawn: bool) -> u32 {
    if config.spread && redrawn { u32::try_from(index.saturating_sub(config.hold_from)).unwrap_or(0) } else { 0 }
}

impl HoldView {
    fn position(&self) -> Vec3 {
        self.world_from_view.w_axis.truncate()
    }

    fn rotation(&self) -> Quat {
        self.world_from_view.to_scale_rotation_translation().1
    }
}

/// A cascade's view slice in camera space (Bevy's `get_frustum_corners`
/// order: near plane bottom right, top right, top left, bottom left, then the
/// far plane) and the shadow map size: what the fit's shape depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliceShape {
    /// Slice corners in camera space.
    pub corners: [Vec3A; 8],
    /// Shadow map size, texels.
    pub map_size: u32,
}

/// What a held cascade was last drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoldCapture {
    /// The camera and light at the draw.
    pub view: HoldView,
    /// The slice shape at the draw.
    pub slice: SliceShape,
    /// The fit drawn (and used for shading while held).
    pub fit: CascadeFit,
    /// Where the fit's texel grid stands, light space, meters ([`turned_grid`]).
    pub grid: Vec2,
    /// Frames since the draw.
    pub age: u32,
}

/// Why a held cascade is drawn this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Redraw {
    /// No earlier draw.
    First,
    /// The slice shape (cascade config, projection) or the map size changed.
    Changed,
    /// The camera travelled the move threshold.
    Moved,
    /// The camera turned the turn threshold.
    Turned,
    /// The light turned the sun threshold.
    SunMoved,
    /// A moving or animated caster can shadow the slice (F7).
    Mover,
    /// The map reached the max age.
    MaxAge,
    /// The view slice left the held box.
    Uncovered,
}

impl Redraw {
    /// Every reason, in [`decide`]'s order.
    pub const ALL: [Self; 8] =
        [Self::First, Self::Changed, Self::Moved, Self::Turned, Self::SunMoved, Self::Mover, Self::MaxAge, Self::Uncovered];

    /// Index into [`Self::ALL`].
    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|r| *r == self).unwrap_or(0)
    }
}

/// A held cascade's decision this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldDecision {
    /// Keep the last fit and map.
    Hold,
    /// Refit and draw.
    Redraw(Redraw),
}

/// The angle of the rotation from `a` to `b`, radians (precise for small angles).
#[must_use]
pub fn rotation_angle(a: Quat, b: Quat) -> f32 {
    let d = b * a.inverse();
    2.0 * d.xyz().length().atan2(d.w.abs())
}

/// Whether a cascade last drawn as `prev` may keep its map this frame.
#[must_use]
pub fn decide(config: &CascadeHoldConfig, prev: Option<&HoldCapture>, view: &HoldView, slice: &SliceShape) -> HoldDecision {
    let Some(prev) = prev else { return HoldDecision::Redraw(Redraw::First) };
    if prev.slice != *slice {
        return HoldDecision::Redraw(Redraw::Changed);
    }
    if view.position().distance(prev.view.position()) >= config.move_threshold {
        return HoldDecision::Redraw(Redraw::Moved);
    }
    if rotation_angle(prev.view.rotation(), view.rotation()) >= config.turn_threshold_deg.to_radians() {
        return HoldDecision::Redraw(Redraw::Turned);
    }
    if rotation_angle(prev.view.light_rotation, view.light_rotation) >= config.sun_threshold_deg.to_radians() {
        return HoldDecision::Redraw(Redraw::SunMoved);
    }
    if config.movers && view.movers && prev.fit.texel_size <= config.mover_max_texel_m {
        return HoldDecision::Redraw(Redraw::Mover);
    }
    if prev.age.saturating_add(1) >= config.max_age.saturating_add(view.extra_age) {
        return HoldDecision::Redraw(Redraw::MaxAge);
    }
    if !prev.fit.covers(&world_corners(view.world_from_view, &slice.corners)) {
        return HoldDecision::Redraw(Redraw::Uncovered);
    }
    HoldDecision::Hold
}

/// One frame of a held cascade: the decision and the fit to use (and, on a
/// redraw, draw). `state` is the cascade's last capture, updated in place.
pub fn step(config: &CascadeHoldConfig, state: &mut Option<HoldCapture>, view: &HoldView, slice: &SliceShape) -> (CascadeFit, HoldDecision) {
    let decision = decide(config, state.as_ref(), view, slice);
    if let (HoldDecision::Hold, Some(prev)) = (decision, state.as_mut()) {
        prev.age += 1;
        return (prev.fit, decision);
    }
    (refit(config, state, view, slice, hold_pad(config, &slice.corners)), decision)
}

/// A fresh fit grown by `pad` meters, kept in `state` for the next one's texel grid.
#[allow(clippy::cast_precision_loss)] // Shadow map sizes are powers of two well under 2^24.
pub fn refit(config: &CascadeHoldConfig, state: &mut Option<HoldCapture>, view: &HoldView, slice: &SliceShape, pad: f32) -> CascadeFit {
    let map_size = slice.map_size as f32;
    let grid = state.as_ref().filter(|_| config.anchor).map_or(Vec2::ZERO, |prev| turned_grid(prev, view, diameter(&slice.corners, pad) / map_size));
    let fit = fit_cascade(&slice.corners, map_size, Mat4::from_quat(view.light_rotation), view.world_from_view, pad, grid);
    *state = Some(HoldCapture { view: *view, slice: *slice, fit, grid, age: 0 });
    fit
}

/// Where the texel grid goes when the light turned since `prev`: the camera keeps its place within its texel. An
/// unturned light keeps the grid bit for bit, so a walking camera's cascades snap as ever.
fn turned_grid(prev: &HoldCapture, view: &HoldView, texel: f32) -> Vec2 {
    if prev.view.light_rotation == view.light_rotation {
        return prev.grid;
    }
    let camera = |light: Quat| (light.inverse() * view.position()).xy();
    let within = (camera(prev.view.light_rotation) - prev.grid) / texel;
    let grid = camera(view.light_rotation) - (within - within.floor()) * texel;
    grid - (grid / texel).floor() * texel
}

/// The margin a held fit gets on every side, meters: the farthest a slice
/// corner moves while the camera stays within the thresholds.
#[must_use]
pub fn hold_pad(config: &CascadeHoldConfig, corners: &[Vec3A; 8]) -> f32 {
    let reach = corners.iter().map(|c| c.length()).fold(0.0, f32::max);
    config.move_threshold.max(0.0) + reach * config.turn_threshold_deg.max(0.0).to_radians()
}

/// A moving or animated shadow caster this frame: its world-space bounding sphere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoverSphere {
    /// Centre, meters.
    pub center: Vec3,
    /// Radius, meters.
    pub radius: f32,
}

/// Whether any of `movers` can shadow the view slice `corners` (camera space, placed by
/// `world_from_view`) under a light turned `light_rotation`: seen from the light, its sphere
/// overlaps the slice's footprint (the light-space box of the slice corners, UE's "pages that
/// overlap its bounding box from the light's perspective") and is not wholly farther from the
/// light than the whole slice (light space looks down -Z: nearer the light is larger `z`).
#[must_use]
pub fn movers_shadow_slice(world_from_view: Mat4, light_rotation: Quat, corners: &[Vec3A; 8], movers: &[MoverSphere]) -> bool {
    if movers.is_empty() {
        return false;
    }
    let light_from_world = Mat4::from_quat(light_rotation.inverse());
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for corner in world_corners(world_from_view, corners) {
        let p = light_from_world.transform_point3(corner);
        min = min.min(p);
        max = max.max(p);
    }
    movers.iter().any(|m| {
        let c = light_from_world.transform_point3(m.center);
        let r = m.radius.max(0.0);
        c.x + r >= min.x && c.x - r <= max.x && c.y + r >= min.y && c.y - r <= max.y && c.z + r >= min.z
    })
}

/// The slice corners in world space.
#[must_use]
pub fn world_corners(world_from_view: Mat4, corners: &[Vec3A; 8]) -> [Vec3; 8] {
    corners.map(|c| world_from_view.transform_point3(c.into()))
}

/// A cascade's width, meters. Bevy: the larger of the slice's body and far-plane diagonals, from the
/// camera-space corners, ceiled to a whole meter for float stability.
fn diameter(corners: &[Vec3A; 8], pad: f32) -> f32 {
    let body_diagonal = (corners[0] - corners[6]).length_squared();
    let far_plane_diagonal = (corners[4] - corners[6]).length_squared();
    (body_diagonal.max(far_plane_diagonal).sqrt() + 2.0 * pad).ceil()
}

/// Bevy's cascade fit (bounding sphere of the slice, texel-snapped centre)
/// grown by `pad` meters on every side, in light space and depth. `grid`: where the texel grid stands, light
/// space, meters (Bevy's: 0).
#[must_use]
pub fn fit_cascade(corners: &[Vec3A; 8], map_size: f32, world_from_light: Mat4, world_from_view: Mat4, pad: f32, grid: Vec2) -> CascadeFit {
    let light_from_camera = world_from_light.transpose() * world_from_view;
    let mut min = Vec3A::splat(f32::MAX);
    let mut max = Vec3A::splat(f32::MIN);
    for &corner in corners {
        let corner_light_view = light_from_camera.transform_point3a(corner);
        min = min.min(corner_light_view);
        max = max.max(corner_light_view);
    }
    min.z -= pad;
    max.z += pad;

    let cascade_diameter = diameter(corners, pad);
    let cascade_texel_size = cascade_diameter / map_size;
    #[allow(clippy::manual_midpoint)] // Bevy's exact float ops: the pad-0 fit equals Bevy's bit for bit.
    let near_plane_center = Vec3A::new(
        ((0.5 * (min.x + max.x) - grid.x) / cascade_texel_size).floor() * cascade_texel_size + grid.x,
        ((0.5 * (min.y + max.y) - grid.y) / cascade_texel_size).floor() * cascade_texel_size + grid.y,
        max.z,
    );

    let world_from_light_transpose = world_from_light.transpose();
    let cascade_from_world = Mat4::from_cols(
        world_from_light_transpose.x_axis,
        world_from_light_transpose.y_axis,
        world_from_light_transpose.z_axis,
        (-near_plane_center).extend(1.0),
    );
    let world_from_cascade = Mat4::from_cols(
        world_from_light.x_axis,
        world_from_light.y_axis,
        world_from_light.z_axis,
        world_from_light * near_plane_center.extend(1.0),
    );
    let r = (max.z - min.z).recip();
    let clip_from_cascade = Mat4::from_cols(
        Vec4::new(2.0 / cascade_diameter, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 2.0 / cascade_diameter, 0.0, 0.0),
        Vec4::new(0.0, 0.0, r, 0.0),
        Vec4::new(0.0, 0.0, 1.0, 1.0),
    );
    CascadeFit {
        world_from_cascade,
        clip_from_cascade,
        clip_from_world: clip_from_cascade * cascade_from_world,
        texel_size: cascade_texel_size,
    }
}

#[cfg(test)]
#[path = "cascade_hold_tests.rs"]
mod tests;
