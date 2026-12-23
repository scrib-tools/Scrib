//! What a player who does nothing costs (`docs/briefs/lane-gaps/perf-player.md`): tests that count runs and writes, never
//! time. [`system_counts`] says how many systems the player's plugin puts into each schedule.

use bevy_ecs::schedule::{InternedScheduleLabel, ScheduleLabel, Schedules};

use super::tests::app;
use super::*;

/// The systems [`add`] puts into each schedule of the main loop, with those of the plugins it brings along (enhanced input,
/// action, camera, controls, view model): Bevy's names are switched off in our builds, so this crate's own cannot be told
/// apart. What a change here adds or removes is the difference between two runs.
fn system_counts() -> Vec<(InternedScheduleLabel, usize)> {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), bevy_time::TimePlugin, bevy_input::InputPlugin, sf_console_bevy::sf_tunables_bevy::TunablesPlugin));
    app.add_plugins(AssetPlugin::default());
    let count = |app: &App| {
        let schedules = app.world().resource::<Schedules>();
        let of = |label: InternedScheduleLabel| (label, schedules.get(label).map_or(0, |s| s.graph().systems.iter().count()));
        [FixedUpdate.intern(), Update.intern(), RunFixedMainLoop.intern(), PreUpdate.intern(), PostUpdate.intern()].map(of)
    };
    let before = count(&app);
    add(&mut app, None, true, PlayerStart::default(), PlayerClips::default());
    count(&app).into_iter().zip(before).map(|((label, n), (_, b))| (label, n - b)).collect()
}

#[test]
fn the_player_plugin_fills_its_schedules() {
    let counts = system_counts();
    println!("systems of mw_player_bevy::add and its plugins: {counts:?}");
    assert!(counts.iter().take(3).all(|(_, n)| *n > 0), "{counts:?}");
}

/// How often something was written, by an observer or a change filter.
#[derive(Resource, Default)]
struct Writes(usize);

fn writes(app: &mut App) -> usize {
    std::mem::take(&mut app.world_mut().resource_mut::<Writes>().0)
}

/// A body standing on the level's floor under the fall guard and the input switch, landed.
fn standing() -> (App, Entity) {
    let (mut app, player) = app(60);
    app.insert_resource(Physics::default())
        .init_resource::<ActiveWorldspace>()
        .init_resource::<ArrivalSpot>()
        .init_resource::<Writes>()
        .insert_resource(PlayerMode { on: true, paused: false, body: Some(player), last_ground: None })
        .add_observer(|_: On<Insert<ContextActivity<PlayerControls>>>, mut n: ResMut<Writes>| n.0 += 1)
        .add_systems(Update, (guard_fall, controls_active).chain());
    app.world_mut().entity_mut(player).insert(PlayerBody);
    for _ in 0..60 {
        app.update();
    }
    (app, player)
}

fn listens(app: &App, player: Entity) -> bool {
    **app.world().get::<ContextActivity<PlayerControls>>(player).expect("the input context")
}

#[test]
fn a_standing_player_gets_no_new_activity() {
    let (mut app, player) = standing();
    assert!(app.world().resource::<PlayerMode>().last_ground.is_some(), "it stands");
    writes(&mut app);
    for _ in 0..100 {
        app.update();
    }
    assert_eq!(writes(&mut app), 0, "nothing changed: nothing inserted");
    // Walking moves the last ground every frame; the input switch does not follow it.
    for i in 0..100_u8 {
        app.world_mut().resource_mut::<PlayerMode>().last_ground = Some(WorldPos::ORIGIN.offset(Vec3::X * f32::from(i)));
        app.update();
    }
    assert_eq!(writes(&mut app), 0, "a changed mode with the same pause");
    assert!(listens(&app, player));
}

#[test]
fn a_pause_switches_the_input_once_and_a_revive_under_it_is_switched_off_again() {
    let (mut app, player) = standing();
    writes(&mut app);
    app.world_mut().resource_mut::<PlayerMode>().paused = true;
    for _ in 0..10 {
        app.update();
    }
    assert!(!listens(&app, player));
    assert_eq!(writes(&mut app), 1, "one insert for the pause");
    // `sf_death_bevy` brings the player back with its input on, whatever is open.
    app.world_mut().entity_mut(player).insert(ContextActivity::<PlayerControls>::ACTIVE);
    app.update();
    assert!(!listens(&app, player), "still paused");
    app.world_mut().resource_mut::<PlayerMode>().paused = false;
    app.update();
    assert!(listens(&app, player));
    // A dead body's input belongs to the death cycle.
    app.world_mut().entity_mut(player).insert((sf_death_bevy::Dead, ContextActivity::<PlayerControls>::INACTIVE));
    app.update();
    assert!(!listens(&app, player), "dead: left off");
}

