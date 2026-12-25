//! On a made-up beach: the live switches of the square, and what the simulated shore tells the water query.

use sf_tunables_bevy::sf_tunables::{SetBy, Tunables as Store};

use super::*;

const BEACH: &str = r#"(
    name: "cove",
    cameras: [(name: "c", eye: (14, 2, 8), target: (-60, 0, 0))],
    spawns: [(name: "start", at: (18, 1, 0))],
    sea: (level: 0, wind: 12, toward: (1, 0), cell: 1.0),
    shore: Some((at: (-12, 46))),
    objects: [(name: "post", shape: Cylinder(radius: 0.2, height: 3), at: (-7, -1, 44))],
    land: (at: (0, 0), size: (300, 240), height: 3, rough: (0.04, 4), cell: 0.75, shapes: [
        Course(bank: 0.005, points: [
            (at: (-150, 0), bed: -17, half: 200), (at: (-100, 0), bed: -8, half: 200), (at: (-60, 0), bed: -3, half: 200),
            (at: (40, 0), bed: 2, half: 200), (at: (70, 0), bed: 3, half: 200),
        ]),
    ]),
)"#;

fn beach() -> sf_level::Level {
    sf_level::Level::parse(BEACH).expect("it parses")
}

/// The panel's "pinned / follows you" switch (`shore.window.follow`) swaps the level's pinned square (and its
/// host rim) for the moving window over the same coast, and back.
#[test]
fn the_follow_switch_swaps_the_pinned_square_for_the_moving_window() {
    let level = beach();
    let mut app = App::new();
    app.add_systems(Update, sync_enabled);
    let mut tunables = Tunables(Store::default());
    for d in sf_shore::TUNABLES {
        tunables.0.register_any(*d).expect("registers");
    }
    let follow = |app: &mut App, on: bool| {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id_of(&sf_shore::tunables::WINDOW_FOLLOW).expect("registered");
        t.write(id, on, SetBy::User).expect("in range");
    };
    app.insert_resource(tunables);
    let setup = setup_of(&level, 64).expect("the shore builds");
    let settings = ShoreSettings::read(&mut app.world_mut().resource_mut::<Tunables>().0).expect("reads");
    let targets = RimTargets::from_bed(&setup, settings.rim, settings.join.river_rim);
    app.insert_resource(ShoreRim(Arc::new(targets.clone())))
        .insert_resource(ShoreRimTargets { targets, with_network: false })
        .insert_resource(ShoreCoastCache(LevelCoast::from_level(&level).expect("a sea")))
        .insert_resource(ShoreSquare::new(setup.clone()))
        .insert_resource(ShoreSetupCache(setup));
    app.update();
    assert!(app.world().contains_resource::<ShoreSquare>(), "pinned by default");
    assert!(!app.world().contains_resource::<ShoreCoast>());
    follow(&mut app, true);
    app.update();
    assert!(!app.world().contains_resource::<ShoreSquare>(), "following drops the pinned square");
    assert!(!app.world().contains_resource::<ShoreRim>(), "and its host rim");
    assert!(app.world().contains_resource::<ShoreCoast>(), "the moving window takes over");
    follow(&mut app, false);
    app.update();
    assert!(app.world().contains_resource::<ShoreSquare>(), "pinned again");
    assert!(app.world().contains_resource::<ShoreRim>(), "with its rim");
    assert!(!app.world().contains_resource::<ShoreCoast>());
}

/// The panel's `shore.enabled` toggle adds and removes the square live.
#[test]
fn the_panel_toggle_adds_and_removes_the_shore_square() {
    let level = beach();
    let mut app = App::new();
    app.init_resource::<Tunables>().add_systems(Update, sync_enabled);
    let mut tunables = Tunables(Store::default());
    for d in sf_shore::TUNABLES {
        tunables.0.register_any(*d).expect("registers");
    }
    app.insert_resource(tunables);
    let setup = setup_of(&level, 64).expect("the shore builds");
    app.insert_resource(ShoreSetupCache(setup));
    app.insert_resource(ShoreSquare::new(app.world().resource::<ShoreSetupCache>().0.clone()));
    assert!(app.world().contains_resource::<ShoreSquare>());
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id_of(&sf_shore::tunables::ENABLED).expect("registered");
        t.write(id, false, SetBy::User).expect("in range");
    }
    app.update();
    assert!(!app.world().contains_resource::<ShoreSquare>(), "off removes the square");
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id_of(&sf_shore::tunables::ENABLED).expect("registered");
        t.write(id, true, SetBy::User).expect("in range");
    }
    app.update();
    assert!(app.world().contains_resource::<ShoreSquare>(), "on puts it back");
}

