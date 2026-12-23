//! Dropping an item of the player's on the ground (superfargoth `inventory.md` "Verbs", INV4), the host's part: the
//! pieces leave the bag and lie in the world as one loose placement, the kind a broken crate spills
//! ([`place_loose`]), in one step, so no save ever sees them in both places or in neither. The normal take
//! (`inventory::apply_takes`) brings them back with their count, condition and charge, and whose soul a gem holds.
//!
//! What a player drops is never cleared: the placement has no reset stamp, unlike a spill's.
//!
//! - **Request, then host**: the screen's `Drop` becomes a [`DropItemRequest`]; [`apply_item_drops`] checks it, finds the
//!   place ([`drop_place`]) and answers the screen, with the reason when it refuses.
//! - **Its name in the use prompt** ([`name_lying`]): a filled soul gem says whose soul it holds, as in the bag.
//! - **What its script remembers** lies there with it (`dialogue/item_memory.rs`).
//! - **The stolen mark** travels with the pieces: [`LooseMark`], which the crime host installs.

use std::sync::PoisonError;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemState;
use bevy_log::{info, warn};
use bevy_math::{Quat, Vec3};
use mw_game_core::player::{FocusUpdate, PlayerBody};
use mw_interaction::{LOOSE_STATE_OWNER, LooseItem};
use mw_player_bevy::{Focus, FocusRay};
use mw_rpg::ATTR_HEALTH;
use sf_action_bevy::ActionBody;
use sf_controller::{GroundProbe, ProbeQuery, forward};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics_bevy::Physics;
use sf_records::RecordId;
use sf_rpg::{AttrValue, Holder, PlayerId, StackId};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_ui_screens::{InventoryEvent, InventoryIntent, InventoryOutcome, InventoryScreen};
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, WorldOverlay};

use crate::breakable::{charge_left, loose_extra, place_loose, spawn_live};
use crate::dialogue::{Rpg, item_memory};
use crate::inventory::ItemRecords;
use crate::inventory_ui::with_soul;

macro_rules! drop_distance {
    ($name:ident, $id:literal, $default:literal, $min:literal, $max:literal, $doc:literal) => {
        #[doc = $doc]
        pub const $name: Def<f32> = def!(float $id = $default)
            .range($min, $max)
            .unit(Unit::Meters)
            .help($doc)
            .source(Source::Guess)
            .scope(Scope::Dev)
            .net(Net::Gameplay)
            .lifetime(Lifetime::Live);
    };
}
drop_distance!(AHEAD_M, "items.drop.ahead_m", 0.7, 0.0, 2.0, "How far in front of the player a dropped item lands, when nothing is in the way");
drop_distance!(HAND_M, "items.drop.hand_m", 0.9, 0.2, 1.8, "Height above the player's feet a dropped item is let go from: what is lower does not stop it");
drop_distance!(ROOM_M, "items.drop.room_m", 0.15, 0.02, 0.5, "Room a dropped item keeps to walls and other things around it");
drop_distance!(LIFT_M, "items.drop.lift_m", 0.2, 0.0, 1.0, "Height above the floor a dropped item falls from");
drop_distance!(REACH_M, "items.drop.reach_m", 1.5, 0.2, 10.0, "How far below the player's feet the floor in front may be; deeper, the item lands at the feet");

drop_distance!(SPACING_M, "items.drop.spacing_m", 0.3, 0.05, 1.0, "How far apart items dropped one after the other lie, so none sits inside another");

/// Every tunable of the drop, for the game catalog.
pub const TUNABLES: &[&dyn AnyDef] = &[&AHEAD_M, &HAND_M, &ROOM_M, &LIFT_M, &REACH_M, &SPACING_M];

/// Where the drops of this pause lie (cleared once no inventory screen is open), so the next one goes beside them.
#[derive(Resource, Default, Debug)]
pub struct DropSpots(pub Vec<WorldPos>);

/// The live distances, metres (the tunables' docs say what each is).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct DropSettings {
    pub ahead: f32,
    pub hand: f32,
    pub room: f32,
    pub lift: f32,
    pub reach: f32,
    pub spacing: f32,
}

impl Default for DropSettings {
    fn default() -> Self {
        Self {
            ahead: AHEAD_M.default_value(),
            hand: HAND_M.default_value(),
            room: ROOM_M.default_value(),
            lift: LIFT_M.default_value(),
            reach: REACH_M.default_value(),
            spacing: SPACING_M.default_value(),
        }
    }
}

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
    app.init_resource::<DropSettings>().init_resource::<DropSpots>().register_tunables(TUNABLES).add_message::<DropItemRequest>();
    app.add_systems(Update, name_lying.in_set(FocusUpdate).after(FocusRay));
    let _ = app.add_tunable(&SPACING_M).bind_resource(|s: &mut DropSettings, v| s.spacing = v);
    let _ = app.add_tunable(&AHEAD_M).bind_resource(|s: &mut DropSettings, v| s.ahead = v);
    let _ = app.add_tunable(&HAND_M).bind_resource(|s: &mut DropSettings, v| s.hand = v);
    let _ = app.add_tunable(&ROOM_M).bind_resource(|s: &mut DropSettings, v| s.room = v);
    let _ = app.add_tunable(&LIFT_M).bind_resource(|s: &mut DropSettings, v| s.lift = v);
    let _ = app.add_tunable(&REACH_M).bind_resource(|s: &mut DropSettings, v| s.reach = v);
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

