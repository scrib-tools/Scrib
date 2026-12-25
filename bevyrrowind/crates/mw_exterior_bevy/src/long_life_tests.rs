//! A long life of the session: a new game, an evening's play, a save, a trip through a door and back, a rest, a death and
//! the load after it, the main menu and Continue, round after round in one run of the game. After the warm-up nothing may
//! be held more of than before (`sf_diag_bevy::Levels` names what is).
//!
//! Real: the main menu, the phases, the world's setup and its teardown, streaming and the fade over a made-up index, the
//! save files, the rest and death screens with their hosts, and the content and the play of `come_back_tests.rs`.
//!
//! Stood in for: the player's body (a bare one, put in as the world is built and swapped at a load, as `mw_player_bevy`
//! does), the fight that kills it (its death is said; `mw_player_bevy` has the fights), the walk to the door (the travel is
//! asked for), the time (50 ms a frame) and the fade's seconds (none, but in the test of a fade cut short). Left out: the
//! render world, models (the index holds none; `sf_world_bevy`'s long life has them), people with bodies, and the
//! dialogue host that empties `Rpg`'s queues each frame (its test app does not fit on this one).

use std::sync::Arc;
use std::time::Duration;

use bevy::ecs::message::Messages;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use mw_game_core::player::{PlayerBody, PlayerMode};
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::rest::{RestEnded, RestOpen, RestPending};
use mw_walkers_bevy::script_ai::AiRuns;
use sf_app_bevy::bevy_state::prelude::State;
use sf_app_bevy::{AppPhase, WorldAlive};
use sf_camera_bevy::PlayerCamera;
use sf_coords::{WorldPos, WorldTransform};
use sf_death_bevy::{DeathCycle, DeathPhase, PlayerDeath, SfDeathPlugin};
use sf_diag_bevy::Levels;
use sf_effects_bevy::EffectCommand;
use sf_save_bevy::sf_save::SaveReason;
use sf_save_bevy::{LeaveRequest, LeaveTo, LoadDone, LoadRequest, SaveGate, SaveRequest, SaveSession};
use sf_stats_bevy::StatCommand;
use sf_travel_bevy::{ActiveTrips, SfTravelPlugin};
use sf_ui_bevy::ScreenStackRes;
use sf_ui_screens::{DeathChoice, DeathScreen, DeathScreenEvent, RestChoice, RestScreen, RestScreenEvent};
use sf_world::{IndexParams, Location, MemoryIndex, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::{
    FadeTransition, RevealGate, StartTravel, Streaming, StreamingConfig, TravelArrived, WorldIndexSource, WorldStreamingPlugin, WorldspaceRegistry,
};

use crate::come_back_tests::{Roots, content_game, hero, parts as saved, play, valley};
use crate::exterior::test_world_setup_in;
use crate::main_menu::tests::choose;
use crate::main_menu::{CONTINUE, NEW_GAME};

const ROUNDS: usize = 40;
/// Saved parts are compared in steps of so many bytes: a tick or a time in one takes a byte more as it grows.
const STEP: usize = 64;

fn cellar() -> WorldspaceId {
    WorldspaceId::new("mill cellar")
}

/// A few things without a model, outside and in the cellar.
fn index() -> MemoryIndex {
    index_of(&[(valley(), 12), (cellar(), 3)])
}

/// These places, each with so many things.
fn index_of(places: &[(WorldspaceId, u16)]) -> MemoryIndex {
    let params = IndexParams::default();
    let mut index = MemoryIndex::new();
    for (space, n) in places {
        let things = (0..*n).map(|i| Placement {
            id: PlacementId::from_key("mill", format!("{space:?}/{i}").as_bytes()),
            base: RecordRef::new("thing", "mill sack"),
            model: None,
            transform: WorldTransform::from_pos(WorldPos::new(IVec3::ZERO, Vec3::new(f32::from(i) * 9.0, 0.0, 0.0))),
            class: PlacementClass::Dynamic,
            flags: PlacementFlags::empty(),
        });
        let (pages, _) = sf_world::build_pages(&params, things.collect::<Vec<_>>(), &|_: &sf_vfs::VfsPath| None);
        let directory = sf_world::build_directory(space.clone(), &params, &pages);
        index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });
    }
    index
}

