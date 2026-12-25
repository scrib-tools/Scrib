//! The engine's own combat rules as the resource [`crate::SfCombatPlugin`] runs on, for a game without rules of its own.

use bevy_ecs::prelude::*;
use sf_action::ActionClass;
use sf_combat::{CombatRules, Contact, Fighter, Outcome, PoolDelta, RegenState, StandardRules, Swing, SwingPlan};

/// [`StandardRules`] as a resource: `SfCombatPlugin::<StandardCombat>`.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct StandardCombat(pub StandardRules);

impl CombatRules for StandardCombat {
    fn begin_swing(&self, swing: &Swing<'_>) -> SwingPlan {
        self.0.begin_swing(swing)
    }
    fn resolve_contact(&self, contact: &Contact, attacker: &Fighter, defender: &Fighter) -> Outcome {
        self.0.resolve_contact(contact, attacker, defender)
    }
    fn can_start(&self, who: &Fighter, class: ActionClass) -> bool {
        self.0.can_start(who, class)
    }
    fn cost(&self, who: &Fighter, paid: sf_combat::Paid, base: f32, strength: f32) -> PoolDelta {
        self.0.cost(who, paid, base, strength)
    }
    fn regen(&self, who: &Fighter, state: RegenState) -> PoolDelta {
        self.0.regen(who, state)
    }
}
