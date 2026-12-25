//! Records made in play (crafting.md "Created records", CR2): an item, spell or enchantment that no content file
//! holds. They live in the save's own list ([`RecordOverlay`], section `sf/records`) and are read like any other
//! record, through a small layer over the shared content ([`RecordDb::over`]).
//!
//! - **Make one:** [`get_or_create`]. The same value again is the same record, so equal items stack. Only records
//!   made in play are reused, never the content's (`OpenMW` `apps/openmw/mwmechanics/alchemy.cpp`
//!   `Alchemy::getRecord`, 4e718b5), so making something can't mint a quest item.
//! - **Who sees it:** everybody who reads [`ItemRecords`], [`Rpg::records`], the focus prompt's records
//!   (`mw_player_bevy::set_focus_records`), a fighter's weapon and armour (`mw_player_bevy::set_item_records`),
//!   what is held and worn on the body (`mw_actors_bevy::held::set_items`), the physics' weights
//!   (`mw_walkers_bevy::physics::set_item_records`), who the player is ([`MwStats`]: a class of their own) or [`LiveRecords`]:
//!   [`publish`] replaces them all. A spell is a source to
//!   learn and cast as well (`effects::show_made_spells`). The layer is built
//!   whole each time, so a load can't leave the last game's records behind. A host that keeps the content's own
//!   `Arc` from the start does not see them.
//! - **Change detection:** only [`Rpg`] counts as changed. The content did not change, so nothing that builds a
//!   table from [`ItemRecords`] or [`LiveRecords`] builds it again. The tables that must hold records made in play
//!   are built by `show`: the enchantments (`crate::worn::follow_records`) and what can be worn where ([`PcEquip`]).
//! - **Load and new game:** the save section calls [`replace`] with the save's list, empty when the save has none.
//!   A new game is the baseline's load.
//! - A record's own `id` field is stored empty: the id is not known before the record is stored, and it would make
//!   every value differ. Whoever reads the layer finds it filled with the record's id, as in a content record.

use std::sync::Arc;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_rpg::MwEquipRules;
use serde::Serialize;
use sf_effects_bevy::sf_effects::{SPELL_RECORD, SpellData};
use sf_records::{RecordDb, RecordId, SourceId, Value};
use sf_save_bevy::sections::{CreatedRecord, RecordOverlay, SavedValue, Skipped};
use tes3::esp::Spell;

use crate::chargen::PlayerIdentity;
use crate::dialogue::Rpg;
use crate::inventory::ItemRecords;
use crate::item_use::PcEquip;
use crate::stats::MwStats;

/// The kind of a spell ([`get_or_create`]).
pub const SPELL: &str = "SPEL";

/// The records made in this game, and the content they lie over.
#[derive(Resource)]
pub struct CreatedRecords {
    /// The content as the game started with it.
    base: Arc<RecordDb>,
    /// The content after a record file was saved (dev builds): [`LiveRecords`] without the layer.
    live: Option<Arc<RecordDb>>,
    /// What this module last put in [`LiveRecords`]. Anything else in there is newly read content.
    live_shown: Option<Arc<RecordDb>>,
    overlay: RecordOverlay,
}

impl CreatedRecords {
    #[must_use]
    pub fn new(base: Arc<RecordDb>) -> Self {
        Self { base, live: None, live_shown: None, overlay: RecordOverlay::default() }
    }

    /// What the save holds.
    #[must_use]
    pub fn overlay(&self) -> &RecordOverlay {
        &self.overlay
    }

    /// Whether record `id` was made in play: an item with it is one of its kind.
    #[must_use]
    pub fn is_made(&self, id: &RecordId) -> bool {
        self.overlay.created.iter().any(|c| c.id == *id)
    }

    /// `base` with the created records over it (`base` itself while there are none), and those it can't take.
    fn over(&self, base: &Arc<RecordDb>) -> (Arc<RecordDb>, Vec<Skipped>) {
        if self.overlay.created.is_empty() && self.overlay.patches.is_empty() {
            return (base.clone(), Vec::new());
        }
        let mut db = RecordDb::over(base.clone());
        let content: Vec<SourceId> = (0u32..).zip(base.sources()).map(|(n, _)| SourceId(n)).collect();
        let source = db.add_source("save", &content);
        let created = self.overlay.created.iter().map(|c| CreatedRecord { value: with_id(&c.value, c.id.as_str()), ..c.clone() }).collect();
        let skipped = RecordOverlay { created, patches: self.overlay.patches.clone(), next_id: self.overlay.next_id }.apply(&mut db, source);
        (Arc::new(db), skipped)
    }
}

/// Why [`get_or_create`] made no record; nothing changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CreateError {
    /// The game runs without records.
    NoRecords,
    /// The value can't be stored, or does not come back as the same record of that kind.
    Value(String),
}

impl std::fmt::Display for CreateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRecords => f.write_str("no records are loaded"),
            Self::Value(e) => write!(f, "the record can't be stored: {e}"),
        }
    }
}

impl std::error::Error for CreateError {}

/// After the loaded records are known (`inventory::add`).
pub(crate) fn add(app: &mut App, db: Arc<RecordDb>) {
    app.insert_resource(CreatedRecords::new(db)).add_systems(Update, follow_reload.run_if(resource_exists_and_changed::<LiveRecords>));
}

