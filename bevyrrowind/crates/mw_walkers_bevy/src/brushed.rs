//! The trunk's half of a touch in passing (superfargoth `docs/specs/brush.md`): who is [`Brushed`] gives way with the shoulder,
//! on the graph's `HitReact` springs. The feet are the engine's (`sf_physics_bevy::brush`); nobody is hurt, no crime is seen.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::debug;
use bevy_transform::components::GlobalTransform;
use sf_action_bevy::ActionBody;
use sf_anim_bevy::{Animator, Hit};
use sf_character_bevy::CharacterBody;
use sf_controller::brush::TRUNK_FULL_NS;
use sf_controller_bevy::Held;
use sf_physics_bevy::brush::Brushed;
use sf_tunables_bevy::Tunables;
use sf_world_bevy::WorldPosOf;

pub(crate) fn add(app: &mut App) {
    app.add_message::<Brushed>().add_systems(Update, give_way.run_if(on_message::<Brushed>));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn give_way(
    mut brushed: MessageReader<Brushed>,
    tunables: Option<Res<Tunables>>,
    characters: Query<&CharacterBody, (Without<Held>, Without<ActionBody>)>,
    mut bodies: Query<(&mut Animator, &GlobalTransform)>,
    pos_of: WorldPosOf,
) {
    let full = tunables.and_then(|t| t.id_of(&TRUNK_FULL_NS).ok().map(|id| t.read(id))).unwrap_or(TRUNK_FULL_NS.default_value());
    for b in brushed.read() {
        let Ok(body) = characters.get(b.entity) else { continue };
        let (Ok((mut animator, global)), Some(origin)) = (bodies.get_mut(body.body), pos_of.get(body.body)) else { continue };
        // Into the model frame, as `knockdown` does for a blow.
        let (scale, rotation, _) = global.to_scale_rotation_translation();
        let inverse = rotation.inverse();
        let point = inverse * origin.delta_f32(b.point) / scale.y.max(1e-6);
        let strength = (b.push.length() / full).min(1.0);
        animator.instance.hit(Hit { point, direction: inverse * b.push.normalize_or_zero(), strength, joint: None });
        debug!("brushed: {} by {} ({:.0} N·s)", b.entity, b.by, b.push.length());
    }
}
