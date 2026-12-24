//! For the tests that count what a schedule does: how often a system really ran, read from the schedule itself.

use bevy_app::App;
use bevy_ecs::change_detection::Tick;
use bevy_ecs::schedule::{InternedScheduleLabel, InternedSystemSet, IntoSystemSet, ScheduleLabel, Schedules, SystemSet};

/// One system in its schedule.
#[derive(Clone, Copy)]
pub(crate) struct Watched(InternedScheduleLabel, InternedSystemSet);

pub(crate) fn of<M>(schedule: impl ScheduleLabel, system: impl IntoSystemSet<M>) -> Watched {
    Watched(schedule.intern(), system.into_system_set().intern())
}

impl Watched {
    fn last_run(self, app: &App) -> Tick {
        let schedule = app.world().resource::<Schedules>().get(self.0).expect("the schedule");
        let keys = schedule.graph().systems_in_set(self.1).expect("the system is in the schedule");
        assert_eq!(keys.len(), 1);
        let mut systems = schedule.systems().expect("tick once first");
        systems.find(|(key, _)| keys.contains(key)).expect("the system").1.get_last_run()
    }
}

/// In how many of the next `updates` each of `systems` ran.
pub(crate) fn runs<const N: usize>(app: &mut App, systems: [Watched; N], updates: u32) -> [u32; N] {
    let mut n = [0; N];
    for _ in 0..updates {
        let before = systems.map(|s| s.last_run(app));
        app.update();
        for (i, s) in systems.iter().enumerate() {
            n[i] += u32::from(s.last_run(app) != before[i]);
        }
    }
    n
}
