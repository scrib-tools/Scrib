//! HUM-1 is reachable (scene `level-human`): the real level and its own panel, with the game's own plugin. No window, no renderer, no
//! install, so nothing here says how it looks.

use std::sync::Arc;
use std::time::Duration;

use bevy::mesh::morph::MeshMorphWeights;
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use mw_fx_bevy::GameHumanPlugin;
use sf_human_bevy::sf_human::HUMAN_ENABLED;
use sf_human_bevy::{HumanBody, HumanStats};
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_scenekit_bevy::{KitActions, ScenekitPlugin, current, press};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;
use sf_world_bevy::big_space::prelude::{CellCoord, FloatingOrigin};

use super::*;

const LEVEL: &str = "human";

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

/// The framework's own files and over them the game's.
fn vfs() -> Arc<sf_vfs::Vfs> {
    let game = mw_base::GAME.dir().unwrap();
    let layer = |id: &str, dir| sf_vfs::DirSource::scan(id, dir).unwrap();
    Arc::new(sf_vfs::Vfs::builder().mount(layer("framework", game.join("../../superfargoth/base"))).mount(layer("game", game.to_path_buf())).build())
}

fn show(on: bool) -> App {
    show_with(on, vfs())
}

/// The scene's people and panel as `level::add` puts them in.
fn show_with(on: bool, vfs: Arc<sf_vfs::Vfs>) -> App {
    show_level(LEVEL, on, vfs)
}

fn show_level(name: &str, on: bool, vfs: Arc<sf_vfs::Vfs>) -> App {
    let (level, ws) = (crate::level::find(name).expect("the level loads").1, crate::level::worldspace(name));
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), BigSpaceMinimalPlugins, TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .add_plugins((GameHumanPlugin(Arc::clone(&vfs), None), ScenekitPlugin, sf_anim_bevy::SfAnimPlugin))
        .insert_resource(SharedVfs(vfs))
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 60.0)))
        .init_resource::<WorldspaceRegistry>();
    crate::level::kit::add(&mut app, Some(name));
    add(&mut app, &level, &ws);
    app.world_mut().run_system_cached(spawn).expect("it runs");
    let entry = WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    app.world_mut().spawn((FloatingOrigin, to_grid(WorldPos::from_f64(level.cameras[0].eye.as_dvec3())), ChildOf(entry.root)));
    if on {
        app.world_mut().write_message(SetTunable::new("character.human.enabled", "true", SetBy::Console));
    }
    app.update();
    app
}

