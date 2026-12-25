//! "Leave, come back" (save.md "Tests"): play changes every saved part, leaving writes the exit save, and a fresh run's
//! Continue brings every part back. The parts are the registered sections, so one added later without data here fails.
//!
//! Headless, on the main menu's test app, over made-up content. Three saves are compared: one of an untouched game, the
//! exit save, and one written by the run that came back. The content streams nothing here, so the two steps that need a
//! streamed world are stood in for or left out: the door fade ([`travel`]), and the bodies of actors (their blobs are in
//! the overlay; `mw_saves_bevy` tests).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use mw_game_core::doors::{ARRIVAL_EYE_M, DoorUser};
use mw_game_core::player::{HOST_KEY, PlayerBody};
use mw_rpg::NoSheets;
use mw_rpg_bevy::chargen::PlayerIdentity;
use mw_rpg_bevy::created::{CreatedRecords, get_or_create};
use mw_rpg_bevy::dialogue::{GlobalScripts, RegionCell, Rpg, restore_greetings};
use mw_rpg_bevy::effects::test_records;
use mw_walkers_bevy::follow_ends::FollowEnds;
use mw_walkers_bevy::script_ai::{AiPackageKind, AiRun, AiRuns};
use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, ModernPolicy};
use sf_ai_bevy::AiDirectives;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::{NextState, State};
use sf_camera::ViewChoice;
use sf_camera_bevy::PlayerCamera;
use sf_controller::{Locomotion, MoverParams};
use sf_coords::{WorldPos, WorldTransform};
use sf_crime::{LockState, ObjectLawSave, OwnerKey, Taken};
use sf_effects_bevy::EffectCommand;
use sf_effects_bevy::sf_effects::{ArgRef, EffectEntry, EffectKey, EffectOp, InstanceFlags, Range, RollSeed, SourceClass, SourceRef};
use sf_map::{CompassRule, DiscoverRule, LocKey, MapBook, MapLayer, MapLayerId, MapParams, MapPlace, PlaceKind, Rect2};
use sf_records::RecordId;
use sf_rpg::service::Purse;
use sf_rpg::{ActorKey, PlayerId};
use sf_save_bevy::sf_save::{SaveFile, SaveReason, SectionKey, decode};
use sf_save_bevy::{LeaveRequest, LeaveTo, SaveAppExt, SaveRequest, SaveSection, SaveSections, SaveSession, sections};
use sf_sky_bevy::{GameClock, GameInstant};
use sf_stats_bevy::sf_stats::{Cause, CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatRules, StatTableRes, Stats};
use sf_weather_bevy::sf_surface::CellSurface;
use sf_weather_bevy::{WeatherRecords, WorldSurface, WorldWeather};
use sf_world::{Location, Placement, PlacementId, WorldspaceId};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{ActiveWorldspace, StartTravel, TravelArrived, WorldOverlay, from_grid, to_grid};

use crate::main_menu::CONTINUE;
use crate::main_menu::tests::{choose, release_with};
use crate::pause_menu::tests::frames;

const MILLER: ActorKey = ActorKey(0xF00 << 64 | 1);
const CHEST: u32 = 1;

/// [`content_game`] with the stand-ins of this file: no time passes, no fade, and a player who is there from the start.
fn game(root: &Path, extra: impl FnOnce(&mut App)) -> App {
    let mut app = content_game(root, |app| {
        // Nothing moves but what the test does: the saves compare states, not how long a frame took.
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO)).add_systems(Update, travel.before(mw_player_bevy::arrive));
        extra(app);
    });
    let body = app.world_mut().spawn(hero()).id();
    app.world_mut().spawn((DoorUser, PlayerCamera::new(body), CellCoord::default(), Transform::default()));
    app.world_mut().run_schedule(FixedUpdate);
    app
}

/// The player's body.
pub(crate) fn hero() -> impl Bundle {
    (
        PlayerBody,
        ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default()),
        ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN),
    )
}

