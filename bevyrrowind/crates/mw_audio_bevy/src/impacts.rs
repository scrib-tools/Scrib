//! What is heard when things hit each other (superfargoth `docs/specs/audio.md` "Impacts"): the sounds of each surface out of
//! the `sf.audio.impact` records, again when a dev build reloads its records. The physics reports the contacts, while
//! `audio.impact.enabled` is on; what an item is made of is `mw_walkers_bevy::item_surfaces`.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_audio::ImpactMap;
use sf_audio_bevy::physics::PhysicsAudioPlugin;
use sf_audio_bevy::{AudioBank, AudioCues, AudioSystems, ContactAudio};
use sf_controller_bevy::Surfaces;
use sf_records::{RecordDb, RecordId};

pub(super) fn add(app: &mut App, db: &RecordDb) {
    app.add_plugins(PhysicsAudioPlugin).init_resource::<Surfaces>();
    let map = ImpactMap::load(db, |name| app.world_mut().resource_mut::<Surfaces>().0.id(name).0);
    let world = app.world_mut();
    check(&map, world.resource::<AudioCues>(), world.resource::<AudioBank>());
    world.resource_mut::<ContactAudio>().0.map = map;
    app.add_systems(Update, reload.run_if(resource_exists_and_changed::<LiveRecords>).before(AudioSystems));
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
) {
    let map = ImpactMap::load(&live.0, |name| surfaces.0.id(name).0);
    check(&map, &cues, &bank);
    contacts.0.map = map;
}
