//! The Wear view's stage (superfargoth `inventory.md` "Two views"): while the view shows, the player's body is drawn a second
//! time on a stage of its own (`sf_stage_bevy`), over the dimmed place, by a camera that glides to the part of the body its
//! focused slot dresses. The game's camera does not move. The shots are `inv.framing` rows; a row that names a bone is
//! measured from where that bone is on the player's body now. Everything here runs while the inventory pauses the world (the
//! glide is in real time).

use bevy_app::prelude::*;
use bevy_color::{Color, LinearRgba};
use bevy_ui::BackgroundColor;
use sf_records::RecordId;
use sf_ui_inventory::BackdropDef;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::{Vec2, Vec3};
use bevy_transform::components::GlobalTransform;
use mw_game_core::player::PlayerAvatar;
use sf_anim_bevy::{Animator, SkeletonBinding};
use sf_character_bevy::{CharacterBody, StageDouble};
use sf_item_pictures_bevy::{ItemPictureRules, light_set};
use sf_stage_bevy::{StageBackdrop, StageShot, StageView};
use sf_tunables_bevy::Tunables;
use sf_ui_screens::{InventoryLayout, InventoryScreen, STAGE_SHARE, ScreenSystems, ViewSlide, WearStage};

use crate::inventory_ui::{CarryRecords, InventoryCameraSettings, framing_shot};

/// The `inv.light_set` of the body on the stage.
pub(crate) const LIGHTS: &str = "stage";

/// The stage follows the Wear view of an open inventory, on the frame the view or the slot changes.
pub fn add(app: &mut App) {
    app.init_resource::<BackdropChoice>().add_message::<sf_ui_screens::BodyAsk>().add_systems(Update, (stage_the_body.after(ScreenSystems::Sync), body::answer.before(ScreenSystems::Sync)));
    crate::stage_idle::add(app);
}

/// Which `inv.backdrop` row stands behind the body on the Wear view: `None`, the first row by `order`; an id no row has falls
/// back to that too. Changing it applies at once, also while the view is open.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct BackdropChoice(pub Option<RecordId>);

/// The row that shows: the chosen one, else the first.
#[must_use]
pub fn backdrop_row(db: &sf_records::RecordDb, choice: &BackdropChoice) -> BackdropDef {
    let rows = sf_ui_inventory::backdrops(db);
    choice
        .0
        .as_ref()
        .and_then(|id| rows.iter().find(|(r, _)| r == id))
        .or_else(|| rows.first())
        .map(|(_, row)| row.clone())
        .unwrap_or_default()
}

/// The rows a choice list offers (the live records after a saved file in a dev build): id and name.
#[must_use]
pub fn backdrop_list(world: &World) -> Vec<(RecordId, String)> {
    let db = world.get_resource::<mw_boot_bevy::hot_reload::LiveRecords>().map(|l| l.0.clone()).or_else(|| world.get_resource::<crate::inventory::ItemRecords>().map(|r| r.0.clone()));
    db.map(|db| sf_ui_inventory::backdrops(&db).into_iter().map(|(id, row)| { let name = if row.label.is_empty() { id.as_str().to_owned() } else { row.label }; (id, name) }).collect()).unwrap_or_default()
}

pub(crate) fn srgb(c: [f32; 3]) -> Color {
    Color::srgb(c[0], c[1], c[2])
}

/// Where the bones of the player's body on the stage are, for the framings that name one.
#[derive(SystemParam)]
pub struct BodyBones<'w, 's> {
    avatars: Query<'w, 's, Entity, (With<PlayerAvatar>, With<CharacterBody>)>,
    bodies: Query<'w, 's, (&'static GlobalTransform, &'static CharacterBody, Option<&'static StageDouble>)>,
    rigs: Query<'w, 's, (&'static Animator, &'static SkeletonBinding)>,
    places: Query<'w, 's, &'static GlobalTransform>,
}

impl BodyBones<'_, '_> {
    /// The bone's place in body space (x to the body's right, y up, z ahead), metres from the body's root. `None` before the
    /// body is dressed, or without that bone.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<Vec3> {
        self.find_on(self.avatars.iter().next()?, name)
    }