/// The game a release start runs, over made-up content; `extra` registers more of it.
pub(crate) fn content_game(root: &Path, extra: impl FnOnce(&mut App)) -> App {
    release_with(root, |app| {
        let db = Arc::new(content());
        let mut rpg = Rpg::new(db.clone()).expect("the made-up content");
        app.insert_resource(GlobalScripts::new_game(&mut rpg))
            .insert_resource(rpg)
            .insert_resource(CreatedRecords::new(db.clone()))
            .init_resource::<WorldWeather>()
            .init_resource::<WorldSurface>()
            .init_resource::<sf_wildlife_bevy::WildlifeLosses>()
            .insert_resource(WeatherRecords(Arc::default()))
            .init_resource::<AiDirectives>()
            .init_resource::<AiRuns>()
            .init_resource::<FollowEnds>()
            .init_resource::<sf_wildlife_bevy::WildlifeLosses>()
            .insert_resource(sf_crime_bevy::CrimeView { players: vec![thief()], ..default() })
            .add_plugins(sf_map_bevy::MapPlugin)
            .insert_resource(sf_map_bevy::MapBookRes(map_book()))
            .init_resource::<mw_player_bevy::RestoreBody>()
            .init_resource::<mw_player_bevy::ArrivalSpot>()
            .add_message::<StartTravel>()
            .add_systems(Update, mw_player_bevy::arrive);
        mw_rpg_bevy::stats::add(app, Some(db));
        sf_menu_bevy::leave::add(app, true);
        extra(app);
    })
}

/// The door fade's part of a load without a fade: the camera at the place asked for, and the arrival said.
fn travel(
    mut asked: MessageReader<StartTravel>,
    mut cams: Query<(&mut CellCoord, &mut Transform)>,
    mut active: ResMut<ActiveWorldspace>,
    mut arrived: MessageWriter<TravelArrived>,
) {
    for t in asked.read() {
        let (mut cell, mut transform) = cams.get_mut(t.traveler).expect("the camera");
        let (c, at) = to_grid(t.to.pos);
        (*cell, *transform) = (c, at.with_rotation(t.rotation));
        active.0 = Some(t.to.worldspace.clone());
        arrived.write(TravelArrived { traveler: t.traveler, to: t.to.clone(), rotation: t.rotation, reload: t.reload });
    }
}

/// A start script that writes the journal and has a call that does not run yet, and a chest whose script counts its runs.
fn content() -> sf_records::RecordDb {
    use tes3::esp::{Cell, Container, Dialogue, DialogueInfo, DialogueType2, Reference, Script, StartScript};
    let mut db = Arc::into_inner(test_records::db(&[])).expect("the only handle");
    let src = db.add_source("test", &[]);
    let script = |id: &str, body: &str| Script { id: id.into(), text: format!("Begin {id}\n{body}\nEnd\n"), ..default() };
    let start = script("mill_start", "short done\nif ( done == 0 )\nJournal \"mill_wheel\" 10\nset done to 1\nendif\nif ( GetWeaponDrawn == 1 )\nendif");
    db.define(src, RecordId::new("mill_start"), start).unwrap();
    db.define(src, RecordId::new("mill_chest_script"), script("mill_chest_script", "short n\nset n to n + 1")).unwrap();
    db.define(src, RecordId::new("0"), StartScript { id: "0".into(), script: "mill_start".into(), ..default() }).unwrap();
    let quest = Dialogue { id: "mill_wheel".into(), dialogue_type: DialogueType2::Journal, ..default() };
    let mut stage = DialogueInfo { id: "mill_wheel10".into(), text: "The wheel stands still.".into(), ..default() };
    stage.data.disposition = 10;
    db.define(src, mw_records::keys::info(&quest, &stage), stage).unwrap();
    db.define(src, RecordId::new("mill_wheel"), quest).unwrap();
    db.define(src, RecordId::new("mill_chest"), Container { id: "mill_chest".into(), script: "mill_chest_script".into(), ..default() }).unwrap();
    let mut cell = Cell::default();
    cell.references.insert((0, CHEST), Reference { mast_index: 0, refr_index: CHEST, id: "mill_chest".into(), ..default() });
    db.define(src, mw_records::keys::exterior((0, 0)), cell).unwrap();
    db
}

