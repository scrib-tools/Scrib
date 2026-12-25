//! CB-25 is reachable (scene `level-spell-range`): the real level file, spawned the way the game spawns it, on real physics.
//! No install: the spell, the player's stats and the target's record are made up ([`test_records`]); the level's own spell
//! id and actor are checked by [`real_install_the_ranges_spell_flies_and_its_target_lives`].

use std::sync::Arc;
use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use bevy::world_serialization::WorldAsset;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::combat::ReadiedCast;
use mw_rpg_bevy::cast::bolt_look::BoltLook;
use mw_rpg_bevy::cast::bolts::BoltsInFlight;
use mw_rpg_bevy::cast::readied::Readied;
use mw_rpg_bevy::effects::test_records::{TARGET_SPELL, spell_db, words_db};
use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey, TagId, ViewDir};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_character_bevy::Character;
use sf_combat_bevy::projectile::{ProjectileEnded, SfProjectilePlugin};
use sf_combat_bevy::{CastCue, CastMoment};
use sf_controller::{Locomotion, MoverParams};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_effects_bevy::Effects;
use sf_physics_bevy::Physics;
use sf_scenekit_bevy::{ActiveKit, ScenekitPlugin, press};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry};

use super::super::{ActiveLevel, LevelSetup, worldspace};
use super::*;

const LEVEL: &str = "spell-range";
/// Over a whole flight down the 24 m floor, ticks.
const A_FLIGHT: usize = 180;

#[derive(Resource, Default)]
struct Ends(Vec<Option<Entity>>);

struct Range {
    app: App,
    body: Entity,
    target: Entity,
}

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

/// The level with a made-up spell in place of its own, the player where the camera drops them, looking as it looks.
fn range() -> Range {
    let mut level = level();
    level.player_known = vec![TARGET_SPELL.to_owned()];
    open(level, spell_db(&[("rat", 20)]))
}

