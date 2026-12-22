//! What the host binds: the music's and the scripts' tunables.

use sf_tunables::{AnyDef, Def, Source, Unit, def};

/// `audio.music.battle`: the switch of the moods of a fight and of the player's death.
pub const MUSIC_BATTLE: Def<bool> = def!(bool "audio.music.battle" = false)
    .help("Music follows a fight and the player's death (off until the owner passed it: only the moods that always apply play)")
    .source(Source::Guess);

/// `audio.music.battle_hold_s`: [`crate::MusicMoods::battle_hold_s`].
pub const MUSIC_BATTLE_HOLD_S: Def<f32> = def!(float "audio.music.battle_hold_s" = 5.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("Battle music plays on this long after the last enemy stopped fighting the player")
    .source(Source::Guess);

/// `audio.music.crossfade_s`: [`crate::MusicPlayer::crossfade_s`].
pub const MUSIC_CROSSFADE_S: Def<f32> = def!(float "audio.music.crossfade_s" = 3.0)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("Length of the crossfade when the music changes its mood")
    .source(Source::Guess);

/// `audio.music.min_hold_s`: [`crate::MusicPlayer::min_hold_s`].
pub const MUSIC_MIN_HOLD_S: Def<f32> = def!(float "audio.music.min_hold_s" = 0.0)
    .range(0.0, 120.0)
    .unit(Unit::Seconds)
    .help("A mood's music plays at least this long before another mood's replaces it (0: at once)")
    .source(Source::Guess);

/// `audio.script.enabled`: the switch of the voice lines and tracks a script plays.
pub const SCRIPT_SOUND: Def<bool> = def!(bool "audio.script.enabled" = false)
    .help("Voice lines and music that a script plays are heard (off until the owner passed it: a line shows as text only)")
    .source(Source::Guess);

/// This crate's tunables, for the plugin and the game's catalog.
pub const TUNABLES: &[&dyn AnyDef] = &[&MUSIC_BATTLE, &MUSIC_BATTLE_HOLD_S, &MUSIC_CROSSFADE_S, &MUSIC_MIN_HOLD_S, &SCRIPT_SOUND];