fn thief() -> sf_crime_bevy::CrimePlayer {
    let place = sf_crime::PlaceView { worldspace: Some(valley()), pos: WorldPos::ORIGIN };
    sf_crime_bevy::CrimePlayer { id: PlayerId::HOST, key: HOST_KEY, handle: sf_script_bevy::PLAYER, place, exterior: WorldPos::ORIGIN }
}

pub(crate) fn valley() -> WorldspaceId {
    WorldspaceId::new("mill valley")
}

fn valley_map() -> MapLayerId {
    MapLayerId::new("mill.valley")
}

const MILL: Vec2 = Vec2::splat(500.0);

fn map_book() -> MapBook {
    let id = RecordId::new;
    let layer = MapLayer { id: valley_map(), bounds_m: Rect2::new(Vec2::ZERO, Vec2::splat(1024.0)), reveal_cell_m: None, m_per_px: 4.0, style: id("ink") };
    let kind = PlaceKind {
        icon: String::new(),
        label_class: String::new(),
        label_priority: 1,
        zoom_min: None,
        zoom_max: None,
        compass: CompassRule::Never,
        reveals_footprint: false,
    };
    let place = MapPlace {
        id: id("mill"),
        layer: valley_map(),
        name: LocKey("mill".into()),
        match_name: "mill".into(),
        kind: id("spot"),
        pos: MILL,
        footprint: None,
        region: None,
        discover: DiscoverRule::Near { radius_m: Some(50.0) },
    };
    let (book, issues) = MapBook::build([(valley_map().0, layer)], [(id("spot"), kind)], [(id("mill"), place)], [], [], &MapParams::default());
    assert_eq!(issues, []);
    book
}

