//! Shows a flinch (`sf_combat_bevy::Flinching`) on the struck character's drawn body: the weights of its graph's offset poses
//! (`sf_combat::flinch::PARAMS`; which clip each side shows is the graph file's). The first-person arms take them from the body.
//! A graph without those poses (creatures) gets the blow on its `HitReact` springs, unless the tint seam already asks for one
//! (`crate::hit_tint`).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_math::prelude::*;
use bevy_transform::prelude::GlobalTransform;
use sf_action_bevy::ActionBody;
use sf_anim_bevy::Animator;
use sf_anim_graph::Hit;
use sf_anim_bevy::tint::TintRequested;
use sf_character_bevy::CharacterBody;
use sf_combat::flinch::{PARAMS, flinches};
use sf_combat_bevy::{CombatSystems, FlinchFeel, Flinching, HitLanded};
use sf_world_bevy::WorldPosOf;

use crate::hit_feel::HitSystems;

pub(crate) fn add(app: &mut App) {
    app.add_systems(PostUpdate, show.in_set(sf_anim_bevy::AnimSystems::Probe).run_if(any_with_component::<Flinching>))
        .add_systems(
            FixedUpdate,
            kick.in_set(HitSystems).after(CombatSystems::Apply).run_if(resource_exists::<FlinchFeel>).run_if(resource_exists::<Messages<HitLanded>>).run_if(not(resource_exists::<Messages<TintRequested>>)),
        );
}

type Bodies<'w, 's> = Query<'w, 's, (&'static CharacterBody, Option<&'static ChildOf>)>;

/// The animated entity of a character: its own dressed body, else its avatar's.
fn drawn(who: Entity, bodies: &Bodies) -> Option<Entity> {
    bodies.get(who).ok().or_else(|| bodies.iter().find(|b| b.1.is_some_and(|p| p.parent() == who))).map(|b| b.0.body)
}

pub(crate) fn show(struck: Query<(Entity, &Flinching)>, bodies: Bodies, mut animators: Query<&mut Animator>) {
    for (who, f) in &struck {
        let Some(mut a) = drawn(who, &bodies).and_then(|b| animators.get_mut(b).ok()) else { continue };
        for (name, w) in PARAMS.iter().zip(f.0.weights()) {
            a.set_float(name, w);
        }
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn kick(feel: Res<FlinchFeel>, mut hits: MessageReader<HitLanded>, places: Query<&ActionBody>, bodies: Bodies, pos_of: WorldPosOf, mut animators: Query<(&mut Animator, &GlobalTransform)>) {
    for h in hits.read().filter(|h| feel.0.on && flinches(h.tier, h.guard)) {
        let Some(body) = drawn(h.defender, &bodies) else { continue };
        let (Some(at), Ok([by, on]), Ok((mut a, place))) = (pos_of.get(body), places.get_many([h.attacker, h.defender]), animators.get_mut(body)) else { continue };
        if a.param(PARAMS[0]).is_some() {
            continue;
        }
        let way = by.loco.position.delta_f32(on.loco.position).with_y(0.0);
        let (scale, turn, _) = place.to_scale_rotation_translation();
        let back = turn.inverse();
        a.instance.hit(Hit { point: back * at.delta_f32(h.point) / scale.y.max(1e-6), direction: back * way.normalize_or(Vec3::Z), strength: feel.0.strength, joint: None });
    }
}

#[cfg(test)]
#[path = "tests_flinch.rs"]
mod tests;
