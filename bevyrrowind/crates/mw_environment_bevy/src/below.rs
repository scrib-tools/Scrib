//! Whose bubbles the engine draws under water (`sf_water_fx_bevy::BelowPlugin`; superfargoth `docs/specs/water-below-life.md`): every
//! frame, after the poses, the drawn mouth, hands and feet of everybody near the eye who is in the water ([`InWater`]). The rules are
//! the field `below` of the record `sf.fx.water` (`base/records/water_fx.ron`, a saved file from the next frame on). Presentation only.
//!
//! Who needs air ([`Drowns`]: the player and people, no animal) breathes out bubbles, faster the less they have left ([`Breath`]).
//! Without `fx.enabled` and `fx.below.enabled` (off in the game) nobody is looked at.

use std::sync::Arc;

use bevy_app::{App, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::components::Transform;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_action_bevy::ActionBody;
use sf_anim::tag;
use sf_anim_bevy::{AnimSystems, Animator};
use sf_character_bevy::ViewArms;
use sf_controller::CharacterFrame;
use sf_controller_bevy::{Mover, MoverParams};
use sf_fx::{Below, FX_BELOW, WaterFx};
use sf_swim_bevy::Drowns;
use sf_swim_bevy::breath::Breath;
use sf_swim_bevy::swim::InWater;
use sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_water::WaterQuery;
use sf_water_fx_bevy::{BelowPlugin, BelowSystems, DiverBody, Divers};
use sf_world::WorldspaceId;
use sf_world_bevy::big_space::prelude::{CellCoord, FloatingOrigin};
use sf_world_bevy::{ActiveWorldspace, OriginProxy, from_grid};

use crate::wading::{body_of, girth, key};
use crate::water::Water;
use crate::water_fx::{Loaded, drawn, records};

#[cfg(test)]
#[path = "below_fx_tests.rs"]
mod tests;

/// Where the mouth is from the head's joint: ahead and a little down, metres of a person.
const MOUTH: Vec3 = Vec3::new(0.0, -0.05, 0.15); // tunables: const (maths: a face's shape)

fn on(tunables: Option<Res<Tunables>>, water: Option<Res<Water>>) -> bool {
    water.is_some() && drawn(tunables, &FX_BELOW)
}

/// Beside the splashes of what falls in ([`crate::water_fx::WaterFxPlugin`]).
pub(crate) fn add(app: &mut App) {
    app.add_plugins(BelowPlugin).add_systems(
        PostUpdate,
        (feed.run_if(on), (|mut out: ResMut<Divers>| out.rules = None).run_if(not(on)).run_if(|out: Res<Divers>| out.rules.is_some()))
            .chain()
            .after(AnimSystems::Evaluate)
            .before(BelowSystems::Step),
    );
    let _on = app.add_tunable(&FX_BELOW);
}

/// Lists the bodies (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn feed(
    water: Res<Water>,
    active: Res<ActiveWorldspace>,
    in_water: Option<Res<InWater>>,
    (live, loaded): (Option<Res<LiveRecords>>, Option<Res<Loaded>>),
    eyes: Query<(&CellCoord, &Transform), (With<FloatingOrigin>, Without<OriginProxy>)>,
    bodies: Query<(&ActionBody, &Transform)>,
    movers: Query<&Mover, Without<ActionBody>>,
    animators: Query<(&Animator, &Transform), Without<ViewArms>>,
    (children, arms): (Query<&Children>, Query<(), With<ViewArms>>),
    (drowns, breaths): (Query<(), With<Drowns>>, Query<&Breath>),
    mut exterior: Local<Option<WorldspaceId>>,
    mut read: Local<bool>,
    // The rules of the records, read again only when those changed.
    mut rules: Local<Option<Arc<Below>>>,
    mut out: ResMut<Divers>,
) {
    if !*read || live.as_ref().is_some_and(DetectChanges::is_changed) {
        *rules = WaterFx::of(records(live.as_deref(), loaded.as_deref())).and_then(|fx| fx.below.clone()).map(Arc::new);
        *read = true;
    }
    if out.rules.as_ref().map(Arc::as_ptr) != rules.as_ref().map(Arc::as_ptr) {
        out.rules.clone_from(&rules);
    }
    let (Some(rules), Some(in_water)) = (&*rules, in_water.filter(|w| !w.0.is_empty())) else { return };
    let ws = crate::swim::worldspace(&active, &mut exterior);
    let Some(eye) = eyes.iter().next().map(|(cell, t)| from_grid(cell, t)).filter(|_| water.world.get(ws).is_some()) else { return };
    let mut divers = Vec::new();
    for e in in_water.0.iter().copied() {
        let found: Option<(Entity, CharacterFrame, Option<Vec3>, &MoverParams)> = if let Ok((body, transform)) = bodies.get(e) {
            let frame = CharacterFrame::new(body.frame_origin.offset(transform.translation), Mover::yaw_of(transform.rotation));
            body_of(e, &children, &animators, &arms).map(|a| (a, frame, None, &body.params))
        } else {
            movers.get(e).ok().and_then(|m| Some((m.animator?, m.drawn_frame(), Some(m.body_scale), &m.params)))
        };
        let Some((animator, frame, scale, params)) = found else { continue };
        let Ok((a, drawn)) = animators.get(animator) else { continue };
        if !a.output.posed {
            continue;
        }
        let (skeleton, scale) = (&a.asset.skeleton, scale.unwrap_or(drawn.scale));
        let at = |joint: usize, offset: Vec3| frame.to_world((a.output.model.translation(joint) + offset) * scale);
        let Some(mouth) = skeleton.joints_with_tag(tag::HEAD).next().map(|head| at(head, MOUTH)) else { continue };
        if eye.delta_f32(mouth).length() > rules.reach_m {
            continue;
        }
        let Some(surface) = water.world.sample(ws, mouth) else { continue };
        let family = || std::iter::once(e).chain(children.iter_descendants(e));
        divers.push(DiverBody {
            key: key(animator, usize::MAX),
            mouth: mouth.to_f64(),
            limbs: [tag::HAND, tag::FOOT].into_iter().flat_map(|t| skeleton.joints_with_tag(t)).map(|joint| at(joint, Vec3::ZERO).to_f64()).collect(),
            surface: surface.height,
            air: family().any(|f| drowns.contains(f)).then(|| breaths.get(e).map_or(1.0, Breath::share)),
            girth: girth(params),
        });
    }
    if !divers.is_empty() {
        out.bodies = divers;
    }
}