/// Frames until `done`.
fn until(app: &mut App, what: &str, done: impl Fn(&mut World) -> bool) {
    for _ in 0..1000 {
        app.update();
        if done(app.world_mut()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("{what}");
}

fn first(world: &mut World) -> &HumanBody {
    world.query_filtered::<&HumanBody, With<Adjusted>>().single(world).expect("one person the panel changes")
}

/// Every person stands there in a figure with the weights and on the layer the level gives it.
#[test]
fn every_person_of_the_level_is_shown_as_the_file_says() {
    let mut app = show(true);
    let level = level();
    assert!(level.humans.len() >= 3);
    until(&mut app, "not all are shown", |w| w.query::<&HumanBody>().iter(w).filter(|b| b.shape().is_some()).count() == level.humans.len());
    let layer = RenderLayers::layer(app.world().resource::<WorldspaceRegistry>().get(&crate::level::worldspace(LEVEL)).unwrap().layer);
    let world = app.world_mut();
    let all: Vec<_> = world.query::<(&HumanBody, &Transform)>().iter(world).map(|(b, t)| (b.shape().unwrap().0.clone(), t.translation, b.meshes().collect::<Vec<_>>())).collect();
    for place in &level.humans {
        let (cell, at) = to_grid(WorldPos::from_f64(place.at.as_dvec3()));
        assert_eq!(cell, CellCoord::default(), "near the middle: the places compare as they are");
        let found = all.iter().filter(|(shape, there, _)| *shape == place.shape && there.distance(at.translation) < 1e-4).count();
        assert_eq!(found, 1, "{place:?}");
    }
    for mesh in all.iter().flat_map(|(_, _, meshes)| meshes) {
        assert_eq!(world.get::<RenderLayers>(*mesh), Some(&layer));
    }
}

#[test]
fn the_first_camera_has_everyone_whole_and_another_the_first_ones_head() {
    let level = level();
    // 70 degrees high, 16:9 (`exterior::setup`).
    let (high, wide) = (35.0_f32.to_radians().tan(), 35.0_f32.to_radians().tan() * 16.0 / 9.0);
    let sees = |c: &sf_level::CameraDef, at: Vec3| {
        let p = Transform::from_translation(c.eye).looking_at(c.target, Vec3::Y).compute_affine().inverse().transform_point3(at);
        p.z < 0.0 && (p.y / p.z).abs() < high && (p.x / p.z).abs() < wide
    };
    // The made-up body is 1.74 m high, its hands 0.7 m out; long legs add 0.2 m for each weight.
    for place in &level.humans {
        let top = 1.74 + 0.2 * place.shape.iter().find(|(n, _)| n == "legs").map_or(0.0, |(_, w)| *w);
        for corner in [Vec3::new(-0.7, 0.0, 0.0), Vec3::new(0.7, 0.0, 0.0), Vec3::new(-0.7, top, 0.0), Vec3::new(0.7, top, 0.0)] {
            assert!(sees(&level.cameras[0], place.at + corner), "{place:?}: {corner}");
        }
    }
    let head = level.humans[0].at + Vec3::Y * 1.6;
    let near = level.cameras.iter().find(|c| c.eye.distance(head) < 1.2).expect("a camera near the head");
    assert!(sees(near, head));
    assert!(near.eye.z > head.z, "from the front: the person faces +z");
}

/// Each slider of the panel, moved to its end: the first person's figure is shown with that weight, and its face moves.
#[test]
fn every_slider_reaches_the_person_who_is_shown() {
    let mut app = show(true);
    until(&mut app, "nobody is shown", |w| first(w).shape().is_some());
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let book = {
        use sf_human_bevy::sf_human::measures::{Book, apply_default_records, register_kinds};
        let mut db = sf_records::RecordDb::new();
        register_kinds(&mut db).unwrap();
        let source = db.add_source("framework", &[]);
        apply_default_records(&mut db, source).unwrap();
        Book::from_records(&db)
    };
    let for_the_real: Vec<&str> = kit.sections.iter().find(|s| s.name == "Converted body only").expect("its section").rows.iter().map(Row::id).collect();
    let mut moved = (0, 0);
    for row in kit.rows() {
        let (Row::Slider { max, .. }, Ok(Bind::Action(action))) = (row, row.bind()) else { continue };
        #[expect(clippy::cast_possible_truncation, reason = "a slider's number")]
        let weight = *max as f32;
        press(app.world_mut(), row.id(), Some(KitValue::Float(*max))).expect("it is bound");
        assert_eq!(current(app.world(), row), Some(KitValue::Float(f64::from(weight))), "the panel shows it");
        if let Some(name) = action.strip_prefix("human.shape.") {
            moved.0 += 1;
            until(&mut app, action, |w| first(w).shape().is_some_and(|s| s.get(name) == Some(weight)));
            // A slider people are fitted with, so it is there on a converted body too.
            assert!(book.sliders.contains_key(name), "{name}");
            let model = Arc::clone(first(app.world_mut()).model().unwrap());
            let known = model.shape(name).is_some() || model.mixes.iter().any(|m| m.name == name);
            assert_eq!(known, !for_the_real.contains(&row.id()), "{name}: a slider that does nothing here stands apart");
        } else if let Some(name) = action.strip_prefix("human.face.") {
            moved.1 += 1;
            assert!(first(app.world_mut()).live().any(|l| l == name), "{name} can move");
            until(&mut app, action, |w| {
                let meshes: Vec<Entity> = first(w).meshes().collect();
                meshes.iter().any(|m| matches!(w.get::<MeshMorphWeights>(*m), Some(MeshMorphWeights::Value { weights }) if weights.contains(&weight)))
            });
        }
    }
    assert_eq!(moved, (9, 1), "six for every body, three for a converted one; the mouth");
    // The others stay as the file has them.
    let world = app.world_mut();
    let mut others: Vec<_> = world.query_filtered::<(&Human, &Transform), Without<Adjusted>>().iter(world).map(|(h, at)| (at.translation.x, h.shape.0.clone())).collect();
    // A query has an order of its own; the level's is from left to right.
    others.sort_by(|a, b| a.0.total_cmp(&b.0));
    let others: Vec<_> = others.into_iter().map(|(_, shape)| shape).collect();
    assert_eq!(others, level().humans[1..].iter().map(|h| h.shape.clone()).collect::<Vec<_>>());
}

#[test]
fn the_scene_turns_it_on_and_every_row_is_bound_and_the_game_has_it_off() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-human\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"human\"") && scene.contains("\"character.human.enabled=true\"") && scene.contains("\"HUM-1\""));
    assert!(!HUMAN_ENABLED.default_value(), "off in the game");
    let kit: Kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = show(false);
    for _ in 0..30 {
        app.update();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(app.world().resource::<HumanStats>().made, 0, "off: nobody is built");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["HUM-2", "HUM-1"]);
}

