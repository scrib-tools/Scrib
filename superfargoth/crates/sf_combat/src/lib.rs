//! Bevy-free melee combat core (`docs/specs/combat.md`): moveset sheets compiled into
//! `sf_action` move rules and a combat move table, fighters and vitals, hit and hurt volumes with
//! sub-stepped weapon sweeps, the contact order, the [`CombatRules`] seam with the modern
//! [`StandardRules`], reaction tiers and hit-stop,
//! and the NPC attack token pools ([`tokens`], C6a) and move picker ([`npc`], C6b; combat-npc.md).
//!
//! Slice C1a. The feel layer (this crate and `sf_action`) owns timing and never computes damage;
//! rules decide numbers; content supplies sheets, clips and stats. Per fixed tick, a host runs
//! [`gate`] into `Sense::refused`, `sf_action::step`, its mover, then [`step`].
//!
//! Values (regen 45/s, x0.5 guarding, at least five sweep sub-steps, hit-stop curve) follow the spec, whose
//! research cites the MIT ELDEN-RING-Combat-Rewrite reference (`docs/research/combat/`); no code
//! is ported from it.

// Geometry reads best with its textbook names (a, b, p, q, s, t).
#![allow(clippy::many_single_char_names)]

pub mod aim;
pub mod area;
pub mod creature;
pub mod difficulty;
/// The tunables crate, for readers of this crate's `Def`s (the Bevy shell's `NpcTuning`).
pub use sf_tunables;
pub mod feel;
pub mod field;
pub mod flinch;
pub mod hud;
mod fighter;
mod hitstop;
pub mod lead;
pub mod lean;
pub mod lint;
pub mod item_use;
pub mod load;
pub mod lock;
pub mod lodge;
pub mod npc;
pub mod npc_react;
mod packet;
pub mod down;
pub mod poise;
pub mod projectile;
mod react;
pub mod ranged;
pub mod sounds;
pub mod rig;
mod rules;
mod shape;
mod sheet;
mod socket_path;
pub mod shot;
mod step;
pub mod stuck;
pub mod tokens;

pub use aim::{SoftAimInput, soft_aim_axis, soft_aim_wanted, update_soft_aim};
pub use feel::{FeelPatch, HIT_FEEL_KIND, FeelTuning, HitFeel, HitFeelDef, HitFeelRowDef, HitFeelTable, Rumble, ThudTuning};
pub use fighter::{Defense, FightState, Fighter, Offense, Pool, Probe, Reload, SwingState, Vitals};
pub use flinch::{Flinch, FlinchTuning};
pub use hitstop::{HitStop, ticks};
pub use item_use::{UseKind, UseRun, UseTuning};
pub use lean::{Lean, LeanDef, LeanRules, leaned};
pub use load::LoadTiers;
pub use lock::{LockEvent, LockInput, lock_key, update_lock};
pub use packet::{BUILDUPS, BuildupPacket, DAMAGE_TYPES, DEALT_CAP, DamagePacket, DamageSplit, DamageType, Dealt, SplitFixes, StatusId, add_capped, packet_sum};
pub use down::{Defence, DownTuning, Lying, laid, posed_limbs};
pub use poise::{PoiseResult, PoiseSpec, PoiseTuning, escalate};

