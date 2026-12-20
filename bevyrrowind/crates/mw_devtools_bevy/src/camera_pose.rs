//! Moving the free camera to a pose: shared by the BRP `set` camera (`remote.rs`) and a test scene's "Go to camera" row.

use bevy_camera_controller::free_camera::{FreeCamera, FreeCameraState};
use bevy_ecs::prelude::*;
use bevy_math::prelude::*;
use bevy_transform::prelude::*;
use sf_coords::WorldPos;
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::to_grid;

pub type CameraQuery<'w, 's> =
    Query<'w, 's, (&'static mut Transform, &'static GlobalTransform, Option<&'static mut CellCoord>, &'static mut FreeCameraState), With<FreeCamera>>;

/// Puts the free camera at `eye` looking at `target` (world meters), its controller's yaw and pitch with it; false when the
/// run has no free camera. The BRP `set` camera and a test scene's camera row share it.
pub fn place_camera(camera: &mut CameraQuery, eye: bevy_math::DVec3, target: bevy_math::DVec3) -> bool {
    let Ok((mut transform, _, cell, mut free)) = camera.single_mut() else { return false };
    let look = Transform::default().looking_to((target - eye).as_vec3(), Vec3::Y).rotation;
    match cell {
        Some(mut cell) => {
            let (c, t) = to_grid(WorldPos::from_f64(eye));
            *cell = c;
            transform.translation = t.translation;
        }
        None => transform.translation = eye.as_vec3(),
    }
    transform.rotation = look;
    // The controller keeps its own yaw and pitch; without this the next mouse move snaps back.
    let (yaw, pitch, _) = look.to_euler(EulerRot::YXZ);
    free.yaw = yaw;
    free.pitch = pitch;
    true
}

/// [`place_camera`] from a `&mut World` (a panel action).
pub fn place_camera_in(world: &mut World, eye: bevy_math::DVec3, target: bevy_math::DVec3) -> bool {
    let mut state = bevy_ecs::system::SystemState::<CameraQuery>::new(world);
    let Ok(mut camera) = state.get_mut(world) else { return false };
    place_camera(&mut camera, eye, target)
}