fn body() -> impl Bundle {
    (hero(), DeathCycle)
}

/// The body, on the camera the world's setup made.
fn enter(world: &mut World) {
    let camera = world.query_filtered::<Entity, With<mw_doors_bevy::DoorUser>>().single(world).expect("the world's camera");
    let root = world.get::<ChildOf>(camera).expect("under its worldspace").parent();
    let body = world.spawn((body(), ChildOf(root))).id();
    world.entity_mut(camera).insert(PlayerCamera::new(body));
    world.resource_mut::<PlayerMode>().body = Some(body);
}

/// A load brings a fresh body (`mw_player_bevy` `respawn_on_load`).
fn respawn(
    mut commands: Commands,
    mut arrived: MessageReader<TravelArrived>,
    mut mode: ResMut<PlayerMode>,
    mut cameras: Query<(&mut PlayerCamera, &ChildOf)>,
) {
    for travel in arrived.read().filter(|t| t.reload) {
        let Ok((mut camera, root)) = cameras.get_mut(travel.traveler) else { continue };
        commands.entity(camera.follow).despawn();
        camera.follow = commands.spawn((body(), ChildOf(root.parent()))).id();
        mode.body = Some(camera.follow);
    }
}

struct Life(App);

impl Life {
    fn new(root: &std::path::Path) -> Self {
        let mut app = content_game(root, |app| {
            if !app.is_plugin_added::<bevy::mesh::MeshPlugin>() {
                app.add_plugins(bevy::mesh::MeshPlugin);
            }
            app.init_asset::<StandardMaterial>()
                .add_plugins((WorldStreamingPlugin { config: StreamingConfig::default() }, SfTravelPlugin, SfDeathPlugin))
                .insert_resource(WorldIndexSource(Arc::new(index())))
                .insert_resource(sf_world_bevy::ActiveWorldspace(Some(valley())))
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)))
                .insert_resource(sf_death_bevy::DeathTiming { beat_s: 0.0, fade_s: 0.0 })
                .init_resource::<mw_player_bevy::Focus>()
                .init_resource::<sf_scene_bevy::SceneSpaces>()
                .init_resource::<sf_scene_bevy::SceneInbox>()
                .init_resource::<sf_scene_bevy::SceneUploads>()
                .add_systems(Update, respawn.before(mw_player_bevy::arrive))
                .add_systems(OnEnter(WorldAlive), enter.after(crate::exterior::WorldSetup));
            mw_rpg_bevy::rest::add(app);
            mw_saves_bevy::behind_fades(app);
            test_world_setup_in(app, valley());
            crate::teardown::add(app);
        });
        app.world_mut().resource_mut::<RevealGate>().precompile_max_secs = 0.0;
        Self(app)
    }

    fn world(&mut self) -> &mut World {
        self.0.world_mut()
    }

    /// Frames until `done`; the streaming's reads take real time.
    fn until(&mut self, what: &str, done: impl Fn(&mut World) -> bool) {
        for _ in 0..2000 {
            self.0.update();
            if done(self.0.world_mut()) {
                return;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        let (phase, fade) = (self.phase(), self.world().resource::<FadeTransition>().is_active());
        panic!("never {what}: {phase:?}, fade {fade}, gate {:?}", self.world().resource::<SaveGate>().refusal());
    }

    fn phase(&mut self) -> AppPhase {
        *self.world().resource::<State<AppPhase>>().get()
    }

    /// From the main menu into the game by one of its entries.
    fn begin(&mut self, entry: &str) {
        choose(&mut self.0, entry);
        self.until("in game", |w| *w.resource::<State<AppPhase>>().get() == AppPhase::InGame && quiet(w));
    }

    fn save(&mut self) {
        let before = self.world().resource::<SaveSession>().last_path.clone();
        self.world().write_message(SaveRequest::slot(SaveReason::Manual));
        self.until("saved", move |w| w.resource::<SaveSession>().last_path != before);
    }

    fn door(&mut self, to: WorldspaceId) {
        let w = self.world();
        let traveler = w.query_filtered::<Entity, With<mw_doors_bevy::DoorUser>>().single(w).unwrap();
        let to = Location::new(to, WorldPos::new(IVec3::ZERO, Vec3::new(4.0, 2.0, 0.0)));
        w.write_message(StartTravel { traveler, to: to.clone(), rotation: Quat::IDENTITY, reload: false, party: false });
        self.until("through the door", move |w| w.resource::<sf_world_bevy::ActiveWorldspace>().0.as_ref() == Some(&to.worldspace) && quiet(w));
    }

    fn rest(&mut self) {
        self.ask_rest();
        self.until("rested", |w| waiting::<RestEnded>(w) > 0);
        self.until("up again", |w| w.resource::<RestPending>().0.is_none() && quiet(w) && w.query::<&RestScreen>().iter(w).count() == 0);
    }

    /// The rest screen, and two hours chosen on it.
    fn ask_rest(&mut self) {
        self.world().write_message(RestOpen { bed: true });
        self.until("asked how long", |w| w.query::<&RestScreen>().iter(w).count() == 1);
        let w = self.world();
        let screen = w.query_filtered::<Entity, With<RestScreen>>().single(w).unwrap();
        w.write_message(RestScreenEvent { screen, choice: RestChoice::Wait, hours: 2 });
    }

    /// Dies; the death screen's `choice`.
    fn die(&mut self, choice: DeathChoice) {
        let w = self.world();
        let who = w.query_filtered::<Entity, With<PlayerBody>>().single(w).expect("one body");
        w.entity_mut(who).insert(sf_combat_bevy::Combatant::new(fallen()));
        w.write_message(sf_combat_bevy::CombatantDied { who, killer: None });
        self.until("on the death screen", |w| w.resource::<PlayerDeath>().phase() == DeathPhase::Screen && w.query::<&DeathScreen>().iter(w).count() == 1);
        let w = self.world();
        let screen = w.query_filtered::<Entity, With<DeathScreen>>().single(w).unwrap();
        w.write_message(DeathScreenEvent { screen, choice });
        let to = if choice == DeathChoice::MainMenu { AppPhase::Frontend } else { AppPhase::InGame };
        self.until("back from death", move |w| !w.resource::<PlayerDeath>().is_dead() && *w.resource::<State<AppPhase>>().get() == to && quiet(w));
    }

    /// The pause menu's Main menu: the exit save, then the front end.
    fn leave(&mut self) {
        self.world().write_message(LeaveRequest(LeaveTo::FrontEnd));
        self.until("at the main menu", |w| *w.resource::<State<AppPhase>>().get() == AppPhase::Frontend);
        crate::pause_menu::tests::frames(&mut self.0, 3);
    }
}

/// No fade runs, nothing streams.
fn quiet(w: &World) -> bool {
    !w.resource::<FadeTransition>().is_active() && w.resource::<Streaming>().is_idle()
}

/// A fighter with no health left.
fn fallen() -> sf_combat::Fighter {
    use sf_combat::{Defense, Fighter, HurtShape, Offense, PoiseSpec, Pool, Tier, Vitals, WeaponShape};
    Fighter {
        id: sf_action::CharacterId(1),
        moveset: sf_action::MovesetKey::of("test"),
        vitals: Vitals { health: Pool { cur: 0.0, max: 100.0 }, stamina: Pool::full(100.0), poise: None },
        weapon: WeaponShape { a: Vec3::ZERO, b: Vec3::Z, radius: 0.05 },
        hurt: HurtShape::from_capsule(0.3, 1.8),
        offense: Offense { attack: 10.0 },
        defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 0.0 },
        hostile: false,
        min_tier: Tier::Small,
        poise: PoiseSpec::default(),
    }
}

