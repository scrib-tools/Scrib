//! RIDE-1 is reachable (scene `level-ride`): the shipped level, its ground as bodies, the shipped record and texts, the game's focus
//! ray, prompt and interact key, headless.

use std::time::Duration;

use bevy::app::FixedUpdate;
use bevy::ecs::system::RunSystemOnce;
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use mw_interaction_bevy::FurnitureDefs;
use mw_player_bevy::Focus;
use sf_action::{ActionClass, ActionState, BASE_RULES, CharacterId, CharacterParams, Command, Origin, RuleKey, RuleSetBuilder, SlotInfo, SlotTable};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, SfActionPlugin};
use sf_controller::{Locomotion, MoverParams};
use sf_level_bevy::place::LevelHost;
use sf_mount_bevy::MountPlugin;
use sf_mount_bevy::sf_mount::settings::MOUNTS_ENABLED;
use sf_physics_bevy::{Physics, PhysicsPlugin};
use sf_player_bevy::{ButtonEdges, InteractButtons};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_scenekit_bevy::{KitActions, ScenekitPlugin};
use sf_script_bevy::ScriptsPlugin;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_ui_bevy::UiLocalizer;
use sf_world_bevy::{ActiveWorldspace, WorldOverlay};

use super::super::ActiveLevel;
use super::super::aim_tests::{look, stand};
use super::*;

const LEVEL: &str = "ride";

/// The stick, in world axes, and the presses of the next tick.
#[derive(Resource, Default)]
struct Keys(Vec2, Vec<ActionClass>);

fn keys(mut keys: ResMut<Keys>, mut bodies: Query<&mut ActionCharacter>) {
    for mut c in &mut bodies {
        c.command = Command { stick: keys.0, ..Command::default() };
        for k in keys.1.drain(..) {
            c.command.buttons.pressed.insert(k);
        }
    }
}

fn frames(app: &mut App, n: usize) {
    (0..n).for_each(|_| app.update());
}

