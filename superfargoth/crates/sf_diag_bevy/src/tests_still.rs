use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;

use super::{Seen, Still};

#[derive(Component, Default)]
struct Lamp(u32);
#[derive(Component)]
struct Lit;
#[derive(Resource, Default)]
struct Rules(u32);
#[derive(Resource)]
struct Absent;

fn looks(lamps: Query<&Lamp>) {
    assert_eq!(lamps.iter().count(), 3);
}
fn borrows_and_leaves(mut rules: ResMut<Rules>, mut lamps: Query<&mut Lamp>) {
    // Reached for, never written through.
    let _ = (&mut rules, lamps.iter_mut().count());
}
fn writes_an_equal_value(mut lamps: Query<&mut Lamp>) {
    for mut lamp in &mut lamps {
        lamp.0 = 0;
    }
}
fn writes_a_resource(mut rules: ResMut<Rules>) {
    rules.0 = 0;
}
fn inserts_by_command(lamps: Query<Entity, With<Lamp>>, mut commands: Commands) {
    commands.entity(lamps.iter().next().unwrap()).insert(Lit);
}
fn removes(lit: Query<Entity, With<Lit>>, mut commands: Commands) {
    for e in &lit {
        commands.entity(e).remove::<Lit>();
    }
}
fn commands_nothing(mut commands: Commands) {
    let _ = commands.reborrow();
}
fn held() {}
fn needs_one(_: Single<&Rules, With<Absent>>) {}
fn misses_a_resource(_: Res<Absent>) {}
fn never() -> bool {
    false
}

fn seen(report: &super::Report, name: &str) -> Seen {
    report.0.iter().find(|s| s.system.ends_with(&format!("::{name}"))).unwrap_or_else(|| panic!("{name} is watched")).clone()
}

#[test]
#[ignore = "needs system names: --features bevy_ecs/debug"]
fn a_system_that_marks_nothing_is_told_from_one_that_does() {
    let mut app = App::new();
    app.init_resource::<Rules>().add_systems(
        Update,
        (
            looks,
            borrows_and_leaves,
            writes_an_equal_value,
            writes_a_resource,
            (inserts_by_command, removes).chain(),
            commands_nothing,
            held.run_if(never),
            needs_one,
            misses_a_resource,
        ),
    );
    app.add_systems(FixedUpdate, looks);
    app.world_mut().spawn_batch([Lamp(0), Lamp(0), Lamp(0)]);
    app.finish();
    app.cleanup();
    let still = Still::watch(&mut app);
    app.update();
    still.start();
    for _ in 0..10 {
        app.update();
    }
    let report = still.report();

    for name in ["looks", "borrows_and_leaves", "commands_nothing"] {
        let s = seen(&report, name);
        assert_eq!((s.ran % 10, s.changed), (0, 0), "{s:?}");
    }
    for (name, what) in [("writes_an_equal_value", "Lamp"), ("writes_a_resource", "Rules"), ("inserts_by_command", "Lit"), ("removes", "(removed)")] {
        let s = seen(&report, name);
        assert_eq!((s.ran, s.changed, s.marked.get(what)), (10, 10, Some(&10)), "{s:?}");
    }
    for name in ["held", "needs_one"] {
        assert_eq!(seen(&report, name).ran, 0, "{name}");
    }
    let missed = seen(&report, "misses_a_resource");
    assert_eq!((missed.ran, missed.failed), (0, 10), "a failed system did not run");
    assert!(report.0.iter().filter(|s| s.schedule == "Update").all(|s| s.krate() == "sf_diag_bevy"), "{report:?}");
    assert!(report.details(10, "sf_diag_bevy").contains("failed every time it was started (schedule, times, system):\n  Update 10 "), "a failed system is named");
    assert_eq!(Seen { system: "Pipe(Pipe(a_crate::one, b::two), c::three)".into(), ..Seen::default() }.krate(), "a_crate");
    let table = report.table(10);
    assert!(table.contains("| Update | sf_diag_bevy | 10 | 7.0 | 3 | 4 | 1 |"), "{table}");
}