fn assets<A: Asset>(world: &mut World) -> usize {
    world.get_resource::<Assets<A>>().map_or(0, Assets::len)
}

fn waiting<M: Message>(world: &mut World) -> usize {
    world.get_resource::<Messages<M>>().map_or(0, Messages::len)
}

/// Everything a session holds: the queues, the assets, the streaming, and every saved collection, by the size of its part
/// in the last save (the world overlay, the scripts, the inventories, the crimes, the map).
fn levels(w: &World) -> Levels {
    let parts: Vec<_> = saved(w).into_keys().collect();
    let mut levels = Levels::default()
        .name::<PlayerBody>()
        .name::<PlayerCamera>()
        .name::<DeathCycle>()
        .hold("Assets<Mesh>", assets::<Mesh>)
        .hold("Assets<StandardMaterial>", assets::<StandardMaterial>)
        .hold("Assets<Image>", assets::<Image>)
        .hold("Assets<Font>", assets::<Font>)
        .hold("Assets<TextureAtlasLayout>", assets::<TextureAtlasLayout>)
        .hold("AI runs", |w| w.resource::<AiRuns>().0.len())
        .hold("AI directives", |w| w.resource::<sf_ai_bevy::AiDirectives>().len())
        .hold("trips", |w| usize::from(!w.resource::<ActiveTrips>().is_empty()))
        .hold("open screens", |w| w.resource::<ScreenStackRes>().0.visible().count())
        .hold("save blockers", |w| w.resource::<SaveGate>().blockers().count())
        .hold("worldspaces registered", |w| w.resource::<WorldspaceRegistry>().len())
        .hold("LoadRequest waiting", waiting::<LoadRequest>)
        .hold("LoadDone waiting", waiting::<LoadDone>)
        .hold("SaveRequest waiting", waiting::<SaveRequest>)
        .hold("RestEnded waiting", waiting::<RestEnded>)
        .hold("StartTravel waiting", waiting::<StartTravel>)
        .hold("TravelArrived waiting", waiting::<TravelArrived>)
        .hold("StatCommand waiting", waiting::<StatCommand>)
        .hold("EffectCommand waiting", waiting::<EffectCommand>);
    for part in parts {
        levels = levels.hold(format!("size of the saved part {part}"), move |w| saved(w).get(&part).map_or(0, |bytes| bytes.len() / STEP));
    }
    for (i, (name, _)) in w.resource::<Rpg>().held().into_iter().enumerate() {
        levels = levels.hold(format!("Rpg {name}"), move |w| w.resource::<Rpg>().held()[i].1);
    }
    for (i, (name, _)) in Streaming::new(StreamingConfig::default()).held().into_iter().enumerate() {
        levels = levels.hold(format!("Streaming {name}"), move |w| w.resource::<Streaming>().held()[i].1);
    }
    levels
}

