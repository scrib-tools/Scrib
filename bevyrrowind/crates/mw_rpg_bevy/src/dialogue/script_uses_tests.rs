//! A player's use through the real order (press on the fixed tick, pipeline in `Update`, script on the next tick,
//! its result back through the pipeline), over made-up records. The locks are a stand-in in the real gates' set.

#![allow(clippy::float_cmp)] // whole counts

use std::sync::Arc;
use std::time::Duration;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_interaction::activation::verb;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::{ActivationSystems, InteractionPlugin, PendingUses, UseApproved, UseRefused};
use sf_records::RecordDb;
use sf_rpg::ActorKey;
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{Activated, ActivationOutcome, PLAYER, Placed, ScriptPlacements, ScriptSlot};
use sf_ui::UiRegistry;
use tes3::esp::{Activator, Cell, Container, GlobalValue, GlobalVariable, MiscItem, Reference, Script};

use super::local_scripts::{RegionCell, ScriptRegion};
use super::{GlobalScripts, Rpg, ScreenStackRes, UiRegistryRes, id};
use crate::inventory::{ItemRecords, TakeKind, TakeRequest, request_takes};
use crate::rest::RestOpen;

/// A bell: counts its uses in `dq_rung`, never calls `Activate`.
const BELL: u32 = 1;
const BED: u32 = 2;
/// A gem: counts its uses, then takes itself.
const GEM: u32 = 3;
/// A gem whose script needs a function that does not run yet.
const ODD_GEM: u32 = 4;
/// An activator whose script never ends once used.
const FAULTY: u32 = 5;
/// A gem whose script asks first: "Yes" takes it.
const ASKING_GEM: u32 = 7;
/// A chest that opens itself when `dq_open` is 1.
const CHEST: u32 = 6;

const COUNT_USES: &str = "if ( OnActivate == 1 )\nset dq_rung to dq_rung + 1";

fn records() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for name in ["dq_rung", "dq_open"] {
        let global = GlobalVariable { id: name.into(), value: GlobalValue::Short(0), ..Default::default() };
        db.define(src, id(name), global).unwrap();
    }
    let scripts = [
        ("dq_bell", format!("{COUNT_USES}\nendif")),
        ("dq_bed", "if ( MenuMode == 1 )\nreturn\nendif\nif ( OnActivate == 1 )\nShowRestMenu\nendif".into()),
        ("dq_gem", format!("{COUNT_USES}\nActivate\nendif")),
        ("dq_odd_gem", format!("{COUNT_USES}\nif ( GetWeaponDrawn == 1 )\nActivate\nendif\nendif")),
        ("dq_asking_gem", format!(
            "{COUNT_USES}\nMessageBox \"Take it?\" \"Yes\" \"No\"\nendif\nif ( GetButtonPressed == 0 )\nActivate\nendif"
        )),
        ("dq_faulty", format!("{COUNT_USES}\nwhile ( 1 )\nset dq_rung to dq_rung + 1\nendwhile\nendif")),
        ("dq_chest", "if ( dq_open == 1 )\nset dq_open to 0\nActivate\nendif".into()),
    ];
    for (name, body) in scripts {
        let text = format!("Begin {name}\n{body}\nEnd\n");
        db.define(src, id(name), Script { id: name.into(), text, ..Default::default() }).unwrap();
    }
    for name in ["dq_bell", "dq_bed", "dq_faulty"] {
        db.define(src, id(name), Activator { id: name.into(), script: name.into(), ..Default::default() }).unwrap();
    }
    for name in ["dq_gem", "dq_odd_gem", "dq_asking_gem"] {
        db.define(src, id(name), MiscItem { id: name.into(), script: name.into(), ..Default::default() }).unwrap();
    }
    let chest = Container { id: "dq_chest".into(), script: "dq_chest".into(), ..Default::default() };
    db.define(src, id("dq_chest"), chest).unwrap();
    let mut cell = Cell::default();
    for (n, base) in PLACED {
        cell.references.insert((0, n), Reference { mast_index: 0, refr_index: n, id: base.into(), ..Reference::default() });
    }
    db.define(src, mw_records::keys::exterior((0, 0)), cell).unwrap();
    db
}

const PLACED: [(u32, &str); 7] = [
    (BELL, "dq_bell"),
    (BED, "dq_bed"),
    (GEM, "dq_gem"),
    (ODD_GEM, "dq_odd_gem"),
    (FAULTY, "dq_faulty"),
    (CHEST, "dq_chest"),
    (ASKING_GEM, "dq_asking_gem"),
];

fn handle(n: u32) -> Handle {
    Handle(mw_world::ids::placement_id("test", n).0)
}

/// The presses the next fixed tick sends, as the validated `Activated`.
#[derive(Resource, Default)]
struct Presses(Vec<Activated>);

