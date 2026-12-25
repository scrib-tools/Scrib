//! Live hide and show on the crossing scene ([`crate::link_cross`]'s tests: a real `Streaming`, bodies as `attach` leaves
//! them), one fixed tick a frame.

use std::time::Duration;

use bevy_ecs::message::{MessageCursor, Messages};
use bevy_math::{Quat, Vec3};
use bevy_time::{Fixed, Time, TimeUpdateStrategy};
use sf_ai::LogicalState;
use sf_controller_bevy::Mover;
use sf_ids::GameInstant;
use sf_world::{Location, Placement};
use sf_world_bevy::StartTravel;

use super::*;
use crate::link_cross::tests::{AWAY_X, HOME_X, ID, Scene, move_outside_anchors, out_at, outside, scene_with, settle_steady};

/// Who stands in [`ID`]'s cell too.
const NEIGHBOUR: PlacementId = PlacementId(60);

fn scene() -> Scene {
    let mut s = scene_with(false, &[(NEIGHBOUR, HOME_X - 1.0)]);
    s.app
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    add(&mut s.app);
    s.app.update();
    s
}

/// What a script's `Enable` (`on`) or `Disable` does.
fn set(s: &mut Scene, id: PlacementId, on: bool) {
    let world = s.app.world_mut();
    let changed = world.resource::<WorldOverlay>().0.write().unwrap_or_else(PoisonError::into_inner).set_disabled(id, !on);
    if changed {
        world.resource_mut::<Toggled>().push(id);
    }
}

fn bodies(s: &mut Scene, id: PlacementId) -> usize {
    let world = s.app.world_mut();
    world.query::<&CharacterPlacement>().iter(world).filter(|p| p.0 == id).count()
}

fn body(s: &mut Scene, id: PlacementId) -> Entity {
    person(s.app.world_mut(), id).expect("a body")
}

fn waiting(s: &Scene) -> bool {
    !s.app.world().resource::<Toggled>().is_empty()
}

fn settle(s: &mut Scene) {
    settle_steady(&mut s.app);
    assert!(!waiting(s), "nothing left to do");
}

fn stops(s: &Scene, cursor: &mut MessageCursor<ScriptFight>) -> usize {
    cursor.read(s.app.world().resource::<Messages<ScriptFight>>()).count()
}

fn stored() -> LogicalState {
    LogicalState::new(Location::new(outside(), out_at(HOME_X)), GameInstant::ZERO)
}

#[test]
fn someone_hidden_leaves_at_once_and_comes_back_where_they_stood() {
    let mut s = scene();
    let (walker, neighbour) = (body(&mut s, ID), body(&mut s, NEIGHBOUR));
    let stood = out_at(HOME_X + 1.5);
    s.app.world_mut().get_mut::<Mover>(walker).unwrap().loco.position = stood;
    let mut fights = MessageCursor::default();

    set(&mut s, ID, false);
    s.app.update();
    assert_eq!(bodies(&mut s, ID), 0, "gone the next tick");
    assert_eq!(stops(&s, &mut fights), 1, "their fights end");
    assert_eq!(body(&mut s, NEIGHBOUR), neighbour, "who stood beside them did not move");
    assert!(!s.app.world().resource::<ResidentActors>().has_away(), "nobody walks them on unseen");
    settle(&mut s);

    set(&mut s, ID, true);
    settle(&mut s);
    let back = body(&mut s, ID);
    assert_eq!(bodies(&mut s, ID), 1);
    let gap = s.app.world().get::<Mover>(back).unwrap().loco.position.delta_f32(stood).length();
    assert!(gap < 0.01, "{gap} m from where they stood");
    assert_eq!(body(&mut s, NEIGHBOUR), neighbour);

    // Again, from the batch of their own they came back in.
    set(&mut s, ID, false);
    settle(&mut s);
    assert_eq!((bodies(&mut s, ID), bodies(&mut s, NEIGHBOUR)), (0, 1));
}