/// The id of the record of `kind` (its tag: `ALCH`) made in play that equals `value`, made now if there is none. It can
/// go into a bag at once: everybody who must see it does when this returns. `stem` names it in the id:
/// `save:<stem>.<n>`.
pub fn get_or_create<T: Serialize>(world: &mut World, kind: &str, stem: &str, value: &T) -> Result<RecordId, CreateError> {
    let value = stored(value)?;
    let mut created = world.get_resource_mut::<CreatedRecords>().ok_or(CreateError::NoRecords)?;
    if let Some(id) = created.overlay.find(kind, &value) {
        return Ok(id.clone());
    }
    let base = created.base.clone();
    let in_content = |id: &RecordId| base.kind_names().iter().any(|k| matches!(base.history_of(k, id), Ok(Some(_))));
    let id = created.overlay.create_saved(kind, stem, value.clone(), in_content);
    let (db, skipped) = created.over(&base);
    let wrong = match (skipped.into_iter().find(|s| s.id == id), db.value_of(kind, &id)) {
        (Some(s), _) => Some(s.error),
        (None, Ok(Some(back))) if SavedValue::from(&back) == with_id(&value, id.as_str()) => None,
        (None, back) => Some(format!("it reads back as {back:?}")),
    };
    if let Some(e) = wrong {
        created.overlay.created.pop();
        return Err(CreateError::Value(e));
    }
    show(world, db);
    info!("created {id} ({kind})");
    Ok(id)
}

/// `value` as the save keeps it, its own `id` field emptied (module docs).
fn stored<T: Serialize>(value: &T) -> Result<SavedValue, CreateError> {
    let value = Value::from_serialize(value).map_err(|e| CreateError::Value(e.to_string()))?;
    Ok(with_id(&SavedValue::from(&value), ""))
}

/// `value` with its own `id` field, where it has one, set to `id`.
fn with_id(value: &SavedValue, id: &str) -> SavedValue {
    let mut value = value.clone();
    if let SavedValue::Struct(fields) = &mut value {
        for (_, v) in fields.iter_mut().filter(|(name, _)| name == "id") {
            if let SavedValue::String(own) = v {
                id.clone_into(own);
            }
        }
    }
    value
}

/// The created records are `overlay`'s from now on, and no others: a load, a new game.
pub fn replace(world: &mut World, overlay: RecordOverlay) {
    let Some(mut created) = world.get_resource_mut::<CreatedRecords>() else {
        if !overlay.created.is_empty() {
            warn!("{} created records in the save, and no records here to put them over", overlay.created.len());
        }
        return;
    };
    created.overlay = overlay;
    publish(world);
}

/// Everybody reads the created records as they are now. An entry the content can't take any more (a kind or a field
/// is gone) is logged and kept for the next save.
pub fn publish(world: &mut World) {
    let Some(created) = world.get_resource::<CreatedRecords>() else { return };
    let (db, skipped) = created.over(&created.base);
    for s in &skipped {
        warn!("created record {} ({}) left out: {}", s.id, s.kind, s.error);
    }
    show(world, db);
}

/// Hands `db` (the content with the created records) to all who must see them (module docs).
fn show(world: &mut World, db: Arc<RecordDb>) {
    if let Some(created) = world.get_resource::<CreatedRecords>() {
        let spells = created.overlay.created.iter().filter(|c| c.kind == SPELL);
        let made: Vec<_> = spells.filter_map(|c| Some((c.id.clone(), db.get::<Spell>(&c.id)?.clone()))).collect();
        let sentences = created.overlay.created.iter().filter(|c| c.kind == SPELL_RECORD);
        let of_words = sentences.filter_map(|c| Some((c.id.clone(), db.get::<SpellData>(&c.id)?.clone()))).collect();
        crate::effects::show_made_spells(world, &made, of_words);
    }
    let in_live = world.get_resource::<LiveRecords>().map(|l| l.0.clone());
    let mut shown = None;
    if let (Some(found), Some(mut created)) = (in_live, world.get_resource_mut::<CreatedRecords>()) {
        // A record file may have been read again since the last time: that content counts, not the one before it.
        if created.live_shown.as_ref().is_none_or(|ours| !Arc::ptr_eq(ours, &found)) {
            created.live = Some(found);
        }
        if let Some((live, _)) = created.live.as_ref().map(|l| created.over(l)) {
            created.live_shown = Some(live.clone());
            shown = Some(live);
        }
    }
    crate::worn::follow_records(world, shown.as_ref().unwrap_or(&db));
    if let Some(live) = shown {
        world.resource_mut::<LiveRecords>().bypass_change_detection().0 = live;
    }
    if let Some(mut equip) = world.get_resource_mut::<PcEquip>() {
        equip.bypass_change_detection().0 = MwEquipRules::from_records(&db);
    }
    if let Some(mut records) = world.get_resource_mut::<ItemRecords>() {
        records.bypass_change_detection().0 = db.clone();
    }
    let identity = world.get_resource::<PlayerIdentity>().cloned();
    if let Some(mut rpg) = world.get_resource_mut::<Rpg>() {
        rpg.set_records(db.clone());
        // Ids of created records start again with each game: the same identity may name another class now.
        rpg.set_player_identity(identity.as_ref());
    }
    if let Some(mut stats) = world.get_resource_mut::<MwStats>() {
        stats.bypass_change_detection().db = db.clone();
    }
    mw_actors_bevy::held::set_items(world, db.clone());
    mw_player_bevy::set_item_records(world, db.clone());
    mw_walkers_bevy::physics::set_item_records(world, db.clone());
    mw_player_bevy::set_focus_records(world, db);
}

/// A saved record file put new content in [`LiveRecords`] (dev builds): the created records go over it too ([`show`]
/// finds it there).
fn follow_reload(world: &mut World) {
    publish(world);
}
