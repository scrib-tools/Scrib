//! Which hostile an actor fights now (ai-combat.md "Target choice", `AI15a`). The host lists the engageable
//! hostiles (awareness Searching or Alerted) with their distance and reach; each scores
//! `threat_term x dist_term x reach_term x keep`, the best becomes the target only when it beats the current one by
//! `switch_margin`. Ties: the lower target. Threat ordering beats nearest or weakest ordering (Tremblay and
//! Dragert, FDG 2014); the same rules for any target, player or NPC.

use super::CombatConfig;
use crate::perception::PerceptTarget;

/// One engageable hostile as the host sees it this check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetCandidate {
    pub target: PerceptTarget,
    /// Distance to it (m; path length when known).
    pub dist_m: f32,
    /// A full path (or a 3D mover's route) reaches it.
    pub reachable: bool,
    /// Its [`Hostile::threat`](super::Hostile::threat).
    pub threat: f32,
}

/// The target an actor fights, and since when (perception tick).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CombatTarget {
    pub target: PerceptTarget,
    pub since_tick: u64,
}

/// A candidate's score (module docs); `current` adds the keep bonus.
#[must_use]
pub fn target_score(c: &TargetCandidate, current: bool, cfg: &CombatConfig) -> f32 {
    let w = cfg.threat_w.clamp(0.0, 1.0);
    let threat = if c.threat.is_finite() { c.threat.clamp(0.0, 1.0) } else { 0.0 };
    let threat_term = (1.0 - w) + w * threat;
    let frac = if cfg.target_max_m > 0.0 && c.dist_m.is_finite() { (c.dist_m / cfg.target_max_m).clamp(0.0, 1.0) } else { 1.0 };
    let dist_term = 1.0 - (1.0 - cfg.dist_floor.clamp(0.0, 1.0)) * frac;
    let reach_term = if c.reachable { 1.0 } else { cfg.unreachable_mul };
    let keep = if current { 1.0 + cfg.keep_bonus } else { 1.0 };
    threat_term * dist_term * reach_term * keep
}

/// The target to fight among `candidates` given the `current` one, at perception tick `now` (module docs); `None`
/// when there is no candidate.
#[must_use]
pub fn choose_target(candidates: &[TargetCandidate], current: Option<CombatTarget>, now: u64, cfg: &CombatConfig) -> Option<CombatTarget> {
    let mut best: Option<(f32, PerceptTarget)> = None;
    let mut current_score = None;
    for c in candidates {
        let is_current = current.is_some_and(|t| t.target == c.target);
        let s = target_score(c, is_current, cfg);
        if is_current {
            current_score = Some(s);
        }
        let better = match best {
            None => true,
            Some((bs, bt)) => s > bs || (s.total_cmp(&bs).is_eq() && c.target < bt),
        };
        if better {
            best = Some((s, c.target));
        }
    }
    let (best_score, best_target) = best?;
    match (current, current_score) {
        (Some(cur), Some(cs)) if best_target != cur.target && best_score <= cs + cfg.switch_margin => Some(cur),
        (Some(cur), _) if best_target == cur.target => Some(cur),
        _ => Some(CombatTarget { target: best_target, since_tick: now }),
    }
}
