//! `StartCombat` and `StopCombat` from a script to the fight (`mw_walkers_bevy::script_fights`): the talk, the message and
//! `sf_ai_bevy`'s real sight and combat decision over made-up records on open ground. And what makes someone attack on
//! sight (`fight_disposition`, `mw_walkers_bevy::fight_sight`): `SetFight`, `ModFight` and a taunt, over real sheets.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{Fixed, Time, TimeUpdateStrategy};
use mw_game_core::player::HOST_KEY;
use mw_rpg::{MwSheets, NoSheets, PersuasionKind};
use mw_stats::{MwGmst, MwTable, SkillInfo, openmw_rules};
use mw_walkers_bevy::fight_sight::{Aggressive, FightSetting};
use mw_walkers_bevy::script_fights::ScriptFight;
use sf_ai::{HostileReason, PerceptTarget};
use sf_ai_bevy::{AiActor, AiCombat, AiConcernPlugin, AiHostilities, AiObserver, AiSightPlugin, Perceivable, PerceivablePose};
use sf_character_bevy::CharacterPlacement;
use sf_controller::{GroundHit, GroundProbe, ProbeQuery};
use sf_controller_bevy::{Mover, MoverParams};
use sf_coords::WorldPos;
use sf_records::RecordDb;
use sf_rpg::ActorKey;
use sf_stats_bevy::sf_stats::{Inputs, StatOp, StatOwner};
use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes, Stats};
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::DialogueScreen;
use tes3::esp::{Cell, Creature, Dialogue, DialogueInfo, DialogueType2, Npc, Reference, Script, StartScript};

use super::{
    ActiveTalk, DialogueClose, DialogueRequestEvent, Rpg, add_ui_router, close_dialogue, end_closed_talk, global_scripts, host_dialogue, id,
    send_ai_pushes, send_stat_commands,
};
use crate::stats::MwStats;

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

/// A greeting's result that picks a fight and ends the talk.
const PICKS_A_FIGHT: &str = "StartCombat player\nGoodbye";

/// `rowdy`, whose greeting runs `greeting`; `beast`, a creature; `script` as a global started with the game.
fn records(greeting: &str, script: Option<&str>) -> RecordDb {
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
        script_text: greeting.into(),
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

fn rpg(greeting: &str, script: Option<&str>) -> Rpg {
    let mut rpg = Rpg::new(Arc::new(records(greeting, script))).unwrap();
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
    run_globals(world(rpg("", Some(text))))
}

fn run_globals((mut app, npc, creature): (App, Entity, Entity)) -> (App, Entity, Entity) {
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
    let mut rpg = rpg(PICKS_A_FIGHT, None);
    let (talk, view) = rpg.open(ROWDY, &NoSheets).unwrap();
    let (mut app, npc, creature) = world(rpg);
    app.add_message::<DialogueRequestEvent>()
        .insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()))
        .init_resource::<ScreenStackRes>()
        .add_systems(Update, (host_dialogue, end_closed_talk).chain().before(send_ai_pushes));
    let screen = app.world_mut().spawn((UiScreenRoot("dialogue".into()), DialogueScreen::new(view))).id();
    app.insert_resource(ActiveTalk { talk, screen, cause: sf_rpg::talk::TalkCause::Activate });
    app.world_mut().resource_mut::<ScreenStackRes>().0.push(&mw_boot_bevy::ui_screens::screens(), "dialogue").unwrap();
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

/// [`world`] with sheets for the player and both actors, their Fight at `fight`, who now look at the player: nobody put
/// them on watch, the game's own rule does.
fn world_with_sheets(rpg: Rpg, fight: i32) -> (App, Entity, Entity) {
    let (mut app, npc, creature) = world(rpg);
    let skills = std::array::from_fn(|_| SkillInfo { governing: 0, specialization: 0, use_values: [1.0, 0.0, 0.0, 0.0] });
    let table = Arc::new(MwTable::with_skills(skills).unwrap());
    let rules = openmw_rules(&table, &MwGmst::vanilla());
    let sheet = |owner, inputs: Inputs, ops: &[StatOp]| {
        let sheet = mw_stats::new_sheet(&table, &rules, owner, &inputs, ops).0;
        Stats::new(owner, sheet, inputs)
    };
    app.add_plugins(SfStatsPlugin);
    app.world_mut().spawn(sheet(StatOwner::Player(HOST_KEY), Inputs { is_player: true, ..Inputs::default() }, &[]));
    #[allow(clippy::cast_precision_loss)]
    let rating = [StatOp::SetBase { stat: table.idx.ai_settings[1], value: fight as f32 }];
    let east = std::f32::consts::FRAC_PI_2;
    for (e, key, x, yaw) in [(npc, ROWDY, 4.0, -east), (creature, beast(), -4.0, east)] {
        let at = WorldPos::ORIGIN.offset(Vec3::new(x, 0.0, 0.0));
        let setting = FightSetting { fight, flee: 0, disposition: if e == npc { 0 } else { 50 }, npc: e == npc, ignore_height: false };
        app.world_mut().entity_mut(e).insert((
            Mover::new(at, yaw, MoverParams::default(), WorldPos::ORIGIN),
            setting,
            CharacterPlacement(sf_world::PlacementId(key.0)),
            sheet(StatOwner::Actor(key), Inputs::default(), &rating),
        ));
    }
    app.insert_resource(StatTableRes(Arc::new(table.table.clone())))
        .insert_resource(StatRules(Arc::new(rules)))
        .insert_resource(MwStats { table, gmst: MwGmst::vanilla(), db: Arc::new(records("", None)) })
        .add_systems(Update, send_stat_commands);
    mw_walkers_bevy::fight_sight::add(&mut app);
    super::fight_disposition::add(&mut app);
    (app, npc, creature)
}

