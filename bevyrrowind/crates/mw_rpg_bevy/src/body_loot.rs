//! Search a dead body (interaction-adapter.md "Activation per record class": a dead `NPC_` or `CREA` offers
//! Search, `DefaultAction::Loot`; interaction.md "Crosshair loot"): the press opens the stock container window
//! on the body's inventory, as a chest's does (`inventory.rs`, `inventory_ui.rs`).
//!
//! - **Request, then host** (net rule 2): an approved player use of a dead body ([`Dead`] on its root, keyed by its
//!   [`CharacterPlacement`]) whose verb runs the loot default ([`runs_default`]: the primary use or `search`)
//!   becomes a [`LootRequest`]; [`apply_loots`] checks the body is still dead, seeds its store and writes
//!   [`ContainerOpened`], so the window, Take, Take all, the carried weight (INV7) and [`crate::inventory::ItemsTaken`]
//!   are the container's. What its strikes left of its weapon's charge ([`StrikeCharge`]) goes into the store.
//! - **The store** is the body's actor store, `RpgState::inventories` under its placement id (the key dialogue,
//!   services and containers use; saved by `mw_saves_bevy` `MwRpgSave`, untouched by cell streaming). First
//!   opened, it is seeded from the record ([`seed_body`], `mw_actors::body::body_inventory`: levelled lists rolled
//!   as the look rolls them, the worn and held items equipped), as a merchant's is when somebody barters with it
//!   (`dialogue/services.rs`); a store that already exists is kept. `OpenMW`: a corpse's search shows its `ContainerStore` (apps/openmw/mwclass/npc.cpp 798-845,
//!   creature.cpp 441-458, commit 4e718b50).
//! - **No crime**: the crime host reads dead bodies as `ActorTargetState::Dead` (`mw_crime_bevy`), and `sf_crime`'s
//!   `StandardUse` lets a dead actor's things go free (`OpenMW` containeritemmodel.cpp 256-258).
//! - **The look follows the store** ([`dress_bodies`]): once searched ([`Searched`]), the body wears
//!   `mw_rpg::worn_items` of its store and holds what its hands still hold (`EquippedHeld`), written only when
//!   they change, so gear taken off disappears (an outfit swap keeps the rig: the ragdoll stays).
//! - **What it died with** ([`settle_dead`]): one that fought with another weapon than its record's look holds
//!   (`EquippedHeld`: an archer out of arrows) has that one equipped in its store too, and wears its store from its death on.
//! - **Across streaming and saves**: the death is the world overlay's (`mw_walkers_bevy::deaths`), the store is
//!   `MwRpgSave`'s, and the first search, or such a death, leaves the [`SEARCHED_BLOB`] marker on the body's placement in the overlay, so
//!   a body that comes back searched ([`searched_again`]) wears its store again, not its record's gear.
//!
//! Not here: a knocked-out NPC's search (crime's helpless-victim rule, `mw_interaction` `KNOCKED_OUT`).

use std::collections::BTreeSet;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use mw_actors::body::{BodyInventory, body_inventory, held_ids};
use mw_actors::held::equipped;
use mw_actors_bevy::held::EquippedHeld;
use mw_interaction::{DefaultAction, runs_default};
use mw_rpg::{MwEquipRules, MwSlot, gold_as_001, is_restocking, record_entry_stack, worn_items};
use mw_walkers_bevy::physics::Dead;
use sf_character_bevy::{Character, CharacterPlacement};
use sf_interaction_bevy::{ActivationSystems, UseApproved};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, CharacterRpg, Loadout, PlayerId};
use sf_script_bevy::{PLAYER, ScriptSlot};
use sf_world::PlacementId;
use sf_world_bevy::WorldOverlay;

use crate::cast::strikes::StrikeCharge;
use crate::dialogue::{Rpg, RpgState};
use crate::inventory::{ContainerOpened, ItemRecords};

/// A player asks to search a dead body (its placement id: a stable id, net rule 7).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LootRequest {
    pub player: PlayerId,
    pub target: PlacementId,
}

/// On a searched body's root: what it was last dressed in from its store (sorted worn ids, held ids), so
/// [`dress_bodies`] writes the look only when the store changes it.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct Searched {
    worn: Vec<RecordId>,
    held: Vec<RecordId>,
}

/// The overlay state blob (empty) of a body searched once, or dead with another weapon in hand than its record's: it wears its
/// store from then on (module docs).
pub const SEARCHED_BLOB: &str = "searched";

/// The dead bodies' store keys (their placement ids), for hosts that read the world without its
/// components: the crime host's `ActorTargetState::Dead` (`mw_crime_bevy::sync_view`).
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct DeadBodies(pub BTreeSet<ActorKey>);

