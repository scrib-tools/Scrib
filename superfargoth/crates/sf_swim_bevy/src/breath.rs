//! Breath and drowning (SW-8, `swimming.md` "Breath and drowning"): each fixed tick, every awake,
//! non-flying [`Mover`] and every [`ActionBody`] that [`Drowns`] and is in the water asks the CPU water
//! query whether its capsule is submerged and runs the pure breath rule (`sf_water::breath`, SW-7).
//! Who is in the water is [`InWater`], this tick's: nobody else can be submerged, whatever `swim.breath.submerged_fraction`
//! says (`breath::submerged` asks for a depth over 0). With nobody there and nobody holding a [`Breath`] nothing runs
//! ([`anybody_in_water`]).
//! A body gets a [`Breath`] the first tick it is submerged and loses it once its breath is full again
//! out of the water, so the query stays small. Damage is one [`Drowning`] per body and tick; [`harm`], which
//! runs only when there is one, turns it into a [`StatCommand`] on the body's sheet (`PoolAdjust` on the table's
//! health role, clamped at 0 as `OpenMW`'s `health.setCurrent`, `apps/openmw/mwmechanics/actors.cpp:1035-1037`
//! @4337f4cd), before `StatSystems::Apply`, so it lands the same tick.
//!
//! - **Who drowns:** a body that has, itself or on a child (a dressed character), the host's marker [`Drowns`]; nobody else ever does.
//! - **The harm:** the sheet is where [`SheetElsewhere`](crate::SheetElsewhere) says, else on the body or a child. A game that keeps
//!   health somewhere else reads [`Drowning`] itself: a body without a sheet has nothing here to lose.
//! - **Water breathing:** the sheet's [`Effects`] sum of running [`SwimEffects::breathes_water`] magnitude `> 0`
//!   (`actors.cpp:1015`).
//! - **Knocked out:** no knockout state exists yet, so the rule's `knocked_out_in_water` is always
//!   false here; the combat lane's knockout feeds it when it lands.

use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_time::Time;
use sf_action_bevy::ActionBody;
use sf_controller_bevy::{ControllerSystems, Dormant, Mover, MoverMode};
use sf_effects_bevy::Effects;
use sf_stats_bevy::sf_stats::{CauseKind, Role, StatIdx, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatSystems, StatTableRes, Stats};
use sf_tunables_bevy::TunablesAppExt;
use sf_water::breath::{self, BreathInput, BreathParams, DAMAGE_PER_S, HOLD_S, REFILL_S, SUBMERGED_FRACTION};
/// The breath rule's tunables (`swim.breath.*`), for the app's tunables catalog.
pub use sf_water::breath::TUNABLES;
use sf_world_bevy::ActiveWorldspace;

use crate::swim::{InWater, capsule};
use crate::{Bodies, SwimEffects, SwimSystems, SwimWater, immersion};

#[cfg(test)]
#[path = "breath_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "breath_crowd_tests.rs"]
mod crowd_tests;

/// The breath rule's settings, bound live from the `swim.breath.*` tunables.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct BreathSettings {
    pub params: BreathParams,
}

/// The host's marker on a body, or on a child of it, that needs air: without one it never drowns.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drowns;

/// On a body that is under water or still refilling: seconds of breath left, and the full hold
/// they count down from (`swim.breath.hold_s` when written). Removed once full out of the water. A HUD reads it (SW-9).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Breath {
    pub left_s: f32,
    pub hold_s: f32,
}

impl Breath {
    /// The share of a full breath left, `0..=1` (`1` for a zero hold).
    #[must_use]
    pub fn share(&self) -> f32 {
        if self.hold_s > 0.0 { (self.left_s / self.hold_s).clamp(0.0, 1.0) } else { 1.0 }
    }

    /// Less than a full breath left.
    #[must_use]
    pub fn is_short(&self) -> bool {
        self.left_s < self.hold_s
    }
}

/// A body out of breath under water lost this much health this tick, over 0 (`FixedUpdate`, [`SwimSystems::Breathe`]).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Drowning {
    pub body: Entity,
    pub damage: f32,
}

/// Breath in the host's water `W`: registers and binds the `swim.breath.*` tunables,
/// and adds the rule after the swim systems, before `StatSystems::Apply`, and before the movers go on from where
/// [`InWater`] found them. Works without [`SwimPlugin`](crate::SwimPlugin) (then everybody is asked), and without `SfStatsPlugin`
/// (then only [`Drowning`] tells of the harm). Needs `sf_tunables_bevy::TunablesPlugin`.
pub struct BreathPlugin<W: SwimWater>(PhantomData<W>);

