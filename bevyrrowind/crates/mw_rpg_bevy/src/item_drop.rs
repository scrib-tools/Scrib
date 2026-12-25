//! Dropping an item of the player's on the ground (superfargoth `inventory.md` "Verbs", INV4), the host's part: the
//! pieces leave the bag and lie in the world as one loose placement, the kind a broken crate spills
//! ([`place_loose`]), in one step, so no save ever sees them in both places or in neither. The normal take
//! (`inventory::apply_takes`) brings them back with their count, condition and charge, and whose soul a gem holds.
//!
//! What a player drops is never cleared: the placement has no reset stamp, unlike a spill's.
//!
//! - **Request, then host**: the screen's `Drop` becomes a [`DropItemRequest`]; [`apply_item_drops`] checks it, finds the
//!   place (the engine's [`drop_place_beside`]) and answers the screen, with the reason when it refuses.
//! - **What its script remembers** lies there with it (`dialogue/item_memory.rs`).
//! - **Its name in the use prompt** ([`name_lying`]): a filled soul gem says whose soul it holds, as in the bag.
//! - **The stolen mark** travels with the pieces: [`LooseMark`], which the crime host installs.

use std::sync::PoisonError;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemState;
use bevy_log::{info, warn};
use bevy_math::Quat;
use mw_game_core::player::{FocusUpdate, PlayerBody};
use mw_interaction::{LOOSE_STATE_OWNER, LooseItem};
use mw_player_bevy::{Focus, FocusRay};
use sf_action_bevy::ActionBody;
use sf_coords::WorldTransform;
use sf_physics_bevy::Physics;
pub use sf_player_bevy::drop::TUNABLES;
use sf_player_bevy::{DropSettings, DropSpots, add_drop_places, drop_place_beside, put_down};
use sf_records::RecordId;
use sf_rpg::{Holder, PlayerId, StackId};
use sf_ui_screens::{InventoryEvent, InventoryIntent, InventoryOutcome, InventoryScreen};
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, WorldOverlay};

use crate::window_work::came;
use crate::breakable::{loose_of, place_loose, spawn_live};
use crate::dialogue::{Rpg, item_memory};
use crate::inventory::ItemRecords;
use crate::inventory_ui::with_soul;

/// A player asks to put down `count` pieces of a stack of their own inventory.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropItemRequest {
    pub player: PlayerId,
    pub stack: StackId,
    pub count: u32,
}

/// What another host keeps in its own books about the player's pieces and wants to lie in the world with them (the crime
/// host: which ones are stolen, from whom). Called in the same step as the move, so the books and the bag always agree.
#[derive(Resource, Clone, Copy)]
pub struct LooseMark {
    /// The overlay owner of its blob on the placement.
    pub blob: &'static str,
    /// `count` pieces of an item leave the player, who held `held`: their mark, out of the books. `None`: nothing to keep.
    pub leave: fn(&mut World, PlayerId, &RecordId, count: u32, held: u32) -> Option<Vec<u8>>,
    /// A player takes the marked pieces: the mark goes back into the books.
    pub back: fn(&mut World, PlayerId, &RecordId, &[u8]),
    /// One of the `lying` pieces that carry `blob` broke: the mark of the rest, empty for none.
    pub shrink: fn(&[u8], lying: u32) -> Vec<u8>,
}

/// The tunables, the request and its host side; `item_use::add` orders the systems with its own.
pub(crate) fn add(app: &mut App) {
    add_drop_places(app);
    app.add_message::<DropItemRequest>();
    app.add_systems(Update, name_lying.in_set(FocusUpdate).after(FocusRay));
}

/// What lies in focus is named by its own pieces, not by its record alone. The focus ray names its target afresh each frame.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn name_lying(focus: Option<ResMut<Focus>>, overlay: Option<Res<WorldOverlay>>, records: Option<Res<ItemRecords>>) {
    let (Some(mut focus), Some(overlay), Some(records)) = (focus, overlay, records) else { return };
    let Some(target) = focus.target.as_mut() else { return };
    let overlay = overlay.0.read().unwrap_or_else(PoisonError::into_inner);
    let Some(loose) = overlay.state(PlacementId(target.handle.0), LOOSE_STATE_OWNER).and_then(LooseItem::decode) else { return };
    target.name = with_soul(&records.0, &loose.extra, std::mem::take(&mut target.name));
}

/// The inventory screen's `Drop` on the player's own inventory.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn request_item_drop(mut events: MessageReader<InventoryEvent>, screens: Query<&InventoryScreen>, mut out: MessageWriter<DropItemRequest>) {
    for event in events.read() {
        let InventoryIntent::Drop { stack, count } = event.intent else { continue };
        if let Ok(Holder::Player(player)) = screens.get(event.screen).map(|s| s.view.holder()) {
            out.write(DropItemRequest { player, stack, count });
        }
    }
}

/// Run condition of [`apply_item_drops`]: something is dropped, or spots of the last pause are still kept.
pub(crate) fn drops_due(mut asked: MessageReader<DropItemRequest>, spots: Res<DropSpots>) -> bool {
    came(&mut asked) | !spots.0.is_empty()
}

