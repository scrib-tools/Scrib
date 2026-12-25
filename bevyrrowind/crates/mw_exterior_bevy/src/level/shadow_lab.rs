//! The sun-shadow lab (`levels/shadow-lab.ron`, scene `level-shadow-lab`; shadow fix pass ROADMAP
//! 1.38): thin tall casters on flat ground at 8, 50 and 100 m from the floating origin's cell
//! centre. The game clock runs from the start (a scene's clock starts paused,
//! `mw_devtools_bevy::live_ab`), so the sun turns while the owner watches the shadows; scene
//! `level-shadow-lab`'s live A/B (`ab:` in `scenes.ron`, Tab) switches `shadow.sun.step`.
//!
//! The lantern corner (shadow fix F2, scene `level-shadow-lab-lantern`, SH-36): `B` carries the
//! placed street light to the other end of its 2 m track at a walking pace and puts it down, `I`
//! sways it slowly in place (an unmarked carry under the old 1 mm-per-frame still test); one line
//! says which. That scene's A/B switches `shadow.lamp.cache.settle_handover`.
//!
//! The cage corner (shadow fix F4, scene `level-shadow-lab-cage`, SH-38): a second placed street
//! light behind a bar lattice 0.9 m in front of a wall, the camera about 2 m away, so the bars'
//! shadows on the wall show the lamp shadow's resolution and filter. That scene's A/B switches
//! `shadow.lamp.atlas.screen_tiers` (screen-size tiers up to 1024 with a world-size kernel, or the
//! old distance tiers up to 512 with one texel radius).
//!
//! The kernel view (shadow fix F6, scene `level-shadow-lab-kernel`, SH-40): the near cluster's
//! lattice, pickets and posts from 3 m up at 5 m, the clock held (the sun still, so only the filter
//! changes) and no lantern keys; its A/B switches `shadow.filter.stable` (the DLSS-stable kernels or
//! the per-frame temporal one). `level-shadow-lab-cage-kernel` (SH-41) is the same A/B on the cage's
//! lamp shadows.
//!
//! The movers (shadow fix F7, scene `level-shadow-lab-movers`, SH-42): an arm turning on a post and a
//! sliding block 17 m from camera `movers`, in the second sun cascade the far-cascade hold keeps,
//! clock held; its A/B switches `shadow.sun.hold.movers` (movers redraw their held cascade, or step at
//! the hold's every-4th-frame rate).
//!
//! The contact corner (shadow fix F8, scene `level-shadow-lab-contact`, SH-43): small things on a
//! table beside a placed candle and a standing figure's feet under a third street light, clock held,
//! no lantern keys; its A/B switches `shadow.lamp.bias.texel` (bias in texels of the lamp's tile, a
//! 5 cm near plane and the lamp's own model out of its shadow, or the old 8 cm bias and 25 cm near
//! plane).

use bevy::prelude::*;
use mw_assets::lights::CarriedLight;
use sf_sky_bevy::GameClock;

/// The level's name (`levels/shadow-lab.ron`).
pub const NAME: &str = "shadow-lab";

/// The lantern's track, metres east of where it is placed.
const TRACK_M: f32 = 2.0; // tunables: const (fixture: the test scene's track)
/// Its carry speed (a walk), m/s.
const CARRY_M_PER_S: f32 = 1.3; // tunables: const (fixture: the test scene's carry)
/// The sway: amplitude (m) and period (s); peak 3 cm/s, 0.26 mm per frame at 120 fps.
const SWAY_M: f32 = 0.015; // tunables: const (fixture: the test scene's sway)
const SWAY_PERIOD_S: f32 = 3.0; // tunables: const (fixture: the test scene's sway)
/// The movers (F7, SH-42): the arm's turn rate (rad/s; 1.4 m/s at its 1.2 m tip), the block's
/// slide amplitude (m) and period (s; peak 1.6 m/s, a walk).
const ARM_RAD_PER_S: f32 = 1.2; // tunables: const (fixture: the test scene's mover)
const BLOCK_SLIDE_M: f32 = 1.5; // tunables: const (fixture: the test scene's mover)
const BLOCK_PERIOD_S: f32 = 6.0; // tunables: const (fixture: the test scene's mover)

/// The cameras whose scene holds still (F6): the clock stays paused and the lantern keys are off.
const STILL_CAMERAS: [&str; 3] = ["kernel", "movers", "contact"];

/// Adds the lab's systems for the scene that opened it at `camera`.
pub fn add(app: &mut App, camera: &str) {
    app.add_systems(Update, animate_movers);
    if STILL_CAMERAS.iter().any(|c| c.eq_ignore_ascii_case(camera)) {
        return;
    }
    app.init_resource::<Lantern>().add_systems(Startup, spawn_line).add_systems(Update, (run_clock, move_lantern));
}

/// The lantern mover's state.
#[derive(Resource, Default)]
struct Lantern {
    /// The placed light's model root and where it was placed (found once it spawned).
    root: Option<(Entity, Vec3)>,
    /// Along the track, metres, and where it is carried to.
    at_m: f32,
    to_m: f32,
    /// Swaying since this many seconds (`None`: not swaying).
    sway_s: Option<f32>,
}

