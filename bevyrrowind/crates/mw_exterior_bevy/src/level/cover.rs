//! A level's `cover` (superfargoth test-levels.md "Part 2"): snow or ash that lies from the start and stays. It lies on the
//! surface weather's own cells ([`WorldSurface`]), which the level's `climates` give it, so everything that reads the game's snow
//! reads this. A panel changes it while the level runs: `level.cover.snow` and `level.cover.ash`, sliders from 0 to 1.

use bevy::prelude::*;
use sf_level::{Level, LevelCover};
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_surface_bevy::sf_surface::Channel;
use sf_weather_bevy::{WeatherSystems, WorldSurface, surface_set};

/// What lies on the level now.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
struct Lying(LevelCover);

/// Lays `level`'s cover; nothing for a level without one.
pub(super) fn add(app: &mut App, level: &Level) {
    let Some(cover) = level.cover else { return };
    app.insert_resource(Lying(cover)).add_systems(
        Update,
        hold.after(WeatherSystems::Evaluate).run_if(|surface: Option<Res<WorldSurface>>, lying: Res<Lying>| lying.is_changed() || surface.is_some_and(|s| s.is_changed())),
    );
    for (name, channel) in [("level.cover.snow", Channel::Snow), ("level.cover.ash", Channel::Ash)] {
        app.kit_value(name, move |world| Some(KitValue::Float(f64::from(*amount(&mut world.get_resource::<Lying>()?.0.clone(), channel)))))
            .kit_action(name, move |world, value| {
                let Some(KitValue::Float(v)) = value else { return "pick how much".to_owned() };
                #[allow(clippy::cast_possible_truncation)]
                let v = v.clamp(0.0, 1.0) as f32;
                *amount(&mut world.resource_mut::<Lying>().0, channel) = v;
                format!("{}: {:.0} %", channel.name(), v * 100.0)
            });
    }
}

fn amount(cover: &mut LevelCover, channel: Channel) -> &mut f32 {
    if channel == Channel::Ash { &mut cover.ash } else { &mut cover.snow }
}

/// Puts the cells back to the level's amount wherever the weather or a loaded save changed them.
fn hold(world: &mut World) {
    let Lying(cover) = *world.resource::<Lying>();
    let Some(surface) = world.get_resource::<WorldSurface>() else { return };
    let Some(grid) = surface.grid() else { return };
    let same = |a: f32, b: f32| a.to_bits() == b.to_bits();
    // Cells of no climate hold no cover.
    let differs = (0..grid.len()).filter(|i| !grid.site(*i).is_empty()).any(|i| {
        let cell = surface.state.cell(grid.worldspace(), grid.cell(i));
        !(same(cell.snow, cover.snow) && same(cell.ash, cover.ash))
    });
    if differs {
        for (channel, amount) in [(Channel::Snow, cover.snow), (Channel::Ash, cover.ash)] {
            if let Err(e) = surface_set(world, channel, amount, "all") {
                error!("level: {e}");
            }
        }
    }
}

#[cfg(test)]
#[path = "cover_tests.rs"]
pub(super) mod tests;
