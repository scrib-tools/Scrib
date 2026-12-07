//! The gait lab's kit and its reachability (CONTRIBUTING "A check is proven reachable first"), what ANIM-20 asks:
//! - the kit loads, its rows are the lab's actions on Alt+5 and Alt+6, each press changes the scene line and answers;
//! - on the game's player (rules, mover, avatar feed, shipped graph) with the real takes cooked here the bake's way
//!   (never the shared bake cache): each pace reaches its gait's speed and plays its loop, and the switch changes the
//!   clip the animator plays at each pace, both ways (skips without the install or the library,
//!   `BEVYRROWIND_ANIM_SOURCES`);
//! - the old clips' products are found under the names the bake gives them.

use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use mw_anim::{Animation, rig};
use mw_bake::anim::{ActorAnimSet, HumanoidTarget, MwAnimRules, cook_library_clip};
use mw_graphs::{AnimSet, HUMANOID_SETS, Template};
use sf_action::{ActionState, CharacterId, CharacterParams, Command, RuleKey};
use sf_action_bevy::{ActionBody, ActionTick, SfActionPlugin};
use sf_anim::{LocalPose, Trs};
use sf_anim_bevy::{AnimLod, AnimTier, SfAnimPlugin};
use sf_anim_graph::steps::GraphRules;
use sf_controller::{GroundHit, GroundProbe, HeightSurface, Locomotion, ProbeQuery, TerrainProbe};
use sf_coords::WorldPos;
use sf_scenekit_bevy::{KitToast, ScenekitPlugin, press};
use sf_vfs::{Vfs, VfsPath};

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

fn insert_kit(app: &mut App) {
    let kit = crate::level::kit::find(LEVEL).expect("parses").expect("the gait lab has a kit");
    app.init_resource::<ButtonInput<KeyCode>>().insert_resource(ActiveKit { scene: "level-gait-lab".into(), kit }).add_plugins(ScenekitPlugin);
}

fn line(app: &App) -> String {
    app.world().resource::<ActiveKit>().kit.title.clone()
}

/// The kit's rows are the lab's actions on Alt+5 and Alt+6; a press steps its switch, the toast confirms it and the
/// scene line names the live set and pace. The level is flat ground and the player's start, nothing else.
#[test]
fn the_gait_lab_kit_names_the_live_set_and_pace() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    insert_kit(&mut app);
    add_from(&mut app, |_, _| Err("not here".into()));
    app.update();
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let actions = app.world().resource::<sf_scenekit_bevy::KitActions>();
    kit.check_bindings(|_| false, |a| actions.has(a)).expect("every row is an action");
    assert!(ACTIONS.iter().all(|a| actions.has(a)));
    assert_eq!(kit.quick_keys().iter().map(|(k, r)| (k.digit(), r.id().to_owned())).collect::<Vec<_>>(), [(5, "clips".to_owned()), (6, "pace".to_owned())]);
    assert_eq!(line(&app), "Gait lab: NEW clips, jog");
    for (row, want) in [
        ("clips", "Gait lab: OLD clips, jog"),
        ("pace", "Gait lab: OLD clips, sprint"),
        ("pace", "Gait lab: OLD clips, walk"),
        ("clips", "Gait lab: NEW clips, walk"),
        ("pace", "Gait lab: NEW clips, jog"),
    ] {
        let said = press(app.world_mut(), row, None).unwrap();
        assert!(!said.is_empty() && app.world().resource::<KitToast>().text == said, "{row}: the toast says {said:?}");
        app.update();
        assert_eq!(line(&app), want);
    }
    // Without the old clips the switch says so and stays on the new ones.
    app.world_mut().resource_mut::<GaitLab>().missing = Some("not baked".into());
    assert_eq!(press(app.world_mut(), "clips", None).unwrap(), "old clips not available: not baked");
    app.update();
    assert_eq!(line(&app), "Gait lab: NEW clips (old ones not baked), jog");

    let level = crate::level::find(LEVEL).expect("the gait lab level").1;
    assert_eq!((level.objects.len(), level.actors.len(), level.placed.len()), (1, 0, 0), "the floor only");
    assert!(level.spawns.iter().any(|s| s.name == "start"));
}

/// The old clips' product keys are the ones the bake names (`mw_bake` `library_keys` requests every manifest slot's
/// first candidate through the same rules), on the player's skeleton.
#[test]
fn the_old_clips_are_the_bakes_products() {
    let Some(real) = real() else { return };
    let skeleton = HUMANOID_SETS[0].skeleton;
    let mut rules = MwAnimRules::default();
    let manifest = SourcesManifest::builtin();
    rules.add_library(&AnimSources::new(manifest.clone(), ""));
    rules.add_skeleton(&ActorAnimSet { skeleton: skeleton.into(), humanoid: true, ..ActorAnimSet::default() }, &real.asset.skeleton);
    let key = |c: &Candidate| GraphRules::clip_product(&rules, "g", skeleton, &c.reference()).expect("a library product");
    for (gait, _) in gaits::SET {
        let new = &manifest.slots[&format!("loco.{gait}.cycle")].candidates[0];
        let old = &manifest.slots[&format!("loco.{BEFORE}.{gait}.cycle")].candidates[0];
        assert_eq!(before_key(old, &key(new)), Some(key(old)));
        assert_ne!(key(old), key(new));
    }
}

