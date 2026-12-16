//! The Wear view's camera (superfargoth `inventory.md` "Two views"): while the view shows, the player's camera glides to the
//! part of the body its focused slot dresses. The shots are `inv.framing` rows; a row that names a bone is measured from where
//! that bone is on the player's body now. Everything here runs while the inventory pauses the world (the glide is in real time).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::Vec3;
use bevy_transform::components::GlobalTransform;
use mw_game_core::player::PlayerAvatar;
use sf_anim_bevy::{Animator, SkeletonBinding};
use sf_camera_bevy::PlayerCamera;
use sf_character_bevy::CharacterBody;
use sf_ui_screens::{InventoryLayout, InventoryScreen, ScreenSystems};

use crate::inventory_ui::{CarryRecords, InventoryCameraSettings, framing_request};

/// The camera follows the Wear view of an open inventory, on the frame the view or the slot changes.
pub fn add(app: &mut App) {
    app.add_systems(Update, frame_player_camera.after(ScreenSystems::Sync));
}

/// Where the bones of the player's body are, for the framings that name one.
#[derive(SystemParam)]
pub struct BodyBones<'w, 's> {
    avatars: Query<'w, 's, (&'static GlobalTransform, &'static CharacterBody), With<PlayerAvatar>>,
    rigs: Query<'w, 's, (&'static Animator, &'static SkeletonBinding)>,
    places: Query<'w, 's, &'static GlobalTransform>,
}

impl BodyBones<'_, '_> {
    /// The bone's place in body space (`sf_camera::framing::to_world`'s axes: x to the body's right, y up, z ahead), metres
    /// from the body's root. `None` before the body is dressed, or without that bone.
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

/// While the Wear view shows, the camera frames the player's body for the focused slot; otherwise it goes back to the player's
/// own view.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn frame_player_camera(
    mut screens: Query<&mut InventoryScreen>,
    mut cameras: Query<&mut PlayerCamera>,
    bones: BodyBones,
    records: CarryRecords,
    settings: Res<InventoryCameraSettings>,
) {
    let wear = screens.iter_mut().find(|s| s.layout == InventoryLayout::Wear);
    let request = wear.as_ref().and_then(|s| framing_request(records.db(), &settings, s.wear_slot(), |name| bones.find(name)));
    for mut camera in &mut cameras {
        match &request {
            Some(request) => camera.begin_framing(request.clone()),
            None if camera.is_framing() => camera.end_framing(),
            None => {}
        }
    }
    if let Some(mut screen) = wear {
        let hidden = cameras.iter().all(PlayerCamera::framing_blocked);
        if screen.wear.body_hidden != hidden {
            screen.wear.body_hidden = hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use bevy_time::{Time, TimePlugin, TimeUpdateStrategy, Virtual};
    use bevy_transform::components::Transform;
    use sf_action_bevy::ActionBody;
    use sf_camera::ViewChoice;
    use sf_camera_bevy::SfCameraPlugin;
    use sf_controller::{GroundHit, GroundProbe, Locomotion, MoverParams, ProbeQuery};
    use sf_coords::WorldPos;
    use sf_records::{RecordDb, RecordId};

    use super::*;
    use crate::inventory::ItemRecords;

    /// Open ground: nothing in the camera's way.
    #[derive(Resource)]
    struct Open;

    impl GroundProbe for Open {
        fn probe(&self, _queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
            out.fill(None);
        }
    }

    /// Over the shipped rows, with the world paused as the inventory pauses it: the Wear view starts the framing and it
    /// arrives, another slot keeps it, the Carry view or a closed screen ends it, and the player's own view (first person) is back.
    #[test]
    fn the_wear_view_frames_the_body_while_the_world_is_paused() {
        let mut db = RecordDb::new();
        crate::inventory_ui::tests::shipped_rows(&mut db);
        let data = crate::inventory_ui::inventory_data(&db);
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), TimePlugin, SfCameraPlugin::<Open>::default()))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
            .insert_resource(Open)
            .insert_resource(ItemRecords(Arc::new(db)))
            .init_resource::<InventoryCameraSettings>();
        add(&mut app);
        let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN);
        let player = app.world_mut().spawn((body, Transform::default())).id();
        let mut camera = PlayerCamera::new(player);
        camera.set_view(ViewChoice::FirstPerson);
        let camera = app.world_mut().spawn((camera, Transform::default())).id();
        let frames = |app: &mut App, n: usize| (0..n).for_each(|_| app.update());
        frames(&mut app, 3);
        let eye = |app: &App| app.world().get::<Transform>(camera).unwrap().translation;
        let own = eye(&app);
        app.world_mut().resource_mut::<Time<Virtual>>().pause();

        let open = |app: &mut App| {
            let view = sf_ui_inventory::InventoryView::new(sf_rpg::Holder::Player(sf_rpg::PlayerId::HOST), data.tabs.clone(), 1.0, 1.0);
            let screen = InventoryScreen::new(view).with_layout(InventoryLayout::Carry).with_data(data.clone(), 0);
            let id = app.world_mut().spawn(screen).id();
            app.world_mut().get_mut::<InventoryScreen>(id).unwrap().switch_view();
            id
        };
        let state = |app: &App| { let c = app.world().get::<PlayerCamera>(camera).unwrap(); (c.is_framing(), c.framing_weight(), c.view()) };
        let home = |app: &mut App, how: &str| {
            app.update();
            frames(app, 90);
            assert_eq!(state(app), (false, 0.0, ViewChoice::FirstPerson), "{how}");
            assert!((eye(app) - own).length() < 1e-2, "{how}: the player's own eyes");
        };

        frames(&mut app, 2);
        assert!(!state(&app).0, "no inventory, no framing");
        let screen = open(&mut app);
        app.update();
        let (framing, weight, view_now) = state(&app);
        assert!(framing && weight > 0.0 && weight < 1.0 && view_now == ViewChoice::ThirdPerson, "it leaves at once: {weight}");
        frames(&mut app, 90);
        assert!((state(&app).1 - 1.0).abs() < 1e-3, "it arrives while the world rests: {:?}", state(&app));
        assert!(eye(&app).z > 1.0, "in front of the body: {}", eye(&app));
        app.world_mut().get_mut::<InventoryScreen>(screen).unwrap().focus_wear_slot(&RecordId::new("boots"));
        frames(&mut app, 2);
        assert!((state(&app).1 - 1.0).abs() < 1e-3, "another slot starts no new blend");
        app.world_mut().get_mut::<InventoryScreen>(screen).unwrap().switch_view();
        home(&mut app, "to the Carry view");
        app.world_mut().despawn(screen);
        let screen = open(&mut app);
        frames(&mut app, 90);
        app.world_mut().despawn(screen);
        home(&mut app, "closed");
        assert!(app.world().resource::<Time<Virtual>>().is_paused());
    }
}
