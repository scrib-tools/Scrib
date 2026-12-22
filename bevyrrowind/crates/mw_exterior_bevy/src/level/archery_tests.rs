//! CB-26 is reachable (scene `level-archery`): the real level file, spawned the way the game spawns it, on real physics, with
//! the game's own pack, draw, aim and flight. No install: the bow's and the arrows' records are made up under the level's ids,
//! the bow's clips have a made-up length; [`real_install_the_ranges_ids_are_what_they_should_be`] checks the ids.

use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::world_serialization::WorldAsset;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use mw_actors::equip::EquipRules;
use mw_actors_bevy::held::EquippedHeld;
use mw_game_core::player::{PlayerAvatar, PlayerBody};
use mw_player_bevy::combat::{self, ArmedClass, PlayerCombat, ReadiedShot, Stance, StanceClips};
use mw_player_bevy::defense::{self, DefenseRecords};
use mw_player_bevy::{PLAYER_CHARACTER, PlayerClips, rules_with_rigs};
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::effects::test_records::spell_db;
use mw_rpg_bevy::inventory::ItemRecords;
use mw_rpg_bevy::shot::ShotsInFlight;
use mw_rpg_bevy::shot_look::ArrowLook;
use sf_action::{ActionClass, ActionState, CharacterId, CharacterParams, PlayerId, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionInputPlugin, PlayerInput, SfActionPlugin};
use sf_camera::Look;
use sf_camera_bevy::{PlayerCamera, SfCameraPlugin};
use sf_character::{Hand, HeldItem};
use sf_character_bevy::Character;
use sf_combat_bevy::projectile::ProjectileEnded;
use sf_combat_bevy::{CombatData, Combatant};
use sf_controller::{Locomotion, MoverParams};
use sf_coords::WorldPos;
use sf_level::Level;
use sf_physics_bevy::Physics;
use sf_records::{RecordFormat, RecordId};
use sf_scenekit_bevy::{ActiveKit, ScenekitPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry};
use tes3::esp::{Alchemy, Npc, Weapon, WeaponData, WeaponType};

use super::{ActiveLevel, LevelSetup, worldspace};

const LEVEL: &str = "archery";
/// Past `min` and `full` of the made-up draw, ticks.
const A_FULL_DRAW: usize = 90;

#[derive(Resource, Default)]
struct Ends(Vec<(Option<Entity>, WorldPos)>);

struct Range {
    app: App,
    body: Entity,
    camera: Entity,
    near: Entity,
}

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

/// The records behind the level's bow and arrows, and how the game's arrows fly.
fn records(level: &Level) -> Arc<sf_records::RecordDb> {
    let mut db = Arc::try_unwrap(spell_db(&[("rat", 20)])).unwrap_or_else(|_| panic!("one owner"));
    let src = db.add_source("archery", &[]);
    for ((id, _), weapon_type) in level.player_equipped.iter().zip([WeaponType::MarksmanBow, WeaponType::Arrow]) {
        let data = WeaponData { weapon_type, chop_min: 1, chop_max: 5, ..Default::default() };
        db.define(src, RecordId::new(id), Weapon { id: id.clone(), data, ..Default::default() }).unwrap();
    }
    let flights = sf_records::apply_record_file(&mut db, src, &mw_base::GAME.text("records/projectiles.ron"), RecordFormat::Ron).unwrap();
    assert!(flights.errors.is_empty(), "{:?}", flights.errors);
    Arc::new(db)
}

