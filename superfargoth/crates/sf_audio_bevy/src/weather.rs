//! The weather bridge (`weather` feature): `sf_weather_bevy`'s [`WeatherSound`] messages become
//! [`BusSound`]s on the Weather bus, and the frame's region one-shot sets become [`OneShotSets`].
//! Behind a feature so the audio plugin builds and tests without the render crates
//! `sf_weather_bevy` depends on; the app turns it on and adds [`WeatherAudioPlugin`] next to the
//! weather plugin.

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use sf_audio::Bus;
use sf_weather_bevy::sf_weather::OneShotSet as WeatherSet;
use sf_weather_bevy::{CurrentWeather, WeatherRecords, WeatherSound};

use crate::{AudioSystems, BusSound, OneShotSet, OneShotSets};

/// Feeds the weather's sounds to the audio plugin (add both).
pub struct WeatherAudioPlugin;

impl Plugin for WeatherAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<WeatherSound>()
            .add_message::<BusSound>()
            .init_resource::<OneShotSets>()
            .add_systems(Update, (weather_bus_sounds, region_one_shot_sets).before(AudioSystems));
    }
}

/// Weather loops and thunder, non-positional on the Weather bus (as before the split).
pub fn weather_bus_sounds(mut weather: MessageReader<WeatherSound>, mut out: MessageWriter<BusSound>) {
    for s in weather.read() {
        out.write(match s {
            WeatherSound::Loop { sound, volume, .. } => BusSound::Loop { sound: sound.clone(), volume: *volume, bus: Bus::Weather },
            WeatherSound::OneShot { sound, volume, .. } => BusSound::OneShot { sound: sound.clone(), volume: *volume, bus: Bus::Weather },
        });
    }
}

/// The current frame's region one-shot sets (key = climate << 16 | set, the old scheduler seed).
pub fn region_one_shot_sets(current: Option<Res<CurrentWeather>>, records: Option<Res<WeatherRecords>>, mut sets: ResMut<OneShotSets>) {
    let (Some(current), Some(records)) = (current, records) else { return };
    if !current.valid {
        if !sets.0.is_empty() {
            sets.0.clear();
        }
        return;
    }
    let wanted = || {
        current.frame.one_shots.iter().filter_map(|o| {
            let set = records.0.climate_record(o.climate).one_shots.get(o.set)?;
            Some((u64::from(o.climate.0) << 16 | o.set as u64, set, o.volume))
        })
    };
    // The same sets as last frame, nearly always: compared in place.
    let on = sets.0.iter().map(|s| (s.key, s.interval_s, &s.sounds, s.volume));
    if !on.eq(wanted().map(|(key, set, volume)| (key, set.interval_s, &set.sounds, volume))) {
        sets.0 = wanted().map(|(key, set, volume)| one_shot_set(key, set, volume)).collect();
    }
}

fn one_shot_set(key: u64, set: &WeatherSet, volume: f32) -> OneShotSet {
    #[cfg(test)]
    tests::BUILT.set(tests::BUILT.get() + 1);
    OneShotSet { key, interval_s: set.interval_s, sounds: set.sounds.clone(), volume }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Arc;

    use bevy_ecs::system::RunSystemOnce;
    use sf_records::RecordId;
    use sf_weather_bevy::sf_weather::{Climate, ClimateIx, OneShotFrame, OneShotSet as Set, WeatherBook};

    use super::*;

    thread_local! {
        /// Sets built on this thread.
        pub(super) static BUILT: Cell<usize> = const { Cell::new(0) };
    }

    fn book(chance: f32) -> WeatherRecords {
        let set = |sound: &str| Set { sounds: vec![(RecordId::new(sound), chance)], interval_s: [1.0, 5.0], volume: 1.0 };
        let climate = Climate { one_shots: vec![set("bird"), set("frog")], ..Climate::default() };
        WeatherRecords(Arc::new(WeatherBook::new([], [(RecordId::new("land"), climate)], [])))
    }

    fn world(frame: &[OneShotFrame]) -> World {
        let mut world = World::new();
        let mut current = CurrentWeather { valid: true, ..Default::default() };
        current.frame.one_shots = frame.to_vec();
        world.insert_resource(current);
        world.insert_resource(book(0.5));
        world.init_resource::<OneShotSets>();
        world
    }

    fn on(set: usize, volume: f32) -> OneShotFrame {
        OneShotFrame { climate: ClimateIx(0), set, volume }
    }

    /// One frame: the sets built, and whether the resource was written.
    fn frame(world: &mut World) -> (usize, bool) {
        let before = (BUILT.get(), world.resource_ref::<OneShotSets>().last_changed());
        world.increment_change_tick();
        world.run_system_once(region_one_shot_sets).unwrap();
        (BUILT.get() - before.0, world.resource_ref::<OneShotSets>().last_changed() != before.1)
    }

    #[test]
    fn the_same_sets_are_compared_not_built_again() {
        // The third set is not in the book.
        let mut world = world(&[on(0, 1.0), on(1, 0.5), on(7, 1.0)]);
        assert_eq!(frame(&mut world), (2, true));
        let quiet = |world: &mut World| (0..100).map(|_| frame(world)).all(|f| f == (0, false));
        assert!(quiet(&mut world));
        let keys = |world: &World| world.resource::<OneShotSets>().0.iter().map(|s| (s.key, s.volume)).collect::<Vec<_>>();
        assert_eq!(keys(&world), [(0, 1.0), (1, 0.5)]);
        // Each cause, in its own frame: louder, one fewer, other records, no weather.
        world.resource_mut::<CurrentWeather>().frame.one_shots[1].volume = 0.75;
        assert_eq!(frame(&mut world), (2, true));
        assert!(quiet(&mut world));
        world.resource_mut::<CurrentWeather>().frame.one_shots.remove(0);
        assert_eq!(frame(&mut world), (1, true));
        assert!(quiet(&mut world));
        assert_eq!(keys(&world), [(1, 0.75)]);
        world.insert_resource(book(0.25));
        assert_eq!(frame(&mut world), (1, true));
        assert!(quiet(&mut world));
        assert_eq!(world.resource::<OneShotSets>().0[0].sounds, [(RecordId::new("frog"), 0.25)]);
        world.resource_mut::<CurrentWeather>().valid = false;
        assert_eq!(frame(&mut world), (0, true));
        assert!(quiet(&mut world) && keys(&world).is_empty());
    }
}
