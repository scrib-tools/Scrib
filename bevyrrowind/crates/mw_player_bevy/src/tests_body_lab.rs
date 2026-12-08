//! `level-body-lab` is reachable (ANIM-23): the game's player gets onto every landing and platform and off it again, and each
//! switch of the scene's kit changes the drawn pose and nothing the player controls. The level's own colliders, the player's
//! bindings, rules and animation feed; the shipped humanoid graph's `BodySway` and `FootPlacement` on the fixture skeleton,
//! walking with bent knees (a straight leg has no length to give).

use sf_anim_bevy::{AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_camera::ViewChoice;
use sf_camera_bevy::{PlayerCamera, SfCameraPlugin};
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesPlugin, Value};
use sf_level::Level;

use super::*;
use crate::avatar::PlayerFeed;
use crate::tests::{Statics, action, app_on, mock, root};
use crate::tests_avatar::ik_asset_with;

/// `levels/<file>` of the checkout.
fn file(file: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../levels").join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn level() -> Level {
    Level::parse(&file("body-lab.ron")).expect("body-lab parses")
}

/// The top centre of the level's box `name`.
fn top(level: &Level, name: &str) -> Vec3 {
    let o = level.objects.iter().find(|o| o.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"));
    let height = o.mesh().positions.iter().map(|p| p[1]).fold(0.0, f32::max);
    o.at + Vec3::Y * height
}

/// Steers the player to each point of `way` in turn (the stick is world XZ); each frame's root, until the last point or `secs`.
fn walk(app: &mut App, player: Entity, way: &[Vec3], secs: f32) -> Vec<Vec3> {
    let stick = action(app, PlayerAction::Stick);
    let (mut at, mut path) = (0, Vec::new());
    #[allow(clippy::cast_precision_loss, reason = "a few hundred frames")]
    while at < way.len() && (path.len() as f32) < secs * 60.0 {
        let to = (way[at] - root(app, player)).xz();
        if to.length() < 0.4 {
            at += 1;
            continue;
        }
        mock(app, stick, to.normalize());
        app.update();
        path.push(root(app, player));
    }
    assert_eq!(at, way.len(), "stuck at {} on the way to {:?}", root(app, player), way.get(at));
    mock(app, stick, Vec2::ZERO);
    for _ in 0..90 {
        app.update();
        path.push(root(app, player));
    }
    path
}

#[test]
fn the_player_gets_onto_every_platform_and_off_it() {
    let level = level();
    for (name, foot) in [
        ("ramp-landing", Vec3::new(-12.0, 0.0, 3.0)),
        ("stairs-landing", Vec3::new(-5.0, 0.0, 1.0)),
        ("platform-1m", Vec3::new(7.0, 0.0, 7.0)),
        ("platform-2m", Vec3::new(7.0, 0.0, 7.0)),
        ("platform-4m", Vec3::new(7.0, 0.0, 7.0)),
    ] {
        let (mut app, player) = app_on(&level, 60, &mw_controls_bevy::keymap(), |_| {});
        let goal = top(&level, name);
        walk(&mut app, player, &[foot, goal], 20.0);
        let up = root(&app, player);
        assert!((up.y - goal.y).abs() < 0.05, "on {name} at {goal}: {up}");
        walk(&mut app, player, &[goal + Vec3::X * 4.0], 10.0);
        let down = root(&app, player);
        assert!(down.y.abs() < 0.05, "off {name}, back on the floor: {down}");
    }
}

/// The humanoid graph's op `name`, on the fixture skeleton.
fn shipped(name: &str) -> String {
    let graph = mw_base::GAME.text("animation/graphs/mw_humanoid.animgraph.ron");
    let op = &graph[graph.find(&format!("
    {name}(")).unwrap_or_else(|| panic!("the humanoid has no {name}")) + 1..];
    let mut depth = 0;
    let end = op.char_indices().find(|(_, c)| {
        depth += i32::from(*c == '(') - i32::from(*c == ')');
        *c == ')' && depth == 0
    });
    op[..=end.expect("a closed op").0].replace("Rig(", "Joint(")
}

/// The drawn hips, an update each.
#[derive(Resource, Default)]
struct Hips(Vec<Vec3>);

/// The level with the player's animation on it, `set` over the tunables.
fn stage(level: &Level, set: &[(&str, Value)], more: impl FnOnce(&mut App)) -> (App, Entity, Entity) {
    let asset = ik_asset_with(&format!("{}, {}", shipped("BodySway"), shipped("FootPlacement")), 0.5);
    let hips = asset.skeleton.find("hips").expect("hips");
    let (mut app, player) = app_on(level, 60, &mw_controls_bevy::keymap(), |app| {
        app.add_plugins((TunablesPlugin, SfAnimPlugin)).init_resource::<Hips>();
        mw_walkers_bevy::walkers::add_body_tunables(app);
        app.add_systems(PostUpdate, avatar::feed::<Statics>.in_set(sf_anim_bevy::AnimSystems::Probe)).add_systems(
            PostUpdate,
            (move |a: Single<&Animator>, mut h: ResMut<Hips>| h.0.push(a.output.model.translation(hips))).after(sf_anim_bevy::AnimSystems::Evaluate),
        );
        more(app);
    });
    let mut t = app.world_mut().resource_mut::<Tunables>();
    for (name, v) in set {
        let id = t.0.id(name).unwrap_or_else(|| panic!("{name} is registered"));
        t.0.set(id, v.clone()).expect("its kind of value");
    }
    let animator = app.world_mut().spawn((Animator::new(asset), AnimLod::forced(AnimTier::A0), Transform::default())).id();
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    app.world_mut().entity_mut(player).insert((PlayerBody, feed));
    (app, player, animator)
}

/// Up and down the ramp and the stairs with the tunables as `set` leaves them: the roots and the drawn hips.
fn tour(set: &[(&str, Value)]) -> (Vec<Vec3>, Vec<Vec3>) {
    let level = level();
    let (mut app, player, _) = stage(&level, set, |_| {});
    let (ramp, stairs) = (Vec3::new(-12.0, 0.0, 3.0), Vec3::new(-5.0, 0.0, 1.0));
    let path = walk(&mut app, player, &[ramp, top(&level, "ramp-landing"), ramp, stairs, top(&level, "stairs-landing"), stairs], 40.0);
    let drawn = app.world().resource::<Hips>().0.clone();
    (path, drawn)
}

/// The furthest the hips are apart in two tours, m.
fn apart(a: &[Vec3], b: &[Vec3]) -> f32 {
    assert!(a.iter().chain(b).all(|h| h.is_finite()) && a.len() == b.len());
    a.iter().zip(b).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max)
}

#[test]
fn each_switch_of_the_kit_changes_the_pose_and_not_the_path() {
    let kit = file("body-lab.kit.ron");
    let switches: Vec<&str> = kit.split("Toggle(").skip(1).filter_map(|r| r.split("tunable: \"").nth(1)?.split('"').next()).collect();
    assert!(switches.contains(&"anim.body.hips") && switches.contains(&"anim.body.lean"), "{switches:?}");
    let off: Vec<(&str, Value)> = switches.iter().map(|s| (*s, Value::Bool(false))).collect();
    let (path, still) = tour(&off);
    for s in &switches {
        let (on_path, on) = tour(&[&off[..], &[(*s, Value::Bool(true))]].concat());
        assert_eq!(path, on_path, "{s}: the player goes the same way");
        let change = apart(&still, &on);
        println!("{s}: hips up to {change:.3} m from off");
        assert!(change > 0.01, "{s} shows on the way: {change}");
    }
    // The strength of the lean: none at 0, more at 2.
    let lean = |scale: f64| tour(&[&off[..], &[("anim.body.lean", Value::Bool(true)), ("anim.body.lean_scale", Value::Float(scale))]].concat()).1;
    let (none, one, two) = (lean(0.0), lean(1.0), lean(2.0));
    assert!(apart(&still, &none) < 1e-6 && apart(&still, &two) > 1.1 * apart(&still, &one));
}

#[test]
fn in_first_person_the_players_body_does_not_lean() {
    let level = level();
    let (mut app, player, animator) = stage(&level, &[], |app| {
        app.add_plugins((AssetPlugin::default(), SfCameraPlugin::<Statics>::default()));
    });
    let cam = app.world_mut().spawn((PlayerCamera::new(player), Transform::default())).id();
    let sway = |app: &App| app.world().get::<Animator>(animator).expect("the animator").drive.sway;
    for (view, want) in [(ViewChoice::ThirdPerson, 1.0), (ViewChoice::FirstPerson, 0.0), (ViewChoice::ThirdPerson, 1.0)] {
        app.world_mut().get_mut::<PlayerCamera>(cam).expect("the camera").set_view(view);
        for _ in 0..3 {
            app.update();
        }
        assert!((sway(&app) - want).abs() < f32::EPSILON, "{view:?}: {}", sway(&app));
    }
}
