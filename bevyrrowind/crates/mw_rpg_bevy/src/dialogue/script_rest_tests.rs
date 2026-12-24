//! `mw.script.rest`: scripts that sleep while nothing they read changed give the same ops, variables and saves as
//! scripts that run in every tick, over made-up scripts and some hundred ticks of made-up events.

#![allow(clippy::float_cmp, reason = "script values here are small integers, stored exactly")]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use bevy_app::prelude::*;
use bevy_ecs::change_detection::DetectChangesMut as _;
use bevy_ecs::prelude::{Entity, With};
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::HOST_KEY;
use mw_rpg::{NoSheets, UseVerb};
use mw_stats::{MwGmst, MwTable, SkillInfo, openmw_rules};
use mw_walkers_bevy::script_ai::{AiPackageKind, AiRun};
use sf_diag_bevy::DiagCounters;
use sf_records::RecordDb;
use sf_rpg::{ActorKey, Attrs, PlayerId};
use sf_stats_bevy::sf_stats::{Inputs, StatOp, StatOwner};
use sf_stats_bevy::{SfStatsPlugin, Stats};
use sf_tunables_bevy::Tunables;
use sf_world::PlacementId;
use tes3::esp::{
    Activator, Cell, Dialogue, DialogueInfo, DialogueType2, GlobalValue, GlobalVariable, MiscItem, Npc, Reference, Script,
    StartScript,
};

use super::global_scripts::ScriptsSave;
use super::local_scripts::{RegionCell, ScriptRegion};
use super::{GlobalScripts, Rpg, ScriptLines, id};
use crate::stats::MwStats;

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
    ("r_query", "short b\nshort asked\nset b to GetButtonPressed\nif ( b != -1 )\nset tally to tally + b + 1\nendif\nif ( flag == 1 )\nif ( asked == 0 )\nset asked to 1\nMessageBox \"Pull %g?\" tally \"Yes\" \"No\"\nendif\nelse\nset asked to 0\nendif"),
    ("r_mortal", "short d\nif ( OnDeath == 1 )\nset d to d + 1\nset tally to tally + 10\nendif"),
];
const MORTAL: &str = "r_mortal";
/// On the start list: the last reads what the ones before it write in the same tick.
const GLOBALS: &[(&str, &str)] = &[
    ("r_glob", "short n\nif ( n == 7 )\nset n to 0\nJournal r_quest 10\nendif"),
    ("r_pay", "short paid\nif ( beat > 3 )\nset beat to 0\nplayer->AddItem \"r_coin\" 1\nendif\nif ( tally > paid )\nset paid to tally\nplayer->AddItem \"r_coin\" 1\nendif"),
    ("r_late", "short b\nset b to beat"),
];

/// Scripts that read what changes without a word: nothing marks [`Rpg`] when it does, so only their own unrest wakes them.
const UNSAID: &[(&str, &str)] = &[
    ("u_shy", "short a"),
    ("u_hides", "if ( flag == 1 )\nu_shy->Disable\nendif\nif ( flag == 2 )\nu_shy->Enable\nendif"),
    ("u_hidden", "short h\nset h to u_shy->GetDisabled"),
    ("u_near", "short near\nif ( GetDistance player < 200 )\nset near to 1\nelse\nset near to 0\nendif"),
    ("u_stat", "short s\nset s to player->GetPersonality"),
    (PERSON, "short k\nset k to GetCurrentAIPackage"),
    ("u_said", "short d\nset d to SayDone"),
    ("u_travel", "short t\nset t to GetPCTraveling"),
    ("u_purse", "short n\nset n to u_person->GetItemCount \"r_coin\""),
    // The cell does say so.
    ("u_place", "short c\nset c to GetPCCell \"r_town\""),
];
const PERSON: &str = "u_person";
/// A thing whose script runs while the player carries it.
const CHARM: (&str, &str) = ("u_charm", "short seen\nif ( flag == 3 )\nif ( seen != 3 )\nset tally to tally + 1\nendif\nendif\nset seen to flag");

