//! CB-26 is reachable (scene `level-archery`): the real level file, spawned the way the game spawns it, on real physics, with
//! the game's own pack, draw, aim and flight. No install: the weapons' records are made up under the level's ids,
//! their clips have a made-up length; [`real_install_the_ranges_ids_are_what_they_should_be`] checks the ids.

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
use mw_rpg_bevy::item_use::UseItemRequest;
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

/// The level's weapons and ammunition in its file's order: what is equipped, then the first of what is in the pack.
const KINDS: [WeaponType; 5] = [WeaponType::MarksmanBow, WeaponType::Arrow, WeaponType::MarksmanCrossbow, WeaponType::Bolt, WeaponType::MarksmanThrown];

fn weapons(level: &Level) -> impl Iterator<Item = (&str, WeaponType)> {
    level.player_equipped.iter().chain(&level.player_items).map(|(id, _)| id.as_str()).zip(KINDS)
}

#[derive(Resource, Default)]
struct Ends(Vec<(Option<Entity>, WorldPos)>);

struct Range {
    app: App,
    body: Entity,
    avatar: Entity,
    camera: Entity,
    near: Entity,
}

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

/// Made-up records of `weapons`, and how the game's shots fly.
pub(super) fn records<'a>(weapons: impl Iterator<Item = (&'a str, WeaponType)>) -> Arc<sf_records::RecordDb> {
    records_over(spell_db(&[("rat", 20)]), weapons)
}

/// [`records`] on top of `db`.
pub(super) fn records_over<'a>(db: Arc<sf_records::RecordDb>, weapons: impl Iterator<Item = (&'a str, WeaponType)>) -> Arc<sf_records::RecordDb> {
    let mut db = Arc::try_unwrap(db).unwrap_or_else(|_| panic!("one owner"));
    let src = db.add_source("archery", &[]);
    for (id, weapon_type) in weapons {
        let data = WeaponData { weapon_type, chop_min: 1, chop_max: 5, ..Default::default() };
        db.define(src, RecordId::new(id), Weapon { id: id.into(), mesh: "a.nif".into(), data, ..Default::default() }).unwrap();
    }
    let flights = sf_records::apply_record_file(&mut db, src, &mw_base::GAME.text("records/projectiles.ron"), RecordFormat::Ron).unwrap();
    assert!(flights.errors.is_empty(), "{:?}", flights.errors);
    Arc::new(db)
}

/// The level with the switch as the scene sets it, the player where the camera drops them, bow out, looking as it looks.
fn range() -> Range {
    let level = level();
    let mut app = game(&level, records(weapons(&level)));
    app.world_mut().write_message(SetTunable::new("combat.ranged.enabled", "true".to_owned(), SetBy::Console));
    let sheet = app.world().resource::<PlayerCombat>().sheet.clone().unwrap();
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

    open(&mut app, &level);
    let mut range = Range { app, body, avatar, camera, near };
    range.look(level.cameras[0].target - start);
    // What is in the hands reaches the avatar; its model needs an install.
    range.hold(&level.player_equipped[0].0);
    range.ticks(3);
    *range.app.world_mut().get_mut::<Stance>(range.body).unwrap() = Stance::Drawn;
    range.ticks(30);
    range
}

/// The game's combat, pack, shots and panel over `level`, not opened yet: who stands there comes first.
pub(super) fn game(level: &Level, db: Arc<sf_records::RecordDb>) -> App {
    game_with(level, db, |_| {})
}

/// [`game`] with what `more` adds before the plugins are finished.
pub(super) fn game_with(level: &Level, db: Arc<sf_records::RecordDb>, more: impl FnOnce(&mut App)) -> App {
    let ws = worldspace(&level.name);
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
        .init_resource::<sf_physics_bevy::PhysicsStreaming>()
        .init_resource::<sf_controller_bevy::Surfaces>()
        .init_resource::<Ends>()
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .add_plugins((SfActionPlugin::<Physics>::default(), ActionInputPlugin, SfCameraPlugin::<Physics>::default()))
        .insert_resource(rules_with_rigs(&clips.files, &[], Some(&sheet), &launchers));
    combat::add(&mut app, Some(sheet.clone()), &clips);
    for s in launchers {
        app.world_mut().resource_mut::<CombatData>().movesets.insert(s);
    }
    combat::load_class_tactics(&mut app, &classes, &clips.files);
    app.insert_resource(PlayerCombat { sheet: Some(sheet.clone()), classes });
    defense::systems(&mut app, DefenseRecords::new(db.clone(), EquipRules::from_db(&db), 1.0));
    app.insert_resource(Rpg::new(db.clone()).unwrap()).insert_resource(ItemRecords(db));
    mw_rpg_bevy::item_use::add(&mut app);
    super::pack::add(&mut app, level);
    super::known::add(&mut app, level);
    super::sparring_drinks::add(&mut app, level);
    let kit = crate::level::kit::find(&level.name).expect("the kit parses").expect("the level has a kit");
    app.insert_resource(ActiveKit { scene: format!("level-{}", level.name), kit }).add_plugins(ScenekitPlugin);
    app.add_systems(Update, |mut m: MessageReader<ProjectileEnded>, mut e: ResMut<Ends>| e.0.extend(m.read().map(|e| (e.hit, e.ended.at))));
    more(&mut app);
    app.finish();
    app.cleanup();
    app
}

