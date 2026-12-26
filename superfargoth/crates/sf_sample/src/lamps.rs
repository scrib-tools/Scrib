//! A lamp that is on glows in its object's colour and lights what is round it; one with a flame (`flames.rs`) burns instead of glowing.

use bevy::prelude::*;
use sf_interaction_bevy::Lights;
use sf_interaction_bevy::sf_interaction::Frame;
use sf_world::PlacementId;
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry};

use crate::{Feel, Flame};

/// Draws the lamps. Needs the mesh, material and image assets, without which the level is not drawn either; [`crate::ViewPlugin`] adds it.
pub struct LampPlugin;

impl Plugin for LampPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, draw_lights.run_if(resource_changed::<Lights>.or_else(resource_changed::<Feel>)));
    }
}

/// A level object that is a lamp if its kind says so: which one, where the level has it, and how far its middle is above that.
#[derive(Component)]
pub(crate) struct Shines {
    pub placement: PlacementId,
    pub object: Frame,
    pub lift: f32,
    /// What burns there while it is on.
    pub flame: Option<Flame>,
}

/// Its material is its own: the level's objects of one colour share one, and only this lamp is to glow.
#[derive(Component)]
struct OwnLook;

#[allow(clippy::too_many_arguments)] // system parameters
fn draw_lights(
    mut commands: Commands,
    lights: Res<Lights>,
    feel: Res<Feel>,
    registry: Res<WorldspaceRegistry>,
    active: Res<ActiveWorldspace>,
    drawn: Query<(Entity, &Shines, &MeshMaterial3d<StandardMaterial>, Has<OwnLook>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(entry) = active.0.as_ref().and_then(|ws| registry.get(ws)) else { return };
    for (entity, &Shines { placement, object, lift, ref flame }, material, own) in &drawn {
        let Some(light) = lights.get(placement) else { continue };
        let Some(mut look) = materials.get(&material.0).cloned() else { continue };
        let color = look.base_color;
        // Unlit: full colour whatever the hour's exposure.
        look.unlit = light.state.lit && flame.is_none();
        if !own {
            commands.entity(entity).insert((MeshMaterial3d(materials.add(look)), OwnLook));
        } else if let Some(mut shown) = materials.get_mut(&material.0) {
            *shown = look;
        }
        commands.entity(entity).despawn_children();
        if light.state.lit {
            let intensity = feel.lamp_lumens * light.light.intensity;
            let place = Transform::from_translation(object.rotation.inverse() * (light.at - object.translation) - Vec3::Y * lift);
            // It lights the level and, outside its root on the shared layer, the characters and the items.
            let lamp = (PointLight { color, intensity, range: light.light.radius_m, ..default() }, place, entry.layers().sky_light(), ChildOf(entity));
            let lamp = commands.spawn(lamp).id();
            if let Some(flame) = flame {
                commands.entity(lamp).insert(flame.burning());
            }
        }
    }
}
