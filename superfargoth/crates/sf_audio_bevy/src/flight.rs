//! The projectile bridge (`projectiles` feature; audio.md "Flights"): what a flight of `sf_combat_bevy::projectile` sounds like, by
//! the `sf_audio::FlightSounds` its launcher sends along ([`FlightSound`]). It lives here, behind a feature like the weather and the
//! physics: the origin's frame and the emitters are here already, while `sf_combat_bevy` would take in the whole audio stack.
//!
//! - **Release**: once, on whoever let it go.
//! - **Loop**: on an entity of our own that is where the flight is, no part of what is drawn: it needs no look, and ends with the
//!   flight even if the look stays. At most `audio.flight.max_loops` at once, those nearest to the listener.
//! - **World**: once at the point, by the name of the surface ([`Surfaces`]), whatever becomes of the thing there. A body hit is
//!   silent here (it has its own feel), and so is a flight that expires, falls to the cap or is cleared.
//! - A cue nobody has is silent, with one warning a run. Nothing runs while no sounding flight is in the air.

use std::collections::{BTreeMap, BTreeSet};

use bevy_app::{App, Plugin, Update};
use bevy_audio::SpatialListener;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use bevy_math::{IVec3, Vec3};
use bevy_transform::components::{GlobalTransform, Transform};
use sf_audio::{CueBank, FLIGHT_MAX_LOOPS, FlightSounds, SoundBank};
use sf_combat::projectile::End;
use sf_combat_bevy::projectile::{ProjectileEnded, Projectiles};
use sf_controller_bevy::{SurfaceId, SurfaceNames, Surfaces};
use sf_records::RecordId;
use sf_tunables_bevy::TunablesAppExt;
use sf_world_bevy::WorldOrigin;
use sf_world_bevy::coords::origin_relative;

use crate::{AudioBank, AudioCues, AudioEvent, AudioSystems, LoopEmitter, PlaySound, SoundAt, any_new, listener_pos, tell};

/// How the flight of `token` sounds; whoever launches it writes this with its `LaunchProjectile`, on the same tick.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct FlightSound {
    pub token: u64,
    /// Who let it go.
    pub by: Entity,
    pub sounds: FlightSounds,
}

/// The live value of `audio.flight.max_loops`.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlightAudioSettings {
    pub max_loops: u32,
}

impl Default for FlightAudioSettings {
    fn default() -> Self {
        Self { max_loops: FLIGHT_MAX_LOOPS.default_value() }
    }
}

/// On the entity that carries the loop of the flight of `token`.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlightLoop {
    pub token: u64,
}

/// The sounding flights in the air (host state).
#[derive(Resource, Clone, Debug, Default)]
struct Sounding {
    flights: BTreeMap<u64, FlightSounds>,
    loops: BTreeMap<u64, Entity>,
    /// Cues nobody has, already warned about.
    unknown: BTreeSet<RecordId>,
}

impl Sounding {
    /// `cue`, if it can be played; the first time it cannot, that is said.
    fn known<'a>(&mut self, cue: Option<&'a RecordId>, cues: &CueBank, bank: &SoundBank) -> Option<&'a RecordId> {
        let cue = cue?;
        let there = match cues.groups.get(cue) {
            Some(group) => group.variants.iter().any(|v| bank.get(&v.sound).is_some()),
            None => bank.get(cue).is_some(),
        };
        if !there && self.unknown.insert(cue.clone()) {
            warn!("audio: a sf.audio.flight record names {}, which is no sound here", cue.as_str());
        }
        there.then_some(cue)
    }
}

/// Plays the sounds of flights (add it with [`crate::SfAudioPlugin`]); without `SfProjectilePlugin` it does nothing.
pub struct FlightAudioPlugin;

impl Plugin for FlightAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FlightAudioSettings>()
            .init_resource::<Sounding>()
            .add_message::<FlightSound>()
            .add_message::<ProjectileEnded>()
            .add_systems(Update, (hear, follow).chain().before(AudioSystems).run_if(sounding));
        let _ = app.add_tunable(&FLIGHT_MAX_LOOPS).bind_resource(|s: &mut FlightAudioSettings, v| s.max_loops = v);
    }
}

