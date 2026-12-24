//! Breath and drowning (SW-8, `swimming.md` "Breath and drowning"): each fixed tick, every awake,
//! non-flying [`Mover`] and every [`ActionBody`] that is the player or an NPC and is in the water asks the CPU water
//! query whether its capsule is submerged and runs the pure breath rule (`sf_water::breath`, SW-7).
//! Who is in the water is [`crate::swim::InWater`], this tick's: nobody else can be submerged, whatever `swim.breath.submerged_fraction`
//! says (`breath::submerged` asks for a depth over 0). With nobody there and nobody holding a [`Breath`] nothing runs
//! ([`anybody_in_water`]).
//! A body gets a [`Breath`] the first tick it is submerged and loses it once its breath is full again
//! out of the water, so the query stays small. Damage goes to the body's sheet as one
//! [`StatCommand`] per tick (`PoolAdjust` on the table's health role, clamped at 0 as `OpenMW`'s
//! `health.setCurrent`, `apps/openmw/mwmechanics/actors.cpp:1035-1037` @4337f4cd), before
//! `StatSystems::Apply`, so it lands the same tick.
//!
//! - **Who drowns:** `OpenMW` runs `updateDrowning` only for `isNpc()` actors (`actors.cpp:1663-1667`;
//!   the player is one): a body drowns when it is the player's or carries (itself or a child, the
//!   dressed character) an `NPC_` record [`Character`]. Creatures and bodies with no record never do.
//! - **The sheet:** the player's is the [`PlayerCharacter`]'s ([`HOST_KEY`]); anyone else's is on the
//!   body or a child (as `mw_player_bevy::vitals` links combatants).
//! - **Water breathing:** the sheet's [`Effects`] sum of running `WaterBreathing` magnitude `> 0`
//!   (`actors.cpp:1015`).
//! - **Knocked out:** no knockout state exists yet, so the rule's `knocked_out_in_water` is always
//!   false here; the combat lane's knockout feeds it when it lands.
//! - **Game settings:** `fHoldBreathTime` -> `swim.breath.hold_s`, `fSuffocationDamage` ->
//!   `swim.breath.damage_per_s`, `1 / fSwimHeightScale` -> `swim.breath.submerged_fraction`, on the
//!   `Mod` layer when the records have them (the pattern of [`crate::swim`]).

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::relationship::RelationshipTarget;
use bevy_time::Time;
use mw_actors::NPC_KIND;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use sf_action_bevy::ActionBody;
use sf_character_bevy::Character;
use sf_controller_bevy::{ControllerSystems, Dormant, Mover, MoverMode};
use sf_effects_bevy::Effects;
use sf_effects_bevy::sf_effects::EffectKey;
use sf_stats_bevy::sf_stats::{CauseKind, Role, StatIdx, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatSystems, StatTableRes, Stats};
use sf_tunables_bevy::{SetBy, Tunables, TunablesAppExt};
use sf_water::WaterQuery;
use sf_water::breath::{self, BreathInput, BreathParams, DAMAGE_PER_S, HOLD_S, REFILL_S, SUBMERGED_FRACTION};
/// The breath rule's tunables (`swim.breath.*`), for the app's tunables catalog.
pub use sf_water::breath::TUNABLES;
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use crate::swim::InWater;
use crate::water::Water;

#[cfg(test)]
#[path = "breath_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "breath_crowd_tests.rs"]
mod crowd_tests;

/// The breath rule's settings, bound live from the `swim.breath.*` tunables, and the effect that
/// stops drowning.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct BreathSettings {
    pub params: BreathParams,
    /// `WaterBreathing`'s effect key (`mw_effects`).
    pub water_breathing: EffectKey,
}

impl Default for BreathSettings {
    fn default() -> Self {
        let water_breathing = mw_effects::effect_index("WaterBreathing").and_then(mw_effects::effect_key).expect("WaterBreathing is in the MGEF table");
        Self { params: BreathParams::default(), water_breathing }
    }
}

/// On a body that is under water or still refilling: its breath (`sf_water::breath::Breath`'s
/// seconds left, and the hold they count from), in `mw_game_core` so the HUD reads it (SW-9).
/// Removed once full out of the water.
pub use mw_game_core::breath::Breath;

