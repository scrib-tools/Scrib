//! Enemy bars, nodes (C30b, `docs/specs/combat-hud.md` "Nodes"): the [`EnemyBars`] view-model drawn
//! as Bevy UI. Presentation only, both views alike (constant pixel size, as the lock marker).
//!
//! - **Target bar**: one node tree (track, damage trail, health fill, optional poise strip) placed
//!   above the focus's [`Lockable::aim_height`] (default when it has none) plus
//!   `combat.hud.target.above_m`, through the first active [`PlayerCamera`] ([`project_marker`]);
//!   hidden behind the camera, off screen, or with no target. Its colours carry the view-model's
//!   alpha (the fade).
//! - **Boss bar**: the boss's name over a wide bar at the bottom centre of the same camera.
//! - **When**: `PostUpdate` after the view-model, transform propagation and the camera update,
//!   before the UI layout, as the marker.
//! - **Look**: [`EnemyBarStyle`] (logical px and colours: layout, not tunables); hosts set it.

use bevy_app::{App, PostUpdate, Startup};
use bevy_camera::visibility::Visibility;
use bevy_camera::{Camera, CameraUpdateSystems};
use bevy_color::{Alpha, Color};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::TransformSystems;
use bevy_transform::components::GlobalTransform;
use bevy_ui::widget::Text;
use bevy_ui::{BackgroundColor, Display, FlexDirection, Node, PositionType, UiRect, UiSystems, UiTargetCamera, Val};
use sf_camera_bevy::PlayerCamera;

use crate::bars::{EnemyBars, EnemyBarsTuning, update_enemy_bars};
use crate::lock::Lockable;
use crate::marker::project_marker;

/// Which bar a root node draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarKind {
    /// Over the focused enemy.
    Target,
    /// Bottom centre.
    Boss,
}

/// A bar's root node and its parts (spawned hidden at startup, one per kind).
#[derive(Component, Clone, Copy, Debug)]
pub struct EnemyBarNode {
    pub kind: BarKind,
    /// The track behind both fills.
    pub track: Entity,
    pub trail: Entity,
    pub health: Entity,
    /// The poise strip (`Display::None` without a meter) and its fill.
    pub poise: Entity,
    pub poise_fill: Entity,
    /// The boss's name text (boss bar only).
    pub name: Option<Entity>,
}

/// The bars' look: sizes in logical px and colours. Hosts set it (e.g. to their HUD's colours).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct EnemyBarStyle {
    pub target_width: f32,
    pub target_height: f32,
    pub boss_width: f32,
    pub boss_height: f32,
    /// The boss bar's distance from the bottom of the view.
    pub boss_bottom: f32,
    pub poise_height: f32,
    /// Space between the health bar and the poise strip.
    pub gap: f32,
    pub track: Color,
    pub trail: Color,
    pub health: Color,
    pub poise: Color,
}

impl Default for EnemyBarStyle {
    fn default() -> Self {
        Self {
            target_width: 96.0, // tunables: const (layout in logical px; hosts set EnemyBarStyle)
            target_height: 6.0, // tunables: const (layout in logical px; hosts set EnemyBarStyle)
            boss_width: 560.0, // tunables: const (layout in logical px; hosts set EnemyBarStyle)
            boss_height: 10.0, // tunables: const (layout in logical px; hosts set EnemyBarStyle)
            boss_bottom: 72.0,
            poise_height: 3.0, // tunables: const (layout in logical px; hosts set EnemyBarStyle)
            gap: 2.0,
            track: Color::srgba(0.0, 0.0, 0.0, 0.6),
            trail: Color::srgb(0.95, 0.8, 0.35),
            health: Color::srgb(0.75, 0.1, 0.1),
            poise: Color::srgb(0.95, 0.95, 0.85),
        }
    }
}

pub(crate) fn add(app: &mut App) {
    app.init_resource::<EnemyBarStyle>().add_systems(Startup, spawn_bars).add_systems(
        PostUpdate,
        (style_bars.run_if(resource_changed::<EnemyBarStyle>), draw_bars)
            .chain()
            .after(update_enemy_bars)
            .after(TransformSystems::Propagate)
            .after(CameraUpdateSystems)
            .before(UiSystems::Prepare),
    );
}

fn spawn_bars(mut commands: Commands) {
    for kind in [BarKind::Target, BarKind::Boss] {
        let fill = |commands: &mut Commands| {
            commands
                .spawn((Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), height: Val::Percent(100.0), width: Val::Percent(0.0), ..Node::default() }, BackgroundColor::default()))
                .id()
        };
        let (trail, health, poise_fill) = (fill(&mut commands), fill(&mut commands), fill(&mut commands));
        let track = commands.spawn((Node { width: Val::Percent(100.0), ..Node::default() }, BackgroundColor::default())).add_children(&[trail, health]).id();
        let poise = commands.spawn((Node { width: Val::Percent(100.0), display: Display::None, ..Node::default() }, BackgroundColor::default())).add_child(poise_fill).id();
        let name = (kind == BarKind::Boss).then(|| commands.spawn((Text::new(""), Node { margin: UiRect::bottom(Val::Px(2.0)), ..Node::default() })).id());
        let root = commands
            .spawn((
                EnemyBarNode { kind, track, trail, health, poise, poise_fill, name },
                Node { position_type: PositionType::Absolute, flex_direction: FlexDirection::Column, ..Node::default() },
                Visibility::Hidden,
            ))
            .id();
        if let Some(name) = name {
            commands.entity(root).add_child(name);
        }
        commands.entity(root).add_children(&[track, poise]);
    }
}

