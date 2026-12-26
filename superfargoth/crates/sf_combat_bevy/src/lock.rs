//! Lock-on shell (combat.md "Lock-on and camera", C1c part 1): the lock press, the candidates
//! and their line of sight, `sf_combat::update_lock` per tick, and the mirrors.
//!
//! - **Input.** [`LockOnAction`] on a local player's `PlayerControls` context (the host binds it;
//!   [`spawn_lock_action`]): a press requests `LockRequest::Toggle` from the player's sampler, at
//!   frame rate in `ActionSystems::Gather`.
//! - **Tick.** [`CombatSystems::Lock`] (after `ActionSystems::Command`, before the step): every
//!   [`LockOwner`] gets its candidates, the other [`Lockable`] action characters that aren't dead
//!   (stable id `TargetId(CharacterId)`, aim point `Lockable::aim_height` above the feet), with
//!   line of sight from its eye by a thin sphere cast through the ground probe `G` (statics and
//!   terrain; characters are not in it). `ActionState::lock` is the truth; [`LockAim`] carries the
//!   target to `Sense::lock_target` (Clip `Turn` windows aim at it), `LockOn` on the owner mirrors
//!   it for the camera's framing (third person only), and a press with nothing to lock recentres
//!   the camera that follows the owner.
//! - Locked locomotion faces the target and strafes (C1c-2, `sf_action`'s step through
//!   `LockAim`); the dot on the target is [`crate::marker`].
//! - **Soft aim** (C4 part, camera.md "First person"): in the same pass, an owner whose attack
//!   swing is inside its acquire window (`sf_combat::soft_aim_wanted`) picks the nearest
//!   candidate in `LockConfig::soft`'s reach and cone around its aim axis (the view in first
//!   person, else the stick or facing) with line of sight, cast only for candidates in reach;
//!   [`SoftAim`] carries it to `Sense::soft_target` (the attack's `Turn` windows aim at it).
//! - **First person** (`Command::face_view`): no hard lock; a held one breaks, presses do nothing.
//! - Not yet: switching by a stick flick (C4; `LockRequest::Next` already switches). It must ignore the stick while the
//!   camera's zoom button is held (`sf_camera_bevy::CameraZoomHold`): the stick zooms then.

use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Plugin, RunFixedMainLoop};
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::*;
use bevy_math::Vec3;
use sf_action::{LockRequest, MovesetKey, RuleKey, TICK_HZ, TargetId};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, HeldStop, LockAim, PlayerControls, PlayerInput, SoftAim};
pub use sf_camera::{BreakReason, LockParams, LockTimers, SoftAimParams};
use sf_camera::{Candidate, acquire};
pub use sf_camera_bevy::{LockOn, Lockable};
use sf_camera_bevy::PlayerCamera;
use sf_combat::{HurtShape, LockEvent, LockInput, SoftAimInput, soft_aim_axis, soft_aim_wanted, update_lock, update_soft_aim};
use sf_controller::{GroundProbe, ProbeQuery};
use sf_coords::WorldPos;

use crate::npc::BladeSweeps;
use crate::{CombatData, CombatSystems, Combatant};

/// A character that owns a lock-on (local players; AI later). Its target is `ActionState::lock`.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
#[require(LockAim, SoftAim, HeldStop, HeldReach)]
pub struct LockOwner {
    pub timers: LockTimers,
    /// The last event that changed the lock (HUD, sounds, tests).
    pub last: Option<LockEvent>,
}

/// What an owner's swings reach with the weapon in its hand, measured as it swings (behind [`HeldStop`]).
#[derive(Component, Clone, Debug, Default)]
pub struct HeldReach(BladeSweeps);

impl HeldReach {
    /// How far `k`'s move `mov` reaches a body `foe` with the weapon in its hand, m.
    fn lands(&mut self, data: &CombatData, k: &Combatant, mov: RuleKey, (hurt, rig): Body) -> Option<f32> {
        self.0.refresh(data, data.movesets.sheets.get(&k.fighter.moveset)?, mov, (k.fighter.weapon, hurt, rig));
        self.0.of(mov)
    }
}

/// The body a blade meets: its hurt shape, and the moveset whose rig its limbs are.
type Body = (HurtShape, MovesetKey);

/// Somebody who can be locked on: its entity, id and aim point, whether it fights somebody (or has no combat side to say
/// so), and its body.
type LockTarget = (Entity, TargetId, WorldPos, bool, Option<Body>);

/// Lock-on tuning.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LockConfig {
    pub params: LockParams,
    /// The owner's eye above its feet: range, angle and line of sight are measured from it, m.
    pub eye_height: f32,
    /// Radius of the line-of-sight cast (a thin sphere: a fence post doesn't break the lock), m.
    pub los_radius: f32,
    /// The attacks' soft aim without a lock (content tuning; R6 §5 defaults).
    pub soft: SoftAimParams,
    /// A swing's step ends this far inside what the held blade reaches (`combat.step.reach_inset_m`), m.
    pub step_inset: f32,
}

