//! What a closed window costs (`docs/briefs/lane-answers/D-closed-windows.md`), over the whole crate as the game adds it:
//! which systems ran, by Bevy's own last run of each, never time. And that a window still answers in the frame it did.

use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::{AssetPlugin, ImagePlugin, MinimalPlugins, PickingPlugin, TransformPlugin};
use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::{ScheduleLabel, Schedules, SystemKey};
use bevy_ecs::change_detection::Tick;
use bevy_time::{Fixed, Time, TimeUpdateStrategy};
use mw_rpg::{ATTR_SOUL, MwService, NoSheets};
use sf_rpg::service::{ServiceEvent, ServiceEventKind, ServiceShape};
use sf_rpg::{AttrValue, Attrs, PlayerId, StackId};
use sf_tunables_bevy::Tunables;
use sf_stats_bevy::StatCommand;
use sf_ui_bevy::{ReaderAction, ReaderEvent, ScreenStackRes, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{ComposeScreen, CraftScreen, DialogueRequestEvent, DialogueScreen, LevelUpScreen, LevelUpScreenEvent, ListRowChosen, ListScreen, RestChoice, RestScreen, RestScreenEvent, ServiceListScreen, ScreenSystems, TradeScreen};
use sf_world::PlacementId;
use tes3::esp::{Book, Creature, MiscItem, Npc, ServiceFlags};

use super::services::tests::{MERCHANT, barter};
use super::spellmaking::SpellmakingRequest;
use super::spellmaking_screen::SPELLMAKING;
use super::{ActiveTalk, Rpg, ServiceEventMessage, id};
use crate::alchemy::{AlchemyOpen, AlchemyRequest, AlchemySession, STATION};
use crate::alchemy_screen::ALCHEMY;
use crate::level_up::{LEVEL_UP, LevelUpOffered, OfferTrigger};
use crate::reading::{OpenText, READING, ReadFrom, ReadOpen};
use crate::recharge::{RECHARGE, RechargeOpen};
use crate::rest::{REST, RestEnded, RestOpen};
use crate::self_repair::{RepairOpen, RepairRequest, RepairSession};
use crate::self_repair_screen::SELF_REPAIR;
use crate::use_outcome::UseScreenAsked;
use crate::window_work::WindowWork;

const GEM: &str = "test_gem";
const SPIRIT: &str = "test_spirit";
const BOOK: &str = "test_book";

/// What is there without this crate: Bevy's UI and input, headless.
fn bare() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
        .add_plugins((bevy::text::TextPlugin, bevy::ui::UiPlugin, bevy::input::InputPlugin, PickingPlugin, bevy::picking::InteractionPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    app
}

/// [`bare`] with what the crate brings of others: the framework's screens, stats and tunables.
fn without_the_crate() -> App {
    let mut app = bare();
    app.add_plugins(bevy_enhanced_input::EnhancedInputPlugin)
        .add_plugins((sf_ui_bevy::SfUiPlugin, sf_ui_bevy::UiTextPlugin, sf_ui_screens::SfScreensPlugin, sf_tunables_bevy::TunablesPlugin))
        .add_plugins(sf_stats_bevy::SfStatsPlugin)
        .insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()));
    app.finish();
    app.cleanup();
    (0..60).for_each(|_| app.update());
    app
}

/// The whole crate over a merchant, a filled gem in the bag, at rest.
fn game() -> App {
    let mut shared = crate::effects::test_records::spell_db(&[]);
    let db = Arc::get_mut(&mut shared).expect("not shared yet");
    let src = db.add_source("windows", &[]);
    let mut merchant = Npc { id: "arrille".into(), ..Npc::default() };
    merchant.ai_data.services = ServiceFlags::BARTERS_MISC_ITEMS;
    db.define(src, id("arrille"), merchant).unwrap();
    let mut spirit = Creature { id: SPIRIT.into(), ..Creature::default() };
    spirit.data.soul = 20;
    db.define(src, id(SPIRIT), spirit).unwrap();
    db.define(src, id(GEM), MiscItem { id: GEM.into(), ..MiscItem::default() }).unwrap();
    db.define(src, id(BOOK), Book { id: BOOK.into(), text: "Once.".into(), ..Book::default() }).unwrap();
    let db = Some(shared);
    let mut app = bare();
    super::add(&mut app, db.clone(), None, None);
    crate::stats::add(&mut app, db.clone());
    crate::inventory::add(&mut app, db);
    crate::inventory_ui::add(&mut app, false);
    app.finish();
    app.cleanup();
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    for switch in ["magic.souls.enabled", "alchemy.enabled"] {
        let id = tunables.id(switch).expect("registered");
        tunables.set_text(id, "true").expect("a switch value");
    }
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    assert!(rpg.add_actor(MERCHANT, &id("arrille"), "Balmora"));
    let mut soul = Attrs::new();
    soul.set(id(ATTR_SOUL), AttrValue::Id(id(SPIRIT)));
    rpg.state.pc.loadout.add(id(GEM), 1, soul).unwrap();
    (0..60).for_each(|_| app.update());
    app
}

