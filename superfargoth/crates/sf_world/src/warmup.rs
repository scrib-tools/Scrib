//! Pipeline warm-up W7 (`docs/specs/pipeline-warmup.md` §5.7, BG-230): the first load compiles the
//! known pipeline set (the catalog, both view looks) behind its loading screen, as UE5's PSO
//! precaching and Godot 4.4 do; after the reveal, background precache compiles stay few so they never
//! compete with the frame. `sf_world_bevy`'s reveal gate and compile pool read these.

use sf_tunables::{Def, Source, Unit, def};

/// `stream.warmup.precompile`: the first loading screen also waits for the pipeline catalog.
pub const PRECOMPILE: Def<bool> = def!(bool "stream.warmup.precompile" = true)
    .help("The first loading screen waits until the known pipeline set compiled (a cold driver cache: first launch, new driver)")
    .source(Source::Industry("UE5 PSO precaching: the loading screen waits on outstanding precache PSOs; Godot 4.4 pipeline precompilation"));

/// `stream.warmup.precompile_max_s`: longest the catalog may hold that loading screen. The other
/// terms of the hold (cells, textures, the shown set) keep their own cap.
pub const PRECOMPILE_MAX_S: Def<f32> = def!(float "stream.warmup.precompile_max_s" = 120.0)
    .range(0.0, 600.0)
    .unit(Unit::Seconds)
    .help("Longest the first loading screen waits for the pipeline catalog; what is left compiles in the background")
    .source(Source::Measured("docs/ledger/perf.md 2026-12-06 BG-230: ~350 pipelines at 9-14 compiles/s cold = 25-40 s on the 4060 laptop; 3x margin"));

/// `stream.fade.words_after_s`: how long a journey may hold the screen black before the player is told that it loads.
pub const WORDS_AFTER_S: Def<f32> = def!(float "stream.fade.words_after_s" = 1.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("How long the screen stays black between two places before the loading words and the bar show; short holds show none")
    .source(Source::Guess);

/// `stream.warmup.ahead_share`: the part of the compile threads the catalog gets while nothing is played yet and no
/// loading screen stands (the main menu, `docs/specs/menu-scene.md` section 7).
pub const AHEAD_SHARE: Def<f32> = def!(float "stream.warmup.ahead_share" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Share of the processor the main menu gives to preparing the game's shaders; more shortens the first loading screen, less keeps the menu cooler and smoother")
    .source(Source::Guess);

/// `stream.warmup.play_in_flight`: background (catalog) pipeline compiles in flight at once after
/// the reveal, on Bevy's async-compute threads.
pub const PLAY_IN_FLIGHT: Def<u32> = def!(count "stream.warmup.play_in_flight" = 1)
    .range(1, 16)
    .unit(Unit::Count)
    .help("Catalog pipelines compiling at once during play; more finishes the catalog sooner and takes more CPU from the frame")
    .source(Source::Guess);
