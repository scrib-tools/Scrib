//! `level-body-lab` is reachable (ANIM-23): the game's player gets onto every landing and platform and off it again, and each
//! switch of the scene's kit changes the drawn pose and nothing the player controls. The level's own colliders, the player's
//! bindings, rules and animation feed; the shipped humanoid graph's `FootPlacement` line on the fixture skeleton,
//! walking with bent knees (a straight leg has no length to give).

use sf_anim_bevy::{AnimLod, AnimTier, Animator, SfAnimPlugin};
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesPlugin, Value};
use sf_level::Level;

use super::*;
use crate::avatar::PlayerFeed;
use crate::tests::{Statics, action, app_on, mock, root};
use crate::tests_avatar::ik_asset_with;

const LEVEL: &str = include_str!("../../../levels/body-lab.ron");
const KIT: &str = include_str!("../../../levels/body-lab.kit.ron");

fn level() -> Level {
    Level::parse(LEVEL).expect("body-lab parses")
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

/// Up and down the ramp and the stairs with the kit's switches as `set` leaves them: the roots and the drawn hips.
fn tour(set: &[(&str, bool)]) -> (Vec<Vec3>, Vec<f32>) {
    #[derive(Resource, Default)]
    struct Hips(Vec<f32>);
    let graph = mw_base::GAME.text("animation/graphs/mw_humanoid.animgraph.ron");
    let op = graph.lines().map(str::trim).find(|l| l.starts_with("FootPlacement(")).expect("the humanoid places its feet");
    let asset = ik_asset_with(&op.trim_end_matches(',').replace("Rig(\"hips\")", "Joint(\"hips\")"), 0.5);
    let hips = asset.skeleton.find("hips").expect("hips");
    let level = level();
    let (mut app, player) = app_on(&level, 60, &mw_controls_bevy::keymap(), |app| {
        app.add_plugins((TunablesPlugin, SfAnimPlugin)).init_resource::<Hips>();
        mw_walkers_bevy::walkers::add_body_tunables(app);
        app.add_systems(PostUpdate, avatar::feed::<Statics>.in_set(sf_anim_bevy::AnimSystems::Probe)).add_systems(
            PostUpdate,
            (move |a: Single<&Animator>, mut h: ResMut<Hips>| h.0.push(a.output.model.translation(hips).y)).after(sf_anim_bevy::AnimSystems::Evaluate),
        );
    });
    let mut t = app.world_mut().resource_mut::<Tunables>();
    for (name, on) in set {
        let id = t.0.id(name).unwrap_or_else(|| panic!("{name} is registered"));
        t.0.set(id, Value::Bool(*on)).expect("a switch");
    }
    let animator = app.world_mut().spawn((Animator::new(asset), AnimLod::forced(AnimTier::A0), Transform::default())).id();
    let mut feed = PlayerFeed::default();
    feed.animator = Some(animator);
    app.world_mut().entity_mut(player).insert((PlayerBody, feed));
    let (ramp, stairs) = (Vec3::new(-12.0, 0.0, 3.0), Vec3::new(-5.0, 0.0, 1.0));
    let path = walk(&mut app, player, &[ramp, top(&level, "ramp-landing"), ramp, stairs, top(&level, "stairs-landing"), stairs], 40.0);
    let drawn = app.world().resource::<Hips>().0.clone();
    (path, drawn)
}

#[test]
fn each_switch_of_the_kit_changes_the_pose_and_not_the_path() {
    let switches: Vec<&str> = KIT.split("Toggle(").skip(1).filter_map(|r| r.split("tunable: \"").nth(1)?.split('"').next()).collect();
    assert!(switches.contains(&"anim.body.hips"), "{switches:?}");
    let off: Vec<(&str, bool)> = switches.iter().map(|s| (*s, false)).collect();
    let (path, still) = tour(&off);
    for s in &switches {
        let (on_path, on) = tour(&[&off[..], &[(*s, true)]].concat());
        assert_eq!(path, on_path, "{s}: the player goes the same way");
        let change = still.iter().zip(&on).map(|(a, b)| b - a).fold((0.0f32, 0.0f32), |m, d| (m.0.min(d), m.1.max(d)));
        println!("{s}: hips {:+.3} to {:+.3} m from off", change.0, change.1);
        assert!(on.iter().all(|h| h.is_finite()));
        assert!(change.1 - change.0 > 0.01, "{s} shows on the ramp or the stairs: {change:?}");
    }
}
