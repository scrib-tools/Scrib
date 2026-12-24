//! For the tests that count what a frame does: how often a system really ran, read from the schedule itself.

use bevy_app::{App, Update};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::schedule::{InternedSystemSet, IntoSystemSet, Schedules, SystemSet};

pub(crate) fn of<M>(system: impl IntoSystemSet<M>) -> InternedSystemSet {
    system.into_system_set().intern()
}

/// When the one system of `set` in `Update` last ran.
fn last_run(app: &App, set: InternedSystemSet) -> Tick {
    let schedule = app.world().resource::<Schedules>().get(Update).expect("a frame");
    let keys = schedule.graph().systems_in_set(set).expect("the system is in the schedule");
    assert_eq!(keys.len(), 1);
    let mut systems = schedule.systems().expect("update once first");
    systems.find(|(key, _)| keys.contains(key)).expect("the system").1.get_last_run()
}

/// How many system runs of `systems` the next `frames` updates did; `each` goes before every one.
pub(crate) fn runs(app: &mut App, systems: &[InternedSystemSet], frames: u32, mut each: impl FnMut(&mut App, u32)) -> usize {
    let mut n = 0;
    for i in 0..frames {
        let before: Vec<Tick> = systems.iter().map(|s| last_run(app, *s)).collect();
        each(app, i);
        app.update();
        n += systems.iter().zip(before).filter(|(set, before)| last_run(app, **set) != *before).count();
    }
    n
}
