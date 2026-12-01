//! The game's relation hook (`AI21c`; `mw_ai::relations`): who is owner, guard, faction-mate or stranger
//! to a concern, for the concern rules the notice step reads.
//!
//! - **Install**: [`add`] puts [`MwRelations`] in `sf_ai_bevy`'s [`AiRelations`] (replacing the framework's
//!   owner-or-stranger default).
//! - **Snapshot**: [`record_ties`], `FixedUpdate` before [`AiDiscoverySystems`], reads each newly spawned AI
//!   actor's NPC record (the leveled pick it shows, as `crate::door_openers::Opener::of`) into the hook:
//!   its class (guard) and faction. A creature or a recipe character has no tie (a stranger to everything
//!   it does not own).

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use mw_ai::relations::{ActorTie, MwRelations};
use sf_ai_bevy::{AiActor, AiDiscoverySystems, AiRelations};
use sf_character_bevy::Character;
use sf_records::RecordDb;
use tes3::esp::Npc;

use crate::walkers::WalkerContent;

/// Installs the game's hook and its snapshot system.
pub fn add(app: &mut App) {
    app.insert_resource(AiRelations(Box::new(MwRelations::default())));
    app.add_systems(FixedUpdate, record_ties.before(AiDiscoverySystems));
}

/// The tie an NPC character's record gives (module docs); `None`: not an NPC record.
#[must_use]
pub fn tie_of(db: &RecordDb, character: &Character) -> Option<ActorTie> {
    let Character::Record { id, .. } = character else { return None };
    let picked = mw_actors::leveled_pick(db, id).map(|(_, picked)| picked);
    db.get::<Npc>(picked.as_ref().unwrap_or(id)).map(|npc| ActorTie::of(&npc.class, &npc.faction))
}

/// Newly spawned AI actors, or ones whose character changed.
type Spawned = Or<(Added<AiActor>, Changed<Character>)>;

/// `FixedUpdate`: each newly spawned AI actor's tie into the hook (module docs).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn record_ties(
    content: Option<Res<WalkerContent>>,
    mut relations: ResMut<AiRelations>,
    spawned: Query<(&AiActor, &Character), Spawned>,
) {
    let Some(content) = content else { return };
    if spawned.is_empty() {
        return;
    }
    let Some(hook) = relations.hook_mut::<MwRelations>() else { return };
    for (actor, character) in &spawned {
        if let Some(tie) = tie_of(&content.db, character) {
            hook.set(actor.0, tie);
        }
    }
}
