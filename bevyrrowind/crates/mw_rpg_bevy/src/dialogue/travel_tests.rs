//! A trip bought end to end, headless: the game's own `dialogue::add`, the streamed world's plugin with its real
//! fade, the shipped kind file and a kind made up here by text only. Made up: the records, the clock's resource (nothing
//! advances it but the trip) and the conversation's opening. No character sheets (fares at the base price, nobody to rest); no
//! cell is baked, so the fade's hold ends at its cap.

use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::{AssetPlugin, MinimalPlugins, StandardMaterial};
use bevy_ecs::message::Messages;
use bevy_ecs::system::SystemState;
use mw_rpg::{MwService, MwWorld};
use sf_coords::WorldPos;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_rpg::service::{EntryDetail, EntryState, ServiceRequest};
use sf_rpg::talk::TalkCause;
use sf_rpg::{Attrs, ConversationCtx};
use sf_rpg_ui::{ActionId, DialogueRequest};
use sf_sky_bevy::sf_ids::clock::MS_PER_HOUR;
use sf_tunables_bevy::{AnyDef, SetBy, Value};
use sf_ui_bevy::UiRegistryRes;
use sf_ui_screens::{DialogueRequestEvent, ServiceIntent, ServiceLabels, ServiceScreenEvent};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{FadeTransition, StartBlackout, StreamingConfig, WorldStreamingPlugin, from_grid};
use tes3::esp::{Cell, CellData, CellFlags, Npc, Reference, TravelDestination};

use super::super::service_list_screen::OpenServiceList;
use super::super::{ActiveTalk, DialogueSheets, open_dialogue};
use super::*;

const KIND: &str = r#"[
  define(kind: "mw.travel.kind", id: "test.balloon", value: (
    name: "balloon", network: "test.travel.balloon", order: 5, classes: ["Aeronaut"],
    mode: Vehicle("test.vehicle.balloon"), price_rule: "mw.travel.price",
    time_rule: Some("mw.travel.time.classic"), modern_time_rule: None, speed_mps: Some(3.7),
  )),
]"#;

/// The pilot and the one destination: a named cell 3 km away.
fn records() -> (RecordDb, ActorKey) {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    sf_travel::register_kinds(&mut db).unwrap();
    sf_travel::register_gate_kinds(&mut db).unwrap();
    mw_rpg::travel::register_kinds(&mut db).unwrap();
    let src = db.add_source("Fixture.esm", &[]);
    for text in [mw_base::GAME.text("records/travel.ron"), KIND.to_owned()] {
        let done = apply_record_file(&mut db, src, &text, RecordFormat::Ron).unwrap();
        assert!(done.errors.is_empty(), "{:?}", done.errors);
    }
    let far = 25.0 * 8192.0 + 100.0;
    for (name, grid, refs) in [("Meadow", (0, 0), vec![("pilot", 1)]), ("Cloud Pier", (25, 0), vec![])] {
        let references = refs.into_iter().map(|(id, i)| {
            let r = Reference { refr_index: i, id: String::from(id), translation: [100.0, 100.0, 0.0], ..Reference::default() };
            ((src.0, i), r)
        });
        let cell = Cell { name: name.into(), data: CellData { flags: CellFlags::empty(), grid }, references: references.collect(), ..Cell::default() };
        db.define(src, id(&format!("cell:{name}")), cell).unwrap();
    }
    let pilot = Npc {
        id: "pilot".into(),
        name: "Pilot".into(),
        class: "Aeronaut".into(),
        travel_destinations: vec![TravelDestination { translation: [far, 100.0, 640.0], rotation: [0.0; 3], cell: String::new() }],
        ..Npc::default()
    };
    db.define(src, id("pilot"), pilot).unwrap();
    db.define(src, id(GOLD), tes3::esp::MiscItem::default()).unwrap();
    (db, ActorKey(mw_world::ids::placement_id("Fixture.esm", 1).0))
}

fn set(app: &mut App, def: &dyn AnyDef, value: Value) {
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let at = t.id(def.name()).unwrap_or_else(|| panic!("{} is registered by the game's plugin", def.name()));
    t.set_by(at, value, SetBy::Console).unwrap();
}

struct Trip {
    app: App,
    pilot: ActorKey,
    camera: Entity,
}

