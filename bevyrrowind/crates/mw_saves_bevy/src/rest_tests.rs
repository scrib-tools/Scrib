//! At rest neither the save list's nor the death screen's systems run, and each thing they answer to wakes all of them in
//! its own frame.

use std::path::Path;
use std::time::{Duration, Instant};

use bevy_app::prelude::*;
use bevy_asset::Assets;
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::Vec3;
use bevy_time::Time;
use sf_combat::{Defense, Fighter, HurtShape, Offense, PoiseSpec, Pool, Tier, Vitals, WeaponShape};
use sf_combat_bevy::{Combatant, CombatantDied};
use sf_death_bevy::{DeathCycle, DeathPhase, PlayerDeath, SfDeathPlugin};
use sf_save_bevy::sf_save::{SaveReason, SlotDir};
use sf_save_bevy::{LoadError, LoadSource, SaveConfig, SaveDone, SavePictures, SaveRequest, SaveSession, SfSavePlugin, VerifyDone};
use sf_ui::Layer;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
use sf_ui_screens::{DeathChoice, DeathScreen, DeathScreenEvent, SaveLoadChoice, SaveLoadEvent, SaveLoadMode, SaveLoadScreen};

use crate::counts::runs;
use crate::death::DEATH;
use crate::menu::{OpenSaveLoad, SAVELOAD};

/// The two hosts over a folder in `root`, and a player who can die.
fn app(root: &Path) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(SfSavePlugin { config: SaveConfig { root: root.to_owned(), background: false, ..SaveConfig::default() } });
    app.add_plugins(SfDeathPlugin).init_resource::<Time>();
    app.init_resource::<UiRegistryRes>().init_resource::<ScreenStackRes>().init_resource::<Assets<Image>>();
    crate::menu::add(&mut app);
    app.world_mut().resource_mut::<SaveSession>().world_id = 7;
    let fighter = Fighter {
        id: sf_action::CharacterId(1),
        moveset: sf_action::MovesetKey::of("test"),
        vitals: Vitals { health: Pool::full(100.0), stamina: Pool::full(100.0), poise: None },
        weapon: WeaponShape { a: Vec3::ZERO, b: Vec3::Z, radius: 0.05 },
        hurt: HurtShape::from_capsule(0.3, 1.8),
        offense: Offense { attack: 10.0 },
        defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 0.0 },
        hostile: false,
        min_tier: Tier::Small,
        poise: PoiseSpec::default(),
    };
    let player = app.world_mut().spawn((Combatant::new(fighter), DeathCycle)).id();
    // What the folder's own start wrote is read.
    for _ in 0..3 {
        app.update();
    }
    app.world_mut().resource_mut::<SavePictures>().on = true;
    (app, player)
}

fn none(_: &mut App, _: u32) {}

/// Both hosts rest for a hundred frames.
fn at_rest(app: &mut App) {
    assert_eq!(runs(app, &crate::menu::resting(), 100, none), 0);
    assert_eq!(runs(app, &crate::death::resting(), 100, none), 0);
}

/// `cause` wakes all of the list's systems in its own frame, and nothing after it.
fn wakes_the_list(app: &mut App, cause: impl Fn(&mut App)) {
    let systems = crate::menu::resting();
    assert_eq!(runs(app, &systems, 1, |app, _| cause(app)), systems.len());
    assert_eq!(runs(app, &systems, 100, none), 0);
}

fn wakes_the_death_screen(app: &mut App, cause: impl Fn(&mut App)) {
    let systems = crate::death::resting();
    assert_eq!(runs(app, &systems, 1, |app, _| cause(app)), systems.len());
    assert_eq!(runs(app, &systems, 100, none), 0);
}

#[test]
fn a_closed_list_rests_and_every_message_wakes_it_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app(dir.path());
    at_rest(&mut app);
    wakes_the_list(&mut app, |app| {
        app.world_mut().write_message(SaveLoadEvent { screen: Entity::PLACEHOLDER, choice: SaveLoadChoice::Back });
    });
    wakes_the_list(&mut app, |app| {
        app.world_mut().write_message(VerifyDone { source: LoadSource::Latest(None), result: Err(LoadError::NotFound) });
    });
    // A save is written at the end of a frame, and heard in the next.
    app.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
    assert_eq!(runs(&mut app, &crate::menu::resting(), 1, none), 0);
    assert_eq!(app.world().resource::<Messages<SaveDone>>().len(), 1);
    wakes_the_list(&mut app, |_| {});
}

