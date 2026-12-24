//! What the UI costs while nothing happens, counted in systems of this crate that start, never in time.

use std::any::TypeId;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use bevy::ecs::schedule::ScheduleLabel;
use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy_enhanced_input::prelude::{EnhancedInputPlugin, InputContextAppExt};
use bevy_input_focus::directional_navigation::DirectionalNavigationPlugin;
use bevy_input_focus::{FocusCause, InputFocus};
use sf_mods::Profile;
use sf_tunables_bevy::TunablesAppExt;

use crate::notify::UnderToasts;
use crate::tests::registry;
use crate::tests_text::{add_image, bare_ui_app_with, settle, synthetic_doc, ui_app_with};
use crate::*;

/// The system that starts each frame, with the reason in `rest.rs`.
fn always() -> [TypeId; 1] {
    [type_of(device::track_input_mode)]
}

fn type_of<M>(system: impl IntoSystem<(), (), M>) -> TypeId {
    IntoSystem::into_system(system).system_type()
}

/// Everything of the crate, a HUD part on the screen, a gamepad there and a profile loaded.
fn app() -> App {
    let mut app = ui_app_with(1.0, |app| {
        app.add_plugins((EnhancedInputPlugin, SfUiPlugin)).insert_resource(UiRegistryRes(registry())).insert_resource(UiProfile {
            profile: Profile { name: "test".into(), ..Profile::default() },
            dir: None,
            dirty: false,
            last_error: None,
        });
    });
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)));
    app.world_mut().spawn(Gamepad::default());
    app.world_mut().spawn((HudPart::new("hud.part"), Node { width: px(100), height: px(20), ..default() }));
    push(&mut app, "hud");
    frames(&mut app, 10);
    app
}

fn frames(app: &mut App, n: usize) {
    (0..n).for_each(|_| app.update());
}

fn push(app: &mut App, id: &str) {
    app.world_mut().resource_scope(|world, registry: Mut<UiRegistryRes>| {
        world.resource_mut::<ScreenStackRes>().0.push(&registry.0, id).unwrap();
    });
}

/// The last run of each system in the schedules of a frame: its type, its schedule and its place there.
fn all_runs(app: &App) -> Vec<(TypeId, String, u32)> {
    let schedules = app.world().resource::<Schedules>();
    let labels = [First.intern(), PreUpdate.intern(), Update.intern(), PostUpdate.intern(), Last.intern()];
    let of = |label| schedules.get(label).into_iter().flat_map(|s| s.systems().unwrap()).enumerate();
    labels.into_iter().flat_map(|label| of(label).map(move |(i, (_, s))| (s.system_type(), format!("{label:?} {i}"), s.get_last_run().get()))).collect()
}

/// The systems this crate adds: those an app without its plugins lacks (Bevy names no system without its `debug` feature).
fn ours() -> HashSet<TypeId> {
    let types = |app: &App| all_runs(app).into_iter().map(|s| s.0).collect::<HashSet<_>>();
    let mut bare = bare_ui_app_with(1.0, |app| {
        app.add_plugins((EnhancedInputPlugin, DirectionalNavigationPlugin)).add_input_context::<UiScreenInput>();
        // The binding's system is the tunables' own (`run_resource_binds`), one for each resource bound.
        app.init_resource::<HudLayout>();
        let _ = app.add_tunable(&sf_ui::hud_layout::HUD_SAFE_PCT).bind_resource(|_: &mut HudLayout, _| {});
    });
    bare.update();
    let bare = types(&bare);
    types(&app()).difference(&bare).copied().collect()
}

/// Which of `ours` started in one more frame, without [`always`].
fn started(app: &mut App, ours: &HashSet<TypeId>) -> Vec<(TypeId, String)> {
    let before = all_runs(app);
    app.update();
    let ran = all_runs(app).into_iter().zip(before).filter(|(now, before)| now.2 != before.2).map(|(now, _)| (now.0, now.1));
    ran.filter(|(system, _)| ours.contains(system) && !always().contains(system)).collect()
}

fn has(started: &[(TypeId, String)], system: TypeId) -> bool {
    started.iter().any(|s| s.0 == system)
}

