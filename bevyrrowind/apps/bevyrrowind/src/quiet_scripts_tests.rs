//! Nothing in the whole game marks `Rpg` as changed while nothing happens, so waiting scripts sleep: `exterior::build` with every
//! plugin of a real run, over the made-up install, baked first. The player stands beside a person with a script; the clock runs.
//!
//! What this leaves out: the render world and the window (no GPU), voices, quests and the crowds of the original, a fight.

#[path = "../tests/install/mod.rs"]
mod install;

use std::collections::BTreeMap;

use bevy::ecs::schedule::Schedules;
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use clap::Parser;
use mw_game_core::exterior::Settled;
use mw_player_bevy::Focus;
use mw_rpg_bevy::dialogue::{GlobalScripts, Rpg};
use sf_camera_bevy::PlayerCamera;
use sf_records::RecordId;
use sf_rpg_ui::DialogueRequest;
use sf_sky_bevy::GameClock;
use sf_ui_screens::{DialogueRequestEvent, DialogueScreen};
use sf_world_bevy::{ActiveWorldspace, Streaming};
use tes3::esp::{Activator, Cell, FileType, Header, Npc, Plugin, Reference, Script, StartScript};

use super::travel_reach_tests::{key, look_at_nearest, until};
use super::{Cli, Command};

const PERSON: &str = "quiet_person";
const FRAMES: u32 = 100;

/// Scripts that wait: two on the start list, one on a stone, one on a person.
fn waiting() -> Vec<u8> {
    const SCRIPTS: [(&str, &str); 4] = [
        ("quiet_idle", "short a"),
        ("quiet_stage", "short done\nif ( done == 0 )\nif ( GetJournalIndex made_errand >= 50 )\nset done to 1\nendif\nendif"),
        ("quiet_use", "if ( OnActivate == 1 )\nActivate\nendif"),
        ("quiet_death", "short d\nif ( OnDeath == 1 )\nset d to 1\nendif"),
    ];
    let masters = vec![("Morrowind.esm".to_owned(), 0)];
    let mut objects = vec![Header { file_type: FileType::Esp, version: 1.3, masters, ..Header::default() }.into()];
    objects.extend(SCRIPTS.map(|(id, text)| Script { id: id.into(), text: format!("Begin {id}\n{text}\nEnd\n"), ..Script::default() }.into()));
    objects.extend(["quiet_idle", "quiet_stage"].map(|script| StartScript { id: script.into(), script: script.into(), ..StartScript::default() }.into()));
    objects.push(Activator { id: "quiet_stone".into(), name: "Stone".into(), mesh: "made\\cup.nif".into(), script: "quiet_use".into(), ..Activator::default() }.into());
    objects.push(Npc { id: PERSON.into(), name: "Person".into(), race: "Dark Elf".into(), class: "Trader".into(), script: "quiet_death".into(), ..Npc::default() }.into());
    let mut village = Cell { name: "Seyda Neen".into(), ..Cell::default() };
    village.data.grid = (-2, -9);
    for (refr_index, id, translation) in [(901, "quiet_stone", [-11_700.0, -70_700.0, 0.0]), (902, PERSON, [-11_884.0, -70_428.0, 0.0])] {
        village.references.insert((0, refr_index), Reference { refr_index, id: id.into(), translation, ..Reference::default() });
    }
    objects.push(village.into());
    Plugin { objects }.save_bytes().expect("a content file")
}

/// Who marked `Rpg` in how many of [`FRAMES`] frames (the schedule of the system that ran at the tick of the mark), and how often a script ran.
fn watch(app: &mut App, what: &str) -> (BTreeMap<String, u32>, usize) {
    let (mut marks, mut runs) = (BTreeMap::new(), 0);
    let mut last = app.world().resource_ref::<Rpg>().last_changed();
    for _ in 0..FRAMES {
        app.update();
        runs += app.world().resource::<GlobalScripts>().runs();
        let now = app.world().resource_ref::<Rpg>().last_changed();
        if now != std::mem::replace(&mut last, now) {
            let schedules = app.world().resource::<Schedules>().iter();
            let ran = schedules.filter(|(_, s)| s.systems().is_ok_and(|mut all| all.any(|(_, s)| s.get_last_run() == now)));
            let labels: Vec<_> = ran.map(|(label, _)| format!("{label:?}")).collect();
            *marks.entry(labels.join(" or ")).or_default() += 1;
        }
    }
    println!("{what}: marked by {marks:?}; scripts ran {runs} times, {} asleep", app.world().resource::<GlobalScripts>().rested());
    (marks, runs)
}