/// Put elsewhere in the same loaded place, and into one that is not loaded: one body, at the new spot.
#[test]
fn someone_put_elsewhere_stands_there() {
    for (x, loaded) in [(HOME_X + 4.0, true), (AWAY_X, false)] {
        let mut s = scene();
        let mut fights = MessageCursor::default();
        let to = out_at(x);
        let mut placement = held_placement(s.app.world().resource::<ResidentActors>(), s.app.world().resource::<WorldOverlay>(), ID).unwrap();
        placement.transform.pos = to;
        s.app.world_mut().resource_mut::<Moved>().push(outside(), placement);
        settle(&mut s);
        assert!(s.app.world().resource::<Moved>().is_empty());
        assert_eq!(stops(&s, &mut fights), 0, "a fight goes on");
        assert_eq!(bodies(&mut s, ID), usize::from(loaded));
        if !loaded {
            move_outside_anchors(&mut s, AWAY_X);
            assert_eq!(bodies(&mut s, ID), 1, "there once their place loads");
        }
        let there = body(&mut s, ID);
        let gap = s.app.world().get::<Mover>(there).unwrap().loco.position.delta_f32(to).length();
        assert!(gap < 0.01, "{gap} m from where the script put them");
        if !loaded {
            move_outside_anchors(&mut s, HOME_X);
            assert_eq!((bodies(&mut s, ID), bodies(&mut s, NEIGHBOUR)), (0, 1), "no twin at home");
        }
    }
}

#[test]
fn hidden_and_shown_in_one_tick_changes_nothing() {
    let mut s = scene();
    let walker = body(&mut s, ID);
    set(&mut s, ID, false);
    set(&mut s, ID, true);
    settle(&mut s);
    assert_eq!(body(&mut s, ID), walker, "the same body");
}

#[test]
fn whom_the_player_talks_to_stays_until_the_talk_is_over() {
    #[derive(Resource)]
    struct Talking;
    let mut s = scene();
    s.app.insert_resource(Talking).insert_resource(HideWaits(Arc::new(|world, key| {
        world.contains_resource::<Talking>() && key == ActorKey(ID.0)
    })));
    let mut fights = MessageCursor::default();
    set(&mut s, ID, false);
    let mut ended = 0;
    for _ in 0..5 {
        s.app.update();
        ended += stops(&s, &mut fights);
    }
    assert_eq!((bodies(&mut s, ID), ended), (1, 1), "still there, told once");
    s.app.world_mut().remove_resource::<Talking>();
    settle(&mut s);
    assert_eq!(bodies(&mut s, ID), 0);
}

#[test]
fn hidden_while_their_place_loads() {
    let mut s = scene();
    move_outside_anchors(&mut s, AWAY_X);
    assert_eq!(bodies(&mut s, ID), 0);
    // Every moment of the load, from before its fetch to after its last step.
    for frames in 0..12 {
        for anchor in s.outside {
            s.app.world_mut().entity_mut(anchor).insert(sf_world_bevy::to_grid(out_at(HOME_X)));
        }
        for _ in 0..frames {
            s.app.update();
        }
        set(&mut s, ID, false);
        settle(&mut s);
        assert_eq!((bodies(&mut s, ID), bodies(&mut s, NEIGHBOUR)), (0, 1), "hidden {frames} frames into the load");
        set(&mut s, ID, true);
        settle(&mut s);
        assert_eq!(bodies(&mut s, ID), 1, "shown again ({frames})");
        move_outside_anchors(&mut s, AWAY_X);
    }
}

#[test]
fn shown_while_their_place_loads_they_come_once() {
    let mut s = scene();
    for frames in 0..12 {
        move_outside_anchors(&mut s, AWAY_X);
        set(&mut s, ID, false);
        settle(&mut s);
        for anchor in s.outside {
            s.app.world_mut().entity_mut(anchor).insert(sf_world_bevy::to_grid(out_at(HOME_X)));
        }
        for _ in 0..frames {
            s.app.update();
        }
        set(&mut s, ID, true);
        settle(&mut s);
        assert_eq!(bodies(&mut s, ID), 1, "shown {frames} frames into the load");
    }
}

#[test]
fn hidden_before_their_place_loads_and_shown_in_it() {
    let mut s = scene();
    move_outside_anchors(&mut s, AWAY_X);
    set(&mut s, ID, false);
    settle(&mut s);
    move_outside_anchors(&mut s, HOME_X);
    assert_eq!((bodies(&mut s, ID), bodies(&mut s, NEIGHBOUR)), (0, 1));
    set(&mut s, ID, true);
    settle(&mut s);
    assert_eq!(bodies(&mut s, ID), 1);
}

#[test]
fn someone_hidden_without_a_body_is_no_longer_stored() {
    let mut s = scene();
    move_outside_anchors(&mut s, AWAY_X);
    let key = ActorKey(ID.0);
    s.app.world_mut().resource_mut::<AiLogical>().insert(key, stored());
    set(&mut s, ID, false);
    settle(&mut s);
    assert!(!s.app.world().resource::<AiLogical>().contains(key));
    move_outside_anchors(&mut s, HOME_X);
    assert_eq!(bodies(&mut s, ID), 0);
}

