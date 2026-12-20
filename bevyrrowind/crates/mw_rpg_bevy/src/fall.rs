//! Fall damage and the Acrobatics fall use (stats S9, `docs/bugs.md` BG-341): the player's landing
//! after a long fall costs health and, when the fall was not too hard, trains Acrobatics.
//!
//! - **Height**: the action layer's fall height on the landing tick (`sf_action`
//!   `BodyMemory::fall_height`, metres: the descent of the airtime, reset by leaving the ground or
//!   swimming, so a fall into water never lands) in game units (`mw_world::convert::UNIT_METERS_F64`).
//! - **Rule** (`mw_stats::fall_outcome`, `OpenMW` `ca5e2576` `character.cpp:282-312` and 2244-2276):
//!   the GMSTs `fFallDamageDistanceMin`, `fFallDistanceBase/Mult`, `fFallAcroBase/Mult` from the
//!   content (`MwGmst`), the sheet's modified Acrobatics, its fatigue term and the running Jump
//!   effect's magnitude. The health loss is a `PoolAdjust` (never below 0: a deadly fall depletes
//!   health, the vitals glue's death signal); the use is `Acrobatics_Fall`, kind 1.
//! - Player only, as `OpenMW`'s use (its damage hits any actor: NPC falls are `docs/bugs.md`). The
//!   knockdown of a fall too hard for the skill is not built (`docs/bugs.md`): it is logged.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_log::debug;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use sf_action_bevy::{ActionCharacter, ActionSystems, EventKind};
use sf_effects_bevy::Effects;
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatSystems, Stats};

use crate::stats::MwStats;

/// `Acrobatics_Fall`, a SKIL use kind (`components/esm3/loadskil.hpp:66`).
// tunables: const (record format fact)
pub const ACROBATICS_FALL: u8 = 1;

/// The Jump effect's MGEF index (`ESM::MagicEffect::Jump`).
// tunables: const (record format fact)
const JUMP_EFFECT: usize = 9;

pub fn add(app: &mut App) {
    app.add_systems(FixedUpdate, player_falls.after(ActionSystems::Step).before(StatSystems::Apply));
}

/// The ops of the host player's landing after `height_m` metres of fall (module docs): empty for a
/// short fall.
#[must_use]
pub fn fall_ops(stats: &MwStats, sheet: &Stats, fx: Option<&Effects>, height_m: f32) -> Vec<StatOp> {
    let table = &stats.table.table;
    let view = sheet.sheet.view(table);
    let acrobatics = table.find("acrobatics");
    let skill = acrobatics.map_or(0.0, |s| view.modified(s));
    let fatigue = stats.table.idx.fatigue;
    let term = mw_stats::fatigue_term(&stats.gmst, view.current(fatigue), view.modified(fatigue));
    let jump = match (fx, mw_effects::effect_key(JUMP_EFFECT)) {
        (Some(fx), Some(key)) => fx.active.magnitude(&key, None),
        _ => 0.0,
    };
    #[allow(clippy::cast_possible_truncation)] // a fall height
    let height = (f64::from(height_m) / mw_world::convert::UNIT_METERS_F64) as f32;
    let o = mw_stats::fall_outcome(&stats.gmst, height, skill, jump, term);
    let mut ops = Vec::new();
    if o.health_lost > 0.0 {
        ops.push(StatOp::PoolAdjust { pool: stats.table.idx.health, delta: -o.health_lost, below_zero: false, above_max: false });
    }
    if o.knocked_down {
        debug!("fall of {height:.0} units: knocked down (not built)");
    }
    if let (true, Some(skill)) = (o.acrobatics_use, acrobatics) {
        ops.push(StatOp::UseSkill { skill, use_kind: ACROBATICS_FALL, scale: 1.0 });
    }
    ops
}

/// Each landing of the player's body (once per stepped tick) into [`fall_ops`] on its sheet.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn player_falls(
    bodies: Query<&ActionCharacter, With<PlayerBody>>,
    players: Query<(&PlayerCharacter, &Stats, Option<&Effects>)>,
    stats: Option<Res<MwStats>>,
    mut seen: Local<Option<u32>>,
    mut out: MessageWriter<StatCommand>,
) {
    let Some(stats) = stats else { return };
    for c in &bodies {
        // A tick that stepped nothing still holds the last output.
        if seen.replace(c.output.tick.0) == Some(c.output.tick.0) || !c.output.events.iter().any(|e| e.kind == EventKind::Land) {
            continue;
        }
        let Some((_, sheet, fx)) = players.iter().find(|(p, ..)| p.key == HOST_KEY) else { continue };
        let ops = fall_ops(&stats, sheet, fx, c.state.body.fall_height);
        if !ops.is_empty() {
            out.write(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Rules, ops));
        }
    }
}

#[cfg(test)]
#[path = "fall_tests.rs"]
mod tests;