/// The level with the switch as the scene sets it, the player where the camera drops them, bow out, looking as it looks.
fn range() -> Range {
    let level = level();
    let ws = worldspace(LEVEL);
    let db = records(&level);
    let sheet = sf_combat::load(&mw_combat::SWORD_1H, &|_: &str| Some(0.8)).unwrap();
    let clips = PlayerClips::default();
    // Every row with the sheet its clips would give.
    let own = |name: &str| sf_combat::compile(&clips.files.sheet(&clips.files.movesets[name]).unwrap(), &|_| Some(1.4)).unwrap();
    let rows = clips.files.classes.rows();
    let classes: Vec<_> = rows.map(|row| ArmedClass { row: row.clone(), sheet: if row.launcher() { own(&row.sheet) } else { sheet.clone() }, clips: StanceClips::default() }).collect();
    let launchers: Vec<_> = classes.iter().filter(|c| c.row.launcher()).map(|c| c.sheet.clone()).collect();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), bevy::input::InputPlugin, EnhancedInputPlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_asset::<WorldAsset>()
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<Physics>()
        .init_resource::<sf_controller_bevy::Surfaces>()
        .init_resource::<Ends>()
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .add_plugins((SfActionPlugin::<Physics>::default(), ActionInputPlugin, SfCameraPlugin::<Physics>::default()))
        .insert_resource(rules_with_rigs(&clips.files, &[], Some(&sheet), &launchers));
    combat::add(&mut app, Some(sheet.clone()), &clips);
    for s in launchers {
        app.world_mut().resource_mut::<CombatData>().movesets.insert(s);
    }
    app.insert_resource(PlayerCombat { sheet: Some(sheet.clone()), classes });
    defense::systems(&mut app, DefenseRecords::new(db.clone(), EquipRules::from_db(&db), 1.0));
    app.insert_resource(Rpg::new(db.clone()).unwrap()).insert_resource(ItemRecords(db));
    mw_rpg_bevy::item_use::add(&mut app);
    super::pack::add(&mut app, &level);
    super::known::add(&mut app, &level);
    super::sparring_drinks::add(&mut app, &level);
    let kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    app.insert_resource(ActiveKit { scene: "level-archery".into(), kit }).add_plugins(ScenekitPlugin);
    app.add_systems(Update, |mut m: MessageReader<ProjectileEnded>, mut e: ResMut<Ends>| e.0.extend(m.read().map(|e| (e.hit, e.ended.at))));
    app.finish();
    app.cleanup();
    app.world_mut().write_message(SetTunable::new("mw.combat.ranged.enabled", "true".to_owned(), SetBy::Console));

    let start = level.cameras[0].eye;
    let stand = |at: Vec3, yaw: f32| ActionBody::new(Locomotion::new(WorldPos::from_f64(at.as_dvec3()), yaw), MoverParams::default(), WorldPos::ORIGIN);
    let who = |id| ActionCharacter::new(id, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let feet = Vec3::new(start.x, 0.0, start.z);
    let input = PlayerInput::new(PlayerId::new(0).unwrap());
    let body = app.world_mut().spawn((PlayerBody, who(PLAYER_CHARACTER), stand(feet, std::f32::consts::PI), input, Transform::IDENTITY)).id();
    let avatar = app.world_mut().spawn((PlayerAvatar, Character::record("NPC_", RecordId::new("player")), ChildOf(body))).id();
    let p = MoverParams::default();
    let fighter = mw_combat::fighter(CharacterId(7), &sheet, 100.0, 100.0, (p.radius, p.height), true);
    let near = level.spawn("near").expect("a first target").at;
    let near = app.world_mut().spawn((who(CharacterId(7)), stand(near, 0.0), Combatant::new(fighter), Transform::IDENTITY)).id();
    let camera = app.world_mut().spawn((PlayerCamera::new(body), Transform::default())).id();

    let setup = LevelSetup {
        level: Arc::new(level.clone()),
        worldspace: ws.clone(),
        actors: Arc::from(Vec::new()),
        placed: Vec::new(),
        solids: Vec::new(),
        texture_lab: None,
        rock_lab: None,
        camera: String::new(),
    };
    app.insert_resource(ActiveLevel(setup)).add_systems(Startup, super::spawn);
    app.update();
    let mut physics = app.world_mut().resource_mut::<Physics>();
    physics.worlds.set_active(Some(ws));
    physics.worlds.active_world_mut().expect("the level's bodies").refresh_queries();
    let mut range = Range { app, body, camera, near };
    range.look(level.cameras[0].target - start);
    // What is in the hands reaches the avatar; its model needs an install.
    let held = range.app.world().get::<EquippedHeld>(avatar).expect("the avatar holds what is equipped").0.clone();
    assert_eq!(held, [level.player_equipped[0].0.clone()]);
    let mut character = range.app.world_mut().get_mut::<Character>(avatar).unwrap();
    let Character::Record { state, .. } = &mut *character else { unreachable!() };
    let model = sf_vfs::VfsPath::new("a.nif").unwrap();
    state.held = Some(vec![HeldItem { item: RecordId::new(&held[0]), model, hand: Hand::Main, drawn: None, sheathed: None, light: None }]);
    range.ticks(3);
    *range.app.world_mut().get_mut::<Stance>(range.body).unwrap() = Stance::Drawn;
    range.ticks(30);
    range
}

impl Range {
    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    /// The player's camera along `to`, settled.
    fn look(&mut self, to: Vec3) {
        let to = to.normalize();
        self.app.world_mut().get_mut::<PlayerCamera>(self.camera).unwrap().set_look(Look::new(to.x.atan2(to.z), to.y.asin()));
        self.ticks(60);
    }

