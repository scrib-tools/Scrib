//! The moods of the music in the app (audio.md "Moods"): the game loads them from its records into [`Moods`] and says each
//! frame what is true ([`MusicFacts`]); [`choose`] asks the player for the mood wanted now. Without moods nothing here acts.

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{Real, Time};
use sf_audio::{MUSIC_BATTLE, MUSIC_BATTLE_HOLD_S, MUSIC_CROSSFADE_S, MUSIC_MIN_HOLD_S, MusicMoods, TUNABLES};
use sf_tunables_bevy::TunablesAppExt;

use crate::Music;

/// The loaded moods.
#[derive(Resource, Default, Clone, Debug)]
pub struct Moods(pub MusicMoods);

/// What is true now, from the game, every frame.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MusicFacts(pub sf_audio::MusicFacts);

pub(crate) fn add(app: &mut App) {
    app.init_resource::<Moods>().init_resource::<MusicFacts>().register_tunables(TUNABLES);
    let _ = app.add_tunable(&MUSIC_BATTLE).bind_resource(|m: &mut Moods, on| m.0.battle = on);
    let _ = app.add_tunable(&MUSIC_BATTLE_HOLD_S).bind_resource(|m: &mut Moods, s| m.0.battle_hold_s = s);
    let _ = app.add_tunable(&MUSIC_CROSSFADE_S).bind_resource(|m: &mut Music, s| m.0.crossfade_s = s);
    let _ = app.add_tunable(&MUSIC_MIN_HOLD_S).bind_resource(|m: &mut Music, s| m.0.min_hold_s = s);
}

pub(crate) fn choose(time: Res<Time<Real>>, facts: Res<MusicFacts>, mut moods: ResMut<Moods>, mut music: ResMut<Music>) {
    moods.0.update(time.delta_secs(), facts.0, &mut music.0);
}
