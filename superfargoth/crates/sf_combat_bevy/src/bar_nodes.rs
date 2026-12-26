//! Enemy bars, nodes (C30b, `docs/specs/combat-hud.md` "Nodes"): the [`EnemyBars`] view-model drawn
//! as Bevy UI. Presentation only, both views alike (constant pixel size, as the lock marker).
//!
//! - **Target bar**: one node tree (track, damage trail, health fill, the part the last blow took, optional poise strip) placed
//!   above the focus's [`Lockable::aim_height`] (default when it has none) plus
//!   `combat.hud.target.above_m`, through the first active [`PlayerCamera`] ([`project_marker`]);
//!   hidden behind the camera, off screen, or with no target. Its colours carry the view-model's
//!   alpha (the fade: Bevy 0.20 UI has no node opacity, so each part's colour is its base times
//!   the alpha, [`BarColor`]).
//!   `Val::Px` is scaled by `UiScale`, the projected point is not: it is divided by it.
//! - **Boss bar**: the boss's name over a wide bar at the bottom centre of the same camera.
//! - **When**: `PostUpdate` after the view-model, transform propagation and the camera update,
//!   before the UI layout, as the marker.
//! - **Look**: [`EnemyBarStyle`] (logical px and default colours: layout, not tunables); hosts set
//!   it. Themes recolour the parts by name (`#sf-enemy-target-health`, [`part_name`]): the roots are
//!   [`UiStyleRoot`]s, so the theme sheet (`sf_ui_css`) styles them as it styles the HUD's bars; a
//!   colour the sheet writes becomes the part's base (BG-126).

use bevy_app::{App, PostUpdate, Startup};
use bevy_camera::visibility::Visibility;
use bevy_camera::{Camera, CameraUpdateSystems};
use bevy_color::{Alpha, Color};
use bevy_ecs::name::Name;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::TransformSystems;
use bevy_transform::components::GlobalTransform;
use bevy_ui::widget::Text;
use bevy_ui::{BackgroundColor, Display, FlexDirection, Node, PositionType, UiRect, UiScale, UiSystems, UiTargetCamera, Val};
use sf_action_bevy::ActionBody;
use sf_camera_bevy::PlayerCamera;
use sf_ui_bevy::{HudPart, UiStyleRoot};

use crate::Combatant;
use crate::bars::{EnemyBars, EnemyBarsTuning, Taken, update_enemy_bars};
use crate::lock::{Lockable, aim_over_root};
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
    /// What the last blow took, lit (no width: nothing lit).
    pub taken: Entity,
    /// The poise strip (`Display::None` without a meter) and its fill.
    pub poise: Entity,
    pub poise_fill: Entity,
    /// The boss's name text (boss bar only).
    pub name: Option<Entity>,
}

/// A bar part's colour: `base` (the style's default, or what the theme sheet wrote) and `drawn`
/// (the base faded, last written). A `BackgroundColor` that is not `drawn` was written by someone
/// else (the sheet) and becomes the base.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct BarColor {
    pub base: Color,
    pub drawn: Color,
}

/// The part names themes select (`#sf-enemy-<bar>-<part>`): `bar` is `target` or `boss`, `part` one
/// of `bar` (the root), `track`, `trail`, `health`, `taken` (lit by a blow), `poise` (the strip), `poise-fill`, `name`.
#[must_use]
pub fn part_name(kind: BarKind, part: &str) -> String {
    let bar = match kind {
        BarKind::Target => "target",
        BarKind::Boss => "boss",
    };
    format!("sf-enemy-{bar}-{part}")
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
    /// How far the lit part stands out above and below the bar.
    pub taken_out: f32,
    pub track: Color,
    pub trail: Color,
    pub health: Color,
    pub taken: Color,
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
            taken_out: 2.0, // tunables: const (layout in logical px; hosts set EnemyBarStyle)
            track: Color::srgba(0.0, 0.0, 0.0, 0.6),
            trail: Color::srgb(0.95, 0.8, 0.35),
            health: Color::srgb(0.75, 0.1, 0.1),
            taken: Color::srgb(0.95, 0.95, 0.85),
            poise: Color::srgb(0.95, 0.8, 0.15),
        }
    }
}