/// What a player did, in every saved part.
#[allow(clippy::too_many_lines)] // one evening's play, part by part
pub(crate) fn play(app: &mut App) {
    let id = RecordId::new;
    let feet = WorldPos::new(IVec3::new(2, 0, -1), Vec3::new(10.0, 4.0, 3.0));
    let w = app.world_mut();

    // `sf/records`: a drink nobody's content holds.
    let drink = tes3::esp::Alchemy { name: "Miller's Rest".into(), ..default() };
    get_or_create(w, "ALCH", "potion", &drink).expect("the content takes a drink made in play");

    // `mw/scripts`, `sf/rpg`: the start script wrote the journal, the chest counted; a topic learnt.
    w.resource_scope(|w, mut scripts: Mut<GlobalScripts>| {
        let mut rpg = w.resource_mut::<Rpg>();
        scripts.set_region_centre(Some(RegionCell::Exterior(0, 0)));
        for _ in 0..3 {
            scripts.tick(&mut rpg, &NoSheets);
        }
        assert_eq!(rpg.state.world.journal.for_quest(&id("mill_wheel")).count(), 1);
        assert_eq!(scripts.locals().iter().count(), 1, "the chest's script runs");
        rpg.state.world.topics.learn(id("grain prices"));
        // `mw/rpg`, `mw/deaths`, `mw/put_in`, `mw/talked`, `sf/services`.
        let state = &mut rpg.state;
        state.npcs.modify(MILLER, 15);
        state.inventories.entry(MILLER).or_default().loadout.add(id(test_records::SHIRT_ITEM), 2, default()).unwrap();
        state.locals.insert((MILLER, id("greeted")), 1.0);
        state.globals.insert(id("harvest"), 3.0);
        state.pc.loadout.add(id(test_records::MISC_ITEM), 7, default()).unwrap();
        state.deaths.counts.insert(id("mill rat"), 3);
        state.deaths.unseen.insert(ActorKey(0xF00 << 64 | 2));
        state.talked.0.insert(MILLER);
        state.put_in.note(MILLER, id(test_records::MISC_ITEM));
        assert!(rpg.track(sf_rpg::tracked::TrackCommand::Untrack), "`sf/quests`");
        rpg.services.purses.insert(MILLER, Purse { gold: 137, last_restock: sf_rpg::GameTime { day: 2, minute: 615 } });
    });

    // `mw/greetings`: a script sent the miller to talk to the player.
    restore_greetings(w, vec![MILLER]);

    // `mw/questions`: the miller's talk asked something, the answer to an earlier question is still to be read, and the start
    // script did not hear the answer to its own.
    let ask = |text: &str| mw_rpg::Question { text: text.into(), buttons: vec!["Yes".into(), "No".into()] };
    let kept = vec![(mw_rpg::Asker::Global("mill_start".into()), ask("Start the mill?"))];
    let mut scripts = w.resource_mut::<GlobalScripts>();
    scripts.restore_questions(vec![(None, ask("Pay the miller?"))], vec![(None, ask("Stay the night?"), 1)], kept.clone());
    assert_eq!(scripts.kept_questions(), kept);

    // `sf/overlay`: one thing taken, one moved, one with a state of its own.
    {
        let overlay = w.resource::<WorldOverlay>();
        let mut overlay = overlay.0.write().unwrap();
        overlay.remove(PlacementId(0xF00 << 64 | 9));
        let crate_ = Placement {
            id: PlacementId(0xF00 << 64 | 0xA),
            base: sf_world::RecordRef { kind: "MISC".into(), id: id("mill_crate") },
            model: None,
            transform: WorldTransform::from_pos(WorldPos::ORIGIN),
            class: sf_world::PlacementClass::Dynamic,
            flags: default(),
        };
        overlay.move_to(&crate_, &Location::new(valley(), feet), Quat::from_rotation_y(0.5));
        overlay.set_state(PlacementId(0xF00 << 64 | 0xB), mw_rpg_bevy::stats::STATS_BLOB, vec![1, 2, 3]);
    }

    // `sf/clock`, `sf/weather`.
    w.resource_mut::<GameClock>().now = GameInstant(3 * 86_400_000 + 64_800_000);
    w.resource_mut::<SaveSession>().sim_tick = 4321;

    // `sf/wildlife`: one of a herd was killed an hour ago.
    w.resource_mut::<sf_wildlife_bevy::WildlifeLosses>().0.lose(valley().as_str(), 7, 3 * 86_400_000 + 61_200_000);

    let mut weather = w.resource_mut::<WorldWeather>();
    weather.0.seed = 0xBEEF;
    assert!(mw_weather::script::change_weather(&mut weather.0, "Mill Valley", 4, 30.5));
    let mut surface = w.resource_mut::<WorldSurface>();
    surface.state.t_h = 30.5;
    surface.state.cells.entry(valley().as_str().into()).or_default().insert(IVec2::new(1, 2), CellSurface { snow: 0.5, ash: 0.25 });

    // `sf/map`: the mill found, the land about it uncovered.
    w.resource_mut::<sf_map_bevy::MapMarks>().here = Some(sf_map_bevy::MapSpot { layer: valley_map(), at: MILL });
    w.resource_mut::<sf_map_bevy::MapExplorers>().set(PlayerId::HOST, valley_map(), MILL);

    // `sf/ai`, `mw/ai_runs`, `mw/follow_ends`.
    let now = sf_ai::GameTime { day: 3, minute: 600 };
    let mut stack = DirectiveStack::new(MILLER, now);
    let walk = DirectiveSpec::new(DirectiveKind::GoTo(Location::new(valley(), feet)), DirectiveSource::Script);
    let told = stack.push(walk, now, &ModernPolicy, &mut Vec::new());
    w.resource_mut::<AiDirectives>().insert(stack);
    w.resource_mut::<FollowEnds>().insert(MILLER, told, Location::new(valley(), feet));
    w.resource_mut::<AiRuns>().0.insert(MILLER, AiRun { done: false, last: Some(AiPackageKind::Travel) });

    // `sf/wildlife`: two of a herd killed, at different hours.
    let missing = &mut w.resource_mut::<sf_wildlife_bevy::WildlifeLosses>().0;
    for hour in [9, 17] {
        missing.lose(valley().as_str(), 12, 3 * 86_400_000 + hour * 3_600_000);
    }

    // `sf/crime`: a stolen sack, a chest picked open.
    let stolen = Taken { item: id("mill_sack"), owner: OwnerKey::Actor(MILLER), count: 2, day: 3, at: feet, currency: false, victim_dead: false };
    assert!(w.get_resource_or_init::<sf_crime_bevy::StolenLedgers>().of_mut(PlayerId::HOST).record_taken(stolen));
    let lock = LockState { level: 40, locked: false, key: None, hp: 12, broken: true, impossible: false };
    let picked = ObjectLawSave { object: PlacementId(0xF00 << 64 | 0xC), lock: Some(lock), trap: Some(None), ownership: None };
    w.get_resource_or_init::<sf_crime_bevy::ObjectLaws>().restore(vec![picked]);

    // `sf/character`, `sf/effects`: who, where, how, a skill used, a blow taken, a potion at work.
    w.insert_resource(PlayerIdentity { name: "Ansel".into(), race: id(test_records::RACE), female: true, class: id("miller"), birthsign: Some(id(test_records::SIGN)), ..PlayerIdentity::default() });
    w.resource_mut::<ActiveWorldspace>().0 = Some(valley());
    let (mut character, mut body) = w.query_filtered::<(&mut ActionCharacter, &mut ActionBody), With<PlayerBody>>().single_mut(w).unwrap();
    character.state.lock = Some(sf_action::TargetId(77));
    body.loco = Locomotion::new(feet, 1.25);
    body.loco.vertical_speed = -2.5;
    w.query::<&mut PlayerCamera>().single_mut(w).unwrap().set_view(ViewChoice::FirstPerson);
    let (table, rules) = (w.resource::<StatTableRes>().0.clone(), w.resource::<StatRules>().0.clone());
    let index = w.resource::<mw_rpg_bevy::stats::MwStats>().table.idx.clone();
    let hero = StatOwner::Player(HOST_KEY);
    let ops = [
        StatOp::PoolAdjust { pool: index.health, delta: -5.0, below_zero: false, above_max: false },
        StatOp::UseSkill { skill: index.skills[5], use_kind: 0, scale: 1.0 },
    ];
    let cause = Cause { kind: CauseKind::Debug, source: None, tick: 1 };
    let mut sheet = w.query::<&mut Stats>().iter_mut(w).find(|s| s.owner == hero).expect("the player's sheet");
    assert_eq!(sheet.apply(&table, &rules, &ops, cause, &mut Vec::new()), 0);
    let might = EffectEntry {
        effect: EffectKey::new("FortifyAttribute"),
        arg: Some(ArgRef::Stat("strength".into())),
        range: Range::OnSelf,
        area: 0.0,
        duration: 60.0,
        magnitude: (10.0, 10.0),
    };
    w.write_message(EffectCommand::new(
        hero,
        vec![EffectOp::Inflict {
            source: SourceRef { record: id(test_records::FORTIFY_STRENGTH_POTION), item: None },
            class: SourceClass::Consumable,
            caster: None,
            entries: std::iter::once(might).collect(),
            flags: InstanceFlags::default(),
            rolls: RollSeed(3),
        }],
    ));
    w.run_schedule(FixedUpdate);

    // `mw/waiting`: a skill used and a spell learned on an open screen, after the last tick.
    w.write_message(StatCommand::new(hero, CauseKind::Rules, vec![StatOp::UseSkill { skill: index.skills[5], use_kind: 0, scale: 1.0 }]));
    w.write_message(EffectCommand::new(hero, vec![EffectOp::Learn { source: id(test_records::HEAL_SPELL) }]));
}

