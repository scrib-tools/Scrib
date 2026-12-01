//! Combat AI core (`AI15`; ai-combat.md): who an actor will fight and why ([`hostility`]), and which of them it
//! fights now ([`target`]). Bevy-free and combat-free: what to press is the combat crate's (C6); the shell
//! (`sf_ai_bevy`) feeds hits, sightings and distances and binds [`CombatConfig`] from the `ai.combat.*` tunables.

pub mod hostility;
pub mod target;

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
}

impl Default for CombatConfig {
    fn default() -> Self {
        Self {
            // tunables: const (bound from ai.combat.max_hostile in sf_ai_bevy, AI15a2)
            max_hostile: 8,
            // tunables: const (bound from ai.combat.forget_s in sf_ai_bevy, AI15a2)
            forget_s: 60.0,
            // tunables: const (bound from ai.combat.threat_half_s in sf_ai_bevy, AI15a2)
            threat_half_s: 20.0,
            // tunables: const (bound from ai.combat.threat_w in sf_ai_bevy, AI15a2)
            threat_w: 0.5,
            // tunables: const (bound from ai.combat.target_max_m in sf_ai_bevy, AI15a2)
            target_max_m: 40.0,
            // tunables: const (bound from ai.combat.dist_floor in sf_ai_bevy, AI15a2)
            dist_floor: 0.2,
            // tunables: const (bound from ai.combat.unreachable_mul in sf_ai_bevy, AI15a2)
            unreachable_mul: 0.3,
            // tunables: const (bound from ai.combat.keep_bonus in sf_ai_bevy, AI15a2)
            keep_bonus: 0.25,
            // tunables: const (bound from ai.combat.switch_margin in sf_ai_bevy, AI15a2)
            switch_margin: 0.15,
        }
    }
}