/// [`world_with_sheets`], everyone's Fight 0, with the global script `text` running.
fn scripted_with_sheets(text: &str) -> (App, Entity, Entity) {
    run_globals(world_with_sheets(rpg("", Some(text)), 0))
}

fn fight(app: &App, e: Entity) -> i32 {
    app.world().get::<FightSetting>(e).unwrap().fight
}

fn updates(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn why(app: &App, actor: ActorKey) -> Option<HostileReason> {
    app.world().resource::<AiHostilities>().get(actor).and_then(|h| h.get(PLAYER)).map(|h| h.reason)
}

/// A script raises the Fight of a person or a creature: the check reads it, and whoever it is attacks when it sees the
/// player, without an order. The other one stays calm.
#[test]
fn whom_a_script_angers_attacks_on_sight() {
    for (order, reads) in [("SetFight 100", 100), ("ModFight 90", 90)] {
        for name in ["rowdy", "beast"] {
            let (mut app, npc, creature) = scripted_with_sheets(&format!("Begin sf_go\n\"{name}\"->{order}\nStopScript sf_go\nEnd\n"));
            let (angry, calm) = if name == "beast" { ((creature, beast()), (npc, ROWDY)) } else { ((npc, ROWDY), (creature, beast())) };
            updates(&mut app, 5);
            assert_eq!((fight(&app, angry.0), fight(&app, calm.0)), (reads, 0), "{name} {order}");
            assert!(app.world().get::<Aggressive>(angry.0).is_some(), "{name} {order}: on watch");
            updates(&mut app, 8 * 60);
            assert_eq!(why(&app, angry.1), Some(HostileReason::Rating), "{name} {order}");
            assert_eq!(fights(&app, angry.0), Some(PLAYER), "{name} {order}");
            assert_eq!((why(&app, calm.1), fights(&app, calm.0)), (None, None), "{name} {order}: the other one");
            assert!(app.world().resource::<Sent>().0.is_empty(), "nobody ordered it");
        }
    }
}

/// A script's Flee reaches what the flee rating reads (`mw_walkers_bevy::flee_rating`), a person's and a creature's.
#[test]
fn a_scripts_flee_counts() {
    for (order, reads) in [("SetFlee 100", 100), ("ModFlee 30", 30)] {
        let text = format!("Begin sf_go\n\"rowdy\"->{order}\n\"beast\"->{order}\nStopScript sf_go\nEnd\n");
        let (mut app, npc, creature) = scripted_with_sheets(&text);
        updates(&mut app, 5);
        let flee = [npc, creature].map(|e| app.world().get::<FightSetting>(e).unwrap().flee);
        assert_eq!((flee, fight(&app, npc)), ([reads; 2], 0), "{order}");
    }
}

/// `SetFight 0` and `StopCombat` in one script end a fight for good; `StopCombat` alone leaves the rating, which starts the next.
#[test]
fn a_fight_ended_with_its_rating_does_not_start_again() {
    for (calm, again) in [("\"beast\"->SetFight 0\n", false), ("", true)] {
        let text = format!(
            "Begin sf_go\nshort n\nset n to n + 1\nif ( n == 1 )\n\"beast\"->SetFight 100\nelseif ( n == 480 )\n{calm}\"beast\"->StopCombat\nStopScript sf_go\nendif\nEnd\n"
        );
        let (mut app, _, creature) = scripted_with_sheets(&text);
        updates(&mut app, 470);
        assert_eq!(fights(&app, creature), Some(PLAYER));
        updates(&mut app, 12);
        assert_eq!(app.world().resource::<Sent>().0, [ScriptFight::Stop { actor: beast() }]);
        let mut restarted = false;
        for _ in 0..8 * 60 {
            app.update();
            restarted |= why(&app, beast()).is_some() || fights(&app, creature).is_some();
        }
        assert_eq!(restarted, again, "calmed: {}", !again);
        assert_eq!(app.world().get::<Aggressive>(creature).is_some(), again);
    }
}

/// Taunts raise a person's Fight on its sheet until it attacks; at 70 it does not yet.
#[test]
fn a_taunted_person_attacks() {
    let mut rpg = rpg("", None);
    let (mut talk, _) = rpg.open(ROWDY, &NoSheets).unwrap();
    let (mut app, npc, creature) = world_with_sheets(rpg, 70);
    updates(&mut app, 8 * 60);
    assert_eq!((fight(&app, npc), why(&app, ROWDY)), (70, None), "not angry enough");
    for tick in 0..60 {
        let taunted = app.world_mut().resource_scope(|world, mut rpg: Mut<Rpg>| {
            let sheets = super::WorldSheets(world);
            assert!(sheets.actor(ROWDY).is_some());
            rpg.persuade(&mut talk, PersuasionKind::Taunt, &sheets, tick)
        });
        assert!(taunted.is_ok());
        updates(&mut app, 5);
    }
    assert!(fight(&app, npc) > 80, "{}", fight(&app, npc));
    updates(&mut app, 8 * 60);
    assert_eq!((why(&app, ROWDY), fights(&app, npc)), (Some(HostileReason::Rating), Some(PLAYER)));
    assert_eq!((fight(&app, creature), fights(&app, creature)), (70, None));
}
