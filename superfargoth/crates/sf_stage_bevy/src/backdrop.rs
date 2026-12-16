//! The place behind a stage, dimmed.

use std::collections::HashMap;

use bevy_asset::{AssetServer, Handle};
use bevy_color::{Alpha, Color, Mix};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_time::{Real, Time};
use bevy_ui::BackgroundColor;
use bevy_ui::prelude::ImageNode;
use sf_tunables_bevy::Tunables;

use crate::stage::StageView;
use crate::tunables::Rules;

/// On a full-screen UI node behind everything else of a screen: while the node of a [`StageView`] (`stage`) is there it
/// shows `color` (and `image`), as opaque as `stage.backdrop.dim` times `strength` says; without one it shows `rest`. The
/// change is one blend over `stage.fade_s`, never through clear: the place is never seen undimmed between the two. The
/// node stays when its page goes, so a slide of pages never uncovers the place.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(BackgroundColor, Level)]
pub struct StageBackdrop {
    /// The node that has the [`StageView`]; the blend is toward the stage while it exists with a view.
    pub stage: Option<Entity>,
    /// What lies over the place with a stage (its alpha is not used).
    pub color: Color,
    /// A factor on `stage.backdrop.dim` (1 = the slider's value); the opacity is at most 1.
    pub strength: f32,
    /// What the node shows without a stage.
    pub rest: Color,
    /// A picture over `color` with a stage.
    pub image: Option<String>,
}

/// How far the dim has come in, 0 to 1.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Level(f32);

#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn dim(
    mut commands: Commands,
    assets: Option<Res<AssetServer>>,
    mut loaded: Local<HashMap<String, Handle<Image>>>,
    time: Res<Time<Real>>,
    store: Option<Res<Tunables>>,
    stages: Query<(), With<StageView>>,
    mut backdrops: Query<(Entity, &StageBackdrop, &mut Level, &mut BackgroundColor, Option<&ImageNode>)>,
) {
    if backdrops.is_empty() {
        return;
    }
    let rules = Rules::new(store.as_deref().map(|s| &s.0));
    let step = if rules.fade_s > 0.0 { time.delta_secs() / rules.fade_s } else { 1.0 };
    for (entity, backdrop, mut level, mut background, picture) in &mut backdrops {
        let target = if backdrop.stage.is_some_and(|s| stages.contains(s)) { 1.0 } else { 0.0 };
        level.0 = if level.0 < target { (level.0 + step).min(1.0) } else { (level.0 - step).max(0.0) };
        let eased = level.0 * level.0 * (3.0 - 2.0 * level.0);
        let opacity = (rules.dim * backdrop.strength).clamp(0.0, 1.0);
        let color = BackgroundColor(backdrop.rest.mix(&backdrop.color.with_alpha(opacity), eased));
        if *background != color {
            *background = color;
        }
        // A picture comes in with the dim, over its colour.
        let handle = backdrop.image.as_ref().and_then(|path| {
            if !loaded.contains_key(path) {
                loaded.insert(path.clone(), assets.as_ref()?.load(path.clone()));
            }
            loaded.get(path).cloned()
        });
        match (handle, picture) {
            (Some(handle), picture) => {
                let tint = Color::WHITE.with_alpha(opacity * eased);
                if picture.is_none_or(|node| node.image != handle || node.color != tint) {
                    commands.entity(entity).insert(ImageNode::new(handle).with_color(tint));
                }
            }
            (None, Some(_)) => {
                commands.entity(entity).remove::<ImageNode>();
            }
            (None, None) => {}
        }
    }
}