fn runs(app: &App, of: impl ScheduleLabel) -> Vec<(SystemKey, Tick)> {
    let schedule = app.world().resource::<Schedules>().get(of).expect("the schedule");
    schedule.systems().expect("it ran").map(|(key, s)| (key, s.get_last_run())).collect()
}

/// The systems of `Update` that run in the next frame.
fn ran(app: &mut App) -> Vec<SystemKey> {
    ran_in(app, Update, 1)
}

/// The systems of `of` that run in the next `frames` frames.
fn ran_in(app: &mut App, of: impl ScheduleLabel + Clone, frames: u32) -> Vec<SystemKey> {
    let before = runs(app, of.clone());
    (0..frames).for_each(|_| app.update());
    runs(app, of).into_iter().zip(before).filter(|(now, before)| now != before).map(|((key, _), _)| key).collect()
}

/// The systems of each window that sleeps while it is closed.
fn members(app: &App) -> Vec<(WindowWork, Vec<SystemKey>)> {
    let schedule = app.world().resource::<Schedules>().get(Update).expect("the schedule");
    let windows = [
        (WindowWork::Recharge, 5),
        (WindowWork::Alchemy, 6),
        (WindowWork::SelfRepair, 5),
        (WindowWork::Trade, 4),
        (WindowWork::ServiceList, 2),
        (WindowWork::SpellRequests, 3),
        (WindowWork::Spellmaking, 3),
        (WindowWork::LevelUp, 2),
        (WindowWork::RestAsk, 3),
        (WindowWork::Rest, 2),
        (WindowWork::ReadAsk, 2),
        (WindowWork::Reading, 1),
    ];
    let members = windows.map(|(window, count)| {
        let systems: Vec<_> = schedule.graph().systems_in_set(window.intern()).expect("registered").iter().copied().collect();
        assert_eq!(systems.len(), count, "{window:?}: every system of the window is behind its condition");
        (window, systems)
    });
    members.into()
}

fn is_open(app: &App, screen: &str) -> bool {
    app.world().resource::<ScreenStackRes>().0.is_open(screen)
}

fn gem(app: &App) -> StackId {
    let stacks = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks();
    stacks.iter().find(|s| s.item.as_str() == GEM).expect("in the bag").id
}

/// The screen of that kind, there or not.
fn screen<C: Component + Clone>(app: &mut App) -> Option<C> {
    app.world_mut().query::<&C>().iter(app.world()).next().cloned()
}

fn there<C: Component>(app: &mut App) -> bool {
    app.world_mut().query::<&C>().iter(app.world()).next().is_some()
}

/// Writes `message` and lets one frame pass.
fn send(app: &mut App, message: impl Message) {
    app.world_mut().write_message(message);
    app.update();
}

/// Writes `message` where the pause menu and the bag do, after the screens' input, in the one frame this runs.
fn send_late<M: Message + Clone>(app: &mut App, message: M) {
    let write = move |mut out: MessageWriter<M>, mut done: Local<bool>| {
        if !std::mem::replace(&mut *done, true) {
            out.write(message.clone());
        }
    };
    app.add_systems(Update, write.after(ScreenSystems::Input));
    app.update();
}

#[test]
fn an_idle_frame_leaves_the_closed_windows_alone() {
    let mut app = game();
    let asleep = members(&app);
    for _ in 0..100 {
        let ran = ran(&mut app);
        for (window, systems) in &asleep {
            assert!(!systems.iter().any(|key| ran.contains(key)), "{window:?} ran though nobody asked for it");
        }
    }
    let mut empty = without_the_crate();
    println!("systems of Update in an idle frame: {} ran of {}, without the crate {} of {}; of closed windows {}",
        ran(&mut app).len(), runs(&app, Update).len(), ran(&mut empty).len(), runs(&empty, Update).len(), asleep.iter().map(|(_, s)| s.len()).sum::<usize>());
}

