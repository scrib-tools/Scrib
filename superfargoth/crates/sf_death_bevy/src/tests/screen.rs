//! The death screen's life over a made-up game: it offers a return at a well, and calls a save by its character.

use bevy_app::PostUpdate;
use sf_ui::Layer;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
use sf_ui_screens::{DeathChoice, DeathScreen, DeathScreenEvent};

use super::*;

/// Something of the game's is over the view.
#[derive(Resource, Default)]
struct Covered(bool);

/// How often the game's system ran.
#[derive(Resource, Default)]
struct Ran(u32);

fn show(mut window: DeathWindow, covered: Res<Covered>, mut ran: ResMut<Ran>) {
    ran.0 += 1;
    window.keep(covered.0, &[DeathChoice::Respawn], |meta| format!("the well, {}", meta.character_name));
}

/// Every load asked for.
#[derive(Resource, Default)]
struct Asked(Vec<LoadRequest>);

/// A load closes the menus, whatever comes of it.
fn clear_menus(mut asked: MessageReader<LoadRequest>, mut all: ResMut<Asked>, mut stack: ResMut<ScreenStackRes>) {
    for request in asked.read() {
        all.0.push(request.clone());
        stack.0.clear(Layer::Menu);
    }
}

/// The router's part: a window goes once its screen is closed.
fn drop_closed(mut commands: Commands, stack: Res<ScreenStackRes>, windows: Query<Entity, With<DeathScreen>>) {
    for window in windows.iter().filter(|_| !stack.0.is_open(DEATH_SCREEN)) {
        commands.entity(window).despawn();
    }
}

fn game(root: &Path) -> (App, Entity) {
    let (mut a, body, _) = app(root);
    a.insert_resource(UiRegistryRes(sf_ui_screens::demo::registry())).init_resource::<ScreenStackRes>();
    a.init_resource::<Covered>().init_resource::<Ran>().init_resource::<Asked>().add_message::<DeathScreenEvent>();
    a.add_systems(Update, (show, load_chosen).chain().after(DeathSystems).run_if(death_screen_waits));
    a.add_systems(Update, clear_menus.after(DeathSystems).before(show)).add_systems(PostUpdate, drop_closed);
    // What the start itself told is read.
    for _ in 0..3 {
        frame(&mut a, 0.0);
    }
    a.world_mut().resource_mut::<Ran>().0 = 0;
    (a, body)
}

/// The windows there are, and that the stack says the same.
fn windows(a: &mut App) -> Vec<(Entity, DeathScreen)> {
    let found: Vec<_> = a.world_mut().query::<(Entity, &DeathScreen)>().iter(a.world()).map(|(e, s)| (e, s.clone())).collect();
    assert_eq!(a.world().resource::<ScreenStackRes>().0.is_open(DEATH_SCREEN), !found.is_empty());
    found
}

/// Dead, up to the full screen.
fn die(a: &mut App, body: Entity) {
    let t = *a.world().resource::<DeathTiming>();
    kill(a, body);
    frame(a, 0.0);
    frame(a, t.beat_s);
    frame(a, t.fade_s);
    assert_eq!(phase(a), DeathPhase::Screen);
}

#[test]
fn it_opens_with_the_fade_once_and_closes_when_the_player_lives() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body) = game(dir.path());
    let t = *a.world().resource::<DeathTiming>();
    for _ in 0..20 {
        frame(&mut a, 0.1);
    }
    assert_eq!(a.world().resource::<Ran>().0, 0, "nobody is dead: nothing runs");

    kill(&mut a, body);
    frame(&mut a, 0.0);
    frame(&mut a, t.beat_s * 0.5);
    assert!(windows(&mut a).is_empty(), "the body still falls");
    frame(&mut a, t.beat_s * 0.5 + t.fade_s * 0.5);
    let [(first, screen)] = &windows(&mut a)[..] else { panic!("one window") };
    assert!((screen.model.fade - 0.5).abs() < 1e-3, "{}", screen.model.fade);
    for _ in 0..20 {
        frame(&mut a, t.fade_s);
    }
    let [(window, screen)] = &windows(&mut a)[..] else { panic!("one window") };
    assert_eq!((window, screen.model.fade.to_bits(), screen.model.choices()), (first, 1.0_f32.to_bits(), vec![DeathChoice::Respawn]), "the same one, no save");

    a.world_mut().get_mut::<Combatant>(body).unwrap().fighter.vitals.health.cur = 50.0;
    frame(&mut a, 0.0);
    assert_eq!(phase(&a), DeathPhase::Alive);
    assert!(windows(&mut a).is_empty());
    frame(&mut a, 0.0);
    a.world_mut().resource_mut::<Ran>().0 = 0;
    frame(&mut a, 0.1);
    assert_eq!(a.world().resource::<Ran>().0, 0, "at rest again");
}

#[test]
fn the_last_save_is_offered_asked_for_and_a_failed_load_brings_the_screen_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body) = game(dir.path());
    a.world_mut().resource_mut::<SaveSession>().world_id = 7;
    a.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
    frame(&mut a, 0.0);
    die(&mut a, body);
    let found = windows(&mut a);
    let [(window, screen)] = &found[..] else { panic!("one window") };
    assert_eq!(screen.model.choices(), [DeathChoice::LoadRecent, DeathChoice::Respawn]);
    assert!(screen.model.recent.as_ref().is_some_and(|line| line.starts_with("the well, ")), "{:?}", screen.model.recent);

    // Another choice asks for nothing.
    a.world_mut().write_message(DeathScreenEvent { screen: *window, choice: DeathChoice::Respawn });
    for _ in 0..2 {
        frame(&mut a, 0.0);
        assert!(drain::<LoadRequest>(&mut a).is_empty());
    }

    // The save is gone meanwhile, and the load clears the menus before it fails.
    std::fs::remove_dir_all(dir.path()).unwrap();
    a.world_mut().resource_mut::<Covered>().0 = true;
    a.world_mut().write_message(DeathScreenEvent { screen: *window, choice: DeathChoice::LoadRecent });
    frame(&mut a, 0.0);
    frame(&mut a, 0.0);
    assert_eq!(a.world().resource::<Asked>().0, [LoadRequest(LoadSource::Latest(None))], "the most recent one, once");
    let mut left = 10;
    while a.world().resource::<PlayerDeath>().loading() {
        assert!(windows(&mut a).is_empty() && left > 0, "closed while the load is on its way");
        left -= 1;
        frame(&mut a, 0.0);
    }
    assert!(windows(&mut a).is_empty(), "the game's own fade still covers the view");
    a.world_mut().resource_mut::<Covered>().0 = false;
    for _ in 0..3 {
        frame(&mut a, 0.0);
        let [(again, screen)] = &windows(&mut a)[..] else { panic!("one window") };
        assert!(again != window && screen.model.choices() == [DeathChoice::LoadRecent, DeathChoice::Respawn]);
    }
}