impl Trip {
    /// The player, with `gold`, in front of the pilot.
    fn new(gold: u32) -> Self {
        let (db, pilot) = records();
        let db = Arc::new(db);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), bevy::mesh::MeshPlugin, bevy::image::ImagePlugin::default(), bevy::image::TextureAtlasPlugin));
        app.add_plugins((bevy::window::WindowPlugin { primary_window: None, ..Default::default() }, bevy_input::InputPlugin));
        app.add_plugins((bevy::picking::DefaultPickingPlugins, bevy::text::TextPlugin, bevy::ui::UiPlugin));
        bevy::prelude::AssetApp::init_asset::<StandardMaterial>(&mut app);
        app.add_plugins(WorldStreamingPlugin { config: StreamingConfig::default() });
        app.insert_resource(GameClock::default()).init_resource::<sf_ai_bevy::AiTimeSkips>();
        super::super::add(&mut app, Some(db), None, None);
        app.add_plugins(sf_stats_bevy::SfStatsPlugin);
        app.finish();
        app.cleanup();
        {
            let mut fade = app.world_mut().resource_mut::<FadeTransition>();
            fade.max_hold_secs = 0.05;
        }
        set(&mut app, &sf_travel::FADE_OUT_S, Value::Float(0.05));
        set(&mut app, &sf_travel::FADE_IN_S, Value::Float(0.05));
        let camera = app.world_mut().spawn((DoorUser, bevy_transform::components::Transform::default(), CellCoord::default())).id();
        let mut rpg = app.world_mut().resource_mut::<Rpg>();
        assert!(rpg.add_actor(pilot, &id("pilot"), "Meadow"));
        let held = u32::try_from(rpg.state.pc.loadout.count(&id(GOLD))).unwrap();
        if gold > held {
            rpg.state.pc.loadout.add(id(GOLD), gold - held, Attrs::new()).unwrap();
        } else if held > gold {
            let now = rpg.game_time();
            rpg.pay(&ServiceCtx { player: PlayerId::HOST, provider: pilot, provider_base: id("pilot"), now, tick: 0 }, i64::from(held - gold));
        }
        app.update();
        Self { app, pilot, camera }
    }

    fn rpg(&self) -> &Rpg {
        self.app.world().resource::<Rpg>()
    }

    fn gold(&self) -> i64 {
        i64::try_from(self.rpg().state.pc.loadout.count(&id(GOLD))).unwrap()
    }

    fn clock(&self) -> u64 {
        self.app.world().resource::<GameClock>().now.0
    }

    fn flag(&self) -> bool {
        let rpg = self.rpg();
        let v = View { c: &rpg.content, s: &rpg.state, g: &rpg.script_locals, sheets: &mw_rpg::NoSheets };
        v.pc_traveling(&ConversationCtx { player: PlayerId::HOST, speaker: self.pilot, speaker_base: id("pilot"), choice: None })
    }

    fn at(&self) -> WorldPos {
        let e = self.app.world().entity(self.camera);
        from_grid(e.get::<CellCoord>().unwrap(), e.get::<bevy_transform::components::Transform>().unwrap())
    }

    /// Talks to the pilot and presses Travel; the list's screen and its one row.
    fn open(&mut self) -> (Entity, ServiceEntry) {
        let world = self.app.world_mut();
        #[allow(clippy::type_complexity)]
        let mut state = SystemState::<(Commands, ResMut<Rpg>, ResMut<ScreenStackRes>, Res<UiRegistryRes>, DialogueSheets)>::new(world);
        {
            let (mut commands, mut rpg, mut stack, registry, sheets) = state.get_mut(world).unwrap();
            assert!(open_dialogue(&mut commands, &mut rpg, &mut stack, &registry, self.pilot, &sheets, TalkCause::Activate));
        }
        state.apply(world);
        let screen = self.app.world().resource::<ActiveTalk>().screen;
        let request = DialogueRequest::Action { action: ActionId::new(MwService::Travel.id()), option: None };
        self.app.world_mut().write_message(DialogueRequestEvent { screen, request });
        self.app.update();
        self.app.update();
        let mut q = self.app.world_mut().query_filtered::<Entity, With<OpenServiceList>>();
        let list = q.single(self.app.world()).expect("Travel opens the list");
        let rows = self.rpg().service_list(PlayerId::HOST, self.pilot).unwrap().entries.clone();
        assert_eq!(rows.len(), 1, "{rows:?}");
        (list, rows[0].clone())
    }

    fn buy(&mut self, screen: Entity, row: &ServiceEntry) {
        let request = ServiceRequest::BuyEntry { provider: self.pilot, kind: MwService::Travel.kind(), entry: row.id.clone() };
        self.app.world_mut().write_message(ServiceScreenEvent { screen, intent: ServiceIntent::Request(request) });
    }

    fn step(&mut self) {
        self.app.update();
        std::thread::sleep(Duration::from_millis(2));
    }

    fn quoted_ms(&self) -> u64 {
        self.rpg().at_desk(PlayerId::HOST, self.pilot, &mw_rpg::NoSheets, 0, |d, c| d.quotes(self.pilot, c)[0].cost.game_ms).unwrap()
    }
}

