//! The owner's first trip (visual check TV-1), proven over the real install: the command line of the check builds the whole
//! game (`exterior::build`, every plugin of a real run) with no window and no GPU, the player walks up, presses Use, picks
//! Travel and buys a trip.
//!
//! What this leaves out of the real game: the render world (no GPU: shaders, pipelines, the fade's wait for them; the start
//! counts as settled once the streaming is idle, as the terrain's levels would come from the GPU), the OS window and its input, the owner's mods, saves and settings (the user data folder is an empty one), and the dev features.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use bevy::ecs::error::FallbackErrorHandler;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::PrimaryWindow;
use mw_game_core::doors::DoorUser;
use mw_game_core::exterior::Settled;
use mw_player_bevy::Focus;
use mw_rpg::MwService;
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::inventory::GOLD;
use sf_camera_bevy::PlayerCamera;
use sf_coords::WorldPos;
use sf_records::RecordId;
use sf_rpg::service::{EntryState, ServiceRequest};
use sf_rpg::{ActorKey, PlayerId};
use sf_rpg_ui::{ActionId, DialogueRequest};
use sf_sky_bevy::GameClock;
use sf_travel_bevy::{ActiveTrips, TripMsg};
use sf_ui_screens::{DialogueRequestEvent, DialogueScreen, ServiceIntent, ServiceLabels, ServiceListScreen, ServiceScreenEvent};
use sf_world_bevy::{ActiveWorldspace, Streaming, from_grid};

use super::{Cli, Command};

/// The check's own arguments (`docs/visual-checks/player-ui.md` TV-1).
const ARGS: [&str; 7] = ["view", "Seyda Neen", "--camera", "-124,13.6,1002,-122.9,13.2,1003.1", "--hour", "10", "--mute"];
const FRAMES: u32 = 60 * 180;

