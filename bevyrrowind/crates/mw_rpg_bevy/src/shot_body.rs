//! What becomes of a shot a body took, in this game (combat-delivery.md "Stick, in a body"; how it is seen there: [`sf_shots_bevy::body`]):
//! a share of the pieces goes among the things of the dead.
//!
//! - **Got back** ([`keep`]): `fProjectileThrownStoreChance` percent times `mw.combat.ranged.recover.body_mult`, drawn from the
//!   token. Never one with an enchantment, never a piece a loose item cannot carry.
//! - **Aside until death**: who lives would sell, wear or shoot what is in its store, and a fighter's quiver is counted from it. So the
//!   pieces wait in the [`LODGED_BLOB`] of the body's placement, which is saved, and go into the store as it dies ([`hand_over`]). A
//!   body without a place shows the shot and keeps nothing.
//! - **Taken** ([`take_out`]): pieces taken from the body take as many of these looks along.
//! - **The player**: hit, they show and keep nothing. Their body is drawn part by part for the eye that looks (`sf_character_bevy`
//!   `PartRole`), which a thing on a joint is not: one in the head would hang before the first-person eye.

use std::sync::PoisonError;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_actors::equip::gmst;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_combat::ranged;
use mw_interaction::{LooseItem, spill_draw};
use mw_walkers_bevy::physics::Dead;
use sf_character_bevy::{Character, CharacterPlacement};
use sf_combat_bevy::lodge::ShotTaken;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, Attrs, Holder};
use sf_shots_bevy::body::KeptPiece;
use sf_tunables_bevy::TunablesAppExt;
use sf_world_bevy::WorldOverlay;
use tes3::esp::Weapon;

use crate::body_loot::body_store;
use crate::breakable::{loose_attrs, loose_of};
use crate::dialogue::Rpg;
use crate::inventory::{ItemRecords, ItemsTaken, TakenSource};

/// The overlay state blob of somebody alive with shots in them to be got back: `postcard` of `(record, LooseItem::encode)` each.
// content: code (save format word)
pub const LODGED_BLOB: &str = "mw.lodged";

/// The draw of [`spill_draw`] that says whether a shot can be got back; 0 is the bounce's (`sf_shots_bevy::stick`).
// tunables: const (draw stream index)
const RECOVER_DRAW: u64 = 1;

/// The live value of `mw.combat.ranged.recover.body_mult`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct RecoverSettings {
    pub body_mult: f32,
}

impl Default for RecoverSettings {
    fn default() -> Self {
        Self { body_mult: ranged::RECOVER_MULT.default_value() }
    }
}

/// Registers it ([`crate::shot_items::add`] calls it).
pub(crate) fn add(app: &mut App) {
    app.init_resource::<RecoverSettings>()
        .add_message::<ItemsTaken>()
        .add_systems(Update, take_out.run_if(on_message::<ItemsTaken>))
        .add_observer(hand_over);
    let _ = app.add_tunable(&ranged::RECOVER_MULT).bind_resource(|s: &mut RecoverSettings, v| s.body_mult = v);
}

/// Keeps the `piece` of `ammo` that `taken` tells of (module docs, "Got back"); whose it is now, `None`: gone.
pub(crate) fn keep(world: &mut World, taken: &ShotTaken, ammo: &RecordId, piece: &Attrs) -> Option<ActorKey> {
    let db = world.get_resource::<ItemRecords>()?.0.clone();
    let place = world.get::<CharacterPlacement>(taken.who)?.0;
    let Character::Record { kind, id, .. } = world.get::<Character>(taken.who)? else { return None };
    let (kind, id) = (kind.clone(), id.clone());
    if db.get::<Weapon>(ammo).is_none_or(|w| !w.enchanting.is_empty()) {
        return None;
    }
    let (name, default) = ranged::RECOVER_GMST;
    let percent = gmst(world.get_resource::<LiveRecords>().map_or(&*db, |l| &*l.0), name, default);
    if !ranged::recovered(percent, world.resource::<RecoverSettings>().body_mult, spill_draw(taken.token, 0, RECOVER_DRAW)) {
        return None;
    }
    let (key, piece) = (ActorKey(place.0), loose_of(piece, 1)?);
    if world.get::<Dead>(taken.who).is_some() {
        give(&mut *world.get_resource_mut::<Rpg>()?, &db, (key, &kind, &id), ammo, &piece);
    } else {
        let mut overlay = world.get_resource::<WorldOverlay>()?.0.write().unwrap_or_else(PoisonError::into_inner);
        let mut aside = overlay.state(place, LODGED_BLOB).map(read).unwrap_or_default();
        aside.push((ammo.as_str().to_owned(), piece.encode()));
        // Ids and bytes into a growing buffer: nothing in it can fail.
        overlay.set_state(place, LODGED_BLOB, postcard::to_allocvec(&aside).unwrap_or_default());
    }
    Some(key)
}

/// What a [`LODGED_BLOB`] says.
fn read(blob: &[u8]) -> Vec<(String, Vec<u8>)> {
    postcard::from_bytes(blob).unwrap_or_else(|e| {
        warn!("shot: what waits in a body cannot be read: {e}");
        Vec::new()
    })
}

/// Puts `piece`, one of `ammo`, among the things of the body `(key, kind, id)`.
fn give(rpg: &mut Rpg, db: &RecordDb, (key, kind, id): (ActorKey, &str, &RecordId), ammo: &RecordId, piece: &LooseItem) {
    let store = body_store(&mut rpg.state, db, key, kind, id);
    if let Err(e) = store.loadout.add(ammo.clone(), piece.count, loose_attrs(piece)) {
        warn!("shot: {ammo} does not go among the things of {id}: {e:?}");
    }
}

/// Somebody who dies has among their things what was shot into them (module docs, "Aside until death").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn hand_over(
    dies: On<Add<Dead>>,
    people: Query<(&CharacterPlacement, &Character)>,
    records: Option<Res<ItemRecords>>,
    rpg: Option<ResMut<Rpg>>,
    overlay: Option<Res<WorldOverlay>>,
) {
    let (Some(records), Some(mut rpg), Some(overlay)) = (records, rpg, overlay) else { return };
    let Ok((placement, Character::Record { kind, id, .. })) = people.get(dies.entity) else { return };
    let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
    let Some(aside) = overlay.state(placement.0, LODGED_BLOB).map(read) else { return };
    overlay.clear_state(placement.0, LODGED_BLOB);
    for (ammo, piece) in aside {
        if let Some(piece) = LooseItem::decode(&piece) {
            give(&mut rpg, &records.0, (ActorKey(placement.0.0), kind, id), &RecordId::new(&ammo), &piece);
        }
    }
}

/// Pieces taken from a body leave it as seen, too (module docs, "Taken").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn take_out(mut commands: Commands, mut taken: MessageReader<ItemsTaken>, kept: Query<(Entity, &KeptPiece)>) {
    for t in taken.read() {
        let TakenSource::Holder(Holder::Actor(from)) = &t.from else { continue };
        let of_these = kept.iter().filter(|(_, k)| k.by == *from && k.item == t.item);
        for (thing, _) in of_these.take(t.count as usize) {
            commands.entity(thing).try_despawn();
        }
    }
}
