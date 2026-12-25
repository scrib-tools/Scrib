//! What the owner's WA-29 check asks is there (CONTRIBUTING "A check is proven reachable first"): the river lab's water rests,
//! is one water from the lake to the pool, is walked to and waded, and the panel binds the game.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use bevy::math::{DVec2, DVec3};
use bevy::prelude::*;
use mw_environment_bevy::water_network::{NetworkFalls, NetworkLine, NetworkSheet, NetworkStatus, NetworkView, SHOW, WaterNetworks};
use sf_controller::MoverParams;
use sf_coords::WorldPos;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_water::{WaterQuery, WaterSample, WaterWorld};
use sf_world_bevy::WorldspaceRegistry;

const LEVEL: &str = "river-lab";

fn level() -> Arc<sf_level::Level> {
    Arc::new(crate::level::find(LEVEL).expect("the level parses").1)
}

fn status(app: &App) -> &NetworkStatus {
    app.world().resource::<WaterNetworks>().iter().next().expect("a water").1
}

fn falls_of(app: &App) -> &NetworkFalls {
    let networks = app.world().resource::<WaterNetworks>();
    networks.falls(networks.iter().next().expect("a water").0).expect("at rest")
}

/// The level's land and water as the game adds them, run until the water rests; kept in `store`.
fn at_rest(level: &Arc<sf_level::Level>, store: &sf_bake::Store) -> App {
    at_rest_of(LEVEL, level, store)
}

/// The same for the level of that name.
pub(super) fn at_rest_of(name: &str, level: &Arc<sf_level::Level>, store: &sf_bake::Store) -> App {
    let ws = crate::level::worldspace(name);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_resource::<WorldspaceRegistry>()
        .insert_resource(mw_environment_bevy::water::Water { world: WaterWorld::new(), time: 0.0 });
    crate::level::land::add(&mut app, level, &ws, store);
    WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    app.update();
    let mut frames = 0;
    while status(&app).rest.is_none() {
        app.update();
        std::thread::sleep(Duration::from_millis(20));
        frames += 1;
        assert!(frames < 60_000 && status(&app).failed.is_none(), "{:?}", status(&app).failed);
    }
    app
}

