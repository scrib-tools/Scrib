//! Bodies the player can aim at that no streamed placement owns (BG-240): a level's own objects that name an interaction
//! def (`sf_level_bevy::points`). Whoever puts such a body in the world lists it here with what the prompt needs; the
//! focus ray reads this before the streamed placements, so nothing else (scripts, saves) ever sees a made-up placement.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use sf_physics::BodyId;
use sf_ui_bevy::UiLocalizer;
use sf_world::{PlacementId, WorldspaceId};

/// One such body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusBody {
    /// The placement id its def is indexed under.
    pub placement: PlacementId,
    /// The def's record id: what the prompt calls its record, and where its name's text key comes from ([`name_key`]).
    pub record: String,
    /// Its name where the locale has none.
    pub fallback: String,
}

/// The bodies by worldspace and id (module docs).
#[derive(Resource, Clone, Debug, Default)]
pub struct FocusBodies(HashMap<WorldspaceId, HashMap<BodyId, FocusBody>>, HashMap<WorldspaceId, Vec<FocusBody>>);

impl FocusBodies {
    pub fn insert(&mut self, worldspace: &WorldspaceId, body: BodyId, what: FocusBody) {
        self.0.entry(worldspace.clone()).or_default().insert(body, what);
    }

    /// `what` has no body in the physics world: the ray meets a shape of its own (a mount's).
    pub fn insert_loose(&mut self, worldspace: &WorldspaceId, what: FocusBody) {
        self.1.entry(worldspace.clone()).or_default().push(what);
    }

    #[must_use]
    pub fn get(&self, worldspace: &WorldspaceId, body: BodyId) -> Option<&FocusBody> {
        self.0.get(worldspace)?.get(&body)
    }

    /// The body, or the thing without one, listed for `placement`.
    #[must_use]
    pub fn of(&self, worldspace: &WorldspaceId, placement: PlacementId) -> Option<&FocusBody> {
        let bodies = self.0.get(worldspace).into_iter().flat_map(HashMap::values);
        bodies.chain(self.1.get(worldspace).into_iter().flatten()).find(|b| b.placement == placement)
    }

    /// The level is gone, its bodies with it.
    pub fn clear(&mut self) {
        self.0.clear();
        self.1.clear();
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.values().map(HashMap::len).sum::<usize>() + self.1.values().map(Vec::len).sum::<usize>()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The text key of an object's name, from its def's record id: `touch/bell` is `object-touch-bell`.
#[must_use]
pub fn name_key(record: &str) -> String {
    let word: String = record.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    format!("object-{word}")
}

/// What the prompt calls `body`.
#[must_use]
pub fn name(body: &FocusBody, localizer: Option<&UiLocalizer>) -> String {
    crate::hud::localized(localizer, &name_key(&body.record), &body.fallback)
}