/// Called by [`crate::inventory::add`]: the search runs on the take path's frame.
pub(crate) fn add(app: &mut App) {
    app.init_resource::<DeadBodies>().add_message::<LootRequest>().add_message::<ContainerOpened>().add_systems(
        Update,
        (track_dead, searched_again, settle_dead, request_loots, apply_loots, dress_bodies).chain().after(ScriptSlot::Update).after(ActivationSystems::Default),
    );
}

/// Keeps [`DeadBodies`] current (written only when it changes).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn track_dead(bodies: Query<&CharacterPlacement, With<Dead>>, mut dead: ResMut<DeadBodies>) {
    let now: BTreeSet<ActorKey> = bodies.iter().map(|p| ActorKey(p.0.0)).collect();
    dead.set_if_neq(DeadBodies(now));
}

/// Whether `handle` (a placement id's bits) is a dead body's.
pub fn is_dead_body<'a>(mut bodies: impl Iterator<Item = &'a CharacterPlacement>, handle: u128) -> bool {
    bodies.any(|p| p.0.0 == handle)
}

/// Approved player uses of a dead body that run the loot default become [`LootRequest`]s.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn request_loots(mut approved: MessageReader<UseApproved>, bodies: Query<&CharacterPlacement, With<Dead>>, mut out: MessageWriter<LootRequest>) {
    for a in approved.read().filter(|a| a.activation.actor == PLAYER && runs_default(DefaultAction::Loot, a.verb)) {
        if is_dead_body(bodies.iter(), a.activation.target.0) {
            out.write(LootRequest { player: PlayerId::HOST, target: PlacementId(a.activation.target.0) });
        }
    }
}

/// Host side of [`LootRequest`]: a body still dead gets its store (seeded on first search) and opens
/// ([`ContainerOpened`]; a corpse's things are free by the crime rule).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn apply_loots(
    mut commands: Commands,
    mut requests: MessageReader<LootRequest>,
    bodies: Query<(Entity, &CharacterPlacement, &Character, Has<Searched>), With<Dead>>,
    charges: Query<&StrikeCharge>,
    records: Res<ItemRecords>,
    mut rpg: ResMut<Rpg>,
    overlay: Option<Res<WorldOverlay>>,
    mut opened: MessageWriter<ContainerOpened>,
) {
    for request in requests.read() {
        let Some((entity, _, character, searched)) = bodies.iter().find(|(_, p, _, _)| p.0 == request.target) else {
            warn!("search: {:032x} is not a dead body", request.target.0);
            continue;
        };
        let Character::Record { kind, id, .. } = character else { continue };
        let key = ActorKey(request.target.0);
        let loadout = &mut body_store(&mut rpg.state, &records.0, key, kind, id).loadout;
        if let Ok(charge) = charges.get(entity) {
            charge.leave_in(loadout);
            commands.entity(entity).try_remove::<StrikeCharge>();
        }
        let stacks = loadout.inventory().stacks().len();
        if !searched {
            commands.entity(entity).try_insert(as_authored(&records.0, kind, id));
            mark_searched(overlay.as_deref(), request.target);
        }
        info!("search {id}: {stacks} stacks");
        opened.write(ContainerOpened { player: request.player, target: request.target, record: id.clone() });
    }
}

/// The body at `place` wears its store from now on, whenever it spawns.
fn mark_searched(overlay: Option<&WorldOverlay>, place: PlacementId) {
    if let Some(overlay) = overlay {
        overlay.0.write().unwrap_or_else(std::sync::PoisonError::into_inner).set_state(place, SEARCHED_BLOB, Vec::new());
    }
}

/// Bodies that just died with something in hand that is not their record's.
type DiedHolding = (Added<Dead>, Without<Searched>);

/// The store of somebody who died with other things in its hands than its record gives it has those in hand (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn settle_dead(
    mut commands: Commands,
    bodies: Query<(Entity, &CharacterPlacement, &Character, &EquippedHeld), DiedHolding>,
    records: Res<ItemRecords>,
    mut rpg: ResMut<Rpg>,
    overlay: Option<Res<WorldOverlay>>,
) {
    let db = &records.0;
    for (entity, placement, character, held) in &bodies {
        let Character::Record { kind, id, .. } = character else { continue };
        let store = body_store(&mut rpg.state, db, ActorKey(placement.0.0), kind, id);
        for slot in HANDS {
            store.loadout.unequip(slot.id());
        }
        let ids: Vec<&str> = held.0.iter().map(String::as_str).collect();
        let rules = MwEquipRules::from_records(db);
        for item in held_ids(&equipped(db, &ids)) {
            take_up(&mut store.loadout, &rules, &item, id);
        }
        // As its body shows it: what its store does not have leaves the hand.
        let shown = ids.into_iter().map(RecordId::new).collect();
        commands.entity(entity).try_insert(Searched { held: shown, ..as_authored(db, kind, id) });
        mark_searched(overlay.as_deref(), placement.0);
    }
}