#[test]
fn a_trip_bought_from_the_list_pays_moves_and_passes_its_exact_time_once() {
    let mut t = Trip::new(500);
    let classic = t.quoted_ms();
    set(&mut t.app, &mw_rpg::travel::ROUTE_TIME, Value::Bool(true));
    t.app.update();
    let ms = t.quoted_ms();
    assert!(ms != classic && !ms.is_multiple_of(1000), "the tunable changes the trip's time, to odd milliseconds: {classic} -> {ms}");

    let (list, row) = t.open();
    assert_eq!(row.state, EntryState::Available);
    assert!(row.price > 0 && matches!(row.detail, EntryDetail::Destination { .. }));
    assert_eq!(t.app.world().resource::<ServiceLabels>().texts.get(&row.label.0).map(String::as_str), Some("Cloud Pier"));
    let (gold, clock) = (t.gold(), t.clock());
    let to = {
        let (_, desk) = t.rpg().travel.desk.as_ref().unwrap();
        let quote = t.rpg().at_desk(PlayerId::HOST, t.pilot, &mw_rpg::NoSheets, 0, |d, c| d.quotes(t.pilot, c)[0].route).unwrap();
        desk.book.landing(quote).unwrap().at.pos
    };

    // Two clicks in a frame, and one more on every frame of the trip.
    t.buy(list, &row);
    t.buy(list, &row);
    t.step();
    assert_eq!((t.gold(), t.clock(), t.flag()), (gold, clock, false), "nothing is paid before the move starts");
    let (mut travelled, mut black) = (false, false);
    for _ in 0..1000 {
        t.buy(list, &row);
        t.step();
        let holding = t.app.world().resource::<FadeTransition>().is_holding();
        if t.flag() {
            travelled = true;
            assert_eq!(t.gold(), gold - row.price, "paid on departure, once");
            let stack = &t.app.world().resource::<ScreenStackRes>().0;
            assert!(!stack.is_open("dialogue") && !stack.is_open("service"), "the list and the dialogue are closed");
            if !black && !holding && t.app.world().resource::<FadeTransition>().alpha() < 1.0 {
                assert_eq!(t.clock(), clock, "time waits for full black");
            }
        }
        black |= holding;
        if travelled && t.app.world().resource::<ActiveTrips>().is_empty() {
            break;
        }
    }
    assert!(travelled && black, "the real fade ran");
    t.step();
    assert!(!t.flag(), "arrived");
    assert_eq!(t.gold(), gold - row.price);
    assert_eq!(t.clock(), clock + ms, "the whole span, to the millisecond");
    let skipped = t.app.world().resource::<sf_ai_bevy::AiTimeSkips>().pending();
    assert_eq!(skipped, Some((GameInstant(clock), GameInstant(clock + ms))), "the actors' schedules pass the same span");
    let here = t.at().delta_f32(to.offset(Vec3::Y * ARRIVAL_EYE_M));
    assert!(here.length() < 0.01, "at the landing, eye high: off by {here:?}");
    assert!(t.rpg().travel.running.is_none() && t.rpg().travel.asked.is_none(), "the desk is free for the next trip");
}

#[test]
fn a_trip_the_player_cannot_pay_takes_nothing_and_goes_nowhere() {
    let mut t = Trip::new(1);
    let (list, row) = t.open();
    assert!(row.price > 1 && row.state == EntryState::TooExpensive);
    let (clock, at) = (t.clock(), t.at());
    t.buy(list, &row);
    for _ in 0..8 {
        t.step();
    }
    assert!(t.app.world().resource::<ActiveTrips>().is_empty() && !t.flag());
    assert_eq!((t.gold(), t.clock()), (1, clock));
    assert_eq!(t.at(), at);
    assert!(t.app.world().resource::<ScreenStackRes>().0.is_open("service"), "the list stays");
}

#[test]
fn a_load_during_a_trip_ends_it_and_clears_the_flag() {
    let mut t = Trip::new(500);
    let (list, row) = t.open();
    t.buy(list, &row);
    for _ in 0..100 {
        t.step();
        if t.flag() {
            break;
        }
    }
    assert!(t.flag());
    let clock = t.clock();
    t.app.world_mut().resource_mut::<Messages<StartBlackout>>().write(StartBlackout);
    t.step();
    t.step();
    assert!(!t.flag() && t.rpg().travel.running.is_none() && t.app.world().resource::<ActiveTrips>().is_empty());
    assert!(t.clock() == clock && clock == 12 * MS_PER_HOUR);
}

