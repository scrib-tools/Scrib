//! What the styling costs while nothing happens, counted in systems that start, never in time.

use std::path::Path;
use std::time::Duration;

use bevy::asset::io::memory::Dir;
use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
use bevy::ecs::schedule::{InternedSystemSet, ScheduleLabel};
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{EmSize, RemSize};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{InteractionDisabled, Pressed};
use bevy_flair::style::StyleSystems;
use sf_ui_bevy::{Device, InputMode, UiScreenRoot, UiStyleRoot};

use crate::tests::{app, mods, run_until, spawn_screen, target_left};
use crate::{ROOT_SHEET, ROOT_SOURCE, UiClass, UiCssSystems};

/// Flair's sets that only do what a marker asks for.
fn work() -> [InternedSystemSet; 9] {
    use StyleSystems::*;
    [
        TickAnimations,
        CalculateStyles,
        ResolvePropertyValues,
        ComputeProperties,
        ResolveAnimations,
        SetAnimationValues,
        EmitAnimationEvents,
        ApplyComputedProperties,
        EmitRedrawEvent,
    ]
    .map(|set| set.intern())
}

/// The last run of each system in `sets` of a schedule.
fn runs(app: &App, label: impl ScheduleLabel, sets: &[InternedSystemSet]) -> Vec<u32> {
    let schedule = app.world().resource::<Schedules>().get(label).unwrap();
    let ours: Vec<_> = sets.iter().flat_map(|set| schedule.graph().systems_in_set(*set).unwrap()).copied().collect();
    schedule.systems().unwrap().filter(|(key, _)| ours.contains(key)).map(|(_, s)| s.get_last_run().get()).collect()
}

/// How many systems of this crate and of flair's work started in one more frame.
fn started(app: &mut App) -> (usize, usize) {
    let all = |app: &App| (runs(app, Update, &[UiCssSystems.intern()]), runs(app, PostUpdate, &work()));
    let before = all(app);
    app.update();
    let now = all(app);
    let moved = |now: &[u32], before: &[u32]| now.iter().zip(before).filter(|(n, b)| n != b).count();
    (moved(&now.0, &before.0), moved(&now.1, &before.1))
}

/// A screen of 60 nodes under a sheet, drawn and left alone.
fn resting(sheet: &str) -> (App, Entity) {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(Path::new("a.css"), sheet);
    resting_on(&content)
}

/// The same, under `a.css` of `content`.
fn resting_on(content: &Dir) -> (App, Entity) {
    let mut app = app(content);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)));
    app.insert_resource(mods(&[("a", "a.css")]));
    let screen = spawn_screen(&mut app);
    for _ in 0..60 {
        app.world_mut().spawn((UiClass::new("row"), Node::default(), ChildOf(screen)));
    }
    assert!(run_until(&mut app, |app| target_left(app) == Val::Px(10.0)), "{:?}", target_left(&mut app));
    // What was loading beside the sheet (the folder of the fallback fonts fails: there is none here).
    assert!(run_until(&mut app, |app| !app.world().contains_resource::<crate::plugin::FallbackFontFolder>()));
    (0..5).for_each(|_| app.update());
    (app, screen)
}

fn target(app: &mut App) -> Entity {
    let mut names = app.world_mut().query::<(Entity, &Name)>();
    names.iter(app.world()).find(|(_, n)| n.as_str() == "target").unwrap().0
}

#[test]
fn at_rest_no_system_starts() {
    let (mut app, _) = resting("#target { left: 10px; } .row { top: 3px; }");
    let count = (runs(&app, Update, &[UiCssSystems.intern()]).len(), runs(&app, PostUpdate, &work()).len());
    println!("{count:?} systems");
    assert!(count.0 == 4 && count.1 >= 11);
    for _ in 0..100 {
        assert_eq!(started(&mut app), (0, 0));
    }
}

/// Each cause is answered in the frame it comes, as without the conditions, and the rest comes back.
#[test]
fn a_change_after_a_long_rest_shows_in_the_same_frame() {
    let sheet = "#target { left: 10px; } #target.far { left: 20px; } [input=gamepad] #target { left: 30px; } .late { left: 40px; }";
    let (mut app, screen) = resting(sheet);
    let left = |app: &App, node: Entity| app.world().get::<Node>(node).unwrap().left;
    let part = target(&mut app);
    let settle = |app: &mut App| {
        app.update();
        app.update();
        assert_eq!(started(app), (0, 0));
    };

    app.world_mut().entity_mut(part).insert(UiClass::new("far"));
    app.update();
    assert_eq!(left(&app, part), Val::Px(20.0));
    settle(&mut app);

    app.world_mut().get_mut::<UiClass>(part).unwrap().0.clear();
    app.update();
    assert_eq!(left(&app, part), Val::Px(10.0));
    settle(&mut app);

    app.insert_resource(InputMode(Device::Gamepad));
    app.update();
    assert_eq!(left(&app, part), Val::Px(30.0));
    settle(&mut app);

    let row = app.world_mut().spawn((UiClass::new("late"), Node::default(), ChildOf(screen))).id();
    app.update();
    assert_eq!(left(&app, row), Val::Px(40.0));
    settle(&mut app);

    // A second screen, and an overlay whose sheet was taken away.
    let other = app.world_mut().spawn((UiScreenRoot("other".into()), Node::default())).id();
    let overlay = app.world_mut().spawn((UiStyleRoot, Node::default())).id();
    let [on_screen, on_overlay] = [other, overlay].map(|root| app.world_mut().spawn((UiClass::new("late"), Node::default(), ChildOf(root))).id());
    app.update();
    assert_eq!([left(&app, on_screen), left(&app, on_overlay)], [Val::Px(40.0); 2]);
    settle(&mut app);
    app.world_mut().entity_mut(overlay).insert(bevy_flair::style::components::Styled::Block);
    app.update();
    assert_eq!(left(&app, on_overlay), Val::Px(40.0));
    settle(&mut app);
}