impl Default for LockConfig {
    fn default() -> Self {
        Self { params: LockParams::default(), eye_height: 1.5, los_radius: 0.1, soft: SoftAimParams::default(), step_inset: sf_combat::lock::STEP_INSET_M.default_value() }
    }
}

/// Lock on / release (a button on the player's `PlayerControls` context).
#[derive(InputAction)]
#[action_output(bool)]
pub struct LockOnAction;

/// Spawns the unbound [`LockOnAction`] on `context` (an entity with `PlayerControls`); the host
/// binds it, as `sf_action_bevy::spawn_player_actions`' actions.
pub fn spawn_lock_action(commands: &mut Commands, context: Entity) -> Entity {
    commands.spawn((ActionOf::<PlayerControls>::new(context), Action::<LockOnAction>::new())).id()
}

/// The lock-on with the ground probe `G` for line of sight (the one `sf_action_bevy` uses). Needs
/// `SfActionPlugin`, `ActionInputPlugin` and a combat plugin (it orders against
/// [`CombatSystems`]).
pub struct SfLockOnPlugin<G> {
    _ground: PhantomData<fn() -> G>,
}

impl<G> Default for SfLockOnPlugin<G> {
    fn default() -> Self {
        Self { _ground: PhantomData }
    }
}

impl<G: GroundProbe + Resource> Plugin for SfLockOnPlugin<G> {
    fn build(&self, app: &mut App) {
        crate::tuning::add(app);
        app.init_resource::<LockConfig>()
            .configure_sets(FixedUpdate, CombatSystems::Lock.after(ActionSystems::Command).before(ActionSystems::Step))
            .add_systems(RunFixedMainLoop, gather.in_set(ActionSystems::Gather))
            .add_systems(FixedUpdate, update_locks::<G>.in_set(CombatSystems::Lock).run_if(crate::rest::locks_awake));
    }
}

/// Frame rate: a lock press into its player's sampler (kept until the next tick samples it).
fn gather(presses: Query<(&ActionOf<PlayerControls>, &ActionEvents), With<Action<LockOnAction>>>, mut players: Query<&mut PlayerInput>) {
    for (of, events) in &presses {
        if events.contains(ActionEvents::START)
            && let Ok(mut input) = players.get_mut(**of)
        {
            input.sampler.request_lock(LockRequest::Toggle);
        }
    }
}

/// Unobstructed from `eye` to `aim` (no probe: always).
fn line_of_sight(probe: Option<&dyn GroundProbe>, eye: WorldPos, aim: WorldPos, radius: f32) -> bool {
    let Some(probe) = probe else { return true };
    let d = eye.delta_f32(aim);
    let len = d.length();
    len < 1e-3 || probe.probe_one(ProbeQuery::sphere(eye, d / len, (len - radius).max(0.0), radius)).is_none()
}

type LockQuery = (
    Entity,
    &'static mut ActionCharacter,
    &'static ActionBody,
    Option<&'static Lockable>,
    Option<&'static mut Combatant>,
    Option<&'static mut LockOwner>,
    Option<&'static mut LockAim>,
    Option<&'static mut SoftAim>,
    Option<(&'static mut HeldStop, &'static mut HeldReach)>,
    Option<&'static LockOn>,
);

/// Where `body` is aimed at: its height of aim over the feet, or the middle of the body where it lies.
fn aim_point(body: &ActionBody, lockable: Lockable, who: Option<&Combatant>) -> WorldPos {
    match who.filter(|k| k.lying.is_some()) {
        Some(k) => k.place(body).0.offset(k.hurt().core(Vec3::ZERO, k.place(body).1)),
        None => body.loco.position.offset(Vec3::Y * lockable.aim_height),
    }
}

/// [`aim_point`] from the drawn root, which stays behind while physics holds the body: what the marker and the bar go by.
pub(crate) fn aim_over_root(body: Option<&ActionBody>, lockable: Lockable, who: Option<&Combatant>) -> Vec3 {
    match body.filter(|_| who.is_some_and(|k| k.lying.is_some())) {
        Some(body) => body.loco.position.delta_f32(aim_point(body, lockable, who)),
        None => Vec3::Y * lockable.aim_height,
    }
}