/// The player's animation with the real takes, cooked here; and the old set's clips by reference.
struct Real {
    asset: Arc<AnimAsset>,
    old: std::collections::HashMap<String, Clip>,
    target: HumanoidTarget,
}

fn real() -> Option<Real> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let read = |path: &str| vfs.read(&VfsPath::new(path).ok()?).ok();
    let hs = &HUMANOID_SETS[0];
    let skeleton = rig::skeleton(&mw_nif::load(&read(hs.skeleton).unwrap()).unwrap()).unwrap();
    let anims = hs
        .animations
        .iter()
        .filter_map(|a| Some(((*a).to_owned(), Animation::from_file(a, &read(a)?).unwrap())))
        .filter(|(_, a)| !a.text_keys.is_empty())
        .collect();
    let mut set = AnimSet::new(hs.name, skeleton, anims).with_humanoid_rig();
    let (manifest, library) = (SourcesManifest::builtin(), AnimSources::local());
    let target = HumanoidTarget::new(set.skeleton.clone()).unwrap();
    let cook = |name: &str| {
        let (slot, c) = (&manifest.slots[name], &manifest.slots[name].candidates[0]);
        let Some(path) = library.real_path(&AnimSources::virtual_path(&c.source, c.file.as_deref().unwrap())) else {
            eprintln!("{name}: take not in the library (BEVYRROWIND_ANIM_SOURCES); skipping");
            return None;
        };
        let mut clip = cook_library_clip(&c.source, &path, Some(&c.clip), &manifest.candidate_rules(slot, c), &target).unwrap();
        clip.name = c.reference();
        Some((c.reference(), clip))
    };
    let mut old = std::collections::HashMap::new();
    for (gait, _) in gaits::SET {
        let (reference, clip) = cook(&format!("loco.{gait}.cycle"))?;
        set.insert_cooked(reference, Arc::new(clip));
        old.extend([cook(&format!("loco.{BEFORE}.{gait}.cycle"))?]);
    }
    let graph = mw_graphs::validate(&mut set, Template::Humanoid).unwrap().graph;
    let clips = set.binding_clips(&graph).unwrap();
    let asset = AnimAsset::new(Arc::new(set.skeleton.clone()), Arc::new(graph), clips).expect("binds");
    Some(Real { asset: Arc::new(asset), old, target })
}

/// The game's player on flat ground in the lab, the stick held forward.
fn lab(real: &Real) -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, SfActionPlugin::<Flat>::default(), SfAnimPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Flat(TerrainProbe(Plane)))
        .insert_resource(mw_player_bevy::rules(&[], None))
        .add_systems(
            FixedUpdate,
            (|tick: Res<ActionTick>, mut c: Query<&mut ActionCharacter>| {
                c.iter_mut().for_each(|mut c| c.command = Command { stick: Vec2::Y, ..Command::empty(tick.0) });
            })
            .in_set(ActionSystems::Sample),
        );
    insert_kit(&mut app);
    let old = real.old.clone();
    add_from(&mut app, move |c, new| Ok((ProductKey::new(new.product.step.clone(), c.reference()), old[&c.reference()].clone())));
    mw_player_bevy::add_avatar_feed::<Flat>(&mut app);
    let animator = app.world_mut().spawn((Animator::new(Arc::clone(&real.asset)), AnimLod::forced(AnimTier::A0), Transform::default())).id();
    let params = mw_player_bevy::feel::mover_params();
    let measures = CharacterParams { gravity: params.gravity, height: params.height, radius: params.radius, ..CharacterParams::default() };
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    let player = app
        .world_mut()
        .spawn((
            PlayerBody,
            feed,
            ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), measures),
            ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), params, WorldPos::ORIGIN),
            Transform::default(),
        ))
        .id();
    (app, player, animator)
}