fn placement(n: usize) -> u128 {
    mw_world::ids::placement_id("test", u32::try_from(n).unwrap() + 1).0
}

fn numbered(name: &str) -> u128 {
    let of = |all: &[(&str, &str)]| all.iter().position(|(n, _)| *n == name);
    placement(of(PLACED).or_else(|| of(UNSAID)).unwrap())
}

pub(super) fn records(placed: &[(&str, &str)], globals: &[(&str, &str)]) -> RecordDb {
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
    db.define(src, id(CHARM.0), MiscItem { id: CHARM.0.into(), script: CHARM.0.into(), ..Default::default() }).unwrap();
    for (name, body) in placed.iter().chain(globals).chain([&CHARM]) {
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
            if [MORTAL, PERSON].contains(name) {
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
pub(super) fn app(db: RecordDb, rest: bool) -> App {
    let mut rpg = Rpg::new(Arc::new(db)).unwrap();
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    super::global_scripts::add(&mut app, &mut rpg);
    super::questions::add_alone(&mut app);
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

pub(super) fn console(app: &mut App, line: &str) {
    app.world_mut().resource_mut::<Rpg>().run_console(line, None, &NoSheets).unwrap();
}

pub(super) fn runs(app: &App) -> usize {
    app.world().resource::<GlobalScripts>().runs()
}

/// The events of a made-up play: how many, and what the `n`th does.
type Events = (u64, fn(&mut App, u32, &mut bool, &mut Option<ScriptsSave>));

/// One event of the made-up play; `n` picks it.
fn event(app: &mut App, n: u32, menu: &mut bool, saved: &mut Option<ScriptsSave>) {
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
        17 | 18 => drop(super::questions::choose(app, usize::from(n == 18))),
        _ => {
            if let Some(save) = saved {
                app.world_mut().resource_scope(|world, mut scripts: bevy_ecs::prelude::Mut<GlobalScripts>| {
                    scripts.load(save, &mut world.resource_mut::<Rpg>());
                });
            }
        }
    }
}

/// One event of [`UNSAID`]'s play. All but the flag, the cell and the charm change what scripts read behind [`Rpg`]'s back.
fn unsaid(app: &mut App, n: u32, _: &mut bool, _: &mut Option<ScriptsSave>) {
    let odd = n % 2 == 1;
    let me = ActorKey(numbered("u_said"));
    match n {
        0..=3 => console(app, &format!("set flag to {n}")),
        4 | 5 => app.world_mut().resource_mut::<Rpg>().content.player.cell = if odd { "R_Town, Inn" } else { "Elsewhere" }.into(),
        6 => console(app, &format!("player->AddItem \"{}\" 1", CHARM.0)),
        7 => console(app, &format!("player->RemoveItem \"{}\" 1", CHARM.0)),
        8 | 9 => app.world_mut().resource_mut::<ScriptRegion>().player = Some([if odd { 1.0 } else { 100.0 }, 0.0, 0.0]),
        10 | 11 => spawn_player(app, if odd { 40.0 } else { 60.0 }),
        12 | 13 => {
            let last = odd.then_some(AiPackageKind::Travel);
            let run = AiRun { last, ..AiRun::default() };
            quiet(app, |rpg| rpg.content.ai_runs.0.extend([(ActorKey(numbered(PERSON)), run)]));
        }
        14 | 15 => {
            let lines = ScriptLines(Some(odd.then_some(Some(me)).into_iter().collect()));
            app.insert_resource(lines.clone());
            quiet(app, |rpg| rpg.content.script_lines = lines);
        }
        16 | 17 => quiet(app, |rpg| rpg.content.travelling = odd.then_some(PlayerId::HOST).into_iter().collect()),
        18 => quiet(app, |rpg| {
            let purse = rpg.state.inventories.entry(ActorKey(numbered(PERSON))).or_default();
            purse.loadout.add(id("r_coin"), 1, Attrs::new()).unwrap();
        }),
        _ => {
            let shy = PlacementId(numbered("u_shy"));
            let overlay = app.world().resource::<Rpg>().content.overlay.0.clone();
            overlay.write().unwrap().set_disabled(shy, odd);
        }
    }
}

/// The state, changed without a sign of it.
fn quiet(app: &mut App, change: impl FnOnce(&mut Rpg)) {
    change(app.world_mut().resource_mut::<Rpg>().bypass_change_detection());
}

/// The player's sheet, with this Personality.
fn spawn_player(app: &mut App, personality: f32) {
    let table = MwTable::with_skills(std::array::from_fn(|_| SkillInfo { governing: 0, specialization: 0, use_values: [0.0; 4] }));
    let table = Arc::new(table.unwrap());
    let rules = openmw_rules(&table, &MwGmst::vanilla());
    let (owner, inputs) = (StatOwner::Player(HOST_KEY), Inputs { is_player: true, ..Inputs::default() });
    let ops = [StatOp::SetBase { stat: table.idx.attributes[6], value: personality }];
    let sheet = mw_stats::new_sheet(&table, &rules, owner, &inputs, &ops).0;
    let world = app.world_mut();
    if !world.contains_resource::<MwStats>() {
        world.insert_resource(MwStats { table, gmst: MwGmst::vanilla(), db: Arc::new(RecordDb::new()) });
    }
    let old = world.query_filtered::<Entity, With<Stats>>().single(world).ok();
    match old {
        Some(e) => world.entity_mut(e).get_mut::<Stats>().unwrap().sheet = sheet,
        None => drop(world.spawn(Stats::new(owner, sheet, inputs))),
    }
}

/// `ticks` of play seeded by `seed`: what each tick left behind, and how many scripts ran.
fn play(rest: bool, seed: u64, ticks: u32) -> (Vec<String>, usize) {
    play_of(app(records(PLACED, GLOBALS), rest), PLACED, (19, event), seed, ticks)
}

fn play_of(mut app: App, placed: &[(&str, &str)], (kinds, event): Events, seed: u64, ticks: u32) -> (Vec<String>, usize) {
    let (mut rng, mut total, mut menu, mut saved, mut out) = (seed, 0, false, None, Vec::new());
    let mut roll = |below: u64| {
        rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (rng >> 33) % below
    };
    for tick in 0..ticks {
        if roll(4) == 0 {
            event(&mut app, u32::try_from(roll(kinds)).unwrap(), &mut menu, &mut saved);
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
        for (i, (name, _)) in placed.iter().enumerate() {
            write!(line, "\n{name} {:?}", rpg.script_locals.object_locals(mw_script::LocalKey::Placement(placement(i)))).unwrap();
        }
        let scripts = app.world().resource::<GlobalScripts>();
        write!(line, "\n{:?}\n{:?}", scripts.snapshot(rpg), scripts.questions).unwrap();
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
    let mut heard = 0;
    for seed in 1..=6 {
        let (always, all) = play(false, seed, 400);
        let (resting, some) = play(true, seed, 400);
        for (tick, (a, b)) in always.iter().zip(&resting).enumerate() {
            assert_eq!(a, b, "seed {seed}, tick {tick}");
        }
        heard += always.iter().filter(|t| t.contains("answers: [(")).count();
        for (kind, n) in &mut kinds {
            *n += always.iter().filter(|t| t.lines().next().unwrap_or_default().contains(*kind)).count();
        }
        assert!(some * 10 < all * 7, "seed {seed}: {some} of {all} runs");
        println!("seed {seed}: {some} of {all} runs");
    }
    println!("heard answers: {heard}");
    assert!(heard > 0, "nobody heard an answer");
    println!("ticks with an op of each kind: {kinds:?}");
    assert!(kinds.iter().all(|(_, n)| *n > 0), "every kind of op was played: {kinds:?}");
}

/// What changes without a word is read in every tick: a script that slept over it would play differently.
#[test]
fn what_changes_without_a_word_lets_no_reader_sleep() {
    let start = |rest| {
        let mut app = app(records(UNSAID, &[]), rest);
        app.add_plugins(SfStatsPlugin);
        app
    };
    let mut values = vec![BTreeSet::new(); UNSAID.len()];
    let mut charm = 0;
    for seed in 1..=4 {
        let (always, all) = play_of(start(false), UNSAID, (21, unsaid), seed, 400);
        let (resting, some) = play_of(start(true), UNSAID, (21, unsaid), seed, 400);
        for (tick, (a, b)) in always.iter().zip(&resting).enumerate() {
            assert_eq!(a, b, "seed {seed}, tick {tick}");
        }
        for (values, (name, _)) in values.iter_mut().zip(UNSAID) {
            let start = format!("{name} ");
            values.extend(always.iter().flat_map(|t| t.lines()).filter(|l| l.starts_with(&start)).map(str::to_owned));
        }
        charm += always.iter().filter(|t| t.lines().next().unwrap_or_default().contains("tally")).count();
        assert!(some < all, "seed {seed}: {some} of {all} runs");
    }
    for (values, (name, script)) in values.iter().zip(UNSAID) {
        assert!(!script.contains("\nset ") || values.len() > 1, "{name} read one value only: {values:?}");
    }
    assert!(charm > 0, "the carried thing's script never counted");
}

/// The gauges of a running game: how many scripts ran, how many slept.
#[test]
fn the_gauges_tell_who_ran_and_who_slept() {
    let mut app = app(records(&[("w_timer", "float t\nset t to t + GetSecondsPassed"), ("w_wait", "short a\nset a to flag")], &[]), true);
    let counters = DiagCounters::default();
    app.insert_resource(counters.clone());
    let read = |app: &mut App| {
        counters.clear();
        app.update();
        let mut found = BTreeMap::new();
        counters.drain(|_, def, value| found.extend([(def.name.clone(), value)]));
        ["mwscript/ran", "mwscript/slept"].map(|name| found[name])
    };
    for _ in 0..6 {
        app.update();
    }
    assert_eq!(read(&mut app), [Some(1.0), Some(1.0)]);
    switch(&mut app, false);
    app.update();
    assert_eq!(read(&mut app), [Some(2.0), Some(0.0)]);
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

/// BG-563: a question of the game one has left does not stand over the main menu, whether it was asked in the frame of the
/// leaving, under the black of a load that ended there, or in the frame after; nor does it come up in the next game. That
/// game's own questions do.
#[test]
fn a_question_of_a_left_game_never_stands_over_the_main_menu() {
    use sf_app_bevy::AppPhase;
    use sf_app_bevy::bevy_state::prelude::State;
    use sf_ui_bevy::MessageBoxes;
    use sf_world_bevy::FadeTransition;

    let mut app = app(RecordDb::new(), false);
    let ask = |app: &mut App, text: &str| {
        let question = mw_rpg::Question { text: text.into(), buttons: vec!["Ok".into()] };
        app.world_mut().resource_mut::<GlobalScripts>().questions.pose(None, question);
    };
    let shown = |app: &mut App| {
        app.update();
        app.world().resource::<MessageBoxes>().0.current().map(|b| b.text.clone())
    };
    app.insert_resource(State::new(AppPhase::InGame));
    app.insert_resource(FadeTransition::begun());
    ask(&mut app, "Asked under the black");
    assert_eq!(shown(&mut app), None, "held");

    app.insert_resource(State::new(AppPhase::Frontend));
    app.insert_resource(FadeTransition::default());
    assert_eq!(shown(&mut app), None, "in the frame of the leaving");
    ask(&mut app, "Asked in the frame after");
    assert_eq!(shown(&mut app), None, "in the frame after");

    app.insert_resource(State::new(AppPhase::InGame));
    assert_eq!(shown(&mut app), None, "nothing of it in the next game");
    ask(&mut app, "The next game's own");
    assert_eq!(shown(&mut app).as_deref(), Some("The next game's own"));
}