#[test]
fn no_trip_is_sold_while_an_enemy_fights_the_player() {
    use sf_ai::{CombatMethod, CombatTarget, PerceptTarget};
    let mut t = Trip::new(500);
    let fight = |target| AiCombat { target: CombatTarget { target, since_tick: 0 }, method: CombatMethod::Engage, goal: WorldPos::default(), ring_m: 1.0, barked: false };
    // Two others at each other's throat are none of the player's business.
    t.app.world_mut().spawn(fight(PerceptTarget::Actor(ActorKey(7))));
    let (list, row) = t.open();
    assert_eq!(row.state, EntryState::Available);

    let enemy = t.app.world_mut().spawn(fight(PerceptTarget::Player(HOST_KEY))).id();
    t.step();
    let rows = |t: &Trip| t.rpg().service_list(PlayerId::HOST, t.pilot).unwrap().entries.clone();
    let hunted = rows(&t)[0].state.clone();
    assert!(format!("{hunted:?}").contains("travel-refused-hostiles"), "the open list says why: {hunted:?}");
    let gold = t.gold();
    t.buy(list, &row);
    for _ in 0..8 {
        t.step();
    }
    assert!(t.app.world().resource::<ActiveTrips>().is_empty() && !t.flag());
    assert_eq!(t.gold(), gold);

    // A fighter keeps its fight when it is left behind asleep, and when it dies (BG-465).
    t.app.world_mut().entity_mut(enemy).insert(Dormant);
    t.step();
    assert_eq!(rows(&t)[0].state, EntryState::Available, "left behind");
    t.app.world_mut().entity_mut(enemy).remove::<Dormant>();
    t.step();
    assert_eq!(rows(&t)[0].state, hunted);
    t.app.world_mut().entity_mut(enemy).insert(Dead);
    t.step();
    assert_eq!(rows(&t)[0].state, EntryState::Available, "the dead hunt nobody");
}

/// A body `x` metres from the player with a script's order to follow them.
fn follower(app: &mut App, key: u128, x: f32) {
    use mw_walkers_bevy::walkers::ActorSpace;
    use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, ModernPolicy};
    use sf_ai_bevy::{AiActor, AiDirectives};
    use sf_controller_bevy::{Mover, MoverParams};

    let at = WorldPos::ORIGIN.offset(Vec3::X * x);
    let placement = sf_character_bevy::CharacterPlacement(sf_world::PlacementId(key));
    let mover = Mover::new(at, 0.0, MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().spawn((AiActor(ActorKey(key)), placement, mover, ActorSpace(mw_world::ids::exterior())));
    let mut stack = DirectiveStack::new(ActorKey(key), GameTime::default());
    let follow = DirectiveKind::Follow(ActorKey::player(HOST_KEY));
    stack.push(DirectiveSpec::new(follow, DirectiveSource::Script), GameTime::default(), &ModernPolicy, &mut Vec::new());
    app.init_resource::<AiDirectives>();
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
}

#[test]
fn a_follower_near_the_player_doubles_the_fare_and_comes_along() {
    use mw_game_core::player::PlayerBody;
    use sf_controller_bevy::MoverParams;

    let (_, alone) = Trip::new(5000).open();
    let mut t = Trip::new(5000);
    t.app.insert_resource(sf_world_bevy::ActiveWorldspace(Some(mw_world::ids::exterior())));
    let body = sf_action_bevy::ActionBody::new(sf_controller::Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    t.app.world_mut().spawn((PlayerBody, body));
    follower(&mut t.app, 71, 3.0);
    follower(&mut t.app, 72, 40.0);
    let (list, _) = t.open();
    t.step();
    let row = t.rpg().service_list(PlayerId::HOST, t.pilot).unwrap().entries[0].clone();
    assert_eq!(row.price, 2 * alone.price, "one comes along, one is too far");
    let gold = t.gold();
    t.buy(list, &row);
    let mut party = None;
    for _ in 0..1000 {
        t.step();
        party = party.or(t.app.world().resource::<FadeTransition>().departing().map(|m| m.party));
        if party.is_some() && t.app.world().resource::<ActiveTrips>().is_empty() {
            break;
        }
    }
    assert_eq!(party, Some(true), "the move asks for the player's followers");
    assert_eq!(t.gold(), gold - row.price, "both seats are paid");
}
