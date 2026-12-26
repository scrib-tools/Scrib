//! Whose feet the engine follows through water (`sf_water_fx_bevy::WadingPlugin`; superfargoth `docs/specs/particles.md` "Who asks"):
//! every frame, after the poses, the drawn feet of everybody near the eye, each with the height of the water there. The rules are the
//! field `wade` of the record `sf.fx.water` (`base/records/water_fx.ron`, a saved file from the next frame on). Presentation only.
//!
//! Nobody is looked at while `fx.enabled` or `fx.wading.enabled` (off in the game) is off, where there is no water, and without `wade`.
//! Who walks on the water, flies or is asleep to the world ([`Dormant`]) has no feet here, nor have a first-person view's own arms.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use bevy_app::{App, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::components::Transform;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_action_bevy::ActionBody;
use sf_anim_bevy::{AnimSystems, Animator};
use sf_character_bevy::ViewArms;
use sf_controller::CharacterFrame;
use sf_controller_bevy::{Dormant, Locomotion, Mover, MoverMode, MoverParams, drawn_feet};
use sf_fx::{FX_WADING, Wade, WaterFx};
use sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_water::WaterQuery;
use sf_water_fx_bevy::{WadingFeet, WadingFoot, WadingPlugin, WadingSystems};
use sf_world::WorldspaceId;
use sf_world_bevy::big_space::prelude::{CellCoord, FloatingOrigin};
use sf_world_bevy::{ActiveWorldspace, OriginProxy, from_grid};

use crate::water::Water;
use crate::water_fx::{Loaded, drawn, records};

#[cfg(test)]
#[path = "wading_fx_tests.rs"]
pub(crate) mod tests;

/// Beside the splashes of what falls in ([`crate::water_fx::WaterFxPlugin`]).
pub(crate) fn add(app: &mut App) {
    app.add_plugins(WadingPlugin).add_systems(
        PostUpdate,
        feed.after(AnimSystems::Evaluate)
            .before(WadingSystems::Step)
            .run_if(|tunables: Option<Res<Tunables>>| drawn(tunables, &FX_WADING))
            .run_if(resource_exists::<Water>),
    );
    let _on = app.add_tunable(&FX_WADING);
}

/// The same foot next frame.
pub(crate) fn key(animator: Entity, leg: usize) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    (animator, leg).hash(&mut h);
    h.finish()
}

/// How large a body is against a person's: the cube root of the room its capsule takes.
pub(crate) fn girth(params: &MoverParams) -> f32 {
    let room = |p: &MoverParams| p.radius * p.radius * p.height;
    (room(params) / room(&MoverParams::default())).cbrt()
}

/// Whether the feet of somebody who moves so are in the water when they are under its surface.
fn wades(loco: &Locomotion) -> bool {
    loco.water_floor.is_none() && !matches!(loco.mode, MoverMode::Fly { .. })
}

/// The body an entity with [`ActionBody`] is drawn with: the nearest animator under it.
pub(crate) fn body_of(root: Entity, children: &Query<&Children>, animators: &Query<(&Animator, &Transform), Without<ViewArms>>, arms: &Query<(), With<ViewArms>>) -> Option<Entity> {
    if animators.contains(root) {
        return Some(root);
    }
    let mut level = vec![root];
    while !level.is_empty() {
        level = level.iter().filter_map(|e| children.get(*e).ok()).flatten().copied().filter(|e| !arms.contains(*e)).collect();
        if let Some(e) = level.iter().find(|e| animators.contains(**e)) {
            return Some(*e);
        }
    }
    None
}

/// Lists the feet (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn feed(
    water: Res<Water>,
    active: Res<ActiveWorldspace>,
    (live, loaded): (Option<Res<LiveRecords>>, Option<Res<Loaded>>),
    eyes: Query<(&CellCoord, &Transform), (With<FloatingOrigin>, Without<OriginProxy>)>,
    bodies: Query<(Entity, &ActionBody, &Transform)>,
    movers: Query<&Mover, (Without<Dormant>, Without<ActionBody>)>,
    animators: Query<(&Animator, &Transform), Without<ViewArms>>,
    (children, arms): (Query<&Children>, Query<(), With<ViewArms>>),
    mut exterior: Local<Option<WorldspaceId>>,
    // Whether the rules were read, and the rules: again only when the records changed.
    mut rules: Local<(bool, Option<Arc<Wade>>)>,
    mut out: ResMut<WadingFeet>,
) {
    if !rules.0 || live.as_ref().is_some_and(DetectChanges::is_changed) {
        *rules = (true, WaterFx::of(records(live.as_deref(), loaded.as_deref())).and_then(|fx| fx.wade.clone()).map(Arc::new));
    }
    let Some(rules) = rules.1.clone() else { return };
    let ws = crate::swim::worldspace(&active, &mut exterior);
    let Some(eye) = eyes.iter().next().map(|(cell, t)| from_grid(cell, t)).filter(|_| water.world.get(ws).is_some()) else { return };
    let reach = rules.reach_m;
    let near = |loco: &Locomotion| wades(loco) && eye.delta_f32(loco.position).length_squared() < reach * reach;
    let mut feet = Vec::new();
    let mut list = |animator: Entity, a: &Animator, frame: CharacterFrame, scale: Vec3, params: &MoverParams| {
        feet.extend(drawn_feet(a, frame, scale).map(|(leg, at)| WadingFoot {
            key: key(animator, leg),
            at: at.to_f64(),
            surface: water.world.sample(ws, at).map(|s| s.height),
            girth: girth(params),
        }));
    };
    for (e, body, transform) in &bodies {
        if near(&body.loco)
            && let Some(animator) = body_of(e, &children, &animators, &arms)
            && let Ok((a, drawn)) = animators.get(animator)
        {
            let frame = CharacterFrame::new(body.frame_origin.offset(transform.translation), Mover::yaw_of(transform.rotation));
            list(animator, a, frame, drawn.scale, &body.params);
        }
    }
    for mover in movers.iter().filter(|m| near(&m.loco)) {
        if let Some((animator, (a, _))) = mover.animator.and_then(|e| animators.get(e).ok().map(|a| (e, a))) {
            list(animator, a, mover.drawn_frame(), mover.body_scale, &mover.params);
        }
    }
    if !feet.is_empty() {
        out.feet = feet;
        out.rules = Some(rules);
    }
}
