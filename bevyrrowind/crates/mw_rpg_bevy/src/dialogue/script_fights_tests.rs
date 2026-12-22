//! `StartCombat` and `StopCombat` from a script to the fight (`mw_walkers_bevy::script_fights`): the talk, the message and
//! `sf_ai_bevy`'s real sight and combat decision over made-up records on open ground.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{Fixed, Time, TimeUpdateStrategy};
use mw_game_core::player::HOST_KEY;
use mw_rpg::NoSheets;
use mw_walkers_bevy::script_fights::ScriptFight;
use sf_ai::{HostileReason, PerceptTarget};
use sf_ai_bevy::{AiActor, AiCombat, AiConcernPlugin, AiHostilities, AiObserver, AiSightPlugin, Perceivable, PerceivablePose};
use sf_controller::{GroundHit, GroundProbe, ProbeQuery};
use sf_controller_bevy::{Mover, MoverParams};
use sf_coords::WorldPos;
use sf_records::RecordDb;
use sf_rpg::ActorKey;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::DialogueScreen;
use tes3::esp::{Cell, Creature, Dialogue, DialogueInfo, DialogueType2, Npc, Reference, Script, StartScript};

use super::{
    ActiveTalk, DialogueClose, DialogueRequestEvent, Rpg, add_ui_router, close_dialogue, end_closed_talk, global_scripts, host_dialogue, id,
    registry, send_ai_pushes,
};

const ROWDY: ActorKey = ActorKey(1);
/// `beast`'s reference in its cell.
const BEAST_REF: u32 = 2;
const PLAYER: PerceptTarget = PerceptTarget::Player(HOST_KEY);

/// Open ground: nothing to stand between two people.
#[derive(Resource, Default)]
struct Open;

impl GroundProbe for Open {
    fn probe(&self, _: &[ProbeQuery], _: &mut [Option<GroundHit>]) {}
}

/// `rowdy`, whose greeting picks a fight and ends the talk; `beast`, a creature; `script` as a global started with the game.
fn records(script: Option<&str>) -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, id("rowdy"), Npc { id: "rowdy".into(), name: "Rowdy".into(), ..Default::default() }).unwrap();
    db.define(src, id("beast"), Creature { id: "beast".into(), name: "Beast".into(), ..Default::default() }).unwrap();
    let mut cell = Cell::default();
    let placed = Reference { mast_index: 0, refr_index: BEAST_REF, id: "beast".into(), ..Reference::default() };
    cell.references.insert((placed.mast_index, placed.refr_index), placed);
    db.define(src, mw_records::keys::exterior((0, 0)), cell).unwrap();
    let dial = Dialogue { id: "Greeting 0".into(), dialogue_type: DialogueType2::Greeting, ..Dialogue::default() };
    let mut info = DialogueInfo {
        id: "g1".into(),
        text: "Enough talk!".into(),
        speaker_id: "rowdy".into(),
        script_text: "StartCombat player\nGoodbye".into(),
        ..DialogueInfo::default()
    };
    info.data.speaker_rank = -1;
    info.data.player_rank = -1;
    db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
    db.define(src, id("Greeting 0"), dial).unwrap();
    if let Some(text) = script {
        db.define(src, id("sf_go"), Script { id: "sf_go".into(), text: text.into(), ..Default::default() }).unwrap();
        db.define(src, id("0"), StartScript { id: "0".into(), script: "sf_go".into(), ..Default::default() }).unwrap();
    }
    db
}

/// The creature's key: its place in the content (a script finds it by its record there; it never talks).
fn beast() -> ActorKey {
    ActorKey(mw_world::ids::placement_id("test", BEAST_REF).0)
}

fn rpg(script: Option<&str>) -> Rpg {
    let mut rpg = Rpg::new(Arc::new(records(script))).unwrap();
    assert!(rpg.add_actor(ROWDY, &id("rowdy"), "Balmora"));
    rpg
}

#[derive(Resource, Default)]
struct Sent(Vec<ScriptFight>);

fn collect(mut orders: MessageReader<ScriptFight>, mut sent: ResMut<Sent>) {
    sent.0.extend(orders.read().copied());
}