/// Until searched a body wears its record's defaults, the seed's equipped items: what [`dress_bodies`] compares the
/// store with.
fn as_authored(db: &RecordDb, kind: &str, id: &RecordId) -> Searched {
    let body = body_inventory(db, kind, id).unwrap_or_default();
    let mut worn = body.worn;
    worn.sort();
    Searched { worn, held: body.held }
}

/// Dead bodies not searched since they spawned.
type Unsearched = (With<Dead>, Without<Searched>);

/// Dead bodies searched before they last spawned (their placement's [`SEARCHED_BLOB`]: a cell loaded again, a save
/// loaded) are [`Searched`] again, so they wear their store.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn searched_again(
    mut commands: Commands,
    bodies: Query<(Entity, &CharacterPlacement, &Character), Unsearched>,
    records: Res<ItemRecords>,
    overlay: Option<Res<WorldOverlay>>,
) {
    let Some(overlay) = overlay else { return };
    if bodies.is_empty() {
        return;
    }
    let overlay = overlay.0.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    for (entity, placement, character) in &bodies {
        if let Character::Record { kind, id, .. } = character
            && overlay.state(placement.0, SEARCHED_BLOB).is_some()
        {
            commands.entity(entity).try_insert(as_authored(&records.0, kind, id));
        }
    }
}

/// The store of the body `key` (a `kind` record `id`), seeded on first access ([`seed_body`]).
pub fn body_store<'a>(state: &'a mut RpgState, db: &RecordDb, key: ActorKey, kind: &str, id: &RecordId) -> &'a mut CharacterRpg {
    state.inventories.entry(key).or_insert_with(|| seed_body(db, kind, id))
}

/// An actor's store from its record (`mw_actors::body::body_inventory`): every stack (gold as `Gold_001`, a pile that
/// restocks marked), its worn and held items equipped (Morrowind's slot choice, `MwEquipRules::equip`).
#[must_use]
pub fn seed_body(db: &RecordDb, kind: &str, id: &RecordId) -> CharacterRpg {
    let mut store = CharacterRpg::default();
    let Some(body) = body_inventory(db, kind, id) else { return store };
    for (item, count) in &body.stacks {
        let (count, attrs) = record_entry_stack(*count);
        let _ = store.loadout.add(gold_as_001(item), count, attrs);
    }
    wear_look(&MwEquipRules::from_records(db), &mut store.loadout, &body, id);
    store
}

/// Equips in `loadout` what the look of `id` wears and holds (`body`). A piece it has both to keep and restocking is the one to
/// keep: a shop's endless stack stays whole.
pub(crate) fn wear_look(rules: &MwEquipRules, loadout: &mut Loadout, body: &BodyInventory, id: &RecordId) {
    for item in body.worn.iter().chain(&body.held) {
        take_up(loadout, rules, item, id);
    }
}

/// Equips a piece of `item` that the store of `who` has and does not wear or hold yet, if any: one to keep before a restocking one.
fn take_up(loadout: &mut Loadout, rules: &MwEquipRules, item: &RecordId, who: &RecordId) {
    let stacks = loadout.inventory().stacks().iter();
    let free = stacks.filter(|s| s.item == *item && !loadout.is_equipped(s.id)).min_by_key(|s| is_restocking(&s.attrs)).map(|s| s.id);
    if let Some(stack) = free
        && let Err(e) = rules.equip(loadout, stack)
    {
        debug!("{who}: {item} not equipped ({e:?})");
    }
}

/// The hands, right first.
const HANDS: [MwSlot; 2] = [MwSlot::CarriedRight, MwSlot::CarriedLeft];

/// The record ids in a loadout's hands, carried right first.
fn hands(loadout: &Loadout) -> Vec<RecordId> {
    HANDS
        .into_iter()
        .filter_map(|slot| loadout.slot(slot.id()))
        .filter_map(|stack| loadout.inventory().get(stack))
        .map(|s| s.item.clone())
        .collect()
}

/// A searched body wears and holds what its store still marks equipped (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn dress_bodies(mut commands: Commands, rpg: Res<Rpg>, mut bodies: Query<(Entity, &CharacterPlacement, &mut Character, &mut Searched), With<Dead>>) {
    for (entity, placement, mut character, mut searched) in &mut bodies {
        if !rpg.is_changed() && !searched.is_added() {
            continue;
        }
        let Some(store) = rpg.state.inventories.get(&ActorKey(placement.0.0)) else { continue };
        let mut worn = worn_items(&store.loadout);
        worn.sort();
        if worn != searched.worn {
            if let Character::Record { state, .. } = &mut *character {
                state.worn = Some(worn.clone());
            }
            searched.worn = worn;
        }
        let held = hands(&store.loadout);
        if held != searched.held {
            commands.entity(entity).try_insert(EquippedHeld(held.iter().map(|i| i.as_str().to_owned()).collect()));
            searched.held = held;
        }
    }
}

#[cfg(test)]
#[path = "body_loot_tests.rs"]
mod tests;
