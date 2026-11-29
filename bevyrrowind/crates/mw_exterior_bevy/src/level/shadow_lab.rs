//! The sun-shadow lab (`levels/shadow-lab.ron`, scene `level-shadow-lab`; shadow fix pass ROADMAP
//! 1.38): thin tall casters on flat ground at 8, 50 and 100 m from the floating origin's cell
//! centre. The level's only code: the game clock runs from the start (a scene's clock starts
//! paused, `mw_devtools_bevy::live_ab`), so the sun turns while the owner watches the shadows.
//! The scene's live A/B (`ab:` in `scenes.ron`, Tab) switches `shadow.sun.step`.

use bevy::prelude::*;
use sf_sky_bevy::GameClock;

/// The level's name (`levels/shadow-lab.ron`).
pub const NAME: &str = "shadow-lab";

pub fn add(app: &mut App) {
    app.add_systems(Update, run_clock);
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
        let registry = include_str!("../../../../scenes.ron");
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
        add(&mut app);
        app.update();
        assert!(!app.world().resource::<GameClock>().paused);
        // Once: a later pause (the viewer's `P`) stays.
        app.world_mut().resource_mut::<GameClock>().paused = true;
        app.update();
        assert!(app.world().resource::<GameClock>().paused);
    }
}