    /// [`Self::find`] on another character.
    #[must_use]
    pub fn find_on(&self, character: Entity, name: &str) -> Option<Vec3> {
        let (root, dressed, double) = self.bodies.get(character).ok()?;
        // What the stage shows: the double, when there is one.
        let body = double.and_then(StageDouble::body).filter(|&b| self.rigs.contains(b)).unwrap_or(dressed.body);
        let (animator, binding) = self.rigs.get(body).ok()?;
        let bone = self.places.get(binding.find(&animator.asset.skeleton, name)?).ok()?;
        let at = root.affine().inverse().transform_point3(bone.translation());
        // The engine's axes turn the body's right to -x.
        Some(Vec3::new(-at.x, at.y, at.z))
    }
}

/// Whether `now` is `last` again, its bone moved by no more than `slack` metres: the camera stays where it is.
pub(crate) fn settles(last: &StageShot, now: &StageShot, slack: f32) -> bool {
    const SAME: f32 = 1e-3; // tunables: const (equal offsets, up to rounding)
    let same_row = (last.aim - last.eye).distance(now.aim - now.eye) < SAME && (last.fov_deg - now.fov_deg).abs() < SAME;
    same_row && last.eye.distance(now.eye) <= slack
}

/// While the Wear view shows, the player's body stands on a stage for the focused slot; otherwise the stage is taken away.
/// While a new body is being built a bone can be missing: the last shot stays, the next row is not tried.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn stage_the_body(
    mut commands: Commands,
    screens: Query<(&InventoryScreen, &WearStage, Option<&ViewSlide>)>,
    avatars: Query<Entity, (With<PlayerAvatar>, With<CharacterBody>)>,
    views: Query<&StageView>,
    backdrops: Query<&StageBackdrop>,
    plates: Query<&BackgroundColor>,
    choice: Res<BackdropChoice>,
    bones: BodyBones,
    records: CarryRecords,
    settings: Res<InventoryCameraSettings>,
    rules: Option<Res<ItemPictureRules>>,
    tunables: Option<Res<Tunables>>,
    mut last: Local<Option<StageShot>>,
) {
    for (screen, nodes, slide) in &screens {
        if screen.layout != InventoryLayout::Wear {
            // The page slides out with its stage: the body stays on it until the page is gone. Only a screen without pages to
            // slide takes it away at once.
            if views.contains(nodes.stage) && slide.is_none() {
                commands.entity(nodes.stage).try_remove::<StageView>();
            }
            continue;
        }
        // The screen's own dim: it stays when the pages slide, and shows the chosen row while the stage is there.
        let row = backdrop_row(records.db(), &choice);
        let rest = backdrops.get(nodes.dim).map(|b| b.rest).or_else(|_| plates.get(nodes.dim).map(|p| p.0)).unwrap_or(Color::NONE);
        let backdrop = StageBackdrop { stage: Some(nodes.stage), color: srgb(row.colour), strength: row.dim, rest, image: row.image.clone() };
        if backdrops.get(nodes.dim).ok() != Some(&backdrop) {
            commands.entity(nodes.dim).try_insert(backdrop);
        }
        let Some(subject) = avatars.iter().next() else { continue };
        let Some(shot) = framing_shot(records.db(), screen.wear_aimed().then(|| screen.wear_slot()).flatten(), |name| bones.find(name)).or(*last) else { continue };
        let shot = last.filter(|l| settles(l, &shot, settings.shot_slack_m)).unwrap_or(shot);
        *last = Some(shot);
        let lights = rules.as_ref().and_then(|r| r.0.light_set(LIGHTS)).unwrap_or_default();
        let view = StageView {
            subject,
            shot,
            blend_s: settings.blend_s,
            lights: light_set(&lights, tunables.as_deref()),
            glow: LinearRgba::from(srgb(row.glow_colour)),
            glow_scale: Vec2::new(row.glow_strength * if screen.body_takes() { settings.takes_glow } else { 1.0 }, row.glow_reach),
            frame: Vec2::new(1.0 / STAGE_SHARE, 1.0),
        };
        if views.get(nodes.stage).ok() != Some(&view) {
            commands.entity(nodes.stage).try_insert(view);
        }
    }
}

mod body;
#[cfg(test)]
mod body_tests;
#[cfg(test)]
mod gpu_tests;
#[cfg(test)]
mod held_tests;
#[cfg(test)]
pub(crate) mod headless_tests;
