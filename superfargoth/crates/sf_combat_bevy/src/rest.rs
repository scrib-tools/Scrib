//! When nobody fights, locks on, shoots or is struck, the systems for it do not run: one condition per group, asked before the
//! group's first system. A message counts for as long as it exists, so a group reads it on the tick it did before.
//!
//! The gate and the step always run: they keep every [`Combatant`]'s pools, timers and last pose.

use bevy_ecs::prelude::*;
use bevy_input::gamepad::Gamepad;
use sf_action::LockRequest;
use sf_action_bevy::{ActionCharacter, HeldStop, LockAim, Operated, PlayerControls, SoftAim};
use sf_camera_bevy::LockOn;

use crate::bars::{BossBar, EnemyBars};
use crate::marker::LockMarkerShown;
use crate::npc::{NpcBrain, NpcEngage, TokenLedger};
use crate::npc_shot::Launcher;
use crate::projectile::{ClearProjectiles, LaunchProjectile, ProjectileTargets};
use crate::shot_line::ShotLine;
use crate::{Combatant, HitLanded, LockOwner};

/// The fight brains and their token book ([`fights_awake`]).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FightStage;

/// An engaged fighter, one whose body another owner takes, a token held or asked for, or a hit (read by whoever fights next).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn fights_awake(
    ledger: Res<TokenLedger>,
    hits: Res<Messages<HitLanded>>,
    engaged: Query<(), (With<NpcEngage>, With<ActionCharacter>)>,
    taken: Query<(), (With<NpcBrain>, With<ActionCharacter>, With<Operated>)>,
) -> bool {
    !(ledger.idle() && hits.is_empty() && engaged.is_empty() && taken.is_empty())
}

type Owner = (&'static ActionCharacter, &'static LockOwner, Option<&'static Combatant>, Option<&'static LockAim>, Option<&'static SoftAim>, Option<&'static HeldStop>, Has<LockOn>);

/// An owner with a lock, a press, an offer or a swing, or one that still carries what they left.
pub(crate) fn locks_awake(owners: Query<Owner>) -> bool {
    owners.iter().any(|(c, owner, combatant, aim, soft, stop, framed)| {
        c.state.lock.is_some()
            || c.command.lock_request != LockRequest::None
            || owner.timers.offered.is_some()
            || combatant.is_some_and(|k| k.fight.swing.is_some())
            || aim.is_some_and(|a| a.0.is_some())
            || soft.is_some_and(|s| s.0.is_some())
            || stop.is_some_and(|s| s.0.is_some())
            || framed
    })
}

/// A blow landed.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn struck(hits: Res<Messages<HitLanded>>) -> bool {
    !hits.is_empty()
}

/// Somebody swings.
pub(crate) fn swinging(fighters: Query<&Combatant>) -> bool {
    fighters.iter().any(|c| c.fight.swing.is_some())
}

/// Something that can rumble.
pub(crate) fn rumbles(gamepads: Query<(), With<Gamepad>>) -> bool {
    !gamepads.is_empty()
}

/// A launch, or a word to end every flight.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn launches_awake(launches: Res<Messages<LaunchProjectile>>, clears: Res<Messages<ClearProjectiles>>) -> bool {
    !(launches.is_empty() && clears.is_empty())
}

/// A shooter with a target, a line somebody still has, or bodies the host listed.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn lines_awake(others: Res<ProjectileTargets>, shooters: Query<&NpcEngage, With<Launcher>>, lines: Query<(), With<ShotLine>>) -> bool {
    !(others.extra.is_empty() && others.skip.is_empty() && lines.is_empty()) || shooters.iter().any(|e| e.target.is_some())
}

/// A bar that is shown, or what brings one up: a hit, a player's lock or swing aim, a boss engaged.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn bars_awake(
    bars: Res<EnemyBars>,
    hits: Res<Messages<HitLanded>>,
    players: Query<(&Combatant, Has<LockOn>), With<PlayerControls>>,
    bosses: Query<&BossBar>,
) -> bool {
    bars_shown(&bars)
        || !hits.is_empty()
        || players.iter().any(|(k, locked)| locked || k.fight.swing.as_ref().is_some_and(|s| s.aim.is_some()))
        || bosses.iter().any(|b| b.engaged)
}

fn bars_shown(bars: &EnemyBars) -> bool {
    bars.target.is_some() || bars.boss.is_some()
}

/// A bar to draw, or one to hide.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn bars_drawn(bars: Res<EnemyBars>) -> bool {
    bars_shown(&bars) || bars.is_changed()
}

/// A lock to mark, or a marker to hide.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn marker_awake(shown: Res<LockMarkerShown>, locks: Query<(), With<LockOn>>) -> bool {
    shown.0 || !locks.is_empty()
}
