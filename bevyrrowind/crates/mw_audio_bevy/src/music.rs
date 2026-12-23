//! The music's moods (superfargoth `docs/specs/audio.md` "Moods"): `sf.audio.music` records with their tracks out of the VFS,
//! again when a dev build reloads its records, and each frame what the moods ask: does somebody fight the player, is the
//! player dead. `OpenMW` (`files/data/scripts/omw/music/actor.lua` at 4e718b50) counts the same actors: those with a
//! combat target, until they are dead or out of the range they are processed in.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::info;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_game_core::player::HOST_KEY;
use sf_ai::PerceptTarget;
use sf_ai_bevy::combat::AiCombat;
use sf_audio_bevy::{AudioSystems, Moods, Music, MusicFacts};
use sf_combat_bevy::Combatant;
use sf_controller_bevy::Dormant;
use sf_records::RecordDb;
use sf_vfs::Vfs;

/// Where the tracks are.
#[derive(Resource)]
struct Tracks(Arc<Vfs>);

pub(super) fn add(app: &mut App, db: &RecordDb, vfs: &Arc<Vfs>) {
    app.insert_resource(Tracks(Arc::clone(vfs)));
    let world = app.world_mut();
    world.resource_scope(|world, mut moods: Mut<Moods>| load(&mut moods, &mut world.resource_mut::<Music>(), db, vfs));
    app.add_systems(Update, (reload.run_if(resource_exists_and_changed::<LiveRecords>), facts).before(AudioSystems));
}

fn load(moods: &mut Moods, music: &mut Music, db: &RecordDb, vfs: &Vfs) {
    moods.0.load(db, &mut music.0, |dir| {
        let tracks = mw_audio::vfs_tracks(vfs, dir);
        info!("audio: {dir}: {} tracks", tracks.len());
        tracks
    });
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn reload(live: Res<LiveRecords>, tracks: Res<Tracks>, mut moods: ResMut<Moods>, mut music: ResMut<Music>) {
    load(&mut moods, &mut music, &live.0, &tracks.0);
}

/// Fighters whose AI runs. The AI takes [`AiCombat`] off only those it still decides for: a corpse is [`Dormant`] (its body
/// is held), as is one left behind out of range, and both keep it.
type Fighters<'w, 's> = Query<'w, 's, (&'static AiCombat, Option<&'static Combatant>), Without<Dormant>>;

#[allow(clippy::needless_pass_by_value)] // system parameters
fn facts(fighters: Fighters, dead: Query<(), With<sf_death_bevy::Dead>>, mut facts: ResMut<MusicFacts>) {
    let on_player = |f: &AiCombat| f.target.target == PerceptTarget::Player(HOST_KEY);
    let fighting = fighters.iter().any(|(f, body)| on_player(f) && !body.is_some_and(|b| b.fighter.dead()));
    facts.set_if_neq(MusicFacts(sf_audio::MusicFacts { fighting, dead: !dead.is_empty() }));
}
