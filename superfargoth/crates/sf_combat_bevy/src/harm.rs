//! Health lost to something that is no fighter: the water, an animal's bite.

use sf_action::Forced;
use sf_action_bevy::ActionCharacter;
use sf_combat::{Side, Tier};

use crate::{CombatData, Combatant};

/// Takes `amount` off `who`; true if they die of it, falling as after a blow from the front. The caller tells it
/// ([`crate::CombatantDied`]). A host whose stats own the health wants it between [`crate::CombatSystems::Stats`] and `Step`.
pub fn lose_health(data: &CombatData, who: &mut Combatant, character: &mut ActionCharacter, amount: f32) -> bool {
    let fighter = &mut who.fighter;
    if fighter.dead() {
        return false;
    }
    fighter.vitals.health.cur = (fighter.vitals.health.cur - amount).max(0.0);
    if !fighter.dead() {
        return false;
    }
    let death = data.movesets.sheets.get(&fighter.moveset).and_then(|s| s.reactions.lookup(Tier::Death, Side::Front));
    character.state.forced = death.map(|rule| Forced { rule, side: Side::Front as u8 });
    true
}