/// A flight that sounds has left or is in the air.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn sounding(mut started: MessageReader<FlightSound>, state: Res<Sounding>, flights: Option<Res<Projectiles>>) -> bool {
    let new = any_new(&mut started);
    flights.is_some() && (new || !state.flights.is_empty() || !state.loops.is_empty())
}

fn cell(origin: Option<Res<WorldOrigin>>) -> IVec3 {
    origin.map_or(IVec3::ZERO, |o| o.cell)
}

/// The releases and the ends since the last frame. A flight may do both in one.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn hear(
    mut started: MessageReader<FlightSound>,
    mut ended: MessageReader<ProjectileEnded>,
    mut state: ResMut<Sounding>,
    surfaces: Option<Res<Surfaces>>,
    origin: Option<Res<WorldOrigin>>,
    (cues, bank): (Res<AudioCues>, Res<AudioBank>),
    mut play: MessageWriter<PlaySound>,
) {
    let cell = cell(origin);
    for s in started.read() {
        if let Some(cue) = state.known(s.sounds.at_release(), &cues.0, &bank.0) {
            play.write(PlaySound { cue: cue.clone(), at: SoundAt::Entity(s.by) });
        }
        let looping = state.known(s.sounds.in_flight(), &cues.0, &bank.0).cloned();
        state.flights.insert(s.token, FlightSounds { looping, ..s.sounds.clone() });
    }
    for ProjectileEnded { ended, .. } in ended.read() {
        let Some(sounds) = state.flights.remove(&ended.token) else { continue };
        if ended.end != End::World {
            continue;
        }
        let surface = surfaces.as_ref().map_or(SurfaceNames::DEFAULT, |s| s.0.name(SurfaceId(ended.surface)));
        if let Some(cue) = state.known(sounds.on(surface), &cues.0, &bank.0) {
            play.write(PlaySound { cue: cue.clone(), at: SoundAt::Point(origin_relative(cell, ended.at)) });
        }
    }
}

/// The loops of the nearest flights go where those are; every other one ends (module docs, "Loop").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn follow(
    mut commands: Commands,
    settings: Res<FlightAudioSettings>,
    flights: Res<Projectiles>,
    origin: Option<Res<WorldOrigin>>,
    listener: Query<&GlobalTransform, With<SpatialListener>>,
    mut state: ResMut<Sounding>,
    mut places: Query<(&LoopEmitter, &mut Transform), With<FlightLoop>>,
    mut events: MessageWriter<AudioEvent>,
) {
    let cell = cell(origin);
    let flying: BTreeMap<u64, Vec3> = flights.0.iter().map(|(_, p)| (p.token, origin_relative(cell, p.pos))).collect();
    let Sounding { flights, loops, .. } = &mut *state;
    // Whatever took it out of the air.
    flights.retain(|token, _| flying.contains_key(token));
    let ear = listener_pos(&listener).unwrap_or_default();
    let mut heard: Vec<(f32, u64, Vec3, &RecordId)> =
        flights.iter().filter_map(|(token, s)| s.in_flight().map(|cue| (flying[token].distance_squared(ear), *token, flying[token], cue))).collect();
    heard.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    heard.truncate(settings.max_loops as usize);
    loops.retain(|token, entity| {
        let stays = heard.iter().any(|h| h.1 == *token);
        if !stays {
            if let Ok((emitter, _)) = places.get(*entity) {
                tell(&mut events, AudioEvent::LoopStop { sound: emitter.cue.clone() });
            }
            commands.entity(*entity).try_despawn();
        }
        stays
    });
    for (_, token, at, cue) in heard {
        if let Some(entity) = loops.get(&token) {
            if let Ok((_, mut place)) = places.get_mut(*entity) {
                place.translation = at;
            }
            continue;
        }
        tell(&mut events, AudioEvent::LoopStart { sound: cue.clone(), target: 1.0 });
        let place = (Transform::from_translation(at), GlobalTransform::from_translation(at));
        loops.insert(token, commands.spawn((FlightLoop { token }, LoopEmitter { cue: cue.clone() }, place)).id());
    }
}

#[cfg(test)]
#[path = "flight_tests.rs"]
mod tests;
