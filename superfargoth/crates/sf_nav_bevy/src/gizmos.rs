//! Feature `debug`: the `nav.draw` layers as immediate-mode gizmos (nav.md "Debug draw"). Tiles
//! draw as Detour's `duDebugDrawNavMeshPolyBoundaries` does: every polygon edge, along the detail
//! mesh so it follows the ground, in its area's colour, inner edges faint and walls (edges with no
//! neighbour) solid; disabled polygons grey.
//! Paths draw as a yellow line through the recorded waypoints with a tick at each.
//! Links ([`NavLinkView`]) draw as an arrow over their arc in their kind's colour; where the
//! generator looked and made none stands a red post, with the reason on it near the camera.
//!
//! Immediate mode, rebuilt from the backend every frame: tiles stream and door patches change
//! polygon state, so a retained mesh would need invalidation for no gain in a debug view. Drawn
//! only when the app has Bevy's gizmo plugin and a layer is on.

use bevy_app::{App, PostUpdate};
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_gizmos::config::GizmoConfigStore;
use bevy_gizmos::gizmos::Gizmos;
use bevy_math::Isometry3d;
use glam::{Vec2, Vec3};
use sf_nav::{AreaId, LinkRefusal, LinkReport, PolyFlags, TileGeometry, TraverseKind};

use crate::link_view::refusal_name;
use crate::{
    DrawEye, NavDebugPaths, NavDraw, NavDrawFrame, NavDrawn, NavLinkView, NavMeshes, NavSystems, PathLayer,
};

/// Lift above the polygons, meters, so lines don't z-fight with the ground they lie on.
const LIFT: f32 = 0.05;
/// Line alpha of walls (edges with no neighbour) and of edges shared with another polygon.
const WALL_ALPHA: f32 = 1.0;
const INNER_ALPHA: f32 = 0.35;
/// Paths sit above the tiles.
const PATH_LIFT: f32 = 0.12;
/// Waypoint tick height, meters.
const TICK: f32 = 0.3;
/// A link's arc over the higher of its ends, meters, and its straight pieces.
const ARC: f32 = 0.4;
const ARC_PIECES: u8 = 8;
/// A refusal's post, and its label's letters, meters.
const POST: f32 = 0.3;
const LABEL_SIZE: f32 = 0.12; // tunables: const (debug layout)
/// Labels farther than this from the camera are left out: they would only overlap.
const LABEL_RANGE_M: f32 = 8.0; // tunables: const (debug layout)

pub(crate) fn add(app: &mut App) {
    app.add_systems(
        PostUpdate,
        draw.in_set(NavSystems::Draw)
            .run_if(resource_exists::<GizmoConfigStore>)
            .run_if(|d: Res<NavDraw>, l: Res<NavLinkView>, n: Res<NavDrawn>| {
                d.tiles || d.paths.is_some() || l.on() || *n != NavDrawn::default()
            }),
    );
}

/// An area's colour: golden-angle hues, so neighbouring ids differ (Detour's `duIntToCol`).
fn area_color(area: AreaId, flags: PolyFlags, alpha: f32) -> Color {
    if flags.contains(PolyFlags::DISABLED) {
        return Color::srgba(0.5, 0.5, 0.5, alpha);
    }
    let hue = (f32::from(area.0) * 137.508) % 360.0;
    Color::hsla(hue, 0.85, 0.55, alpha)
}

/// The tile's polygon outlines along the detail mesh ([`TileGeometry::for_each_edge`]), so they
/// follow the sampled ground instead of cutting under it between polygon corners.
fn draw_tile(gizmos: &mut Gizmos, geo: &TileGeometry, base: Vec3) -> usize {
    let lift = base + Vec3::Y * LIFT;
    geo.for_each_edge(|e| {
        let s = geo.polys[e.poly].state;
        let alpha = if e.wall { WALL_ALPHA } else { INNER_ALPHA };
        gizmos.line(e.a + lift, e.b + lift, area_color(s.area, s.flags, alpha));
    });
    geo.polys.len()
}

