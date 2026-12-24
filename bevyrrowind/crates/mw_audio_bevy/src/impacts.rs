//! What is heard when things hit each other (superfargoth `docs/specs/audio.md` "Impacts"): the sounds of each surface out of
//! the `sf.audio.impact` records, again when a dev build reloads its records. The physics reports the contacts, while
//! `audio.impact.enabled` is on; what an item is made of is `mw_walkers_bevy::item_surfaces`.
//!
//! A weapon's blow on a breakable object (`sf_interaction_bevy` `BlowLanded`) is no contact of the physics: [`blows`] plays the sound of
//! the record named by what the object is made of, one a blow and object, under the same switch.

use std::collections::HashMap;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_math::{IVec3, Vec3};
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_audio::ImpactMap;
use sf_audio_bevy::physics::PhysicsAudioPlugin;
use sf_audio_bevy::{AudioBank, AudioCues, AudioSystems, ContactAudio, ImpactsOn, PlaySound, PlaySoundScaled, SoundAt};
use sf_controller_bevy::Surfaces;
use sf_interaction_bevy::BlowLanded;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_records::{RecordDb, RecordId};
use sf_world_bevy::WorldOrigin;
use sf_world_bevy::coords::origin_relative;

/// The surface number of every record's name, by the tag an object says its material with.
#[derive(Resource, Default)]
struct Materials(HashMap<TagId, u16>);

fn load(db: &RecordDb, surfaces: &mut Surfaces) -> (ImpactMap, Materials) {
    let mut materials = Materials::default();
    let map = ImpactMap::load(db, |name| {
        let id = surfaces.0.id(name).0;
        materials.0.insert(TagId::of(name), id);
        id
    });
    (map, materials)
}

pub(super) fn add(app: &mut App, db: &RecordDb) {
    app.add_plugins(PhysicsAudioPlugin).init_resource::<Surfaces>();
    let (map, materials) = load(db, &mut app.world_mut().resource_mut::<Surfaces>());
    let world = app.world_mut();
    check(&map, world.resource::<AudioCues>(), world.resource::<AudioBank>());
    world.resource_mut::<ContactAudio>().0.map = map;
    app.insert_resource(materials)
        .add_message::<BlowLanded>()
        .add_systems(Update, reload.run_if(resource_exists_and_changed::<LiveRecords>).before(AudioSystems))
        .add_systems(Update, blows.after(reload).before(AudioSystems).run_if(on_message::<BlowLanded>));
}

/// Says which sounds of `map` nothing can play: a wrong name, or a file the install lacks.
fn check(map: &ImpactMap, cues: &AudioCues, bank: &AudioBank) {
    let all = map.cues();
    info!("audio: things that hit each other have {} sounds", all.len());
    let missing: Vec<&str> = all.into_iter().filter(|c| !cues.0.groups.contains_key(*c) && !bank.0.0.contains_key(*c)).map(RecordId::as_str).collect();
    if !missing.is_empty() {
        warn!("audio: sf.audio.impact names sounds that are not there: {}", missing.join(", "));
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn reload(
    live: Res<LiveRecords>,
    cues: Res<AudioCues>,
    bank: Res<AudioBank>,
    mut surfaces: ResMut<Surfaces>,
    mut contacts: ResMut<ContactAudio>,
    mut materials: ResMut<Materials>,
) {
    let (map, named) = load(&live.0, &mut surfaces);
    *materials = named;
    check(&map, &cues, &bank);
    contacts.0.map = map;
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn blows(
    mut landed: MessageReader<BlowLanded>,
    on: Res<ImpactsOn>,
    materials: Res<Materials>,
    contacts: Res<ContactAudio>,
    origin: Option<Res<WorldOrigin>>,
    mut plays: MessageWriter<PlaySoundScaled>,
) {
    if !on.0 {
        landed.clear(); // not heard late, when it is switched on
        return;
    }
    let cell = origin.map_or(IVec3::ZERO, |o| o.cell);
    for l in landed.read() {
        // 0: a material without a record sounds as `default`.
        let surface = l.material.and_then(|m| materials.0.get(&m)).copied().unwrap_or(0);
        let Some(hit) = contacts.0.blow(surface, origin_relative(cell, l.point).to_array()) else { continue };
        let play = PlaySound { cue: hit.cue, at: SoundAt::Point(Vec3::from_array(hit.at)) };
        plays.write(PlaySoundScaled { play, volume: hit.volume });
    }
}