/// HUM-2: each switch puts its garment on the first person or takes it off, and all three wear what the file says without a complaint.
#[test]
fn every_switch_of_the_clothes_reaches_the_figure() {
    let mut app = show(true);
    until(&mut app, "nobody is shown", |w| first(w).shape().is_some());
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let wardrobe = Arc::clone(app.world().resource::<HumanLibrary>().wardrobe());
    for worn in level().humans.iter().flat_map(|h| &h.worn) {
        assert!(wardrobe.garments.iter().any(|g| g.name == *worn), "{worn}");
    }
    let mut switches = 0;
    for row in kit.rows() {
        let Ok(Bind::Action(action)) = row.bind() else { continue };
        let Some(name) = action.strip_prefix(WEAR) else { continue };
        switches += 1;
        assert!(wardrobe.garments.iter().any(|g| g.name == name), "{name}");
        let Some(KitValue::Bool(before)) = current(app.world(), row) else { panic!("{name}: the panel shows it") };
        assert_eq!(before, level().humans[0].worn.iter().any(|w| w == name));
        let meshes = first(app.world_mut()).meshes().count();
        press(app.world_mut(), row.id(), None).expect("it is bound");
        assert_eq!(current(app.world(), row), Some(KitValue::Bool(!before)));
        let now = if before { meshes - 1 } else { meshes + 1 };
        until(&mut app, action, |w| first(w).meshes().count() == now);
    }
    assert_eq!(switches, 6);
}

#[test]
fn a_level_without_the_word_has_none() {
    let mut app = App::new();
    add(&mut app, &crate::level::find("spell-range").expect("another level").1, &crate::level::worldspace("spell-range"));
    assert!(!app.world().contains_resource::<People>());
}

/// Each person's lowest drawn point over the ground, and where its left foot is along its way, in metres of the world.
fn feet(world: &mut World) -> Vec<(f32, f32)> {
    use bevy::mesh::skinning::SkinnedMesh;
    let mut all: Vec<(Entity, bool, f32)> = world.query::<(Entity, &HumanBody, &Transform)>().iter(world).map(|(e, b, at)| (e, b.moved(), at.translation.x)).collect();
    // A query has an order of its own; the level's is from left to right.
    all.sort_by(|a, b| a.2.total_cmp(&b.2));
    let mut out = Vec::new();
    for (who, ..) in all.into_iter().filter(|(_, moved, _)| *moved) {
        let b = world.get::<HumanBody>(who).unwrap();
        let model = Arc::clone(b.model().unwrap());
        let person = sf_human_bevy::sf_human::evaluate(&model, b.shape().unwrap());
        let skin = world.get::<SkinnedMesh>(b.meshes().next().unwrap()).unwrap();
        let binds = world.resource::<Assets<SkinnedMeshInverseBindposes>>().get(&skin.inverse_bindposes).unwrap();
        // From the person's feet, so that no cell of the world matters.
        let from = world.get::<GlobalTransform>(who).unwrap().affine().inverse();
        let scale = world.get::<Transform>(who).unwrap().scale.y;
        let palette: Vec<Mat4> = skin.joints.iter().zip(binds.iter()).map(|(j, bind)| Mat4::from(from * world.get::<GlobalTransform>(*j).unwrap().affine()) * *bind).collect();
        let drawn = |(p, s): (&[f32; 3], &sf_model::SkinVertex)| (0..4).map(|i| palette[usize::from(s.joints[i])].transform_point3(Vec3::from(*p)) * s.weights[i]).sum::<Vec3>() * scale;
        let foot = model.groups.iter().find(|g| g.name == "left_leg").unwrap().vertices.iter().map(|&v| v as usize).min_by(|&a, &b| person.positions[a][1].total_cmp(&person.positions[b][1])).unwrap();
        out.push((person.positions.iter().zip(&model.skin).map(|v| drawn(v).y).fold(f32::INFINITY, f32::min), drawn((&person.positions[foot], &model.skin[foot])).z));
    }
    out
}