/// `shore.cells` set after the level was added (the scene's command line, the options menu) rebuilds the square at
/// that size: owner run 4 started 1024² under `--set shore.cells=1536`.
#[test]
fn a_shore_cells_override_after_start_rebuilds_the_square_at_that_size() {
    let level = Arc::new(beach());
    let mut app = App::new();
    let mut tunables = Tunables(Store::default());
    for d in sf_shore::TUNABLES {
        tunables.0.register_any(*d).expect("registers");
    }
    app.insert_resource(tunables).add_systems(Update, (rebuild_on_cells, sync_enabled, build_rim_targets).chain());
    let setup = setup_of(&level, 256).expect("the shore builds");
    let settings = ShoreSettings::read(&mut app.world_mut().resource_mut::<Tunables>().0).expect("reads");
    let targets = RimTargets::from_bed(&setup, settings.rim, settings.join.river_rim);
    app.insert_resource(ShoreRimTargets { targets: targets.clone(), with_network: false })
        .insert_resource(ShoreRim(Arc::new(targets)))
        .insert_resource(ShoreGround { level: Arc::clone(&level), ws: WorldspaceId::new(&level.name) })
        .insert_resource(ShoreSquare::new(setup.clone()))
        .insert_resource(ShoreSetupCache(setup));
    let first = Arc::clone(&app.world().resource::<ShoreSquare>().0);
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id_of(&sf_shore::tunables::CELLS).expect("registered");
        t.write(id, 256_u32, SetBy::User).expect("in range");
    }
    app.update();
    assert!(Arc::ptr_eq(&first, &app.world().resource::<ShoreSquare>().0), "the same size keeps the square");
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id_of(&sf_shore::tunables::CELLS).expect("registered");
        t.write(id, 512_u32, SetBy::CommandLine).expect("in range");
    }
    app.update();
    let square = &app.world().resource::<ShoreSquare>().0;
    assert_eq!(square.cells, 512, "the square runs at the overridden size");
    assert_eq!(app.world().resource::<ShoreSetupCache>().0.cells, 512);
    assert_eq!(app.world().resource::<ShoreRim>().0.cells, 512, "its rim targets follow");
    // Off, a change only updates the cache; on again, the square comes back at that size.
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id_of(&sf_shore::tunables::ENABLED).expect("registered");
        t.write(id, false, SetBy::User).expect("in range");
    }
    app.update();
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id_of(&sf_shore::tunables::CELLS).expect("registered");
        t.write(id, 300_u32, SetBy::CommandLine).expect("in range");
    }
    app.update();
    app.update();
    assert_eq!(app.world().resource::<ShoreSetupCache>().0.cells, 304, "rounded up to a multiple of 8");
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id_of(&sf_shore::tunables::ENABLED).expect("registered");
        t.write(id, true, SetBy::User).expect("in range");
    }
    app.update();
    assert_eq!(app.world().resource::<ShoreSquare>().0.cells, 304, "back on at the new size");
    assert_eq!(app.world().resource::<ShoreRim>().0.cells, 304, "with a rim of the same grid (the solver refuses another)");
}

