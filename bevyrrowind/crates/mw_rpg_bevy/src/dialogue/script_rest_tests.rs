//! `mw.script.rest`: scripts that sleep while nothing they read changed give the same ops, variables and saves as
//! scripts that run in every tick, over made-up scripts and some hundred ticks of made-up events.

#![allow(clippy::float_cmp, reason = "script values here are small integers, stored exactly")]

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use bevy_app::prelude::*;
use bevy_ecs::change_detection::DetectChangesMut as _;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_rpg::{NoSheets, UseVerb};
use sf_records::RecordDb;
use sf_rpg::ActorKey;
use sf_tunables_bevy::Tunables;
use tes3::esp::{
    Activator, Cell, Dialogue, DialogueInfo, DialogueType2, GlobalValue, GlobalVariable, MiscItem, Npc, Reference, Script,
    StartScript,
};

use super::local_scripts::{RegionCell, ScriptRegion};
use super::{GlobalScripts, Rpg, id};

/// Scripts on placed things, by reference number from 1; [`MORTAL`] is a person.
const PLACED: &[(&str, &str)] = &[
    ("r_idle", "short a"),
    ("r_stage", "short done\nif ( done == 0 )\nif ( GetJournalIndex r_quest >= 10 )\nset done to 1\nset tally to tally + 1\nendif\nendif"),
    ("r_flag", "short seen\nset seen to flag"),
    ("r_hour", "short late\nif ( gamehour > 12.5 )\nset late to 1\nelse\nset late to 0\nendif"),
    ("r_timer", "float t\nset t to t + GetSecondsPassed\nif ( t > 0.4 )\nset t to 0\nset beat to beat + 1\nendif"),
    ("r_item", "short n\nset n to player->GetItemCount \"r_coin\"\nif ( n > 4 )\nplayer->RemoveItem \"r_coin\" 3\nendif"),
    ("r_use", "if ( OnActivate == 1 )\nset tally to tally + 1\nActivate\nendif"),
    ("r_dead", "short n\nset n to GetDeadCount \"r_mortal\""),
    ("r_menu", "short m\nif ( MenuMode == 1 )\nset m to 1\nelse\nset m to 0\nendif"),
    ("r_cell", "short c\nif ( CellChanged == 1 )\nset c to c + 1\nendif"),
    ("r_say", "if ( flag == 2 )\nMessageBox \"two\"\nendif"),
    ("r_control", "if ( flag == 3 )\nStartScript r_glob\nendif\nif ( flag == 4 )\nStopScript r_glob\nendif"),
    ("r_asks", "short r\nset r to ScriptRunning r_glob"),
    ("r_other", "short x\nset x to r_glob.n"),
    ("r_writes", "if ( flag == 5 )\nset r_glob.n to 7\nset flag to 0\nendif"),
    ("r_same", "set still to 1"),
    ("r_mortal", "short d\nif ( OnDeath == 1 )\nset d to d + 1\nset tally to tally + 10\nendif"),
];
const MORTAL: &str = "r_mortal";
/// On the start list: the last reads what the ones before it write in the same tick.
const GLOBALS: &[(&str, &str)] = &[
    ("r_glob", "short n\nif ( n == 7 )\nset n to 0\nJournal r_quest 10\nendif"),
    ("r_pay", "short paid\nif ( beat > 3 )\nset beat to 0\nplayer->AddItem \"r_coin\" 1\nendif\nif ( tally > paid )\nset paid to tally\nplayer->AddItem \"r_coin\" 1\nendif"),
    ("r_late", "short b\nset b to beat"),
];

fn placement(n: usize) -> u128 {
    mw_world::ids::placement_id("test", u32::try_from(n).unwrap() + 1).0
}

fn numbered(name: &str) -> u128 {
    placement(PLACED.iter().position(|(n, _)| *n == name).unwrap())
}

