//! Words over somebody's head (call-outs.md, slice 3): [`WordsOverHead`] on any body with a `GlobalTransform` keeps one text node
//! above it on the screen, for as long as the component is there. It has no clock: who sets the component takes it away.
//!
//! - **Where**: `above_m` over the body's root, projected through the first active camera that carries the marker `C`
//!   ([`WordsOverHeadPlugin`]); centred over that point, constant pixel size, under every screen and the HUD. Behind the camera: hidden.
//!   `Val::Px` is scaled by `UiScale`, the projected point is not: it is divided by it.
//! - **When**: `PostUpdate` after transform propagation and the camera update, before the UI layout, so the words do not lag a frame.
//! - **Look**: the theme's, `#sf-words-over-head` ([`NODE`]). A line is never broken: near the edge of the screen it is cut off.

use std::marker::PhantomData;

use bevy_app::{App, Plugin, PostUpdate, Update};
use bevy_camera::visibility::Visibility;
use bevy_camera::{Camera, CameraUpdateSystems};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_picking::Pickable;
use bevy_text::{Justify, LineBreak, TextLayout};
use bevy_transform::TransformSystems;
use bevy_transform::components::GlobalTransform;
use bevy_ui::widget::Text;
use bevy_ui::{GlobalZIndex, Node, PositionType, UiScale, UiSystems, UiTargetCamera, UiTransform, Val, Val2};

use crate::UiStyleRoot;

/// The name of the text node, for a theme sheet.
pub const NODE: &str = "sf-words-over-head";

/// On a body: what is written over it.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct WordsOverHead {
    pub text: String,
    /// Metres over the body's root.
    pub above_m: f32,
}

/// The node of one body's words.
#[derive(Component, Clone, Copy, Debug)]
pub struct WordsNode(pub Entity);

/// Draws [`WordsOverHead`] through the camera marked `C`. Needs Bevy's UI.
pub struct WordsOverHeadPlugin<C>(PhantomData<fn() -> C>);

impl<C> Default for WordsOverHeadPlugin<C> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<C: Component> Plugin for WordsOverHeadPlugin<C> {
    fn build(&self, app: &mut App) {
        let any = any_with_component::<WordsOverHead>.or_else(any_with_component::<WordsNode>);
        app.add_systems(Update, make.run_if(any_with_component::<WordsOverHead>));
        app.add_systems(PostUpdate, place::<C>.run_if(any).after(TransformSystems::Propagate).after(CameraUpdateSystems).before(UiSystems::Prepare));
    }
}

type Nodes<'w, 's> = Query<'w, 's, (Entity, &'static WordsNode, &'static mut Text, &'static mut Node, &'static mut Visibility, Option<&'static UiTargetCamera>)>;

#[allow(clippy::needless_pass_by_value)] // system parameters
fn place<C: Component>(
    mut commands: Commands,
    bodies: Query<(&WordsOverHead, &GlobalTransform)>,
    cameras: Query<(Entity, &Camera, &GlobalTransform), With<C>>,
    mut nodes: Nodes,
    ui_scale: Option<Res<UiScale>>,
) {
    let ui_scale = ui_scale.map_or(1.0, |s| s.0);
    let camera = cameras.iter().find(|c| c.1.is_active);
    for (entity, of, mut text, mut node, mut visibility, on) in &mut nodes {
        let Ok((words, at)) = bodies.get(of.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        if text.0 != words.text {
            text.0.clone_from(&words.text);
        }
        let point = at.translation() + Vec3::Y * words.above_m;
        let seen = camera.and_then(|(camera, lens, view)| {
            let corner = lens.logical_viewport_rect()?.min;
            Some((camera, (lens.world_to_viewport(view, point).ok()? - corner) / ui_scale))
        });
        let Some((camera, at)) = seen else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let (left, top) = (Val::Px(at.x), Val::Px(at.y));
        if node.left != left || node.top != top {
            (node.left, node.top) = (left, top);
        }
        visibility.set_if_neq(Visibility::Inherited);
        if on.map(|t| t.0) != Some(camera) {
            commands.entity(entity).insert(UiTargetCamera(camera));
        }
    }
}

/// In `Update`, as a screen's nodes are made: the sheet must have reached a node before its first layout.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn make(mut commands: Commands, bodies: Query<(Entity, &WordsOverHead), With<GlobalTransform>>, nodes: Query<&WordsNode>) {
    for (body, words) in bodies.iter().filter(|(e, _)| nodes.iter().all(|n| n.0 != *e)) {
        commands.spawn((
            WordsNode(body),
            Name::new(NODE),
            UiStyleRoot,
            Text::new(&words.text),
            TextLayout::new(Justify::Center, LineBreak::NoWrap),
            Node { position_type: PositionType::Absolute, ..Node::default() },
            // Centred, its lower edge at the point.
            UiTransform::from_translation(Val2::percent(-50.0, -100.0)),
            GlobalZIndex(-1),
            Pickable::IGNORE,
            Visibility::Hidden,
        ));
    }
}