/// Seen from afar, in a cell that is not active: they stay until it is, or until it unloads.
#[test]
fn someone_far_off_goes_once_their_place_is_active_or_gone() {
    for comes_near in [true, false] {
        let mut s = scene();
        let [_, gameplay] = s.outside;
        s.app.world_mut().entity_mut(gameplay).insert(sf_world_bevy::to_grid(out_at(AWAY_X)));
        settle(&mut s);
        let cell = s.app.world().resource::<Streaming>().partition(&outside()).cell_of(out_at(HOME_X));
        assert_eq!(s.app.world().resource::<Streaming>().scheduler().level(&outside(), cell), Level::Near);
        set(&mut s, ID, false);
        settle_steady(&mut s.app);
        assert!(waiting(&s) && bodies(&mut s, ID) == 1, "still in sight");
        move_outside_anchors(&mut s, if comes_near { HOME_X } else { AWAY_X });
        settle(&mut s);
        assert_eq!(bodies(&mut s, ID), 0);
        assert!(!s.app.world().resource::<ResidentActors>().has_away());
        set(&mut s, ID, true);
        move_outside_anchors(&mut s, HOME_X);
        settle(&mut s);
        assert_eq!(bodies(&mut s, ID), 1);
    }
}

/// A body that crossed into another cell hangs under that cell's group, not in a batch.
#[test]
fn a_rehomed_body_is_its_own_root() {
    let mut s = scene();
    let walker = body(&mut s, ID);
    let batch = s.app.world().get::<ChildOf>(walker).unwrap().parent();
    let (ws, cell, root) = place_of(s.app.world(), walker).unwrap();
    assert_eq!((ws, root), (outside(), walker));
    let below = s.app.world_mut().spawn(ChildOf(walker)).id();
    assert_eq!(place_of(s.app.world(), below).unwrap().2, walker, "from an entity below the root");
    let group = s.app.world().get::<ChildOf>(batch).unwrap().parent();
    s.app.world_mut().entity_mut(walker).insert(ChildOf(group));
    let (_, there, root) = place_of(s.app.world(), walker).unwrap();
    assert_eq!((there, root), (cell, walker));
    set(&mut s, ID, false);
    settle(&mut s);
    assert_eq!((bodies(&mut s, ID), bodies(&mut s, NEIGHBOUR)), (0, 1));
}

#[test]
fn a_load_forgets_what_was_waiting() {
    let mut s = scene();
    s.app.insert_resource(HideWaits(Arc::new(|_, _| true)));
    set(&mut s, ID, false);
    s.app.update();
    assert!(waiting(&s));
    *s.app.world().resource::<WorldOverlay>().0.write().unwrap_or_else(PoisonError::into_inner) = sf_world::PlacementOverlay::new();
    let to = Location::new(outside(), out_at(HOME_X));
    let traveler = s.outside[0];
    s.app.world_mut().write_message(StartTravel { traveler, to, rotation: Quat::IDENTITY, reload: true, party: false });
    for _ in 0..600 {
        s.app.update();
    }
    settle(&mut s);
    assert_eq!((bodies(&mut s, ID), bodies(&mut s, NEIGHBOUR)), (1, 1), "as the loaded world has them");
}

/// Destroyed or taken since: nothing to show. A class without an entry waits for its cell's next load.
#[test]
fn what_is_gone_or_of_another_class_is_left_alone() {
    let mut s = scene();
    set(&mut s, ID, false);
    settle(&mut s);
    s.app.world().resource::<WorldOverlay>().0.write().unwrap_or_else(PoisonError::into_inner).remove(ID);
    set(&mut s, ID, true);
    s.app.world_mut().resource_mut::<Toggled>().push(ID);
    settle(&mut s);
    assert_eq!(bodies(&mut s, ID), 0);

    let crate_id = PlacementId(70);
    let mut thing: Placement = s.app.world().resource::<HiddenPlacements>().get(ID).unwrap().1.placement;
    (thing.id, thing.class) = (crate_id, PlacementClass::Dynamic);
    thing.transform.scale = Vec3::ONE;
    s.app.world().resource::<WorldOverlay>().0.write().unwrap_or_else(PoisonError::into_inner).place(outside(), thing);
    set(&mut s, crate_id, false);
    set(&mut s, crate_id, true);
    settle(&mut s);
}
