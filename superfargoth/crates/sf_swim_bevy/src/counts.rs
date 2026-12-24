//! For the tests that count what the fixed step does: how often a system really ran, read from the schedule itself.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::schedule::{InternedSystemSet, IntoSystemSet, Schedules, SystemSet};

pub(crate) fn of<M>(system: impl IntoSystemSet<M>) -> InternedSystemSet {
    system.into_system_set().intern()
}

/// When the one system of `set` in `FixedUpdate` last ran.
fn last_run(app: &App, set: InternedSystemSet) -> Tick {
    let schedule = app.world().resource::<Schedules>().get(FixedUpdate).expect("a fixed step");
    let keys = schedule.graph().systems_in_set(set).expect("the system is in the schedule");
    assert_eq!(keys.len(), 1);
    let mut systems = schedule.systems().expect("tick once first");
    systems.find(|(key, _)| keys.contains(key)).expect("the system").1.get_last_run()
}

/// In how many of the next `updates` (one fixed tick each) each of `systems` ran; `each` goes before every one.
pub(crate) fn runs(app: &mut App, systems: &[InternedSystemSet], updates: u32, mut each: impl FnMut(&mut App, u32)) -> Vec<u32> {
    let mut n = vec![0; systems.len()];
    for i in 0..updates {
        let before: Vec<Tick> = systems.iter().map(|s| last_run(app, *s)).collect();
        each(app, i);
        app.update();
        for ((n, set), before) in n.iter_mut().zip(systems).zip(before) {
            *n += u32::from(last_run(app, *set) != before);
        }
    }
    n
}
