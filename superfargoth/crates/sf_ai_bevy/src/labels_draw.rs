//! Feature `debug`, slice AIL-1: draws the AI debug labels ([`crate::labels`]) as immediate-mode
//! stroke gizmo text facing the camera, a constant pixel height (`ai.labels.text_px` at the 1080p
//! reference), coloured by tier, with a path line from the feet to where line 1 goes. Only while
//! the `ai.labels` console variable is on and the app has Bevy's gizmo plugin (headless tests have
//! none: nothing runs there).
//!
//! Two systems: [`collect`] (exclusive: the game's [`crate::LabelNames`] hook reads the world)
//! fills [`AiLabelFrame`], then [`draw`] turns it into gizmos. [`pick_in_view`] is the selection
//! a game binds to a key (the AI lab: the screen centre), UE's "point + key".

use bevy_app::{App, PostUpdate};
use bevy_camera::{Camera, Projection};
use bevy_color::{Alpha, Color};
use bevy_ecs::prelude::*;
use bevy_gizmos::config::GizmoConfigStore;
use bevy_gizmos::prelude::Gizmos;
use bevy_math::{Isometry3d, Quat, Vec2, Vec3};
use bevy_transform::TransformSystems;
use bevy_transform::components::GlobalTransform;
use sf_ai::Tier;
use sf_console_bevy::console_flag;
use sf_controller_bevy::Mover;
use sf_ids::ActorKey;
use sf_nav_bevy::NavCorridor;

use crate::labels::{AiLabelSettings, AiLabelVar, LabelShade, actor_label, destination, labelled, pick_actor, scaled_px, world_height};
use crate::perception_gizmos::Anchor;
use crate::{AiActor, AiDirectives, AiSelected, AiTier};

/// Bottom label line above the feet, metres: one line above `ai.gizmos`' plan text (which stacks
/// down from 2.1 m), so the selected NPC's two overlays don't overlap.
// tunables: const (layout: dev-only label placement, not gameplay)
const LABEL_LIFT_M: f32 = 2.27;
/// Line spacing as a multiple of the text height.
// tunables: const (layout: dev-only label line spacing, not gameplay)
const LINE_SPACING: f32 = 1.4;
/// Text height through a camera with no perspective projection, metres.
// tunables: const (layout: dev-only fallback text size, not gameplay)
const FLAT_TEXT_M: f32 = 0.12;
/// Alpha of the path line.
// tunables: const (layout: dev-only path line alpha, not gameplay)
const PATH_ALPHA: f32 = 0.6;
/// The path line sits this far above the ground, metres.
// tunables: const (layout: dev-only path line lift, not gameplay)
const PATH_LIFT_M: f32 = 0.05;

/// One label to draw this frame (render space).
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnLabel {
    pub actor: ActorKey,
    pub feet: Vec3,
    pub lines: [String; 2],
    pub shade: LabelShade,
    /// World height of the text, metres.
    pub height_m: f32,
    /// Feet to destination; empty when line 1 has no place.
    pub path: Vec<Vec3>,
}

/// This frame's labels and the camera's rotation (the text faces it).
#[derive(Resource, Clone, Debug, Default)]
pub struct AiLabelFrame {
    pub labels: Vec<DrawnLabel>,
    pub facing: Quat,
}

pub(crate) fn add(app: &mut App) {
    let var = app.world().resource::<AiLabelVar>().0;
    app.init_resource::<AiLabelFrame>().add_systems(
        PostUpdate,
        (collect, draw)
            .chain()
            .after(TransformSystems::Propagate)
            .run_if(resource_exists::<GizmoConfigStore>)
            .run_if(console_flag(var)),
    );
}

/// The colour of a shade: selected white; tier 2 green, tier 1 amber, tier 0 grey (the plan
/// overlay's palette).
#[must_use]
pub fn shade_color(shade: LabelShade) -> Color {
    match shade {
        LabelShade::Selected => Color::WHITE,
        LabelShade::Tier(Tier::Full) => Color::srgb(0.3, 0.9, 0.4),
        LabelShade::Tier(Tier::Reduced) => Color::srgb(1.0, 0.75, 0.2),
        LabelShade::Tier(Tier::Logical) => Color::srgb(0.6, 0.6, 0.6),
    }
}

/// The active camera with the highest order: its transform, and its vertical fov when it is a
/// perspective camera.
fn active_camera(world: &mut World) -> Option<(Camera, GlobalTransform, Option<f32>)> {
    let mut cams = world.query_filtered::<(&Camera, &GlobalTransform, Option<&Projection>), Without<sf_view_bevy::Offscreen>>();
    cams.iter(world).filter(|(c, ..)| c.is_active).max_by_key(|(c, ..)| c.order).map(|(c, t, p)| {
        let fov = match p {
            Some(Projection::Perspective(pp)) => Some(pp.fov),
            _ => None,
        };
        (c.clone(), *t, fov)
    })
}

/// Every actor with a spawned body: (key, entity, feet, distance to `cam`).
fn bodies(world: &mut World, cam: Vec3) -> Vec<(ActorKey, Entity, Vec3, f32)> {
    let mut q = world.query::<(Entity, &AiActor, &GlobalTransform)>();
    q.iter(world)
        .map(|(e, a, t)| {
            let feet = t.translation();
            (a.0, e, feet, feet.distance(cam))
        })
        .collect()
}