/// Host side of [`DropItemRequest`] (module docs).
pub fn apply_item_drops(world: &mut World, reader: &mut SystemState<MessageReader<'static, 'static, DropItemRequest>>) {
    let requests: Vec<DropItemRequest> = reader.get_mut(world).map(|mut r| r.read().copied().collect()).unwrap_or_default();
    if world.query::<&InventoryScreen>().iter(world).next().is_none() {
        // No bag is open: the pause is over, the next drop starts afresh.
        world.resource_mut::<DropSpots>().0.clear();
    }
    for request in requests {
        if request.player != PlayerId::HOST {
            warn!("drop: player {:?} has no inventory on this host", request.player);
            continue;
        }
        let shapeless = stack_has_no_model(world, request.stack);
        let place = if shapeless { None } else { player_drop_place(world) };
        let dropped = place.as_ref().and_then(|(ws, at)| drop_stack(world, request.stack, request.count, ws, *at));
        if let (Some((_, at)), Some(_)) = (&place, dropped) {
            world.resource_mut::<DropSpots>().0.push(at.pos);
        }
        let outcome = match (&place, dropped) {
            _ if shapeless => InventoryOutcome::Refused("inventory-refuse-no-model".to_owned()),
            (_, Some(_)) => InventoryOutcome::Dropped,
            (None, None) => InventoryOutcome::Refused("inventory-refuse-no-room".to_owned()),
            (Some(_), None) => InventoryOutcome::Refused("inventory-refuse-drop".to_owned()),
        };
        for mut screen in world.query::<&mut InventoryScreen>().iter_mut(world) {
            if screen.view.holder() == Holder::Player(request.player) {
                screen.answer(request.stack, outcome.clone());
            }
        }
    }
}

/// Whether the player's `stack` is an item with no model: lying in the world it could not be seen or taken back.
pub(crate) fn stack_has_no_model(world: &World, stack: StackId) -> bool {
    let (Some(db), Some(rpg)) = (world.get_resource::<ItemRecords>(), world.get_resource::<Rpg>()) else { return false };
    let Some(held) = rpg.state.pc.loadout.inventory().get(stack) else { return false };
    mw_world::source::resolve_base(&db.0, held.item.as_str()).is_some_and(|b| b.model.is_none())
}

/// Where the host player's drop goes now.
fn player_drop_place(world: &mut World) -> Option<(WorldspaceId, WorldTransform)> {
    let (feet, yaw) = {
        let body = world.query_filtered::<&ActionBody, With<PlayerBody>>().iter(world).next()?;
        (body.loco.position, body.loco.motion.yaw)
    };
    let ws = world.get_resource::<ActiveWorldspace>()?.0.clone()?;
    let settings = world.get_resource::<DropSettings>().copied().unwrap_or_default();
    let taken = world.get_resource::<DropSpots>().map(|s| s.0.clone()).unwrap_or_default();
    let pos = drop_place_beside(world.get_resource::<Physics>()?, feet, yaw, &settings, &taken)?;
    Some((ws, WorldTransform { pos, rotation: Quat::from_rotation_y(yaw), ..WorldTransform::IDENTITY }))
}

/// Drops `count` pieces of the player's `stack` at `at`; what was worn comes off with its last piece. `None`: nothing
/// changed (no such stack, not that many, nothing to lie on the ground, or a condition that is no number).
pub fn drop_stack(world: &mut World, stack: StackId, count: u32, worldspace: &WorldspaceId, at: WorldTransform) -> Option<PlacementId> {
    let db = world.get_resource::<ItemRecords>()?.0.clone();
    let held = world.get_resource::<Rpg>()?.state.pc.loadout.inventory().get(stack)?.clone();
    let loose = loose_of(&held.attrs, count)?;
    let overlay = world.get_resource::<WorldOverlay>()?.0.clone();
    let memory = world.resource::<Rpg>().stack_memory(stack).and_then(|m| m.encode());
    let had = u32::try_from(world.resource::<Rpg>().state.pc.loadout.count(&held.item)).unwrap_or(u32::MAX);
    let placement = {
        let mut overlay = overlay.write().unwrap_or_else(PoisonError::into_inner);
        let placement = put_down(&mut overlay, &mut world.resource_mut::<Rpg>().state.pc.loadout, stack, count, |overlay| {
            place_loose(overlay, &db, worldspace, &held.item, &loose, at)
        })?;
        if let Some(memory) = memory {
            overlay.set_state(placement.id, item_memory::STATE_OWNER, memory);
        }
        placement
    };
    info!("drop: {count} {} as {:032x}", held.item, placement.id.0);
    let id = placement.id;
    if let Some(mark) = world.get_resource::<LooseMark>().copied()
        && let Some(blob) = (mark.leave)(world, PlayerId::HOST, &held.item, count, had)
    {
        overlay.write().unwrap_or_else(PoisonError::into_inner).set_state(id, mark.blob, blob);
    }
    spawn_live(world, worldspace, vec![placement]);
    Some(id)
}
