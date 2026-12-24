//! What a room nobody touches costs (`docs/briefs/lane-gaps/perf-player.md`): which systems ran, by Bevy's own last run of
//! each, never time.

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::{InternedScheduleLabel, ScheduleLabel, Schedules};
use sf_coords::WorldTransform;
use sf_interaction::TagId;
use sf_interaction_bevy::{FurnitureRested, IndexChange};
use sf_world::PlacementId;

use crate::furniture_carry::{self, TOO_HEAVY};
use crate::tests_furniture_carry::{COUNTER, PIECE, frames, refused, room, tap_second};
use crate::{index, input, ladder, links, object_states};

/// When `system` last ran in `schedule`: Bevy leaves it alone while a condition holds the system back.
fn last_run<M>(app: &App, schedule: impl ScheduleLabel, system: impl IntoSystem<(), (), M>) -> Tick {
    let kind = IntoSystem::into_system(system).system_type();
    let schedule = app.world().resource::<Schedules>().get(schedule).expect("the schedule");
    let mut systems = schedule.systems().expect("it ran");
    systems.find(|(_, s)| s.system_type() == kind).expect("the system is registered").1.get_last_run()
}

/// The gates of a use, what follows a change of the index, what follows furniture at rest.
fn runs(app: &App) -> [[Tick; 2]; 3] {
    [
        [last_run(app, Update, furniture_carry::gate), last_run(app, Update, ladder::gate)],
        [last_run(app, FixedUpdate, links::restore), last_run(app, FixedUpdate, object_states::restore)],
        [last_run(app, FixedUpdate, index::follow_rested), last_run(app, FixedUpdate, furniture_carry::settle)],
    ]
}

/// Runs frames up to and with the next fixed tick.
fn next_tick(app: &mut App) {
    let ticks = |app: &App| last_run(app, FixedUpdate, input::candidates);
    let before = ticks(app);
    while ticks(app) == before {
        app.update();
    }
}

#[test]
fn a_room_nobody_touches_asks_nothing() {
    let (mut app, ..) = room(COUNTER);
    frames(&mut app, 30);
    let rest = runs(&app);
    let systems = |app: &App, schedule: InternedScheduleLabel| app.world().resource::<Schedules>().get(schedule).unwrap().systems().unwrap().count();
    println!("systems of the test room with sync points: FixedUpdate {}, Update {}", systems(&app, FixedUpdate.intern()), systems(&app, Update.intern()));
    frames(&mut app, 100);
    assert_eq!(runs(&app), rest, "100 frames: no use, no change, nothing moved");
    // The first use: a use waits for one frame only, so a gate that came a frame late would have let it through.
    tap_second(&mut app);
    assert_eq!(refused(&app), [TagId::of(TOO_HEAVY)]);
    let used = runs(&app);
    assert!(used[0][0] != rest[0][0] && used[0][1] != rest[0][1] && used[1..] == rest[1..]);
    // The first change of the index and the first piece at rest: in the next tick, and once.
    app.world_mut().write_message(IndexChange::unload(PlacementId(999)));
    next_tick(&mut app);
    let changed = runs(&app);
    assert!(changed[1][0] != rest[1][0] && changed[1][1] != rest[1][1] && changed[2] == rest[2]);
    let entries = |app: &App| app.world().resource_ref::<index::ResidentFurniture>().last_changed();
    let before = entries(&app);
    app.world_mut().write_message(FurnitureRested { placement: PIECE, pose: WorldTransform::IDENTITY });
    next_tick(&mut app);
    let settled = runs(&app);
    assert!(settled[2][0] != rest[2][0] && settled[2][1] != rest[2][1]);
    assert_ne!(entries(&app), before, "the piece's entry follows");
    frames(&mut app, 100);
    assert_eq!(runs(&app), settled, "and rest");
}