/// Above the floor in front of `feet`, on this side of whatever stands in the way; at the feet when the floor in front is too
/// far down. `None`: no floor in reach at all (the item would fall out of the world).
#[must_use]
pub fn drop_place(probe: &impl GroundProbe, feet: WorldPos, yaw: f32, s: &DropSettings) -> Option<WorldPos> {
    place_at(probe, feet, yaw, s, 0.0, 0.0)
}

/// [`drop_place`] moved `side` metres to the player's right (a wall in that way stops it: `None`) and `extra` metres further
/// ahead, each way still checked against walls and floor.
fn place_at(probe: &impl GroundProbe, feet: WorldPos, yaw: f32, s: &DropSettings, side: f32, extra: f32) -> Option<WorldPos> {
    let mut hand = feet.offset(Vec3::Y * s.hand);
    if side != 0.0 {
        let right = Quat::from_rotation_y(yaw) * Vec3::X * side.signum();
        if probe.probe_one(ProbeQuery::sphere(hand, right, side.abs(), s.room)).is_some() {
            return None;
        }
        hand = hand.offset(right * side.abs());
    }
    let reach = s.ahead + extra;
    let ahead = probe.probe_one(ProbeQuery::sphere(hand, forward(yaw), reach, s.room)).map_or(reach, |hit| hit.distance.clamp(0.0, reach));
    [ahead, 0.0].into_iter().find_map(|ahead| {
        let from = hand.offset(forward(yaw) * ahead);
        let floor = probe.probe_one(ProbeQuery::sphere(from, Vec3::NEG_Y, s.hand + s.reach, s.room))?;
        // The sphere's centre over the floor, then up to the lift, never above the hand.
        Some(from.offset(Vec3::NEG_Y * (floor.distance - s.lift).max(0.0)))
    })
}

/// Rows of places tried, and places in a row (centre, then right and left in turn).
// tunables: const (search capacity: how many places beside each other are tried before the drop is refused)
const ROWS: usize = 3;
// tunables: const (as above)
const PER_ROW: usize = 5;

/// [`drop_place`] for the next of several drops in one pause: the first place (centre, right, left, then a row further
/// ahead) at least `s.spacing` from every spot in `taken` and still before walls and pits. `None`: none is free.
#[must_use]
#[allow(clippy::cast_precision_loss)] // counts of a handful
pub fn drop_place_beside(probe: &impl GroundProbe, feet: WorldPos, yaw: f32, s: &DropSettings, taken: &[WorldPos]) -> Option<WorldPos> {
    if taken.is_empty() {
        return drop_place(probe, feet, yaw, s);
    }
    for row in 0..ROWS {
        for n in 0..PER_ROW {
            let side = if n == 0 { 0.0 } else { (n.div_ceil(2) as f32) * s.spacing * if n % 2 == 1 { 1.0 } else { -1.0 } };
            let Some(pos) = place_at(probe, feet, yaw, s, side, row as f32 * s.spacing) else { continue };
            let free = taken.iter().all(|t| {
                let d = t.delta(pos).as_vec3();
                d.x.hypot(d.z) >= s.spacing - 1e-4
            });
            if free {
                return Some(pos);
            }
        }
    }
    None
}