/// The free camera's state is read every frame and written only when somebody switched it on.
#[test]
fn the_free_camera_is_switched_off_once() {
    let mut app = App::new();
    let body = app.world_mut().spawn(PlayerBody).id();
    app.insert_resource(PlayerMode { on: true, paused: false, body: Some(body), last_ground: None })
        .insert_resource(PlayerVisual { capsule: Handle::default(), nose: Handle::default(), material: Handle::default() })
        .insert_resource(sf_ui_bevy::UiKeymap(mw_controls_bevy::keymap()))
        .insert_resource(Physics::default())
        .init_resource::<PlayerStart>()
        .init_resource::<ArrivalSpot>()
        .init_resource::<Writes>()
        .add_systems(Update, (apply_mode, |q: Query<(), Changed<FreeCameraState>>, mut n: ResMut<Writes>| n.0 += q.iter().count()).chain());
    let root = app.world_mut().spawn_empty().id();
    let camera = app
        .world_mut()
        .spawn((GlobalTransform::default(), FreeCameraState::default(), mw_doors_bevy::DoorUser, ChildOf(root)))
        .id();
    let on = |app: &App| app.world().get::<FreeCameraState>(camera).unwrap().enabled;
    app.update();
    assert!(!on(&app));
    writes(&mut app);
    for _ in 0..100 {
        app.update();
    }
    assert_eq!(writes(&mut app), 0, "off already: not written");
    app.world_mut().get_mut::<FreeCameraState>(camera).unwrap().enabled = true;
    app.update();
    assert!(!on(&app), "whoever switches it on: off again");
}

/// The store is read when it changed and when a camera comes, not every frame; the values arrive all the same, and a
/// fighter's own turn limit lasts for the tick it was set in.
#[test]
fn a_still_store_is_read_once() {
    use sf_action::VIEW_FACING_TUNABLES;
    use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesAppExt, TunablesPlugin};

    use crate::camera_tune::{self, Part, StoreReads};
    let (mut app, player) = tests::app_setup(60, &mw_controls_bevy::keymap(), |app| {
        app.add_plugins(TunablesPlugin).register_tunables(VIEW_FACING_TUNABLES).init_resource::<StoreReads>();
        player_view::add(app);
        camera_tune::add(app, Part::Eye);
    });
    let camera = |app: &mut App| app.world_mut().spawn(PlayerCamera::new(player)).id();
    let set = |app: &mut App, name: &str, v: &str| app.world_mut().write_message(SetTunable::new(name, v, SetBy::Console)).is_some();
    let reads = |app: &mut App, frames: usize| {
        app.insert_resource(StoreReads::default());
        for _ in 0..frames {
            app.update();
        }
        let n = app.world().resource::<StoreReads>();
        (n.0, n.1)
    };
    let fov = |app: &App, cam| app.world().get::<PlayerCamera>(cam).unwrap().settings.fov_world;
    let limit = |app: &App| app.world().get::<ActionCharacter>(player).unwrap().params.view_turn_limit.to_degrees().round();
    app.add_systems(FixedUpdate, (|mut own: Local<bool>, mut c: Query<&mut ActionCharacter>| {
        *own = !*own;
        if *own {
            c.iter_mut().for_each(|mut c| c.params.view_turn_limit = 0.1);
        }
    }).in_set(ActionSystems::Command));
    let first = camera(&mut app);
    assert_eq!(reads(&mut app, 100), (1, 1));
    assert!(set(&mut app, "camera.fov_deg", "80") && set(&mut app, "move.view.turn_limit_deg", "70"));
    assert_eq!(reads(&mut app, 100), (1, 1), "a changed store");
    assert!((fov(&app, first) - 80.0).abs() < 1e-3);
    let seen = [(); 2].map(|()| {
        app.update();
        limit(&app)
    });
    assert!(seen.contains(&70.0) && seen.contains(&6.0), "its own limit for its tick, the store's again after it: {seen:?}");
    let second = camera(&mut app);
    assert_eq!(reads(&mut app, 100), (1, 0), "a camera that comes later");
    assert!((fov(&app, second) - 80.0).abs() < 1e-3);
}
