//! Word gets round, the engine's (`sf_ai_bevy::memory`): the death of a creature whose record names a `deed` is a deed of the
//! player who killed it. People who saw it remember, and tell those they stand with. What they say of it is `talk.rs`.

use std::collections::BTreeMap;

use bevy::prelude::*;
use sf_action_bevy::ActionBody;
use sf_ai::memory::{Deed, FACT_KIND_KIND, FactKinds};
use sf_ai_bevy::memory::today;
use sf_ai_bevy::{AiActor, AiDeedDone, AiMemory, AiMemoryPlugin, AiMemorySettings, AiMingles, AiNewsTold, AiObserver, AiStands};
use sf_combat_bevy::{CombatSystems, CombatantDied};
use sf_coords::WorldPos;
use sf_ids::{ActorKey, GameClock};
use sf_physics_bevy::Physics;
use sf_records::{RecordDb, RecordId};
use sf_rpg::PlayerKey;
use sf_rpg::exchange::ChatCue;
use sf_rpg::recall::FactRef;
use sf_rpg::rules::DialogueTick;

use crate::fight::Placed;
use crate::foes::EYES;
use crate::people::Standing;
use crate::{Creature, Player};

/// Needs the engine's sight (`foes::add`).
pub(crate) fn add(app: &mut App, records: &RecordDb) {
    app.insert_resource(AiMemory::from_db(records))
        .add_plugins(AiMemoryPlugin::<Physics>::default())
        .add_systems(FixedUpdate, report.after(CombatSystems::Apply));
}

/// The kinds of deed there are.
///
/// # Errors
/// A kind does not read, or a creature's `deed` is none of them.
pub(crate) fn deeds(records: &RecordDb, creatures: &BTreeMap<RecordId, Creature>) -> Result<FactKinds, String> {
    let (kinds, refused) = FactKinds::from_db(records);
    if let Some(line) = refused.into_iter().next() {
        return Err(line);
    }
    let missing = creatures.iter().find_map(|(id, c)| c.deed.as_ref().filter(|d| kinds.get(d).is_none()).map(|d| (id, d)));
    missing.map_or(Ok(kinds), |(id, deed)| Err(format!("{id}: no `{FACT_KIND_KIND}` is `{deed}`")))
}

/// What makes a person see and tell.
pub(crate) fn wits(key: ActorKey, (radius, height): (f32, f32), feet: WorldPos, facing: Quat) -> impl Bundle {
    (AiActor(key), AiObserver { eye_m: EYES * height }, stands(feet, facing, radius), AiMingles)
}

/// A figure's face is at +z, and so is the mover's yaw 0.
pub(crate) fn stands(feet: WorldPos, facing: Quat, radius: f32) -> AiStands {
    AiStands { feet, yaw: facing.to_euler(EulerRot::YXZ).0, radius }
}

type Turned = (With<Standing>, Changed<Transform>);

/// They look where they turned to.
pub(crate) fn follow(mut people: Query<(&Transform, &mut AiStands), Turned>) {
    for (at, mut body) in &mut people {
        *body = stands(body.feet, at.rotation, body.radius);
    }
}

fn report(mut deaths: MessageReader<CombatantDied>, fallen: Query<(&Creature, &Placed, &ActionBody)>, players: Query<(), With<Player>>, mut done: MessageWriter<AiDeedDone>) {
    for death in deaths.read().filter(|d| d.killer.is_some_and(|k| players.contains(k))) {
        let Ok((creature, placed, body)) = fallen.get(death.who) else { continue };
        let Some(kind) = creature.deed.clone() else { continue };
        let deed = Deed { kind, subject: ActorKey::player(PlayerKey(1)), about: Some(ActorKey(placed.0.0)), place: None, value: 1 };
        done.write(AiDeedDone { deed, at: body.loco.position });
    }
}

/// What people remember, for the lines.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Word<'w, 's> {
    memory: Res<'w, AiMemory>,
    settings: Res<'w, AiMemorySettings>,
    clock: Option<Res<'w, GameClock>>,
    people: Query<'w, 's, &'static Standing>,
}

impl Word<'_, '_> {
    /// `None` while people remember nothing (`ai.memory.enabled`).
    pub(crate) fn recall(&self) -> Option<sf_ai::memory::Recall<'_>> {
        self.memory.recall(&self.settings, today(self.clock.as_deref()))
    }

    /// The teller says it aloud to the one who learned of it.
    pub(crate) fn cue(&self, told: &AiNewsTold, tick: DialogueTick) -> Option<ChatCue> {
        told.cue(&self.memory, &self.settings, today(self.clock.as_deref()), tick)
    }

    /// From whom `key` has it.
    pub(crate) fn teller(&self, key: ActorKey, fact: FactRef) -> Option<ActorKey> {
        let recall = self.recall()?;
        recall.store.known(key, &recall.rules).into_iter().find(|k| k.fact.0 == fact.0)?.heard_from
    }

    /// Who `key` is.
    pub(crate) fn who(&self, key: ActorKey) -> Option<&Standing> {
        self.people.iter().find(|p| p.placement.0 == key.0)
    }
}