/// `level` opens: spawned as the game spawns it, its bodies solid.
pub(super) fn open(app: &mut App, level: &Level) {
    let ws = worldspace(&level.name);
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
}

impl Range {
    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    /// The avatar holds `weapon` because it is equipped; its stand-in model with it.
    fn hold(&mut self, weapon: &str) {
        assert_eq!(self.app.world().get::<EquippedHeld>(self.avatar).expect("the avatar holds what is equipped").0, [weapon]);
        let mut character = self.app.world_mut().get_mut::<Character>(self.avatar).unwrap();
        let Character::Record { state, .. } = &mut *character else { unreachable!() };
        let model = sf_vfs::VfsPath::new("a.nif").unwrap();
        state.held = Some(vec![HeldItem { item: RecordId::new(weapon), model, hand: Hand::Main, drawn: None, sheathed: None, light: None }]);
    }

    /// `item` used in the inventory, as a click there does.
    fn pick(&mut self, item: &str) {
        let id = RecordId::new(item);
        let stack = self.app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks().iter().find(|s| s.item == id).unwrap_or_else(|| panic!("no {item} in the pack")).id;
        self.app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
        self.ticks(3);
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
    kit.check_options(|o| actions.has_options(o)).expect("and its choices offer something");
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

/// From the pack: the crossbow is offered no arrow, with the bolts it shoots; then the knives, which need nothing else. Each hits the
/// first target from the start view, and the bow does again after them.
#[test]
fn the_player_changes_to_the_crossbow_and_the_knives_and_each_hits() {
    let mut range = range();
    let level = level();
    let ids: Vec<&str> = weapons(&level).map(|(id, _)| id).collect();
    let [bow, arrows, crossbow, bolts, knives] = ids[..] else { panic!("{ids:?}") };
    let ready = |r: &Range| r.app.world().get::<ReadiedShot>(r.body).unwrap().ammo.clone();
    range.pick(crossbow);
    range.hold(crossbow);
    range.ticks(30);
    assert_eq!(ready(&range), None);
    for (pick, held, shoots) in [(bolts, crossbow, bolts), (knives, knives, knives), (bow, bow, arrows)] {
        range.pick(pick);
        if shoots == arrows {
            range.pick(arrows);
        }
        range.hold(held);
        range.ticks(30);
        assert_eq!(ready(&range), Some(RecordId::new(shoots)));
        assert_eq!(range.shoot().0, Some(range.near), "{shoots}");
    }
}

/// The panel's row offers the three weapons by name, shows the one in hand, and takes another with the ammunition it shoots.
#[test]
fn the_panel_changes_the_weapon_and_its_ammunition() {
    use sf_scenekit_bevy::sf_scenekit::KitValue;

    use crate::level::pack;
    let mut range = range();
    let level = level();
    let ids: Vec<&str> = weapons(&level).map(|(id, _)| id).collect();
    let [bow, arrows, crossbow, bolts, knives] = ids[..] else { panic!("{ids:?}") };
    let offered: Vec<String> = pack::weapons(range.app.world()).into_iter().map(|(_, name, _)| name).collect();
    assert_eq!(offered.iter().map(String::as_str).collect::<std::collections::BTreeSet<_>>(), [bow, crossbow, knives].into());
    for (weapon, shoots) in [(crossbow, bolts), (knives, knives), (bow, arrows)] {
        let i = offered.iter().position(|o| o == weapon).unwrap();
        pack::take(range.app.world_mut(), Some(KitValue::Index(i)));
        range.ticks(3);
        range.hold(weapon);
        range.ticks(30);
        assert_eq!(range.app.world().get::<ReadiedShot>(range.body).unwrap().ammo, Some(RecordId::new(shoots)));
        assert_eq!(pack::in_hand(range.app.world()), Some(KitValue::Index(i)));
    }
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
    assert!(scene.contains("level: \"archery\"") && scene.contains("\"combat.ranged.enabled=true\"") && scene.contains("\"combat.ranged.stick.bodies.enabled=true\"") && !scene.contains("camera:"));
}

/// Somebody of the level who is shot has the piece in them, to be found once they are dead. How it hangs: `mw_rpg_bevy` `shot_body_tests.rs`.
#[test]
fn a_body_of_the_range_keeps_the_arrow_until_it_is_dead() {
    use mw_rpg_bevy::shot_body::LODGED_BLOB;
    use sf_tunables_bevy::{SetBy, SetTunable};
    let mut range = range();
    range.app.init_resource::<sf_world_bevy::WorldOverlay>();
    for (id, value) in [("combat.ranged.stick.bodies.enabled", "true"), ("mw.combat.ranged.recover.body_mult", "4")] {
        range.app.world_mut().write_message(SetTunable::new(id, value, SetBy::Console));
    }
    range.ticks(2);
    // As `level::actors` spawns them.
    let place = sf_world::PlacementId(41);
    let id = RecordId::new(&level().actors.iter().find(|a| a.spawn == "near").expect("somebody").id);
    let who = (sf_character_bevy::CharacterPlacement(place), Character::record(mw_actors::NPC_KIND, id));
    range.app.world_mut().entity_mut(range.near).insert(who);
    let waits = |r: &Range| r.app.world().resource::<sf_world_bevy::WorldOverlay>().0.read().unwrap().state(place, LODGED_BLOB).is_some();
    assert_eq!(range.shoot().0, Some(range.near));
    assert!(waits(&range), "the hit was taken");
    range.app.world_mut().entity_mut(range.near).insert(mw_walkers_bevy::physics::Dead);
    range.ticks(1);
    let rpg = range.app.world().resource::<Rpg>();
    let store = rpg.state.inventories.get(&sf_rpg::ActorKey(place.0)).expect("its things");
    assert_eq!((store.loadout.count(&RecordId::new(&level().player_equipped[1].0)), waits(&range)), (1, false));
}

/// Things that can be taken, all of one light body.
struct Things;

impl sf_physics_bevy::ItemContent for Things {
    fn is_item(&self, _: &sf_world::Placement) -> bool {
        true
    }
    fn item_body(&self, _: &sf_world::WorldspaceId, _: &sf_world::Placement, _: f32) -> sf_physics_bevy::ItemBody {
        sf_physics_bevy::ItemBody { mass: Some(0.1), hold: false }
    }
}

/// What is shot has a body, 0.6 m long, its tip 0.5 m ahead of its origin, and lies in an overlay.
fn arrows_have_bodies(range: &mut Range) {
    use sf_physics_bevy::PhysicsBodySource;
    use sf_physics_bevy::sf_physics::cook::{FitSettings, fit_render};
    let points: Vec<Vec3> = (0..8).map(|i| Vec3::new([-0.02, 0.02][i & 1], [-0.02, 0.02][i >> 1 & 1], [-0.5, 0.1][i >> 2])).collect();
    let triangles =
        [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
    let shape = Arc::new(fit_render(&points, &triangles, &FitSettings::default()).unwrap());
    let loader = Arc::new(move |_: &str| Some(shape.clone()));
    range.app.init_resource::<sf_world_bevy::WorldOverlay>().insert_resource(PhysicsBodySource { loader, items: Arc::new(Things), supports: None });
}

/// The gate and the loose box left of the line of fire keep the arrow, which rides them; with the scene's switch off it falls.
#[test]
fn an_arrow_in_the_gate_or_the_box_goes_along() {
    use sf_physics_bevy::{ItemMotion, RIDES_STATE_OWNER, Ride, STATE_OWNER};
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scenes.split("name: \"level-archery\"").nth(1).expect("the scene").split("name: \"").next().unwrap();
    assert!(scene.contains("\"combat.ranged.stick.movers.enabled=true\""));
    let level = level();
    let index = |name: &str| level.objects.iter().position(|o| o.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("a {name}"));
    let gate = sf_level_bevy::points::points(&level).into_iter().find(|p| p.index == index("gate")).expect("the gate can be used").placement;
    let hosts = [("gate", 1.2, gate), ("box", 0.4, crate::level::prop_id(&crate::level::worldspace(LEVEL), index("box")))];
    let mut range = range();
    arrows_have_bodies(&mut range);
    for on in [true, false] {
        range.app.world_mut().write_message(SetTunable::new("combat.ranged.stick.movers.enabled", on.to_string(), SetBy::Console));
        for (name, up, host) in hosts {
            range.look(level.objects[index(name)].at + Vec3::Y * up - level.cameras[0].eye);
            let (hit, end) = range.shoot();
            assert!(hit.is_none(), "{name}: {hit:?} at {end}");
            let overlay = range.app.world().resource::<sf_world_bevy::WorldOverlay>().0.read().unwrap();
            let (id, _) = overlay.states_of("mw.shot").max_by_key(|(_, n)| u64::from_le_bytes((*n).try_into().unwrap())).expect("one lies");
            let rides = overlay.state(id, RIDES_STATE_OWNER).and_then(Ride::decode).map(|r| r.host);
            assert_eq!(rides, on.then_some(host), "{name}, {on}: ended at {end}");
            if name == "box" {
                assert_eq!(overlay.state(id, STATE_OWNER).and_then(ItemMotion::decode).is_none(), on, "it falls off what moves");
            }
        }
    }
}

/// The shipped arrow at the two walls the start sees side by side: in the wood it stays, off the stone it comes back towards the player and
/// falls. How it comes to rest: `mw_rpg_bevy` `shot_bounce_tests.rs`.
#[test]
fn the_wooden_wall_keeps_the_arrow_and_the_stone_one_turns_it_away() {
    use sf_physics_bevy::{ItemMotion, STATE_OWNER};
    use sf_world_bevy::WorldOverlay;
    let level = level();
    let wall = |surface: &str| {
        let of = |o: &&sf_level::Object| o.surface.as_deref() == Some(surface);
        level.objects.iter().find(of).unwrap_or_else(|| panic!("a wall of {surface}")).at
    };
    assert_eq!((wall("wood").z, wall("wood").y), (wall("stone").z, wall("stone").y), "side by side");
    let mut range = range();
    arrows_have_bodies(&mut range);
    let mut left = |surface: &str| {
        let at = wall(surface);
        range.look(at + Vec3::Y * 1.5 - level.cameras[0].eye);
        let (hit, end) = range.shoot();
        assert!(hit.is_none() && (end - at).x.abs() < 1.0 && (end - at).z.abs() < 0.3, "{surface}: {hit:?} at {end}");
        let overlay = range.app.world().resource::<WorldOverlay>().0.read().unwrap();
        let (id, _) = overlay.states_of("mw.shot").max_by_key(|(_, n)| u64::from_le_bytes((*n).try_into().unwrap())).expect("one lies");
        let pose = overlay.placed(id).unwrap().1.transform;
        let tip = WorldPos::ORIGIN.delta_f32(pose.pos) + pose.rotation * Vec3::NEG_Z * 0.5;
        (tip.z - end.z, overlay.state(id, STATE_OWNER).and_then(ItemMotion::decode))
    };
    let (deeper, motion) = left("wood");
    assert!(deeper < -0.05 && motion.is_none(), "it stays in the wood: {deeper} {motion:?}");
    let (deeper, motion) = left("stone");
    let motion = motion.expect("it moves");
    assert!(deeper > -1e-3 && !motion.asleep && motion.linear.z > 1.0 && motion.angular.length() > 1.0, "off the stone: {deeper} {motion:?}");
}

/// Over the real install: weapons, ammunition, potion and targets are records of their kind.
#[test]
#[ignore = "real install: the record ids of this level and of `archer`"]
fn real_install_the_ranges_ids_are_what_they_should_be() {
    let content = mw_testkit::vanilla().expect("a Morrowind install");
    let level = level();
    assert_eq!(weapons(&level).count(), KINDS.len());
    for (id, kind) in weapons(&level) {
        assert_eq!(content.db.get::<Weapon>(&RecordId::new(id)).unwrap_or_else(|| panic!("no {id}")).data.weapon_type, kind, "{id}");
    }
    for (id, _) in &level.player_items[KINDS.len() - level.player_equipped.len()..] {
        assert!(content.db.get::<Alchemy>(&RecordId::new(id)).is_some(), "{id}");
    }
    for (id, kind) in super::archer_tests::carried(&super::archer_tests::level()) {
        assert_eq!(content.db.get::<Weapon>(&RecordId::new(id)).unwrap_or_else(|| panic!("no {id}")).data.weapon_type, kind, "{id}");
    }
    for a in &level.actors {
        assert!(content.db.get::<Npc>(&RecordId::new(&a.id)).is_some(), "{}", a.id);
    }
}
