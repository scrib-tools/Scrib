#![allow(clippy::float_cmp)]

use super::*;

#[test]
fn drop_mesh_has_four_vertices_per_drop_and_even_ranks() {
    let mesh = drop_mesh(1000, 1);
    assert_eq!(mesh.count_vertices(), 4000);
    let Some(bevy_mesh::VertexAttributeValues::Float32x4(drops)) = mesh.attribute(ATTRIBUTE_DROP) else {
        panic!("drop attribute");
    };
    // Ranks spread evenly: about 30 % of drops show at intensity 0.3.
    let shown = drops.iter().step_by(4).filter(|d| d[0] < 0.3).count();
    assert!((295..=305).contains(&shown), "{shown}");
}

#[test]
fn offset_wraps_and_follows_the_wind() {
    let slot = PrecipSlot { fall_speed: 7.0, ..PrecipSlot::default() };
    let v = velocity(&slot, Vec2::new(3.0, -1.0));
    assert_eq!(v, Vec3::new(3.0, -7.0, -1.0));
    let mut o = Vec3::ZERO;
    for _ in 0..1000 {
        o = advance(o, v, 1.0 / 60.0, 8.0);
        assert!(o.cmpge(Vec3::ZERO).all() && o.cmplt(Vec3::splat(8.0)).all(), "{o}");
    }
    // 1000 frames at 60 Hz: 50 m of x travel, 116.7 m of fall, wrapped.
    assert!((o.x - (50.0_f32).rem_euclid(8.0)).abs() < 1e-2, "{o}");
}

#[test]
fn layer_params_nest_and_light() {
    let flake = PrecipSlot {
        shape: PrecipShape::Flake,
        intensity: 1.5,
        flutter: 0.2,
        color: Vec4::new(1.0, 1.0, 1.0, 0.8),
        ..PrecipSlot::default()
    };
    let precip = Precip { brightness: 0.5, ..Precip::default() };
    let p0 = layer_params(&flake, 0, &precip, 14.0, Vec3::ONE, 2.0);
    let p2 = layer_params(&flake, 2, &precip, 14.0, Vec3::ONE, 2.0);
    assert_eq!(p0.volume, Vec4::new(8.0, 0.0, STREAK_S, 1.0));
    assert_eq!(p2.volume.y, 12.0, "far box skips the mid box");
    assert_eq!(p0.look.z, 1.0, "intensity clamped");
    assert_eq!(p0.color.truncate(), nits(Vec3::splat(0.5), 14.0), "lit");
    assert!(p2.color.w < p0.color.w, "far box more transparent");
    assert_eq!(p0.offset.w, 2.0);
    assert_eq!(p0.velocity.w, 0.2);
}

/// The fragment's colour before the fog (`precip.color.rgb * view.exposure`, checked in `shader_tests`).
fn shown(params: &PrecipParams, view_ev100: f32) -> Vec3 {
    params.color.truncate() * Exposure { ev100: view_ev100 }.exposure()
}

/// At the scheduled exposure the drops show their kind's lit colour, at noon as at night; away from it they
/// scale by the exposure ratio, as the scene does. The opacity never changes.
#[test]
fn the_colour_follows_the_exposure_from_the_schedule() {
    let rain = PrecipSlot { intensity: 1.0, color: Vec4::new(0.55, 0.6, 0.65, 0.3), ..PrecipSlot::default() };
    for (schedule, brightness) in [(14.0, 1.0), (9.5, 0.4), (4.5, 0.02)] {
        let precip = Precip { brightness, ..Precip::default() };
        let params = layer_params(&rain, 0, &precip, schedule, Vec3::ZERO, 0.0);
        let today = Vec3::new(0.55, 0.6, 0.65) * brightness;
        assert_eq!(params.color.w, 0.3);
        for (stops, ratio) in [(0.0, 1.0), (1.0, 0.5), (-2.0, 4.0)] {
            let now = shown(&params, schedule + stops);
            assert!((now / (today * ratio) - 1.0).abs().max_element() < 1e-5, "EV {schedule} {stops:+}: {now}");
        }
    }
}

