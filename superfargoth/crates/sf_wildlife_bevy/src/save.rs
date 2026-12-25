//! `sf/wildlife`: who is missing from the herds. Wire it with `add_save_section(wildlife_section())` and `on_load_reset(forget_wildlife)`.

use bevy_ecs::prelude::*;
use sf_save_bevy::SaveSection;
use sf_save_bevy::sections::key;
use sf_wildlife::losses::Losses;

use crate::{Herds, WildlifeLosses};

// tunables: const (format version)
const SAVE_VERSION: u32 = 1;
// tunables: const (an ordering slot among the section orders: nothing here refers to another section)
const ORDER: i32 = 370;

/// A world whose herds miss nobody writes no section.
#[must_use]
pub fn wildlife_section() -> SaveSection {
    SaveSection::value::<Losses, _, _>(
        key("wildlife"),
        SAVE_VERSION,
        |w: &World| w.get_resource::<WildlifeLosses>().map(|l| l.0.clone()).filter(|l| !l.is_empty()),
        |w: &mut World, losses| {
            if let Some(mut l) = w.get_resource_mut::<WildlifeLosses>() {
                l.0 = losses;
            }
        },
    )
    .order(ORDER)
}

/// Before a load or a new game: nobody is missing, and the herds that stand come anew.
pub fn forget_wildlife(w: &mut World) {
    if let Some(mut l) = w.get_resource_mut::<WildlifeLosses>() {
        l.0 = Losses::default();
    }
    if let Some(mut herds) = w.get_resource_mut::<Herds>() {
        herds.stale = true;
    }
}
