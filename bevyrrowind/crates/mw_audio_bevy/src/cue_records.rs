//! The `sf.audio.cue` records into the game's cues, at the start and after a dev build's reload: a sound under more names, each with
//! its own range of pitch and volume (superfargoth `docs/specs/audio.md` "Cues").

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_audio_bevy::{AudioBank, AudioCues, AudioSystems};
use sf_records::RecordDb;

pub(super) fn add(app: &mut App, db: &RecordDb) {
    let world = app.world_mut();
    world.resource_scope(|world, mut cues: Mut<AudioCues>| load(db, &mut cues, world.resource::<AudioBank>()));
    app.add_systems(Update, reload.run_if(resource_exists_and_changed::<LiveRecords>).before(AudioSystems));
}

fn load(db: &RecordDb, cues: &mut AudioCues, bank: &AudioBank) {
    for line in cues.0.load(db, &bank.0) {
        warn!("audio: cue {line}");
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn reload(live: Res<LiveRecords>, mut cues: ResMut<AudioCues>, bank: Res<AudioBank>) {
    load(&live.0, &mut cues, &bank);
}
