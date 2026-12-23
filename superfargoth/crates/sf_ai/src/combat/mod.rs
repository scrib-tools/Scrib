//! Combat AI core (`AI15`; ai-combat.md): who an actor will fight and why ([`hostility`]), and which of them it
//! fights now ([`target`]). Bevy-free and combat-free: what to press is the combat crate's (C6); the shell
//! (`sf_ai_bevy`) feeds hits, sightings and distances and binds [`CombatConfig`] from the `ai.combat.*` tunables;
//! [`drive`] has the combat and flee drives' inputs and the combat root's method (`AI15b`).

pub mod drive;
pub mod hostility;
pub mod target;

pub use drive::{
    COMBAT_DRIVE, COMBAT_TARGET_INPUT, COMBAT_WILLING_INPUT, CombatInputs, CombatMethod, FLEE_DRIVE, MORALE_FLEE_INPUT, combat_method,
    engageable,
};
pub use hostility::{AttackAnswer, Hostile, HostileReason, Hostilities, answer_attack};
pub use target::{CombatTarget, TargetCandidate, choose_target, target_score};

/// The `ai.combat.*` values the core reads (ai-combat.md "Tunables"); the shell rebuilds it from the store.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombatConfig {
    /// Hostile entries kept per actor; the weakest is evicted past it.
    pub max_hostile: u32,
    /// A hostile unseen this long (s) is forgotten.
    pub forget_s: f32,
    /// Threat half-life (s).
    pub threat_half_s: f32,
    /// Weight of threat in the target score (0..1).
    pub threat_w: f32,
    /// Distance (m) where the distance term reaches its floor.
    pub target_max_m: f32,
    /// The distance term at `target_max_m` and beyond (0..1).
    pub dist_floor: f32,
    /// Score factor for a target with no path.
    pub unreachable_mul: f32,
    /// Stickiness bonus of the current target.
    pub keep_bonus: f32,
    /// A new target must beat the current one's score by this.
    pub switch_margin: f32,
    /// Target re-score period (s); a lost or dropped target re-scores at once.
    pub retarget_s: f32,
    /// Beyond the ring by more than this (m): approach; inside: stand (a fighter: combat's picker).
    pub engage_m: f32,
    /// Wait (s) facing the target after an approach found no path, before trying again.
    pub reposition_wait_s: f32,
    /// The approach goal moves this far (m) before the path is planned again.
    pub chase_replan_m: f32,
    /// How often (s) a fighter looks whether its target can be walked straight to.
    pub chase_look_s: f32,
    /// How far (m) a fighter goes from a target it has no way to.
    pub unreachable_back_m: f32,
}

impl Default for CombatConfig {
    fn default() -> Self {
        Self {
            // tunables: const (default of ai.combat.max_hostile, bound in sf_ai_bevy::combat)
            max_hostile: 8,
            // tunables: const (default of ai.combat.forget_s, bound in sf_ai_bevy::combat)
            forget_s: 60.0,
            // tunables: const (default of ai.combat.threat_half_s, bound in sf_ai_bevy::combat)
            threat_half_s: 20.0,
            // tunables: const (default of ai.combat.threat_w, bound in sf_ai_bevy::combat)
            threat_w: 0.5,
            // tunables: const (default of ai.combat.target_max_m, bound in sf_ai_bevy::combat)
            target_max_m: 40.0,
            // tunables: const (default of ai.combat.dist_floor, bound in sf_ai_bevy::combat)
            dist_floor: 0.2,
            // tunables: const (default of ai.combat.unreachable_mul, bound in sf_ai_bevy::combat)
            unreachable_mul: 0.3,
            // tunables: const (default of ai.combat.keep_bonus, bound in sf_ai_bevy::combat)
            keep_bonus: 0.25,
            // tunables: const (default of ai.combat.switch_margin, bound in sf_ai_bevy::combat)
            switch_margin: 0.15,
            // tunables: const (default of ai.combat.retarget_s, bound in sf_ai_bevy::combat)
            retarget_s: 1.0,
            // tunables: const (default of ai.combat.engage_m, bound in sf_ai_bevy::combat)
            engage_m: 1.0,
            // tunables: const (default of ai.combat.reposition_wait_s, bound in sf_ai_bevy::combat)
            reposition_wait_s: 3.0,
            // tunables: const (default of ai.combat.chase_replan_m, bound in sf_ai_bevy::combat)
            chase_replan_m: 1.0,
            // tunables: const (default of ai.combat.chase_look_s, bound in sf_ai_bevy::combat)
            chase_look_s: 0.25,
            // tunables: const (default of ai.combat.unreachable_back_m, bound in sf_ai_bevy::combat)
            unreachable_back_m: 12.0,
        }
    }
}