fn records(placed: &[(&str, &str)], globals: &[(&str, &str)]) -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for name in ["flag", "tally", "beat", "still"] {
        let global = GlobalVariable { id: name.into(), value: GlobalValue::Short(0), ..Default::default() };
        db.define(src, id(name), global).unwrap();
    }
    let hour = GlobalVariable { id: "gamehour".into(), value: GlobalValue::Float(9.0), ..Default::default() };
    db.define(src, id("gamehour"), hour).unwrap();
    db.define(src, id("r_coin"), MiscItem { id: "r_coin".into(), ..Default::default() }).unwrap();
    for (name, body) in placed.iter().chain(globals) {
        let text = format!("Begin {name}\n{body}\nEnd\n");
        db.define(src, id(name), Script { id: (*name).into(), text, ..Default::default() }).unwrap();
    }
    for (i, (name, _)) in globals.iter().enumerate() {
        let start = StartScript { id: i.to_string(), script: (*name).into(), ..Default::default() };
        db.define(src, id(&i.to_string()), start).unwrap();
    }
    let mut cell = Cell::default();
    for (i, (name, _)) in placed.iter().enumerate() {
        if db.get::<Activator>(&id(name)).is_none() {
            if *name == MORTAL {
                db.define(src, id(name), Npc { id: (*name).into(), script: (*name).into(), ..Default::default() }).unwrap();
            } else {
                db.define(src, id(name), Activator { id: (*name).into(), script: (*name).into(), ..Default::default() }).unwrap();
            }
        }
        let refr_index = u32::try_from(i).unwrap() + 1;
        cell.references.insert((0, refr_index), Reference { mast_index: 0, refr_index, id: (*name).into(), ..Reference::default() });
    }
    db.define(src, mw_records::keys::exterior((0, 0)), cell).unwrap();
    let quest = Dialogue { id: "r_quest".into(), dialogue_type: DialogueType2::Journal, ..Default::default() };
    let mut stage = DialogueInfo { id: "r_quest10".into(), text: "Ten.".into(), ..Default::default() };
    stage.data.disposition = 10;
    db.define(src, mw_records::keys::info(&quest, &stage), stage).unwrap();
    db.define(src, id("r_quest"), quest).unwrap();
    db
}

/// The script tick on `FixedUpdate`, one tick a frame, in the placed things' cell.
fn app(db: RecordDb, rest: bool) -> App {
    let mut rpg = Rpg::new(Arc::new(db)).unwrap();
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    super::global_scripts::add(&mut app, &mut rpg);
    app.insert_resource(rpg);
    switch(&mut app, rest);
    app.world_mut().resource_mut::<ScriptRegion>().centre = Some(RegionCell::Exterior(0, 0));
    app
}

fn switch(app: &mut App, on: bool) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let rest = tunables.id("mw.script.rest").unwrap();
    tunables.set_text(rest, if on { "true" } else { "false" }).unwrap();
}

fn console(app: &mut App, line: &str) {
    app.world_mut().resource_mut::<Rpg>().run_console(line, None, &NoSheets).unwrap();
}

fn runs(app: &App) -> usize {
    app.world().resource::<GlobalScripts>().runs()
}

/// One event of the made-up play; `n` picks it.
fn event(app: &mut App, n: u32, menu: &mut bool, saved: &mut Option<super::global_scripts::ScriptsSave>) {
    match n {
        0..=5 => console(app, &format!("set flag to {n}")),
        6 => console(app, "Journal \"r_quest\" 10"),
        7 => console(app, "SetJournalIndex \"r_quest\" 0"),
        8 => console(app, "player->AddItem \"r_coin\" 2"),
        9 => {
            app.world_mut().resource_mut::<GlobalScripts>().press(numbered("r_use"), UseVerb::default());
        }
        10 => {
            let mut rpg = app.world_mut().resource_mut::<Rpg>();
            rpg.state.deaths.unseen.insert(ActorKey(numbered(MORTAL)));
            *rpg.state.deaths.counts.entry(id(MORTAL)).or_default() += 1;
        }
        11 => *menu = !*menu,
        12 => {
            let x = i32::from(app.world().resource::<ScriptRegion>().centre == Some(RegionCell::Exterior(0, 0)));
            app.world_mut().resource_mut::<ScriptRegion>().centre = Some(RegionCell::Exterior(x, 0));
        }
        13 => console(app, "set r_glob.n to 7"),
        14 => console(app, "set r_stage.done to 0"),
        15 => *saved = Some(app.world().resource::<GlobalScripts>().snapshot(app.world().resource::<Rpg>())),
        _ => {
            if let Some(save) = saved {
                app.world_mut().resource_scope(|world, mut scripts: bevy_ecs::prelude::Mut<GlobalScripts>| {
                    scripts.load(save, &mut world.resource_mut::<Rpg>());
                });
            }
        }
    }
}