#[test]
fn long_life_of_games_deaths_and_menus_holds_nothing_back() {
    let roots = Roots::new();
    let mut life = Life::new(&roots.path("life"));
    {
        let mut fade = life.world().resource_mut::<FadeTransition>();
        (fade.fade_secs, fade.max_hold_secs) = (0.0, 5.0);
    }
    let (mut playing, mut menu) = (None, None);
    for round in 0..ROUNDS {
        life.begin(NEW_GAME);
        play(&mut life.0);
        life.save();
        life.door(cellar());
        life.door(valley());
        life.rest();
        life.die(DeathChoice::LoadRecent);
        life.save();
        playing.get_or_insert_with(|| levels(life.0.world())).sample(life.0.world_mut());
        life.leave();
        life.begin(CONTINUE);
        if round % 4 == 3 {
            life.die(DeathChoice::MainMenu);
        } else {
            life.leave();
        }
        menu.get_or_insert_with(|| levels(life.0.world())).sample(life.0.world_mut());
    }
    let (playing, menu) = (playing.unwrap(), menu.unwrap());
    println!("playing: {}\nat the main menu: {}", playing.summary(), menu.summary());
    assert_eq!(playing.grown(), [""; 0], "in the game");
    assert_eq!(menu.grown(), [""; 0], "at the main menu");
}

/// The full-window nodes over everything else: the fade's black.
fn blacks(w: &mut World) -> usize {
    w.query::<&GlobalZIndex>().iter(w).filter(|z| z.0 == i32::MAX).count()
}

