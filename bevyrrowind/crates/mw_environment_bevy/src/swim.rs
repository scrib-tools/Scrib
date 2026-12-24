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
//! only when it changes, by [`swim`] and [`swim_bodies`], for a flying body too. The sheet is found as the breath system finds it: the player's on the
//! [`PlayerCharacter`] ([`HOST_KEY`]), anyone else's on the body or a child. No body's sheet is looked up while none anywhere has a
//! running Swift Swim or Water Walking ([`BodyEffects`]).
//!
//! **Stroke (TUN-W):** `move.swim.vertical_ratio` and `move.swim.pitch_below_m` (`sf_action`, SW-5)
//! are bound live into [`SwimStrokeSettings`] and written into every [`ActionCharacter`]'s
//! `CharacterParams` before the step, only when they differ.
//!
//! **Water Walking (WW-2, swimming.md "Water Walking"):** a non-flying body with a running
//! `WaterWalking` effect on its sheet (whatever its magnitude: a no-magnitude effect) gets
//! `Locomotion::water_floor` from `sf_water::swim::walk_floor` over the same immersion, so the
//! mover stands it on the surface and lifts it there from under water; every other body gets
//! `None` (a flying one included, cleared before it is skipped). A `Ground` body on its floor (the
//! water over its feet within `step_up`) is never switched to `Swim` by a passing crest; a deeper
//! one (its lift blocked) follows the swim rule. When the effect ends the floor goes and the body
//! falls in (`OpenMW` `mwphysics/physicssystem.cpp:824-842`, the plane only its walkers collide with).
//!
//! **Who is in the water:** [`swim`], the last of the two to run in the game, leaves [`InWater`], so that who only cares for
//! those (the breath rule) never asks about anybody on land.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::entity::{EntityHashSet, EntityIndexSet};
use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::prelude::*;
use bevy_ecs::relationship::RelationshipTarget;
use bevy_log::info;
use glam::Vec3;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use mw_world::ids;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, SWIM_PITCH_BELOW_M, SWIM_VERTICAL_RATIO};
use sf_controller_bevy::{ControllerSystems, Dormant, Locomotion, Mover, MoverMode, MoverParams, SWIM_SPEED_SCALE, SurfaceId, WaterFloor};
use sf_coords::WorldPos;
use sf_effects_bevy::Effects;
use sf_effects_bevy::sf_effects::{EffectKey, Phase};
use sf_tunables_bevy::sf_tunables::AnyDef;
use sf_tunables_bevy::{SetBy, Tunables, TunablesAppExt};
use sf_water::swim::{CURRENT_GAIN, CURRENT_MAX_MPS, CURRENT_WADE_GAIN, ENTER_FRACTION, EXIT_FRACTION, WADE_MIN_FACTOR, WADE_START};
/// The swim rule's tunables (`swim.*`), for the app's tunables catalog.
pub use sf_water::swim::TUNABLES;
use sf_water::swim::walk_floor;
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

#[cfg(test)]
#[path = "water_walk_tests.rs"]
mod water_walk_tests;

#[cfg(test)]
#[path = "wading_tests.rs"]
mod wading_tests;

#[cfg(test)]
#[path = "swim_crowd_tests.rs"]
mod crowd_tests;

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

/// `WaterWalking`'s effect key (`mw_effects`, EF-WW), for the water floor (WW-2, module docs).
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct WaterWalkEffect(pub EffectKey);

impl Default for WaterWalkEffect {
    fn default() -> Self {
        Self(mw_effects::effect_index("WaterWalking").and_then(mw_effects::effect_key).expect("WaterWalking is in the MGEF table"))
    }
}

/// The non-flying bodies whose lowest point is under the surface this tick: the awake movers, then the action bodies (one that is
/// both among these), each in its query's order. Kept by [`swim`].
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct InWater(pub EntityIndexSet);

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
    let _wade_start = app.add_tunable(&WADE_START).bind_resource(|s: &mut S, v| s.0.wade.start = v);
    let _wade_min = app.add_tunable(&WADE_MIN_FACTOR).bind_resource(|s: &mut S, v| s.0.wade.min_factor = v);
    app.init_resource::<SwimSpeedSettings>().init_resource::<WaterWalkEffect>().init_resource::<InWater>();
    let _speed = app.add_tunable(&SWIM_SPEED_SCALE).bind_resource(|s: &mut SwimSpeedSettings, v| s.base = v);
    app.init_resource::<SwimStrokeSettings>();
    let _ratio = app.add_tunable(&SWIM_VERTICAL_RATIO).bind_resource(|s: &mut SwimStrokeSettings, v| s.vertical_ratio = v);
    let _pitch = app.add_tunable(&SWIM_PITCH_BELOW_M).bind_resource(|s: &mut SwimStrokeSettings, v| s.pitch_below = v);
    set_game_settings(&mut app.world_mut().resource_mut::<Tunables>(), swim_height_scale);
    app.add_systems(
        FixedUpdate,
        (
            swim.in_set(ControllerSystems::Drive).after(crate::water::step),
            swim_bodies.before(ActionSystems::Move).after(crate::water::step),
            swim_stroke.before(ActionSystems::Step),
        ),
    );
}

