//! H2b: the map hold level's reachability (CONTRIBUTING "A check is proven reachable first"), what the owner's IN-MAP-hold
//! check asks. The level, its kit and its records; the panel's switch puts both sheets up before their bodies with the
//! palms at the two short edges, and off again. The bodies are the synthetic biped (its bones named in a hand frame of the
//! test's own over the shipped records), its arms solved by the graph's hand IK; the player's own hand feed is
//! `mw_player_bevy`'s (`tests_held.rs`). What it looks like, and the real body's reach, no test says.

use std::sync::Arc;
use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use mw_player_bevy::avatar::PlayerFeed;
use mw_walkers_bevy::held_host::{HeldDrawn, HeldHostSystems, joint_world};
use mw_walkers_bevy::walkers::Scripted;
use sf_anim::ClipRules;
use sf_anim::fixtures::{biped, gait};
use sf_anim::{CookSettings, cook_clip};
use sf_anim_bevy::{AnimAsset, AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_anim_graph::{CompileSource, compile_str};
use sf_bake::ProductKey;
use sf_controller::{CharacterFrame, MoverParams};
use sf_controller_bevy::Mover;
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::{InteractionPlugin, ObjectUseData, UseHands, rebuild_object_use_data};
use sf_physics_bevy::PhysicsPlugin;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_scenekit_bevy::{ActiveKit, KitActions, ScenekitPlugin, press};
use sf_sky_bevy::GameClock;
use sf_sky_bevy::sf_ids::GameInstant;
use sf_tunables_bevy::TunablesPlugin;

use super::*;
use crate::level::LevelSetup;
use crate::level::actors::ActorSetup;

const LEVEL: &str = "map-hold";
/// The biped's bones for the shipped records' humanoid.
const BONES: &str = r#"[define(kind: "sf.anim.hand_frame", id: "humanoid", value: (left_bone: "hand_l", right_bone: "hand_r",
    left: (t: (0.08, 0.0, 0.0)), right: (t: (-0.08, 0.0, 0.0)),
    points: { "mouth": (bone: "head", t: (0.0, 0.0, 0.1)), "chest": (bone: "chest", t: (0.0, 0.0, 0.0)) }))]"#;

fn level() -> Level {
    crate::level::find(LEVEL).expect("the map hold level").1
}

fn records(extra: &[&str]) -> RecordDb {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let shipped = mw_base::GAME.text("records/object_use.ron");
    for (name, text) in std::iter::once(("mw", shipped.as_str())).chain(extra.iter().map(|t| ("test", *t))) {
        let src = db.add_source(name, &[]);
        apply_record_file(&mut db, src, text, RecordFormat::Ron).expect("the records");
    }
    db
}

struct Clips(sf_anim::Clip);