/// The breath game settings, when the records have them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BreathGmsts {
    /// `fHoldBreathTime`, seconds.
    pub hold_s: Option<f32>,
    /// `fSuffocationDamage`, health per second.
    pub damage_per_s: Option<f32>,
    /// `fSwimHeightScale` (the submerged share is its inverse).
    pub swim_height_scale: Option<f32>,
}

/// Registers and binds the `swim.breath.*` tunables, applies the game settings ([`set_game_settings`]),
/// and adds [`breathe`] after the swim systems, before `StatSystems::Apply`, and before the movers go on from where
/// [`InWater`] found them.
pub(crate) fn add(app: &mut App, gmsts: BreathGmsts) {
    type S = BreathSettings;
    app.init_resource::<S>();
    let _hold = app.add_tunable(&HOLD_S).bind_resource(|s: &mut S, v| s.params.hold_s = v);
    let _refill = app.add_tunable(&REFILL_S).bind_resource(|s: &mut S, v| s.params.refill_s = v);
    let _damage = app.add_tunable(&DAMAGE_PER_S).bind_resource(|s: &mut S, v| s.params.damage_per_s = v);
    let _fraction = app.add_tunable(&SUBMERGED_FRACTION).bind_resource(|s: &mut S, v| s.params.submerged_fraction = v);
    set_game_settings(&mut app.world_mut().resource_mut::<Tunables>(), gmsts);
    app.add_systems(
        FixedUpdate,
        breathe
            .after(crate::swim::swim)
            .after(crate::swim::swim_bodies)
            .before(ControllerSystems::Step)
            .before(StatSystems::Apply)
            .run_if(anybody_in_water),
    );
}

/// The game settings as what the content says of the `swim.breath.*` tunables: a mod's line stands above them.
pub(crate) fn set_game_settings(tunables: &mut Tunables, gmsts: BreathGmsts) {
    use crate::shadow_tunables::set_layer;
    // Clamped to each def's range (a modded setting out of range would panic the store).
    if let Some(hold) = gmsts.hold_s {
        set_layer(tunables, &HOLD_S, hold.clamp(1.0, 600.0), SetBy::Content, "fHoldBreathTime");
    }
    if let Some(damage) = gmsts.damage_per_s {
        set_layer(tunables, &DAMAGE_PER_S, damage.clamp(0.0, 100.0), SetBy::Content, "fSuffocationDamage");
    }
    if let Some(scale) = gmsts.swim_height_scale.filter(|s| *s > 0.0) {
        set_layer(tunables, &SUBMERGED_FRACTION, (1.0 / scale).clamp(0.5, 1.5), SetBy::Content, "1 / fSwimHeightScale");
    }
}

/// Who a body's drowning hits: its sheet's owner and whether it breathes water.
struct Drowner {
    owner: StatOwner,
    water_breathing: bool,
}

/// The sheets, characters and hierarchy a body's [`Drowner`] is found through.
#[derive(bevy_ecs::system::SystemParam)]
struct Drowners<'w, 's> {
    sheets: Query<'w, 's, (&'static Stats, Option<&'static Effects>)>,
    players: Query<'w, 's, (&'static PlayerCharacter, &'static Stats, Option<&'static Effects>)>,
    characters: Query<'w, 's, &'static Character>,
    children: Query<'w, 's, &'static Children>,
}

impl Drowners<'_, '_> {
    /// `e` itself and its children.
    fn family(&self, e: Entity) -> impl Iterator<Item = Entity> + '_ {
        std::iter::once(e).chain(self.children.get(e).into_iter().flat_map(RelationshipTarget::iter))
    }

    /// An `NPC_` record character on `e` or a child.
    fn is_npc(&self, e: Entity) -> bool {
        self.family(e).any(|f| matches!(self.characters.get(f), Ok(Character::Record { kind, .. }) if kind.eq_ignore_ascii_case(NPC_KIND)))
    }

    /// The drowner of body `e` (`player`: the player's body), `None` for a creature, a body with no
    /// record or no sheet.
    fn of(&self, e: Entity, player: bool, water_breathing: &EffectKey) -> Option<Drowner> {
        let (stats, effects) = if player {
            self.players.iter().find(|(p, ..)| p.key == HOST_KEY).map(|(_, s, fx)| (s, fx))?
        } else {
            if !self.is_npc(e) {
                return None;
            }
            self.family(e).find_map(|f| self.sheets.get(f).ok())?
        };
        let water_breathing = effects.is_some_and(|fx| fx.active.magnitude(water_breathing, None) > 0.0);
        Some(Drowner { owner: stats.owner, water_breathing })
    }
}