/// One tick of every owner's lock (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn update_locks<G: GroundProbe + Resource>(
    mut commands: Commands,
    config: Res<LockConfig>,
    data: Option<Res<CombatData>>,
    ground: Option<Res<G>>,
    mut cameras: Query<&mut PlayerCamera>,
    mut characters: Query<LockQuery>,
) {
    #[allow(clippy::cast_precision_loss)]
    let dt = 1.0 / TICK_HZ as f32;
    let probe = ground.as_deref().map(|g| g as &dyn GroundProbe);
    let targets: Vec<LockTarget> = characters
        .iter()
        .filter_map(|(e, c, body, lockable, combatant, ..)| {
            let lockable = lockable?;
            (!combatant.is_some_and(|k| k.fighter.dead()))
                .then(|| (e, TargetId(c.id.0), aim_point(body, *lockable, combatant), combatant.is_none_or(|k| k.fighter.hostile), combatant.map(|k| (k.fighter.hurt, k.fighter.moveset))))
        })
        .collect();
    let mut candidates = Vec::with_capacity(targets.len());
    for (e, mut c, body, _, mut combatant, owner, aim, soft, held, lock_on) in &mut characters {
        let Some(mut owner) = owner else { continue };
        let c = &mut *c;
        let request = c.command.lock_request;
        let face_view = c.command.face_view;
        // Idle (no lock, no press, no re-offer pending): nothing to sense.
        if c.state.lock.is_some() || (request != LockRequest::None && !face_view) || owner.timers.offered.is_some() {
            let eye = body.loco.position.offset(Vec3::Y * config.eye_height);
            // Held without a press: only the target's own line of sight matters.
            let all = c.state.lock.is_none() || request != LockRequest::None;
            candidates.clear();
            candidates.extend(targets.iter().filter(|t| t.0 != e).map(|&(_, id, pos, ..)| Candidate {
                id,
                pos,
                los: (all || c.state.lock == Some(id)) && line_of_sight(probe, eye, pos, config.los_radius),
            }));
            // A press picks among those who fight; a bystander only when none of them is in view.
            if c.state.lock.is_none() && request == LockRequest::Toggle {
                let fights = |c: &Candidate<TargetId>| targets.iter().any(|t| t.1 == c.id && t.3);
                let foes: Vec<_> = candidates.iter().filter(|c| fights(c)).copied().collect();
                if acquire(eye, c.command.view.yaw, &foes, &config.params).is_some() {
                    candidates = foes;
                }
            }
            let input = LockInput {
                request,
                origin: eye,
                view_yaw: c.command.view.yaw,
                candidates: &candidates,
                traversing: c.state.warp.is_some() || body.loco.traversing,
                grounded: body.loco.grounded.is_some(),
                face_view,
            };
            let event = update_lock(&mut c.state.lock, &mut owner.timers, &input, &config.params, dt);
            if event != LockEvent::Kept {
                owner.last = Some(event);
            }
            if event == LockEvent::Recentre {
                cameras.iter_mut().filter(|cam| cam.follow == e).for_each(|mut cam| cam.recentre());
            }
        }
        let target = c.state.lock.and_then(|id| targets.iter().find(|t| t.1 == id));
        let soft_foe = combatant.as_mut().and_then(|k| {
            let eye = body.loco.position.offset(Vec3::Y * config.eye_height);
            let p = &config.soft;
            if soft_aim_wanted(&k.fight, &c.state, p) && c.state.lock.is_none() {
                // Line of sight only for the few in reach (the cone is checked by the pick).
                candidates.clear();
                // Never a bystander: a swing at a foe must not bend to somebody who only stands there.
                candidates.extend(targets.iter().filter(|t| t.0 != e && t.3).filter_map(|&(_, id, pos, ..)| {
                    let d = eye.delta_f32(pos);
                    (Vec3::new(d.x, 0.0, d.z).length() <= p.reach).then(|| Candidate { id, pos, los: line_of_sight(probe, eye, pos, config.los_radius) })
                }));
            } else {
                candidates.clear();
            }
            let input = SoftAimInput {
                origin: eye,
                axis_yaw: soft_aim_axis(&c.command, body.loco.motion.yaw, c.params.deadzone),
                candidates: &candidates,
                locked: c.state.lock.is_some(),
            };
            let id = update_soft_aim(&mut k.fight, &c.state, &input, p)?;
            targets.iter().find(|t| t.1 == id)
        });
        let soft_target = soft_foe.map(|t| body.loco.position.delta_f32(t.2));
        if let Some((mut stop, mut reach)) = held {
            let foe = target.or(soft_foe).and_then(|t| t.4);
            let lands = data.as_deref().zip(combatant.as_deref()).zip(foe).and_then(|((data, k), foe)| reach.lands(data, k, c.state.mov, foe));
            stop.set_if_neq(HeldStop(lands.map(|m| m - config.step_inset)));
        }
        if let Some(mut soft) = soft
            && soft.0 != soft_target
        {
            soft.0 = soft_target;
        }
        if let Some(mut aim) = aim {
            let to = target.map(|t| body.loco.position.delta_f32(t.2));
            if aim.0 != to {
                aim.0 = to;
            }
        }
        let framed = target.map(|t| t.0);
        if lock_on.map(|l| l.0) != framed {
            match framed {
                Some(t) => commands.entity(e).insert(LockOn(t)),
                None => commands.entity(e).remove::<LockOn>(),
            };
        }
    }
}