#[test]
fn at_rest_no_system_starts() {
    let mut app = app();
    let ours = ours();
    println!("{} systems", ours.len());
    assert!(ours.len() > 30 && always().iter().all(|s| ours.contains(s)));
    for _ in 0..100 {
        assert_eq!(started(&mut app, &ours), []);
    }
}

#[test]
fn a_menu_nobody_touches_starts_nothing() {
    let (mut app, ours) = (app(), ours());
    let root = app.world_mut().spawn((UiScreenRoot("menu".into()), Node::default())).id();
    let first = app.world_mut().spawn((UiFocusable, Node::default(), ChildOf(root))).id();
    let second = app.world_mut().spawn((UiFocusable, Node::default(), ChildOf(root))).id();
    push(&mut app, "menu");
    frames(&mut app, 5);
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(first));
    for _ in 0..20 {
        assert_eq!(started(&mut app, &ours), []);
    }

    // The focused node goes: the focus goes on, although no screen changed.
    app.world_mut().despawn(first);
    app.update();
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(second));
    // Something takes the focus out of the screen: it comes back.
    let outside = app.world_mut().spawn(Node::default()).id();
    app.world_mut().resource_mut::<InputFocus>().set(outside, FocusCause::Navigated);
    app.update();
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(second));
}

/// A held button keeps its systems running, and letting go stops them.
#[test]
fn a_press_starts_the_actions_until_it_ends() {
    let (mut app, ours) = (app(), ours());
    let root = app.world_mut().spawn((UiScreenRoot("menu".into()), Node::default())).id();
    app.world_mut().spawn((UiFocusable, Node::default(), ChildOf(root)));
    push(&mut app, "menu");
    frames(&mut app, 5);
    let button = |app: &mut App, down: bool| {
        let mut pads = app.world_mut().query::<&mut Gamepad>();
        let mut pad = pads.single_mut(app.world_mut()).unwrap();
        pad.analog_mut().set(GamepadButton::DPadDown, if down { 1.0 } else { 0.0 });
        if down { pad.digital_mut().press(GamepadButton::DPadDown) } else { pad.digital_mut().release(GamepadButton::DPadDown) }
    };
    button(&mut app, true);
    for _ in 0..5 {
        assert!(has(&started(&mut app, &ours), type_of(nav::navigate)));
    }
    button(&mut app, false);
    frames(&mut app, 3);
    assert_eq!(started(&mut app, &ours), []);
}

/// The column stands above what is under it although no toast is up, comes down with it, and rests in between.
#[test]
fn the_subtitle_column_follows_what_is_under_it() {
    let (mut app, ours) = (app(), ours());
    let bottom = |app: &mut App| app.world_mut().query_filtered::<&Node, With<SubtitleStack>>().single(app.world()).unwrap().bottom;
    let low = bottom(&mut app);
    let panel = Node { position_type: PositionType::Absolute, bottom: px(0), width: px(200), height: px(400), ..default() };
    let under = app.world_mut().spawn((UnderToasts, panel)).id();
    frames(&mut app, 4);
    assert_eq!(bottom(&mut app), px(406));
    assert_eq!(started(&mut app, &ours), []);

    app.world_mut().resource_mut::<Subtitles>().push("A line.");
    app.update();
    assert!(has(&started(&mut app, &ours), type_of(notify::sync_lines::<Subtitles>)));
    app.world_mut().despawn(under);
    frames(&mut app, 2);
    assert_eq!(bottom(&mut app), px(406), "a line that is read never drops");
    frames(&mut app, 300);
    assert_eq!(bottom(&mut app), low);
    assert_eq!(app.world_mut().query::<&SubtitleView>().iter(app.world()).count(), 0);
    assert_eq!(started(&mut app, &ours), []);
}

