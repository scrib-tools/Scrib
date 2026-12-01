//! Bevy-free melee combat core (`docs/specs/combat.md`): moveset sheets compiled into
//! `sf_action` move rules and a combat move table, fighters and vitals, hit and hurt volumes with
//! sub-stepped weapon sweeps, the contact order, the [`CombatRules`] seam with the modern
//! [`StandardRules`], reaction tiers and hit-stop, and a sparring partner's strike schedule
//! ([`SparSchedule`], C2a), and the NPC attack token pools ([`tokens`], C6a) and move picker ([`npc`], C6b; combat-npc.md).
//!
//! Slice C1a. The feel layer (this crate and `sf_action`) owns timing and never computes damage;
//! rules decide numbers; content supplies sheets, clips and stats. Per fixed tick, a host runs
//! [`gate`] into `Sense::refused`, `sf_action::step`, its mover, then [`step`].
//!
//! Values (regen 45/s, x0.5 guarding, five sweep sub-steps, hit-stop curve) follow the spec, whose
//! research cites the MIT ELDEN-RING-Combat-Rewrite reference (`docs/research/combat/`); no code
//! is ported from it.

// Geometry reads best with its textbook names (a, b, p, q, s, t).
#![allow(clippy::many_single_char_names)]

mod aim;
pub mod difficulty;
pub mod feel;
pub mod hud;
mod fighter;
mod hitstop;
pub mod lint;
pub mod item_use;
pub mod load;
mod lock;
pub mod npc;
pub mod npc_react;
mod packet;
pub mod poise;
mod react;
mod rules;
mod shape;
mod sheet;
mod spar;
mod step;
pub mod tokens;

pub use aim::{SoftAimInput, soft_aim_axis, soft_aim_wanted, update_soft_aim};
pub use feel::{FeelPatch, FeelTuning, HitFeel, HitFeelDef, HitFeelRowDef, HitFeelTable, Rumble};
pub use fighter::{Defense, FightState, Fighter, Offense, Pool, SwingState, Vitals};
pub use hitstop::{HitStop, ticks};
pub use item_use::{UseRun, UseTuning};
pub use load::LoadTiers;
pub use lock::{LockEvent, LockInput, lock_key, update_lock};
pub use packet::{BUILDUPS, BuildupPacket, DAMAGE_TYPES, DEALT_CAP, DamagePacket, DamageSplit, DamageType, Dealt, SplitFixes, StatusId, add_capped, packet_sum};
pub use poise::{PoiseResult, PoiseSpec, PoiseTuning, escalate};
pub use react::{ReactionTable, Side, Tier};
pub use rules::{CombatRules, Contact, DefenderState, Outcome, PoolDelta, RegenState, StandardRules, Swing, SwingPlan, roll};
pub use shape::{HurtShape, SWEEP_STEPS, WeaponShape, closest_on_segment, closest_points, segment_distance};
pub use sheet::{
    At, CompiledSheet, Costs, Defaults, GuardDef, GuardSpec, HitDef, HitMask, HitRow, HitStopDef, MaskDef, MoveDef, MoveSpec, MoveTable, Movesets, REACTION_FREE, ReactionDef, SheetDef, SheetError, UseItemDef,
    SlotSpan, WeaponDef, WindowDef, compile, load,
};
pub use spar::SparSchedule;
pub use step::{Body, CombatCtx, CombatEvent, CombatOutput, GuardResult, HOSTILE_RANGE, SocketSource, SocketTracks, Unit, gate, step};
