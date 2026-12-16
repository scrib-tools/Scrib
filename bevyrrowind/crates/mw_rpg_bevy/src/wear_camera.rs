//! The Wear view's stage (superfargoth `inventory.md` "Two views"): while the view shows, the player's body is drawn a second
//! time on a stage of its own (`sf_stage_bevy`), over the dimmed place, by a camera that glides to the part of the body its
//! focused slot dresses. The game's camera does not move. The shots are `inv.framing` rows; a row that names a bone is
//! measured from where that bone is on the player's body now. Everything here runs while the inventory pauses the world (the
//! glide is in real time).

use bevy_app::prelude::*;
use bevy_color::{Color, LinearRgba};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::{Vec2, Vec3};
use bevy_transform::components::GlobalTransform;
use mw_game_core::player::PlayerAvatar;
use sf_anim_bevy::{Animator, SkeletonBinding};
use sf_character_bevy::CharacterBody;
use sf_item_pictures_bevy::{ItemPictureRules, light_set};
use sf_stage_bevy::{StageBackdrop, StageShot, StageView};
use sf_tunables_bevy::Tunables;
use sf_ui_screens::{InventoryLayout, InventoryScreen, STAGE_SHARE, ScreenSystems, ViewSlide, WearStage};

use crate::inventory_ui::{CarryRecords, InventoryCameraSettings, framing_shot};

/// The `inv.light_set` of the body on the stage.
const LIGHTS: &str = "stage";

/// The stage follows the Wear view of an open inventory, on the frame the view or the slot changes.
pub fn add(app: &mut App) {
    app.add_systems(Update, stage_the_body.after(ScreenSystems::Sync));
}

/// Where the bones of the player's body are, for the framings that name one.
#[derive(SystemParam)]
pub struct BodyBones<'w, 's> {
    avatars: Query<'w, 's, (&'static GlobalTransform, &'static CharacterBody), With<PlayerAvatar>>,
    rigs: Query<'w, 's, (&'static Animator, &'static SkeletonBinding)>,
    places: Query<'w, 's, &'static GlobalTransform>,
}

impl BodyBones<'_, '_> {
    /// The bone's place in body space (x to the body's right, y up, z ahead), metres from the body's root. `None` before the
    /// body is dressed, or without that bone.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<Vec3> {
        let (root, dressed) = self.avatars.iter().next()?;
        let (animator, binding) = self.rigs.get(dressed.body).ok()?;
        let bone = self.places.get(binding.find(&animator.asset.skeleton, name)?).ok()?;
        let at = root.affine().inverse().transform_point3(bone.translation());
        // The engine's axes turn the body's right to -x.
        Some(Vec3::new(-at.x, at.y, at.z))
    }
}

/// While the Wear view shows, the player's body stands on a stage for the focused slot; otherwise the stage is taken away.
/// While a new body is being built a bone can be missing: the last shot stays, the next row is not tried.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn stage_the_body(
    mut commands: Commands,
    screens: Query<(&InventoryScreen, &WearStage, Option<&ViewSlide>)>,
    avatars: Query<Entity, (With<PlayerAvatar>, With<CharacterBody>)>,
    views: Query<&StageView>,
    backdrops: Query<(), With<StageBackdrop>>,
    bones: BodyBones,
    records: CarryRecords,
    settings: Res<InventoryCameraSettings>,
    rules: Option<Res<ItemPictureRules>>,
    tunables: Option<Res<Tunables>>,
    mut last: Local<Option<StageShot>>,
) {
    for (screen, nodes, slide) in &screens {
        if screen.layout != InventoryLayout::Wear {
            // The page slides out with its stage: the body stays on it until it is gone.
            if views.contains(nodes.stage) && !slide.is_some_and(ViewSlide::keeps_stage) {
                commands.entity(nodes.stage).try_remove::<StageView>();
            }
            continue;
        }
        if !backdrops.contains(nodes.dim) {
            commands.entity(nodes.dim).try_insert(StageBackdrop { stage: nodes.stage, color: Color::BLACK });
        }
        let Some(subject) = avatars.iter().next() else { continue };
        let Some(shot) = framing_shot(records.db(), screen.wear_aimed().then(|| screen.wear_slot()).flatten(), |name| bones.find(name)).or(*last) else { continue };
        *last = Some(shot);
        let lights = rules.as_ref().and_then(|r| r.0.light_set(LIGHTS)).unwrap_or_default();
        let view = StageView {
            subject,
            shot,
            blend_s: settings.blend_s,
            lights: light_set(&lights, tunables.as_deref()),
            glow: LinearRgba::WHITE,
            frame: Vec2::new(1.0 / STAGE_SHARE, 1.0),
        };
        if views.get(nodes.stage).ok() != Some(&view) {
            commands.entity(nodes.stage).try_insert(view);
        }
    }
}

#[cfg(test)]
mod gpu_tests;
#[cfg(test)]
mod headless_tests;
