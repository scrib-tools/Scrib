//! Where the content places the actors that keep a post: an `AI_W` of distance 0, or none (a schedule then keeps them at
//! their placement, [`crate::schedules`]). The post's yaw comes from here, whatever pose a save or an unload left the body in.

use std::collections::HashMap;

use mw_world::convert::world_transform;
use mw_world::ids::{placement_id, worldspace_of};
use sf_ai::ActorKey;
use sf_coords::WorldTransform;
use sf_records::{RecordDb, RecordId, SourceId};
use sf_world::WorldspaceId;
use tes3::esp::{Cell, Creature, Npc};

use crate::wander::Wander;

/// The placements, by actor key (the placement id), with their worldspace. Built once at load.
#[derive(Clone, Debug, Default)]
pub struct PlacedActors(HashMap<ActorKey, (WorldspaceId, WorldTransform)>);

impl PlacedActors {
    /// Over every cell's references (deleted ones skipped).
    #[must_use]
    pub fn build(db: &RecordDb) -> Self {
        let mut out = HashMap::new();
        for (_, cell) in db.iter::<Cell>() {
            for (&(source, refr_index), reference) in &cell.references {
                if reference.deleted == Some(true) {
                    continue;
                }
                let id = RecordId::new(&reference.id);
                let npc = db.get::<Npc>(&id).map(Wander::of_npc);
                let Some(wander) = npc.or_else(|| db.get::<Creature>(&id).map(Wander::of_creature)) else { continue };
                if wander.is_none_or(|w| w.distance <= 0.0) {
                    let key = ActorKey(placement_id(&db.source(SourceId(source)).name, refr_index).0);
                    let pose = world_transform(reference.translation, reference.rotation, reference.scale.unwrap_or(1.0));
                    out.insert(key, (worldspace_of(cell), pose));
                }
            }
        }
        Self(out)
    }

    #[must_use]
    pub fn get(&self, actor: ActorKey) -> Option<&(WorldspaceId, WorldTransform)> {
        self.0.get(&actor)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
