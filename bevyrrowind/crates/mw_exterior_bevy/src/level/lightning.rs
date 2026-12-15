//! The lightning panel (`levels/lightning.kit.ron`, `scene lightning`): its buttons call a strike in front of the camera.
//! Every press is another strike: its seed is the press count, mixed.

use bevy::math::DVec2;
use bevy::prelude::*;
use sf_atmos_bevy::{CloudCamera, CloudsOrigin};
use sf_scenekit_bevy::KitAppExt;
use sf_weather_bevy::CallLightning;

/// The kit's name.
pub const KIT: &str = "lightning";

/// (action, meters ahead of the camera).
pub(crate) const STRIKES: [(&str, f64); 2] = [("lightning-near", 500.0), ("lightning-far", 2_500.0)];

#[derive(Resource, Default)]
struct Presses(u64);

/// The seed of press `n` (`SplitMix64`'s increment: neighbouring presses share nothing).
fn seed(n: u64) -> u64 {
    n.wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// Registers the panel's buttons.
pub fn add(app: &mut App) {
    app.init_resource::<Presses>();
    for (action, ahead) in STRIKES {
        app.kit_action(action, move |world, _| {
            let mut cameras = world.query_filtered::<&GlobalTransform, With<CloudCamera>>();
            let Some(camera) = cameras.iter(world).next().copied() else { return "no camera outdoors".to_owned() };
            let origin = world.get_resource::<CloudsOrigin>().map_or(DVec2::ZERO, |o| DVec2::new(o.0.x, o.0.z));
            let (eye, forward) = (camera.translation().as_dvec3(), camera.forward().as_dvec3());
            let ahead_of = DVec2::new(forward.x, forward.z).normalize_or(DVec2::NEG_Y) * ahead;
            let at = origin + DVec2::new(eye.x, eye.z) + ahead_of;
            let mut presses = world.resource_mut::<Presses>();
            presses.0 += 1;
            let n = presses.0;
            world.write_message(CallLightning { at, altitude: None, seed: seed(n) });
            format!("Strike {n}, about {ahead:.0} m away")
        });
    }
}