/// The clips that ship (Git LFS), on the skeleton that ships with them: no install.
#[test]
fn all_walk_on_the_ground_and_the_panel_makes_them_stand() {
    let mut app = show(true);
    let count = level().humans.len();
    let start = std::time::Instant::now();
    while feet(app.world_mut()).len() < count {
        assert!(start.elapsed().as_secs() < 120, "nobody walks: is bevyrrowind/assets/animation/quaternius a Git LFS pointer?");
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("everyone walks after {:.1} s", start.elapsed().as_secs_f32());
    // Over two strides: how high the lowest point is at its lowest and highest, and how far the foot goes.
    let watch = |app: &mut App| {
        let mut seen = vec![[f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY]; count];
        for _ in 0..150 {
            app.update();
            for (s, (low, z)) in seen.iter_mut().zip(feet(app.world_mut())) {
                *s = [s[0].min(low), s[1].max(low), s[2].min(z), s[3].max(z)];
            }
        }
        println!("lowest point from..to, foot from..to: {seen:.3?}");
        seen
    };
    for ([low, high, back, front], place) in watch(&mut app).into_iter().zip(level().humans) {
        // The made-up foot is one stiff block, so its tip dips where a toe would bend; `weight` makes that block longer.
        let dip = if place.shape.iter().any(|(n, _)| n == "weight") { 0.10 } else { 0.03 };
        assert!(low > -dip && high < 0.02, "on the ground: {low}..{high}");
        assert!(front - back > 0.3, "a stride: {back}..{front}");
    }
    let row = app.world().resource::<ActiveKit>().kit.rows().find(|r| r.id() == "does").cloned().expect("the row");
    let names = app.world().resource::<moves::Moves>().names.clone();
    press(app.world_mut(), row.id(), Some(KitValue::Index(names.iter().position(|n| n == "stand").unwrap()))).expect("it is bound");
    watch(&mut app);
    for [_, _, back, front] in watch(&mut app) {
        assert!(front - back < 0.05, "it stands: {back}..{front}");
    }
}

/// The file names a clip nobody has: the people stand there as they did, and the panel says why.
#[test]
fn without_their_clips_the_people_stand() {
    let game = mw_base::GAME.dir().unwrap();
    let text = mw_base::GAME.text("human/moves.ron").replace("Walk_Loop", "Zz_Loop");
    let framework = sf_vfs::DirSource::scan("framework", game.join("../../superfargoth/base")).unwrap();
    let mut app = show_with(true, Arc::new(sf_vfs::Vfs::builder().mount(framework).mount(sf_vfs::MemSource::new("a mod").with("human/moves.ron", text)).build()));
    let count = level().humans.len();
    until(&mut app, "not all are shown", |w| w.query::<&HumanBody>().iter(w).filter(|b| b.shape().is_some()).count() == count);
    for _ in 0..200 {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(feet(app.world_mut()).is_empty() && !app.world().contains_resource::<moves::Moves>());
}

/// HUM-3: everyone of the scene is of a people that is loaded, and the panel picks another people and another person for the first.
#[test]
fn the_peoples_of_their_scene_are_there_and_the_panel_picks_among_them() {
    const RACES_LEVEL: &str = "human-races";
    let mut app = show_level(RACES_LEVEL, true, vfs());
    let level = crate::level::find(RACES_LEVEL).unwrap().1;
    let known = races(app.world());
    let places: Vec<RaceMember> = level.humans.iter().map(|h| RaceMember { race: h.race.clone().expect("of a people"), person: h.person }).collect();
    assert!(places.iter().all(|m| known.contains(&m.race)), "{known:?}");
    until(&mut app, "not all are shown", |w| w.query::<&HumanBody>().iter(w).filter(|b| b.member().is_some()).count() == places.len());
    let world = app.world_mut();
    let shown: Vec<_> = world.query::<&HumanBody>().iter(world).filter_map(|b| b.member().cloned()).collect();
    assert!(places.iter().all(|m| shown.contains(m)));
    for body in world.query::<&HumanBody>().iter(world) {
        assert!(body.meshes().all(|m| {
            let mesh = &world.get::<Mesh3d>(m).unwrap().0;
            world.resource::<Assets<Mesh>>().get(mesh).unwrap().contains_attribute(Mesh::ATTRIBUTE_COLOR)
        }));
    }
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let row = |id: &str| kit.rows().find(|r| r.id() == id).expect("its row");
    let other = known.iter().position(|r| *r != places[0].race).expect("another people");
    press(app.world_mut(), "race", Some(KitValue::Index(other))).expect("it is bound");
    press(app.world_mut(), "person", Some(KitValue::Float(17.0))).expect("it is bound");
    assert_eq!(current(app.world(), row("race")), Some(KitValue::Index(other)), "the panel shows it");
    assert_eq!(current(app.world(), row("person")), Some(KitValue::Float(17.0)));
    let wanted = RaceMember { race: known[other].clone(), person: 17 };
    until(&mut app, "the first is another", |w| first(w).member() == Some(&wanted));
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
}