/// Drops `count` pieces of the player's `stack` at `at`; what was worn comes off with its last piece. `None`: nothing
/// changed (no such stack, not that many, nothing to lie on the ground, or a condition that is no number).
pub fn drop_stack(world: &mut World, stack: StackId, count: u32, worldspace: &WorldspaceId, at: WorldTransform) -> Option<PlacementId> {
    let db = world.get_resource::<ItemRecords>()?.0.clone();
    let held = world.get_resource::<Rpg>()?.state.pc.loadout.inventory().get(stack)?.clone();
    if count == 0 || count > held.count {
        return None;
    }
    let health = match held.attrs.get(&RecordId::new(ATTR_HEALTH)) {
        Some(AttrValue::Int(h)) => Some(i32::try_from(*h).ok()?),
        Some(_) => return None,
        None => None,
    };
    let loose = LooseItem { count, owned: false, health, charge: charge_left(&held.attrs), extra: loose_extra(&held.attrs) };
    let overlay = world.get_resource::<WorldOverlay>()?.0.clone();
    let memory = world.resource::<Rpg>().stack_memory(stack).and_then(|m| m.encode());
    let had = u32::try_from(world.resource::<Rpg>().state.pc.loadout.count(&held.item)).unwrap_or(u32::MAX);
    let placement = {
        let mut overlay = overlay.write().unwrap_or_else(PoisonError::into_inner);
        let placement = place_loose(&mut overlay, &db, worldspace, &held.item, &loose, at)?;
        if let Err(e) = world.resource_mut::<Rpg>().state.pc.loadout.take(stack, count) {
            warn!("drop {}: {e:?}", held.item);
            overlay.remove(placement.id);
            return None;
        }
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

#[cfg(test)]
mod tests {
    use sf_controller::GroundHit;

    use super::*;

    /// A floor rising `slope` per metre along +Z, gone past `edge`, and a wall across the way at `wall`.
    #[derive(Clone, Copy)]
    struct Room {
        slope: f32,
        edge: f32,
        wall: f32,
    }

    impl GroundProbe for Room {
        fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
            for (q, out) in queries.iter().zip(out) {
                let at = WorldPos::default().delta(q.origin).as_vec3();
                let d = if q.dir.y < -0.5 {
                    if at.z > self.edge { f32::MAX } else { at.y - at.z * self.slope - q.radius * self.slope.hypot(1.0) }
                } else if q.dir.z > 0.5 {
                    self.wall - at.z - q.radius
                } else {
                    f32::MAX // a wall across the way does not stop a step sideways
                };
                let hit = || GroundHit::new(q.origin.offset(q.dir * d), -q.dir, d, sf_physics_surface());
                *out = (d <= q.max).then(hit);
            }
        }
    }

    fn sf_physics_surface() -> sf_controller::SurfaceId {
        sf_controller::SurfaceId::DEFAULT
    }

    fn land(room: &Room, s: &DropSettings) -> Option<Vec3> {
        drop_place(room, WorldPos::default(), 0.0, s).map(|p| WorldPos::default().delta(p).as_vec3())
    }

    /// In front on a free floor; before a wall; above a rising slope; at the feet before a pit; refused over nothing. The
    /// live distances move it.
    #[test]
    fn a_drop_lands_in_front_on_the_players_side_and_above_the_floor() {
        let s = DropSettings::default();
        let flat = Room { slope: 0.0, edge: 9.0, wall: 9.0 };
        let free = land(&flat, &s).unwrap();
        assert!((free.z - s.ahead).abs() < 1e-3 && free.y >= s.lift, "{free}");
        let wall = land(&Room { wall: 0.4, ..flat }, &s).unwrap();
        assert!(wall.z > 0.0 && wall.z <= 0.4 - s.room + 1e-3, "{wall}");
        let hill = land(&Room { slope: 0.8, ..flat }, &s).unwrap();
        assert!(hill.y > hill.z * 0.8, "{hill}");
        let pit = land(&Room { edge: 0.3, ..flat }, &s).unwrap();
        assert!(pit.z.abs() < 1e-3, "{pit}");
        assert_eq!(land(&Room { edge: -1.0, ..flat }, &s), None);
        assert!((land(&flat, &DropSettings { ahead: 1.5, ..s }).unwrap().z - 1.5).abs() < 1e-3);
    }

    /// Four drops in one pause: in the open and against a wall they lie apart by the spacing, none past the wall or the pit.
    #[test]
    fn several_drops_in_one_pause_lie_beside_each_other() {
        let s = DropSettings::default();
        let flat = Room { slope: 0.0, edge: 9.0, wall: 9.0 };
        for (name, room) in [("open", flat), ("wall", Room { wall: 0.4, ..flat }), ("pit", Room { edge: 0.3, ..flat })] {
            let mut taken: Vec<WorldPos> = Vec::new();
            for n in 0..4 {
                let at = drop_place_beside(&room, WorldPos::default(), 0.0, &s, &taken).unwrap_or_else(|| panic!("{name}: drop {n} has a place"));
                let v = WorldPos::default().delta(at).as_vec3();
                assert!(room.wall - v.z >= s.room - 1e-3 && v.z <= room.edge, "{name}: before the wall and the pit: {v}");
                for other in &taken {
                    let d = other.delta(at).as_vec3();
                    assert!(d.x.hypot(d.z) >= s.spacing - 1e-3, "{name}: drop {n} sits inside another: {d}");
                }
                taken.push(at);
            }
        }
        // The spacing is the tunable: a wider one spreads them further.
        let wide = DropSettings { spacing: 0.6, ..s };
        let a = drop_place_beside(&flat, WorldPos::default(), 0.0, &wide, &[WorldPos::default().offset(Vec3::new(0.0, 0.2, wide.ahead))]).unwrap();
        let v = WorldPos::default().delta(a).as_vec3();
        assert!(v.x.abs() >= 0.59 || (v.z - wide.ahead).abs() >= 0.59, "{v}");
    }

    #[test]
    fn the_drop_tunables_reach_the_settings() {
        use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin, Value};
        let mut app = App::new();
        app.add_plugins(TunablesPlugin);
        add(&mut app);
        app.update();
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id("items.drop.ahead_m").unwrap();
        t.set_noted(id, Value::Float(1.25), SetBy::Console, None).unwrap();
        app.update();
        assert!((app.world().resource::<DropSettings>().ahead - 1.25).abs() < 1e-6);
    }
}