fn show() -> (App, Entity) {
    let level = crate::level::find(LEVEL).expect("the level loads").1;
    let ws = crate::level::worldspace(LEVEL);
    let mut app = App::new();
    app.add_plugins((TimePlugin, PhysicsPlugin::default(), TunablesPlugin, ScriptsPlugin, ScenekitPlugin))
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .init_resource::<WorldOverlay>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    let en: sf_ui::LanguageIdentifier = "en".parse().expect("a locale");
    let words = sf_ui::L10nSource { mod_id: "bevyrrowind".into(), locale: en.clone(), path: "en.ftl".into(), text: mw_base::GAME.text("l10n/en/bevyrrowind.ftl") };
    app.insert_resource(UiLocalizer(sf_ui::Localizer::build(&[en], &[words], false).0));
    mw_interaction_bevy::add_with_defs(&mut app, FurnitureDefs::default());
    let mut db = RecordDb::new();
    sf_interaction_bevy::sf_interaction::data::register_kinds(&mut db).expect("interaction kinds");
    let source = db.add_source("base", &[]);
    for file in ["records/interaction.ron", "records/mounts.ron"] {
        assert!(apply_record_file(&mut db, source, &mw_base::GAME.text(file), RecordFormat::Ron).expect(file).errors.is_empty());
    }
    mw_interaction_bevy::data::insert_records(&mut app, &db);

    let slots = ["loco.move", "air.fall"].into_iter().fold(SlotTable::new(), |t, s| t.with(s, SlotInfo::looping()));
    let slots = ["air.jump", "air.land.normal", "air.land.hard"].into_iter().fold(slots, |t, s| t.with(s, SlotInfo::once(0.3)));
    let mut rules = RuleSetBuilder::new();
    rules.add_ron(&Origin::Framework, &BASE_RULES);
    app.add_plugins((SfActionPlugin::<Physics>::default(), MountPlugin::<Physics>::default()))
        .insert_resource(ActionRules { rules: rules.build().expect("base rules"), slots: Box::new(slots) })
        .init_resource::<Keys>()
        .add_systems(FixedUpdate, keys.in_set(ActionSystems::Sample));
    add(&mut app, &level, &ws);
    let start = level.spawns[0].at;
    stand(&mut app, level);
    app.world_mut()
        .run_system_once(|mut host: LevelHost, level: Res<ActiveLevel>| {
            host.place_land(&level.0.level, &level.0.worldspace);
        })
        .expect("the land");
    app.world_mut().resource_mut::<Physics>().world_mut(&ws).expect("bodies").refresh_queries();
    spawn(app.world_mut());
    let body = ActionBody::new(Locomotion::new(WorldPos::from_f64(start.as_dvec3()), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let me = app.world_mut().spawn((PlayerBody, ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default()), body)).id();
    app.world_mut().write_message(SetTunable::new("mounts.enabled", "true", SetBy::Console));
    frames(&mut app, 10);
    (app, me)
}

fn feet(app: &App, me: Entity) -> Vec3 {
    app.world().get::<ActionBody>(me).expect("a body").loco.position.to_f64().as_vec3()
}

/// The mount the player rides, or the first of the file.
fn beast(app: &mut App) -> (Vec3, f32, Option<String>) {
    let id = app.world().resource::<Mounts>().0[0].3;
    let mut all = app.world_mut().query::<&Mount>();
    let m = all.iter(app.world()).find(|m| m.placement == id).expect("the first mount");
    (m.loco.position.to_f64().as_vec3(), m.speed(), m.gait().map(str::to_owned))
}

fn prompt(app: &App) -> Option<(String, String)> {
    let t = app.world().resource::<Focus>().target.as_ref()?;
    Some((t.verb.as_deref()?.to_owned(), t.name.clone()))
}

fn use_key(app: &mut App) {
    for edges in [ButtonEdges { down: true, pressed: true, released: false }, ButtonEdges { down: false, pressed: false, released: true }] {
        app.insert_resource(InteractButtons { use_btn: edges, ..InteractButtons::default() });
        app.update();
    }
    app.insert_resource(InteractButtons::default());
    frames(app, 90);
}

/// Goes towards (x, z) until `there`, at most a minute; `faster`: urged on once a second.
fn go(app: &mut App, to: Vec2, faster: bool, there: impl Fn(Vec3) -> bool) -> bool {
    for i in 0..3600 {
        let at = beast(app).0;
        if there(at) {
            return true;
        }
        let mut keys = app.world_mut().resource_mut::<Keys>();
        keys.0 = (to - at.xz()).normalize_or_zero();
        if faster && i % 60 == 0 {
            keys.1.push(ActionClass::Sprint);
        }
        app.update();
    }
    false
}

/// Looks at the first mount from where the player stands and gets on.
fn get_on(app: &mut App, me: Entity) {
    let eye = feet(app, me) + Vec3::Y * 1.7;
    let at = beast(app).0 + Vec3::Y * 1.2;
    look(app, eye, at);
    frames(app, 6);
    assert_eq!(prompt(app), Some(("Ride".into(), "Strider".into())));
    use_key(app);
    assert!(app.world().get::<Riding>(me).is_some(), "in the saddle");
    assert_eq!(prompt(app), None, "nothing to use up there, not even the mount");
}

#[test]
fn from_the_start_to_the_saddle_over_the_ditch_up_to_the_cliff_and_off() {
    let (mut app, me) = show();
    // On foot to the mount.
    app.world_mut().resource_mut::<Keys>().0 = Vec2::NEG_Y;
    frames(&mut app, 600);
    app.world_mut().resource_mut::<Keys>().0 = Vec2::ZERO;
    frames(&mut app, 30);
    let (at, ..) = beast(&mut app);
    if feet(&app, me).distance(at) > 2.5 {
        // It walked past: beside it, as a player would go back.
        app.world_mut().get_mut::<ActionBody>(me).expect("a body").loco.position = WorldPos::from_f64((at + Vec3::NEG_X * 1.4).as_dvec3());
        frames(&mut app, 5);
    }
    get_on(&mut app, me);

    // Alone it stops before the ditch; with a run-up and a jump it is over.
    assert!(!go(&mut app, Vec2::new(2.0, -60.0), true, |p| p.z < 0.5), "it does not go in: {:?}", beast(&mut app));
    assert!(go(&mut app, Vec2::new(2.0, 40.0), false, |p| p.z > 24.0), "back for a run-up: {:?} {:?}", beast(&mut app), app.world().get::<Riding>(me));
    assert!(go(&mut app, Vec2::new(2.0, -60.0), true, |p| p.z < 4.5));
    app.world_mut().resource_mut::<Keys>().1.push(ActionClass::Jump);
    assert!(go(&mut app, Vec2::new(2.0, -60.0), false, |p| p.z < -6.0), "over: {:?}", beast(&mut app));
    assert!((beast(&mut app).0.y - 2.0).abs() < 0.1);

    // Round the wide way to the ramp, up, and at the edge it stands.
    for to in [Vec2::new(32.0, -8.0), Vec2::new(32.0, 24.0), Vec2::new(45.0, 22.0)] {
        assert!(go(&mut app, to, false, |p| p.xz().distance(to) < 3.0), "{to}: {:?}", beast(&mut app));
    }
    assert!(go(&mut app, Vec2::new(45.0, -80.0), true, |p| p.y > 7.9), "up the ramp: {:?}", beast(&mut app));
    assert!(!go(&mut app, Vec2::new(45.0, -80.0), true, |p| p.y < 7.5), "not over the edge");
    let (at, speed, _) = beast(&mut app);
    assert!(at.z > -32.0 && at.z < -20.0 && speed < 0.3, "it stands before the edge: {at} {speed}");

    app.world_mut().resource_mut::<Keys>().0 = Vec2::ZERO;
    use_key(&mut app);
    frames(&mut app, 120);
    assert!(app.world().get::<Riding>(me).is_none(), "on foot");
    let stands = feet(&app, me);
    assert!((stands.y - 8.0).abs() < 0.1 && stands.distance(at) < 2.5, "beside it on the block: {stands} {at}");
    get_on(&mut app, me);
}

#[test]
fn the_scene_turns_them_on_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-ride\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"ride\"") && scene.contains("\"mounts.enabled=true\"") && scene.contains("\"RIDE-1\""));
    assert!(!MOUNTS_ENABLED.default_value(), "off in the game");
    let kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let (mut app, _) = show();
    crate::level::kit::add(&mut app, Some(LEVEL));
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["RIDE-1"]);
}