/// The books' lesson is of the fixed step: it runs while an opened text is told of, and not before or long after.
#[test]
fn nothing_teaches_while_no_text_was_opened() {
    let mut app = game();
    let schedule = app.world().resource::<Schedules>().get(FixedUpdate).expect("the schedule");
    let teach: Vec<_> = schedule.graph().systems_in_set(WindowWork::Teaching.intern()).expect("registered").iter().copied().collect();
    assert_eq!(teach.len(), 1);
    let ran = ran_in(&mut app, FixedUpdate, 100);
    println!("systems of FixedUpdate in 100 idle frames: {} ran of {}", ran.len(), runs(&app, FixedUpdate).len());
    assert!(!ran.contains(&teach[0]), "nobody read anything");
    send(&mut app, ReadOpen { item: id(BOOK), from: ReadFrom::Bag });
    assert!(ran_in(&mut app, FixedUpdate, 5).contains(&teach[0]), "a text was opened");
    (0..5).for_each(|_| app.update());
    assert!(!ran_in(&mut app, FixedUpdate, 100).contains(&teach[0]), "told of long ago");
}

#[test]
fn alchemy_opens_filled_and_closes_in_the_frame_it_is_asked() {
    let mut app = game();
    // A `Close` nobody waited for is gone before the next session.
    send(&mut app, AlchemyRequest::Close);
    send(&mut app, AlchemyOpen { player: PlayerId::HOST });
    assert!(is_open(&app, ALCHEMY) && app.world().resource::<AlchemySession>().open.is_some());
    assert!(!screen::<CraftScreen>(&mut app).expect("spawned").model.heading.is_empty(), "filled in the same frame");
    send(&mut app, AlchemyRequest::Name("Brew".into()));
    assert_eq!(app.world().resource::<AlchemySession>().open.as_ref().unwrap().name, "Brew");
    send(&mut app, AlchemyRequest::Close);
    assert!(!is_open(&app, ALCHEMY) && app.world().resource::<AlchemySession>().open.is_none());
    // Left by the stack alone: the session ends with it.
    send(&mut app, AlchemyOpen { player: PlayerId::HOST });
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(ALCHEMY);
    app.update();
    assert!(app.world().resource::<AlchemySession>().open.is_none());
    // From a workbench of the world.
    send(&mut app, UseScreenAsked { player: PlayerId::HOST, screen: STATION.into(), target: PlacementId(1) });
    assert!(is_open(&app, ALCHEMY));
    send(&mut app, AlchemyRequest::Close);
    assert!(!is_open(&app, ALCHEMY));
}

#[test]
fn self_repair_opens_filled_and_closes_in_the_frame_it_is_asked() {
    let mut app = game();
    let tool = gem(&app);
    send(&mut app, RepairRequest::Close);
    send(&mut app, RepairOpen { player: PlayerId::HOST, tool });
    assert!(is_open(&app, SELF_REPAIR) && app.world().resource::<RepairSession>().open.is_some());
    assert!(!screen::<ListScreen>(&mut app).expect("spawned").model.title.is_empty(), "filled in the same frame");
    send(&mut app, RepairRequest::Close);
    assert!(!is_open(&app, SELF_REPAIR) && app.world().resource::<RepairSession>().open.is_none());
    send(&mut app, RepairOpen { player: PlayerId::HOST, tool });
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(SELF_REPAIR);
    app.update();
    assert!(app.world().resource::<RepairSession>().open.is_none());
}

#[test]
fn recharge_opens_filled_and_closes_with_its_gem() {
    let mut app = game();
    let gem = gem(&app);
    // A row chosen while nothing is open means nothing to the next list.
    send(&mut app, ListRowChosen { screen: RECHARGE.into(), key: gem.0.to_string() });
    send(&mut app, RechargeOpen { player: PlayerId::HOST, gem });
    assert!(is_open(&app, RECHARGE));
    assert!(!screen::<ListScreen>(&mut app).expect("spawned").model.title.is_empty(), "filled in the same frame");
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.remove(&id(GEM), 1).unwrap();
    app.update();
    assert!(!is_open(&app, RECHARGE), "without a gem it closes");
}

/// The player talks to the merchant.
fn talk(app: &mut App) {
    let (talk, view) = app.world_mut().resource_mut::<Rpg>().open(MERCHANT, &NoSheets).unwrap();
    let screen = app.world_mut().spawn((UiScreenRoot("dialogue".into()), DialogueScreen::new(view))).id();
    app.insert_resource(ActiveTalk { talk, screen, cause: sf_rpg::talk::TalkCause::Activate });
    app.world_mut().resource_scope(|world, registry: Mut<UiRegistryRes>| {
        world.resource_mut::<ScreenStackRes>().0.push(&registry.0, "dialogue").unwrap();
    });
    app.update();
    assert!(is_open(app, "dialogue"));
}