/// S3c: the surface read back from the GPU reaches the CPU water query inside the square; the old sea answers
/// outside, and again inside once the readback is gone.
#[test]
fn the_sim_surface_readback_reaches_the_cpu_water_query() {
    use bevy_math::{DVec2, IVec3, Vec2, Vec3};
    use sf_coords::WorldPos;
    use sf_water::{SimSurface, WaterBody, WaterQuery, WaterWorld, WorldspaceWater};
    let id = WorldspaceId::new("cove");
    let frame = sf_shore::ShoreFrame::new(Vec2::new(-12.0, 46.0), 72.0, Vec2::new(-1.0, 0.0));
    let cells = 16u32;
    let side = sf_shore::readback_side(cells, 0);
    let row = sf_shore::readback_row_bytes(side) as usize;
    let single = usize::try_from(sf_shore::readback_bytes(side)).expect("the readback fits in memory");
    let mut bytes = vec![0u8; single * 2 + sf_shore::READBACK_FRAME_BYTES];
    let f16 = sf_shore::solids::f16_bits;
    for j in 0..side as usize {
        for i in 0..side as usize {
            let off = j * row + i * 8;
            bytes[off..off + 4].copy_from_slice(&0.5f32.to_le_bytes());
            bytes[off + 4..off + 8].copy_from_slice(&2.0f32.to_le_bytes());
            // B1: a uniform 0.5 m/s current along the square's local +x (world -Z here).
            let flow = single + off;
            bytes[flow..flow + 2].copy_from_slice(&f16(0.5).to_le_bytes());
            bytes[flow + 2..flow + 4].copy_from_slice(&f16(0.0).to_le_bytes());
        }
    }
    bytes[2 * single..].copy_from_slice(&sf_shore::encode_readback_frame(&frame));
    let surface = sf_shore::ShoreSurface::from_readback(1.5, 0, cells, &bytes).expect("decodes");
    assert_eq!(surface.frame, frame, "the buffer carries its own frame");
    assert!(SimSurface::sample(&surface, DVec2::new(f64::from(frame.at.x), f64::from(frame.at.y))).is_some());
    let mut space = sf_world::Worldspace::new("cove");
    space.has_terrain = true;
    space.sea_level = Some(0.0);
    let ws = WorldspaceWater::new(vec![WaterBody::from_worldspace(&id, &space).expect("the ocean body")]);
    let mut world = WaterWorld::new();
    world.insert(id.clone(), ws);
    let mut app = App::new();
    app.insert_resource(SeaPlace { worldspace: id.clone(), level: 0.0 })
        .insert_resource(ShoreLevel { surface: Some(Arc::new(surface)), reads: 1 })
        .insert_resource(Water { world, time: 0.0 })
        .add_systems(Update, sync_query_level);
    app.update();
    let at = |x: f32, z: f32| WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, z));
    let inside = frame.to_world(Vec2::ZERO);
    let s = app.world().resource::<Water>().world.sample(&id, at(inside.x, inside.y)).expect("sim water");
    assert!((s.height - 2.0).abs() < 1e-4, "sim height {}", s.height);
    assert!((s.depth - 2.0).abs() < 1e-4, "sim depth {}", s.depth);
    // B1: the flow read back beside the surface reaches the query's velocity, turned to world XZ.
    assert!((s.velocity - Vec3::new(0.0, 0.0, -0.5)).length() < 0.02, "sim velocity {:?}", s.velocity);
    let outside = frame.to_world(Vec2::new(46.0, 0.0));
    let o = app.world().resource::<Water>().world.sample(&id, at(outside.x, outside.y)).expect("sea outside");
    assert!(o.height.abs() < 1e-5 && o.depth.is_infinite(), "outside the square: {o:?}");
    // Without a readback (square off) the sea answers inside again.
    app.world_mut().resource_mut::<ShoreLevel>().surface = None;
    app.update();
    let back = app.world().resource::<Water>().world.sample(&id, at(inside.x, inside.y)).expect("sea again");
    assert!(back.height.abs() < 1e-5 && back.depth.is_infinite(), "without the readback: {back:?}");
}