/// Off the mount, some way over the meadow, a whistle brings it; and the kinds' names and the player's lines have words.
#[test]
fn a_whistle_brings_it_over_the_meadow() {
    let (mut app, me) = show();
    let at = beast(&mut app).0;
    app.world_mut().get_mut::<ActionBody>(me).expect("a body").loco.position = WorldPos::from_f64((at + Vec3::NEG_X * 1.4).as_dvec3());
    frames(&mut app, 5);
    get_on(&mut app, me);
    use_key(&mut app);
    frames(&mut app, 120);
    assert!(app.world().get::<Riding>(me).is_none(), "on foot");
    app.world_mut().get_mut::<ActionBody>(me).expect("a body").loco.position = WorldPos::from_f64((at + Vec3::new(35.0, 0.0, 12.0)).as_dvec3());
    frames(&mut app, 5);
    app.world_mut().write_message(Whistle { rider: me });
    frames(&mut app, 1200);
    let (at, speed, _) = beast(&mut app);
    assert!(at.distance(feet(&app, me)) < 2.8 && speed < 0.05, "it waits beside them: {at} {}", feet(&app, me));
    let words = mw_base::GAME.text("l10n/en/bevyrrowind.ftl");
    for (stands, ..) in &app.world().resource::<Mounts>().0 {
        assert!(words.contains(&format!("object-mount-{} = ", stands.kind)), "{}", stands.kind);
    }
    for key in ["ride-no-room", "ride-no-mount", "ride-too-far", "ride-no-way"] {
        assert!(words.contains(&format!("\n{key} = ")), "{key}");
    }
}