/// The colour is of this frame's schedule, not the last one's: hours skipped from noon to night would show
/// the noon rain through the night's exposure for a frame, some 700 times too bright.
#[test]
fn a_skipped_day_shows_no_frame_of_the_other_hours_rain() {
    #[derive(Resource)]
    struct Schedule(f32);
    let mut app = App::new();
    let mut materials = Assets::<PrecipMaterial>::default();
    let blank = PrecipMaterial {
        params: PrecipParams::default(),
        fog_params: Vec4::ZERO,
        fog_volume: Handle::default(),
        occ_clip: bevy_math::Mat4::IDENTITY,
        occ_params: Vec4::ZERO,
        occ_map: Handle::default(),
        fog_medium: Handle::default(),
        lamps: PrecipLamps::default(),
    };
    let material = materials.add(blank);
    let rain = PrecipSlot { intensity: 1.0, ..PrecipSlot::default() };
    app.insert_resource(materials)
        .insert_resource(Precip { slots: [Some(rain), None], ..Precip::default() })
        .insert_resource(Schedule(14.0))
        .init_resource::<Time>()
        .init_resource::<PrecipStats>()
        .insert_resource(TranslucentFog { volume: Handle::default(), params: Vec4::ZERO })
        .insert_resource(PrecipOcclusion { image: Handle::default(), clip_from_world: bevy_math::Mat4::IDENTITY, params: Vec4::ZERO })
        .init_resource::<CurrentSky>();
    add_update(&mut app);
    app.add_systems(Update, (|s: Res<Schedule>, mut sky: ResMut<CurrentSky>| sky.0.ev100 = s.0).in_set(SkySystems::Apply));
    app.world_mut().spawn((PrecipLayer::default(), MeshMaterial3d(material.clone()), Visibility::Hidden));
    for ev100 in [14.0, 4.5, 14.0] {
        app.world_mut().resource_mut::<Schedule>().0 = ev100;
        app.update();
        let params = app.world().resource::<Assets<PrecipMaterial>>().get(&material).expect("material").params;
        let now = shown(&params, ev100);
        assert!((now - rain.color.truncate()).abs().max_element() < 1e-5, "EV {ev100}: {now}");
    }
}

#[test]
fn occlusion_view_follows_the_travel_direction() {
    use super::occlusion::{along, travel, view_dir, MIN_ELEVATION};
    // Rain falling straight down: the old top-down map (eye above, depth 1 at the top).
    assert_eq!(view_dir(Vec3::new(0.0, -8.0, 0.0)), Vec3::NEG_Y);
    assert_eq!(view_dir(Vec3::ZERO), Vec3::NEG_Y);
    let center = Vec3::new(10.0, 5.0, -3.0);
    let (_, clip) = along(center, Vec3::NEG_Y);
    let roof = clip.project_point3(center + Vec3::Y * 4.0);
    let drop = clip.project_point3(center);
    assert!(roof.truncate().distance(drop.truncate()) < 1e-5 && roof.z > drop.z, "{roof} {drop}");
    // Slanted rain (8 m/s down, 3 m/s wind) keeps its own direction.
    let rain = view_dir(Vec3::new(3.0, -8.0, 0.0));
    assert!((rain - Vec3::new(3.0, -8.0, 0.0).normalize()).length() < 1e-6, "{rain}");
    // An ash storm (1 m/s down, 15 m/s wind along +x) blows near flat: the
    // view is lowered to MIN_ELEVATION and a wall upwind shelters the drop,
    // while the same wall straight above it would not.
    let ash = view_dir(Vec3::new(15.0, -1.0, 0.0));
    assert!((ash.y + MIN_ELEVATION.sin()).abs() < 1e-6 && ash.x > 0.9 && ash.z.abs() < 1e-6, "{ash}");
    let (_, clip) = along(center, ash);
    let drop = clip.project_point3(center);
    let wall = clip.project_point3(center - ash * 20.0);
    assert!(wall.truncate().distance(drop.truncate()) < 1e-4 && wall.z > drop.z, "{wall} {drop}");
    let above = clip.project_point3(center + Vec3::Y * 4.0);
    assert!(above.truncate().distance(drop.truncate()) > 0.05, "{above} {drop}");
    // The whole far box (64 m) fits the map's square and depth range.
    for corner in [Vec3::new(32.0, 32.0, 32.0), Vec3::new(-32.0, -32.0, 32.0), Vec3::new(32.0, -32.0, -32.0)] {
        for dir in [Vec3::NEG_Y, ash, rain] {
            let c = along(center, dir).1.project_point3(center + corner);
            assert!(c.x.abs() <= 1.0 && c.y.abs() <= 1.0 && c.z > 0.0 && c.z <= 1.0, "{dir} {corner} {c}");
        }
    }
    // The strongest falling slot steers the view.
    let ash_slot = PrecipSlot { fall_speed: 1.0, intensity: 0.9, ..PrecipSlot::default() };
    let rain_slot = PrecipSlot { fall_speed: 8.0, intensity: 0.2, wind_follow: 0.0, ..PrecipSlot::default() };
    let precip = Precip { slots: [Some(rain_slot), Some(ash_slot)], wind: Vec2::new(15.0, 0.0), ..Precip::default() };
    assert_eq!(travel(&precip), Some(ash));
    assert_eq!(travel(&Precip { enabled: false, ..precip }), None);
}