/// A transition moves every frame until it is over, on a screen where nothing else changes.
#[test]
fn a_transition_runs_to_its_end_and_then_rests() {
    let sheet = "#target { left: 10px; transition: left 1s linear; } #target.far { left: 110px; }";
    let (mut app, _) = resting(sheet);
    let part = target(&mut app);
    app.world_mut().entity_mut(part).insert(UiClass::new("far"));
    let mut seen = Vec::new();
    for _ in 0..14 {
        app.update();
        let Val::Px(left) = target_left(&mut app) else { panic!("{:?}", target_left(&mut app)) };
        seen.push(left);
    }
    let between = seen.iter().filter(|x| **x > 10.0 && **x < 110.0).count();
    assert!(between >= 8 && seen.windows(2).all(|w| w[0] <= w[1]), "{seen:?}");
    assert_eq!(seen.last(), Some(&110.0), "{seen:?}");
    app.update();
    assert_eq!(started(&mut app), (0, 0));
}

/// What `rem` stands for is no change of a node, and still reaches those measured by it.
#[test]
fn a_new_rem_size_reaches_a_resting_node() {
    let (mut app, _) = resting("#target { left: 10px; font-size: 2rem; }");
    let part = target(&mut app);
    let em = |app: &App| app.world().get::<EmSize>(part).copied().unwrap();
    let before = em(&app);
    let rem = app.world().resource::<RemSize>().0;
    app.insert_resource(RemSize(rem * 2.0));
    app.update();
    assert_eq!(em(&app), EmSize(before.0 * 2.0));
    app.update();
    assert_eq!(started(&mut app), (0, 0));
}

/// The states a node has while somebody uses it, each after a rest and in its own frame.
#[test]
fn hover_press_focus_and_disabled_reach_a_resting_node() {
    let sheet = "#target { left: 10px; } #target:hover { left: 20px; } #target:active { left: 30px; } #target:focus { left: 40px; } \
                 #target:disabled { left: 50px; }";
    let (mut app, _) = resting(sheet);
    let part = target(&mut app);
    let shows = |app: &mut App, left: f32, what: &str| {
        app.update();
        assert_eq!(target_left(app), Val::Px(left), "{what}");
        (0..5).for_each(|_| app.update());
        assert_eq!(started(app), (0, 0), "{what}");
    };

    app.world_mut().entity_mut(part).insert(Hovered(true));
    shows(&mut app, 20.0, "hovered");
    app.world_mut().entity_mut(part).insert(Hovered(false));
    shows(&mut app, 10.0, "no longer hovered");

    app.world_mut().entity_mut(part).insert(Pressed);
    shows(&mut app, 30.0, "pressed");
    app.world_mut().entity_mut(part).remove::<Pressed>();
    shows(&mut app, 10.0, "let go");

    app.world_mut().resource_mut::<InputFocus>().set(part, FocusCause::Navigated);
    shows(&mut app, 40.0, "focused");
    app.world_mut().resource_mut::<InputFocus>().clear();
    shows(&mut app, 10.0, "focus gone");

    app.world_mut().entity_mut(part).insert(InteractionDisabled);
    shows(&mut app, 50.0, "disabled");
    app.world_mut().entity_mut(part).remove::<InteractionDisabled>();
    shows(&mut app, 10.0, "enabled");
}

/// Another sheet (a theme picked in the options) and a saved file, on a screen at rest.
#[test]
fn another_sheet_and_a_reloaded_one_reach_a_resting_node() {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(Path::new("a.css"), "#target { left: 10px; }");
    content.insert_asset_text(Path::new("b.css"), "#target { left: 20px; }");
    let (mut app, _) = resting_on(&content);
    let rests = |app: &mut App| {
        (0..5).for_each(|_| app.update());
        assert_eq!(started(app), (0, 0));
    };

    app.insert_resource(mods(&[("b", "b.css")]));
    assert!(run_until(&mut app, |app| target_left(app) == Val::Px(20.0)), "{:?}", target_left(&mut app));
    rests(&mut app);

    content.insert_asset_text(Path::new("b.css"), "#target { left: 30px; }");
    // The content source's watcher asks for the sheet that imports a saved file.
    app.world().resource::<AssetServer>().reload(format!("{ROOT_SOURCE}://{ROOT_SHEET}"));
    assert!(run_until(&mut app, |app| target_left(app) == Val::Px(30.0)), "{:?}", target_left(&mut app));
    rests(&mut app);
}

/// A rule for wide windows, on a screen at rest.
#[test]
fn another_window_size_reaches_a_resting_node() {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(Path::new("a.css"), "#target { left: 10px; } @media (min-width: 2000px) { #target { left: 20px; } }");
    let (mut app, _) = resting_on(&content);
    // No camera plugin here: the size its camera would find is written by hand.
    let sees = |size: UVec2| Camera {
        computed: ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size: size, scale_factor: 1.0 }), ..default() },
        ..default()
    };
    let camera = app.world_mut().spawn((Camera2d, sees(UVec2::new(1280, 720)))).id();
    (0..10).for_each(|_| app.update());
    assert_eq!((target_left(&mut app), started(&mut app)), (Val::Px(10.0), (0, 0)));

    app.world_mut().entity_mut(camera).insert(sees(UVec2::new(2560, 1440)));
    (0..2).for_each(|_| app.update());
    assert_eq!(target_left(&mut app), Val::Px(20.0));
    (0..5).for_each(|_| app.update());
    assert_eq!(started(&mut app), (0, 0));
}
