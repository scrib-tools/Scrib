//! Swimming (FL-5c2): each fixed tick, every awake [`Mover`] (NPCs, creatures) and every
//! [`ActionBody`] (players, action-driven characters) asks the CPU water query how deep its capsule
//! is (`sf_water::swim_medium`, FL-5c1), switches between `Ground` and `Swim { surface }` and is
//! carried by the water's current (`Locomotion::current`, FL-5b). Flying bodies (creature
//! scaffolds, noclip) are left alone. An action body entering or leaving the water logs one line.
//!
//! The rule's five `swim.*` tunables are bound live into [`SwimSettings`]. Morrowind's
//! `fSwimHeightScale` game setting sets `swim.enter_fraction` on the `Mod` layer (the game data's
//! layer, below presets, the user and the command line): `OpenMW` has an actor swim once the water
//! reaches that share of its height, the same setting the nav bake's swim level uses
//! (`mw_bake/src/nav.rs`).
//!
//! **Swift Swim (SW-12):** every body's `MoverParams::swim_speed_scale` is the live
//! `move.swim.speed_scale` times `1 + 0.01 x` the running `SwiftSwim` magnitude on its sheet
//! (`OpenMW` `apps/openmw/mwmechanics/actor.hpp:28-34`: `swimSpeed *= 1 + 0.01 * SwiftSwim`), written
//! only when it changes. The sheet is found as the breath system finds it: the player's on the
//! [`PlayerCharacter`] ([`HOST_KEY`]), anyone else's on the body or a child.
//!
//! **Stroke (TUN-W):** `move.swim.vertical_ratio` and `move.swim.pitch_below_m` (`sf_action`, SW-5)
//! are bound live into [`SwimStrokeSettings`] and written into every [`ActionCharacter`]'s
//! `CharacterParams` before the step, only when they differ.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::relationship::RelationshipTarget;
use bevy_log::info;
use glam::Vec3;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use mw_world::ids;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, SWIM_PITCH_BELOW_M, SWIM_VERTICAL_RATIO};
use sf_controller_bevy::{ControllerSystems, Dormant, Locomotion, Mover, MoverMode, MoverParams, SWIM_SPEED_SCALE};
use sf_coords::WorldPos;
use sf_effects_bevy::Effects;
use sf_effects_bevy::sf_effects::EffectKey;
use sf_tunables_bevy::sf_tunables::AnyDef;
use sf_tunables_bevy::{SetBy, Tunables, TunablesAppExt};
use sf_water::swim::{CURRENT_GAIN, CURRENT_MAX_MPS, CURRENT_WADE_GAIN, ENTER_FRACTION, EXIT_FRACTION};
/// The swim rule's tunables (`swim.*`), for the app's tunables catalog.
pub use sf_water::swim::TUNABLES;
use sf_water::{Capsule, SwimMedium, SwimParams, WaterQuery, swim_medium};
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use crate::water::Water;

#[cfg(test)]
#[path = "swim_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "swift_swim_tests.rs"]
mod swift_swim_tests;

/// The swim stroke's tunable (`move.swim.speed_scale`, `sf_controller`), registered here because
/// the game is what binds it live (SW-12), for the app's tunables catalog.
pub const SPEED_TUNABLES: &[&dyn AnyDef] = &[&SWIM_SPEED_SCALE];

/// The chooser's swim tunables (`move.swim.*`, `sf_action`, SW-5), bound live here (TUN-W), for
/// the app's tunables catalog.
pub const STROKE_TUNABLES: &[&dyn AnyDef] = &[&SWIM_VERTICAL_RATIO, &SWIM_PITCH_BELOW_M];

/// Every character's swim rise/dive share and pitch-steer depth, bound live from
/// [`STROKE_TUNABLES`] and written into `CharacterParams` by [`swim_stroke`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SwimStrokeSettings {
    /// `CharacterParams::swim_vertical_ratio` ([`SWIM_VERTICAL_RATIO`]).
    pub vertical_ratio: f32,
    /// `CharacterParams::swim_pitch_below`, m ([`SWIM_PITCH_BELOW_M`]).
    pub pitch_below: f32,
}

impl Default for SwimStrokeSettings {
    fn default() -> Self {
        Self { vertical_ratio: SWIM_VERTICAL_RATIO.default_value(), pitch_below: SWIM_PITCH_BELOW_M.default_value() }
    }
}

/// The swim rule's settings, bound live from the `swim.*` tunables.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct SwimSettings(pub SwimParams);

/// Every body's swim stroke share (SW-12): `base` bound live from `move.swim.speed_scale`, raised
/// by the running `swift_swim` effect.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct SwimSpeedSettings {
    pub base: f32,
    /// `SwiftSwim`'s effect key (`mw_effects`).
    pub swift_swim: EffectKey,
}