/// Over a full screen nobody's subtitle shows, and the notices leave the place of its title; both are back in play.
#[test]
fn a_full_screen_moves_the_notices_and_hides_the_subtitles() {
    let (mut app, ours) = (app(), ours());
    app.world_mut().resource_mut::<Toasts>().push("Taken");
    app.world_mut().resource_mut::<Subtitles>().push("A line.");
    frames(&mut app, 2);
    let notices = |app: &mut App| app.world_mut().query_filtered::<&Node, With<ToastStack>>().single(app.world()).unwrap().clone();
    let speech = |app: &mut App| app.world_mut().query_filtered::<&Node, With<SubtitleStack>>().single(app.world()).unwrap().display;
    let play = notices(&mut app);
    assert_eq!((play.top, play.bottom, speech(&mut app)), (percent(6), Val::Auto, Display::Flex));
    app.insert_resource(crate::ScreenOverPlay(true));
    frames(&mut app, 2);
    let over = notices(&mut app);
    assert_eq!((over.top, over.bottom, speech(&mut app)), (Val::Auto, percent(12), Display::None));
    app.insert_resource(crate::ScreenOverPlay(false));
    frames(&mut app, 2);
    assert_eq!((notices(&mut app), speech(&mut app)), (play, Display::Flex));
    frames(&mut app, 400);
    assert_eq!(started(&mut app, &ours), []);
}

/// A change made while a menu is open is saved when it closes, long after the change.
#[test]
fn a_change_waits_for_the_menu_to_close() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, ours) = (app(), ours());
    app.world_mut().resource_mut::<UiProfile>().dir = Some(dir.path().to_path_buf());
    push(&mut app, "menu");
    frames(&mut app, 3);
    let files = || std::fs::read_dir(dir.path()).unwrap().count();
    let mut keymap = app.world_mut().resource_mut::<UiKeymap>();
    keymap.0.set(&UiAction::Confirm.id(), Device::Kbm, &["key:KeyP"]).unwrap();
    frames(&mut app, 20);
    assert!(app.world().resource::<UiProfile>().dirty && files() == 0);
    app.world_mut().resource_mut::<ScreenStackRes>().0.close("menu");
    app.update();
    assert!(!app.world().resource::<UiProfile>().dirty && files() == 1);
    frames(&mut app, 2);
    assert_eq!(started(&mut app, &ours), []);
}

/// An open book draws when it is turned, resized or set in another size, and rests in between.
#[test]
fn an_open_book_draws_only_on_a_cause() {
    let (mut app, ours) = (app(), ours());
    for (name, w, h) in [("plate", 300, 220), ("glyph", 24, 30), ("parchment", 64, 64)] {
        add_image(&mut app, name, w, h);
    }
    let doc = Arc::new(synthetic_doc(30));
    let root = app.world_mut().spawn((UiScreenRoot("book".into()), Node::default())).id();
    let reader = app.world_mut().spawn((RichReader::book(doc), ChildOf(root))).id();
    let rests = |app: &mut App, what: &str| {
        frames(app, 10);
        for _ in 0..20 {
            assert_eq!(started(app, &ours), [], "{what}");
        }
    };
    let state = |app: &App| {
        let state = app.world().get::<ReaderState>(reader).unwrap();
        (state.view(), state.view_count())
    };
    settle(&mut app, reader);
    rests(&mut app, "open");
    let (view, pages) = state(&app);
    assert!(view == 0 && pages > 1);

    app.world_mut().write_message(ReaderEvent { reader, action: ReaderAction::Next });
    assert!(has(&started(&mut app, &ours), type_of(reader::layout_readers)));
    assert_eq!(state(&app).0, 1);
    rests(&mut app, "turned");

    // The host opens it at its start again.
    app.world_mut().get_mut::<RichReader>(reader).unwrap().bookmark = default();
    app.update();
    assert_eq!(state(&app).0, 0);
    rests(&mut app, "put back");

    app.world_mut().resource_mut::<UiSettings>().text_scale = 1.5;
    frames(&mut app, 3);
    let larger = state(&app).1;
    assert!(larger > pages, "{larger} views in larger letters, {pages} before");
    app.world_mut().resource_mut::<UiSettings>().text_scale = 1.0;
    frames(&mut app, 3);
    assert_eq!(state(&app).1, pages);
    rests(&mut app, "text size");

    let mut nodes = app.world_mut().query::<(&Name, &mut Node)>();
    for (_, mut page) in nodes.iter_mut(app.world_mut()).filter(|(name, _)| name.as_str() == "sf-reader-page") {
        page.height = px(300);
    }
    frames(&mut app, 3);
    assert!(state(&app).1 > pages, "a lower page holds less");
    rests(&mut app, "size");
}