/// `ticks` of play seeded by `seed`: what each tick left behind, and how many scripts ran.
fn play(rest: bool, seed: u64, ticks: u32) -> (Vec<String>, usize) {
    let mut app = app(records(PLACED, GLOBALS), rest);
    let (mut rng, mut total, mut menu, mut saved, mut out) = (seed, 0, false, None, Vec::new());
    let mut roll = |below: u64| {
        rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (rng >> 33) % below
    };
    for tick in 0..ticks {
        if roll(4) == 0 {
            event(&mut app, u32::try_from(roll(17)).unwrap(), &mut menu, &mut saved);
        }
        // The clock turns this one global without a sign of it.
        #[allow(clippy::cast_precision_loss)]
        let hour = 9.0 + (tick % 200) as f32 * 0.05;
        app.world_mut().resource_mut::<Rpg>().bypass_change_detection().state.globals.insert(id("gamehour"), hour);
        app.world_mut().insert_resource(super::ScreenStackRes::default());
        if menu {
            open_menu(&mut app);
        }
        app.update();
        total += runs(&app);
        let rpg = app.world().resource::<Rpg>();
        let mut globals: Vec<_> = rpg.state.globals.iter().map(|(k, v)| format!("{k}={v}")).collect();
        globals.sort();
        let mut line = app.world().resource::<GlobalScripts>().last_ops.clone();
        let coins = rpg.state.pc.loadout.count(&id("r_coin"));
        write!(line, "\n{globals:?} {coins} {}", rpg.state.world.quests.stage(&id("r_quest"))).unwrap();
        for (i, (name, _)) in PLACED.iter().enumerate() {
            write!(line, "\n{name} {:?}", rpg.script_locals.object_locals(mw_script::LocalKey::Placement(placement(i)))).unwrap();
        }
        write!(line, "\n{:?}", app.world().resource::<GlobalScripts>().snapshot(rpg)).unwrap();
        out.push(line);
    }
    (out, total)
}

fn open_menu(app: &mut App) {
    app.world_mut().resource_mut::<super::ScreenStackRes>().0.push(&mw_boot_bevy::ui_screens::screens(), "dialogue").unwrap();
}

#[test]
fn resting_scripts_play_like_scripts_that_run_in_every_tick() {
    let mut kinds =
        ["Journal", "AddItem", "RemoveItem", "MessageBox", "Activate", "DeathSeen", "SetLocal", "SetGlobal"].map(|k| (k, 0));
    for seed in 1..=6 {
        let (always, all) = play(false, seed, 400);
        let (resting, some) = play(true, seed, 400);
        for (tick, (a, b)) in always.iter().zip(&resting).enumerate() {
            assert_eq!(a, b, "seed {seed}, tick {tick}");
        }
        for (kind, n) in &mut kinds {
            *n += always.iter().filter(|t| t.lines().next().unwrap_or_default().contains(*kind)).count();
        }
        assert!(some * 10 < all * 7, "seed {seed}: {some} of {all} runs");
        println!("seed {seed}: {some} of {all} runs");
    }
    println!("ticks with an op of each kind: {kinds:?}");
    assert!(kinds.iter().all(|(_, n)| *n > 0), "every kind of op was played: {kinds:?}");
}

/// Fifty scripts that wait: none runs again until the variable they read changes, then each runs once.
#[test]
fn waiting_scripts_sleep_until_what_they_read_changes() {
    let names: Vec<String> = (0..50).map(|i| format!("w_{i}")).collect();
    let placed: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "short on\nif ( flag == 1 )\nset on to 1\nendif")).collect();
    let mut app = app(records(&placed, &[]), true);
    for _ in 0..4 {
        app.update();
    }
    let hundred = |app: &mut App| -> usize {
        (0..100)
            .map(|_| {
                app.update();
                runs(app)
            })
            .sum()
    };
    assert_eq!(hundred(&mut app), 0, "a hundred ticks with nothing changed");
    console(&mut app, "set flag to 1");
    app.update();
    assert_eq!(runs(&app), 50, "in the same tick");
    // Their own variable changed: one more look at it, then they sleep.
    assert_eq!(hundred(&mut app), 50);
    switch(&mut app, false);
    app.update();
    app.update();
    assert_eq!(runs(&app), 50, "the switch is off: all run in every tick");
}

/// A script that counts time runs in every tick and wakes nobody but in the tick it writes something new.
#[test]
fn a_timer_wakes_nobody() {
    let timer = "float t\nset t to t + GetSecondsPassed\nset still to 1";
    let mut app = app(records(&[("w_timer", timer), ("w_wait", "short a\nset a to flag")], &[]), true);
    for _ in 0..6 {
        app.update();
    }
    for _ in 0..50 {
        app.update();
        assert_eq!(runs(&app), 1);
    }
}
