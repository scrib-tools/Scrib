//! Many waters in one world (RF-6 slice 2b), through the host: solved, sampled, left and entered again.

use bevy_asset::{AssetApp, AssetPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_water::network::Area;
use sf_water::{WaterQuery, WaterWorld};

use super::*;

/// Three valleys side by side (along Z, parted by walls), each along X: a bowl, a river with a 5 m step, a closed hollow.
#[allow(clippy::cast_possible_truncation)] // a few valleys
fn land(p: DVec2) -> Option<f64> {
    let valley = ((p.y + 50.0) / 100.0).floor();
    let z = p.y - valley * 100.0;
    let side = (z.abs() - 4.0).max(0.0);
    (p.x > 0.0 && p.x < 100.0 && z.abs() < 48.0 && (0.0..3.0).contains(&valley)).then(|| match valley as i32 {
        0 => DVec2::new(p.x - 50.0, z).length_squared() / 100.0,
        1 => 20.0 - 0.01 * p.x - if p.x > 50.0 { 5.0 } else { 0.0 } + side,
        _ => 10.0 + DVec2::new(p.x - 50.0, z).length_squared() / 100.0,
    })
}

fn waters(id: &str, inflows: Vec<Inflow>, outlets: Vec<Outlet>, pools: Vec<Pool>) -> Waters {
    Waters { id: RecordId::new(id), worldspace: WorldspaceId::new("valleys"), ground: Arc::new(land), solids: None, inflows, outlets, pools, cell_m: Some(1.0), folder: None }
}

fn spring(x: f64, z: f64) -> Inflow {
    Inflow { area: Area::Disc { centre: DVec2::new(x, z), radius: 3.0 }, discharge: 2.0 }
}

#[test]
fn three_waters_of_one_land_are_solved_sampled_left_and_entered_again() {
    let ws = WorldspaceId::new("valleys");
    let mut app = App::new();
    app.add_plugins((bevy_app::TaskPoolPlugin::default(), AssetPlugin::default(), TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_resource::<WorldspaceRegistry>()
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .init_resource::<RestBodies>()
        .insert_resource(crate::water::Water { world: WaterWorld::new(), time: 0.0 });
    let drain = Outlet { area: Area::Band { from: DVec2::new(98.0, 80.0), to: DVec2::new(98.0, 120.0), half_width: 2.0 }, level: None };
    add(&mut app, waters("lake", vec![], vec![], vec![Pool { at: DVec2::new(50.0, 0.0), level: 4.0 }]));
    // Its second spring lies in the closed hollow: left out, the river runs all the same.
    add(&mut app, waters("river", vec![spring(5.0, 100.0), spring(50.0, 200.0)], vec![drain], vec![]));
    add(&mut app, waters("no way out", vec![spring(50.0, 200.0)], vec![], vec![]));
    WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    let done = |app: &App| app.world().resource::<WaterNetworks>().iter().all(|(_, s)| s.rest.is_some() || s.failed.is_some());
    let t = Instant::now();
    while !done(&app) {
        assert!(t.elapsed().as_secs() < 300, "still running");
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.update();
    let networks = app.world().resource::<WaterNetworks>();
    let of = |id: &str| networks.status(&RecordId::new(id)).expect("asked").clone();
    println!("{:.1} s; {:?}\n{:?}\n{:?}", t.elapsed().as_secs_f64(), of("lake"), of("river"), of("no way out"));
    assert!(of("lake").rest.is_some() && of("river").rest.is_some_and(|r| (r.inflow - 2.0).abs() < 1e-6) && of("no way out").failed.is_some());
    assert_eq!(networks.falls(&RecordId::new("river")).expect("at rest").falls.len(), 1);
    let sampled = |app: &App| {
        [(50.0, 0.0), (25.0, 100.0), (80.0, 100.0), (50.0, 200.0)].map(|(x, z)| app.world().resource::<crate::water::Water>().world.sample(&ws, WorldPos::from_f64(DVec3::new(x, 0.0, z))).map(|s| (s.body, s.height)))
    };
    let first = sampled(&app);
    println!("{first:?}");
    assert!(first[0].as_ref().is_some_and(|(id, h)| *id == RecordId::new("lake") && (h - 4.0).abs() < 1e-6));
    assert!(first[1..3].iter().all(|s| s.as_ref().is_some_and(|(id, _)| *id == RecordId::new("river"))) && first[3].is_none());
    // J5 amended (owner 2026-12-20): the solved networks are rest bodies of the water level map on both arms, with
    // their levels for the mirror plane; the arm sets only who draws them (their own tiles on `mesh`, the default).
    // The query answers the same either way.
    let rest = |app: &App| app.world().resource::<RestBodies>().bodies().iter().map(|b| (b.id.clone(), b.drawn)).collect::<Vec<_>>();
    let both = |drawn: bool| vec![("lake".to_string(), drawn), ("river".to_string(), drawn)];
    assert_eq!(rest(&app), both(true), "the mesh arm: in the map, drawn by their tiles");
    assert!(app.world().resource::<RestBodies>().bodies().iter().all(|b| b.levels.is_some()), "with their levels for the mirror plane");
    app.world_mut().write_message(SetTunable::new(DRAW.name(), "map", SetBy::Console));
    app.update();
    app.update();
    assert_eq!(rest(&app), both(false), "the map arm: the clipmap draws them");
    app.world_mut().write_message(SetTunable::new(DRAW.name(), "mesh", SetBy::Console));
    app.update();
    app.update();
    assert_eq!(rest(&app), both(true), "back on the mesh arm");
    assert_eq!(sampled(&app), first, "the query does not depend on the draw");
    let on_screen = |app: &mut App| {
        let world = app.world_mut();
        let water = world.query::<&NetworkView>().iter(world).filter(|v| v.0 == 0).count();
        (water, world.query_filtered::<(), With<NetworkSheet>>().iter(world).count(), world.query_filtered::<(), With<NetworkSpray>>().iter(world).count())
    };
    let before = on_screen(&mut app);
    assert!(before.0 > 2 && before.1 >= 1 && before.2 >= 1, "{before:?}");
    assert!(!app.world().resource::<sf_water_bevy::fall_foot::WaterFallFeet>().0.is_empty());
    // The false colours are made when asked for, once.
    let views = |app: &mut App| {
        let world = app.world_mut();
        let mut v: Vec<usize> = world.query::<&NetworkView>().iter(world).map(|v| v.0).collect();
        v.sort_unstable();
        let tiles = v.iter().filter(|k| **k == 0).count();
        assert_eq!(tiles, before.0, "the same tiles");
        v.drain(1..tiles);
        v
    };
    assert_eq!(views(&mut app), [0]);
    for name in ["current", "current", "water"] {
        app.world_mut().write_message(SetTunable::new(SHOW.name(), name, SetBy::Console));
        app.update();
        app.update();
        app.update();
        assert_eq!(views(&mut app), [0, 2, 2]);
    }
    // To the menu and back, as `teardown.rs` does it.
    let root = app.world().resource::<WorldspaceRegistry>().get(&ws).expect("entered").root;
    app.world_mut().despawn(root);
    app.insert_resource(WorldspaceRegistry::default());
    app.update();
    assert_eq!(on_screen(&mut app), (0, 0, 0));
    WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    app.update();
    app.update();
    assert_eq!((on_screen(&mut app), sampled(&app)), (before, first), "the same waters again");
    // Another place: its falls neither foam nor ring.
    app.insert_resource(ActiveWorldspace(Some(WorldspaceId::new("elsewhere"))));
    app.update();
    assert!(app.world().resource::<sf_water_bevy::fall_foot::WaterFallFeet>().0.is_empty());
}

/// J5: `water.network.draw` keeps the network's own `WaterMeshSurface` tiles on the `mesh` arm (the default,
/// owner 2026-12-20), hides them on the `map` arm (the water level map on the one clipmap draws them), and keeps
/// the falls' sheets on both; the false-colour views stay where they were.
#[test]
fn the_draw_switch_hides_the_network_meshes_on_the_map_arm_and_keeps_the_falls() {
    let mut app = App::new();
    app.add_plugins((bevy_app::TaskPoolPlugin::default(), AssetPlugin::default(), TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_resource::<WorldspaceRegistry>()
        .insert_resource(crate::water::Water { world: WaterWorld::new(), time: 0.0 });
    app.add_plugins(WaterNetworksPlugin);
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()));
    let look = sf_water_bevy::WaterLook::default();
    let tile = app.world_mut().spawn((NetworkView(0), WaterMeshSurface::sloping(mesh.clone(), look, Arc::new(WaterLevels::default())), Visibility::Inherited)).id();
    let sheet = app.world_mut().spawn((NetworkSheet, WaterMeshSurface::falling(mesh.clone(), look), Visibility::Inherited)).id();
    let painted = app.world_mut().spawn((NetworkView(1), Visibility::Hidden)).id();
    let vis = |app: &App, e: Entity| *app.world().get::<Visibility>(e).expect("visibility");
    app.update();
    assert_eq!(vis(&app, tile), Visibility::Inherited, "the mesh arm (the default) shows the network's tiles");
    assert_eq!(vis(&app, sheet), Visibility::Inherited, "falls keep their sheets on the mesh arm");
    assert_eq!(vis(&app, painted), Visibility::Hidden, "no false-colour view asked for");
    // The map arm: the network's own tiles hide, the falls stay.
    app.world_mut().write_message(SetTunable::new(DRAW.name(), "map", SetBy::Console));
    app.update();
    assert_eq!(vis(&app, tile), Visibility::Hidden, "the map arm draws no network mesh");
    assert_eq!(vis(&app, sheet), Visibility::Inherited, "falls keep their sheets on the map arm");
    // A false-colour view and the map arm: the painted mesh shows, the water tiles and sheets do not.
    app.world_mut().write_message(SetTunable::new(SHOW.name(), "level", SetBy::Console));
    app.update();
    app.update();
    assert_eq!(vis(&app, tile), Visibility::Hidden);
    assert_eq!(vis(&app, painted), Visibility::Inherited, "the false-colour view is drawn");
    assert_eq!(vis(&app, sheet), Visibility::Hidden, "a false-colour view hides the falling water");
}

/// The limit of the search reaches the solve.
#[test]
fn the_search_limit_is_wired() {
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    assert_eq!(settings(&mut app, None).search_cells, network::NETWORK_SEARCH_CELLS.default_value());
    app.world_mut().write_message(SetTunable::new("water.network.search_cells", "50000", SetBy::Console));
    app.update();
    assert_eq!(settings(&mut app, None).search_cells, 50_000);
    app.world_mut().write_message(SetTunable::new("water.network.tile_m", "32", SetBy::Console));
    assert_eq!(tile_side(&mut app).to_bits(), 64.0_f32.to_bits());
    app.update();
    assert_eq!(tile_side(&mut app).to_bits(), 32.0_f32.to_bits());
}

/// What many waters cost: one question and one foam map with 1 and with 100 networks; what a water's arrival costs the main thread.
#[test]
#[ignore = "measurement: minutes not needed, seconds; run by name"]
#[allow(clippy::cast_precision_loss)] // counts
fn measure_many_waters() {
    let ground: GroundFn = Arc::new(|p: DVec2| (p.length() < 60.0).then(|| p.length_squared() / 400.0));
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    let (set, sheet) = (NetworkSettings { cell_m: 0.5, coarser: 0, ..settings(&mut app, None) }, sheet_settings(&mut app));
    let pool = Waters { ground, pools: vec![Pool { at: DVec2::ZERO, level: 5.0 }], ..waters("a", vec![], vec![], vec![]) };
    let done = solve(&pool, &set, &sheet, 64.0).expect("a lake");
    let least = |f: &mut dyn FnMut()| (0..20).map(|_| { let t = Instant::now(); f(); t.elapsed().as_secs_f64() * 1e3 }).fold(f64::MAX, f64::min);
    let mut assets = Assets::<Mesh>::default();
    let before = least(&mut || {
        let mut m = gpu_mesh(&done.mesh);
        m.insert_attribute(sf_water_bevy::mesh::ATTRIBUTE_WATER_FLOW, done.mesh.current.clone());
        assets.add(m);
        for k in 0..3 {
            let values = quantity(&done.mesh, k);
            let mut m = gpu_mesh(&done.mesh);
            m.insert_attribute(Mesh::ATTRIBUTE_COLOR, paint(&values, range(&values, k == 0)));
            assets.add(m);
        }
    });
    let mut ready: Vec<Mesh> = (0..20).flat_map(|_| done.drawn.clone()).collect();
    let after = least(&mut || { assets.add(ready.pop().expect("one a round")); });
    println!("meshes of a water of {} cells, main thread: {before:.3} ms before, {after:.4} ms now", done.network.cells().count());
    for count in [1_usize, 100] {
        // A row of copies of one place: all in the index, one under the question.
        let mut ws = WorldspaceWater::new(Vec::new());
        for k in 0..count {
            let body = WaterBody { id: RecordId::new(&format!("w{k:03}")), worldspace: WorldspaceId::new("w"), kind: WaterKind::River, shape: WaterShape::Bounds, level: 0.0, priority: 0, optics: None, waves: WaveTerms::for_kind(WaterKind::River), flow: None };
            let at = DVec2::new(200.0 * k as f64, 0.0);
            let ground = move |p: DVec2| ((p - at).length() < 60.0).then(|| (p - at).length_squared() / 400.0);
            let network = Network::solve(&NetworkInput { ground: &ground, inflows: &[], outlets: &[], pools: &[Pool { at, level: 5.0 }] }, &NetworkSettings { cell_m: 2.0, ..set }).expect("a lake");
            ws.add_network(body, Arc::new(network));
        }
        let mut world = WaterWorld::new();
        world.insert(WorldspaceId::new("w"), ws);
        let id = WorldspaceId::new("w");
        let asked = least(&mut || for k in 0..10_000 { std::hint::black_box(world.sample(&id, WorldPos::from_f64(DVec3::new(f64::from(k % 100) * 0.3, 0.0, 1.0)))); });
        let cover = world.get(&id).expect("there").cover();
        let map = least(&mut || { std::hint::black_box(cover.map(sf_water::Window::around(DVec2::ZERO, 0.5, 320), 1.0)); });
        println!("{count} networks: {:.0} ns a question, {map:.2} ms a foam map of 320 x 320 at 0.5 m", asked * 100.0);
    }
}

/// A mod's lines for the running waters are read while the water is built, before any schedule ran: the switch, and the
/// settings a kept water is compared with.
#[test]
fn a_mods_lines_reach_the_running_waters_as_they_are_built() {
    use sf_tunables_bevy::sf_tunables::presets::{RecordValue, TunableRecord, apply_mod_values};
    let tmp = std::env::temp_dir().join(format!("bevyrrowind-running-waters-{}", std::process::id()));
    let mut lake = waters("lake", vec![], vec![], vec![Pool { at: DVec2::new(50.0, 0.0), level: 4.0 }]);
    lake.folder = Some(tmp.clone());
    let mut defaults = App::new();
    let baked = NetworkSettings { search_cells: 50_000, ..settings(&mut defaults, None) };
    assert!(solve_or_load(&job(&lake, baked), &tmp).network.is_ok());
    let runs = |world: bool| {
        let line = |value| TunableRecord { value, source: String::new(), at: String::new() };
        let (cells, world) = (line(RecordValue::Int(50_000)), line(RecordValue::Bool(world)));
        let mut app = App::new();
        app.add_plugins((bevy_app::TaskPoolPlugin::default(), AssetPlugin::default(), TunablesPlugin));
        apply_mod_values(&mut app.world_mut().resource_mut::<Tunables>(), [("water.network.search_cells", &cells, "mine"), ("water.network.world", &world, "mine")]);
        let mut inputs = crate::water::WaterInputs::default();
        inputs.running.push((lake.clone(), Vec::new()));
        crate::water::add_running(&mut app, &mut inputs);
        app.world().contains_resource::<WaterNetworks>()
    };
    let seen = [runs(true), runs(false)];
    let _ = std::fs::remove_dir_all(&tmp);
    assert_eq!(seen, [true, false]);
}

/// The person's own tunables folder is not read by the bake: a line there for a setting the water was baked with leaves the
/// baked water in the world. A switch that is not part of the bake works from there, and an ordinary mod's line, which the
/// bake reads too, says that the water is out of date.
#[test]
fn a_line_in_the_persons_folder_does_not_take_a_baked_water_away() {
    use sf_tunables_bevy::sf_tunables::presets::apply_mod_values;
    let tmp = std::env::temp_dir().join(format!("bevyrrowind-personal-waters-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let write = |path: &str, text: &str| {
        let path = tmp.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        std::fs::write(path, text).expect("written");
    };
    write("game/Data Files/Morrowind.esm", "");
    write("user/profiles/test.toml", "enabled = [\"other\"]\n");
    let install = mw_install::MorrowindInstall::open(tmp.join("game")).expect("an empty install");
    let mut lake = waters("lake", vec![], vec![], vec![Pool { at: DVec2::new(50.0, 0.0), level: 4.0 }]);
    lake.folder = Some(tmp.join("water"));
    let solved_with = settings(&mut App::new(), None);
    assert!(solve_or_load(&job(&lake, solved_with), &tmp.join("water")).network.is_ok());
    let listed = crate::water::WATER_CORE_TUNABLES.iter().chain(TUNABLES).copied();
    let baked = sf_tunables_bevy::sf_tunables::baked_names(listed);
    let runs = |other: &str, mine: &str| {
        for (id, lines) in [("other", other), ("mine", mine)] {
            write(&format!("user/mods/{id}/mod.toml"), &format!("id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\".\"]\n"));
            write(&format!("user/mods/{id}/tunables/{id}.toml"), lines);
        }
        let adapter = mw_mods::MwAdapter::new(install.clone(), Vec::new());
        let mut mods = mw_mods::Mods::open(adapter, mw_mods::UserDirs::new(tmp.join("user")), "test").expect("opens");
        mods.profile.personal = Some(sf_mods::PersonalMod { id: sf_mods::ModId::new("mine").expect("an id"), baked: baked.clone() });
        let loaded = mods.load(&semver::Version::new(0, 1, 0));
        let mut app = App::new();
        app.add_plugins((bevy_app::TaskPoolPlugin::default(), AssetPlugin::default(), TunablesPlugin));
        let values = sf_tunables_bevy::presets::mod_values(&loaded.records);
        apply_mod_values(&mut app.world_mut().resource_mut::<Tunables>(), values.iter().map(|(name, r, by)| (name.as_str(), r, by.clone())));
        let mut inputs = crate::water::WaterInputs::default();
        inputs.running.push((lake.clone(), Vec::new()));
        crate::water::add_running(&mut app, &mut inputs);
        app.world().contains_resource::<WaterNetworks>()
    };
    let line = "water.network.manning_n = 0.05\n";
    let seen = [runs("", ""), runs("", line), runs("", "water.network.world = false\n"), runs(line, "")];
    let _ = std::fs::remove_dir_all(&tmp);
    assert_eq!(seen, [true, true, false, false]);
}
