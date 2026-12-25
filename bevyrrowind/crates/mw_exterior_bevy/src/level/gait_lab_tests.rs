//! ANIM-20 reach: the scene is there, every row of its panel is bound and changes what it names, and on the game's player
//! (rules, mover) each pace gives its gait's command and speed on flat ground.

use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use mw_devtools_bevy::perf::tunables::catalog_store;
use sf_action::{ActionState, CharacterId, CharacterParams, Command, RuleKey};
use sf_action_bevy::{ActionBody, ActionTick, SfActionPlugin};
use sf_controller::{GroundHit, GroundProbe, HeightSurface, Locomotion, ProbeQuery, TerrainProbe};
use sf_coords::WorldPos;
use sf_scenekit_bevy::{ActiveKit, KitActions, ScenekitPlugin, press};
use sf_tunables_bevy::Tunables;

use super::*;

/// Flat ground at y = 0.
struct Plane;

impl HeightSurface for Plane {
    fn height(&self, _p: WorldPos) -> Option<f32> {
        Some(0.0)
    }
    fn normal(&self, _p: WorldPos) -> Option<Vec3> {
        Some(Vec3::Y)
    }
    fn raycast(&self, origin: WorldPos, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        let t = -WorldPos::ORIGIN.delta_f32(origin).y / dir.y;
        (dir.y.abs() > 1e-6 && (0.0..=max).contains(&t)).then_some((t, Vec3::Y))
    }
}

#[derive(Resource)]
struct Flat(TerrainProbe<Plane>);

impl GroundProbe for Flat {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        self.0.probe(queries, out);
    }
}

/// The lab with its kit and the game's tunables.
fn lab() -> App {
    let kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<ButtonInput<KeyCode>>()
        .insert_resource(ActiveKit { scene: "level-gait-lab".into(), kit })
        .add_plugins(ScenekitPlugin);
    app.insert_resource(Tunables(catalog_store().expect("the catalog")));
    add(&mut app, &crate::level::find(LEVEL).expect("the level loads").1);
    app
}

#[test]
fn the_gait_lab_panel_switches_the_moves_and_the_pace_without_keys() {
    let mut app = lab();
    app.update();
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let (tunables, actions) = (app.world().resource::<Tunables>(), app.world().resource::<KitActions>());
    kit.check_bindings(|t| tunables.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert!(kit.quick_keys().is_empty(), "the panel only");

    let on = |app: &App| {
        let t = app.world().resource::<Tunables>();
        t.flag(t.id("anim.gait.new_loops").expect("the switch"))
    };
    assert!(!on(&app), "off until the owner has judged");
    for (arm, want) in [(1, true), (0, false)] {
        press(app.world_mut(), "clips", Some(KitValue::Index(arm))).expect("the row takes its arm");
        assert_eq!(on(&app), want);
    }
    for (i, pace) in Pace::ALL.into_iter().enumerate() {
        press(app.world_mut(), "pace", Some(KitValue::Index(i))).expect("the row takes its option");
        assert_eq!(*app.world().resource::<Pace>(), pace);
    }

    let level = crate::level::find(LEVEL).expect("the level loads").1;
    assert_eq!((level.objects.len(), level.actors.len()), (1, 0), "the floor only");
    assert!(level.spawn("start").is_some());
    let scenes = mw_base::GAME.text("scenes.ron");
    assert!(scenes.contains("level: \"gait-lab\"") && scenes.contains("checks: [\"ANIM-20\"]"));
}

#[test]
fn each_pace_gives_its_command_and_its_speed_on_flat_ground() {
    let mut app = lab();
    app.add_plugins((TransformPlugin, SfActionPlugin::<Flat>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Flat(TerrainProbe(Plane)))
        .insert_resource(mw_player_bevy::rules(&[], None))
        // The keyboard: a full stick, no button.
        .add_systems(
            FixedUpdate,
            (|tick: Res<ActionTick>, mut c: Query<&mut ActionCharacter>| {
                c.iter_mut().for_each(|mut c| c.command = Command { stick: Vec2::Y, ..Command::empty(tick.0) });
            })
            .in_set(ActionSystems::Sample),
        );
    let params = mw_player_bevy::feel::mover_params();
    let measures = CharacterParams { gravity: params.gravity, height: params.height, radius: params.radius, ..CharacterParams::default() };
    let (threshold, gaits) = (measures.run_threshold, measures.gaits);
    let player = app
        .world_mut()
        .spawn((
            PlayerBody,
            ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), measures),
            ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), params, WorldPos::ORIGIN),
            Transform::default(),
        ))
        .id();
    for (i, want) in [gaits.walk.forward, gaits.run.forward, gaits.sprint.forward].into_iter().enumerate() {
        press(app.world_mut(), "pace", Some(KitValue::Index(i))).expect("the row takes its option");
        for _ in 0..180 {
            app.update();
        }
        let pace = Pace::ALL[i];
        let command = &app.world().get::<ActionCharacter>(player).expect("the player").command;
        assert_eq!(command.stick.length() < threshold, pace == Pace::Walk, "{pace:?}: {}", command.stick);
        assert_eq!(command.buttons.held.contains(ActionClass::Sprint), pace == Pace::Sprint, "{pace:?}");
        let speed = app.world().get::<ActionBody>(player).expect("the player").loco.motion.velocity.length();
        println!("{pace:?}: {speed:.2} m/s");
        // Sanity: the gait's own speed, not its neighbour's.
        assert!((speed - want).abs() < 0.1 * want, "{pace:?}: {speed} m/s, its gait goes {want}");
    }
}