#[test]
#[allow(clippy::too_many_lines)] // one solve, everything asked of it
fn the_river_lab_rests_as_one_water_the_player_can_wade() {
    let level = level();
    let ws = crate::level::worldspace(LEVEL);
    let dir = tempfile::tempdir().expect("a folder");
    let store = sf_bake::Store::open(dir.path()).expect("a store");
    let first = at_rest(&level, &store);
    let solved = status(&first).clone();
    // The next start reads it back: what follows is asked of the saved water.
    let mut app = at_rest(&level, &store);
    let again = status(&app);
    println!("LAB solved in {:.2} s, read back in {:.2} s", solved.seconds, again.seconds);
    assert!(!solved.loaded && again.loaded && again.rest == solved.rest && again.cells == solved.cells);
    assert!(falls_of(&first) == falls_of(&app), "the same falls and sheets");
    let status = status(&app).clone();
    let rest = status.rest.expect("at rest");
    println!("LAB {:.1} s, {} cells, {} steps, {} grids, still {:.4}, trembling {:.3}, in {:.2} out {:.2?}, worst {:?}", status.seconds, status.cells, rest.steps, rest.grids, rest.share, rest.trembling, rest.inflow, rest.outflow, rest.worst.first());

    let land = level.land.as_ref().expect("a land");
    // WA-36: every sheet is drawn with the water, and the panel's switch hides it.
    for shown in [true, false, true] {
        app.insert_resource(sf_water_bevy::fall::WaterFallSettings { shown, ..Default::default() });
        app.update();
        let mut sheets = app.world_mut().query_filtered::<&Visibility, With<NetworkSheet>>();
        let seen: Vec<Visibility> = sheets.iter(app.world()).copied().collect();
        assert_eq!(seen, vec![if shown { Visibility::Inherited } else { Visibility::Hidden }; falls_of(&app).sheets.len()], "{shown}");
    }
    let water = &app.world().resource::<mw_environment_bevy::water::Water>().world;
    let at = |x: f64, z: f64| -> Option<WaterSample> { water.sample(&ws, WorldPos::from_f64(DVec3::new(x, 0.0, z))) };
    let mut dry = Vec::new();
    for (name, x, z) in [
        ("lake", -70.0, 0.0), ("outlet", -40.0, 0.0), ("pool", -14.0, 6.0), ("riffle", -4.0, 9.0), ("north of the island", 28.0, -5.0), ("south of the island", 28.0, 7.5),
        ("narrow", 52.0, -1.8), ("over the fall", 69.0, 3.0), ("under the fall", 77.0, 4.2), ("on the hill", 45.5, -48.0), ("under the hill", 48.0, -38.5), ("under the second lip", 53.0, -28.0), ("side river", 58.0, -22.0), ("arm 1", 108.0, -9.0), ("arm 2", 110.0, 2.0), ("arm 3", 107.0, 12.0), ("end pool", 130.0, 0.0),
    ] {
        let Some(s) = at(x, z) else {
            dry.push(name);
            continue;
        };
        println!("  {name:20} level {:.2} depth {:.2} speed {:.2}", s.height, s.depth, s.velocity.length());
    }
    assert!(rest.settled && dry.is_empty(), "at rest: {}, dry: {dry:?}", rest.settled);
    assert!(at(27.5, 1.6).is_none(), "the island is under water");
    let (mut out, mut under) = (0, 0);
    for rock in &land.rocks {
        let top = land.ground(rock.at).expect("on the land");
        let level = [0.0, 90.0, 180.0, 270.0].iter().filter_map(|a: &f64| at(rock.at.x + 2.0 * a.to_radians().cos(), rock.at.y + 2.0 * a.to_radians().sin())).map(|s| s.height).reduce(f64::max).unwrap_or(f64::NAN);
        println!("  rock {:?}: {:+.2} m of the water beside it", rock.at, top - level);
        assert!(level.is_finite(), "{rock:?} stands on dry ground");
        if top > level { out += 1 } else { under += 1 }
    }
    assert!(out >= 4 && under >= 3, "rocks out of the water and under it: {out}, {under}");

    // The falls: one of 5 m or more, one of about 2 m, a wide one on the main river parted by its rock; none loses water.
    let falls = &falls_of(&app).falls;
    for f in falls {
        let l = &f.lip[f.lip.len() / 2];
        println!("  fall {:.2} m3/s, {:.2} m down, {:.1} m wide at {:.1} -> {:.1}", f.discharge, f.drop, f.lip.iter().map(|l| l.width).sum::<f64>(), l.at, f.foot[f.foot.len() / 2].at);
    }
    let near = |at: DVec2, reach: f64| falls.iter().filter(|f| f.lip.iter().any(|l| l.at.distance(at) < reach)).fold((0, 0.0, 0.0_f64), |(n, q, drop), f| (n + 1, q + f.discharge, drop.max(f.drop)));
    let (high, second, main) = (near(DVec2::new(47.0, -42.0), 3.0), near(DVec2::new(51.5, -31.0), 3.0), near(DVec2::new(70.5, 3.0), 7.0));
    assert!((high.1 - 1.8).abs() < 0.02 && high.2 > 5.0, "{high:?}");
    assert!((second.1 - 1.8).abs() < 0.02 && (2.0..3.0).contains(&second.2), "{second:?}");
    assert!((main.1 - 10.8).abs() < 0.1 && main.0 >= 2, "{main:?}");

    // What falls (FL-6): starts on the river's lip, carries what comes over it, ends under the foot's water, stays out of the rock.
    let sprays: Vec<DVec3> = app
        .world()
        .iter_entities()
        .filter(EntityRef::contains::<mw_environment_bevy::water_network::NetworkSpray>)
        .map(|e| sf_world_bevy::from_grid(e.get().expect("a cell"), e.get().expect("a transform")).to_f64())
        .collect();
    let drawn = falls_of(&app);
    assert_eq!(sprays.len(), drawn.sheets.len(), "every fall sprays");
    for spray in &sprays {
        // From where a sheet is drawn to land, around the mesh's own origin.
        let off = drawn.sheets.iter().flat_map(|s| &s.positions[s.positions.len() - s.columns.len()..]).map(|p| DVec2::new(f64::from(p[0]), f64::from(p[2])) + drawn.origin - DVec2::new(spray.x, spray.z));
        let off = off.map(DVec2::length).fold(f64::MAX, f64::min);
        println!("  spray at {spray:.1}, {off:.2} m from a sheet's end");
        assert!(off < 1.5, "the spray at {spray:.1} stands {off:.1} m beside its fall");
    }
    for s in &drawn.sheets {
        let n = s.columns.len();
        let world = |p: [f32; 3]| DVec3::new(f64::from(p[0]) + drawn.origin.x, f64::from(p[1]), f64::from(p[2]) + drawn.origin.y);
        let lip = (0..n).map(|k| world(s.positions[k]).distance(s.columns[k].lip)).fold(0.0, f64::max);
        let over = s.positions[s.positions.len() - n..].iter().zip(&s.columns).map(|(p, c)| f64::from(p[1]) - c.foot.y).fold(f64::MIN, f64::max);
        let inner = |i: usize| !i.is_multiple_of(n) && i % n < n - 1 && s.fall[i][1] > 0.1;
        let deep = (0..s.positions.len() - n).filter(|&i| inner(i)).filter_map(|i| { let p = world(s.positions[i]); Some(land.ground(DVec2::new(p.x, p.z))? - p.y) }).fold(f64::MIN, f64::max);
        println!("  sheet {:.2} m3/s {:.2} m, {n} columns, {} vertices, off the lip {lip:.4} m, end over the foot {over:.2} m, deepest in the ground {deep:.2} m, middle column {:.2} s, {:.0} % on rock", s.discharge, s.drop, s.positions.len(), s.columns[n / 2].time, s.columns[n / 2].on_rock * 100.0);
        assert!(s.positions.iter().flatten().all(|v| v.is_finite()) && lip < 0.01 && over < 0.0 && deep < 0.2, "{:.1}", s.columns[n / 2].lip);
    }
    let (carried, falling) = (drawn.sheets.iter().map(|s| s.discharge).sum::<f64>(), falls.iter().map(|f| f.discharge).sum::<f64>());
    assert!((carried - falling).abs() < 0.05 * falling, "{carried:.2} of {falling:.2} m3/s is drawn");

    // One water: from the lake and the hill's spring every other place is reached over wet ground and down the falls, and
    // not without the falls. And on foot, over ground the player can
    // climb, from the spawn into water to the knee.
    let reach = |from: DVec2, step: f64, ok: &dyn Fn(DVec2, DVec2) -> bool| {
        let mut seen = BTreeSet::from([(0_i32, 0_i32)]);
        let mut queue = VecDeque::from([(0, 0)]);
        let place = |k: (i32, i32)| from + DVec2::new(f64::from(k.0), f64::from(k.1)) * step;
        while let Some(k) = queue.pop_front() {
            for d in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = (k.0 + d.0, k.1 + d.1);
                if !seen.contains(&next) && ok(place(k), place(next)) {
                    seen.insert(next);
                    queue.push_back(next);
                }
            }
        }
        seen.into_iter().map(place).collect::<Vec<_>>()
    };
    let wet = |from: DVec2| reach(from, 0.5, &|a, b| at(a.x, a.y).zip(at(b.x, b.y)).is_some_and(|(a, b)| (a.height - b.height).abs() < 1.0));
    for spring in [DVec2::new(-70.0, 0.0), DVec2::new(44.0, -54.0)] {
        let mut reached = wet(spring);
        assert!(!reached.iter().any(|q| q.distance(DVec2::new(130.0, 0.0)) < 1.0), "the end pool without a fall from {spring}");
        // Down one fall after another.
        for _ in 0..falls.len() {
            let next = falls.iter().flat_map(|f| f.lip.iter().zip(&f.foot)).find(|(l, f)| reached.iter().any(|q| q.distance(l.at) < 1.0) && !reached.iter().any(|q| q.distance(f.at) < 1.0));
            let Some((_, foot)) = next else { break };
            reached.extend(wet(foot.at));
        }
        for p in [DVec2::new(130.0, 0.0), DVec2::new(108.0, -9.0), DVec2::new(107.0, 12.0)] {
            assert!(reached.iter().any(|q| q.distance(p) < 1.0), "{p} is another water than {spring}");
        }
    }
    let mover = MoverParams::default();
    let climb = f64::from(mover.max_slope_deg).to_radians().tan() * 0.5;
    let spawn = level.spawn("start").expect("a spawn").at;
    let feet = land.ground(DVec2::new(f64::from(spawn.x), f64::from(spawn.z))).expect("on the land");
    assert!((0.0..1.0).contains(&(f64::from(spawn.y) - feet)), "the player starts {:.2} m over the ground", f64::from(spawn.y) - feet);
    let walked = reach(DVec2::new(f64::from(spawn.x), f64::from(spawn.z)), 0.5, &|a, b| {
        let deep = at(b.x, b.y).map_or(0.0, |s| s.depth);
        deep < 0.6 && land.ground(a).zip(land.ground(b)).is_some_and(|(a, b)| (b - a).abs() <= climb)
    });
    assert!(walked.iter().any(|p| at(p.x, p.y).is_some_and(|s| s.depth > 0.4)), "no way into the water on foot");

    // WA-35: the loose bodies fall into water of the lake and the river's current (not onto dry ground), the things by the spawn
    // lie on the ground within reach of it (Carry, Q, takes them; `grip_lab_tests.rs` proves that verb on these item classes).
    for o in level.objects.iter().filter(|o| o.dynamic.is_some()) {
        let s = at(f64::from(o.at.x), f64::from(o.at.z)).unwrap_or_else(|| panic!("{:?} is over dry ground", o.name));
        println!("  loose {:?}: {:.2} m over water of depth {:.2}, current {:.2} m/s", o.name, f64::from(o.at.y) - s.height, s.depth, s.velocity.length());
        assert!((0.0..1.0).contains(&(f64::from(o.at.y) - s.height)) && s.depth > 0.7, "{:?}", o.name);
    }
    assert!(level.objects.iter().filter(|o| o.dynamic.is_some()).count() >= 4);
    for p in &level.placed {
        let ground = land.ground(DVec2::new(f64::from(p.at.x), f64::from(p.at.z))).expect("on the land");
        println!("  placed {:?}: {:.2} m over the ground, {:.1} m from the spawn", p.name, f64::from(p.at.y) - ground, DVec2::new(f64::from(p.at.x - spawn.x), f64::from(p.at.z - spawn.z)).length());
        assert!((-0.1..0.2).contains(&(f64::from(p.at.y) - ground)) && p.at.distance(spawn) < 8.0, "{:?}", p.name);
        assert!(at(f64::from(p.at.x), f64::from(p.at.z)).is_none(), "{:?} lies in the water", p.name);
    }
    // The panel's first row swaps the surface.
    let shown = |app: &mut App| {
        let world = app.world_mut();
        world.query::<(&NetworkView, &Visibility)>().iter(world).filter(|(_, v)| **v == Visibility::Inherited).map(|(v, _)| v.0).collect::<BTreeSet<_>>()
    };
    app.update();
    assert_eq!(shown(&mut app), [0].into());
    app.world_mut().write_message(SetTunable::new(SHOW.name(), "current", SetBy::Console));
    app.update();
    app.update();
    assert_eq!(shown(&mut app), [2].into());
    println!("  {}", app.world().resource::<NetworkLine>().0);
}