/// SW-6: the map centre snaps to the map's texels on the view's own axes (a stable cascade's
/// snap): a snapped centre stays, a move under half a texel keeps the centre and the projection,
/// a whole texel across the view moves a world point by exactly one texel.
#[test]
fn occlusion_centre_snaps_to_its_texels() {
    use super::occlusion::{along, snap_center, view_dir, MAP_SIZE, TEXEL_M};
    assert_eq!(TEXEL_M, 0.1875);
    for dir in [Vec3::NEG_Y, view_dir(Vec3::new(3.0, -8.0, 0.0)), view_dir(Vec3::new(15.0, -1.0, 4.0))] {
        let c = snap_center(Vec3::new(103.37, 21.9, -48.02), dir);
        assert_eq!(snap_center(c, dir), c, "{dir}: a snapped centre stays");
        for off in [Vec3::new(0.05, 0.0, 0.0), Vec3::new(0.0, -0.04, 0.03), Vec3::new(-0.03, 0.03, 0.03)] {
            let moved = snap_center(c + off, dir);
            assert_eq!(moved, c, "{dir} {off}");
            assert_eq!(along(moved, dir).1, along(c, dir).1, "{dir} {off}: same projection");
        }
        let (view, clip) = along(c, dir);
        let right = view.inverse().transform_vector3(Vec3::X);
        let next = snap_center(c + right * TEXEL_M, dir);
        let p = c + Vec3::new(5.0, 1.0, -3.0);
        let (a, b) = (clip.project_point3(p), along(next, dir).1.project_point3(p));
        #[allow(clippy::cast_precision_loss)]
        let texel_clip = 2.0 / MAP_SIZE as f32;
        assert!(((a.x - b.x).abs() - texel_clip).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4, "{dir}: {a} {b}");
    }
}

