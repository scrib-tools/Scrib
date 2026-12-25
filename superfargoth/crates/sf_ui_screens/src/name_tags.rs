//! Names over heads (net.md "Names over heads"): [`NameTag`] on whoever has one, [`NameTagsPlugin`] for the camera one looks
//! through. A name is shown while the look passes close by the body, and for a moment after ([`HOLD_S`]), or while the body is
//! further away than [`FAR_M`]; else the picture stays clean. It fades in and out.
//!
//! Walls do not hide it: names are there to find each other. It stands under every screen (their roots begin far above
//! z 0), and its nodes exist only while a name is seen. A sheet styles `.sf-name-tag`; the fade goes on top of its colours.

use std::marker::PhantomData;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_camera::{Camera, CameraUpdateSystems};
use bevy_color::{Alpha, Color};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::SystemCondition;
use bevy_math::{Vec2, Vec3};
use bevy_picking::Pickable;
use bevy_text::{FontSize, TextColor, TextFont};
use bevy_time::Time;
use bevy_transform::TransformSystems;
use bevy_transform::components::GlobalTransform;
use bevy_ui::prelude::*;
use bevy_ui::widget::TextShadow;
use bevy_ui::{UiScale, UiSystems, UiTargetCamera};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_ui_bevy::UiStyleRoot;

use crate::widgets::{ScreenColors, part};

/// `ui.names.look_deg`: how close by a body the look must pass.
// tunables: not in the catalog (only a game with several players has names over heads)
pub const LOOK_DEG: Def<f32> = def!(float "ui.names.look_deg" = 4.0)
    .range(0.0, 45.0)
    .unit(Unit::Degrees)
    .help("Another player's name shows while you look this close to them")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.names.far_m`: from here on the name is always shown.
// tunables: not in the catalog (only a game with several players has names over heads)
pub const FAR_M: Def<f32> = def!(float "ui.names.far_m" = 30.0)
    .range(0.0, 1000.0)
    .unit(Unit::Meters)
    .help("Another player's name always shows when they are further away than this")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.names.hold_s`: how long a name stays after the look has left.
// tunables: not in the catalog (only a game with several players has names over heads)
pub const HOLD_S: Def<f32> = def!(float "ui.names.hold_s" = 0.6)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("How long another player's name stays after you look away")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.names.fade_s`: how long a name takes to come or go.
// tunables: not in the catalog (only a game with several players has names over heads)
pub const FADE_S: Def<f32> = def!(float "ui.names.fade_s" = 0.25)
    .range(0.0, 3.0)
    .unit(Unit::Seconds)
    .help("How long another player's name takes to appear or fade (0: at once)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.names.above_m`: how far over the head it stands.
// tunables: not in the catalog (only a game with several players has names over heads)
pub const ABOVE_M: Def<f32> = def!(float "ui.names.above_m" = 0.2)
    .range(0.0, 2.0)
    .unit(Unit::Meters)
    .help("How far above another player's head their name stands")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

pub const TUNABLES: &[&dyn AnyDef] = &[&LOOK_DEG, &FAR_M, &HOLD_S, &FADE_S, &ABOVE_M];

/// The live [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct NameTagSettings {
    pub look_deg: f32,
    pub far_m: f32,
    pub hold_s: f32,
    pub fade_s: f32,
    pub above_m: f32,
}

impl Default for NameTagSettings {
    fn default() -> Self {
        Self {
            look_deg: LOOK_DEG.default_value(),
            far_m: FAR_M.default_value(),
            hold_s: HOLD_S.default_value(),
            fade_s: FADE_S.default_value(),
            above_m: ABOVE_M.default_value(),
        }
    }
}

/// The name of an entity that stands at its `GlobalTransform`, `height` meters tall.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct NameTag {
    pub text: String,
    pub height: f32,
}

/// The node of a name that is seen.
#[derive(Component, Debug)]
pub struct NameTagNode {
    /// Whose name.
    pub of: Entity,
    /// 0 gone to 1 there.
    pub alpha: f32,
    /// Since it was last wanted.
    unwanted_s: f32,
    text: Ink,
    shadow: Ink,
}

/// A colour as the sheet or the code wants it, and as it was last written, faded. Another one found there is the sheet's.
#[derive(Clone, Copy, Debug)]
struct Ink {
    base: Color,
    drawn: Color,
}

impl Ink {
    fn new(base: Color) -> Self {
        Self { base, drawn: base.with_alpha(0.0) }
    }

    fn faded(&mut self, found: Color, alpha: f32) -> Color {
        if found != self.drawn {
            self.base = found;
        }
        self.drawn = self.base.with_alpha(self.base.alpha() * alpha);
        self.drawn
    }
}

/// Draws the [`NameTag`]s for the first active camera with a `C`. Beside [`crate::SfScreensPlugin`].
pub struct NameTagsPlugin<C>(PhantomData<fn() -> C>);

impl<C> Default for NameTagsPlugin<C> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<C: Component> Plugin for NameTagsPlugin<C> {
    fn build(&self, app: &mut App) {
        app.init_resource::<NameTagSettings>().init_resource::<ScreenColors>();
        let _ = app.add_tunable(&LOOK_DEG).bind_resource(|s: &mut NameTagSettings, v| s.look_deg = v);
        let _ = app.add_tunable(&FAR_M).bind_resource(|s: &mut NameTagSettings, v| s.far_m = v);
        let _ = app.add_tunable(&HOLD_S).bind_resource(|s: &mut NameTagSettings, v| s.hold_s = v);
        let _ = app.add_tunable(&FADE_S).bind_resource(|s: &mut NameTagSettings, v| s.fade_s = v);
        let _ = app.add_tunable(&ABOVE_M).bind_resource(|s: &mut NameTagSettings, v| s.above_m = v);
        app.add_systems(
            PostUpdate,
            draw::<C>
                .run_if(any_with_component::<NameTag>.or_else(any_with_component::<NameTagNode>))
                .after(TransformSystems::Propagate)
                .after(CameraUpdateSystems)
                .before(UiSystems::Prepare),
        );
    }
}

