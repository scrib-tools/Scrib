//! FX-1 is reachable (scene `level-particles`): the real level and the shipped effect files, with the game's own effect plugin.
//! No window, no renderer, no install, so no shader ever gets ready here: every burst waits.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use mw_fx_bevy::GameFxPlugin;
use mw_mods::base_record_db;
use sf_fx_bevy::sf_fx::{FX_ENABLED, FX_HITS, FX_MAX_INSTANCES, FX_MAX_PARTICLES, FX_SPELLS, FX_USES, FX_WATER, KIND, Library};
use sf_records::{RecordFormat, apply_record_file};
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_scenekit_bevy::{KitActions, ScenekitPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world_bevy::WorldPosOf;
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;
use sf_world_bevy::big_space::prelude::FloatingOrigin;

use super::*;

const LEVEL: &str = "particles";
const HZ: f32 = 60.0;

#[derive(Resource, Default)]
struct Asked(Vec<PlayFx>);

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

pub(in crate::level) fn library(more: &str) -> Library {
    let mut db = base_record_db();
    if !more.is_empty() {
        let source = db.add_source("other", &[]);
        let applied = apply_record_file(&mut db, source, more, RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    }
    let mut library = Library::default();
    assert_eq!(library.refill(&db), Vec::<String>::new());
    library
}

/// The level's stands under the game's effects, the first camera looking on.
fn show(level: &Level) -> App {
    let ws = crate::level::worldspace(LEVEL);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), BigSpaceMinimalPlugins, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / HZ)))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_asset::<Shader>()
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<Asked>();
    add(&mut app, level, &ws);
    app.add_plugins(GameFxPlugin(Some(Arc::new(base_record_db())))).add_systems(Last, |mut m: MessageReader<FxRequest>, mut asked: ResMut<Asked>| {
        asked.0.extend(m.read().map(|r| match r {
            FxRequest::Play(p) => p.clone(),
            FxRequest::Stop(_) | FxRequest::Amount(..) => panic!("a round ends with its carriers"),
        }));
    });
    // Before the world is there, nothing stands anywhere.
    app.update();
    assert_eq!(stands(&mut app).len(), 0);
    let entry = WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    app.world_mut().spawn((FloatingOrigin, Camera3d::default(), to_grid(WorldPos::from_f64(level.cameras[0].eye.as_dvec3())), ChildOf(entry.root)));
    app.world_mut().write_message(SetTunable::new("fx.enabled", "true", SetBy::Console));
    app.update();
    app
}

/// The effects on stands, by id, and where each plays.
fn stands(app: &mut App) -> BTreeMap<String, Vec3> {
    let places = app.world().resource::<Rounds>().stands.clone();
    let all: Vec<EffectStand> = app.world_mut().query::<&EffectStand>().iter(app.world()).cloned().collect();
    let by_id: BTreeMap<String, Vec3> = all.iter().map(|s| (s.effect.as_str().to_owned(), places.place(s.index))).collect();
    assert_eq!(by_id.len(), all.len(), "one stand each");
    by_id
}

fn ids(library: &Library) -> BTreeSet<String> {
    library.iter().filter(|(_, e)| has_stand(e)).map(|(id, _)| id.as_str().to_owned()).collect()
}

/// Every file of `records/fx/` has a stand (but for what lands with the rain and flames that stand), in the first camera's picture and near enough for its effect to start.
#[test]
fn every_shipped_effect_is_on_a_stand() {
    let level = level();
    let mut app = show(&level);
    let library = library("");
    let stands = stands(&mut app);
    assert!(!library.is_empty());
    assert_eq!(stands.keys().cloned().collect::<BTreeSet<_>>(), ids(&library));
    let camera = &level.cameras[0];
    let view = Transform::from_translation(camera.eye).looking_at(camera.target, Vec3::Y);
    for (id, at) in &stands {
        let effect = library.get(&RecordId::new(id)).unwrap();
        for c in &level.cameras {
            assert!(c.eye.distance(*at) < effect.max_distance_m, "{id} from {}", c.name);
        }
        // 70 degrees high, 16:9 (`exterior::setup`).
        let seen = view.compute_affine().inverse().transform_point3(*at);
        let (high, wide) = (35.0_f32.to_radians().tan(), 35.0_f32.to_radians().tan() * 16.0 / 9.0);
        assert!(seen.z < 0.0 && (seen.y / seen.z).abs() < high && (seen.x / seen.z).abs() < wide, "{id} is out of the picture: {seen}");
    }
}