/// SW-6 (twin of `sf_surface_bevy`'s shelter test): an occlusion redraw makes its casters visible
/// (Bevy extracts only meshes some view sees: a roof behind the camera dropped out of the map),
/// only on redraw frames, and only a caster's finest LOD level casts (SW-5d).
#[test]
fn occlusion_redraw_makes_its_casters_visible() {
    use bevy_camera::visibility::{InheritedVisibility, ViewVisibility, VisibilityRange};
    use bevy_camera::{Camera, Camera3d};
    use bevy_light::DirectionalLight;
    use bevy_transform::components::GlobalTransform;
    let mut app = App::new();
    app.insert_resource(Assets::<bevy_image::Image>::default());
    let rain = PrecipSlot { intensity: 0.5, wind_follow: 0.0, ..PrecipSlot::default() };
    app.insert_resource(Precip { slots: [Some(rain), None], ..Precip::default() });
    occlusion::build(&mut app);
    app.world_mut().spawn(DirectionalLight { shadow_maps_enabled: true, ..Default::default() });
    let eye = Vec3::new(10.0, 2.0, -4.0);
    let cam = app.world_mut().spawn((Camera::default(), Camera3d::default(), GlobalTransform::from_translation(eye))).id();
    let caster = |app: &mut App, at: Vec3, range: Option<VisibilityRange>| {
        let e = app
            .world_mut()
            .spawn((Mesh3d(Handle::default()), GlobalTransform::from_translation(at), InheritedVisibility::VISIBLE, ViewVisibility::HIDDEN))
            .id();
        if let Some(r) = range {
            app.world_mut().entity_mut(e).insert(r);
        }
        e
    };
    // Behind and above the camera (no frustum holds it), and a tree's two levels 15 m away.
    let roof = caster(&mut app, eye + Vec3::new(-3.0, 4.0, 2.0), None);
    let near = caster(&mut app, eye + Vec3::new(15.0, 0.0, 0.0), Some(VisibilityRange::abrupt(0.0, 20.0)));
    let far = caster(&mut app, eye + Vec3::new(15.0, 0.0, 0.0), Some(VisibilityRange::abrupt(20.0, 200.0)));
    // Somebody beside the camera, skin and helmet: they walk on, the map stays.
    let skin = caster(&mut app, eye + Vec3::X, None);
    app.world_mut().entity_mut(skin).insert(bevy_mesh::skinning::SkinnedMesh::default());
    let helmet = caster(&mut app, eye + Vec3::X, None);
    app.world_mut().entity_mut(helmet).insert(NoPrecipOcclusion);
    // BG-276: a static scene batch casts wherever its entity stands; another batch does not.
    let batch = || {
        let mesh = bevy_pbr::gpu_instance_batch::GpuBatchedMesh3d { mesh: Handle::default(), max_capacity: 1, ranges: Vec::new() };
        (mesh, GlobalTransform::from_translation(Vec3::X * 900.0), InheritedVisibility::VISIBLE, ViewVisibility::HIDDEN)
    };
    let scene = app.world_mut().spawn((batch(), sf_sky_bevy::sun_view::IndexedCasterBatch)).id();
    app.world_mut().spawn(batch());
    let visible = |app: &App, e| app.world().get::<ViewVisibility>(e).unwrap().get();
    app.update();
    let frame = app.world().resource::<occlusion::Frame>().clone();
    let req = frame.0.expect("first redraw");
    let mut ids: Vec<_> = req.casters.iter().map(|c| c.1.id()).collect();
    ids.sort_unstable();
    let mut expected = vec![roof, near, scene];
    expected.sort_unstable();
    assert_eq!(ids, expected, "the finest level only, nobody's body");
    assert!(visible(&app, roof) && visible(&app, near) && !visible(&app, far));
    // A small move (under the 6 m recenter): no redraw, nothing marked.
    for e in [roof, near] {
        *app.world_mut().get_mut::<ViewVisibility>(e).unwrap() = ViewVisibility::HIDDEN;
    }
    *app.world_mut().get_mut::<GlobalTransform>(cam).unwrap() = GlobalTransform::from_translation(eye + Vec3::X * 3.0);
    app.update();
    assert!(app.world().resource::<occlusion::Frame>().0.is_none());
    assert!(!visible(&app, roof));
    assert_eq!(app.world().resource::<PrecipOcclusionStats>().redraws, 1);
    // A cell that commits into the batch redraws the map, once, if it is near it.
    for (at, redraws) in [(Vec3::X * 5000.0, 1), (eye, 2)] {
        app.world_mut().write_message(sf_sky_bevy::sun_view::StaticCastersChanged { min: at - 4.0, max: at + 4.0 });
        for _ in 0..200 {
            app.update();
        }
        assert_eq!(app.world().resource::<PrecipOcclusionStats>().redraws, redraws, "a cell at {at}");
    }
}

/// SW-5d: the levels a fixed LOD distance picks (Bevy's `is_visible_at_all` at that distance),
/// for chains 0-30 / 30-120 / 120-400 m: 0 m the first, 150 m the third; no range always casts,
/// a proxy that starts beyond the distance never does.
#[test]
fn lod_casts_picks_the_level_at_the_fixed_distance() {
    use bevy_camera::visibility::VisibilityRange;
    let chain = [VisibilityRange::abrupt(0.0, 30.0), VisibilityRange::abrupt(30.0, 120.0), VisibilityRange::abrupt(120.0, 400.0)];
    let picks = |d: f32| chain.iter().map(|r| occlusion::lod_casts(Some(r), d)).collect::<Vec<_>>();
    assert_eq!(picks(occlusion::LOD_DISTANCE_M), [true, false, false]);
    assert_eq!(picks(150.0), [false, false, true]);
    assert!(occlusion::lod_casts(None, 0.0) && occlusion::lod_casts(None, 150.0));
    assert!(!occlusion::lod_casts(Some(&VisibilityRange::abrupt(400.0, 1.0e6)), occlusion::LOD_DISTANCE_M), "proxy only");
}