/// Systems that failed (a missing resource, a bad parameter), each once.
static FAILED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Updates until `done`; panics with `what` when it never comes.
pub(super) fn until(app: &mut App, what: &str, mut done: impl FnMut(&mut World) -> bool) {
    for frame in 0..FRAMES {
        app.update();
        answer_box(app.world_mut());
        if done(app.world_mut()) {
            println!("{what}: after {frame} frames");
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    print_failed();
    panic!("{what}: never");
}

/// Takes the first button of a message box that is up, as the player has to before anything else (a script's, printed).
fn answer_box(world: &mut World) {
    let mut boxes = world.resource_mut::<sf_ui_bevy::MessageBoxes>();
    let Some(shown) = boxes.0.current().cloned() else { return };
    println!("a message box: {:?} {:?}", shown.text, shown.buttons);
    if let Some(choice) = boxes.0.choose(0) {
        world.write_message(sf_ui_bevy::MessageBoxAnswer(choice));
    }
}

fn print_failed() -> BTreeSet<String> {
    let failed = FAILED.lock().unwrap_or_else(PoisonError::into_inner).clone();
    println!("{} systems failed without a window and a GPU:", failed.len());
    for f in &failed {
        println!("  {}", f.chars().take(220).collect::<String>());
    }
    failed
}

pub(super) fn key(app: &mut App, state: ButtonState) {
    let world = app.world_mut();
    let window = world.query_filtered::<Entity, With<PrimaryWindow>>().single(world).expect("the window's entity");
    let logical_key = Key::Character("e".into());
    world.write_message(KeyboardInput { key_code: KeyCode::KeyE, logical_key, state, text: None, repeat: false, window });
}

/// Turns the player's view to the nearest person, as the mouse would; how far they are, m.
pub(super) fn look_at_nearest(world: &mut World) -> f32 {
    let eye = world.query_filtered::<&GlobalTransform, With<DoorUser>>().single(world).expect("the camera").translation();
    let mut people = world.query::<(&GlobalTransform, &sf_character_bevy::CharacterPlacement)>();
    let rpg = world.resource::<Rpg>();
    let known = people.iter(world).filter(|(_, p)| rpg.knows_actor(ActorKey(p.0.0)));
    let chests = known.map(|(t, _)| t.translation() + Vec3::Y * 1.2 - eye);
    let Some(to) = chests.min_by(|a, b| a.length().total_cmp(&b.length())) else { return f32::INFINITY };
    let look = sf_camera::Look::from_dir(to);
    world.query::<&mut PlayerCamera>().single_mut(world).expect("the player's camera").set_look(look);
    to.length()
}

fn gold(world: &World) -> u64 {
    world.resource::<Rpg>().state.pc.loadout.count(&RecordId::new(GOLD))
}

fn at(world: &mut World) -> WorldPos {
    let mut q = world.query_filtered::<(&sf_world_bevy::big_space::prelude::CellCoord, &Transform), With<DoorUser>>();
    let (cell, t) = q.single(world).expect("the camera");
    from_grid(cell, t)
}

#[test]
#[allow(clippy::cast_precision_loss, reason = "printed hours")]
#[ignore = "needs Morrowind.esm and a bake; about 30 s"]
fn a_new_player_buys_a_first_trip_in_the_whole_game() {
    use clap::Parser;
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let user = tempfile::tempdir().unwrap();
    mw_boot_bevy::mods::select(mw_boot_bevy::mods::Selection { user_data: Some(user.path().to_owned()), profile: mw_mods::DEFAULT_PROFILE.into() });
    let cli = Cli::try_parse_from(std::iter::once("bevyrrowind").chain(ARGS)).expect("the check's command line");
    let Some(Command::View { cell, flags, .. }) = cli.command else { panic!("view") };
    let (vfs, content) = super::load(&install, false).unwrap();
    let vfs = flags.delight(&install, vfs, &content.db).unwrap();
    let (label, center) = super::exterior_place(&content.db, &cell).expect("the place");
    let options = super::exterior_start(&install, &vfs, content.db, (&label, center), flags).unwrap();
    let mut app = mw_exterior_bevy::exterior::build(std::sync::Arc::new(vfs), options, true).expect("the game builds");
    app.insert_resource(FallbackErrorHandler(|err, ctx| {
        let text = err.to_string();
        let line = format!("{}: {}", ctx.name(), text.lines().next().unwrap_or_default());
        FAILED.lock().unwrap_or_else(PoisonError::into_inner).insert(line);
    }));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1) / 60));
    // What the desktop GPUs take, so the textures load.
    app.insert_resource(bevy::image::CompressedImageFormatSupport(bevy::image::CompressedImageFormats::BC));
    app.finish();
    app.cleanup();

    until(&mut app, "the place streamed in", |w| {
        let streaming = w.resource::<Streaming>();
        w.resource::<ActiveWorldspace>().0.as_ref().is_some_and(|at| streaming.has_directory(at)) && streaming.is_idle()
    });
    app.insert_resource(Settled);
    // Nothing compiles pipelines here: the loading screen does not wait for them.
    app.world_mut().resource_mut::<sf_world_bevy::RevealGate>().precompile_max_secs = 0.0;

    until(&mut app, "the player stands there", |w| w.query::<&PlayerCamera>().iter(w).count() == 1);
    let start_gold = gold(app.world());
    println!("a new player has {start_gold} gold");
    until(&mut app, "somebody to talk to in reach", |w| {
        look_at_nearest(w);
        w.resource::<Focus>().target.as_ref().is_some_and(|t| w.resource::<Rpg>().is_npc(&RecordId::new(&t.record)))
    });
    let target = app.world().resource::<Focus>().target.clone().unwrap();
    println!("in focus: {} ({:?}) at {:.1} m", target.name, target.verb, target.distance);
    let provider = ActorKey(target.handle.0);
    key(&mut app, ButtonState::Pressed);
    for _ in 0..4 {
        app.update();
    }
    key(&mut app, ButtonState::Released);
    until(&mut app, "the conversation", |w| w.query::<&DialogueScreen>().iter(w).count() == 1);

    let screen = { let w = app.world_mut(); w.query_filtered::<Entity, With<DialogueScreen>>().single(w).unwrap() };
    let request = DialogueRequest::Action { action: ActionId::new(MwService::Travel.id()), option: None };
    app.world_mut().write_message(DialogueRequestEvent { screen, request });
    until(&mut app, "the Travel list", |w| w.query::<&ServiceListScreen>().iter(w).count() == 1);
    let list = { let w = app.world_mut(); w.query_filtered::<Entity, With<ServiceListScreen>>().single(w).unwrap() };
    let rows = app.world().resource::<Rpg>().service_list(PlayerId::HOST, provider).expect("the list").entries.clone();
    for r in &rows {
        let name = app.world().resource::<ServiceLabels>().texts.get(&r.label.0);
        println!("  {name:?}: {} gold, {:?}, {:?}", r.price, r.detail, r.state);
        assert!(name.is_some(), "{r:?} has no place name");
    }
    let row = rows.iter().filter(|r| r.state == EntryState::Available).min_by_key(|r| r.price).expect("one the player can pay").clone();
    let (from, clock) = (at(app.world_mut()), app.world().resource::<GameClock>().now.0);
    let request = ServiceRequest::BuyEntry { provider, kind: MwService::Travel.kind(), entry: row.id.clone() };
    app.world_mut().write_message(ServiceScreenEvent { screen: list, intent: ServiceIntent::Request(request) });
    let mut cursor = app.world().resource::<Messages<TripMsg>>().get_cursor();
    let mut landed = None;
    until(&mut app, "the trip", |w| {
        for m in cursor.read(w.resource::<Messages<TripMsg>>()) {
            assert!(!matches!(m, TripMsg::Cancelled { .. }), "{m:?}");
            if let TripMsg::Arrived(e) = m { landed = Some(*e) }
        }
        landed.is_some() && w.resource::<ActiveTrips>().is_empty()
    });
    for _ in 0..120 {
        app.update();
    }
    let moved = at(app.world_mut()).delta_f32(from).length();
    let passed = app.world().resource::<GameClock>().now.0 - clock;
    println!("paid {}, moved {moved:.0} m, {:.2} game hours later; {landed:?}", start_gold - gold(app.world()), passed as f64 / 3_600_000.0);
    let failed = print_failed();
    assert_eq!(i64::try_from(start_gold - gold(app.world())).unwrap(), row.price);
    assert!(moved > 200.0, "the player's body came along: moved {moved} m");
    assert!(!failed.iter().any(|f| f.contains("travel")), "{failed:?}");
}