/// A link kind's colour, as [`crate::link_view::LEGEND`] says it.
fn kind_color(kind: TraverseKind) -> Color {
    match kind {
        TraverseKind::Mantle => Color::srgb(0.2, 0.95, 0.35),
        TraverseKind::Vault => Color::srgb(0.2, 0.9, 0.95),
        TraverseKind::Drop => Color::srgb(1.0, 0.6, 0.1),
        TraverseKind::Jump => Color::srgb(0.95, 0.25, 0.9),
        _ => Color::WHITE,
    }
}

/// One tile's links and refusals, `base` from the draw frame's origin; how many of each.
fn draw_links(gizmos: &mut Gizmos, report: &LinkReport, base: Vec3, eye: Option<DrawEye>) -> (usize, usize) {
    let lift = base + Vec3::Y * LIFT;
    for l in &report.links {
        let (a, b, color) = (l.a + lift, l.b + lift, kind_color(l.kind));
        // A quadratic curve reaches half way to its middle point.
        let mut mid = a.midpoint(b);
        mid.y = 2.0 * (a.y.max(b.y) + ARC) - mid.y;
        let at = |i: u8| {
            let t = f32::from(i) / f32::from(ARC_PIECES);
            a.lerp(mid, t).lerp(mid.lerp(b, t), t)
        };
        gizmos.linestrip((0..ARC_PIECES).map(at), color);
        gizmos.arrow(at(ARC_PIECES - 1), b, color);
    }
    let red = Color::srgb(1.0, 0.2, 0.15);
    // The same link twice is no refusal to whoever looks.
    let posts = report.refused.iter().filter(|r| r.1 != LinkRefusal::Duplicate);
    let mut count = 0;
    for &(at, why) in posts {
        let (foot, top) = (at + lift, at + lift + Vec3::Y * POST);
        gizmos.line(foot, top, red);
        if let Some(eye) = eye.filter(|e| e.at.distance(top) <= LABEL_RANGE_M) {
            let label = Isometry3d::new(top + Vec3::Y * LABEL_SIZE, eye.facing);
            gizmos.text(label, refusal_name(why), LABEL_SIZE, Vec2::ZERO, red);
        }
        count += 1;
    }
    (report.links.len(), count)
}

fn draw(
    meshes: Option<Res<NavMeshes>>,
    layers: Res<NavDraw>,
    view: Res<NavLinkView>,
    frame: Res<NavDrawFrame>,
    paths: Res<NavDebugPaths>,
    mut drawn: ResMut<NavDrawn>,
    mut gizmos: Gizmos,
) {
    let mut count = NavDrawn::default();
    let shown = |ws: &sf_world::WorldspaceId| frame.worldspace.as_ref().is_none_or(|w| w == ws);
    if layers.tiles
        && let Some(meshes) = &meshes
    {
        for t in meshes.0.tile_summaries() {
            if !shown(&t.key.ws) {
                continue;
            }
            let Some(geo) = meshes.0.tile_geometry(&t.key) else {
                continue;
            };
            let base = frame.origin.delta_f32(geo.origin);
            count.polys += draw_tile(&mut gizmos, &geo, base);
            count.tiles += 1;
        }
    }
    if view.on() {
        for (origin, report) in view.shown(&frame) {
            let (links, refused) = draw_links(&mut gizmos, report, frame.origin.delta_f32(origin), frame.eye);
            count.links += links;
            count.refused += refused;
        }
    }
    if let Some(layer) = &layers.paths {
        let color = Color::srgb(1.0, 0.9, 0.15);
        for (actor, points) in &paths.0 {
            if matches!(layer, PathLayer::Actor(a) if a != actor) {
                continue;
            }
            let at: Vec<Vec3> = points
                .iter()
                .filter(|p| shown(&p.worldspace))
                .map(|p| frame.origin.delta_f32(p.pos) + Vec3::Y * PATH_LIFT)
                .collect();
            gizmos.linestrip(at.iter().copied(), color);
            for p in &at {
                gizmos.line(*p, *p + Vec3::Y * TICK, color);
            }
            count.path_points += at.len();
        }
    }
    if *drawn != count {
        *drawn = count;
    }
}