/// The angle between the look and the nearest point of an upright body, in degrees.
fn off_look(eye: Vec3, look: Vec3, feet: Vec3, height: f32) -> f32 {
    let (from, up) = (feet - eye, Vec3::Y * height);
    let cos = |t: f32| (from + up * t).try_normalize().map_or(1.0, |to| to.dot(look));
    // Where along the body the angle has its extreme: d/dt of (look . p) / |p| is 0.
    let (along, rise) = (look.dot(from), look.dot(up));
    let (fall, length) = (up.dot(from), up.length_squared());
    let t = (along * fall - rise * from.length_squared()) / (rise * fall - along * length);
    let best = if t.is_finite() { cos(t.clamp(0.0, 1.0)) } else { -1.0 };
    best.max(cos(0.0)).max(cos(1.0)).clamp(-1.0, 1.0).acos().to_degrees()
}

type TagNodes = (Entity, &'static mut NameTagNode, &'static mut Node, &'static mut Text, &'static mut TextColor, &'static mut TextShadow, &'static UiTargetCamera);

#[allow(clippy::needless_pass_by_value)] // system parameters
fn draw<C: Component>(
    mut commands: Commands,
    (settings, time, colors, ui_scale): (Res<NameTagSettings>, Res<Time>, Res<ScreenColors>, Option<Res<UiScale>>),
    // cameras: all (the player's, by its component)
    cameras: Query<(Entity, &Camera, &GlobalTransform), With<C>>,
    tags: Query<(Entity, &NameTag, &GlobalTransform)>,
    mut nodes: Query<TagNodes>,
) {
    let camera = cameras.iter().find(|c| c.1.is_active);
    // Whether the name is wanted, and where it stands on the screen (`None`: behind the camera).
    let seen = |tag: &NameTag, body: &GlobalTransform| {
        let (_, camera, view) = camera?;
        let (eye, feet) = (view.translation(), body.translation());
        let wanted = eye.distance(feet) > settings.far_m || off_look(eye, view.forward().into(), feet, tag.height) < settings.look_deg;
        let at = camera.world_to_viewport(view, feet + Vec3::Y * (tag.height + settings.above_m)).ok()?;
        // `Val::Px` is scaled by it, the projected point is not.
        let at: Vec2 = (at - camera.logical_viewport_rect()?.min) / ui_scale.as_ref().map_or(1.0, |s| s.0);
        Some((wanted, at))
    };
    let mut has_node = Vec::new();
    for (entity, mut tag_node, mut node, mut text, mut color, mut shadow, on) in &mut nodes {
        let found = tags.get(tag_node.of).ok().and_then(|(_, tag, body)| Some((tag, seen(tag, body)?)));
        let Some((tag, (wanted, at))) = found.filter(|_| camera.is_some_and(|c| c.0 == on.0)) else {
            commands.entity(entity).despawn();
            continue;
        };
        let dt = time.delta_secs();
        tag_node.unwanted_s = if wanted { 0.0 } else { tag_node.unwanted_s + dt };
        let to = if tag_node.unwanted_s <= settings.hold_s { 1.0 } else { 0.0 };
        let step = if settings.fade_s > 0.0 { dt / settings.fade_s } else { 1.0 };
        let alpha = tag_node.alpha + (to - tag_node.alpha).clamp(-step, step);
        if alpha <= 0.0 && to <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        has_node.push(tag_node.of);
        tag_node.alpha = alpha;
        color.set_if_neq(TextColor(tag_node.text.faded(color.0, alpha)));
        let faded = tag_node.shadow.faded(shadow.color, alpha);
        if shadow.color != faded {
            shadow.color = faded;
        }
        if text.0 != tag.text {
            text.0.clone_from(&tag.text);
        }
        let (left, top) = (Val::Px(at.x), Val::Px(at.y));
        if node.left != left || node.top != top {
            node.left = left;
            node.top = top;
        }
    }
    let Some((camera, ..)) = camera else { return };
    for (of, tag, body) in &tags {
        let Some((true, at)) = seen(tag, body).filter(|_| !has_node.contains(&of)) else { continue };
        let (ink, dark) = (Ink::new(colors.text), Ink::new(Color::BLACK));
        commands.spawn((
            part("sf-name-tag"),
            NameTagNode { of, alpha: 0.0, unwanted_s: 0.0, text: ink, shadow: dark },
            UiStyleRoot,
            UiTargetCamera(camera),
            Text::new(tag.text.clone()),
            TextFont { font_size: FontSize::Px(colors.font_size), ..TextFont::default() },
            TextColor(ink.drawn),
            TextShadow { offset: Vec2::ONE, color: dark.drawn },
            Node { position_type: PositionType::Absolute, left: Val::Px(at.x), top: Val::Px(at.y), ..Node::default() },
            // The point over the head is the middle of its lower edge.
            UiTransform::from_translation(Val2::percent(-50.0, -100.0)),
            Pickable::IGNORE,
        ));
    }
}

#[cfg(test)]
#[path = "tests_name_tags.rs"]
mod tests;