/// Every tunable this crate declares (tunables spec "Compile time"): the game catalog lists it and
/// the combat host registers it (BG-126).
pub const ALL_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &shot::MIN_POINT, &shot::TRACE_MAX,
    &aim::REACH_M, &aim::CONE_DEG, &aim::WINDOW_S,
    &area::LOS, &area::LOS_LIFT_M, &area::MAX_CANDIDATES,
    &creature::LUNGE_M,
    &down::STRUCK, &down::STRUCK_PLAYER,
    &difficulty::WINDUP_RATE, &difficulty::PARRY_SCALE, &difficulty::PERFECT_DODGE_SCALE, &difficulty::BUFFER_EARLY_S, &difficulty::EARLY_BUFFER,
    &feel::STOP_SMALL, &feel::STOP_MEDIUM, &feel::STOP_LARGE, &feel::WEIGHT_LIGHT, &feel::WEIGHT_HEAVY, &feel::WEIGHT_UNARMED, &feel::GUARDED_SCALE, &feel::STOP_MAX, &feel::TRAUMA_SMALL, &feel::TRAUMA_MEDIUM, &feel::TRAUMA_LARGE, &feel::DEFENDER_SCALE, &feel::KICK_DEG, &feel::KICK_S, &feel::RUMBLE_STRONG, &feel::RUMBLE_WEAK, &feel::ENABLED, &feel::RUMBLE_S, &feel::RUMBLE_ON, &feel::THUD_STRONG, &feel::THUD_WEAK, &feel::THUD_S, &feel::THUD_FALL_MPS,
    &flinch::ENABLED, &flinch::IN_S, &flinch::OUT_S, &flinch::STRENGTH, &flinch::SWING_SHARE, &flinch::VIEW_DEG,
    &sounds::ENABLED, &sounds::SWING, &sounds::SWING_LEAD_S,
    &hud::TARGET_HOLD_S, &hud::TARGET_FADE_S, &hud::TARGET_ABOVE_M, &hud::TRAIL_DELAY_S, &hud::TRAIL_RATE, &hud::TAKEN_ENABLED, &hud::TAKEN_HOLD_S, &hud::TAKEN_FADE_S,
    &item_use::SPEND_ON_START,
    &lean::ENABLED, &lean::RATE, &lean::VIEW_PITCH, &lock::VIEW_BACK, &lock::STEP_INSET_M,
    &lead::LEAD_ITERS, &lead::LEAD_MIN_FRAC, &lead::SETTLE_S, &lead::LOST_HOLD_S, &lead::LOS_EVERY_TICKS, &lead::ALLY_CLEAR_M,
    &lint::LIGHT_S, &lint::HEAVY_S,
    &load::MEDIUM, &load::HEAVY, &load::OVER,
    &npc::MEMORY_LEN, &npc::REPEAT_MULT, &npc::PUNISH_MULT, &npc::PUNISH_SLOW_MULT, &npc::HABIT_DECAY_S, &npc::HABIT_MIN, &npc::RING_MARGIN_M, &npc::REACH_INSET_M, &npc::HEIGHT_REACH_M, &npc::BAND_MARGIN_M, &npc::DUELIST_STRAFE, &npc::TURN_LIMIT_DEG,
    &npc_react::DELAY_FLOOR_S, &npc_react::DELAY_MAX_S, &npc_react::PARRY_JITTER_MAX_S, &npc_react::PARRY_JITTER_MIN_S, &npc_react::SKILL_DEFAULT, &npc_react::AIM_BASE_DEG, &npc_react::AIM_PER_MPS_DEG, &npc_react::AIM_MAX_DEG,
    &projectile::MAX_LIVE,
    &lodge::MAX_LODGED, &lodge::MAX_LODGED_PER_BODY, &lodge::OFF_AXIS, &lodge::FLESH_M,
    &ranged::ENABLED, &ranged::HEIGHT_FRAC, &ranged::PROMOTE_WAIT_S, &ranged::GRAVITY_MULT, &ranged::STICK_ENABLED, &ranged::STICK_BODIES, &ranged::STICK_MOVERS, &ranged::STICK_MAX, &ranged::STICK_HANDOFF_S,
    &poise::PER_MV, &poise::REGEN_DELAY, &poise::REGEN_PER_S, &poise::BROKEN_S, &poise::KNOCKDOWN_OVERFLOW,
    &tokens::MELEE, &tokens::RANGED, &tokens::CHARGED, &tokens::MAX_CHAIN, &tokens::GRANT_TIMEOUT_S, &tokens::HOLD_MAX_S, &tokens::COOLDOWN_S, &tokens::STEAL_MARGIN, &tokens::W_DIST, &tokens::W_WAIT, &tokens::W_COUNTER, &tokens::WAIT_CAP_S,
];
pub use react::{ReactionTable, Side, Tier};
pub use rules::{CombatRules, Contact, DefenderState, Outcome, Paid, PoolDelta, RegenState, StandardRules, Swing, SwingPlan, roll, swing_luck};
pub use shape::{HurtLimb, HurtPose, HurtSet, HurtShape, PosedLimbs, SWEEP_REFINE, SWEEP_STEPS, SWEEP_STEPS_CAPACITY, WeaponShape, closest_on_segment, closest_points, refine_min, segment_distance, sweep_steps};
pub use sheet::{
    At, CompiledSheet, Costs, Defaults, DrawDef, DrawSpec, GuardDef, GuardSpec, HitDef, HitMask, HitRow, HitSource, HitStopDef, IncludeDef, MaskDef, MoveDef, MoveSpec, MoveTable, Movesets, REACTION_FREE, ReactionDef, SheetDef, SheetError, UseItemDef,
    SlotSpan, WeaponDef, WindowDef, compile, load,
};
pub use socket_path::PathPoint;
pub use shot::{Shot, ShotContact, ShotPower, shot_direction};
pub use step::{Body, CombatCtx, CombatEvent, CombatOutput, GuardResult, HOSTILE_RANGE, SocketSource, SocketTracks, Trail, Unit, WhiffReason, gate, hurt_pose, step};