fn assert_quiet(app: &mut App, what: &str) {
    let clock = app.world().resource::<GameClock>().now;
    let (marks, runs) = watch(app, what);
    assert!(marks.is_empty(), "{what}: `Rpg` marked by {marks:?}");
    assert_eq!(runs, 0, "{what}: scripts ran");
    assert!(app.world().resource::<GlobalScripts>().rested() >= 4, "{what}: every waiting script is there");
    assert!(app.world().resource::<GameClock>().now > clock, "{what}: the clock runs");
}

fn wait(app: &mut App, frames: u32) {
    (0..frames).for_each(|_| app.update());
}

#[test]
#[ignore = "bakes and plays a made-up install in a process of its own (it chooses the user's folder); no original file needed"]
fn waiting_scripts_sleep_in_the_whole_game() {
    let temp = tempfile::tempdir().unwrap();
    let kept = std::env::var_os("MADE_UP").map(std::path::PathBuf::from);
    let folder = kept.unwrap_or_else(|| temp.path().to_owned());
    let root = folder.join("install");
    install::write(&root);
    std::fs::write(root.join("Data Files/quiet.esp"), waiting()).unwrap();
    std::fs::write(root.join("Morrowind.ini"), "[Game Files]\nGameFile0=Morrowind.esm\nGameFile1=quiet.esp\n").unwrap();
    let at = |f: &str| folder.join(f).to_str().unwrap().to_owned();
    let cli = |args: &[&str]| {
        let (root, user, cache) = (at("install"), at("user"), at("cache"));
        let all = ["bevyrrowind", "--morrowind", &root, "--user-data", &user].into_iter().chain(args.iter().copied()).chain(["--cache", &cache]);
        Cli::try_parse_from(all).expect("the command line")
    };
    // It says what it misses of the original and goes on.
    if let Err(e) = super::run(cli(&["bake"])) {
        println!("bake: {e}");
    }
    let view = cli(&["view", "Seyda Neen", "--camera", "-169.8,1.8,1008.2,-169.8,1.5,1006.2", "--hour", "10", "--mute"]);
    let Some(Command::View { cell, flags, .. }) = view.command else { panic!("view") };
    let (install, _) = mw_install::MorrowindInstall::detect(Some(&root)).unwrap();
    let (vfs, content) = super::load(&install, false).unwrap();
    let (label, center) = super::exterior_place(&content.db, &cell).expect("the place");
    let options = super::exterior_start(&install, &vfs, content.db, (&label, center), flags).unwrap();
    let mut app = mw_exterior_bevy::exterior::build(std::sync::Arc::new(vfs), options, true).expect("the game builds");
    app.insert_resource(bevy::ecs::error::FallbackErrorHandler(|_, _| {})) // systems that want a GPU
        .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
        .insert_resource(bevy::image::CompressedImageFormatSupport(bevy::image::CompressedImageFormats::BC));
    app.finish();
    app.cleanup();
    until(&mut app, "the place streamed in", |w| {
        let streaming = w.resource::<Streaming>();
        w.resource::<ActiveWorldspace>().0.as_ref().is_some_and(|at| streaming.has_directory(at)) && streaming.is_idle()
    });
    app.insert_resource(Settled);
    app.world_mut().resource_mut::<sf_world_bevy::RevealGate>().precompile_max_secs = 0.0;
    until(&mut app, "the player stands there", |w| w.query::<&PlayerCamera>().iter(w).count() == 1);
    until(&mut app, "the person is in talk range", |w| {
        look_at_nearest(w);
        w.resource::<Focus>().target.as_ref().is_some_and(|t| w.resource::<Rpg>().is_npc(&RecordId::new(&t.record)))
    });
    wait(&mut app, 300);
    assert_quiet(&mut app, "beside a person");

    look_at_nearest(app.world_mut());
    wait(&mut app, 4);
    key(&mut app, ButtonState::Pressed);
    wait(&mut app, 4);
    key(&mut app, ButtonState::Released);
    until(&mut app, "the conversation", |w| w.query::<&DialogueScreen>().iter(w).count() == 1);
    wait(&mut app, 30);
    let (marks, runs) = watch(&mut app, "in an open talk");
    assert!(marks.is_empty(), "in an open talk: `Rpg` marked by {marks:?}");
    assert_eq!(runs, 0, "in an open talk: scripts ran");
    let world = app.world_mut();
    let screen = world.query_filtered::<Entity, With<DialogueScreen>>().single(world).unwrap();
    world.write_message(DialogueRequestEvent { screen, request: DialogueRequest::Goodbye });
    until(&mut app, "the talk is over", |w| w.query::<&DialogueScreen>().iter(w).count() == 0);
    wait(&mut app, 60);
    assert_quiet(&mut app, "after the talk");
}