impl Lantern {
    fn state(&self) -> &'static str {
        if (self.to_m - self.at_m).abs() > f32::EPSILON {
            "carried"
        } else if self.sway_s.is_some() {
            "swaying"
        } else {
            "put down"
        }
    }
}

/// The lantern corner's one line.
#[derive(Component)]
struct LanternLine;

fn spawn_line(mut commands: Commands) {
    commands.spawn((
        LanternLine,
        Text::new(""),
        TextFont::from_font_size(13.0),
        TextColor(Color::srgb(0.95, 0.95, 0.85)),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node { position_type: PositionType::Absolute, bottom: Val::Px(6.0), left: Val::Px(6.0), padding: UiRect::all(Val::Px(6.0)), ..Node::default() },
    ));
}

/// `B` carries the lantern along its track (and back), `I` toggles its sway; moves its model root
/// (the light is its child, as in a cell) and writes the line.
fn move_lantern(
    time: Res<Time>,
    input: Option<Res<ButtonInput<KeyCode>>>,
    mut lantern: ResMut<Lantern>,
    mut roots: Query<(Entity, &mut Transform, &GlobalTransform), With<CarriedLight>>,
    mut line: Query<&mut Text, With<LanternLine>>,
) {
    // The lantern corner's light, not the cage corner's (F4, 20 m further south) nor the contact
    // corner's candle: the placed light with the smallest world z, picked again while the lantern
    // is idle (they spawn late). World z, not the root's own: a carryable light (the candle)
    // spawns under an item pivot, so its root sits at the pivot's origin (BG-110).
    let idle = lantern.sway_s.is_none() && lantern.to_m.abs() < f32::EPSILON && lantern.at_m.abs() < f32::EPSILON;
    if lantern.root.is_none() || idle {
        lantern.root = roots
            .iter()
            .min_by(|a, b| a.2.translation().z.total_cmp(&b.2.translation().z))
            .map(|(e, t, _)| (e, t.translation));
    }
    let Some((root, home)) = lantern.root else { return };
    if let Some(input) = input {
        if input.just_pressed(KeyCode::KeyB) {
            lantern.to_m = if lantern.to_m > 0.0 { 0.0 } else { TRACK_M };
        }
        if input.just_pressed(KeyCode::KeyI) {
            lantern.sway_s = if lantern.sway_s.is_some() { None } else { Some(0.0) };
        }
    }
    let dt = time.delta_secs();
    let step = CARRY_M_PER_S * dt;
    lantern.at_m += (lantern.to_m - lantern.at_m).clamp(-step, step);
    if let Some(t) = lantern.sway_s.as_mut() {
        *t += dt;
    }
    let sway = lantern.sway_s.map_or(0.0, |t| SWAY_M * (core::f32::consts::TAU * t / SWAY_PERIOD_S).sin());
    if let Ok((_, mut transform, _)) = roots.get_mut(root) {
        let to = home + Vec3::X * (lantern.at_m + sway);
        if transform.translation != to {
            transform.translation = to;
        }
    }
    let text = format!("B carry lantern   I sway   lantern: {}", lantern.state());
    for mut line in &mut line {
        if line.0 != text {
            line.0.clone_from(&text);
        }
    }
}


