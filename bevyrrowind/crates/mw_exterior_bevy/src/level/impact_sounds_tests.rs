//! AU-9 (scene `level-impact-sounds`): what can be checked without a Morrowind install: the scene, its switch, its panel, and that
//! the level's own boxes, knocked over on real physics, sound as the game's records say. The sounds' files are the install's.

use std::sync::Arc;
use std::time::Duration;

use bevy::ecs::message::Messages;
use bevy::time::TimeUpdateStrategy;
use mw_world::item_surfaces::ItemSurface;
use sf_audio_bevy::sf_audio::{CueDef, IMPACT_ENABLED, ImpactMap, ImpactSounds, SoundFile};
use sf_audio_bevy::{AudioBank, AudioCues, AudioEvent, ContactAudio};
use sf_physics_bevy::{Physics, PhysicsBody, PhysicsEvents};
use sf_records::RecordId;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;

const LEVEL: &str = "impact-sounds";

/// The shipped level as the game spawns it, with the game's impact sounds; every one of them has a file.
fn room() -> App {
    let level = find(LEVEL).expect("the level loads").1;
    let ws = worldspace(LEVEL);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<Physics>()
        .init_resource::<PhysicsEvents>()
        .init_resource::<Surfaces>()
        .add_message::<sf_anim_bevy::AnimEvent>();
    let db = Arc::new(mw_mods::base_record_db());
    mw_audio_bevy::add(&mut app, Some(Arc::clone(&db)), &Arc::new(sf_vfs::Vfs::builder().build()));
    let cues: Vec<RecordId> = app.world().resource::<ContactAudio>().0.map.cues().into_iter().cloned().collect();
    assert!(!cues.is_empty(), "the game's records say how things sound");
    for cue in cues {
        let sounds = db.get::<CueDef>(&cue).map_or_else(|| vec![cue.clone()], |c| c.sounds.iter().map(|s| RecordId::new(s)).collect());
        for sound in sounds {
            let file = SoundFile { path: format!("{}.wav", sound.as_str()), volume: 1.0 };
            app.world_mut().resource_mut::<AudioBank>().0.0.insert(sound, file);
        }
    }
    let bank = app.world().resource::<AudioBank>().0.clone();
    app.world_mut().resource_mut::<AudioCues>().0.load(&db, &bank);
    let setup = LevelSetup {
        level: Arc::new(level),
        worldspace: ws.clone(),
        actors: Arc::from(Vec::new()),
        placed: Vec::new(),
        solids: Vec::new(),
        texture_lab: None,
        rock_lab: None,
        camera: String::new(),
    };
    app.insert_resource(ActiveLevel(setup)).add_systems(Startup, spawn);
    app.finish();
    app.cleanup();
    app.update();
    app.world_mut().resource_mut::<Physics>().worlds.set_active(Some(ws));
    app
}

fn prop(app: &mut App, name: &str) -> PhysicsBody {
    let mut props = app.world_mut().query_filtered::<(&Name, &PhysicsBody), With<LevelProp>>();
    props.iter(app.world()).find(|(n, _)| n.as_str() == name).expect(name).1.clone()
}

/// Shoves `body` off its plinth towards the player: what is heard in the next two seconds.
fn knock(app: &mut App, body: &PhysicsBody) -> Vec<String> {
    let ws = worldspace(LEVEL);
    app.world_mut().resource_mut::<Physics>().world_mut(&ws).expect("the level").set_velocity(body.id, Vec3::Z * 3.0, Vec3::ZERO);
    let mut heard = Vec::new();
    for _ in 0..120 {
        let events = {
            let mut physics = app.world_mut().resource_mut::<Physics>();
            let w = physics.world_mut(&ws).expect("the level");
            w.step();
            w.drain_events().collect()
        };
        app.world_mut().resource_mut::<PhysicsEvents>().0 = events;
        app.update();
        let told = app.world_mut().resource_mut::<Messages<AudioEvent>>().drain().collect::<Vec<_>>();
        heard.extend(told.into_iter().filter_map(|e| if let AudioEvent::Cue { cue, .. } = e { Some(cue.as_str().to_owned()) } else { None }));
    }
    heard
}

#[test]
fn a_level_prop_keeps_its_surface() {
    let mut app = room();
    for (name, surface) in [("wooden box", "wood"), ("metal box", "metal")] {
        let body = prop(&mut app, name);
        let id = app.world().resource::<Physics>().worlds.active_world().expect("the level").surface(body.id).expect("a body");
        assert_eq!(app.world().resource::<Surfaces>().0.name(id), surface, "{name}");
    }
}

#[test]
fn a_knocked_box_sounds_as_the_records_say() {
    let mut app = room();
    let [wood, metal] = ["wooden box", "metal box"].map(|name| prop(&mut app, name));
    assert_eq!(knock(&mut app, &wood), Vec::<String>::new(), "off");
    app.world_mut().write_message(SetTunable::new("audio.impact.enabled", "true", SetBy::Console));
    app.update();
    let heard = knock(&mut app, &metal);
    assert!(!heard.is_empty() && heard.iter().all(|c| c == "hit_metal_thing"), "{heard:?}");
    let heard = knock(&mut app, &wood);
    assert!(heard.iter().any(|c| c == "hit_wood") && heard.iter().all(|c| c == "hit_wood" || c == "slide_wood"), "{heard:?}");
}

#[test]
fn the_scene_turns_the_impacts_on_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-impact-sounds\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"impact-sounds\"") && scene.contains("\"audio.impact.enabled=true\"") && scene.contains("\"AU-9\""));
    assert!(!IMPACT_ENABLED.default_value(), "off without the game's own override");
    let kit: Kit = kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    kit.check_bindings(|t| catalog.id(t).is_some(), |_| false).expect("every row is a tunable of the catalog");
    let level = find(LEVEL).expect("the level loads").1;
    assert_eq!(level.spawn("start").expect("start").at.with_y(0.0), level.cameras[0].eye.with_y(0.0));
}

/// A surface the game's items or this level name without a sound of its own would pass for `default`: only a misspelt one does.
#[test]
fn every_surface_named_has_its_sound() {
    let db = mw_mods::base_record_db();
    let level = find(LEVEL).expect("the level loads").1;
    let items = db.iter::<ItemSurface>().map(|(_, s)| s.surface.clone());
    let named: Vec<String> = items.chain(level.objects.iter().filter_map(|o| o.surface.clone())).collect();
    assert!(named.len() > 2);
    let silent: Vec<&String> = named.iter().filter(|n| db.get::<ImpactSounds>(&RecordId::new(n)).is_none()).collect();
    assert!(silent.is_empty(), "{silent:?}");
    // The sounds are cues of ours or the inventory's drop sounds, ids the game already plays.
    let known = mw_base::GAME.text("records/inventory.ron").to_lowercase();
    for cue in ImpactMap::load(&db, |_| 0).cues() {
        assert!(db.get::<CueDef>(cue).is_some() || known.contains(&format!("\"{}\"", cue.as_str())), "{}", cue.as_str());
    }
}