/// The world around `rpg`: both actors 4 m from the player, looking away. One `update` is one fixed tick.
fn world(rpg: Rpg) -> (App, Entity, Entity) {
    let mut app = App::new();
    add_ui_router(&mut app);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<Open>()
        .init_resource::<Sent>()
        .insert_resource(rpg)
        .add_plugins((AiSightPlugin::<Open>::default(), AiConcernPlugin::<Open>::default()));
    mw_walkers_bevy::script_fights::add(&mut app);
    app.add_systems(Update, (send_ai_pushes, collect).chain());
    app.world_mut().spawn((
        Perceivable { target: PLAYER, chest_m: 1.2, head_m: 1.6 },
        PerceivablePose { feet: WorldPos::ORIGIN, velocity: Vec3::ZERO },
    ));
    let [npc, creature] = [(ROWDY, 4.0), (beast(), -4.0)].map(|(key, x)| {
        let at = WorldPos::ORIGIN.offset(Vec3::new(x, 0.0, 0.0));
        let mover = Mover::new(at, 0.0, MoverParams::default(), WorldPos::ORIGIN);
        app.world_mut().spawn((AiActor(key), AiObserver { eye_m: 1.7 }, mover)).id()
    });
    (app, npc, creature)
}

/// [`world`] with the global script `text` running.
fn scripted(text: &str) -> (App, Entity, Entity) {
    let (mut app, npc, creature) = world(rpg(Some(text)));
    let mut rpg = app.world_mut().remove_resource::<Rpg>().unwrap();
    global_scripts::add(&mut app, &mut rpg);
    app.insert_resource(rpg);
    (app, npc, creature)
}

fn fights(app: &App, e: Entity) -> Option<PerceptTarget> {
    app.world().get::<AiCombat>(e).map(|c| c.target.target)
}

/// The whole way: the greeting says it, the window closes on Goodbye, and the person is in a fight with the player.
#[test]
fn a_talk_that_starts_combat_ends_with_the_person_attacking() {
    let mut rpg = rpg(None);
    let (talk, view) = rpg.open(ROWDY, &NoSheets).unwrap();
    let (mut app, npc, creature) = world(rpg);
    app.add_message::<DialogueRequestEvent>()
        .insert_resource(UiRegistryRes(registry()))
        .init_resource::<ScreenStackRes>()
        .add_systems(Update, (host_dialogue, end_closed_talk).chain().before(send_ai_pushes));
    let screen = app.world_mut().spawn((UiScreenRoot("dialogue".into()), DialogueScreen::new(view))).id();
    app.insert_resource(ActiveTalk { talk, screen, cause: sf_rpg::talk::TalkCause::Activate });
    app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry(), "dialogue").unwrap();
    app.finish();
    app.update();
    close_dialogue(&mut app, screen, DialogueClose::Goodbye);
    for _ in 0..5 {
        app.update();
    }
    assert!(!app.world().contains_resource::<ActiveTalk>(), "the talk is over");
    assert_eq!(app.world().resource::<Sent>().0, [ScriptFight::Start { actor: ROWDY, target: PLAYER }]);
    assert_eq!(fights(&app, npc), Some(PLAYER));
    assert_eq!(fights(&app, creature), None, "nobody else joins");
}

/// A global script that says it every tick keeps one fight; an order names another actor, a creature too; `StopCombat` ends it.
#[test]
fn a_global_script_starts_one_fight_and_stops_it() {
    let text = "Begin sf_go\nshort n\nset n to n + 1\nif ( n < 60 )\n\t\"beast\"->StartCombat player\nelseif ( n == 60 )\n\t\"beast\"->StopCombat\nendif\nEnd\n";
    let (mut app, npc, creature) = scripted(text);
    for _ in 0..40 {
        app.update();
    }
    let started = app.world().resource::<AiHostilities>().get(beast()).and_then(|h| h.get(PLAYER)).copied().expect("hostile");
    assert_eq!(started.reason, HostileReason::Script);
    assert!(started.since_tick < 10, "the first order's fight, not the last one's: {}", started.since_tick);
    assert_eq!((fights(&app, creature), fights(&app, npc)), (Some(PLAYER), None));
    assert!(app.world().resource::<Sent>().0.len() > 20, "ordered every tick");
    for _ in 0..40 {
        app.update();
    }
    assert_eq!(app.world().resource::<Sent>().0.last(), Some(&ScriptFight::Stop { actor: beast() }));
    assert!(app.world().resource::<AiHostilities>().is_empty());
    assert_eq!(fights(&app, creature), None);
}

/// An actor may be told to fight another one.
#[test]
fn an_order_may_name_another_actor() {
    let text = "Begin sf_go\n\"rowdy\"->StartCombat \"beast\"\nStopScript sf_go\nEnd\n";
    let (mut app, ..) = scripted(text);
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(app.world().resource::<Sent>().0, [ScriptFight::Start { actor: ROWDY, target: PerceptTarget::Actor(beast()) }]);
    assert!(app.world().resource::<AiHostilities>().hostile(ROWDY, PerceptTarget::Actor(beast())));
}
