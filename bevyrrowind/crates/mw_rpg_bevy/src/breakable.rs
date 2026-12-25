//! The host's stage hook for breakables (`IN38b2`; superfargoth `interaction-destruction.md`
//! "Host stage hook"): a released break ([`Destroyed`], `sf_interaction_bevy` `destroy.rs`) whose
//! stage removes the object takes its placement out of the world.
//!
//! - **Live** (the placement is in R0, [`ActivePlacements`]: crates, barrels, sacks and urns of the
//!   `CONTAINER` class, loose `MISC` pottery): [`ActivePlacements::remove_live`] runs its
//!   deactivation hooks now (static collider, script handle, furniture index unload, sounds),
//!   removes it from the overlay and despawns its visuals (the container's `LiveRoot`); an item's
//!   physics `ItemPivot` goes too, as a take does (`inventory::take_placement`).
//! - **Unloaded** (a queued break released after its cell left R0, the shell's "Release"): the
//!   overlay removal alone, so the cell never brings it back; any visual still drawn (a cell
//!   kept at `Near`) despawns with it.
//! - Ordered `.after(DestroySystems::Release)`: the shell's `IndexChange::Remove { OwnerDestroyed }`
//!   is written before the deactivation hook's `unload`, so claims end for the break's reason;
//!   and `.after(DebrisSystems::Spawn)`: the debris capture (`mw_interaction_bevy::debris`, before
//!   `Spawn`) reads the `LiveRoot` visuals this hook despawns (`IN1d2`).
//! - **Spill** (`IN38b3c`; interaction-destruction.md "Spill"): a removing stage whose `on_break` is
//!   `SpillContents` (the registry's def; a container record when the registry already let go)
//!   lands the container's store on the floor ([`spill_stacks`]): seeded first if never opened,
//!   taken out of `RpgState::inventories`, each stack thinned by the hit's overkill and its
//!   condition worn (the `mw_interaction` maths off the break's seed), one spawned placement per
//!   kept stack in the overlay (`physics` blob: awake, so it falls and settles; `mw.loose` blob:
//!   count, owned flag, condition), scattered in the former footprint. Live: queued into its cell
//!   (`Streaming::spawn_when_ready`, the model loads first); Unloaded: the overlay alone, the
//!   cell's next load spawns them. A placement with no known transform (an unloaded index
//!   reference: only live, moved and spawned placements carry one here) keeps its store under the
//!   dead id (warn): nothing is lost.
//!
//! - **Kept** ([`missed`]): what the player would miss loses no piece to the overkill and lies on the floor with no reset
//!   stamp, as their own drops do, so nothing clears it: what a player put in (`RpgState::put_in`), what the content's
//!   scripts, dialogue or its own script know by name ([`SpillHost::named`]), a record made in play, and a stack with a
//!   property of its own. Its condition wears like any other's. Money that was in there stays ordinary loot (scripts name it all the time).
//!
//! - **Static** (`IN38c2`; interaction-destruction.md "Static removal"): a decorative `STAT` urn
//!   is live like a container (`mw_scripts_bevy::LiveStatics`): `remove_live` drops its `Fixed`
//!   collider, removes it from the overlay and despawns its `LiveRoot` when it was entity-drawn;
//!   then `Streaming::hide_covered` stops the static scene drawing it (its instances inactive,
//!   one way). It spills nothing (not a `CONT`).
//! - **Reset** (`IN15b`; world-reactions.md "Reset and persistence"): with the world's
//!   `OverlayReset`, an authored placement's removal is stamped `Broken` and each spilled stack that is not kept
//!   `Ephemeral`, so the next load of their cell after the window brings the object back (its store
//!   seeded again when opened) and clears the junk.
//!
//! - **Told** ([`Broke`]): a break that took its object out, with its culprit, says what was destroyed for good, once: the crime
//!   host makes it an offence when the object was someone's (`mw_crime_bevy`).
//!
//! - **Whose** ([`CameOut`]): what spills belongs to whom the container belonged, and what stays of a broken stack to whom the stack
//!   did; what a player put in stays theirs.
//!
//! Not yet (own rows): loot, salvage and the stage effect; a model swap stage (no adapter def has
//! one: `IN38a` gives one removing stage), debris (`IN1c`), urns kept out of the precombine (`IN38c3`).
//! Classic rules: no destructible defs, no `Destroyed`, nothing runs.