fn press_on_the_tick(mut presses: ResMut<Presses>, mut out: MessageWriter<Activated>) {
    out.write_batch(presses.0.drain(..));
}

/// The Luau scripts' answer: nothing handled.
fn answer(mut activated: MessageReader<Activated>, mut out: MessageWriter<ActivationOutcome>) {
    out.write_batch(activated.read().map(|a| ActivationOutcome { activation: *a, handled: false }));
}

#[derive(Resource, Default)]
struct Locked(bool);

fn lock(locked: Res<Locked>, mut pending: ResMut<PendingUses>) {
    for u in pending.uses_mut() {
        if locked.0 {
            u.refuse(TagId::of("locked"));
        }
    }
}

/// Everything that came out, over the whole run.
#[derive(Resource, Default)]
struct Out {
    approved: Vec<(Handle, Option<TagId>)>,
    refused: Vec<Handle>,
    rests: Vec<RestOpen>,
    takes: Vec<TakeKind>,
}

fn gather(
    mut out: ResMut<Out>,
    mut approved: MessageReader<UseApproved>,
    mut refused: MessageReader<UseRefused>,
    mut rests: MessageReader<RestOpen>,
    mut takes: MessageReader<TakeRequest>,
) {
    out.approved.extend(approved.read().map(|a| (a.activation.target, a.verb)));
    out.refused.extend(refused.read().map(|a| a.activation.target));
    out.rests.extend(rests.read().copied());
    out.takes.extend(takes.read().map(|t| t.kind));
}

