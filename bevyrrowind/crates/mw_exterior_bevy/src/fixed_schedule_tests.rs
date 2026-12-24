//! The game's fixed tick has an order: the people, the player, their fights, the navmesh links and the uses of things, added as
//! `exterior::run` adds them, over an empty bake and made-up records. The schedule is built, which finds a cycle; nothing runs.

use std::sync::Arc;

use bevy::ecs::schedule::Schedules;
use bevy::prelude::*;
use mw_rpg_bevy::effects::test_records::spell_db;
use sf_ai_bevy::link_cross::LinkQueue;
use sf_bake::{Manifest, Store};
use sf_tunables_bevy::TunablesPlugin;

#[test]
fn the_games_fixed_tick_has_no_cycle() {
    let dir = tempfile::tempdir().unwrap();
    let (store, manifest) = (Store::open(dir.path()).unwrap(), Manifest::default());
    let db = spell_db(&[("rat", 20)]);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), bevy::input::InputPlugin, bevy::state::app::StatesPlugin, TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_asset::<Shader>();
    crate::ai_ambient::add(&mut app, &db, None);
    crate::ai_schedules::add(&mut app, &db);
    crate::ai_places::add(&mut app, &db);
    mw_walkers_bevy::walkers::add(&mut app, db.clone(), store.clone(), manifest.clone(), true);
    mw_walkers_bevy::nav::add(&mut app, store.clone(), Arc::new(manifest.clone()), Some(&db));
    mw_walkers_bevy::physics::add(&mut app, store.clone(), manifest.clone(), false, Some(db.clone()));
    mw_rpg_bevy::stats::add(&mut app, Some(db.clone()));
    mw_player_bevy::add(&mut app, Some(db), true, mw_player_bevy::PlayerStart::default(), mw_player_bevy::PlayerClips::default());
    mw_interaction_bevy::add(&mut app, &store, &manifest);
    assert!(app.world().contains_resource::<LinkQueue>(), "the links are crossed here");
    let mut fixed = app.world_mut().resource_mut::<Schedules>().remove(FixedUpdate).expect("a fixed tick");
    fixed.initialize(app.world_mut()).unwrap_or_else(|e| panic!("{e:?}"));
    let systems = fixed.systems().expect("built").count();
    assert!(systems > 100, "{systems}");
}