fn enter_game(app: &mut App) {
    for phase in [AppPhase::Loading, AppPhase::InGame] {
        app.world_mut().resource_mut::<NextState<AppPhase>>().set(phase);
        frames(app, 2);
    }
    assert_eq!(*app.world().resource::<State<AppPhase>>().get(), AppPhase::InGame);
}

pub(crate) type Parts = BTreeMap<SectionKey, Vec<u8>>;

/// The parts of the last save written (its meta aside: the id, the time and the sequence are each save's own).
pub(crate) fn parts(world: &World) -> Parts {
    let path = world.resource::<SaveSession>().last_path.clone().expect("a save was written");
    let file = SaveFile::open(std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(file.verify(), []);
    let keys = file.entries().iter().map(|e| e.key.clone()).filter(|k| *k != sf_save_bevy::sf_save::meta_key());
    keys.map(|k| (k.clone(), file.raw(&k).unwrap())).collect()
}

fn save_now(app: &mut App) -> Parts {
    app.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
    frames(app, 2);
    parts(app.world())
}

/// The registered sections that hold nothing in `played` that an untouched game does not hold too.
fn without_data(app: &App, played: &Parts, untouched: &Parts) -> Vec<String> {
    let families = app.world().resource::<SaveSections>().sections().iter().map(|s| s.spec().family());
    let empty = families.filter(|f| !played.iter().any(|(k, bytes)| f.matches(k) && untouched.get(k) != Some(bytes)));
    empty.map(ToString::to_string).collect()
}

pub(crate) struct Roots(tempfile::TempDir);

impl Roots {
    pub(crate) fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }
}