/// Back to the main menu while a load fades out: the black goes with the world, and no later world has it either.
#[test]
fn leaving_during_a_fade_leaves_no_black_screen() {
    let roots = Roots::new();
    let mut life = Life::new(&roots.path("fade"));
    life.begin(NEW_GAME);
    life.save();
    life.world().write_message(LoadRequest::latest(None));
    life.until("fading out", |w| blacks(w) == 1);
    life.leave();
    assert_eq!(blacks(life.world()), 0, "the main menu is under the fade's black");
    life.begin(CONTINUE);
    assert_eq!(blacks(life.world()), 0, "the next world is under the fade's black");
}

/// Back to the main menu while the screen darkens for a rest, without the exit save: the rest goes with the world. The next
/// load must not pass it.
#[test]
fn a_rest_cut_short_by_the_main_menu_is_not_given_later() {
    let roots = Roots::new();
    let mut life = Life::new(&roots.path("rest"));
    life.begin(NEW_GAME);
    life.save();
    life.world().resource_mut::<sf_save_bevy::SaveOnExit>().on = false;
    life.ask_rest();
    life.until("darkening for the rest", |w| blacks(w) == 1);
    assert!(life.world().resource::<RestPending>().0.is_some(), "the rest still waits for its cut");
    life.leave();
    assert!(life.world().resource::<RestPending>().0.is_none(), "the main menu keeps the rest");
    let mut reader = life.world().resource::<Messages<RestEnded>>().get_cursor_current();
    life.begin(CONTINUE);
    assert_eq!(reader.read(life.world().resource::<Messages<RestEnded>>()).count(), 0, "Continue gives the old rest");
}

/// Continue with a save from a place the content no longer has (its mod was taken out): the main menu again, not a loading
/// screen for ever. With the place back the same save goes on.
#[test]
fn a_save_from_a_place_that_is_gone_ends_at_the_main_menu() {
    let roots = Roots::new();
    let mut life = Life::new(&roots.path("gone"));
    {
        let mut fade = life.world().resource_mut::<FadeTransition>();
        (fade.fade_secs, fade.max_hold_secs) = (0.0, 5.0);
    }
    life.begin(NEW_GAME);
    life.door(cellar());
    life.leave();
    life.world().insert_resource(WorldIndexSource(Arc::new(index_of(&[(valley(), 12)]))));
    choose(&mut life.0, CONTINUE);
    life.until("loading", |w| *w.resource::<State<AppPhase>>().get() == AppPhase::Loading);
    life.until("back at the main menu", |w| *w.resource::<State<AppPhase>>().get() == AppPhase::Frontend && quiet(w));
    crate::pause_menu::tests::frames(&mut life.0, 3);
    assert_eq!(blacks(life.world()), 0, "the main menu is under the fade's black");
    assert!(told_gone(life.world()), "the player is told why");
    life.begin(NEW_GAME);
    life.world().resource_mut::<sf_save_bevy::SaveOnExit>().on = false;
    life.leave();
    life.world().insert_resource(WorldIndexSource(Arc::new(index())));
    life.begin(CONTINUE);
    assert_eq!(life.world().resource::<sf_world_bevy::ActiveWorldspace>().0, Some(cellar()));
}

/// The notice about a place that is gone is up.
fn told_gone(w: &World) -> bool {
    let (toasts, l) = (w.resource::<sf_ui_bevy::Toasts>(), w.resource::<sf_ui_bevy::UiLocalizer>());
    assert!(l.0.has("place-gone"), "the sentence is in the language file");
    let text = l.0.format("place-gone", None);
    toasts.queue().visible().iter().any(|t| t.text == text)
}

/// Every save file under `root`, with its bytes.
fn save_files(root: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).expect("a folder of saves") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let bytes = std::fs::read(&path).expect("a save");
                files.insert(path, bytes);
            }
        }
    }
    files
}

/// A disk that takes its time to say that the cellar is not there.
struct Slow(MemoryIndex);