impl Default for SwimSpeedSettings {
    fn default() -> Self {
        let swift_swim = mw_effects::effect_index("SwiftSwim").and_then(mw_effects::effect_key).expect("SwiftSwim is in the MGEF table");
        Self { base: SWIM_SPEED_SCALE.default_value(), swift_swim }
    }
}

/// A body's stroke share: `base x (1 + 0.01 x swift_swim)` (`OpenMW` `actor.hpp:28-34`), never
/// below 0 (a negative magnitude cannot swim backwards).
pub(crate) fn speed_scale(base: f32, swift_swim: f32) -> f32 {
    base * (1.0 + 0.01 * swift_swim).max(0.0)
}

/// Registers and binds the `swim.*` tunables, applies `fSwimHeightScale` (when the records have it)
/// to `swim.enter_fraction`, and adds [`swim`] to `ControllerSystems::Drive` and [`swim_bodies`]
/// before `ActionSystems::Move`, both after the water's step.
pub(crate) fn add(app: &mut App, swim_height_scale: Option<f32>) {
    type S = SwimSettings;
    app.init_resource::<S>();
    let _enter = app.add_tunable(&ENTER_FRACTION).bind_resource(|s: &mut S, v| s.0.enter_fraction = v);
    let _exit = app.add_tunable(&EXIT_FRACTION).bind_resource(|s: &mut S, v| s.0.exit_fraction = v);
    let _gain = app.add_tunable(&CURRENT_GAIN).bind_resource(|s: &mut S, v| s.0.current_gain = v);
    let _wade = app.add_tunable(&CURRENT_WADE_GAIN).bind_resource(|s: &mut S, v| s.0.wade_gain = v);
    let _max = app.add_tunable(&CURRENT_MAX_MPS).bind_resource(|s: &mut S, v| s.0.max_mps = v);
    app.init_resource::<SwimSpeedSettings>();
    let _speed = app.add_tunable(&SWIM_SPEED_SCALE).bind_resource(|s: &mut SwimSpeedSettings, v| s.base = v);
    app.init_resource::<SwimStrokeSettings>();
    let _ratio = app.add_tunable(&SWIM_VERTICAL_RATIO).bind_resource(|s: &mut SwimStrokeSettings, v| s.vertical_ratio = v);
    let _pitch = app.add_tunable(&SWIM_PITCH_BELOW_M).bind_resource(|s: &mut SwimStrokeSettings, v| s.pitch_below = v);
    if let Some(scale) = swim_height_scale {
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        crate::shadow_tunables::set_layer(&mut tunables, &ENTER_FRACTION, scale.clamp(0.0, 1.0), SetBy::Mod, "fSwimHeightScale");
    }
    app.add_systems(
        FixedUpdate,
        (
            swim.in_set(ControllerSystems::Drive).after(crate::water::step),
            swim_bodies.before(ActionSystems::Move).after(crate::water::step),
            swift_swim.before(ControllerSystems::Step).before(ActionSystems::Move),
            swim_stroke.before(ActionSystems::Step),
        ),
    );
}

/// The mover's capsule: end-sphere centres `radius` above the feet and `radius` below the top
/// (both at `radius` above the feet when the capsule is shorter than its diameter).
pub(crate) fn capsule(feet: WorldPos, params: &MoverParams) -> Capsule {
    let radius = params.radius;
    let a = feet.offset(Vec3::Y * radius);
    let b = if params.height < 2.0 * radius { a } else { feet.offset(Vec3::Y * (params.height - radius)) };
    Capsule { a, b, radius }
}

/// The mode after `medium`: `Swim` while it swims, `Ground` once a swimmer stops (any other mode
/// stays as it was).
pub(crate) fn next_mode(mode: MoverMode, medium: &SwimMedium) -> MoverMode {
    match (medium.swim, mode) {
        (true, _) => MoverMode::Swim { surface: medium.surface },
        (false, MoverMode::Swim { .. }) => MoverMode::Ground,
        (false, other) => other,
    }
}

/// What a mode change means for the swim log: `Some(true)` when a body starts swimming,
/// `Some(false)` when it stops, `None` otherwise (Swim -> Swim with a moved surface included, which
/// every wave produces).
pub(crate) fn transition(from: MoverMode, to: MoverMode) -> Option<bool> {
    match (matches!(from, MoverMode::Swim { .. }), matches!(to, MoverMode::Swim { .. })) {
        (false, true) => Some(true),
        (true, false) => Some(false),
        _ => None,
    }
}

/// The worldspace whose water the movers are in: the active one, the exterior when none is set.
pub(crate) fn worldspace<'a>(active: &'a ActiveWorldspace, exterior: &'a mut Option<WorldspaceId>) -> &'a WorldspaceId {
    match &active.0 {
        Some(ws) => ws,
        None => exterior.get_or_insert_with(ids::exterior),
    }
}

