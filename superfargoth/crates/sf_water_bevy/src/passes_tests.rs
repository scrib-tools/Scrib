//! The water passes' sizing (`water.targets.render_resolution`): the snapshot and SSPR targets
//! follow the render world's main pass size (an upscaler's render resolution), never grow a view
//! past its target, and the snapshot's viewport stays inside them.

use bevy_camera::{MainPassResolutionOverride, Viewport};
use bevy_ecs::world::World;
use bevy_math::UVec2;

use crate::render::fit_viewport;
use crate::{main_pass_extent, snapshot_size, MainPassReport, MainPassSize, WaterPassSettings};

const TARGET: UVec2 = UVec2::new(2560, 1440);
/// DLSS Quality at 1440p (the Balmora walk's render resolution).
const DLSS_Q: UVec2 = UVec2::new(1707, 960);

#[test]
fn the_main_pass_extent_takes_the_upscalers_resolution() {
    assert_eq!(main_pass_extent(None, None, TARGET), TARGET, "no viewport, no upscaler: the target");
    assert_eq!(main_pass_extent(None, Some(&MainPassResolutionOverride(DLSS_Q)), TARGET), DLSS_Q, "DLSS: its render resolution");
    let sub = Viewport { physical_position: UVec2::new(100, 50), physical_size: UVec2::new(800, 600), ..Viewport::default() };
    assert_eq!(main_pass_extent(Some(&sub), None, TARGET), UVec2::new(900, 650), "a sub-viewport: its far corner");
    assert_eq!(main_pass_extent(Some(&sub), Some(&MainPassResolutionOverride(UVec2::new(400, 300))), TARGET), UVec2::new(500, 350));
    let past = Viewport { physical_position: UVec2::new(2000, 1000), physical_size: UVec2::new(1000, 1000), ..Viewport::default() };
    assert_eq!(main_pass_extent(Some(&past), None, TARGET), TARGET, "clamped to the target");
}

#[test]
fn snapshot_follows_the_render_worlds_report() {
    let mut world = World::new();
    let camera = world.spawn_empty().id();
    let other = world.spawn_empty().id();
    let report = MainPassReport::default();
    assert!(WaterPassSettings::default().targets_render_resolution, "on by default");
    assert_eq!(snapshot_size(true, camera, TARGET, TARGET, report.get(camera)), TARGET, "no report yet: the main world's own size");
    report.set(MainPassSize { camera, target: TARGET, extent: DLSS_Q });
    assert_eq!(snapshot_size(true, camera, TARGET, TARGET, report.get(camera)), DLSS_Q, "the upscaler's render resolution");
    assert_eq!(snapshot_size(false, camera, TARGET, TARGET, report.get(camera)), TARGET, "off: the old size");
    assert_eq!(snapshot_size(true, other, TARGET, TARGET, report.get(other)), TARGET, "another camera's report is not this one's");
    let resized = UVec2::new(3840, 2160);
    assert_eq!(snapshot_size(true, camera, resized, resized, report.get(camera)), resized, "a resize not yet rendered: the new target, never smaller");
    report.set(MainPassSize { camera, target: resized, extent: UVec2::new(2560, 1440) });
    assert_eq!(report.get(camera).map(|r| r.extent), Some(UVec2::new(2560, 1440)), "one entry per camera, replaced");
    report.set(MainPassSize { camera: other, target: TARGET, extent: TARGET });
    assert_eq!(report.0.lock().expect("lock").len(), 2);
}

#[test]
fn the_snapshot_viewport_stays_inside_its_targets() {
    assert_eq!(fit_viewport(UVec2::ZERO, DLSS_Q, TARGET), Some((UVec2::ZERO, DLSS_Q)), "fits");
    assert_eq!(fit_viewport(UVec2::ZERO, TARGET, DLSS_Q), Some((UVec2::ZERO, DLSS_Q)), "targets lag a larger view: clipped");
    assert_eq!(fit_viewport(UVec2::new(100, 0), UVec2::new(50, 50), UVec2::new(100, 100)), None, "wholly outside: no draw");
}