use std::collections::BTreeMap;
use std::sync::PoisonError;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemState;
use bevy_log::{debug, info, warn};
use mw_interaction::breakable::draw;
use mw_interaction::{LOOSE_STATE_OWNER, LooseItem, SpillParams, health_loss, kept_count, lost_fraction, scatter, spill_draw};
use mw_rpg::{ATTR_CHARGE, ATTR_HEALTH, ATTR_RESTOCK, MwItemClass, item_health, trade_item};
use mw_scripts_bevy::{ActivePlacement, ActivePlacements, LiveRoot};
use sf_coords::WorldTransform;
use sf_interaction_bevy::sf_interaction::{self, BreakAction, UserKey};
use sf_interaction_bevy::{DebrisSystems, DestroySystems, Destroyed, Destructibles};
use sf_physics_bevy::{ItemMotion, ItemPivot};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{AttrValue, Attrs, ActorKey, ItemStack};
use sf_vfs::VfsPath;
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementFlags, PlacementId, PlacementOverlay, RecordRef, ResetClass, WorldspaceId};
use sf_world_bevy::{OverlayReset, PlacementSpawners, SpawnWhenReady, Streaming, WorldOverlay};
use tes3::esp::Container;

use crate::created::CreatedRecords;
use crate::dialogue::{Rpg, WorldSheets, base_script, item_memory};
use crate::inventory::{ItemRecords, RefOwners, container_store, is_gold, player_level};

/// What a removing break did to its placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    /// It was live in R0: hooks, overlay, visuals.
    Live,
    /// Its cell had left R0: the overlay removal (and any visual still drawn).
    Unloaded,
    /// Already removed (a take or an earlier break): nothing changed.
    Gone,
}

/// What the adapter's shell tells a spill, read when a break releases (`mw_interaction_bevy` `breakable.rs`: this crate does
/// not depend on that shell).
#[derive(Resource, Clone, Copy)]
pub struct SpillHost {
    /// The live tunables.
    pub params: fn(&World) -> SpillParams,
    /// Whether the content's scripts or dialogue know this item by name.
    pub named: fn(&World, &RecordId) -> bool,
}

impl Default for SpillHost {
    /// The default values, and no item known by name.
    fn default() -> Self {
        Self { params: |_| SpillParams::default(), named: |_, _| false }
    }
}

/// Someone broke a placement out of the world.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct Broke {
    pub placement: PlacementId,
    pub culprit: UserKey,
    /// What is destroyed for good: the object itself, and the pieces its spill lost.
    pub lost: Vec<(RecordId, u32)>,
}

/// A piece of what was `from` or in it lies in the world by itself now, and belongs to whom that belonged (the crime host's to say).
/// Not told of what a player put in: that stays theirs.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameOut {
    pub from: PlacementId,
    pub piece: PlacementId,
}

/// The tick's breaks are applied and [`CameOut`] and [`Broke`] told (`FixedUpdate`).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BreaksApplied;

/// Registers the hook (host; the app calls it with the inventory).
pub fn add(app: &mut App, host: SpillHost) {
    app.insert_resource(host)
        .add_message::<Destroyed>()
        .add_message::<Broke>()
        .add_message::<CameOut>()
        .add_systems(FixedUpdate, apply_breaks.in_set(BreaksApplied).after(DestroySystems::Release).after(DebrisSystems::Spawn));
}

/// The tick's released breaks: every removing one takes its placement out ([`remove_broken`]) and
/// a spilling one lands its contents (module docs, "Spill").
fn apply_breaks(world: &mut World, reader: &mut SystemState<MessageReader<'static, 'static, Destroyed>>) {
    let breaks: Vec<Destroyed> = reader.get_mut(world).map(|mut r| r.read().copied().collect()).unwrap_or_default();
    for Destroyed(b) in breaks.into_iter().filter(|b| b.0.removes) {
        let spills = stage_spills(world, &b);
        let (how, spot) = take_out(world, b.placement);
        info!("break {:032x} stage {}: {how:?}", b.placement.0, b.stage);
        if how == Removal::Gone {
            continue;
        }
        let mut lost: Vec<(RecordId, u32)> = spot.iter().map(|s| (s.placement.base.id.clone(), 1)).collect();
        if spills != Some(false) {
            lost.extend(spill(world, &b, how, spot));
        }
        if let Some(culprit) = b.culprit {
            world.write_message(Broke { placement: b.placement, culprit, lost });
        }
    }
}