impl sf_world::IndexReader for Slow {
    fn directory(&self, ws: &WorldspaceId) -> Result<Option<Vec<u8>>, String> {
        if *ws == cellar() {
            std::thread::sleep(Duration::from_millis(30));
        }
        self.0.directory(ws)
    }

    fn page(&self, ws: &WorldspaceId, page: IVec3) -> Result<Option<Vec<u8>>, String> {
        self.0.page(ws, page)
    }
}

/// BG-561: in play, a load of a save whose place is gone, with quicksaves pressed, the timer running and a way out asked for
/// all along, and once with a disk slower than the fade's patience. The main menu, told why, and not one save written or lost; with the place back that save loads.
#[test]
fn a_load_in_play_into_a_place_that_is_gone_costs_no_save() {
    let roots = Roots::new();
    let root = roots.path("gone in play");
    for (leaves, hold) in [(false, 5.0), (true, 5.0), (false, 0.1)] {
        let mut life = Life::new(&root);
        {
            let mut fade = life.world().resource_mut::<FadeTransition>();
            (fade.fade_secs, fade.max_hold_secs) = (0.0, 5.0);
        }
        life.begin(NEW_GAME);
        life.door(cellar());
        life.save();
        let there = life.world().resource::<SaveSession>().last_path.clone().expect("saved");
        life.leave();
        life.world().insert_resource(WorldIndexSource(Arc::new(Slow(index_of(&[(valley(), 12)])))));
        life.begin(NEW_GAME);
        life.save();
        life.world().resource_mut::<FadeTransition>().max_hold_secs = hold;
        let before = save_files(&root);
        assert!(before.contains_key(&there));

        life.world().resource_mut::<sf_save_bevy::Autosave>().interval = Some(Duration::from_millis(100));
        life.world().write_message(LoadRequest::path(there.clone()));
        life.0.update();
        for _ in 0..400 {
            if life.phase() == AppPhase::Frontend {
                break;
            }
            life.world().write_message(SaveRequest::quick());
            if leaves && life.world().resource::<sf_world_bevy::ActiveWorldspace>().0 == Some(cellar()) {
                life.world().write_message(LeaveRequest(LeaveTo::FrontEnd));
            }
            life.0.update();
            std::thread::sleep(Duration::from_micros(200));
        }
        assert_eq!(life.phase(), AppPhase::Frontend, "back at the main menu");
        crate::pause_menu::tests::frames(&mut life.0, 3);
        let after = save_files(&root);
        assert_eq!(after.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>(), "leaves {leaves}, hold {hold}: files written or lost");
        assert!(after == before, "leaves {leaves}, hold {hold}: a save was changed");
        assert_eq!(blacks(life.world()), 0, "the main menu is under the fade's black");
        assert!(told_gone(life.world()), "the player is told why");

        // In the valley saving works again.
        life.world().resource_mut::<FadeTransition>().max_hold_secs = 5.0;
        life.world().resource_mut::<sf_save_bevy::Autosave>().interval = None;
        life.begin(NEW_GAME);
        life.save();
        life.leave();
        // The mod is back.
        life.world().insert_resource(WorldIndexSource(Arc::new(index())));
        life.begin(NEW_GAME);
        life.world().write_message(LoadRequest::path(there));
        life.until("in the cellar", |w| w.resource::<sf_world_bevy::ActiveWorldspace>().0 == Some(cellar()) && quiet(w));
        assert_eq!(life.phase(), AppPhase::InGame);
        life.save();
    }
}

/// Ground under the feet in the valley, and none anywhere else.
#[derive(Resource, Default)]
struct ValleyFloor(bool);

impl sf_controller::GroundProbe for ValleyFloor {
    fn probe(&self, queries: &[sf_controller::ProbeQuery], out: &mut [Option<sf_controller::GroundHit>]) {
        out.fill(None);
        if self.0 {
            for (query, out) in queries.iter().zip(out) {
                let down = query.dir.y < -0.5;
                *out = down.then(|| sf_controller::GroundHit::new(query.origin.offset(query.dir), Vec3::Y, 1.0, sf_controller::SurfaceId(0)));
            }
        }
    }
}