/// WA-37 reach: the gorge keeps a low sun from the high fall (its foot, from the solve's own numbers) and lets a high one in, on
/// the lab's own ground; what one question costs there.
#[test]
fn the_gorge_shades_the_high_fall_from_a_low_sun() {
    let level = level();
    let land = level.land.as_ref().expect("a land");
    let foot = DVec2::new(47.8, -40.2);
    let y = land.ground(foot).expect("on the land");
    let of = level.clone();
    let shade = mw_environment_bevy::water_network::shade(Arc::new(move |p| of.land.as_ref()?.ground(p)), DVec3::new(foot.x, y, foot.y), 2.8).0;
    let march = mw_environment_bevy::water_network::ShadeMarch { reach_m: 600.0, steps: 40 };
    let ask = |from: f32, up: f32| {
        let (a, e) = (from.to_radians(), up.to_radians());
        shade(Vec3::new(a.cos() * e.cos(), e.sin(), a.sin() * e.cos()), march)
    };
    let t = std::time::Instant::now();
    let by: Vec<(u16, u16)> = (0..8_u16).map(|k| (k * 45, (1..90_u16).find(|up| ask(f32::from(k * 45), f32::from(*up)) > 0.5).unwrap_or(90))).collect();
    println!("the high fall is lit from this many degrees up, by where the sun stands (0 = +X, 90 = +Z): {by:?}; {:?} in all", t.elapsed());
    assert!(by.iter().filter(|(_, up)| *up >= 15).count() >= 2 && by.iter().any(|(_, up)| *up < 60), "{by:?}");
}