/// Open it is asked every frame; closed, only until its reads are dropped.
#[test]
fn an_open_list_runs_until_it_is_closed_and_its_reads_are_gone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app(dir.path());
    app.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
    app.update();
    assert!(SlotDir::world(dir.path(), app.world().resource::<SaveConfig>().mode, 7).latest(&sf_save_bevy::sf_save::StdFs, None).is_some());
    app.update();
    let systems = crate::menu::resting();
    let all = systems.len();
    let opened = runs(&mut app, &systems, 1, |app, _| {
        app.world_mut().write_message(OpenSaveLoad(SaveLoadMode::Load));
    });
    assert_eq!(opened, all);
    assert!(app.world().resource::<ScreenStackRes>().0.is_open(SAVELOAD));
    assert_eq!(app.world_mut().query::<&SaveLoadScreen>().iter(app.world()).next().unwrap().model.entries.len(), 1);
    assert_eq!(runs(&mut app, &systems, 20, none), 20 * all);

    let screen = app.world_mut().query_filtered::<Entity, With<SaveLoadScreen>>().single(app.world()).unwrap();
    app.world_mut().despawn(screen);
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(SAVELOAD);
    assert!(app.world().resource::<crate::pictures::Shots>().pending() && app.world().resource::<crate::checks::Checks>().pending());
    assert_eq!(runs(&mut app, &systems, 1, none), all, "what was read is dropped");
    assert!(!app.world().resource::<crate::pictures::Shots>().pending());
    // The check that was under way ends when its file is read.
    let t = Instant::now();
    while app.world().resource::<crate::checks::Checks>().pending() {
        assert!(t.elapsed() < Duration::from_secs(30));
        assert_eq!(runs(&mut app, &systems, 1, none), all);
    }
    at_rest(&mut app);
}

/// Nothing is asked before there is a registry, and what was told until then is heard once there is one.
#[test]
fn without_a_registry_nothing_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app(dir.path());
    let registry = app.world_mut().remove_resource::<UiRegistryRes>().unwrap();
    let systems = crate::menu::resting();
    // Told within the frame, so that the next one can still hear it.
    app.add_systems(PreUpdate, |mut open: MessageWriter<OpenSaveLoad>, mut told: Local<bool>| {
        if !std::mem::replace(&mut *told, true) {
            open.write(OpenSaveLoad(SaveLoadMode::Load));
        }
    });
    assert_eq!(runs(&mut app, &systems, 1, none), 0);
    app.insert_resource(registry);
    assert_eq!(runs(&mut app, &systems, 1, none), systems.len());
    assert!(app.world().resource::<ScreenStackRes>().0.is_open(SAVELOAD));
}

#[test]
fn the_death_screen_runs_from_the_death_to_the_frame_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, player) = app(dir.path());
    at_rest(&mut app);
    let systems = crate::death::resting();
    let all = systems.len();
    let died = runs(&mut app, &systems, 1, |app, _| {
        app.world_mut().get_mut::<Combatant>(player).unwrap().fighter.vitals.health.cur = 0.0;
        app.world_mut().write_message(CombatantDied { who: player, killer: None });
    });
    assert_eq!(died, all, "in the frame of the death");
    let shown = runs(&mut app, &systems, 60, |app, _| app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(100)));
    assert_eq!(shown, 60 * all);
    assert_eq!(app.world().resource::<PlayerDeath>().phase(), DeathPhase::Screen);
    assert!(app.world().resource::<ScreenStackRes>().0.is_open(DEATH));

    // Alive again: that frame closes the screen. Its entity goes with the stack's closing (`sf_ui_bevy`, not in this app).
    let back = runs(&mut app, &systems, 1, |app, _| {
        app.world_mut().get_mut::<Combatant>(player).unwrap().fighter.vitals.health.cur = 50.0;
    });
    assert_eq!(back, all);
    assert!(!app.world().resource::<PlayerDeath>().is_dead());
    assert!(!app.world().resource::<ScreenStackRes>().0.is_open(DEATH));
    let screen = app.world_mut().query_filtered::<Entity, With<DeathScreen>>().single(app.world()).unwrap();
    assert_eq!(runs(&mut app, &systems, 5, none), 5 * all, "a screen that stands is kept current");
    app.world_mut().despawn(screen);
    at_rest(&mut app);

    // Healed before the fade: the frame of the end is still theirs, or the next death would close nothing.
    let hurt = |health: f32| {
        move |app: &mut App, _: u32| {
            app.world_mut().get_mut::<Combatant>(player).unwrap().fighter.vitals.health.cur = health;
            app.world_mut().write_message(CombatantDied { who: player, killer: None });
        }
    };
    assert_eq!(runs(&mut app, &systems, 1, hurt(0.0)), all);
    assert_eq!(runs(&mut app, &systems, 1, hurt(50.0)), all);
    assert!(!app.world().resource::<PlayerDeath>().is_dead());
    at_rest(&mut app);
    app.world_mut().write_message(OpenSaveLoad(SaveLoadMode::Load));
    app.update();
    assert!(app.world().resource::<ScreenStackRes>().0.is_open(SAVELOAD));
    app.world_mut().get_mut::<Combatant>(player).unwrap().fighter.vitals.health.cur = 0.0;
    app.world_mut().write_message(CombatantDied { who: player, killer: None });
    app.update();
    assert!(app.world().resource::<ScreenStackRes>().0.top(Layer::Menu).is_none());
}

#[test]
fn an_answer_or_a_screen_left_open_wakes_the_death_screen() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app(dir.path());
    wakes_the_death_screen(&mut app, |app| {
        app.world_mut().write_message(DeathScreenEvent { screen: Entity::PLACEHOLDER, choice: DeathChoice::MainMenu });
    });
    // Alive, an open death screen is closed.
    wakes_the_death_screen(&mut app, |app| {
        let registry = app.world().resource::<UiRegistryRes>().0.clone();
        app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, DEATH).unwrap();
    });
    assert!(!app.world().resource::<ScreenStackRes>().0.is_open(DEATH));
}