/// `fSwimHeightScale` as what the content says of `swim.enter_fraction`: a mod's line stands above it.
pub(crate) fn set_game_settings(tunables: &mut Tunables, swim_height_scale: Option<f32>) {
    if let Some(scale) = swim_height_scale {
        crate::shadow_tunables::set_layer(tunables, &ENTER_FRACTION, scale.clamp(0.0, 1.0), SetBy::Content, "fSwimHeightScale");
    }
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
/// stays as it was). `held`: a `Ground` body standing on its water floor (WW-2), which a crest
/// through the capsule never makes swim.
pub(crate) fn next_mode(mode: MoverMode, medium: &SwimMedium, held: bool) -> MoverMode {
    match (medium.swim, mode) {
        (_, MoverMode::Ground) if held => MoverMode::Ground,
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

/// What the water at one body's capsule makes of it this tick.
pub(crate) struct BodyWater {
    pub medium: SwimMedium,
    /// The surface it walks on (Water Walking), `None` without the effect or too deep.
    pub floor: Option<WaterFloor>,
    /// A `Ground` body on its floor: the water over its feet is within `step_up` ([`next_mode`]).
    pub held: bool,
}

/// The swim rule on one body (`walks`: its Water Walking runs), `None` for a flying one.
fn water_of(water: &Water, ws: &WorldspaceId, settings: &SwimSettings, loco: &Locomotion, params: &MoverParams, walks: bool) -> Option<BodyWater> {
    if matches!(loco.mode, MoverMode::Fly { .. }) {
        return None;
    }
    let immersion = water.world.immersion(ws, capsule(loco.position, params));
    let medium = swim_medium(&immersion, matches!(loco.mode, MoverMode::Swim { .. }), &settings.0);
    let floor = if walks { walk_floor(&immersion, params.height, &settings.0) } else { None };
    let floor = floor.map(|(height, normal)| WaterFloor { height, normal, surface: SurfaceId::DEFAULT });
    let held = floor.is_some() && loco.mode == MoverMode::Ground && immersion.depth <= params.step_up;
    Some(BodyWater { medium, floor, held })
}

/// Swim state, current, wading drag and water floor of every awake, non-flying mover from the water of the
/// active worldspace, and [`InWater`]. The action bodies are asked for here and not in [`swim_bodies`]: they have moved since.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn swim(
    water: Res<Water>,
    active: Res<ActiveWorldspace>,
    settings: Res<SwimSettings>,
    mut fx: BodyEffects,
    mut exterior: Local<Option<WorldspaceId>>,
    mut in_water: ResMut<InWater>,
    mut movers: Query<(Entity, &mut Mover, Has<ActionBody>), Without<Dormant>>,
    bodies: Query<(Entity, &ActionBody)>,
) {
    let ws = worldspace(&active, &mut exterior);
    fx.renew();
    in_water.0.clear();
    for (e, mut mover, led) in &mut movers {
        let Spelled { walks, stroke } = fx.of(e, false);
        if mover.params.swim_speed_scale.to_bits() != stroke.to_bits() {
            mover.params.swim_speed_scale = stroke;
        }
        let Some(w) = water_of(&water, ws, &settings, &mover.loco, &mover.params, walks) else {
            if mover.loco.water_floor.is_some() {
                mover.loco.water_floor = None;
            }
            if mover.loco.water_drag.to_bits() != 0 {
                mover.loco.water_drag = 0.0;
            }
            continue;
        };
        if mover.loco.water_floor != w.floor {
            mover.loco.water_floor = w.floor;
        }
        let next = next_mode(mover.loco.mode, &w.medium, w.held);
        if next != mover.loco.mode {
            mover.loco.mode = next;
        }
        if mover.loco.current != w.medium.current {
            mover.loco.current = w.medium.current;
        }
        if mover.loco.water_drag.to_bits() != w.medium.drag.to_bits() {
            mover.loco.water_drag = w.medium.drag;
        }
        // The surface's height over the lowest point, 0 when dry.
        if w.medium.surface > 0.0 && !led {
            in_water.0.insert(e);
        }
    }
    for (e, body) in &bodies {
        if !matches!(body.loco.mode, MoverMode::Fly { .. }) && water.world.immersion(ws, capsule(body.loco.position, &body.params)).depth > 0.0 {
            in_water.0.insert(e);
        }
    }
}

/// The same rule for every non-flying action body (the player's is one: it has no [`Mover`]), with
/// one log line when a body starts or stops swimming.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn swim_bodies(
    water: Res<Water>,
    active: Res<ActiveWorldspace>,
    settings: Res<SwimSettings>,
    mut fx: BodyEffects,
    mut exterior: Local<Option<WorldspaceId>>,
    mut bodies: Query<(Entity, &mut ActionBody, Has<PlayerBody>)>,
) {
    let ws = worldspace(&active, &mut exterior);
    fx.renew();
    for (entity, mut body, player) in &mut bodies {
        let Spelled { walks, stroke } = fx.of(entity, player);
        if body.params.swim_speed_scale.to_bits() != stroke.to_bits() {
            body.params.swim_speed_scale = stroke;
        }
        let Some(w) = water_of(&water, ws, &settings, &body.loco, &body.params, walks) else {
            if body.loco.water_floor.is_some() {
                body.loco.water_floor = None;
            }
            if body.loco.water_drag.to_bits() != 0 {
                body.loco.water_drag = 0.0;
            }
            continue;
        };
        if body.loco.water_floor != w.floor {
            body.loco.water_floor = w.floor;
        }
        let medium = w.medium;
        let mode = body.loco.mode;
        let next = next_mode(mode, &medium, w.held);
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
        if body.loco.water_drag.to_bits() != medium.drag.to_bits() {
            body.loco.water_drag = medium.drag;
        }
    }
}

/// What the running effects on a body's sheet make of it in the water.
#[derive(Clone, Copy)]
struct Spelled {
    /// A Water Walking effect runs, whatever its magnitude (a no-magnitude effect carries none to sum).
    walks: bool,
    /// The stroke share ([`speed_scale`]).
    stroke: f32,
}

/// Sheets written since the last look, parked ones too.
type NewSheets = (Changed<Effects>, Allow<Disabled>);

/// The sheets' effects a body's Water Walking and Swift Swim are read from (module docs). Each system that has one keeps its own list
/// of the sheets with such an effect, brought up to date as it starts ([`Self::renew`]), so it knows what it would have read.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct BodyEffects<'w, 's> {
    effects: Query<'w, 's, &'static Effects>,
    players: Query<'w, 's, (&'static PlayerCharacter, &'static Effects)>,
    children: Query<'w, 's, &'static Children>,
    walk: Res<'w, WaterWalkEffect>,
    speed: Res<'w, SwimSpeedSettings>,
    /// The parked ones too, here and in `changed`: coming back with their place is no change of theirs.
    all: Query<'w, 's, (Entity, &'static Effects), Allow<Disabled>>,
    changed: Query<'w, 's, (Entity, &'static Effects), NewSheets>,
    /// The sheets with a running Water Walking or Swift Swim.
    spelled: Local<'s, EntityHashSet>,
    #[cfg(test)]
    looked: Option<Res<'w, crowd_tests::Looked>>,
}

impl BodyEffects<'_, '_> {
    /// Takes the sheets that changed since the last run into the list (all of them when the effects' keys may have changed), and the
    /// gone out of it.
    fn renew(&mut self) {
        let (walk, swift) = (&self.walk.0, &self.speed.swift_swim);
        let spelled = |fx: &Effects| fx.active.sources().iter().flat_map(|s| &s.effects).any(|a| a.phase == Phase::Running && (a.effect == *walk || a.effect == *swift));
        if self.walk.is_changed() || self.speed.is_changed() {
            self.spelled.clear();
            self.spelled.extend(self.all.iter().filter(|(_, fx)| spelled(fx)).map(|(e, _)| e));
            return;
        }
        for (e, fx) in &self.changed {
            if spelled(fx) {
                self.spelled.insert(e);
            } else {
                self.spelled.remove(&e);
            }
        }
        if !self.spelled.is_empty() {
            self.spelled.retain(|e| self.all.contains(*e));
        }
    }

    /// Body `e`'s sheet (`player`: the player's body).
    fn sheet(&self, e: Entity, player: bool) -> Option<&Effects> {
        if player {
            self.players.iter().find(|(p, _)| p.key == HOST_KEY).map(|(_, fx)| fx)
        } else {
            std::iter::once(e).chain(self.children.get(e).into_iter().flat_map(RelationshipTarget::iter)).find_map(|f| self.effects.get(f).ok())
        }
    }

    /// What runs on body `e`'s sheet.
    fn of(&self, e: Entity, player: bool) -> Spelled {
        let nobody = self.spelled.is_empty();
        #[cfg(test)]
        let nobody = crowd_tests::looks(self.looked.as_deref(), nobody);
        let sheet = if nobody { None } else { self.sheet(e, player) };
        let walks = |fx: &Effects| fx.active.sources().iter().flat_map(|s| &s.effects).any(|a| a.phase == Phase::Running && a.effect == self.walk.0);
        Spelled {
            walks: sheet.is_some_and(walks),
            stroke: speed_scale(self.speed.base, sheet.map_or(0.0, |fx| fx.active.magnitude(&self.speed.swift_swim, None))),
        }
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