/// Each round asks for each effect once, over its own stand. What needs a way goes round, what never ends stops half way.
#[test]
fn each_effect_is_asked_for_again_and_again_over_its_stand() {
    let level = level();
    let mut app = show(&level);
    let (stands, library, plan) = (stands(&mut app), library(""), level.effects.clone().unwrap());
    let at = |app: &mut App, e: Entity| app.world_mut().run_system_cached_with(|In(e): In<Entity>, at: WorldPosOf| at.get(e), e).unwrap();
    let frame = |app: &mut App| {
        app.update();
        std::mem::take(&mut app.world_mut().resource_mut::<Asked>().0)
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let round = (plan.every_s * HZ).round() as usize;
    let mut asked = std::mem::take(&mut app.world_mut().resource_mut::<Asked>().0);
    for _ in 0..3 {
        assert_eq!(asked.iter().map(|p| p.effect.as_str().to_owned()).collect::<BTreeSet<_>>(), ids(&library), "all at once");
        assert_eq!(asked.len(), ids(&library).len(), "once each");
        let mut goers = 0;
        let follows: Vec<(PlayFx, Entity)> = asked.iter().map(|p| match p.at {
            FxPlace::Follow { entity, offset } if offset == Vec3::ZERO => (p.clone(), entity),
            other => panic!("{other:?}"),
        }).collect();
        for _ in 0..20 {
            for (play, carrier) in &follows {
                let (now, place) = (at(&mut app, *carrier).expect("carried"), WorldPos::from_f64(stands[play.effect.as_str()].as_dvec3()));
                let moved = place.delta_f32(now).length();
                if moves(library.get(&play.effect).unwrap()) {
                    assert!(moved <= 2.0 * plan.circle + 1e-3, "{moved} m from its stand");
                } else {
                    assert!(moved < 1e-3, "{} left its stand", play.effect.as_str());
                }
            }
            let before: Vec<_> = follows.iter().map(|(_, c)| at(&mut app, *c).unwrap()).collect();
            assert_eq!(frame(&mut app), Vec::new(), "not before the round is over");
            for ((play, carrier), before) in follows.iter().zip(before) {
                let way = before.delta_f32(at(&mut app, *carrier).unwrap()).length();
                if moves(library.get(&play.effect).unwrap()) {
                    assert!((way * HZ / plan.speed - 1.0).abs() < 0.02, "{} went {way} m in a frame", play.effect.as_str());
                    goers += 1;
                }
            }
        }
        assert!(goers > 0, "the shipped trails move");
        for _ in 20..round * 3 / 4 {
            assert_eq!(frame(&mut app), Vec::new());
        }
        for (play, carrier) in &follows {
            assert_eq!(at(&mut app, *carrier).is_some(), library.get(&play.effect).unwrap().ends(), "{}", play.effect.as_str());
        }
        asked = Vec::new();
        for _ in 0..round {
            asked = frame(&mut app);
            if !asked.is_empty() {
                break;
            }
        }
        assert!(follows.iter().all(|(_, c)| app.world().get_entity(*c).is_err()), "the old carriers are gone");
    }
}

/// While shaders compile nothing is born and every burst waits: rounds must not pile up over `fx.max_instances`.
#[test]
fn rounds_that_wait_for_their_shaders_do_not_pile_up() {
    let mut app = show(&level());
    let emitters: usize = library("").iter().filter(|(_, e)| has_stand(e)).map(|(_, e)| e.emitters.len()).sum();
    let mut most = 0;
    for _ in 0..1000 {
        app.update();
        most = most.max(app.world().resource::<FxStats>().running);
    }
    // Nothing here loads a picture: an emitter with one is dropped, sooner or later.
    let pictured: usize = library("").iter().filter(|(_, e)| has_stand(e)).map(|(_, e)| e.emitters.iter().filter(|e| e.texture.is_some()).count()).sum();
    assert!((emitters - pictured..=emitters).contains(&most), "one round's, all of them: {most} of {emitters}, {pictured} with a picture");
}

/// A picture that is not there would leave its emitter unseen.
#[test]
fn the_pictures_of_the_shipped_effects_are_shipped() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut seen = 0;
    for (id, effect) in library("").iter() {
        for picture in effect.emitters.iter().filter_map(|e| e.texture.as_deref()) {
            assert!(["superfargoth/base", "bevyrrowind/base"].iter().any(|base| root.join(base).join(picture).is_file()), "{}: no {picture}", id.as_str());
            seen += 1;
        }
    }
    assert!(seen > 0);
}