#[test]
fn the_river_labs_panel_binds_the_game() {
    let kit = Kit::parse(&mw_base::GAME.text("levels/river-lab.kit.ron")).expect("the kit parses");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for name in kit.tunables() {
        assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
    }
    assert!(kit.quick_keys().is_empty());
    assert_eq!(kit.tunables().filter(|n| n.starts_with("water.reactive")).count(), 6, "the section Water that reacts");
    for name in ["water.fall.spray", "water.fall.spray.amount", "water.fall.mist_opacity", "water.fall.mist_height"] {
        assert!(kit.tunables().any(|n| n == name), "WA-37: no row for {name}");
    }
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["WA-42", "WA-40", "WA-37", "WA-36", "WA-35", "WA-34", "WA-33", "WA-32", "WA-31", "WA-30", "WA-29"]);
    assert!(mw_base::GAME.text("scenes.ron").contains("level: \"river-lab\""));
}

/// WA-33 reach: both foam scenes' panels (the river lab's and the sea's `foam` kit) bind the foam tunables the game has, the
/// texture row lists the pictures of the files through its provider, and the sea scene names the kit.
#[test]
fn the_foam_panels_bind_the_game() {
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for file in ["levels/river-lab.kit.ron", "levels/foam.kit.ron"] {
        let kit = Kit::parse(&mw_base::GAME.text(file)).expect("the kit parses");
        let names: Vec<&str> = kit.tunables().filter(|n| n.starts_with("water.foam.")).collect();
        assert_eq!(names.len(), 21, "{file}: {names:?}");
        assert!(["water.foam.style", "water.foam.bubble_m", "water.foam.whitewater_m"].iter().all(|n| names.contains(n)), "{file}: FO-3 rows");
        for name in names {
            assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
        }
        assert!(["WA-33", "WA-34"].iter().all(|id| kit.checks.iter().any(|c| c.id == *id)), "{file}");
        assert!(kit.rows().any(|r| matches!(r, sf_scenekit_bevy::sf_scenekit::Row::Choice { options_from: Some(f), .. } if f == crate::level::kit::FOAM_TEXTURES)), "{file}: the texture row");
    }
    let scenes = mw_base::GAME.text("scenes.ron");
    assert!(scenes.contains("kit: \"foam\""));
    // The provider names the pictures without their extension, as `water.foam.texture` takes them.
    let mut world = World::new();
    world.insert_resource(sf_water_bevy::foam::WaterFoamFiles(vec!["framework/water/foam/01-fine.png".into(), "framework/water/foam/02-ragged.png".into()]));
    assert_eq!(crate::level::kit::foam_options(&world), ["01-fine", "02-ragged"]);
    assert!(mw_environment_bevy::water::foam_textures(&sf_vfs::Vfs::builder().build()).is_empty());
}