#[test]
fn every_saved_part_comes_back_after_leaving() {
    let roots = Roots::new();
    let mut fresh = game(&roots.path("untouched"), |_| {});
    enter_game(&mut fresh);
    let untouched = save_now(&mut fresh);

    let mut app = game(&roots.path("played"), |_| {});
    enter_game(&mut app);
    play(&mut app);
    app.world_mut().write_message(LeaveRequest(LeaveTo::Desktop));
    frames(&mut app, 3);
    assert!(app.should_exit().is_some(), "left");
    assert!(app.world().resource::<SaveSession>().last_path.as_ref().unwrap().to_string_lossy().ends_with("-exit.sfsave"));
    let left = parts(app.world());
    assert_eq!(without_data(&app, &left, &untouched), [""; 0], "parts `play` does not change: give them data");
    let hero: sections::CharacterSave = decode(&left[&sections::character_key(HOST_KEY)]).unwrap();
    assert!(hero.body.is_some() && hero.stats.is_some() && hero.effects.is_some(), "{hero:?}");
    assert_eq!((hero.name.as_str(), hero.location.worldspace.clone()), ("Ansel", valley()));
    let weather: sections::WeatherSave = decode(&left[&sections::key(sections::WEATHER)]).unwrap();
    assert!(!weather.weather.overrides.is_empty() && weather.surface.is_some_and(|s| !s.cells.is_empty()));
    drop(app);

    let mut back = game(&roots.path("played"), |_| {});
    assert_eq!(*back.world().resource::<State<AppPhase>>().get(), AppPhase::Frontend);
    choose(&mut back, CONTINUE);
    frames(&mut back, 4);
    assert!(back.world().get_resource::<crate::phase::LoadingSave>().is_none(), "the player is placed");
    let eye = back.world_mut().query_filtered::<(&CellCoord, &Transform), With<DoorUser>>().single(back.world()).unwrap();
    assert!(from_grid(eye.0, eye.1).offset(Vec3::NEG_Y * ARRIVAL_EYE_M).delta_f32(hero.location.pos).length() < 0.01);
    back.world_mut().resource_mut::<NextState<AppPhase>>().set(AppPhase::InGame);
    frames(&mut back, 2);
    let returned = save_now(&mut back);
    // Every saved map is ordered, so equal states are equal bytes.
    let keys: BTreeSet<_> = left.keys().chain(returned.keys()).collect();
    let differ: Vec<_> = keys.into_iter().filter(|k| left.get(k) != returned.get(k)).map(ToString::to_string).collect();
    assert_eq!(differ, [""; 0], "parts that did not come back as they were");
}

/// The proof of the test above: a part registered later, that `play` knows nothing of, is named.
#[test]
fn a_new_saved_part_without_data_is_found() {
    let roots = Roots::new();
    let mut app = game(&roots.path("new"), |app| {
        app.add_save_section(SaveSection::value(SectionKey::new("made", "up").unwrap(), 1, |_: &World| Some(0u32), |_: &mut World, _| {}));
    });
    enter_game(&mut app);
    let untouched = save_now(&mut app);
    play(&mut app);
    let played = save_now(&mut app);
    assert_eq!(without_data(&app, &played, &untouched), ["made/up"]);
}