/// [`EnemyBarStyle`] sizes onto the nodes.
fn style_bars(style: Res<EnemyBarStyle>, roots: Query<(Entity, &EnemyBarNode)>, mut nodes: Query<&mut Node>) {
    for (root, bar) in &roots {
        let (width, height) = match bar.kind {
            BarKind::Target => (style.target_width, style.target_height),
            BarKind::Boss => (style.boss_width, style.boss_height),
        };
        if let Ok(mut node) = nodes.get_mut(bar.track) {
            node.height = Val::Px(height);
        }
        if let Ok(mut node) = nodes.get_mut(bar.poise) {
            node.height = Val::Px(style.poise_height);
            node.margin = UiRect::top(Val::Px(style.gap));
        }
        if let Ok(mut node) = nodes.get_mut(root) {
            node.width = Val::Px(width);
            if bar.kind == BarKind::Boss {
                node.bottom = Val::Px(style.boss_bottom);
                node.left = Val::Percent(50.0);
                node.margin = UiRect::left(Val::Px(-width / 2.0));
            }
        }
    }
}

type RootQuery<'a> = (Entity, &'a EnemyBarNode, &'a mut Node, &'a mut Visibility, Option<&'a UiTargetCamera>);

/// Each frame: the bars from [`EnemyBars`] (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn draw_bars(
    mut commands: Commands,
    (bars, style, tuning): (Res<EnemyBars>, Res<EnemyBarStyle>, Res<EnemyBarsTuning>),
    cameras: Query<(Entity, &Camera, &GlobalTransform), With<PlayerCamera>>,
    targets: Query<(&GlobalTransform, Option<&Lockable>)>,
    mut roots: Query<RootQuery>,
    mut parts: Query<(&mut Node, &mut BackgroundColor), Without<EnemyBarNode>>,
    mut texts: Query<&mut Text>,
) {
    let camera = cameras.iter().find(|c| c.1.is_active);
    for (root, bar, mut node, mut visibility, on) in &mut roots {
        let mut fill = |e: Entity, fraction: f32, color: Color| {
            if let Ok((mut n, mut bg)) = parts.get_mut(e) {
                let w = Val::Percent(fraction.clamp(0.0, 1.0) * 100.0);
                if n.width != w {
                    n.width = w;
                }
                bg.set_if_neq(BackgroundColor(color));
            }
        };
        let shown = match bar.kind {
            BarKind::Target => bars.target.and_then(|t| {
                let (cam, camera, view) = camera?;
                let (at, lockable) = targets.get(t.entity).ok()?;
                let height = lockable.copied().unwrap_or_default().aim_height + tuning.target.above_m;
                let point = view.affine().inverse().transform_point3(at.translation() + Vec3::Y * height);
                let p = project_marker(camera.clip_from_view(), point, camera.logical_viewport_size()?)?;
                let poise_h = if t.poise.is_some() { style.gap + style.poise_height } else { 0.0 };
                let (left, top) = (Val::Px(p.x - style.target_width / 2.0), Val::Px(p.y - style.target_height - poise_h));
                if node.left != left || node.top != top {
                    node.left = left;
                    node.top = top;
                }
                let a = |c: Color| c.with_alpha(c.alpha() * t.alpha);
                fill(bar.track, 1.0, a(style.track));
                fill(bar.trail, t.trail, a(style.trail));
                fill(bar.health, t.health, a(style.health));
                fill(bar.poise_fill, t.poise.unwrap_or(0.0), a(style.poise));
                Some((Some(cam), t.poise.is_some(), a(style.track)))
            }),
            BarKind::Boss => bars.boss.as_ref().map(|b| {
                fill(bar.track, 1.0, style.track);
                fill(bar.trail, b.trail, style.trail);
                fill(bar.health, b.health, style.health);
                fill(bar.poise_fill, b.poise.unwrap_or(0.0), style.poise);
                if let Some(mut text) = bar.name.and_then(|n| texts.get_mut(n).ok())
                    && text.0 != b.name
                {
                    text.0.clone_from(&b.name);
                }
                (camera.map(|c| c.0), b.poise.is_some(), style.track)
            }),
        };
        let Some((cam, poise, track)) = shown else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        if let Ok((mut n, mut bg)) = parts.get_mut(bar.poise) {
            let display = if poise { Display::Flex } else { Display::None };
            if n.display != display {
                n.display = display;
            }
            bg.set_if_neq(BackgroundColor(track));
        }
        visibility.set_if_neq(Visibility::Inherited);
        if let Some(cam) = cam
            && on.map(|t| t.0) != Some(cam)
        {
            commands.entity(root).insert(UiTargetCamera(cam));
        }
    }
}