/// WA-40 reach: the dock's posts, the post, the pier and the block of the river lab go through the waterline of its water, the
/// water's map says so, and a place in the open lake, a gentle bank and a deck over the water touch nothing.
#[test]
fn things_stand_in_the_river_labs_water() {
    let level = level();
    let ws = crate::level::worldspace(LEVEL);
    let dir = tempfile::tempdir().unwrap();
    let mut app = at_rest(&level, &sf_bake::Store::open(dir.path()).unwrap());
    crate::level::standing::add(&mut app, &level, &ws);
    app.update();
    let water = &app.world().resource::<mw_environment_bevy::water::Water>().world;
    let cover = water.get(&ws).expect("the level's water").cover();
    let window = sf_water::Window::around(DVec2::new(-57.0, 0.0), 0.5, 160);
    let map = cover.map(window, 1.0);
    let contact = |p: DVec2, r: f64| (0..160 * 160u32).filter(|i| window.centre(i % 160, i / 160).distance(p) < r).map(|i| map.layers[1][i as usize * 4 + 2]).fold(0.0, f32::max);
    for (name, r) in [("dock-post-3", 0.7), ("dock-post-4", 0.7), ("dock-post-5", 0.7), ("dock-post-6", 0.7), ("post", 0.7), ("pier", 1.2), ("block", 1.3)] {
        let o = level.objects.iter().find(|o| o.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"));
        let at = DVec2::new(f64::from(o.at.x), f64::from(o.at.z));
        let c = cover.at(at).unwrap_or_else(|| panic!("{name} stands on dry land"));
        let top = f64::from(o.at.y + o.mesh().bounds().1.y);
        println!("{name}: water {:.2}, {:.2} deep, {:.1} m/s, top {top:.2}, contact {:.2}", c.level, c.depth, c.current.length(), contact(at, r));
        assert!(top > c.level + 0.1 && f64::from(o.at.y) < c.level - f64::from(c.depth) && c.depth > 0.3, "{name} goes through the waterline, from under the bed");
        assert!(contact(at, r) > 0.3, "{name}: {}", contact(at, r));
        assert!((c.current.length() > 1.0) != name.starts_with("dock"), "{name}: {}", c.current);
    }
    let none = [contact(DVec2::new(-84.7, -2.0), 0.5), contact(DVec2::new(-72.0, -6.0), 3.0), contact(DVec2::new(-38.5, 0.0), 1.0)];
    assert!(none.iter().all(|c| *c == 0.0), "under the deck, the open lake, the open river: {none:?}");
    for camera in ["dock", "things"] {
        assert!(level.cameras.iter().any(|c| c.name == camera), "no camera {camera}");
    }
}