/// A door into a place that is gone, in play: the player is brought back to where they stood and plays on, nothing is
/// lost, and saving works again. Only with no such place does it end at the main menu.
#[test]
fn a_door_into_a_place_that_is_gone_brings_the_player_back() {
    let roots = Roots::new();
    let root = roots.path("a door to nowhere");
    for (stood, leaves) in [(true, false), (true, true), (false, false)] {
        let mut life = Life::new(&root);
        life.0.init_resource::<ValleyFloor>().init_resource::<sf_physics_bevy::Physics>();
        life.0.add_systems(Update, mw_player_bevy::follow_worldspace);
        life.0.add_systems(First, |active: Res<sf_world_bevy::ActiveWorldspace>, mut floor: ResMut<ValleyFloor>| {
            floor.0 = active.0 == Some(valley());
        });
        mw_player_bevy::add_ground_guards::<ValleyFloor>(&mut life.0);
        {
            let mut fade = life.world().resource_mut::<FadeTransition>();
            (fade.fade_secs, fade.max_hold_secs) = (0.0, 5.0);
        }
        life.world().insert_resource(WorldIndexSource(Arc::new(index_of(&[(valley(), 12)]))));
        life.begin(NEW_GAME);
        life.save();
        if stood {
            let w = life.world();
            let mut body = w.query_filtered::<&mut sf_action_bevy::ActionBody, With<PlayerBody>>().single_mut(w).expect("one body");
            body.loco.grounded = Some(sf_controller::GroundHit::new(body.loco.position, Vec3::Y, 0.1, sf_controller::SurfaceId(0)));
            life.0.update();
        }
        assert_eq!(life.world().resource::<mw_player_bevy::ArrivalSpot>().has_way_back(), stood);
        let before = save_files(&root);

        let w = life.world();
        let traveler = w.query_filtered::<Entity, With<mw_doors_bevy::DoorUser>>().single(w).unwrap();
        let to = Location::new(cellar(), WorldPos::new(IVec3::ZERO, Vec3::new(4.0, 2.0, 0.0)));
        w.write_message(StartTravel { traveler, to, rotation: Quat::IDENTITY, reload: false, party: true });
        life.until("in the place that is gone", |w| w.resource::<sf_world_bevy::ActiveWorldspace>().0 == Some(cellar()));
        life.world().write_message(SaveRequest::quick());
        if !stood {
            life.until("at the main menu", |w| *w.resource::<State<AppPhase>>().get() == AppPhase::Frontend);
            assert!(told_gone(life.world()), "the player is told why");
            assert!(save_files(&root) == before, "no save of the fall");
            continue;
        }
        if leaves {
            // Leaving in the black of the way back: the exit save waits until the player is back, and is of the valley.
            life.world().write_message(LeaveRequest(LeaveTo::FrontEnd));
            life.until("at the main menu", |w| *w.resource::<State<AppPhase>>().get() == AppPhase::Frontend);
            let is_exit = |file: &std::path::Path| file.file_name().is_some_and(|name| name.to_string_lossy().contains("exit"));
            let new = |(file, bytes): (std::path::PathBuf, Vec<u8>)| (before.get(&file) != Some(&bytes)).then_some(file);
            let exit = save_files(&root).into_iter().filter_map(new).find(|file| is_exit(file)).expect("an exit save");
            life.begin(NEW_GAME);
            life.world().write_message(LoadRequest::path(exit));
            life.until("loaded in the valley", |w| w.resource::<sf_world_bevy::ActiveWorldspace>().0 == Some(valley()) && quiet(w));
            assert_eq!(life.phase(), AppPhase::InGame);
            life.leave();
            continue;
        }
        life.until("back in the valley", |w| {
            assert_eq!(*w.resource::<State<AppPhase>>().get(), AppPhase::InGame, "the game goes on");
            w.resource::<sf_world_bevy::ActiveWorldspace>().0 == Some(valley()) && quiet(w)
        });
        crate::pause_menu::tests::frames(&mut life.0, 3);
        assert_eq!(life.phase(), AppPhase::InGame);
        life.save();
    }
}