#[test]
fn trade_opens_and_closes_in_the_frame_it_is_asked() {
    let mut app = game();
    talk(&mut app);
    let screen_of = app.world().resource::<ActiveTalk>().screen;
    send(&mut app, DialogueRequestEvent { screen: screen_of, request: barter() });
    assert!(is_open(&app, "trade"), "in the frame of the button");
    assert!(there::<TradeScreen>(&mut app));
    // The dialogue goes: the trade screen with it, in the same frame.
    app.world_mut().resource_mut::<ScreenStackRes>().0.close("dialogue");
    app.update();
    assert!(!is_open(&app, "trade"));
    app.update();
    assert!(!there::<TradeScreen>(&mut app));
}

#[test]
fn a_service_list_opens_and_closes_in_the_frame_it_is_asked() {
    let mut app = game();
    talk(&mut app);
    let kind = ServiceEventKind::ServiceOpened { kind: MwService::Training.kind(), shape: ServiceShape::List, session: None };
    send(&mut app, ServiceEventMessage(ServiceEvent { tick: 0, player: PlayerId::HOST, provider: MERCHANT, kind }));
    assert!(is_open(&app, "service") && there::<ServiceListScreen>(&mut app));
    app.world_mut().resource_mut::<ScreenStackRes>().0.close("dialogue");
    app.update();
    assert!(!is_open(&app, "service"));
    app.update();
    assert!(!there::<ServiceListScreen>(&mut app));
}

#[test]
fn spellmaking_opens_filled_and_closes_in_the_frame_it_is_asked() {
    let mut app = game();
    talk(&mut app);
    let kind = ServiceEventKind::ServiceOpened { kind: MwService::Spellmaking.kind(), shape: MwService::Spellmaking.shape(), session: None };
    let opened = ServiceEventMessage(ServiceEvent { tick: 0, player: PlayerId::HOST, provider: MERCHANT, kind });
    let making = |app: &App| app.world().resource::<Rpg>().making().is_some();
    send(&mut app, SpellmakingRequest::Close);
    send(&mut app, opened.clone());
    assert!(is_open(&app, SPELLMAKING) && making(&app));
    assert!(!screen::<ComposeScreen>(&mut app).expect("spawned").model.heading.is_empty(), "filled in the same frame");
    send(&mut app, SpellmakingRequest::Close);
    assert!(!is_open(&app, SPELLMAKING) && !making(&app));
    // Session and screen gone together, in the frame after they came: the next session is not taken for the old one.
    send(&mut app, opened.clone());
    app.world_mut().resource_mut::<Rpg>().making = None;
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(SPELLMAKING);
    (0..3).for_each(|_| app.update());
    send(&mut app, opened);
    assert!(is_open(&app, SPELLMAKING) && making(&app));
    app.update();
    assert!(is_open(&app, SPELLMAKING) && making(&app), "it stays");
    // Left by the stack alone: the session ends with it.
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(SPELLMAKING);
    app.update();
    assert!(!making(&app));
}

#[test]
fn level_up_opens_and_closes_in_the_frame_it_is_asked() {
    let mut app = game();
    let offered = LevelUpOffered(OfferTrigger::Menu);
    // Confirmed on a screen that is gone: nothing for the next one.
    let nobody = app.world_mut().spawn_empty().id();
    send(&mut app, LevelUpScreenEvent { screen: nobody, picks: Vec::new() });
    send(&mut app, offered);
    assert!(is_open(&app, LEVEL_UP));
    assert!(!screen::<LevelUpScreen>(&mut app).expect("spawned").model.note.is_empty(), "filled in the same frame");
    let commands = |app: &App| app.world().resource::<Messages<StatCommand>>().iter_current_update_messages().count();
    let screen = app.world_mut().query_filtered::<Entity, With<LevelUpScreen>>().single(app.world()).unwrap();
    let before = commands(&app);
    send(&mut app, LevelUpScreenEvent { screen, picks: vec![0] });
    assert!(!is_open(&app, LEVEL_UP));
    assert_eq!(commands(&app), before + 1, "the pick is applied");
}