/// Turns `mover-arm` about its post and slides `mover-block` and `lantern-mover` (BG-112) back and
/// forth along x (F7, SH-42); marks them movable for the lamp shadows (level geometry is static),
/// from where the level placed them, on the app's time (the game clock may be held).
fn animate_movers(
    mut commands: Commands,
    time: Res<Time>,
    mut objects: Query<(Entity, &Name, &mut Transform), With<super::LevelObject>>,
    mut placed: Local<Vec<(Entity, Transform)>>,
) {
    let t = time.elapsed_secs();
    for (entity, name, mut transform) in &mut objects {
        let home = match placed.iter().find(|(e, _)| *e == entity) {
            Some((_, home)) => *home,
            None if matches!(name.as_str(), "mover-arm" | "mover-block" | "lantern-mover") => {
                placed.push((entity, *transform));
                commands.entity(entity).insert(sf_sky_bevy::lamp_cache::LampShadowMobility::Movable);
                *transform
            }
            None => continue,
        };
        match name.as_str() {
            "mover-arm" => transform.rotation = home.rotation * Quat::from_rotation_y(ARM_RAD_PER_S * t),
            "mover-block" | "lantern-mover" => {
                transform.translation = home.translation + Vec3::X * BLOCK_SLIDE_M * (core::f32::consts::TAU * t / BLOCK_PERIOD_S).sin();
            }
            _ => {}
        }
    }
}
/// Resumes the game clock once, at the game's own time scale (Morrowind's 30 by default: the
/// sun's 0.125 deg/s at which BG-2 was seen; the viewer's `T` key speeds it up).
fn run_clock(clock: Option<ResMut<GameClock>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    if let Some(mut clock) = clock {
        clock.paused = false;
        *done = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_level::Level;
    use sf_sky_bevy::SunDirectionStepping;
    use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

    fn level() -> Level {
        super::super::find(NAME).expect("shadow-lab parses").1
    }

    fn object_x(level: &Level, name: &str) -> f32 {
        level.objects.iter().find(|o| o.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("{name}")).at.x
    }

    #[test]
    fn casters_near_and_100_m_from_the_origin_under_the_sky() {
        let level = level();
        assert!(level.interior.is_none(), "open sky: the sun casts");
        for (cluster, x) in [("near", 0.0), ("mid", 50.0), ("far", 100.0)] {
            assert!((object_x(&level, &format!("{cluster}-post-8")) - (x - 2.0)).abs() < 1e-4, "{cluster}");
            assert!(level.cameras.iter().any(|c| c.name == cluster), "camera {cluster}");
        }
    }

    /// The owner check is reachable: the registry's scene opens this level at the far cluster with
    /// a fixed weather and switches `shadow.sun.step` live (the registry itself parses in the app's
    /// `scenes` tests), and the tunable reaches the sky's light step.
    #[test]
    fn scene_switches_the_sun_step_live() {
        let registry = mw_base::GAME.text("scenes.ron");
        let start = registry.find("name: \"level-shadow-lab\"").expect("scene level-shadow-lab");
        let entry = &registry[start..start + registry[start..].find("\n        ),").expect("entry end")];
        for needle in [
            "level: \"shadow-lab\"",
            "camera: \"far\"",
            "\"--weather\", \"clear\"",
            "set: \"shadow.sun.step\"",
            "value: \"true\"",
            "value: \"false\"",
        ] {
            assert!(entry.contains(needle), "level-shadow-lab lacks {needle}");
        }

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TunablesPlugin)).init_resource::<SunDirectionStepping>();
        sf_sky_bevy::bind_sun_step_tunables(&mut app);
        app.update();
        assert!(app.world().resource::<SunDirectionStepping>().0.enabled, "arm A: stepped");
        app.world_mut().write_message(SetTunable::new("shadow.sun.step", "false", SetBy::Console));
        app.update();
        assert!(!app.world().resource::<SunDirectionStepping>().0.enabled, "arm B: continuous");
    }

    #[test]
    fn the_clock_runs_from_the_start() {
        let mut app = App::new();
        let mut clock = GameClock::default();
        clock.paused = true;
        app.add_plugins(MinimalPlugins).insert_resource(clock);
        add(&mut app, "lantern");
        app.update();
        assert!(!app.world().resource::<GameClock>().paused);
        // Once: a later pause (the viewer's `P`) stays.
        app.world_mut().resource_mut::<GameClock>().paused = true;
        app.update();
        assert!(app.world().resource::<GameClock>().paused);
    }

    /// SH-36 is reachable: the lantern corner (a placed light, a wall, loose statics, its camera),
    /// the scene that opens it at night with the hand-over A/B, and that tunable reaching the lamp
    /// shadow cache live.
    #[test]
    fn the_lantern_corner_and_its_scene_switch_the_handover_live() {
        let level = level();
        assert!(level.placed.iter().any(|p| p.id == "light_de_streetlight_01"), "the placed lantern");
        for name in ["lantern-wall", "lantern-crate-w", "lantern-stool", "lantern-post"] {
            assert!(level.objects.iter().any(|o| o.name.as_deref() == Some(name)), "{name}");
        }
        assert!(level.cameras.iter().any(|c| c.name == "lantern"), "camera lantern");

        let registry = mw_base::GAME.text("scenes.ron");
        let start = registry.find("name: \"level-shadow-lab-lantern\"").expect("scene level-shadow-lab-lantern");
        let entry = &registry[start..start + registry[start..].find("\n        ),").expect("entry end")];
        for needle in [
            "level: \"shadow-lab\"",
            "camera: \"lantern\"",
            "hour: 22.0",
            "\"--weather\", \"clear\"",
            "set: \"shadow.lamp.cache.settle_handover\"",
            "SH-36",
        ] {
            assert!(entry.contains(needle), "level-shadow-lab-lantern lacks {needle}");
        }

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TunablesPlugin, sf_sky_bevy::PointShadowPlugin));
        app.update();
        let handover = |app: &App| app.world().resource::<sf_sky_bevy::lamp_cache::LampShadowCache>().config.settle_handover;
        assert!(handover(&app), "arm A: hand-over");
        app.world_mut().write_message(SetTunable::new("shadow.lamp.cache.settle_handover", "false", SetBy::Console));
        app.update();
        assert!(!handover(&app), "arm B: the old fade from 0");
    }

    /// SH-44 is reachable: the lantern corner opens with the v2 lamp shadows on Tab, and that
    /// tunable reaches the v2 host live (local-shadows v2 L3).
    #[test]
    fn the_lantern_corner_switches_the_v2_lamp_shadows_live() {
        let registry = mw_base::GAME.text("scenes.ron");
        let start = registry.find("name: \"level-shadow-lab-lantern-v2\"").expect("scene level-shadow-lab-lantern-v2");
        let entry = &registry[start..start + registry[start..].find("
        ),").expect("entry end")];
        for needle in ["level: \"shadow-lab\"", "camera: \"lantern\"", "hour: 22.0", "set: \"shadow.lamp.v2\"", "a: (value: \"true\"", "SH-44"] {
            assert!(entry.contains(needle), "level-shadow-lab-lantern-v2 lacks {needle}");
        }
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TunablesPlugin, sf_sky_bevy::PointShadowPlugin));
        app.update();
        let v2 = |app: &App| app.world().resource::<sf_sky_bevy::local_shadows::LocalShadowsSettings>().v2;
        assert!(v2(&app), "on by default (owner 2026-11-30)");
        app.world_mut().write_message(SetTunable::new("shadow.lamp.v2", "false", SetBy::Console));
        app.update();
        assert!(!v2(&app), "arm B: the v1 lamp cache");
        app.world_mut().write_message(SetTunable::new("shadow.lamp.v2", "true", SetBy::Console));
        app.update();
        assert!(v2(&app), "arm A: the v2 host");
    }

    /// The lantern corner shows both lamp layers (BG-112): its level boxes are world statics
    /// (the static layer) and `lantern-mover`, which the lab slides between the lamp and the
    /// wall, is a moving caster drawn over it.
    #[test]
    fn the_lantern_corner_has_world_statics_and_a_mover_between_lamp_and_wall() {
        use sf_sky_bevy::lamp_cache::LampShadowMobility;
        let level = level();
        let mover = level.objects.iter().find(|o| o.name.as_deref() == Some("lantern-mover")).expect("lantern-mover");
        let wall = level.objects.iter().find(|o| o.name.as_deref() == Some("lantern-wall")).expect("lantern-wall");
        assert!(mover.dynamic.is_none() && !mover.collide, "a scripted mover, no physics body");
        assert!(mover.at.z > wall.at.z && mover.at.z < 20.0, "between the wall and the lamp (z 20)");

        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_systems(Update, animate_movers);
        // As `level.rs` spawns level geometry.
        let spawn = |app: &mut App, name: &str, at: Vec3| {
            app.world_mut()
                .spawn((Name::new(name.to_owned()), super::super::LevelObject, Transform::from_translation(at), LampShadowMobility::Static))
                .id()
        };
        let crate_ = spawn(&mut app, "lantern-crate-w", Vec3::new(-1.6, 0.0, 19.0));
        let moving = spawn(&mut app, "lantern-mover", mover.at);
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.update();
        let mark = |app: &App, e: Entity| *app.world().get::<LampShadowMobility>(e).expect("marked");
        assert_eq!(mark(&app, crate_), LampShadowMobility::Static, "a level box stays a world static");
        assert_eq!(mark(&app, moving), LampShadowMobility::Movable, "the mover is drawn over the static layer");
        let x = app.world().get::<Transform>(moving).expect("transform").translation.x;
        assert!((x - mover.at.x).abs() > 0.0 && (x - mover.at.x).abs() <= BLOCK_SLIDE_M + 1e-4, "it slides within its track: {x}");
    }

    /// SH-55 is reachable (BG-120): over the level's own geometry the noon sun reaches what one lamp of `lamp-porch` lights
    /// and nothing of what the other does, and its scene switches the gate live.
    #[test]
    fn the_porch_lamp_hangs_in_the_shade_and_its_twin_in_the_sun() {
        use sf_controller::{StaticShape, StaticWorld, SurfaceNames};
        use sf_coords::WorldPos;
        let level = super::super::find("lamp-porch").expect("lamp-porch parses").1;
        assert!(level.cameras.iter().any(|c| c.name == "both"), "camera both");
        let mut world = StaticWorld::new(WorldPos::from_f64(bevy::math::DVec3::ZERO));
        for object in &level.objects {
            let mesh = sf_level_bevy::place::collision(object, &object.mesh(), &mut SurfaceNames::default());
            let shape = StaticShape::new(&mesh).expect("a solid object");
            world.insert(&std::sync::Arc::new(shape), sf_coords::WorldTransform::from_pos(WorldPos::from_f64(object.at.as_dvec3())));
        }
        world.rebuild();
        let sky = sf_sky_bevy::sf_sky::SkySettings::default();
        let noon = sky.evaluate(&sf_sky_bevy::sf_sky::SkyClock::at(172.0, 12.0, &sky.calendar), &sf_sky_bevy::sf_sky::Weather::default());
        let settings = sf_lamp_place_bevy::LampPlaceSettings::default();
        let rig = level.lights.as_ref().expect("two lamps");
        let mut sun = Vec::new();
        for at in rig.positions(0.0) {
            let place = sf_lamp_place_bevy::place_of(&world, WorldPos::from_f64(at.as_dvec3()), 4.0 * rig.radius, Some(noon.sun.direction), &settings);
            sun.push((at.x > 0.0, place.expect("ground under it").day.beam));
        }
        sun.sort_unstable();
        assert_eq!(sun, [(false, true), (true, false)], "(under the roof, in the sun)");

        let registry = mw_base::GAME.text("scenes.ron");
        let start = registry.find("name: \"level-lamp-porch\"").expect("scene level-lamp-porch");
        let entry = &registry[start..start + 1200];
        for needle in ["level: \"lamp-porch\"", "camera: \"both\"", "hour: 12.0", "set: \"shadow.lamp.day_gate.by_sight\"", "SH-55"] {
            assert!(entry.contains(needle), "level-lamp-porch lacks {needle}");
        }
    }

    /// SH-38 is reachable (F4): the cage corner (a wall, a bar lattice, a second placed light, its
    /// camera), the scene that opens it at night with the screen-tier A/B, and that tunable
    /// reaching the lamp atlas live.
    #[test]
    fn the_cage_corner_and_its_scene_switch_the_screen_tiers_live() {
        let level = level();
        assert_eq!(level.placed.iter().filter(|p| p.id == "light_de_streetlight_01").count(), 4, "lantern, cage, contact and attach lights");
        for name in ["cage-wall", "cage-bar-v-0", "cage-bar-v-12", "cage-bar-h-6"] {
            assert!(level.objects.iter().any(|o| o.name.as_deref() == Some(name)), "{name}");
        }
        assert!(level.cameras.iter().any(|c| c.name == "cage"), "camera cage");

        let registry = mw_base::GAME.text("scenes.ron");
        let start = registry.find("name: \"level-shadow-lab-cage\"").expect("scene level-shadow-lab-cage");
        let entry = &registry[start..start + registry[start..].find("
        ),").expect("entry end")];
        for needle in ["level: \"shadow-lab\"", "camera: \"cage\"", "hour: 22.0", "\"--weather\", \"clear\"", "set: \"shadow.lamp.atlas.screen_tiers\"", "SH-38"] {
            assert!(entry.contains(needle), "level-shadow-lab-cage lacks {needle}");
        }

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TunablesPlugin, sf_sky_bevy::PointShadowPlugin));
        app.update();
        let tiers = |app: &App| app.world().resource::<sf_sky_bevy::LampShadowAtlas>().config.screen_tiers;
        assert!(tiers(&app), "arm A: screen tiers");
        app.world_mut().write_message(SetTunable::new("shadow.lamp.atlas.screen_tiers", "false", SetBy::Console));
        app.update();
        assert!(!tiers(&app), "arm B: the old distance tiers");
    }

    /// SH-39 is reachable (F5): the close camera by the near post and figure, the scene that opens it
    /// at noon with the split A/B, and the split reaching the sun's cascades live.
    #[test]
    fn the_close_sun_view_and_its_scene_switch_the_split_live() {
        let level = level();
        assert!(level.objects.iter().any(|o| o.name.as_deref() == Some("near-figure")), "the figure");
        let close = level.cameras.iter().find(|c| c.name == "close").expect("camera close");
        assert!((close.eye - Vec3::new(-3.0, 1.5, -6.0)).length() < 3.0, "within 3 m of the 5 m post");
        assert!((close.eye - Vec3::new(-2.5, 0.9, -5.0)).length() < 2.1, "about 2 m from the figure");

        let registry = mw_base::GAME.text("scenes.ron");
        let start = registry.find("name: \"level-shadow-lab-sun-near\"").expect("scene level-shadow-lab-sun-near");
        let entry = &registry[start..start + registry[start..].find("
        ),").expect("entry end")];
        for needle in ["camera: \"close\"", "hour: 12.0", "\"--weather\", \"clear\"", "set: \"shadow.sun.split_lambda\"", "value: \"0.92\"", "value: \"0.8\"", "SH-39"] {
            assert!(entry.contains(needle), "level-shadow-lab-sun-near lacks {needle}");
        }
    }

    /// SH-40 and SH-41 are reachable (F6): the kernel camera over the near cluster's lattice and
    /// pickets, its scene that holds the clock (no lab systems: the clock stays paused, no lantern
    /// keys), both scenes' filter A/B, and that tunable switching a DLSS view's shadow filter live
    /// between the stable kernels (Gaussian) and the temporal one.
    #[test]
    fn the_kernel_scenes_hold_still_and_switch_the_filter_live() {
        use bevy::light::ShadowFilteringMethod;
        let level = level();
        let kernel = level.cameras.iter().find(|c| c.name == "kernel").expect("camera kernel");
        let lattice = level.objects.iter().find(|o| o.name.as_deref() == Some("near-lattice-x-2")).expect("lattice").at;
        let picket = level.objects.iter().find(|o| o.name.as_deref() == Some("near-picket-4")).expect("picket").at;
        assert!((kernel.eye - lattice).length() < 6.5 && (kernel.eye - picket).length() < 6.5, "within the first sun cascade (10.9 m)");

        let registry = mw_base::GAME.text("scenes.ron");
        for (scene, camera, hour, check) in [("level-shadow-lab-kernel", "kernel", "15.5", "SH-40"), ("level-shadow-lab-cage-kernel", "cage", "22.0", "SH-41")] {
            let start = registry.find(&format!("name: \"{scene}\"")).unwrap_or_else(|| panic!("scene {scene}"));
            let entry = &registry[start..start + registry[start..].find("\n        ),").expect("entry end")];
            let camera = format!("camera: \"{camera}\"");
            let hour = format!("hour: {hour}");
            let check = format!("\"{check}\"");
            for needle in ["level: \"shadow-lab\"", camera.as_str(), hour.as_str(), "\"--weather\", \"clear\"", "set: \"shadow.filter.stable\"", check.as_str()] {
                assert!(entry.contains(needle), "{scene} lacks {needle}");
            }
        }

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TunablesPlugin, sf_sky_bevy::ShadowQualityPlugin))
            .init_resource::<sf_sky_bevy::SkyRenderOptions>()
            .init_resource::<sf_sky_bevy::UpscalingSetting>();
        add(&mut app, "kernel");
        assert!(!app.world().contains_resource::<Lantern>(), "the kernel view adds no clock or lantern systems");
        let camera = app.world_mut().spawn(sf_sky_bevy::ViewQualityCamera).id();
        app.world_mut().write_message(SetTunable::new("render.upscaling", "quality", SetBy::Console));
        app.update();
        app.update();
        let filter = |app: &App| app.world().get::<ShadowFilteringMethod>(camera).copied();
        assert_eq!(filter(&app), Some(ShadowFilteringMethod::Temporal), "default under DLSS: the temporal kernel (F6 reverted, SH-40)");
        app.world_mut().write_message(SetTunable::new("shadow.filter.stable", "true", SetBy::Console));
        app.update();
        assert_eq!(filter(&app), Some(ShadowFilteringMethod::Gaussian), "arm A under DLSS: the stable kernels");
        app.world_mut().write_message(SetTunable::new("shadow.filter.stable", "false", SetBy::Console));
        app.update();
        assert_eq!(filter(&app), Some(ShadowFilteringMethod::Temporal), "arm B under DLSS: the temporal kernel");
    }

    /// SH-42 is reachable (F7): the movers camera 12-24 m from both movers (High's second sun
    /// cascade, 10.9-25.7 m, which the hold keeps), the scene with the clock held and the mover A/B,
    /// that tunable reaching the hold live, and the lab moving both casters every frame.
    #[test]
    fn the_movers_scene_moves_its_casters_and_switches_the_rule_live() {
        let level = level();
        let camera = level.cameras.iter().find(|c| c.name == "movers").expect("camera movers");
        for name in ["mover-arm", "mover-block"] {
            let object = level.objects.iter().find(|o| o.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("{name}"));
            let d = (object.at - camera.eye).length();
            assert!((12.0..24.0).contains(&d), "{name} at {d} m: in the second cascade");
            assert!(!object.collide, "{name}: no static collider under a mover");
        }
        let registry = mw_base::GAME.text("scenes.ron");
        let start = registry.find("name: \"level-shadow-lab-movers\"").expect("scene level-shadow-lab-movers");
        let entry = &registry[start..start + registry[start..].find("\n        ),").expect("entry end")];
        for needle in ["level: \"shadow-lab\"", "camera: \"movers\"", "hour: 15.5", "\"--weather\", \"clear\"", "set: \"shadow.sun.hold.movers\"", "\"SH-42\""] {
            assert!(entry.contains(needle), "level-shadow-lab-movers lacks {needle}");
        }

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TunablesPlugin, sf_sky_bevy::ShadowQualityPlugin)).init_resource::<sf_sky_bevy::SunCascadeHold>();
        add(&mut app, "movers");
        assert!(!app.world().contains_resource::<Lantern>(), "clock held, no lantern keys");
        let arm = app.world_mut().spawn((super::super::LevelObject, Name::new("mover-arm"), Transform::default())).id();
        let block = app.world_mut().spawn((super::super::LevelObject, Name::new("mover-block"), Transform::default())).id();
        app.update();
        assert!(!app.world().resource::<sf_sky_bevy::SunCascadeHold>().0.movers, "default: the old hold (F7 reverted, SH-42)");
        app.world_mut().write_message(SetTunable::new("shadow.sun.hold.movers", "true", SetBy::Console));
        app.update();
        assert!(app.world().resource::<sf_sky_bevy::SunCascadeHold>().0.movers, "arm A: movers redraw");
        let pose = |app: &App| (app.world().get::<Transform>(arm).expect("arm").rotation, app.world().get::<Transform>(block).expect("block").translation);
        let before = pose(&app);
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.update();
        let after = pose(&app);
        assert!(before.0 != after.0 && before.1 != after.1, "both casters move: {before:?} -> {after:?}");
        app.world_mut().write_message(SetTunable::new("shadow.sun.hold.movers", "false", SetBy::Console));
        app.update();
        assert!(!app.world().resource::<sf_sky_bevy::SunCascadeHold>().0.movers, "arm B: the old hold");
    }

    /// SH-43 is reachable (F8): the contact corner (a table with small things, a candle within
    /// 0.25 m of the cup and the book, a figure's feet, a street light over them, the camera), the
    /// scene that opens it at night with the bias A/B and the clock held, and that tunable switching
    /// the atlas tiles' texel bias live.
    #[test]
    fn the_contact_corner_and_its_scene_switch_the_lamp_bias_live() {
        let level = level();
        let candle = level.placed.iter().find(|p| p.id == "light_com_candle_01").expect("the placed candle");
        assert!(level.placed.iter().any(|p| p.id == "light_de_streetlight_01" && (p.at.z - 58.3).abs() < 0.5), "the contact street light");
        let object = |name: &str| level.objects.iter().find(|o| o.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("{name}"));
        for name in ["contact-cup", "contact-book"] {
            let d = (object(name).at - candle.at).length();
            assert!(d < 0.3, "{name} {d} m from the candle: inside the old 25 cm near plane's reach");
        }
        for name in ["contact-table", "contact-bottle", "contact-plate", "contact-foot-l", "contact-foot-r"] {
            let _ = object(name);
        }
        let camera = level.cameras.iter().find(|c| c.name == "contact").expect("camera contact");
        assert!((camera.eye - object("contact-table").at).length() < 3.0, "the camera within 3 m of the table");

        let registry = mw_base::GAME.text("scenes.ron");
        let start = registry.find("name: \"level-shadow-lab-contact\"").expect("scene level-shadow-lab-contact");
        let entry = &registry[start..start + registry[start..].find("
        ),").expect("entry end")];
        for needle in ["level: \"shadow-lab\"", "camera: \"contact\"", "hour: 22.0", "\"--weather\", \"clear\"", "set: \"shadow.lamp.bias.texel\"", "\"SH-43\""] {
            assert!(entry.contains(needle), "level-shadow-lab-contact lacks {needle}");
        }

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TunablesPlugin, sf_sky_bevy::PointShadowPlugin));
        add(&mut app, "contact");
        assert!(!app.world().contains_resource::<Lantern>(), "clock held, no lantern keys");
        app.update();
        let depth = |app: &App| app.world().resource::<bevy::pbr::PointShadowAtlasConfig>().depth_bias_texels;
        assert!(depth(&app) > 0.0, "default: the texel bias (SH-48 PASS, BG-79)");
        app.world_mut().write_message(SetTunable::new("shadow.lamp.bias.texel", "false", SetBy::Console));
        app.update();
        assert!(depth(&app).abs() < f32::EPSILON, "arm B: the light's own meter bias only");
        app.world_mut().write_message(SetTunable::new("shadow.lamp.bias.texel", "true", SetBy::Console));
        app.update();
        assert!(depth(&app) > 0.0, "arm A: the tiles carry a texel bias");
    }

    /// SH-48 is reachable (BG-79 re-check): the contact corner laid out so each question has one
    /// cause. The candle's light sits at its flame, 0.39 m over its placement (`AttachLight`, app
    /// test `shadow_lab_lamps_attach_points`): the bottle's top is inside the old 25 cm near plane
    /// from it, the cup and the book outside (their candle shadows differ only by the bias); the
    /// street light stands far enough east that the candle is the table's main light; the camera
    /// sees the table and the ground under the street light; the scene switches the texel arm.
    #[test]
    fn the_bg79_recheck_corner_and_its_scene() {
        let level = level();
        let placed = |id: &str| level.placed.iter().find(|p| p.id == id && (p.at.z - 58.0).abs() < 1.0).unwrap_or_else(|| panic!("{id}")).at;
        let flame = placed("light_com_candle_01") + Vec3::new(0.0, 0.39, 0.0);
        let depth = |name: &str| {
            let o = level.objects.iter().find(|o| o.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("{name}"));
            let (w, l) = o.shape.footprint();
            let half = Vec3::new(0.5 * w, 0.0, 0.5 * l);
            let (lo, hi) = (o.at - half, o.at + half + Vec3::Y * o.shape.height());
            (flame.clamp(lo, hi) - flame).abs().max_element()
        };
        assert!(depth("contact-bottle") < 0.25, "the bottle's top inside the old near plane: {}", depth("contact-bottle"));
        for name in ["contact-cup", "contact-book"] {
            assert!(depth(name) > 0.25, "{name} outside the old near plane: {}", depth(name));
        }
        let street = placed("light_de_streetlight_01");
        assert!((street - flame).with_y(0.0).length() > 2.5, "the street light away from the table");
        let camera = level.cameras.iter().find(|c| c.name == "contact-wide").expect("camera contact-wide");
        assert!(camera.target.x > 0.0 && camera.target.x < street.x, "the camera aims between the table and the street light");

        let registry = mw_base::GAME.text("scenes.ron");
        let start = registry.find("name: \"level-shadow-lab-bg79\"").expect("scene level-shadow-lab-bg79");
        let entry = &registry[start..start + registry[start..].find("
        ),").expect("entry end")];
        for needle in ["level: \"shadow-lab\"", "camera: \"contact-wide\"", "hour: 22.0", "\"--weather\", \"clear\"", "shadow.lamp.v2=true", "set: \"shadow.lamp.bias.texel\"", "\"SH-48\""] {
            assert!(entry.contains(needle), "level-shadow-lab-bg79 lacks {needle}");
        }
    }

    /// SH-52 is reachable (BG-119): the attach corner's street light hangs alone 1.5 m in front of
    /// its wall, the lantern keys keep the lantern corner's light (smaller z), the camera sees the
    /// lamp and the wall, and the scene switches `light.attach.emitter` at 22:00 in clear weather
    /// (the light's position in the real model: app test `shadow_lab_lamps_attach_points`).
    #[test]
    fn the_attach_corner_and_its_scene() {
        let level = level();
        let street = level.placed.iter().find(|p| p.id == "light_de_streetlight_01" && (p.at.x - 25.0).abs() < 0.5).expect("the attach street light").at;
        let lantern = level.placed.iter().map(|p| p.at.z).fold(f32::INFINITY, f32::min);
        assert!(street.z > lantern, "the lantern keys keep the lantern corner's light");
        let wall = level.objects.iter().find(|o| o.name.as_deref() == Some("attach-wall")).expect("attach-wall");
        assert!((street.z - wall.at.z - 1.5).abs() < 0.2 && wall.shape.height() > street.y, "1.5 m in front of a wall taller than the lamp");
        let near = level.objects.iter().filter(|o| o.name.as_deref() != Some("ground") && (o.at - street).with_y(0.0).length() < 6.0).count();
        assert_eq!(near, 1, "nothing but the wall within 6 m");
        let camera = level.cameras.iter().find(|c| c.name == "attach").expect("camera attach");
        assert!(camera.eye.z > street.z && camera.target.z < street.z && camera.target.z > wall.at.z, "the camera looks past the lamp at the wall");

        let registry = mw_base::GAME.text("scenes.ron");
        let start = registry.find("name: \"level-shadow-lab-attach\"").expect("scene level-shadow-lab-attach");
        let entry = &registry[start..start + registry[start..].find("
        ),").expect("entry end")];
        for needle in ["level: \"shadow-lab\"", "camera: \"attach\"", "hour: 22.0", "\"--weather\", \"clear\"", "set: \"light.attach.emitter\"", "\"SH-52\""] {
            assert!(entry.contains(needle), "level-shadow-lab-attach lacks {needle}");
        }
    }

    /// The lantern mover takes the lantern corner's light (the smaller z), not the cage's.
    #[test]
    fn the_lantern_keys_move_the_lantern_corner_light_only() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<ButtonInput<KeyCode>>();
        add(&mut app, "lantern");
        let placed = |at: Vec3| (Transform::from_translation(at), GlobalTransform::from_translation(at), CarriedLight(Entity::PLACEHOLDER));
        let cage = app.world_mut().spawn(placed(Vec3::new(0.6, 2.9, 39.0))).id();
        let lantern = app.world_mut().spawn(placed(Vec3::new(-1.0, 2.7, 20.0))).id();
        // BG-110: the contact corner's candle is a carryable light, so its model root sits at the
        // origin of its item pivot (local z 0) while the candle stands at z 57.95.
        let candle = app
            .world_mut()
            .spawn((Transform::IDENTITY, GlobalTransform::from_xyz(-0.12, 0.75, 57.95), CarriedLight(Entity::PLACEHOLDER)))
            .id();
        app.update();
        let picked = app.world().resource::<Lantern>().root.map(|r| r.0);
        assert_eq!(picked, Some(lantern), "cage {cage}, candle {candle}");
        assert_eq!(app.world().resource::<Lantern>().root.map(|r| r.1), Some(Vec3::new(-1.0, 2.7, 20.0)), "its own translation is home");
    }

    /// `B` carries the lantern's model root 2 m east at a walk and puts it down (and back), `I`
    /// sways it in place by at most 1.5 cm; the line says which, at once.
    #[test]
    fn keys_carry_and_sway_the_lantern() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)))
            .init_resource::<ButtonInput<KeyCode>>();
        add(&mut app, "lantern");
        let home = Vec3::new(-1.0, 2.7, 20.0);
        let root = app.world_mut().spawn((Transform::from_translation(home), GlobalTransform::from_translation(home), CarriedLight(Entity::PLACEHOLDER))).id();
        let x = |app: &App| app.world().get::<Transform>(root).expect("root").translation.x;
        let line = |app: &mut App| {
            let mut q = app.world_mut().query_filtered::<&Text, With<LanternLine>>();
            q.single(app.world()).expect("one line").0.clone()
        };
        let press = |app: &mut App, key: KeyCode| {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
            app.update();
            let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            input.release(key);
            input.clear();
        };
        app.update();
        app.update();
        assert!(line(&mut app).ends_with("lantern: put down"));

        press(&mut app, KeyCode::KeyB);
        assert!(line(&mut app).ends_with("lantern: carried"), "confirmed at once: {}", line(&mut app));
        for _ in 0..30 {
            app.update();
        }
        assert!((x(&app) - (home.x + TRACK_M)).abs() < 1e-5, "carried to the other end: {}", x(&app));
        assert!(line(&mut app).ends_with("lantern: put down"));

        press(&mut app, KeyCode::KeyI);
        assert!(line(&mut app).ends_with("lantern: swaying"));
        let mut swing = 0.0_f32;
        for _ in 0..30 {
            app.update();
            swing = swing.max((x(&app) - (home.x + TRACK_M)).abs());
        }
        assert!(swing > 0.01 && swing <= SWAY_M + 1e-5, "a slow sway in place: {swing}");
        press(&mut app, KeyCode::KeyI);
        assert!((x(&app) - (home.x + TRACK_M)).abs() < 1e-5, "sway off: back in place");

        press(&mut app, KeyCode::KeyB);
        for _ in 0..30 {
            app.update();
        }
        assert!((x(&app) - home.x).abs() < 1e-5, "carried back: {}", x(&app));
    }
}
