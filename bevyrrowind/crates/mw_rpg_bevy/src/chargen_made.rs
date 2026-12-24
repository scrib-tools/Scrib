//! A class of one's own (`docs/specs/chargen-classic.md`): a `CLAS` record made in play ([`crate::created`]), so whoever
//! reads classes reads it, and the save holds it in `sf/records`, which loads before the player it belongs to.
//!
//! - **While creating** it is no record: the pick is [`DRAFT`], and what needs the record reads a copy of the stats with it
//!   in ([`with_class`]).
//! - **When the character is taken** ([`become_new`]) the record is made and the character names it. In a new game that is
//!   after the baseline, which empties the list of made records.
//!
//! Ported from `OpenMW` @ `00c983a732bc910914db6693f82f9d4a0664ba89` (GPL-3.0), `apps/openmw/mwgui/charactercreation.cpp`
//! `CharacterCreation::selectCreatedClass`: playable, no services.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use sf_records::{RecordDb, RecordId, SourceId};
use tes3::esp::Class;

use crate::chargen::PlayerIdentity;
use crate::stats::MwStats;

/// The id a class has until its record is made: in the picks, never in a save.
pub const DRAFT: &str = "draft:class";

/// The kind of a class ([`crate::created::get_or_create`]) and its word in the id.
const CLASS: (&str, &str) = ("CLAS", "class");

/// `stats` with `class` as the record [`DRAFT`]. Nobody else sees it.
#[must_use]
pub fn with_class(stats: &MwStats, class: &Class) -> MwStats {
    let mut db = RecordDb::over(stats.db.clone());
    let content: Vec<SourceId> = (0u32..).zip(stats.db.sources()).map(|(n, _)| SourceId(n)).collect();
    let source = db.add_source("draft", &content);
    if let Err(e) = db.define(source, RecordId::new(DRAFT), Class { id: DRAFT.into(), ..class.clone() }) {
        bevy_log::warn!("chargen: a class of one's own can't be shown: {e}");
        return stats.clone();
    }
    MwStats { db: Arc::new(db), ..stats.clone() }
}

/// The living player `key` becomes the new character `identity` ([`crate::stats::apply_identity`]); where it names
/// [`DRAFT`], `made` is the class and becomes a record first.
pub fn become_new(world: &mut World, key: sf_rpg::PlayerKey, mut identity: PlayerIdentity, made: Option<&Class>) -> Result<(), String> {
    if let Some(class) = made.filter(|_| identity.class == RecordId::new(DRAFT)) {
        identity.class = crate::created::get_or_create(world, CLASS.0, CLASS.1, class).map_err(|e| e.to_string())?;
    }
    crate::stats::apply_identity(world, key, identity)
}
