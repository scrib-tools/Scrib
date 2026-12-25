//! The level on the engine's host (`sf_level_bevy::place`): what is pushed moves, what is used is aimed at where it went.

use bevy::camera::visibility::RenderLayers;
use sf_level_bevy::place::LevelProp;
use sf_physics_bevy::{Physics, PhysicsBody};
use sf_sample::LampPlugin;
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry, dynamic_layer};

use super::*;

const WALK: KeyCode = KeyCode::CapsLock;

impl Run {
    /// The level's one prop: where it is drawn, and where its body is.
    fn prop(&mut self) -> (Vec3, Vec3) {
        let world = self.app.world_mut();
        let (drawn, body) = world.query_filtered::<(&GlobalTransform, &PhysicsBody), With<LevelProp>>().single(world).expect("one prop");
        let pose = world.resource::<Physics>().world(&body.worldspace).and_then(|w| w.pose(body.id)).expect("its body");
        (drawn.translation(), WorldPos::ORIGIN.delta_f32(pose.pos))
    }
}

/// A lamp on a box that slides: straight ahead of the spawn.
const PROP: &str = r#"(name: "more", shape: Box(size: (0.6, 0.8, 0.6)), at: (0.0, 0.0, 5.0), dynamic: Some(8.0), interact: Some("sample/lamp")),"#;

#[test]
fn a_pushed_prop_moves_and_is_used_where_it_went() {
    let mut run = Run::new(with_line(PROP));
    run.frames(120);
    let (_, before) = run.prop();
    assert!((before - Vec3::new(0.0, 0.4, 5.0)).length() < 0.05, "it stands at {before}");
    assert!(run.until(&[KeyCode::KeyW], 400, |r| r.feet().z < 3.0), "it stops the character at {}", run.feet());
    run.frames(120);
    let (drawn, body) = run.prop();
    println!("pushed from {before} to {body}, the character at {}", run.feet());
    assert!((body - before).length() > 1.0, "pushed, it stands at {body}");
    assert!((drawn - body).length() < 0.02, "it is drawn at {drawn}, its body is at {body}");
    // Where it stood at first is out of reach now.
    let reach = run.app.world().resource::<sf_sample::Feel>().use_reach;
    assert!((run.feet() - before).with_y(0.0).length() > reach, "too near where it was, {}", run.feet());
    assert!(run.prompt().is_some() || run.until(&[KeyCode::KeyW, WALK], 60, |r| r.prompt().is_some()), "no prompt at {}, it is at {body}", run.feet());
}

/// The level's objects of one colour share a material: a lamp that is turned on must not light up the other.
#[test]
fn two_lamps_of_one_colour_light_separately() {
    let text = BASE.text("assets/levels/start.ron");
    let lamp = text.lines().find(|l| l.contains("sample/lamp")).expect("the level has a lamp");
    let from = lamp.find("at: (").expect("it stands somewhere");
    let to = from + lamp[from..].find("),").expect("a place") + 2;
    let content = with_line(&format!("{}at: (0.0, 0.0, 5.0),{}", lamp[..from].replace("\"lamp\"", "\"more\""), &lamp[to..]));
    let mut run = Run::built(content, None, false, |app| {
        app.init_asset::<Mesh>().init_asset::<StandardMaterial>().add_plugins(LampPlugin);
    });
    run.frames(120);
    assert!(run.until(&[KeyCode::KeyW], 120, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
    let glowing = |run: &mut Run| {
        let world = run.app.world_mut();
        let mut lamps = world.query::<(&Name, &GlobalTransform, &MeshMaterial3d<StandardMaterial>)>();
        let materials = world.resource::<Assets<StandardMaterial>>();
        let mut all: Vec<_> = lamps.iter(world).filter(|(name, ..)| matches!(name.as_str(), "lamp" | "more")).map(|(_, at, m)| (at.translation().x, materials.get(&m.0).expect("a look").unlit)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|(_, on)| on).collect::<Vec<_>>()
    };
    assert_eq!(glowing(&mut run), [false, false]);
    run.tap(KeyCode::KeyE);
    assert_eq!(glowing(&mut run), [false, true]);
    let world = run.app.world_mut();
    let (at, layers) = world.query_filtered::<(&GlobalTransform, &RenderLayers), With<PointLight>>().single(world).expect("one light");
    assert!(at.translation().with_y(0.0).distance(Vec3::new(0.0, 0.0, 5.0)) < 0.01, "it shines at {}", at.translation());
    let ws = world.resource::<ActiveWorldspace>().0.clone().expect("a worldspace");
    let entry = world.resource::<WorldspaceRegistry>().get(&ws).expect("its root");
    assert!(layers.intersects(&RenderLayers::layer(0)) && layers.intersects(&dynamic_layer(entry.layer)), "it lights the characters and the level: {layers:?}");
    run.tap(KeyCode::KeyE);
    assert_eq!(glowing(&mut run), [false, false]);
    let world = run.app.world_mut();
    assert_eq!(world.query::<&PointLight>().iter(world).count(), 0);
}
