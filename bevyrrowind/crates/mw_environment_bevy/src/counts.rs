//! For the tests that count what the fixed step does (`docs/briefs/lane-items/PERF-PLAN.md`): how often a system really ran,
//! read from the schedule itself, so that nothing in the game has to count.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::schedule::{InternedSystemSet, IntoSystemSet, Schedules, SystemSet};

/// When the one system of `set` in `FixedUpdate` last ran; `None` before the first fixed tick.
fn last_run(app: &App, set: InternedSystemSet) -> Option<Tick> {
    let schedule = app.world().resource::<Schedules>().get(FixedUpdate).expect("a fixed step");
    let mut systems = schedule.systems().ok()?;
    let keys = schedule.graph().systems_in_set(set).expect("the system is in the schedule");
    assert_eq!(keys.len(), 1);
    let (_, system) = systems.find(|(key, _)| keys.contains(key)).expect("the system");
    Some(system.get_last_run())
}

/// In how many of the next `updates` (one fixed tick each) `system` ran; `each` goes before every one. The fixed step has ticked before.
pub(crate) fn runs<M>(app: &mut App, system: impl IntoSystemSet<M>, updates: u32, mut each: impl FnMut(&mut App, u32)) -> u32 {
    let set = system.into_system_set().intern();
    let mut n = 0;
    for i in 0..updates {
        let before = last_run(app, set);
        each(app, i);
        app.update();
        assert!(before.is_some(), "tick once first");
        n += u32::from(last_run(app, set) != before);
    }
    n
}