fn run(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

/// The gait lane playing: its clip slot in the player's graph, its weight and its time.
fn lane(a: &Animator) -> (usize, f32, f32) {
    let mut best = (0, 0.0, 0.0);
    for (i, node) in a.asset.graph.nodes.iter().enumerate() {
        let sf_anim_graph::NodeKind::Player(p) = &node.kind else { continue };
        let Some((lanes, w)) = a.instance.player(u32::try_from(i).unwrap()) else { continue };
        for (&slot, (time, lw)) in p.lanes.iter().zip(lanes) {
            if w * lw > best.1 {
                best = (usize::from(slot), w * lw, time);
            }
        }
    }
    best
}

/// The largest angle, degrees, between the drawn arms and `clip`'s at `t` (no op of the graph moves the arms here).
fn arms_off(real: &Real, a: &Animator, clip: &Clip, t: f32) -> f32 {
    use sf_character::HumanoidBone as B;
    let mut pose = LocalPose::rest(&real.asset.skeleton);
    clip.sample(t, &mut pose, None);
    let (want, drawn): (Vec<Trs>, Vec<Trs>) = (pose.to_vec(), a.output.pose.to_vec());
    [B::LeftUpperArm, B::RightUpperArm, B::LeftLowerArm, B::RightLowerArm]
        .iter()
        .map(|b| real.target.map.joint(*b).and_then(|n| real.asset.skeleton.find(n)).expect("the arms are mapped"))
        .map(|j| want[j].rotation.angle_between(drawn[j].rotation).to_degrees())
        .fold(0.0, f32::max)
}

/// ANIM-20 is reachable: at each pace the player moves at its gait's speed and the animator plays that gait's loop, of
/// the new set, then after Alt+5's press of the old one, then of the new one again.
#[test]
fn the_switch_changes_the_played_clip_and_each_pace_reaches_its_speed() {
    let Some(real) = real() else { return };
    let (mut app, player, animator) = lab(&real);
    run(&mut app, 2);
    assert_eq!(app.world().resource::<GaitLab>().missing, None);
    assert_eq!(real.asset.graph.styles, CompiledStyles::default(), "the shipped graph is untouched");
    let manifest = SourcesManifest::builtin();
    for (i, (pace, (gait, speed))) in Pace::ALL.into_iter().zip(gaits::SET).enumerate() {
        press(app.world_mut(), "pace", Some(KitValue::Index(i))).unwrap();
        assert_eq!(app.world().resource::<GaitLab>().pace, pace);
        for (set, style) in [("NEW", None), ("OLD", Some(BEFORE)), ("NEW", None)] {
            run(&mut app, 120);
            let shown = line(&app);
            assert_eq!(shown, format!("Gait lab: {set} clips, {gait}"));
            let velocity = app.world().get::<ActionBody>(player).unwrap().loco.motion.velocity;
            let a = app.world().get::<Animator>(animator).unwrap();
            let (slot, weight, time) = lane(a);
            let new = manifest.slots[&format!("loco.{gait}.cycle")].candidates[0].reference();
            assert_eq!(a.asset.graph.clips[slot].reference, new, "{gait}: its lane");
            let new_clip = a.asset.clips[slot].as_ref();
            let old_clip = &real.old[&manifest.slots[&format!("loco.{BEFORE}.{gait}.cycle")].candidates[0].reference()];
            let (to_new, to_old) = (arms_off(&real, a, new_clip, time), arms_off(&real, a, old_clip, time));
            println!("{shown}: {:.2} m/s, lane weight {weight:.3}, drawn arms off the new clip {to_new:.2}, the old {to_old:.2} deg", velocity.length());
            assert!((velocity.length() - speed).abs() < 0.05, "{gait}: {} m/s, not {speed}", velocity.length());
            assert!(weight > 0.95, "{gait}: one lane plays, weight {weight}");
            let (own, other) = if style.is_some() { (to_old, to_new) } else { (to_new, to_old) };
            assert!(own < 2.0 && other > 2.0 * own.max(1.0), "{shown}: {own} deg off its clip, {other} off the other set's");
            press(app.world_mut(), "clips", None).unwrap();
        }
        // Three presses from new: old. Back to new for the next pace.
        press(app.world_mut(), "clips", None).unwrap();
    }
}

/// The old arm is the old set: cooked here, it equals what the bake before 2026-12-07 wrote (read from the shared cache
/// while it still holds one of those: its gait products carry the old takes' names).
#[test]
#[ignore = "measurement: reads the shared bake cache, valid only while it holds a bake from before the new set"]
fn the_old_set_cooks_as_it_shipped() {
    let Some(real) = real() else { return };
    let (install, _) = mw_install::MorrowindInstall::detect(None).unwrap();
    let store = sf_bake::Store::open(mw_bake::default_cache_root().unwrap()).unwrap();
    let manifest = store.load_manifest(&mw_bake::profile_name(&install)).unwrap();
    let library = AnimLibrary::new(store, manifest);
    let graph = library.graph(Template::Humanoid.path(), HUMANOID_SETS[0].skeleton).unwrap();
    for (reference, clip) in &real.old {
        let Some(slot) = graph.clips.iter().find(|c| c.reference == *reference) else {
            println!("{reference}: not in the cached graph (baked with the new set)");
            continue;
        };
        let mut shipped = library.clip(&slot.product).unwrap();
        shipped.name.clone_from(&clip.name);
        println!("{reference}: same bytes as shipped: {}", shipped.to_bytes() == clip.to_bytes());
    }
}