/// The breath this tick of a body that is submerged or holds one: the new [`Breath`] (`None` = remove) and the damage.
fn tick_one(p: &BreathParams, submerged: bool, held: Option<&Breath>, water_breathing: bool, dt: f32) -> (Option<Breath>, f32) {
    let mut b = held.map_or_else(|| breath::Breath::full(p), |h| breath::Breath { left_s: h.left_s });
    let input = BreathInput { submerged, water_breathing, knocked_out_in_water: false };
    let damage = breath::step(&mut b, input, p, dt);
    let keep = submerged || !b.is_full(p);
    (keep.then_some(Breath { left_s: b.left_s, hold_s: p.hold_s }), damage)
}

/// Somebody [`breathe`] reaches is in the water or still holds a [`Breath`]. Without [`InWater`] (no swim rule) everybody may be.
type Holding = (With<Breath>, Or<(With<ActionBody>, (With<Mover>, Without<Dormant>))>);

#[allow(clippy::needless_pass_by_value)] // system parameters
fn anybody_in_water(in_water: Option<Res<InWater>>, holders: Query<(), Holding>) -> bool {
    in_water.is_none_or(|w| !w.0.is_empty()) || !holders.is_empty()
}

/// The breath rule on every drowning body in the water or holding a [`Breath`] (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn breathe(
    mut commands: Commands,
    water: Res<Water>,
    active: Res<ActiveWorldspace>,
    settings: Res<BreathSettings>,
    table: Option<Res<StatTableRes>>,
    time: Res<Time>,
    mut exterior: Local<Option<WorldspaceId>>,
    drowners: Drowners,
    in_water: Option<Res<InWater>>,
    holders: Query<Entity, Holding>,
    mut movers: Query<(Entity, &Mover, Option<&mut Breath>), (Without<Dormant>, Without<ActionBody>)>,
    mut bodies: Query<(Entity, &ActionBody, Has<PlayerBody>, Option<&mut Breath>)>,
    mut out: MessageWriter<StatCommand>,
) {
    let Some(health) = table.and_then(|t| t.0.role(Role::Health)) else { return };
    let ws = crate::swim::worldspace(&active, &mut exterior);
    let dt = time.delta_secs();
    let p = &settings.params;
    let who: Vec<Entity> = match &in_water {
        Some(w) => w.0.iter().copied().chain(holders.iter().filter(|e| !w.0.contains(e))).collect(),
        None => movers.iter().map(|(e, ..)| e).chain(bodies.iter().map(|(e, ..)| e)).collect(),
    };
    for e in who {
        let (loco, params, player, held) = if let Ok((_, m, b)) = movers.get_mut(e) {
            (&m.loco, &m.params, false, b)
        } else if let Ok((_, a, player, b)) = bodies.get_mut(e) {
            (&a.loco, &a.params, player, b)
        } else {
            continue; // gone or put to sleep since
        };
        if matches!(loco.mode, MoverMode::Fly { .. }) {
            continue;
        }
        let immersion = water.world.immersion(ws, crate::swim::capsule(loco.position, params));
        let submerged = breath::submerged(&immersion, params.height, p);
        if held.is_none() && !submerged {
            continue;
        }
        let Some(who) = drowners.of(e, player, &settings.water_breathing) else { continue };
        let (next, damage) = tick_one(p, submerged, held.as_deref(), who.water_breathing, dt);
        match (next, held) {
            (Some(b), Some(mut h)) => {
                if *h != b {
                    *h = b;
                }
            }
            (Some(b), None) => {
                commands.entity(e).try_insert(b);
            }
            (None, Some(_)) => {
                commands.entity(e).try_remove::<Breath>();
            }
            (None, None) => {}
        }
        if damage > 0.0 {
            out.write(damage_command(who.owner, health, damage));
        }
    }
}

/// `damage` off `owner`'s health pool, clamped at 0.
fn damage_command(owner: StatOwner, health: StatIdx, damage: f32) -> StatCommand {
    StatCommand::new(owner, CauseKind::Rules, vec![StatOp::PoolAdjust { pool: health, delta: -damage, below_zero: false, above_max: false }])
}