    /// A full draw, let go, to the end of the flight: whom it hit, and where.
    fn shoot(&mut self) -> (Option<Entity>, Vec3) {
        let press = |r: &mut Self, down: bool| {
            let mut input = r.app.world_mut().get_mut::<PlayerInput>(r.body).unwrap();
            if down { input.sampler.press(ActionClass::Light) } else { input.sampler.release(ActionClass::Light) }
        };
        press(self, true);
        self.ticks(A_FULL_DRAW);
        press(self, false);
        let flies = (0..30).any(|_| {
            self.ticks(1);
            self.app.world().resource::<ShotsInFlight>().len() == 1
        });
        assert!(flies, "the draw is offered and lets go");
        assert_eq!(self.app.world_mut().query::<&ArrowLook>().iter(self.app.world()).count(), 1, "and is drawn in the level");
        self.ticks(180);
        let ends = std::mem::take(&mut self.app.world_mut().resource_mut::<Ends>().0);
        assert_eq!(ends.len(), 1, "it ends within the level");
        (ends[0].0, WorldPos::ORIGIN.delta_f32(ends[0].1))
    }
}

/// The level's bow and arrows are equipped by the game's own rules, and there is a shot to draw.
#[test]
fn the_bow_and_its_arrows_are_equipped_and_the_draw_is_offered() {
    let range = range();
    let arrows = RecordId::new(&level().player_equipped[1].0);
    assert_eq!(range.app.world().get::<ReadiedShot>(range.body).expect("a shooter").ammo, Some(arrows));
    let world = range.app.world();
    let (kit, tunables, actions) = (&world.resource::<ActiveKit>().kit, world.resource::<sf_tunables_bevy::Tunables>(), world.resource::<sf_scenekit_bevy::KitActions>());
    kit.check_bindings(|t| tunables.id(t).is_some(), |a| actions.has(a)).expect("every row of the panel is bound");
}

/// From the start view, untouched, the arrow hits the first target; turned to the wall it ends there and hits nobody.
#[test]
fn from_the_start_view_the_arrow_hits_the_first_target_and_beside_it_the_wall() {
    let mut range = range();
    assert_eq!(range.shoot().0, Some(range.near));
    let level = level();
    let wall = level.objects.iter().find(|o| o.name.as_deref() == Some("wall")).expect("a wall").at;
    range.look(wall - level.spawn("start").expect("a start").at);
    let (hit, at) = range.shoot();
    assert!(hit.is_none() && (at - wall).z.abs() < 0.3 && at.y > 0.5, "{hit:?} at {at}");
}

/// The player starts on `start`, under the first camera, the targets are where the check says, and the scene has the switch on.
#[test]
fn the_scene_opens_the_range_with_the_bow_on() {
    let level = level();
    let (eye, start) = (level.cameras[0].eye, level.spawn("start").expect("a start").at);
    assert!((eye.x - start.x).abs() < 1e-3 && (eye.z - start.z).abs() < 1e-3);
    for (spawn, ahead) in [("near", 5.0), ("middle", 15.0), ("far", 40.0)] {
        assert!((start.z - level.spawn(spawn).expect(spawn).at.z - ahead).abs() < 1e-3, "{spawn}");
        assert!(level.actors.iter().any(|a| a.spawn == spawn), "{spawn} is somebody");
    }
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scenes.split("name: \"level-archery\"").nth(1).expect("the scene").split("name: \"").next().unwrap();
    assert!(scene.contains("level: \"archery\"") && scene.contains("\"mw.combat.ranged.enabled=true\"") && !scene.contains("camera:"));
}

/// Over the real install: bow, arrows, potion and targets are records of their kind.
#[test]
#[ignore = "real install: the level's record ids"]
fn real_install_the_ranges_ids_are_what_they_should_be() {
    let content = mw_testkit::vanilla().expect("a Morrowind install");
    let level = level();
    for ((id, _), kind) in level.player_equipped.iter().zip([WeaponType::MarksmanBow, WeaponType::Arrow]) {
        assert_eq!(content.db.get::<Weapon>(&RecordId::new(id)).unwrap_or_else(|| panic!("no {id}")).data.weapon_type, kind, "{id}");
    }
    for (id, _) in &level.player_items {
        assert!(content.db.get::<Alchemy>(&RecordId::new(id)).is_some(), "{id}");
    }
    for a in &level.actors {
        assert!(content.db.get::<Npc>(&RecordId::new(&a.id)).is_some(), "{}", a.id);
    }
}