/// SW-5d: redraws centred 0, 16 and 48 m apart over one world draw the same casters: each
/// tree's finest level (0-30 m), never its 30-120 m level or its 400 m+ proxy, though the trees
/// stand 0-58 m from the centres (the SW-5 centre rule swapped levels between these redraws).
#[test]
fn occlusion_casters_are_the_finest_levels_for_any_centre() {
    use bevy_camera::visibility::{InheritedVisibility, ViewVisibility, VisibilityRange};
    use bevy_camera::{Camera, Camera3d};
    use bevy_light::DirectionalLight;
    use bevy_transform::components::GlobalTransform;
    let mut app = App::new();
    app.insert_resource(Assets::<bevy_image::Image>::default());
    let rain = PrecipSlot { intensity: 0.5, wind_follow: 0.0, ..PrecipSlot::default() };
    app.insert_resource(Precip { slots: [Some(rain), None], ..Precip::default() });
    occlusion::build(&mut app);
    app.world_mut().spawn(DirectionalLight { shadow_maps_enabled: true, ..Default::default() });
    let eye = Vec3::new(10.0, 2.0, -4.0);
    let cam = app.world_mut().spawn((Camera::default(), Camera3d::default(), GlobalTransform::from_translation(eye))).id();
    let spawn = |app: &mut App, at: Vec3, range: VisibilityRange| {
        app.world_mut()
            .spawn((Mesh3d(Handle::default()), GlobalTransform::from_translation(at), InheritedVisibility::VISIBLE, ViewVisibility::HIDDEN, range))
            .id()
    };
    let mut finest = Vec::new();
    for x in [-10.0, 0.0, 10.0, 20.0] {
        let at = eye + Vec3::new(x, 0.0, 3.0);
        finest.push(spawn(&mut app, at, VisibilityRange::abrupt(0.0, 30.0)));
        spawn(&mut app, at, VisibilityRange::abrupt(30.0, 120.0));
        spawn(&mut app, at, VisibilityRange::abrupt(400.0, 1.0e6));
    }
    finest.sort_unstable();
    let mut sets = Vec::new();
    for dx in [0.0, 16.0, 48.0] {
        *app.world_mut().get_mut::<GlobalTransform>(cam).unwrap() = GlobalTransform::from_translation(eye + Vec3::X * dx);
        app.update();
        let req = app.world().resource::<occlusion::Frame>().0.clone().expect("a move past the recenter redraws");
        let mut ids: Vec<_> = req.casters.iter().map(|c| c.1.id()).collect();
        ids.sort_unstable();
        sets.push(ids);
    }
    for (ids, dx) in sets.iter().zip([0, 16, 48]) {
        assert_eq!(ids, &finest, "centre {dx} m on: the finest levels only");
    }
}

#[test]
fn floor_defaults_off_and_packs_the_plane() {
    let rain = PrecipSlot { intensity: 1.0, ..PrecipSlot::default() };
    let none = Precip::default();
    assert_eq!(none.floor, None, "no floor by default");
    assert_eq!(layer_params(&rain, 0, &none, 14.0, Vec3::ZERO, 0.0).clip, Vec4::ZERO, "default: the shader's floor test is off");
    let sea = Precip { floor: Some(-3.5), ..Precip::default() };
    assert_eq!(layer_params(&rain, 1, &sea, 14.0, Vec3::ZERO, 0.0).clip, Vec4::new(-3.5, 1.0, 0.0, 0.0));
}