/// S3b: the local swell published by the shore reaches the CPU water query: `sea_at` around the square, fading
/// over its 150 m ramp, and gone when the square (its resource) is.
#[test]
fn the_local_swell_around_the_square_reaches_the_cpu_water_query() {
    use bevy_math::{DVec2, IVec3, Vec2, Vec3};
    use sf_coords::WorldPos;
    use sf_water::{LocalSwell, WaterBody, WaterQuery, WaterWorld, WorldspaceWater};
    let id = WorldspaceId::new("cove");
    let frame = sf_shore::ShoreFrame::new(Vec2::new(-12.0, 46.0), 72.0, Vec2::new(-1.0, 0.0));
    let mut wave = [[0.0f32; 4]; 12];
    let mut amp = [[0.0f32; 4]; 12];
    wave[0] = [0.06, 0.02, 0.8, 0.4];
    amp[0] = [0.4, 0.3, 0.8, 0.6];
    let local = sf_water_bevy::WaterLocalSwell {
        swell: LocalSwell {
            at: frame.at,
            ex: frame.ex,
            ez: frame.ez,
            domain: frame.size,
            shelf: 2.4,
            far: 9.9,
            reach: 0.0,
            wave,
            amp,
            heading: [0.8, 0.6],
            even: false,
        },
        dt: 1.0 / 60.0,
    };
    let mut space = sf_world::Worldspace::new("cove");
    space.has_terrain = true;
    space.sea_level = Some(0.0);
    let mut ws = WorldspaceWater::new(vec![WaterBody::from_worldspace(&id, &space).expect("the ocean body")]);
    ws.set_local_swell(Some(Arc::new(local.swell.clone())));
    let mut world = WaterWorld::new();
    world.insert(id.clone(), ws);
    let mut app = App::new();
    app.insert_resource(SeaPlace { worldspace: id.clone(), level: 0.0 })
        .insert_resource(ShoreLevel::default())
        .insert_resource(local.clone())
        .insert_resource(Water { world, time: 0.0 })
        .add_systems(Update, sync_query_level);
    app.update();
    let at = |x: f32, z: f32| WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, z));
    let sample = |app: &App, x: f32, z: f32| app.world().resource::<Water>().world.sample(&id, at(x, z)).expect("sea");
    // Inside the square (no sim readback yet): the local swell at full weight, normal and velocity from it.
    let inside_w = frame.to_world(Vec2::ZERO);
    let want = local.swell.sea_at(DVec2::new(f64::from(inside_w.x), f64::from(inside_w.y)), 0.0);
    let s = sample(&app, inside_w.x, inside_w.y);
    assert!((s.height - f64::from(want.height)).abs() < 1e-4, "height {} vs {}", s.height, want.height);
    let n = Vec3::new(-want.slope[0], 1.0, -want.slope[1]).normalize();
    assert!((s.normal - n).length() < 1e-4, "normal {:?} vs {n:?}", s.normal);
    assert!((s.velocity - Vec3::new(want.velocity[0], 0.0, want.velocity[1])).length() < 1e-4, "velocity {:?}", s.velocity);
    // Half way over the ramp: half the swell (no FFT twin in this world, so nothing else lifts the sea).
    let mid_w = frame.to_world(Vec2::new(0.5 * frame.size + 75.0, 0.0));
    let mid = DVec2::new(f64::from(mid_w.x), f64::from(mid_w.y));
    let want_mid = local.swell.sea_at(mid, 0.0);
    assert!((local.swell.weight(mid) - 0.5).abs() < 1e-3);
    let m = sample(&app, mid_w.x, mid_w.y);
    assert!((m.height - 0.5 * f64::from(want_mid.height)).abs() < 1e-4, "mid {} vs {}", m.height, want_mid.height);
    // Beyond the 150 m ramp the old sea answers (flat: no twin here).
    let far_w = frame.to_world(Vec2::new(0.5 * frame.size + 160.0, 0.0));
    assert!(sample(&app, far_w.x, far_w.y).height.abs() < 1e-5);
    // Without the resource (the square is off) the local swell is gone from the query.
    app.world_mut().remove_resource::<sf_water_bevy::WaterLocalSwell>();
    app.update();
    assert!(sample(&app, inside_w.x, inside_w.y).height.abs() < 1e-5, "the swell left with the square");
}