/// Render-space points from the feet to line 1's place: the corridor's corners when the body has
/// one, else a straight line to the place (same worldspace only); empty for kinds with no place.
fn path_points(world: &World, entity: Entity, actor: ActorKey, feet: Vec3) -> Vec<Vec3> {
    let Some(d) = world.get_resource::<AiDirectives>().and_then(|s| s.get(actor)).and_then(|s| s.serving()) else {
        return Vec::new();
    };
    let to = destination(&d.spec.kind);
    let corridor_ok = !matches!(d.spec.kind, sf_ai::DirectiveKind::Follow(_) | sf_ai::DirectiveKind::Fight(_));
    let (Some(mover), Some(at)) = (world.get::<Mover>(entity), world.get::<GlobalTransform>(entity)) else {
        return Vec::new();
    };
    let anchor = Anchor::of(mover, at);
    let lift = Vec3::Y * PATH_LIFT_M;
    let nav = world.get::<NavCorridor>(entity);
    if corridor_ok && let Some(corridor) = nav.and_then(|n| n.corridor.as_ref()) {
        let mut points = vec![feet + lift];
        points.extend(corridor.corners().iter().map(|c| anchor.to_render(c.pos) + lift));
        return points;
    }
    match to {
        Some(to) if nav.is_none_or(|n| n.worldspace == to.worldspace) => vec![feet + lift, anchor.to_render(to.pos) + lift],
        _ => Vec::new(),
    }
}

/// Fills [`AiLabelFrame`]: who is labelled ([`labelled`]), their lines ([`actor_label`]), shade,
/// text height at their distance and path.
fn collect(world: &mut World) {
    let Some((_, cam, fov)) = active_camera(world) else {
        world.resource_mut::<AiLabelFrame>().labels.clear();
        return;
    };
    let settings = *world.resource::<AiLabelSettings>();
    let selected = world.resource::<AiSelected>().0;
    let all = bodies(world, cam.translation());
    let keys = labelled(all.iter().map(|(k, _, _, d)| (*k, *d)), selected, &settings);
    let world_ref: &World = world;
    let labels = keys
        .into_iter()
        .filter_map(|key| all.iter().find(|(k, ..)| *k == key))
        .map(|&(actor, entity, feet, dist)| {
            let tier = world_ref.get::<AiTier>(entity).map_or(Tier::Logical, |t| t.tier);
            DrawnLabel {
                actor,
                feet,
                lines: actor_label(world_ref, entity, actor),
                shade: if selected == Some(actor) { LabelShade::Selected } else { LabelShade::Tier(tier) },
                height_m: fov.map_or(FLAT_TEXT_M, |f| world_height(settings.text_px, dist, f)),
                path: path_points(world_ref, entity, actor, feet),
            }
        })
        .collect();
    let mut frame = world.resource_mut::<AiLabelFrame>();
    frame.labels = labels;
    frame.facing = cam.rotation();
}

#[allow(clippy::needless_pass_by_value)]
fn draw(frame: Res<AiLabelFrame>, mut gizmos: Gizmos) {
    let facing = frame.facing;
    let up = facing * Vec3::Y;
    for l in &frame.labels {
        let color = shade_color(l.shade);
        let bottom = l.feet + Vec3::Y * LABEL_LIFT_M;
        let [doing, why] = &l.lines;
        let iso = |at: Vec3| Isometry3d::new(at, facing);
        gizmos.text(iso(bottom + up * (l.height_m * LINE_SPACING)), doing, l.height_m, Vec2::ZERO, color);
        gizmos.text(iso(bottom), why, l.height_m, Vec2::ZERO, color);
        if l.path.len() >= 2 {
            gizmos.linestrip(l.path.iter().copied(), color.with_alpha(PATH_ALPHA));
        }
    }
}

/// The labelled actor whose head (the label's bottom) projects nearest `viewport_point` (logical
/// pixels) through the active camera, within `ai.labels.pick_px` scaled to the viewport. For a
/// game key (the AI lab picks at the screen centre); works whether labels are drawn or not.
pub fn pick_in_view(world: &mut World, viewport_point: Vec2) -> Option<ActorKey> {
    let (camera, cam, _) = active_camera(world)?;
    let settings = *world.resource::<AiLabelSettings>();
    let selected = world.get_resource::<AiSelected>().and_then(|s| s.0);
    let all = bodies(world, cam.translation());
    let keys = labelled(all.iter().map(|(k, _, _, d)| (*k, *d)), selected, &settings);
    let height = camera.logical_viewport_size().map_or(crate::labels::REFERENCE_HEIGHT_PX, |s| s.y);
    let heads = all.iter().filter(|(k, ..)| keys.contains(k)).filter_map(|(k, _, feet, _)| {
        camera.world_to_viewport(&cam, *feet + Vec3::Y * LABEL_LIFT_M).ok().map(|p| (*k, p))
    });
    pick_actor(viewport_point, heads, scaled_px(settings.pick_px, height))
}
