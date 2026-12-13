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

/// Bevy's ambiguity detection over the same composition (`ScheduleGraph::conflicting_systems`, the list that
/// `ScheduleBuildSettings::ambiguity_detection` reports): every pair of systems with conflicting access and no order
/// between them, as `first -> second` in the executor's order (the order they run in when both are ready), with what they
/// conflict on. Sorted, so two builds diff line by line. The names need Bevy's `debug`: run it with
/// `--features bevy_ecs/debug` (another Bevy build), else every name prints as the feature-disabled placeholder.
#[test]
#[ignore = "measurement: prints every unordered conflicting pair of the walkers' game composition (needs the install's bake)"]
fn print_the_walkers_ambiguities() {
    let (Some(baked), Some(vanilla)) = (mw_testkit::bake(), mw_testkit::vanilla()) else {
        return;
    };
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, NavPlugin, NavQueryPlugin, NavCorridorPlugin));
    crate::walkers::add(&mut app, vanilla.db.clone(), baked.store.clone(), baked.manifest.clone(), true);
    let world = app.world_mut();
    let mut schedules = world.remove_resource::<Schedules>().expect("the app's schedules");
    let mut lines: Vec<String> = Vec::new();
    for (label, schedule) in schedules.iter_mut() {
        let mut settings = schedule.get_build_settings();
        settings.use_shortnames = false;
        settings.report_sets = false;
        schedule.set_build_settings(settings);
        schedule.initialize(world).expect("the schedule builds");
        // After the build the systems live in the executor's list, not in the graph: names and places come from it.
        let at: std::collections::HashMap<_, (usize, String)> = schedule
            .systems()
            .expect("initialized")
            .enumerate()
            .map(|(i, (key, system))| (key, (i, system.name().to_string())))
            .collect();
        let components = world.components();
        for (a, b, on) in schedule.graph().conflicting_systems().iter() {
            let (Some(a), Some(b)) = (at.get(a), at.get(b)) else {
                lines.push(format!("{label:?} | a system not in the executor's list"));
                continue;
            };
            let (first, second) = if a.0 <= b.0 { (&a.1, &b.1) } else { (&b.1, &a.1) };
            let mut on: Vec<String> = on.iter().map(|id| components.get_name(*id).map_or_else(|| format!("{id:?}"), |n| n.to_string())).collect();
            on.sort();
            lines.push(format!("{label:?} | {first} -> {second} | {}", on.join(", ")));
        }
    }
    world.insert_resource(schedules);
    lines.sort();
    println!("== ambiguities ({})", lines.len());
    for l in lines {
        println!("{l}");
    }
}