#[test]
fn rest_opens_answers_and_closes_in_the_frame_it_is_asked() {
    let mut app = game();
    let nobody = app.world_mut().spawn_empty().id();
    send(&mut app, RestScreenEvent { screen: nobody, choice: RestChoice::Cancel, hours: 1 });
    send(&mut app, RestOpen { bed: true });
    assert!(is_open(&app, REST));
    assert!(!screen::<RestScreen>(&mut app).expect("spawned").model.hours_line.is_empty(), "filled in the same frame");
    let screen = app.world_mut().query_filtered::<Entity, With<RestScreen>>().single(app.world()).unwrap();
    let ended = |app: &App| app.world().resource::<Messages<RestEnded>>().iter_current_update_messages().count();
    send(&mut app, RestScreenEvent { screen, choice: RestChoice::Wait, hours: 2 });
    assert!(!is_open(&app, REST));
    assert_eq!(ended(&app), 1, "no fade: the hours pass at once");
    // A script's `ShowRestMenu`, and a workbench's kind of use.
    app.world_mut().resource_mut::<Rpg>().script_uses.rest = Some(false);
    app.update();
    assert!(is_open(&app, REST) && app.world().resource::<Rpg>().script_uses.rest.is_none());
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(REST);
    app.update();
    send(&mut app, UseScreenAsked { player: PlayerId::HOST, screen: REST.into(), target: PlacementId(1) });
    assert!(is_open(&app, REST));
}

#[test]
fn a_book_opens_and_closes_in_the_frame_it_is_asked() {
    let mut app = game();
    let reader = app.world_mut().spawn_empty().id();
    send(&mut app, ReaderEvent { reader, action: ReaderAction::Close });
    send(&mut app, ReadOpen { item: id(BOOK), from: ReadFrom::Bag });
    assert!(is_open(&app, READING) && there::<OpenText>(&mut app));
    send(&mut app, ReaderEvent { reader, action: ReaderAction::Close });
    assert!(!is_open(&app, READING));
}

/// The pause menu's Rest and the bag's Use answer their screens: what they ask for opens in the frame after, once.
#[test]
fn a_rest_or_a_book_asked_after_the_input_opens_in_the_next_frame() {
    let mut app = game();
    send_late(&mut app, RestOpen { bed: false });
    assert!(!is_open(&app, REST));
    app.update();
    assert!(is_open(&app, REST));
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(REST);
    (0..3).for_each(|_| app.update());
    assert!(!is_open(&app, REST), "asked once");
    send_late(&mut app, ReadOpen { item: id(BOOK), from: ReadFrom::Bag });
    assert!(!is_open(&app, READING));
    app.update();
    assert!(is_open(&app, READING));
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(READING);
    (0..3).for_each(|_| app.update());
    assert!(!is_open(&app, READING), "asked once");
}

/// Frames in which `Rpg` counted as changed.
#[derive(Resource, Default)]
struct Marks(u32);

/// Scripts sleep only while nobody marks `Rpg` (`mw.script.rest`): neither a quiet world nor an open talk does in any frame.
#[test]
fn a_quiet_world_and_an_open_talk_leave_the_rpg_state_unchanged() {
    let mut app = game();
    app.init_resource::<Marks>()
        .add_systems(bevy_app::Last, |rpg: Res<Rpg>, mut marks: ResMut<Marks>| marks.0 += u32::from(rpg.is_changed()));
    let marks = |app: &mut App| {
        (0..10).for_each(|_| app.update());
        app.world_mut().resource_mut::<Marks>().0 = 0;
        (0..100).for_each(|_| app.update());
        app.world().resource::<Marks>().0
    };
    assert_eq!(marks(&mut app), 0, "a quiet world");
    talk(&mut app);
    assert_eq!(marks(&mut app), 0, "an open talk");
    app.world_mut().resource_mut::<ScreenStackRes>().0.close("dialogue");
    assert_eq!(marks(&mut app), 0, "the talk is over");
}

/// What listens to blows, spells and flights, and what draws a talk's events, starts only when there is something
/// (`sf_tunables_bevy::rest`), and all of it again with the switch off.
#[test]
fn the_listeners_of_a_quiet_game_rest() {
    let mut app = game();
    let resting = [ran_in(&mut app, FixedUpdate, 1).len(), ran_in(&mut app, Update, 1).len()];
    app.insert_resource(sf_tunables_bevy::rest::IdleRest(false));
    let awake = [ran_in(&mut app, FixedUpdate, 1).len(), ran_in(&mut app, Update, 1).len()];
    println!("systems that ran in an idle frame, FixedUpdate and Update: {resting:?} resting, {awake:?} with the switch off");
    let fewer = [awake[0] - resting[0], awake[1] - resting[1]];
    assert_eq!(fewer, [7, 5], "in the fixed step and in the frame");
}