/// The game's script tick, use pipeline and rest screen; `frame_ms`: how long a frame lasts (the tick: 16.7 ms). Two
/// ticks have run in the objects' cell.
fn app(frame_ms: u64) -> App {
    let db = Arc::new(records());
    let mut rpg = Rpg::new(Arc::clone(&db)).unwrap();
    let mut app = App::new();
    app.add_plugins((TimePlugin, InteractionPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(frame_ms)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(UiRegistryRes(UiRegistry::default()))
        .init_resource::<ScreenStackRes>()
        .insert_resource(ItemRecords(db))
        .init_resource::<ScriptPlacements>()
        .init_resource::<Presses>()
        .init_resource::<Locked>()
        .init_resource::<Out>()
        .add_message::<TakeRequest>()
        .add_message::<sf_ui_screens::RestScreenEvent>();
    super::global_scripts::add(&mut app, &mut rpg);
    super::questions::add_alone(&mut app);
    super::script_uses::add(&mut app);
    crate::rest::add(&mut app);
    app.insert_resource(rpg)
        .add_systems(FixedUpdate, press_on_the_tick)
        .add_systems(Update, answer.in_set(ScriptSlot::Update))
        .add_systems(Update, lock.in_set(ActivationSystems::Gates))
        .add_systems(Update, request_takes.after(ActivationSystems::Default))
        .add_systems(Last, gather);
    for (n, base) in PLACED {
        let placed = Placed { record: base.into(), worldspace: "test".into(), position: [0.0; 3], radius: 0.5 };
        app.world_mut().resource_mut::<ScriptPlacements>().loaded.insert(handle(n), placed);
    }
    app.world_mut().resource_mut::<ScriptRegion>().centre = Some(RegionCell::Exterior(0, 0));
    settle(&mut app);
    *app.world_mut().resource_mut::<Out>() = Out::default();
    app
}

/// A few ticks, whatever a frame's length.
fn settle(app: &mut App) {
    for _ in 0..24 {
        app.update();
    }
}

fn press(app: &mut App, n: u32, verb: Option<&str>) {
    let press = Activated { target: handle(n), actor: PLAYER, verb: verb.map(|v| TagId::of(v).0) };
    app.world_mut().resource_mut::<Presses>().0.push(press);
}

fn global(app: &App, name: &str) -> f32 {
    app.world().resource::<Rpg>().state.globals.get(&id(name)).copied().unwrap_or(0.0)
}

fn out(app: &App) -> &Out {
    app.world().resource::<Out>()
}

#[test]
fn a_use_reaches_the_script_once_and_the_default_waits() {
    let mut app = app(17);
    for uses in 1..=2_u8 {
        press(&mut app, BELL, None);
        settle(&mut app);
        assert_eq!(global(&app, "dq_rung"), f32::from(uses), "one read of 1 per use, then 0");
    }
    assert!(out(&app).approved.is_empty() && out(&app).refused.is_empty(), "the script never said Activate");
}

/// Frames shorter than a tick, as long, and longer (several ticks a frame): each press runs the default once.
#[test]
fn press_tick_and_result_lose_and_double_nothing() {
    for frame_ms in [4, 17, 60] {
        let mut app = app(frame_ms);
        for verb in [None, Some(verb::TAKE), None] {
            press(&mut app, GEM, verb);
            settle(&mut app);
        }
        let took = Some(TagId::of(verb::TAKE));
        assert_eq!(out(&app).approved, [(handle(GEM), None), (handle(GEM), took), (handle(GEM), None)], "{frame_ms} ms");
        assert_eq!(global(&app, "dq_rung"), 3.0, "{frame_ms} ms");
        assert_eq!(out(&app).takes, [TakeKind::Item; 3], "{frame_ms} ms");
    }
}

#[test]
fn a_bed_opens_the_rest_screen_once() {
    let mut app = app(17);
    press(&mut app, BED, None);
    settle(&mut app);
    assert_eq!(out(&app).rests, [RestOpen { bed: true }]);
    assert!(out(&app).approved.is_empty());
}

/// The lock judges the script's `Activate`, not the press.
#[test]
fn a_lock_stops_the_scripts_activate() {
    let mut app = app(17);
    app.world_mut().resource_mut::<Locked>().0 = true;
    press(&mut app, GEM, None);
    settle(&mut app);
    assert_eq!(global(&app, "dq_rung"), 1.0, "the script heard the use of a locked object");
    assert_eq!(out(&app).refused, [handle(GEM)], "its Activate was refused, once");
    assert!(out(&app).approved.is_empty());
}

#[test]
fn an_item_whose_script_does_not_run_whole_is_still_taken() {
    let mut app = app(17);
    press(&mut app, ODD_GEM, None);
    settle(&mut app);
    assert_eq!(out(&app).takes, [TakeKind::Item]);
    assert_eq!(global(&app, "dq_rung"), 0.0, "its script does not hear the use");
}

/// The use is the script's: "No" leaves the gem, "Yes" takes it once.
#[test]
fn an_item_asks_before_it_is_taken() {
    let mut app = app(17);
    for (index, took) in [(1, 0), (0, 1)] {
        press(&mut app, ASKING_GEM, None);
        settle(&mut app);
        assert_eq!(out(&app).takes.len(), 0, "it asks first");
        assert!(super::questions::choose(&mut app, index), "a box is up");
        settle(&mut app);
        assert_eq!(out(&app).takes, vec![TakeKind::Item; took], "button {index}");
        assert!(!super::questions::choose(&mut app, 0), "one box a use");
    }
}

/// Bashing is not the original game's: the script does not hear it.
#[test]
fn a_verb_of_ours_goes_past_the_script() {
    let mut app = app(17);
    press(&mut app, GEM, Some(verb::BASH));
    settle(&mut app);
    assert_eq!(out(&app).approved, [(handle(GEM), Some(TagId::of(verb::BASH)))]);
    assert_eq!(global(&app, "dq_rung"), 0.0);
}

/// `Activate` without a use opens what holds things (`OpenMW` `OpActivate`).
#[test]
fn a_chests_script_opens_it_by_itself() {
    let mut app = app(17);
    app.world_mut().resource_mut::<Rpg>().state.globals.insert(id("dq_open"), 1.0);
    settle(&mut app);
    assert_eq!(out(&app).takes, [TakeKind::Container]);
}

#[test]
fn a_failed_script_leaves_its_object_usable() {
    let mut app = app(17);
    press(&mut app, FAULTY, None);
    settle(&mut app);
    assert!(out(&app).approved.is_empty(), "the use the script failed on");
    assert_eq!(global(&app, "dq_rung"), 0.0, "its writes are gone");
    press(&mut app, FAULTY, None);
    settle(&mut app);
    assert_eq!(out(&app).approved, [(handle(FAULTY), None)], "the next use does the default");
}

/// A use and a result that wait when a save is loaded (or the scripts restart) are gone.
#[test]
fn nothing_waits_after_a_load() {
    for load in [true, false] {
        let mut app = app(17);
        app.world_mut().resource_scope(|world, mut scripts: Mut<GlobalScripts>| {
            let mut rpg = world.resource_mut::<Rpg>();
            assert!(scripts.press(handle(GEM).0, None) && scripts.press(handle(BED).0, None));
            rpg.script_uses.activations.push((handle(GEM).0, None));
            rpg.script_uses.rest = Some(true);
            rpg.script_uses.ask_greeting(Some(ActorKey(1)));
            let save = scripts.snapshot(&rpg);
            if load {
                scripts.load(&save, &mut rpg);
            } else {
                scripts.restart(&mut rpg);
            }
            assert!(rpg.script_uses.greetings.is_empty(), "load {load}: a talk still waits");
        });
        settle(&mut app);
        let out = out(&app);
        assert!(out.approved.is_empty() && out.rests.is_empty(), "load {load}: {:?}", out.approved);
        assert_eq!(global(&app, "dq_rung"), 0.0, "load {load}");
    }
}
