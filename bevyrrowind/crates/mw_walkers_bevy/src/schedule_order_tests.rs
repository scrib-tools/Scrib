//! The order the walkers' systems run in, as the game composes them (crate-splits.md S3a): every schedule's systems in
//! the executor's order, printed, so that a change of composition (the groups' own `add`) can be diffed before and
//! after. A measurement, not a limit: run it by name with `--ignored --nocapture`.

use bevy_app::{App, TaskPoolPlugin};
use bevy_ecs::schedule::Schedules;
use bevy_time::TimePlugin;
use sf_nav_bevy::{NavCorridorPlugin, NavPlugin, NavQueryPlugin};

#[test]
#[ignore = "measurement: prints every schedule's system order for the walkers' game composition (needs the install's bake)"]
fn print_the_walkers_schedule_order() {
    let (Some(baked), Some(vanilla)) = (mw_testkit::bake(), mw_testkit::vanilla()) else {
        return;
    };
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, NavPlugin, NavQueryPlugin, NavCorridorPlugin));
    crate::walkers::add(&mut app, vanilla.db.clone(), baked.store.clone(), baked.manifest.clone(), true);
    // Bevy's system names need its `debug` feature (another Bevy build): the executor's order is printed as each
    // system's type id, stable between two builds of the same function (a changed signature changes it).
    let world = app.world_mut();
    let mut schedules = world.remove_resource::<Schedules>().expect("the app's schedules");
    let mut lines: Vec<(String, Vec<String>)> = Vec::new();
    for (label, schedule) in schedules.iter_mut() {
        schedule.initialize(world).expect("the schedule builds");
        let names = schedule.systems().expect("initialized").map(|(_, s)| format!("{:?}", s.system_type())).collect();
        lines.push((format!("{label:?}"), names));
    }
    world.insert_resource(schedules);
    lines.sort_by(|a, b| a.0.cmp(&b.0));
    for (label, names) in lines {
        println!("== {label} ({})", names.len());
        for n in names {
            println!("{n}");
        }
    }
}
