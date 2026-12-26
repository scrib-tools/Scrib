//! The trunk's half of a touch in passing (superfargoth `docs/specs/brush.md`): who is [`Brushed`] gives way with the shoulder,
//! on the graph's `HitReact` springs. The feet are the engine's (`sf_physics_bevy::brush`); nobody is hurt, no crime is seen.
//! Whom the player runs into says an angry word, and that is all it costs (owner 2026-12-25): the voice for being hit.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::debug;
use bevy_transform::components::GlobalTransform;
use mw_game_core::player::PlayerBody;
use sf_action_bevy::ActionBody;
use sf_ai_bevy::AiActor;
use sf_ai_bevy::barks::{BarkCue, BarkUrgency, DialogueTick, HIT, cue};
use sf_anim_bevy::{Animator, Hit};
use sf_character_bevy::CharacterBody;
use sf_controller::brush::{TRUNK_FULL_NS, WORD_NS};
use sf_controller_bevy::Held;
use sf_physics_bevy::brush::Brushed;
use sf_tunables_bevy::Tunables;
use sf_world_bevy::WorldPosOf;

pub(crate) fn add(app: &mut App) {
    app.add_message::<Brushed>().add_message::<BarkCue>().add_systems(Update, (give_way, complain).run_if(on_message::<Brushed>));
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

/// An angry word at the player from whom they ran into. Who fights has other words.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn complain(
    mut brushed: MessageReader<Brushed>,
    tunables: Option<Res<Tunables>>,
    tick: Option<Res<DialogueTick>>,
    players: Query<(), With<PlayerBody>>,
    people: Query<&AiActor, (Without<Held>, Without<ActionBody>)>,
    mut cues: MessageWriter<BarkCue>,
) {
    let least = tunables.and_then(|t| t.id_of(&WORD_NS).ok().map(|id| t.read(id))).unwrap_or(WORD_NS.default_value());
    let now = tick.as_deref().copied().unwrap_or_default();
    for b in brushed.read().filter(|b| b.push.length() >= least && players.contains(b.by)) {
        if let Ok(actor) = people.get(b.entity) {
            cues.write(cue(actor.0, HIT, BarkUrgency::Reaction, None, now));
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy_math::Vec3;
    use sf_coords::WorldPos;
    use sf_ids::ActorKey;

    use super::*;

    #[test]
    fn only_whom_the_player_runs_into_says_a_word() {
        let mut app = App::new();
        app.add_message::<Brushed>().add_message::<BarkCue>().add_systems(Update, complain);
        let player = app.world_mut().spawn(PlayerBody).id();
        let [run_into, touched, by_another] = [1, 2, 3].map(|k| app.world_mut().spawn(AiActor(ActorKey(k))).id());
        let full = WORD_NS.default_value();
        for (entity, by, push) in [(run_into, player, full * 1.2), (touched, player, full * 0.4), (by_another, touched, full * 1.2), (player, run_into, full * 1.2)] {
            app.world_mut().write_message(Brushed { entity, by, push: Vec3::X * push, point: WorldPos::ORIGIN });
        }
        app.update();
        let said: Vec<_> = app.world().resource::<Messages<BarkCue>>().iter_current_update_messages().map(|c| (c.speaker, c.concept.as_str().to_owned())).collect();
        assert_eq!(said, [(ActorKey(1), HIT.to_owned())]);
    }
}