/// The swim rule on one body: what the water at its capsule makes of it, `None` for a flying one.
fn medium_of(water: &Water, ws: &WorldspaceId, settings: &SwimSettings, loco: &Locomotion, params: &MoverParams) -> Option<SwimMedium> {
    if matches!(loco.mode, MoverMode::Fly { .. }) {
        return None;
    }
    let immersion = water.world.immersion(ws, capsule(loco.position, params));
    Some(swim_medium(&immersion, matches!(loco.mode, MoverMode::Swim { .. }), &settings.0))
}

/// Swim state and current of every awake, non-flying mover from the water of the active worldspace.
pub(crate) fn swim(
    water: Res<Water>,
    active: Res<ActiveWorldspace>,
    settings: Res<SwimSettings>,
    mut exterior: Local<Option<WorldspaceId>>,
    mut movers: Query<&mut Mover, Without<Dormant>>,
) {
    let ws = worldspace(&active, &mut exterior);
    for mut mover in &mut movers {
        let Some(medium) = medium_of(&water, ws, &settings, &mover.loco, &mover.params) else { continue };
        let next = next_mode(mover.loco.mode, &medium);
        if next != mover.loco.mode {
            mover.loco.mode = next;
        }
        if mover.loco.current != medium.current {
            mover.loco.current = medium.current;
        }
    }
}

/// The same rule for every non-flying action body (the player's is one: it has no [`Mover`]), with
/// one log line when a body starts or stops swimming.
pub(crate) fn swim_bodies(
    water: Res<Water>,
    active: Res<ActiveWorldspace>,
    settings: Res<SwimSettings>,
    mut exterior: Local<Option<WorldspaceId>>,
    mut bodies: Query<(Entity, &mut ActionBody)>,
) {
    let ws = worldspace(&active, &mut exterior);
    for (entity, mut body) in &mut bodies {
        let Some(medium) = medium_of(&water, ws, &settings, &body.loco, &body.params) else { continue };
        let mode = body.loco.mode;
        let next = next_mode(mode, &medium);
        if next != mode {
            match transition(mode, next) {
                Some(false) => info!("swim: body {entity} stops swimming"),
                Some(true) => {
                    info!("swim: body {entity} starts swimming (water {:.2} m above its feet, current {:.2} m/s)", medium.surface, medium.current.length());
                }
                None => {}
            }
            body.loco.mode = next;
        }
        if body.loco.current != medium.current {
            body.loco.current = medium.current;
        }
    }
}

/// The sheets' effects a body's Swift Swim is read from (module docs).
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct BodyEffects<'w, 's> {
    effects: Query<'w, 's, &'static Effects>,
    players: Query<'w, 's, (&'static PlayerCharacter, &'static Effects)>,
    children: Query<'w, 's, &'static Children>,
}

impl BodyEffects<'_, '_> {
    /// The running `key` magnitude on body `e`'s sheet (`player`: the player's body), 0 with none.
    fn magnitude(&self, e: Entity, player: bool, key: &EffectKey) -> f32 {
        let fx = if player {
            self.players.iter().find(|(p, _)| p.key == HOST_KEY).map(|(_, fx)| fx)
        } else {
            std::iter::once(e).chain(self.children.get(e).into_iter().flat_map(RelationshipTarget::iter)).find_map(|f| self.effects.get(f).ok())
        };
        fx.map_or(0.0, |fx| fx.active.magnitude(key, None))
    }
}

/// Writes the live [`SwimStrokeSettings`] into every character's `CharacterParams` (TUN-W), only
/// where they differ, so change detection stays quiet while nobody tunes.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn swim_stroke(settings: Res<SwimStrokeSettings>, mut characters: Query<&mut ActionCharacter>) {
    for mut c in &mut characters {
        let have = (c.params.swim_vertical_ratio.to_bits(), c.params.swim_pitch_below.to_bits());
        if have != (settings.vertical_ratio.to_bits(), settings.pitch_below.to_bits()) {
            c.params.swim_vertical_ratio = settings.vertical_ratio;
            c.params.swim_pitch_below = settings.pitch_below;
        }
    }
}

/// Swift Swim on every awake mover and every action body (module docs); a body is only written
/// (and marked changed) when its share differs.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn swift_swim(
    settings: Res<SwimSpeedSettings>,
    fx: BodyEffects,
    mut movers: Query<(Entity, &mut Mover), Without<Dormant>>,
    mut bodies: Query<(Entity, &mut ActionBody, Has<PlayerBody>)>,
) {
    let want = |e, player| speed_scale(settings.base, fx.magnitude(e, player, &settings.swift_swim));
    for (e, mut mover) in &mut movers {
        let w = want(e, false);
        if mover.params.swim_speed_scale.to_bits() != w.to_bits() {
            mover.params.swim_speed_scale = w;
        }
    }
    for (e, mut body, player) in &mut bodies {
        let w = want(e, player);
        if body.params.swim_speed_scale.to_bits() != w.to_bits() {
            body.params.swim_speed_scale = w;
        }
    }
}