/// The game's budget of particles and the emitters the scene allows hold the shipped effects twice over (the round that ends and the one that starts, in one frame) and
/// whatever of the rounds before still lives; else stands would knock each other out.
#[test]
fn the_shipped_effects_fit_the_games_budget() {
    let every_s = level().effects.unwrap().every_s;
    let (mut instances, mut particles) = (0.0, 0.0);
    for (_, effect) in library("").iter().filter(|(_, e)| has_stand(e)) {
        for e in &effect.emitters {
            #[allow(clippy::cast_precision_loss)]
            let most = e.most() as f32;
            let rounds = 1.0 + (e.life_s.1 / every_s).ceil();
            instances += rounds;
            particles += rounds * most;
        }
    }
    println!("{instances} emitters, {particles} particles at most");
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scenes.split("name: \"level-particles\"").nth(1).expect("the scene").split("name: \"").next().unwrap();
    let set = scene.split('"').find_map(|s| s.strip_prefix("fx.max_instances=")).map(|n| n.parse().expect("a number"));
    #[allow(clippy::cast_precision_loss)]
    let (room, for_particles) = (set.unwrap_or(FX_MAX_INSTANCES.default_value()) as f32, FX_MAX_PARTICLES.default_value() as f32);
    assert!(instances <= room && particles <= for_particles, "{instances} emitters, {particles} particles: a longer `every_s` in the level, or more `fx.max_instances` in its scene's flags");
}

/// A new effect of a made-up name is one more stand, without a word in the level; gone from the files, its stand is gone too.
#[test]
fn one_more_file_is_one_more_stand() {
    let puff = format!("[define(kind: \"{KIND}\", id: \"made_up_puff\", value: (emitters: [(spawn: Rate(10.0), life_s: (0.5, 1.0), size_m: [(0.0, 0.1)], color: [(0.0, (1.0, 1.0, 1.0, 1.0))])]))]");
    let mut app = show(&level());
    let before = stands(&mut app);
    app.world_mut().resource_mut::<Asked>().0.clear();
    app.world_mut().resource_mut::<FxLibrary>().0 = library(&puff);
    app.update();
    let after = stands(&mut app);
    assert_eq!(after.len(), before.len() + 1);
    assert!(after.contains_key("made_up_puff"));
    let asked = std::mem::take(&mut app.world_mut().resource_mut::<Asked>().0);
    assert!(asked.iter().any(|p| p.effect.as_str() == "made_up_puff"), "it plays at once");
    app.world_mut().resource_mut::<FxLibrary>().0 = library("");
    app.update();
    assert_eq!(stands(&mut app), before);
}

#[test]
fn a_level_without_the_word_has_none() {
    let mut app = App::new();
    add(&mut app, &crate::level::find("spell-range").expect("another level").1, &crate::level::worldspace("spell-range"));
    assert!(!app.world().contains_resource::<Rounds>());
}

#[test]
fn the_scene_turns_the_effects_on_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-particles\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"particles\"") && scene.contains("\"fx.enabled=true\"") && scene.contains("\"FX-1\""));
    assert!(FX_ENABLED.default_value() && FX_HITS.default_value(), "the owner asked for the blows'");
    assert!([FX_SPELLS, FX_WATER, FX_USES].iter().all(|d| !d.default_value()), "nobody has seen the others");
    let kit: Kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = show(&level());
    app.add_plugins(ScenekitPlugin);
    crate::level::kit::add(&mut app, Some(LEVEL));
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert!(kit.quick_keys().is_empty());
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["FX-1"]);
}