fn open(level: Level, db: Arc<sf_records::RecordDb>) -> Range {
    let ws = worldspace(&level.name);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_asset::<WorldAsset>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<Physics>()
        .init_resource::<sf_controller_bevy::Surfaces>()
        .init_resource::<Ends>()
        // As `exterior::run` starts a level.
        .insert_resource(ActiveWorldspace(Some(ws.clone())));
    mw_rpg_bevy::stats::add(&mut app, Some(db));
    // The sparring partners', as the player's plugin has them.
    sf_tunables_bevy::TunablesAppExt::register_tunables(&mut app, mw_player_bevy::dummy::TUNABLES);
    app.add_plugins(SfProjectilePlugin::<Physics>::default());
    add(&mut app, &level);
    let kit = crate::level::kit::find(&level.name).expect("the kit parses").expect("the level has a kit");
    app.insert_resource(ActiveKit { scene: "level-spell-range".into(), kit }).add_plugins(ScenekitPlugin);
    app.add_systems(Update, |mut m: MessageReader<ProjectileEnded>, mut e: ResMut<Ends>| e.0.extend(m.read().map(|e| e.hit)));

    let (camera, stand) = (&level.cameras[0], level.spawn("target").expect("a target").at);
    let look = (camera.target - camera.eye).normalize();
    let view = ViewDir { yaw: look.x.atan2(look.z), pitch: look.y.asin() };
    let feet = WorldPos::from_f64(Vec3::new(camera.eye.x, 0.0, camera.eye.z).as_dvec3());
    let mut character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    character.command.view = view;
    let body = ActionBody::new(Locomotion::new(feet, view.yaw), MoverParams::default(), WorldPos::ORIGIN);
    let body = app.world_mut().spawn((PlayerBody, character, body)).id();
    let mover = Mover::new(WorldPos::from_f64(stand.as_dvec3()), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let target = app.world_mut().spawn((Character::record("CREA", RecordId::new("rat")), mover)).id();

    let setup = LevelSetup {
        level: Arc::new(level),
        worldspace: ws.clone(),
        actors: Arc::from(Vec::new()),
        placed: Vec::new(),
        solids: Vec::new(),
        texture_lab: None,
        rock_lab: None,
        camera: String::new(),
    };
    app.insert_resource(ActiveLevel(setup)).add_systems(Startup, super::super::spawn);
    app.update();
    let mut physics = app.world_mut().resource_mut::<Physics>();
    physics.worlds.set_active(Some(ws));
    physics.worlds.active_world_mut().expect("the level's bodies").refresh_queries();
    let mut range = Range { app, body, target };
    range.ticks(5);
    range
}

impl Range {
    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn switch(&mut self, on: bool) {
        self.app.world_mut().write_message(SetTunable::new("magic.bolt.enabled", on.to_string(), SetBy::Console));
        self.ticks(3);
    }

    fn offered(&self) -> Option<TagId> {
        self.app.world().get::<ReadiedCast>(self.body).expect("the player's cast").variant
    }

    /// Casts what is readied, to the end of the flight: whom it hit.
    fn cast(&mut self) -> Option<Entity> {
        for at in [CastMoment::Start, CastMoment::Release] {
            self.app.world_mut().write_message(CastCue { who: self.body, at });
            self.ticks(3);
        }
        assert_eq!(self.app.world().resource::<BoltsInFlight>().len(), 1, "it flies");
        assert_eq!(self.app.world_mut().query::<&BoltLook>().iter(self.app.world()).count(), 1, "and is drawn in the level");
        self.ticks(A_FLIGHT);
        let ends = std::mem::take(&mut self.app.world_mut().resource_mut::<Ends>().0);
        assert_eq!(ends.len(), 1, "it ends within the level");
        ends[0]
    }

    fn landed(&self) -> usize {
        self.app.world().get::<Effects>(self.target).expect("the target has effects").active.sources().len()
    }
}

/// The player knows the level's spell and has it in hand; offered with the switch on only.
#[test]
fn the_range_readies_its_spell_and_the_switch_offers_it() {
    let mut range = range();
    assert_eq!(range.offered().filter(|v| *v == TagId::of("target")), None, "off in the game");
    range.switch(true);
    assert_eq!(range.app.world().resource::<Readied>().source, Some(RecordId::new(TARGET_SPELL)), "not another spell of theirs");
    assert_eq!(range.offered(), Some(TagId::of("target")));
    assert!(range.app.world().get_resource::<ToLearn>().is_none(), "taught once");
}

/// From the start view, untouched, the spell reaches the target; turned to the wall it ends there and lands on nobody.
#[test]
fn from_the_start_view_the_spell_hits_the_target_and_beside_it_the_wall() {
    let mut range = range();
    range.switch(true);
    assert_eq!(range.cast(), Some(range.target));
    assert_eq!(range.landed(), 1);

    let mut range = self::range();
    range.switch(true);
    let level = level();
    let wall = level.objects.iter().find(|o| o.name.as_deref() == Some("wall")).expect("a wall").at;
    let to = wall - level.spawn("start").expect("a start").at;
    range.app.world_mut().get_mut::<ActionCharacter>(range.body).unwrap().command.view.yaw = to.x.atan2(to.z);
    assert_eq!((range.cast(), range.landed()), (None, 0));
}

/// Every row of the panel is bound, and "Fill" gives back the magicka a cast took.
#[test]
fn the_panel_is_bound_and_fill_gives_the_magicka_back() {
    let mut range = range();
    range.switch(true);
    let world = range.app.world();
    let (kit, tunables, actions) = (&world.resource::<ActiveKit>().kit, world.resource::<sf_tunables_bevy::Tunables>(), world.resource::<sf_scenekit_bevy::KitActions>());
    kit.check_bindings(|t| tunables.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    let magicka = |range: &Range| {
        let table = range.app.world().resource::<StatTableRes>().0.clone();
        let player = range.app.world().resource::<EffectIndex>().get(StatOwner::Player(HOST_KEY)).unwrap();
        range.app.world().get::<Stats>(player).unwrap().view(&table).current(table.role(Role::Mana).unwrap())
    };
    let full = magicka(&range);
    range.cast();
    assert!(magicka(&range) < full);
    press(range.app.world_mut(), "fill", None).expect("the row runs");
    range.ticks(3);
    assert!((magicka(&range) - full).abs() < 1e-3);
}

/// The player starts on `start`, under the first camera, and the scene opens this level with the switch on.
#[test]
fn the_scene_opens_the_range_with_the_spells_on() {
    let level = level();
    let (eye, start) = (level.cameras[0].eye, level.spawn("start").expect("a start").at);
    assert!((eye.x - start.x).abs() < 1e-3 && (eye.z - start.z).abs() < 1e-3);
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scenes.split("name: \"level-spell-range\"").nth(1).expect("the scene").split("name: \"").next().unwrap();
    assert!(scene.contains("level: \"spell-range\"") && scene.contains("\"magic.bolt.enabled=true\"") && !scene.contains("camera:"));
}

/// Over the real install: the level's spell has a record, leaves the hand as a target spell, and its actor is a record.
#[test]
fn real_install_the_ranges_spell_flies_and_its_target_lives() {
    let Some(content) = mw_testkit::vanilla() else { return };
    let level = level();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    mw_rpg_bevy::stats::add(&mut app, Some(content.db.clone()));
    let sources = app.world().resource::<SourceTableRes>();
    let spell = sources.0.get(&RecordId::new(&level.player_known[0])).expect("the spell has a record");
    assert_eq!(mw_rpg_bevy::cast::readied::leaves_as(spell, true), Some("target"));
    assert_eq!(super::super::actors::resolve(&level, &content.db).len(), level.actors.len());
}

/// CB-WORDS: the player knows the level's four spells and has the first in hand, the panel is bound, an attacker stands there,
/// and the scene opens it with both switches on.
#[test]
fn the_spell_words_level_teaches_its_four_spells() {
    let level = crate::level::find("spell-words").expect("the level loads").1;
    assert!(level.spawns.iter().any(|s| mw_player_bevy::dummy::DummyKind::of_spawn(&s.name) == Some(mw_player_bevy::dummy::DummyKind::Sparring)));
    let known: Vec<RecordId> = level.player_known.iter().map(|id| RecordId::new(id)).collect();
    let mut range = open(level, words_db(&[]));
    range.switch(true);
    let ready = range.app.world().resource::<Readied>().source.clone();
    assert!(ready.is_none_or(|id| !known.contains(&id)), "off in the game");
    range.app.world_mut().write_message(SetTunable::new("magic.words.enabled", "true", SetBy::Console));
    range.ticks(3);
    let world = range.app.world();
    let player = world.resource::<EffectIndex>().get(StatOwner::Player(HOST_KEY)).unwrap();
    let book = &world.get::<Effects>(player).unwrap().book;
    assert!(known.len() == 4 && known.iter().all(|id| book.knows(id)));
    assert_eq!((world.resource::<Readied>().source.as_ref(), range.offered()), (known.first(), Some(TagId::of("target"))));
    let (kit, tunables, actions) = (&world.resource::<ActiveKit>().kit, world.resource::<sf_tunables_bevy::Tunables>(), world.resource::<sf_scenekit_bevy::KitActions>());
    kit.check_bindings(|t| tunables.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scenes.split("name: \"level-spell-words\"").nth(1).expect("the scene").split("name: \"").next().unwrap();
    assert!(scene.contains("\"magic.bolt.enabled=true\"") && scene.contains("\"magic.words.enabled=true\""));
}

/// CB-SHAPES: the player knows the level's four spells, the panel is bound, the scene has every switch on, and each shape strikes
/// from the start view the people the brief names.
#[test]
fn the_spell_shapes_level_shows_whom_each_shape_strikes() {
    use sf_combat::field::{Field, Looks, Strike, strike};
    use sf_combat::projectile::Target;
    let level = crate::level::find("spell-shapes").expect("the level loads").1;
    let known: Vec<RecordId> = level.player_known.iter().map(|id| RecordId::new(id)).collect();
    let stands: Vec<(String, Vec3)> = level.actors.iter().map(|a| (a.spawn.clone(), level.spawn(&a.spawn).expect("a spawn").at)).collect();
    let mut range = open(level, words_db(&[]));
    range.switch(true);
    range.app.world_mut().write_message(SetTunable::new("magic.words.enabled", "true", SetBy::Console));
    range.ticks(3);
    let world = range.app.world();
    let player = world.resource::<EffectIndex>().get(StatOwner::Player(HOST_KEY)).unwrap();
    assert!(known.len() == 4 && known.iter().all(|id| world.get::<Effects>(player).unwrap().book.knows(id)));
    let (kit, tunables, actions) = (&world.resource::<ActiveKit>().kit, world.resource::<sf_tunables_bevy::Tunables>(), world.resource::<sf_scenekit_bevy::KitActions>());
    // The particles' own switch is registered where they are drawn.
    kit.check_bindings(|t| t.starts_with("fx.") || tunables.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scenes.split("name: \"level-spell-shapes\"").nth(1).expect("the scene").split("name: \"").next().unwrap();
    for switch in ["magic.words.enabled", "magic.bolt.enabled", "fx.enabled", "fx.spells.enabled"] {
        assert!(scene.contains(&format!("\"{switch}=true\"")), "{switch}");
    }

    let at = |v: Vec3| sf_coords::WorldPos::ORIGIN.offset(v);
    let hurt = sf_combat::HurtShape::from_capsule(0.3, 1.8);
    let targets: Vec<Target> = (2u64..).zip(&stands).map(|(id, (_, feet))| Target { id: sf_action::CharacterId(id), feet: at(*feet), prev_feet: at(*feet), yaw: 0.0, hurt, evading: false }).collect();
    // The level's one wall, 1.8 m to the left.
    let wall = |from: sf_coords::WorldPos, dir: Vec3, len: f32| Some((-1.65 - at(Vec3::ZERO).delta_f32(from).x) / dir.x).filter(|d| (0.0..=len).contains(d)).map(|d| (d, Vec3::X));
    let struck = |spell: &str| -> Vec<&str> {
        let field = match world.resource::<SourceTableRes>().0.get(&RecordId::new(spell)).unwrap().travel.clone().unwrap() {
            sf_effects_bevy::sf_effects::Shape::Around { radius_m } => Field::Around { radius_m },
            sf_effects_bevy::sf_effects::Shape::Cone { angle_deg, length_m } => Field::Cone { angle_deg, length_m },
            sf_effects_bevy::sf_effects::Shape::Beam { length_m, radius_m } => Field::Beam { length_m, radius_m },
            sf_effects_bevy::sf_effects::Shape::AtPoint { range_m, radius_m } => Field::AtPoint { range_m, radius_m },
            other => panic!("{spell}: {other:?}"),
        };
        let s = Strike { field, from: at(Vec3::Y * 1.35), dir: Vec3::NEG_Z, grow_m: 0.0, owner: sf_action::CharacterId(1), spares_owner: true };
        strike(&s, &targets, Looks { max: 32, los: true, lift_m: 0.3 }, wall).reached.iter().map(|r| stands[r.index].0.as_str()).collect()
    };
    assert_eq!(struck("ember_ring"), ["ahead", "beside", "right", "behind"], "not who is behind the wall");
    assert_eq!(struck("ember_breath"), ["ahead", "beside"]);
    assert_eq!(struck("ember_ray"), ["ahead", "farther"]);
    assert_eq!(struck("ember_fall"), ["ahead", "beside"]);
}