pub(crate) fn add(app: &mut App) {
    app.init_resource::<EnemyBarStyle>().add_systems(Startup, spawn_bars).add_systems(
        PostUpdate,
        (style_bars.run_if(resource_changed::<EnemyBarStyle>), draw_bars.run_if(crate::rest::bars_drawn))
            .chain()
            .after(update_enemy_bars)
            .after(TransformSystems::Propagate)
            .after(CameraUpdateSystems)
            .before(UiSystems::Prepare),
    );
}

fn spawn_bars(mut commands: Commands, style: Res<EnemyBarStyle>) {
    let colour = |c: Color| (BackgroundColor(c), BarColor { base: c, drawn: c });
    for kind in [BarKind::Target, BarKind::Boss] {
        let fill = |commands: &mut Commands, part: &str, c: Color| {
            commands
                .spawn((
                    Name::new(part_name(kind, part)),
                    Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), height: Val::Percent(100.0), width: Val::Percent(0.0), ..Node::default() },
                    colour(c),
                ))
                .id()
        };
        let (trail, health, taken) =
            (fill(&mut commands, "trail", style.trail), fill(&mut commands, "health", style.health), fill(&mut commands, "taken", style.taken));
        let poise_fill = fill(&mut commands, "poise-fill", style.poise);
        let track = commands.spawn((Name::new(part_name(kind, "track")), Node { width: Val::Percent(100.0), ..Node::default() }, colour(style.track))).add_children(&[trail, health, taken]).id();
        let poise = commands
            .spawn((Name::new(part_name(kind, "poise")), Node { width: Val::Percent(100.0), display: Display::None, ..Node::default() }, colour(style.track)))
            .add_child(poise_fill)
            .id();
        let name = (kind == BarKind::Boss)
            .then(|| commands.spawn((Name::new(part_name(kind, "name")), Text::new(""), Node { margin: UiRect::bottom(Val::Px(2.0)), ..Node::default() })).id());
        let root = commands
            .spawn((
                EnemyBarNode { kind, track, trail, health, taken, poise, poise_fill, name },
                Name::new(part_name(kind, "bar")),
                UiStyleRoot,
                HudPart::new(match kind {
                    BarKind::Target => "hud.target",
                    BarKind::Boss => "hud.boss",
                }),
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

/// [`EnemyBarStyle`] sizes and colours onto the nodes (a theme rule applied later wins).
fn style_bars(style: Res<EnemyBarStyle>, roots: Query<(Entity, &EnemyBarNode)>, mut nodes: Query<&mut Node>, mut colours: Query<(&mut BackgroundColor, &mut BarColor)>) {
    for (root, bar) in &roots {
        for (part, c) in [(bar.track, style.track), (bar.trail, style.trail), (bar.health, style.health), (bar.taken, style.taken), (bar.poise, style.track), (bar.poise_fill, style.poise)] {
            if let Ok((mut bg, mut colour)) = colours.get_mut(part) {
                *colour = BarColor { base: c, drawn: c };
                bg.set_if_neq(BackgroundColor(c));
            }
        }
        let (width, height) = match bar.kind {
            BarKind::Target => (style.target_width, style.target_height),
            BarKind::Boss => (style.boss_width, style.boss_height),
        };
        if let Ok(mut node) = nodes.get_mut(bar.track) {
            node.height = Val::Px(height);
        }
        if let Ok(mut node) = nodes.get_mut(bar.taken) {
            node.top = Val::Px(-style.taken_out);
            node.height = Val::Px(height + 2.0 * style.taken_out);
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

type TargetQuery = (&'static GlobalTransform, Option<&'static Lockable>, Option<&'static ActionBody>, Option<&'static Combatant>);

/// Each frame: the bars from [`EnemyBars`] (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn draw_bars(
    mut commands: Commands,
    (bars, style, tuning): (Res<EnemyBars>, Res<EnemyBarStyle>, Res<EnemyBarsTuning>),
    cameras: Query<(Entity, &Camera, &GlobalTransform), With<PlayerCamera>>,
    targets: Query<TargetQuery>,
    mut roots: Query<RootQuery>,
    mut parts: Query<(&mut Node, &mut BackgroundColor, &mut BarColor), Without<EnemyBarNode>>,
    mut texts: Query<&mut Text>,
    ui_scale: Option<Res<UiScale>>,
) {
    let ui_scale = ui_scale.map_or(1.0, |s| s.0);
    let camera = cameras.iter().find(|c| c.1.is_active);
    for (root, bar, mut node, mut visibility, on) in &mut roots {
        // `fraction` of the width (`None`: the width stays), the colour faded to `alpha`.
        let mut fill = |e: Entity, fraction: Option<f32>, alpha: f32| {
            if let Ok((mut n, mut bg, mut colour)) = parts.get_mut(e) {
                if let Some(fraction) = fraction {
                    let w = Val::Percent(fraction.clamp(0.0, 1.0) * 100.0);
                    if n.width != w {
                        n.width = w;
                    }
                }
                if bg.0 != colour.drawn {
                    colour.base = bg.0;
                }
                let base = colour.base;
                colour.drawn = base.with_alpha(base.alpha() * alpha);
                bg.set_if_neq(BackgroundColor(colour.drawn));
            }
        };
        let mut left_of = None;
        // The part from `to` up to `from`, as bright as its light.
        let span = |taken: Option<Taken>| taken.map_or((0.0, 0.0, 0.0), |t| (t.to, t.from - t.to, t.light));
        let shown = match bar.kind {
            BarKind::Target => bars.target.and_then(|t| {
                let (cam, camera, view) = camera?;
                let (at, lockable, body, who) = targets.get(t.entity).ok()?;
                let over = aim_over_root(body, lockable.copied().unwrap_or_default(), who) + Vec3::Y * tuning.target.above_m;
                let point = view.affine().inverse().transform_point3(at.translation() + over);
                let p = project_marker(camera.clip_from_view(), point, camera.logical_viewport_size()?)? / ui_scale;
                let poise_h = if t.poise.is_some() { style.gap + style.poise_height } else { 0.0 };
                let (left, top) = (Val::Px(p.x - style.target_width / 2.0), Val::Px(p.y - style.target_height - poise_h));
                if node.left != left || node.top != top {
                    node.left = left;
                    node.top = top;
                }
                fill(bar.track, Some(1.0), t.alpha);
                fill(bar.trail, Some(t.trail), t.alpha);
                fill(bar.health, Some(t.health), t.alpha);
                let (at, width, light) = span(t.taken);
                fill(bar.taken, Some(width), t.alpha * light);
                left_of = Some((bar.taken, at));
                fill(bar.poise_fill, Some(t.poise.unwrap_or(0.0)), t.alpha);
                fill(bar.poise, None, t.alpha);
                Some((Some(cam), t.poise.is_some()))
            }),
            BarKind::Boss => bars.boss.as_ref().map(|b| {
                fill(bar.track, Some(1.0), 1.0);
                fill(bar.trail, Some(b.trail), 1.0);
                fill(bar.health, Some(b.health), 1.0);
                let (at, width, light) = span(b.taken);
                fill(bar.taken, Some(width), light);
                left_of = Some((bar.taken, at));
                fill(bar.poise_fill, Some(b.poise.unwrap_or(0.0)), 1.0);
                fill(bar.poise, None, 1.0);
                if let Some(mut text) = bar.name.and_then(|n| texts.get_mut(n).ok())
                    && text.0 != b.name
                {
                    text.0.clone_from(&b.name);
                }
                (camera.map(|c| c.0), b.poise.is_some())
            }),
        };
        let Some((cam, poise)) = shown else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        if let Some((mut n, at)) = left_of.and_then(|(e, at)| Some((parts.get_mut(e).ok()?.0, Val::Percent(at * 100.0))))
            && n.left != at
        {
            n.left = at;
        }
        if let Ok((mut n, ..)) = parts.get_mut(bar.poise) {
            let display = if poise { Display::Flex } else { Display::None };
            if n.display != display {
                n.display = display;
            }
        }
        visibility.set_if_neq(Visibility::Inherited);
        if let Some(cam) = cam
            && on.map(|t| t.0) != Some(cam)
        {
            commands.entity(root).insert(UiTargetCamera(cam));
        }
    }
}
