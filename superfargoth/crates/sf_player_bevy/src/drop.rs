//! Where a character puts things down, and the step that moves them out of its bag (`inventory.md` "Verbs", INV4).
//!
//! - [`drop_place`]: in front, on this side of what stands in the way, above the floor; [`drop_place_beside`]: the next of
//!   several. The distances are [`DropSettings`], tunables with [`add_drop_places`], or a game's own.
//! - [`put_down`]: the pieces are in the bag or in the world, never in both and never in neither.

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use sf_controller::{GroundProbe, ProbeQuery, forward};
use sf_coords::WorldPos;
use sf_rpg::{Loadout, StackId};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_world::{Placement, PlacementOverlay};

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

/// The distances as tunables, live in [`DropSettings`], and [`DropSpots`].
pub fn add_drop_places(app: &mut App) {
    app.init_resource::<DropSettings>().init_resource::<DropSpots>().register_tunables(TUNABLES);
    let _ = app.add_tunable(&SPACING_M).bind_resource(|s: &mut DropSettings, v| s.spacing = v);
    let _ = app.add_tunable(&AHEAD_M).bind_resource(|s: &mut DropSettings, v| s.ahead = v);
    let _ = app.add_tunable(&HAND_M).bind_resource(|s: &mut DropSettings, v| s.hand = v);
    let _ = app.add_tunable(&ROOM_M).bind_resource(|s: &mut DropSettings, v| s.room = v);
    let _ = app.add_tunable(&LIFT_M).bind_resource(|s: &mut DropSettings, v| s.lift = v);
    let _ = app.add_tunable(&REACH_M).bind_resource(|s: &mut DropSettings, v| s.reach = v);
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

/// Moves `count` pieces of `stack` into the world in one step; `place` puts them there and says what it placed. What was
/// held comes off with its last piece. `None`: nothing changed (no such stack, not that many, or no placement).
pub fn put_down(
    overlay: &mut PlacementOverlay,
    from: &mut Loadout,
    stack: StackId,
    count: u32,
    place: impl FnOnce(&mut PlacementOverlay) -> Option<Placement>,
) -> Option<Placement> {
    if count == 0 || from.inventory().get(stack)?.count < count {
        return None;
    }
    let placement = place(overlay)?;
    if from.take(stack, count).is_err() {
        overlay.remove(placement.id);
        return None;
    }
    Some(placement)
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
        add_drop_places(&mut app);
        app.update();
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id("items.drop.ahead_m").unwrap();
        t.set_noted(id, Value::Float(1.25), SetBy::Console, None).unwrap();
        app.update();
        assert!((app.world().resource::<DropSettings>().ahead - 1.25).abs() < 1e-6);
    }

    /// The pieces are in the bag or in the world: as many as asked, none when there are not that many or no place takes them.
    #[test]
    fn what_is_put_down_left_the_bag() {
        use sf_rpg::{Attrs, RecordId};
        use sf_world::{PlacementClass, PlacementFlags, PlacementId, RecordRef, WorldspaceId};
        let pear = RecordId::new("pear");
        let mut bag = Loadout::default();
        let stack = bag.add(pear.clone(), 3, Attrs::new()).unwrap();
        let mut overlay = PlacementOverlay::default();
        let place = |overlay: &mut PlacementOverlay| {
            let mut placement = Placement {
                id: PlacementId(0),
                base: RecordRef { kind: "fruit".into(), id: pear.clone() },
                model: None,
                transform: sf_coords::WorldTransform::IDENTITY,
                class: PlacementClass::Dynamic,
                flags: PlacementFlags::empty(),
            };
            placement.id = overlay.spawn(WorldspaceId::new("orchard"), placement.clone());
            Some(placement)
        };
        let lies = put_down(&mut overlay, &mut bag, stack, 2, place).expect("two of three");
        assert!(overlay.is_spawned(lies.id) && overlay.placed(lies.id).is_some());
        assert_eq!(bag.count(&pear), 1);
        let before = overlay.clone();
        assert!(put_down(&mut overlay, &mut bag, stack, 2, place).is_none(), "one is left");
        assert!(put_down(&mut overlay, &mut bag, stack, 0, place).is_none());
        assert!(put_down(&mut overlay, &mut bag, stack, 1, |_| None).is_none(), "nowhere to lie");
        assert_eq!((bag.count(&pear), overlay == before), (1, true));
    }
}
