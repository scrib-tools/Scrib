//! Pictures of items where the inventory shows an item: each [`ItemPicture`] node gets a picture of the item's model,
//! drawn at the node's size on the screen, or the content's own icon when the rules take it ([`PictureRules`]).
//!
//! A node shows its icon until its picture is there. Only what is on the screen is asked for, the focused item first;
//! what has left the screen is forgotten unless it is being drawn. The host fills [`ItemPictureRules`] from its records
//! and [`ModelStamp`] from its files.

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::{AssetPath, Assets};
use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::{UVec2, Vec2};
use bevy_platform::collections::HashSet;
use bevy_ui::widget::ImageNode;
use bevy_ui::{CalculatedClip, ComputedNode, UiGlobalTransform, UiSystems};
use sf_picture_bevy::{Lamp, LightSet, Model, Picture, PictureState, PictureView, Pictures};
use sf_tunables_bevy::Tunables;
use sf_ui_inventory::{LampDef, LightSetDef, PictureChoice, PictureRules};
use sf_ui_screens::{ItemPicture, PictureRank};

/// The rules in force. The host replaces them when its records change; the pictures on the screen follow.
#[derive(Resource, Default)]
pub struct ItemPictureRules(pub PictureRules);

/// What changes the look of models beside their own files: a fingerprint of the textures they can use
/// ([`Picture::stamp`]). `None`: not known yet, and nothing is drawn until it is.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModelStamp(pub Option<u64>);

/// Shows the pictures. Needs [`sf_picture_bevy::PicturePlugin`].
pub struct ItemPicturesPlugin;

impl Plugin for ItemPicturesPlugin {
    fn build(&self, app: &mut App) {
        // After the layout: the node's size is this frame's, so a picture in memory is there the frame its item is.
        app.init_resource::<ItemPictureRules>()
            .init_resource::<ModelStamp>()
            .add_systems(PostUpdate, show.after(UiSystems::PostLayout));
    }
}

/// What the rules chose for a node's item.
struct Chosen {
    choice: PictureChoice,
    model: Option<AssetPath<'static>>,
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn show(
    pictures: Option<ResMut<Pictures>>,
    rules: Res<ItemPictureRules>,
    stamp: Res<ModelStamp>,
    tunables: Option<Res<Tunables>>,
    images: Res<Assets<Image>>,
    mut nodes: Query<(Entity, Ref<ItemPicture>, &ComputedNode, &UiGlobalTransform, Option<&CalculatedClip>, &mut ImageNode)>,
    mut chosen: Local<EntityHashMap<Chosen>>,
    mut asked: Local<HashSet<Picture>>,
) {
    let (Some(mut pictures), Some(stamp)) = (pictures, stamp.0) else { return };
    if nodes.is_empty() && asked.is_empty() {
        return;
    }
    if rules.is_changed() {
        chosen.clear();
    }
    let mut now = HashSet::default();
    for (entity, shown, node, at, clip, mut image) in &mut nodes {
        let Some(item) = &shown.item else {
            chosen.remove(&entity);
            continue;
        };
        if shown.is_changed() {
            chosen.remove(&entity);
        }
        let size = whole_pixels(node.unrounded_size());
        if size.min_element() == 0 {
            continue; // not on the screen
        }
        let chosen = chosen.entry(entity).or_insert_with(|| Chosen {
            choice: rules.0.choose(item),
            model: item.model.as_ref().map(|m| AssetPath::parse(m).into_owned()),
        });
        let icon = shown.icon.as_ref();
        let sharp = icon.and_then(|i| images.get(i)).is_some_and(|i| chosen.choice.takes_icon(i.size().min_element()));
        let wanted = match &chosen.model {
            Some(model) if !sharp => {
                let picture = picture(model.clone(), &chosen.choice, tunables.as_deref(), stamp, size);
                let state = pictures.ask(&picture, priority(shown.rank, clip.is_none_or(|c| c.contains_point(at.translation))));
                now.insert(picture);
                match state {
                    PictureState::Ready(picture) => Some(picture),
                    PictureState::Waiting => continue,
                    PictureState::Failed => icon.cloned(),
                }
            }
            _ => icon.cloned(),
        };
        if let Some(wanted) = wanted
            && image.image != wanted
        {
            image.image = wanted;
        }
    }
    chosen.retain(|entity, _| nodes.contains(*entity));
    if asked.iter().any(|p| !now.contains(p)) {
        // Only what was asked for here: other callers' pictures are theirs.
        pictures.keep_waiting(|p| now.contains(p) || !asked.contains(p));
    }
    *asked = now;
}

/// A node's size in whole pixels. From its size before rounding: a node's own rounding depends on where it stands, and a
/// cell in another column must ask for the same picture.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a size on a screen
fn whole_pixels(size: Vec2) -> UVec2 {
    size.round().max(Vec2::ZERO).as_uvec2()
}

/// The focused item, then what is in view, then the rows just outside.
fn priority(rank: PictureRank, in_view: bool) -> i32 {
    if in_view { 1 + rank as i32 } else { 0 }
}

/// The picture of `model` the rules chose.
#[must_use]
pub fn picture(model: AssetPath<'static>, choice: &PictureChoice, tunables: Option<&Tunables>, stamp: u64, size: UVec2) -> Picture {
    let view = PictureView {
        yaw_deg: choice.yaw,
        pitch_deg: choice.pitch,
        roll_deg: choice.roll,
        margin: choice.margin,
        lights: choice.lights.map(|l| light_set(&l, tunables)),
    };
    Picture { model: Model::Path(model), stamp, view, size }
}

/// The lights of an `inv.light_set` row over the studio's own.
#[must_use]
pub fn light_set(def: &LightSetDef, tunables: Option<&Tunables>) -> LightSet {
    let own = LightSet::from_tunables(tunables.map_or(&sf_tunables::Tunables::default(), |t| &t.0));
    let lamp = |def: &LampDef, own: Lamp| Lamp {
        yaw_deg: def.yaw.unwrap_or(own.yaw_deg),
        pitch_deg: def.pitch.unwrap_or(own.pitch_deg),
        lux: def.lux.unwrap_or(own.lux),
    };
    LightSet {
        key: lamp(&def.key, own.key),
        fill: lamp(&def.fill, own.fill),
        rim: lamp(&def.rim, own.rim),
        ambient_nits: def.ambient_nits.unwrap_or(own.ambient_nits),
        ev100: def.ev100.unwrap_or(own.ev100),
    }
}

#[cfg(test)]
mod tests;