/// Whether the break's stage spills (the registry's def); `None` once the registry let go of the
/// placement (its cell unloaded before the release): then a container record spills.
fn stage_spills(world: &World, b: &sf_interaction::Destroyed) -> Option<bool> {
    let d = world.get_resource::<Destructibles>()?.get(b.placement)?;
    let stage = d.destructible()?.stages.get(usize::from(b.stage))?;
    Some(stage.on_break == BreakAction::SpillContents)
}

/// Where a broken placement was, captured before its removal.
struct Spot {
    worldspace: WorldspaceId,
    placement: Placement,
}

/// Takes broken placement `id` out of the world (module docs); a second call finds it [`Removal::Gone`].
pub fn remove_broken(world: &mut World, id: PlacementId) -> Removal {
    take_out(world, id).0
}

/// [`remove_broken`], with where the placement was (live, or moved / spawned in the overlay).
fn take_out(world: &mut World, id: PlacementId) -> (Removal, Option<Spot>) {
    let rest = lying_stack(world, id);
    let (how, spot) = take_out_whole(world, id);
    if let (Some(rest), Some(spot)) = (rest, &spot)
        && how != Removal::Gone
    {
        leave_rest(world, how, spot, rest);
    }
    (how, spot)
}

/// What stays of a broken dropped stack: the pieces left, where they lie and their mark.
struct Rest {
    loose: LooseItem,
    at: WorldTransform,
    mark: Option<(&'static str, Vec<u8>)>,
    /// What their script remembers (`dialogue/item_memory.rs`).
    memory: Option<Vec<u8>>,
}

/// The player's dropped (or spilled) stack of several pieces `id`: one piece breaks, the rest stays ([`leave_rest`]).
fn lying_stack(world: &World, id: PlacementId) -> Option<Rest> {
    let overlay = world.get_resource::<WorldOverlay>()?.0.read().unwrap_or_else(PoisonError::into_inner);
    if !overlay.is_spawned(id) || overlay.is_removed(id) {
        return None;
    }
    let loose = LooseItem::decode(overlay.state(id, LOOSE_STATE_OWNER)?).filter(|l| l.count > 1)?;
    let at = overlay.placed(id)?.1.transform;
    let mark = world.get_resource::<crate::item_drop::LooseMark>().and_then(|m| {
        let blob = overlay.state(id, m.blob)?;
        Some((m.blob, (m.shrink)(blob, loose.count)))
    });
    let memory = overlay.state(id, item_memory::STATE_OWNER).map(<[u8]>::to_vec);
    Some(Rest { loose: LooseItem { count: loose.count - 1, ..loose }, at, mark, memory })
}

/// Lays the pieces that did not break where the stack lay, whole (its condition, its stolen mark), as a new placement:
/// the broken one's placement took its damage and its identity with it.
fn leave_rest(world: &mut World, how: Removal, spot: &Spot, rest: Rest) {
    let Some(db) = world.get_resource::<ItemRecords>().map(|r| r.0.clone()) else { return };
    let Some(overlay) = world.get_resource::<WorldOverlay>() else { return };
    let item = spot.placement.base.id.clone();
    let placement = {
        let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
        let Some(placement) = place_loose(&mut overlay, &db, &spot.worldspace, &item, &rest.loose, rest.at) else { return };
        if let Some((owner, blob)) = rest.mark.filter(|(_, b)| !b.is_empty()) {
            overlay.set_state(placement.id, owner, blob);
        }
        if let Some(memory) = rest.memory {
            overlay.set_state(placement.id, item_memory::STATE_OWNER, memory);
        }
        placement
    };
    tell(world, spot.placement.id, &[placement.id]);
    if how == Removal::Live {
        spawn_live(world, &spot.worldspace, vec![placement]);
    }
}

/// Says that `pieces` came out of `from`.
fn tell(world: &mut World, from: PlacementId, pieces: &[PlacementId]) {
    if let Some(mut told) = world.get_resource_mut::<Messages<CameOut>>() {
        told.write_batch(pieces.iter().map(|&piece| CameOut { from, piece }));
    }
}

fn take_out_whole(world: &mut World, id: PlacementId) -> (Removal, Option<Spot>) {
    let (how, spot) = if let Some(a) = ActivePlacements::remove_live(world, id) {
        if a.placement.placement.class == PlacementClass::Static {
            hide_static(world, &a);
        }
        (Removal::Live, Some(Spot { worldspace: a.worldspace, placement: a.placement.placement }))
    } else {
        let Some(overlay) = world.get_resource::<WorldOverlay>() else { return (Removal::Gone, None) };
        let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
        if overlay.is_removed(id) {
            return (Removal::Gone, None);
        }
        let spot = overlay.placed(id).map(|(ws, p)| Spot { worldspace: ws.clone(), placement: p.clone() });
        overlay.remove(id);
        (Removal::Unloaded, spot)
    };
    stamp_removal(world, id);
    let visuals: Vec<Entity> = world
        .query::<(Entity, Option<&LiveRoot>, Option<&ItemPivot>)>()
        .iter(world)
        .filter(|(_, root, pivot)| root.is_some_and(|r| r.0 == id) || pivot.is_some_and(|p| p.id == id))
        .map(|(e, ..)| e)
        .collect();
    for e in visuals {
        world.despawn(e);
    }
    (how, spot)
}

/// Stamps an authored placement's break removal `Broken` (`IN15b`: it is back after its reset
/// window); a spawned one was forgotten whole, nothing to stamp.
fn stamp_removal(world: &World, id: PlacementId) {
    let (Some(reset), Some(overlay)) = (world.get_resource::<OverlayReset>(), world.get_resource::<WorldOverlay>()) else { return };
    let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
    if overlay.is_removed(id) {
        reset.stamp(&mut overlay, id, ResetClass::Broken);
    }
}

/// A live breakable static (`IN38c2`, module docs "Static"): the scene stops drawing it now (an
/// entity-drawn one went with its `LiveRoot`: the hide finds nothing).
fn hide_static(world: &mut World, a: &ActivePlacement) {
    if !world.contains_resource::<Streaming>() {
        return;
    }
    let id = a.placement.placement.id;
    let hidden = world.resource_scope(|world, mut streaming: Mut<Streaming>| streaming.hide_covered(world, &a.worldspace, a.cell, id));
    debug!("break {:032x}: static {}", id.0, if hidden { "hidden in the scene" } else { "entity-drawn" });
}

/// Lands the store of broken container `b.placement` on the floor (module docs, "Spill"). Returns the pieces it destroyed.
fn spill(world: &mut World, b: &sf_interaction::Destroyed, how: Removal, spot: Option<Spot>) -> Vec<(RecordId, u32)> {
    let Some(spot) = spot else {
        warn!("spill {:032x}: no transform known, its contents stay keyed by it", b.placement.0);
        return Vec::new();
    };
    let Some(db) = world.get_resource::<ItemRecords>().map(|r| r.0.clone()) else { return Vec::new() };
    let record = spot.placement.base.id.clone();
    if db.get::<Container>(&record).is_none() || !world.contains_resource::<Rpg>() {
        return Vec::new();
    }
    let host = world.get_resource::<SpillHost>().copied().unwrap_or_default();
    let params = (host.params)(world);
    let level = player_level(&WorldSheets(world));
    let owned = world.get_resource::<RefOwners>().is_some_and(|o| o.0.contains(&b.placement));
    let key = ActorKey(b.placement.0);
    let (stacks, put_in) = {
        let mut rpg = world.resource_mut::<Rpg>();
        container_store(&mut rpg.state, &db, key, &record, level);
        let stacks = rpg.state.inventories.remove(&key).map(|c| c.loadout.inventory().stacks().to_vec()).unwrap_or_default();
        (stacks, rpg.state.put_in.0.remove(&key).unwrap_or_default())
    };
    let kept = |s: &ItemStack| put_in.contains(&s.item) || missed(world, &db, &s.item, &s.attrs);
    let loose = spill_stacks(&db, &stacks, b.seed, b.overkill, owned, kept, &params);
    let mut placed = Vec::with_capacity(loose.len());
    let mut theirs = Vec::new();
    let reset = world.get_resource::<OverlayReset>();
    if let Some(overlay) = world.get_resource::<WorldOverlay>() {
        let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
        for (index, Spilled { item, loose, kept }) in (0u64..).zip(&loose) {
            let at = scatter(b.seed, index, &params);
            let pos = spot.placement.transform.pos.offset(at.offset);
            let transform = WorldTransform { pos, rotation: at.rotation, ..WorldTransform::IDENTITY };
            let Some(placement) = place_loose(&mut overlay, &db, &spot.worldspace, item, loose, transform) else {
                warn!("spill {:032x}: {item} has no placeable record, lost", b.placement.0);
                continue;
            };
            if let Some(reset) = reset.filter(|_| !kept) {
                reset.stamp(&mut overlay, placement.id, ResetClass::Ephemeral);
            }
            if !put_in.contains(item) {
                theirs.push(placement.id);
            }
            placed.push(placement);
        }
    }
    tell(world, b.placement, &theirs);
    info!("spill {:032x}: {} of {} stacks", b.placement.0, placed.len(), stacks.len());
    if how == Removal::Live {
        spawn_live(world, &spot.worldspace, placed);
    }
    destroyed(&stacks, &loose)
}

/// The pieces of `stacks` that `left` does not have, by item.
fn destroyed(stacks: &[ItemStack], left: &[Spilled]) -> Vec<(RecordId, u32)> {
    let mut lost: BTreeMap<&RecordId, u32> = BTreeMap::new();
    for s in stacks {
        *lost.entry(&s.item).or_default() += s.count;
    }
    for l in left {
        if let Some(n) = lost.get_mut(&l.item) {
            *n = n.saturating_sub(l.loose.count);
        }
    }
    lost.into_iter().filter(|(_, n)| *n > 0).map(|(item, n)| (item.clone(), n)).collect()
}

/// Puts `loose` pieces of `item` in the world as one spawned placement, awake so it falls and
/// settles. Unstamped, so it stays for good: the caller stamps what may be cleared. `None`, and
/// nothing placed, when the item has no placeable record.
pub(crate) fn place_loose(
    overlay: &mut PlacementOverlay,
    db: &RecordDb,
    worldspace: &WorldspaceId,
    item: &RecordId,
    loose: &LooseItem,
    transform: WorldTransform,
) -> Option<Placement> {
    let placement = lay_loose(overlay, db, worldspace, item, loose, transform)?;
    overlay.set_state(placement.id, sf_physics_bevy::STATE_OWNER, ItemMotion::DROPPED.encode());
    Some(placement)
}

/// [`place_loose`], but asleep: it stays where it is put, in the air or in a wall, until something touches it.
pub(crate) fn lay_loose(
    overlay: &mut PlacementOverlay,
    db: &RecordDb,
    worldspace: &WorldspaceId,
    item: &RecordId,
    loose: &LooseItem,
    transform: WorldTransform,
) -> Option<Placement> {
    let base = mw_world::source::resolve_base(db, item.as_str())?;
    let mut placement = Placement {
        id: PlacementId(0),
        base: RecordRef::new(base.tag, item.clone()),
        model: base.model.and_then(|m| VfsPath::new(&m).ok()),
        transform,
        class: base.class,
        flags: PlacementFlags::empty(),
    };
    placement.id = overlay.spawn(worldspace.clone(), placement.clone());
    overlay.set_state(placement.id, LOOSE_STATE_OWNER, loose.encode());
    Some(placement)
}

/// The charge a stack's own data says is left; `None`: full, or no magic.
pub(crate) fn charge_left(attrs: &Attrs) -> Option<f32> {
    match attrs.get(&RecordId::new(ATTR_CHARGE)) {
        Some(AttrValue::Float(charge)) => Some(*charge),
        _ => None,
    }
}

/// What a stack says of its pieces beside their condition and charge, for the loose item they become; never the mark of a
/// shop's endless stock, which is the store's own.
pub(crate) fn loose_extra(attrs: &Attrs) -> Attrs {
    let mut extra = attrs.clone();
    for own in [ATTR_HEALTH, ATTR_CHARGE, ATTR_RESTOCK] {
        extra.remove(&RecordId::new(own));
    }
    extra
}

/// `count` pieces of a stack that says `attrs`, as they lie in the world, nobody's. `None`: its condition is no number of points.
pub(crate) fn loose_of(attrs: &Attrs, count: u32) -> Option<LooseItem> {
    let health = match attrs.get(&RecordId::new(ATTR_HEALTH)) {
        Some(AttrValue::Int(h)) => Some(i32::try_from(*h).ok()?),
        Some(_) => return None,
        None => None,
    };
    Some(LooseItem { count, owned: false, health, charge: charge_left(attrs), extra: loose_extra(attrs) })
}

/// What a loose item gives back to the stack it becomes.
pub(crate) fn loose_attrs(loose: &LooseItem) -> Attrs {
    let mut attrs = loose.extra.clone();
    if let Some(health) = loose.health {
        attrs.set(ATTR_HEALTH, AttrValue::Int(health.into()));
    }
    if let Some(charge) = loose.charge {
        attrs.set(ATTR_CHARGE, AttrValue::Float(charge));
    }
    attrs
}

/// Queues spilled `placed` into their loaded cells; a refused one (its cell not resident) spawns
/// from the overlay at that cell's next load.
pub(crate) fn spawn_live(world: &mut World, ws: &WorldspaceId, placed: Vec<Placement>) {
    if !world.contains_resource::<Streaming>() || !world.contains_resource::<PlacementSpawners>() {
        return;
    }
    world.resource_scope(|world, mut streaming: Mut<Streaming>| {
        let partition = streaming.partition(ws);
        let spawners = world.resource::<PlacementSpawners>();
        for placement in placed {
            let cell = partition.cell_of(placement.transform.pos);
            let id = placement.id;
            let queued = streaming.spawn_when_ready(world, spawners, ws, cell, IndexedPlacement { placement, radius: 0.0 });
            if queued == SpawnWhenReady::Refused {
                debug!("spill: {:032x} waits for cell {cell} to load", id.0);
            }
        }
    });
}

/// Whether the player would miss a piece of `item` that says `attrs`, whoever put it there (module docs, "Kept"). A shot asks it too
/// (`sf_shots_bevy::stick`).
pub(crate) fn missed(world: &World, db: &RecordDb, item: &RecordId, attrs: &Attrs) -> bool {
    let named = world.get_resource::<SpillHost>().copied().unwrap_or_default().named;
    let own = |k: &RecordId| ![ATTR_HEALTH, ATTR_CHARGE, ATTR_RESTOCK].contains(&k.as_str());
    let made = || world.get_resource::<CreatedRecords>().is_some_and(|c| c.is_made(item));
    attrs.iter().any(|(k, _)| own(k))
        || made()
        || base_script(db, item).is_some()
        || (!is_gold(item) && named(world, item))
}

/// One stack a broken container leaves on the floor.
#[derive(Clone, Debug, PartialEq)]
pub struct Spilled {
    pub item: RecordId,
    pub loose: LooseItem,
    /// Never destroyed, never cleared (module docs, "Kept").
    pub kept: bool,
}

/// What each of a broken container's `stacks` leaves on the floor, in store order (a stack that
/// loses every piece is left out): the pieces kept ([`kept_count`] of [`lost_fraction`]`(overkill)`,
/// gold and what `kept` says whole) and, for weapons and armour with a condition, the condition left after
/// [`health_loss`] (`None` = full); its other properties ([`loose_extra`]) as they are. A restocking stack spills its count once: the loose item
/// carries no restock mark.
#[must_use]
pub fn spill_stacks(
    db: &RecordDb,
    stacks: &[ItemStack],
    seed: u64,
    overkill: f32,
    owned: bool,
    kept: impl Fn(&ItemStack) -> bool,
    p: &SpillParams,
) -> Vec<Spilled> {
    let lost = lost_fraction(overkill, p);
    let health_key = RecordId::new(ATTR_HEALTH);
    (0u64..)
        .zip(stacks)
        .filter_map(|(index, s)| {
            let kept = kept(s);
            let count = kept_count(s.count, lost, spill_draw(seed, index, draw::COUNT), kept || is_gold(&s.item));
            if count == 0 {
                return None;
            }
            let max = trade_item(db, &s.item)
                .filter(|t| matches!(t.class, MwItemClass::Weapon | MwItemClass::Armor))
                .and_then(|t| t.max_health);
            let recorded = s.attrs.get(&health_key);
            let health = match (max, recorded) {
                (Some(max), _) => {
                    let wear = health_loss(overkill, max, p);
                    (recorded.is_some() || wear > 0).then(|| (item_health(&s.attrs, max) - wear).max(0))
                }
                // What a lockpick or probe has left: its uses, which a break does not touch.
                (None, Some(AttrValue::Int(left))) => i32::try_from(*left).ok(),
                (None, _) => None,
            };
            Some(Spilled { item: s.item.clone(), loose: LooseItem { count, owned, health, charge: charge_left(&s.attrs), extra: loose_extra(&s.attrs) }, kept })
        })
        .collect()
}