impl<W: SwimWater> Default for BreathPlugin<W> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<W: SwimWater> Plugin for BreathPlugin<W> {
    fn build(&self, app: &mut App) {
        type S = BreathSettings;
        app.init_resource::<S>().init_resource::<SwimEffects>().add_message::<Drowning>().add_message::<StatCommand>();
        let _hold = app.add_tunable(&HOLD_S).bind_resource(|s: &mut S, v| s.params.hold_s = v);
        let _refill = app.add_tunable(&REFILL_S).bind_resource(|s: &mut S, v| s.params.refill_s = v);
        let _damage = app.add_tunable(&DAMAGE_PER_S).bind_resource(|s: &mut S, v| s.params.damage_per_s = v);
        let _fraction = app.add_tunable(&SUBMERGED_FRACTION).bind_resource(|s: &mut S, v| s.params.submerged_fraction = v);
        app.add_systems(
            FixedUpdate,
            (
                breathe::<W>
                    .in_set(SwimSystems::Breathe)
                    .after(SwimSystems::Swim)
                    .before(ControllerSystems::Step)
                    .before(StatSystems::Apply)
                    .run_if(anybody_in_water),
                // The harm asks nothing of the breaths that come and go: no wait for them.
                harm.after_ignore_deferred(SwimSystems::Breathe).before(StatSystems::Apply).run_if(on_message::<Drowning>),
            ),
        );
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

/// Who drowns, and what helps them, on the body, a child of it or its sheet.
#[derive(bevy_ecs::system::SystemParam)]
struct Drowners<'w, 's> {
    bodies: Bodies<'w, 's>,
    marked: Query<'w, 's, (), With<Drowns>>,
    effects: Query<'w, 's, &'static Effects>,
    keys: Res<'w, SwimEffects>,
}

impl Drowners<'_, '_> {
    fn drowns(&self, e: Entity) -> bool {
        self.bodies.family(e).any(|f| self.marked.contains(f))
    }

    fn breathes_water(&self, e: Entity) -> bool {
        let Some(key) = &self.keys.breathes_water else { return false };
        self.bodies.sheet(e, |f| self.effects.get(f).ok()).is_some_and(|fx| fx.active.magnitude(key, None) > 0.0)
    }
}

/// The breath rule on every drowning body in the water or holding a [`Breath`] (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn breathe<W: SwimWater>(
    mut commands: Commands,
    water: Res<W>,
    active: Res<ActiveWorldspace>,
    settings: Res<BreathSettings>,
    time: Res<Time>,
    drowners: Drowners,
    in_water: Option<Res<InWater>>,
    holders: Query<Entity, Holding>,
    mut movers: Query<(Entity, &Mover, Option<&mut Breath>), (Without<Dormant>, Without<ActionBody>)>,
    mut bodies: Query<(Entity, &ActionBody, Option<&mut Breath>)>,
    mut out: MessageWriter<Drowning>,
) {
    let (query, ws) = (water.query(), water.worldspace(&active));
    let dt = time.delta_secs();
    let p = &settings.params;
    let who: Vec<Entity> = match &in_water {
        Some(w) => w.0.iter().copied().chain(holders.iter().filter(|e| !w.0.contains(e))).collect(),
        None => movers.iter().map(|(e, ..)| e).chain(bodies.iter().map(|(e, ..)| e)).collect(),
    };
    for e in who {
        let (loco, params, held) = if let Ok((_, m, b)) = movers.get_mut(e) {
            (&m.loco, &m.params, b)
        } else if let Ok((_, a, b)) = bodies.get_mut(e) {
            (&a.loco, &a.params, b)
        } else {
            continue; // gone or put to sleep since
        };
        if matches!(loco.mode, MoverMode::Fly { .. }) {
            continue;
        }
        let immersion = immersion(query, ws, capsule(loco.position, params));
        let submerged = breath::submerged(&immersion, params.height, p);
        if held.is_none() && !submerged {
            continue;
        }
        if !drowners.drowns(e) {
            continue;
        }
        let (next, damage) = tick_one(p, submerged, held.as_deref(), drowners.breathes_water(e), dt);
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
            out.write(Drowning { body: e, damage });
        }
    }
}

/// Every [`Drowning`] off the health of the body's sheet (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn harm(mut drowning: MessageReader<Drowning>, table: Option<Res<StatTableRes>>, bodies: Bodies, sheets: Query<&Stats>, mut out: MessageWriter<StatCommand>) {
    let health = table.and_then(|t| t.0.role(Role::Health));
    for d in drowning.read() {
        let owner = bodies.sheet(d.body, |f| sheets.get(f).ok().map(|s| s.owner));
        if let Some((owner, health)) = owner.zip(health) {
            out.write(damage_command(owner, health, d.damage));
        }
    }
}

/// `damage` off `owner`'s health pool, clamped at 0.
fn damage_command(owner: StatOwner, health: StatIdx, damage: f32) -> StatCommand {
    StatCommand::new(owner, CauseKind::Rules, vec![StatOp::PoolAdjust { pool: health, delta: -damage, below_zero: false, above_max: false }])
}