#[test]
fn shader_kills_drops_below_the_floor() {
    let wesl = include_str!("shaders/precip.wesl");
    // The uniform's last field matches `PrecipParams::clip`.
    let params = wesl.split("struct PrecipParams {").nth(1).unwrap().split('}').next().unwrap();
    let fields: Vec<&str> = params.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")).collect();
    assert_eq!(fields, ["volume: vec4<f32>,", "offset: vec4<f32>,", "velocity: vec4<f32>,", "look: vec4<f32>,", "color: vec4<f32>,", "clip: vec4<f32>,"]);
    // Off (clip.y 0, the default) never kills; on, the drop's lower end under clip.x does.
    let floor = wesl.split("fn below_floor(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(floor.contains("if precip.clip.y < 0.5 {\n        return false;"), "{floor}");
    assert!(floor.contains("return p.y - reach < precip.clip.x;"), "{floor}");
    // Same kill path as the shelter test (a degenerate position).
    let vertex = wesl.split("fn vertex(").nth(1).unwrap();
    assert!(vertex.contains("if occluded(p) || below_floor(p, reach) {\n        return out;"), "{vertex}");
}

/// WT-4a (`water-translucents.md`): the streaks bind the view medium at the material's binding 7
/// (`PrecipMaterial::fog_medium`, `textureLoad`: not filterable) and fog through `view_fog` at
/// their world position (the water's fog while the view is in it, else the froxel fog). The shared
/// include itself links and validates in `sf_lod_bevy` and `sf_surface_bevy`'s shader tests.
#[test]
fn shader_fogs_through_the_view_medium() {
    let wesl = include_str!("shaders/precip.wesl");
    assert!(wesl.contains("@binding(7) var fog_medium: texture_2d<f32>;"));
    assert!(wesl.contains("out.world_position = p;"));
    assert!(wesl.contains("view_fog(fog_volume, fog_sampler, fog_params, fog_medium, view.world_from_clip, uv, view.world_position, in.world_position, view.exposure)"));
    assert!(!wesl.contains("froxel_fog_lookup("), "the bare air lookup skips the water");
    let lib = include_str!("lib.rs");
    assert!(lib.contains("#[texture(7, sample_type = \"float\", filterable = false)]\n    pub fog_medium:"));
}

/// A rain map whose casters were skipped (their shadow pipelines still building) is drawn again when
/// it can be, though the camera stands still; a drawn one is left alone (gi.md O1 "First capture").
#[test]
fn an_empty_redraw_is_asked_for_again() {
    use bevy_camera::{Camera, Camera3d};
    use bevy_light::DirectionalLight;
    use bevy_transform::components::GlobalTransform;
    use sf_sky_bevy::sun_view::{Capture, SunViewReport};
    let mut app = App::new();
    app.insert_resource(Assets::<bevy_image::Image>::default());
    let rain = PrecipSlot { intensity: 0.5, wind_follow: 0.0, ..PrecipSlot::default() };
    app.insert_resource(Precip { slots: [Some(rain), None], ..Precip::default() });
    occlusion::build(&mut app);
    let report = SunViewReport::<occlusion::Frame>::new(true);
    app.insert_resource(report.clone());
    app.world_mut().spawn(DirectionalLight { shadow_maps_enabled: true, ..Default::default() });
    app.world_mut().spawn((Camera::default(), Camera3d::default(), GlobalTransform::default()));
    let mut redraws = || {
        app.update();
        app.update();
        app.world().resource::<PrecipOcclusionStats>().redraws
    };
    assert_eq!(redraws(), 1);
    report.tell(1, Capture::Waiting);
    assert_eq!(redraws(), 1, "it would be empty again");
    report.tell(1, Capture::Redraw);
    assert_eq!(redraws(), 2, "once: the second request is another one");
    report.tell(2, Capture::Drawn);
    assert_eq!(redraws(), 2);
}

/// Switched off in a running game, neither system runs, nothing is drawn and no map is asked for; switched on it all comes
/// back, with a new map though the camera never moved. The weather's own state is not touched.
#[test]
fn switched_off_nothing_of_it_runs() {
    use bevy_app::{PostUpdate, PreUpdate};
    use bevy_camera::Camera;
    use bevy_light::DirectionalLight;
    use bevy_transform::components::GlobalTransform;
    use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

    #[derive(Resource, Default)]
    struct Asked(u32);
    let mut app = App::new();
    let mut materials = Assets::<PrecipMaterial>::default();
    let material = materials.add(PrecipMaterial {
        params: PrecipParams::default(),
        fog_params: Vec4::ZERO,
        fog_volume: Handle::default(),
        occ_clip: bevy_math::Mat4::IDENTITY,
        occ_params: Vec4::ZERO,
        occ_map: Handle::default(),
        fog_medium: Handle::default(),
        lamps: PrecipLamps::default(),
    });
    let rain = PrecipSlot { intensity: 1.0, ..PrecipSlot::default() };
    app.add_plugins(TunablesPlugin)
        .insert_resource(materials)
        .insert_resource(Precip { slots: [Some(rain), None], ..Precip::default() })
        .init_resource::<Time>()
        .init_resource::<PrecipStats>()
        .init_resource::<Asked>()
        .insert_resource(sf_sky_bevy::sun_view::SunViewReport::<occlusion::Frame>::new(false))
        .insert_resource(TranslucentFog { volume: Handle::default(), params: Vec4::ZERO })
        .insert_resource(PrecipOcclusion { image: Handle::default(), clip_from_world: bevy_math::Mat4::IDENTITY, params: Vec4::ZERO });
    add_switch(&mut app);
    occlusion::add_update(&mut app);
    add_update(&mut app);
    // What the renderer would see at the end of a frame.
    app.add_systems(PostUpdate, |frame: Res<occlusion::Frame>, mut asked: ResMut<Asked>| asked.0 += u32::from(frame.0.is_some()));
    // The rain leans more each frame, so that the boxes' material changes whenever their system runs.
    app.add_systems(PreUpdate, |mut precip: ResMut<Precip>| precip.wind.x += 0.001);
    let layer = app.world_mut().spawn((PrecipLayer::default(), MeshMaterial3d(material.clone()), Visibility::Hidden)).id();
    app.world_mut().spawn((bevy_camera::Camera3d::default(), Camera::default(), GlobalTransform::IDENTITY));
    app.world_mut().spawn(DirectionalLight { shadow_maps_enabled: true, ..Default::default() });

    let look = |app: &App| {
        let world = app.world();
        let params = world.resource::<Assets<PrecipMaterial>>().get(&material).expect("material").params;
        (*world.get::<Visibility>(layer).expect("a box"), world.resource::<PrecipStats>().drops, world.resource::<PrecipOcclusion>().params.x, world.resource::<Asked>().0, params)
    };
    let switch = |app: &mut App, value: &str| {
        app.world_mut().write_message(SetTunable::new("weather.precip.enabled".to_owned(), value, SetBy::Console));
    };
    for _ in 0..3 {
        app.update();
    }
    let on = look(&app);
    assert_eq!((on.0, on.2, on.3), (Visibility::Inherited, 1.0, 1), "one map, held while nothing moves");
    assert!(on.1 > 0);
    // Off right after a redraw was asked for: it must not be asked for ever after.
    app.world_mut().resource_mut::<PrecipOcclusion>().params = Vec4::ZERO;
    app.update();
    assert_eq!(look(&app).3, 2);
    switch(&mut app, "off");
    app.update();
    let off = look(&app);
    assert_eq!((off.0, off.1, off.2, off.3), (Visibility::Hidden, 0, 0.0, 2));
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(look(&app), off, "nothing ran");
    let precip = app.world().resource::<Precip>();
    assert!(precip.enabled && precip.slots[0].is_some(), "it still rains, unseen");
    switch(&mut app, "on");
    app.update();
    app.update();
    let again = look(&app);
    assert_eq!((again.0, again.2, again.3), (Visibility::Inherited, 1.0, 3), "a new map");
    assert_ne!(again.4, off.4);
}

/// With the switch on, the boxes know the lamps near the eye, strongest first and counted from it; without it, or while nothing falls, none.
#[test]
fn the_drops_know_the_lamps_near_the_eye() {
    use bevy_app::Update;
    use bevy_camera::Camera;
    use bevy_light::PointLight;
    use bevy_transform::components::GlobalTransform;

    let mut app = App::new();
    let rain = PrecipSlot { intensity: 1.0, ..PrecipSlot::default() };
    app.insert_resource(Precip { slots: [Some(rain), None], ..Precip::default() }).insert_resource(ByLamps(true)).init_resource::<PrecipLamps>().add_systems(Update, find_lamps);
    app.world_mut().spawn((bevy_camera::Camera3d::default(), Camera::default(), GlobalTransform::from_translation(Vec3::X * 100.0)));
    for (at, intensity) in [(130.0, 1000.0), (104.0, 1000.0), (103.0, 0.0)] {
        app.world_mut().spawn((PointLight { intensity, range: 12.0, ..PointLight::default() }, GlobalTransform::from_translation(Vec3::X * at), InheritedVisibility::VISIBLE));
    }
    let known = |app: &mut App| {
        app.update();
        *app.world().resource::<PrecipLamps>()
    };
    let two = known(&mut app);
    assert_eq!((two.tint.w, two.at[0], two.at[1]), (2.0, Vec4::new(4.0, 0.0, 0.0, 12.0), Vec4::new(30.0, 0.0, 0.0, 12.0)));
    assert!(two.candela[0].x > 0.0 && two.candela[2] == Vec4::ZERO);
    app.insert_resource(ByLamps(false));
    assert_eq!(known(&mut app), PrecipLamps::default());
    app.insert_resource(ByLamps(true));
    assert_eq!(known(&mut app), two);
    app.insert_resource(Precip::default());
    assert_eq!(known(&mut app), PrecipLamps::default());
}