impl CompileSource for Clips {
    fn clip(&mut self, reference: &str) -> Result<(ProductKey, sf_anim::Clip), String> {
        Ok((ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// The biped on a walk with the shipped graph's hand IK.
fn asset() -> Arc<AnimAsset> {
    let skeleton = biped();
    let src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let mut source = Clips(cook_clip(&skeleton, &src, &ClipRules::default(), &CookSettings::default()).unwrap());
    let ron = r#"(params: [(name: "hand_ik_l", kind: Float(0.0)), (name: "hand_ik_r", kind: Float(0.0))],
        nodes: {"walk": Clip(clip: "walk")}, layers: [(node: "walk")], procedural: [
            HandIk(upper: Joint("upperarm_l"), lower: Joint("forearm_l"), hand: Joint("hand_l"), target: "hand_l", weight: "hand_ik_l", max_lod: 0),
            HandIk(upper: Joint("upperarm_r"), lower: Joint("forearm_r"), hand: Joint("hand_r"), target: "hand_r", weight: "hand_ik_r", max_lod: 0),
        ])"#;
    let graph = compile_str("npc", ron, &skeleton, &mut source).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(source.0.clone())).collect();
    Arc::new(AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// The lab run: the app, its player and its NPC, each drawn by an animator of its own.
struct Run {
    app: App,
    bodies: [Entity; 2],
    sheets: [Entity; 2],
}

/// The level's kit on a player and an NPC at their spawns, with the level's own sheets.
fn run() -> Run {
    let level = level();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin, PhysicsPlugin::default(), SfAnimPlugin, InteractionPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(sf_world_bevy::ActiveWorldspace(Some(crate::level::worldspace(LEVEL))))
        .insert_resource(GameClock::new(GameInstant::from_minutes(12 * 60), 1.0))
        .init_resource::<ButtonInput<KeyCode>>();
    mw_walkers_bevy::walkers::add_held(&mut app);
    let kit = crate::level::kit::find(LEVEL).expect("parses").expect("a kit");
    app.insert_resource(ActiveKit { scene: "level-map-hold".into(), kit }).add_plugins(ScenekitPlugin);
    add(&mut app, &level);
    app.add_systems(PostUpdate, player_drawn.in_set(HeldHostSystems::Drawn));
    assert!(rebuild_object_use_data(app.world_mut(), &records(&[BONES]), &Vocabulary::default()));

    let spawn = |name: &str| level.spawn(name).expect("a spawn").clone();
    let mover = |s: &sf_level::Spawn| Mover::new(WorldPos::from_f64(s.at.as_dvec3()), s.yaw.to_radians() + std::f32::consts::PI, MoverParams::default(), WorldPos::ORIGIN);
    let mut body = |mut mover: Mover| {
        let animator = app.world_mut().spawn((Transform::default(), Animator::new(asset()), AnimLod::forced(AnimTier::A0))).id();
        mover.animator = Some(animator);
        (animator, mover)
    };
    let (animator, at) = body(mover(&spawn("start")));
    let (_, npc_at) = body(mover(&spawn("reader")));
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    let player = app.world_mut().spawn((PlayerBody, feed, at)).id();
    let npc = app.world_mut().spawn((LevelActor { index: 0 }, Scripted, npc_at)).id();
    let sheets = level
        .objects
        .iter()
        .filter_map(LevelHeld::of)
        .map(|h| app.world_mut().spawn((h, CellCoord::default(), Transform::default())).id())
        .collect::<Vec<_>>()
        .try_into()
        .expect("two sheets");
    let def = level.actors[0].clone();
    let actors = Arc::from(vec![ActorSetup { def, kind: "NPC_", placement: sf_world::PlacementId(1) }]);
    app.insert_resource(ActiveLevel(LevelSetup {
        worldspace: crate::level::worldspace(LEVEL),
        level: Arc::new(level),
        actors,
        placed: Vec::new(),
        solids: Vec::new(),
        texture_lab: None,
        rock_lab: None,
        camera: String::new(),
    }));
    app.update();
    Run { app, bodies: [player, npc], sheets }
}

/// The player's drawn body as `mw_player_bevy::held` writes it from its action body.
#[allow(clippy::type_complexity)]
fn player_drawn(mut commands: Commands, bodies: Query<(Entity, &Mover, &PlayerFeed), (With<PlayerBody>, With<HeldHost>)>) {
    for (e, mover, feed) in &bodies {
        let Some(animator) = feed.animator else { continue };
        commands.entity(e).insert(HeldDrawn { animator, frame: mover.drawn_frame(), scale: Vec3::ONE });
    }
}

impl Run {
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn frame(&self, body: usize) -> CharacterFrame {
        self.app.world().get::<Mover>(self.bodies[body]).unwrap().drawn_frame()
    }

    fn animator(&self, body: usize) -> &Animator {
        let world = self.app.world();
        world.get::<Animator>(world.get::<Mover>(self.bodies[body]).unwrap().animator.unwrap()).unwrap()
    }

    /// `sheet`'s point `local` (its own frame) in the world.
    fn on_sheet(&self, sheet: usize, local: Vec3) -> Vec3 {
        let world = self.app.world();
        let t = world.get::<Transform>(self.sheets[sheet]).unwrap();
        let cell = world.get::<CellCoord>(self.sheets[sheet]).unwrap();
        sf_world_bevy::from_grid(cell, &(*t * Transform::from_translation(local))).to_f64().as_vec3()
    }

    fn home(&self, sheet: usize) -> Vec3 {
        self.app.world().get::<LevelHeld>(self.sheets[sheet]).unwrap().home.pos.to_f64().as_vec3()
    }
}

#[test]
fn the_map_hold_level_its_kit_and_its_records_exist() {
    let level = level();
    let uses: Vec<LevelHeld> = level.objects.iter().filter_map(LevelHeld::of).collect();
    assert_eq!(uses.iter().map(|h| h.by.as_deref()).collect::<Vec<_>>(), [None, Some("reader")], "one for the player, one for the NPC");
    let mut app = App::new();
    app.add_message::<sf_interaction_bevy::ObjectUseChanged>();
    rebuild_object_use_data(app.world_mut(), &records(&[]), &Vocabulary::default());
    let data = app.world().resource::<ObjectUseData>();
    assert!(data.issues().is_empty(), "{:?}", data.issues());
    for h in &uses {
        assert!(data.get(&h.use_id).is_some(), "{}", h.use_id.as_str());
    }
    let mut app = App::new();
    add(&mut app, &level);
    let kit = crate::level::kit::find(LEVEL).expect("parses").expect("a kit");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert!(kit.quick_keys().is_empty(), "no key");
}

#[test]
fn the_switch_puts_each_sheet_into_both_hands_and_back() {
    let mut run = run();
    for i in 0..2 {
        assert!(run.on_sheet(i, Vec3::ZERO).distance(run.home(i)) < 1e-3, "on its table");
    }
    assert_eq!(press(run.app.world_mut(), HOLD, Some(KitValue::Bool(true))), Ok("Hold: 2".to_owned()));
    run.frames(90);
    assert!(held(run.app.world()));
    for (i, who) in ["player", "NPC"].into_iter().enumerate() {
        let (frame, hands) = (run.frame(i), run.app.world().get::<UseHands>(run.bodies[i]).unwrap_or_else(|| panic!("{who}: a use")));
        let ahead = frame.to_local(WorldPos::from_f64(run.on_sheet(i, Vec3::Y * 0.002).as_dvec3()));
        assert!(ahead.z > 0.2 && ahead.x.abs() < 0.05 && ahead.y > 0.9, "{who}: up before the body: {ahead}");
        // The sheet's left short edge (+x) in the left hand.
        let space = run.app.world().get::<UseSpace>(run.bodies[i]).unwrap();
        for (side, x, palm) in [(0, 0.3, 0.08), (1, -0.3, -0.08)] {
            let (target, weight) = hands.ik[side].unwrap_or_else(|| panic!("{who}: hand {side}"));
            assert!((weight - 1.0).abs() < 1e-3, "{who}: hand {side} at {weight}");
            let at = space.to_world(&target);
            let palm = at.pos.offset(at.rotation * Vec3::X * palm).to_f64().as_vec3();
            let gap = palm.distance(run.on_sheet(i, Vec3::new(x, 0.002, 0.0)));
            assert!(gap < 0.02, "{who}: palm {side} {gap} m from its edge");
        }
    }
    assert_eq!(press(run.app.world_mut(), HOLD, Some(KitValue::Bool(true))), Ok("Hold: 0".to_owned()), "held already");
    assert_eq!(press(run.app.world_mut(), HOLD, Some(KitValue::Bool(false))), Ok("Let go: 2".to_owned()));
    run.frames(120);
    assert!(!held(run.app.world()));
    for i in 0..2 {
        assert!(run.on_sheet(i, Vec3::ZERO).distance(run.home(i)) < 1e-3, "back on its table");
        let world = run.app.world();
        assert!(world.get::<UseHands>(run.bodies[i]).is_none() && !world.get::<HeldHost>(run.bodies[i]).unwrap().busy(), "nothing left on the body");
    }
    let a = run.animator(1);
    for name in ["hand_ik_l", "hand_ik_r"] {
        assert!(a.instance.params.get(a.param(name).unwrap())[0] < 1e-3, "the NPC's {name} is let go");
    }
    // And once more, as the owner will.
    assert_eq!(press(run.app.world_mut(), HOLD, Some(KitValue::Bool(true))), Ok("Hold: 2".to_owned()));
    run.frames(30);
    assert!(run.on_sheet(0, Vec3::ZERO).distance(run.home(0)) > 0.2 && run.on_sheet(1, Vec3::ZERO).distance(run.home(1)) > 0.2);
}

#[test]
#[ignore = "measurement: how far each arm reaches for the sheet, on the test's biped"]
fn how_far_the_arms_reach_for_the_sheet() {
    let mut run = run();
    press(run.app.world_mut(), HOLD, Some(KitValue::Bool(true))).unwrap();
    run.frames(90);
    let (a, frame) = (run.animator(1), run.frame(1));
    let space = run.app.world().get::<UseSpace>(run.bodies[1]).unwrap();
    let hands = run.app.world().get::<UseHands>(run.bodies[1]).unwrap();
    let at = |name: &str| joint_world(a, a.asset.skeleton.find(name).unwrap(), &frame, Vec3::ONE).unwrap().pos;
    for (side, s) in ["l", "r"].into_iter().enumerate() {
        let [upper, lower, hand] = ["upperarm", "forearm", "hand"].map(|j| at(&format!("{j}_{s}")));
        let arm = upper.delta_f32(lower).length() + lower.delta_f32(hand).length();
        let target = space.to_world(&hands.ik[side].unwrap().0).pos;
        println!(
            "hand_{s}: shoulder to target {:.3} m of an arm of {arm:.3} m ({:.0} %), the drawn hand misses it by {:.3} m",
            upper.delta_f32(target).length(),
            100.0 * upper.delta_f32(target).length() / arm,
            hand.delta_f32(target).length()
        );
    }
}

/// A body with something else in its hands (the map) keeps it: only the NPC takes its sheet.
#[test]
fn hands_that_hold_something_else_are_left_alone() {
    let mut run = run();
    let (player, other) = (run.bodies[0], run.app.world_mut().spawn_empty().id());
    let held = LevelHeld { by: None, ..run.app.world().get::<LevelHeld>(run.sheets[0]).unwrap().clone() };
    start(run.app.world_mut(), other, &held, player);
    run.frames(5);
    assert_eq!(press(run.app.world_mut(), HOLD, Some(KitValue::Bool(true))), Ok("Hold: 1".to_owned()));
    run.frames(5);
    assert!(run.app.world().get::<ActiveUse>(player).is_some_and(|u| u.prop == other));
}
