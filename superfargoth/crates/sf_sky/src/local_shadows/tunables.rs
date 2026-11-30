//! The policy's tunables (`docs/specs/local-shadows.md` §5, `docs/specs/tunables.md`).

use sf_tunables::{AnyDef, Def, Group, Source, Unit, def};

/// `shadow.lamp.v2`: lamp shadows through this policy (on) or the v1 lamp cache (off). Goes with
/// the v1 cache in slice L4.
pub const V2: Def<bool> = def!(bool "shadow.lamp.v2" = false)
    .help("Lamp shadows use the one-rule atlas policy (local-shadows v2) instead of the v1 lamp cache")
    .source(Source::Owner("2026-11-15: a change stays opt-in, off, until its interleaved A/B wins"))
    .group(Group::Shadows);

/// `shadow.lamp.draws_per_frame`: casters drawn into lamp shadow tiles per frame at most (a
/// layer's cost is the casters it draws; the first stale layer of a frame always draws).
pub const DRAWS_PER_FRAME: Def<u32> = def!(count "shadow.lamp.draws_per_frame" = 256)
    .range(16, 4096)
    .unit(Unit::Count)
    .help("Casters drawn into lamp shadow tiles per frame at most; stale faces wait, longest-waiting and most important first")
    .source(Source::Guess)
    .group(Group::Shadows);

/// `shadow.lamp.atlas.fit_fill`: share of each lamp atlas the granted tile sides may fill (§3.5);
/// the rest is room for a resized tile's new rect while its old one is still shown, and for the
/// buddy allocator's fragmentation.
pub const FIT_FILL: Def<f32> = def!(float "shadow.lamp.atlas.fit_fill" = 0.875)
    .range(0.5, 1.0)
    .unit(Unit::Ratio)
    .help("Share of each lamp shadow atlas the granted tile sides may fill; the rest is room for resizes")
    .source(Source::Guess)
    .group(Group::Shadows);

/// `shadow.lamp.atlas.fit_hysteresis`: how much more important a lamp must be to take a larger
/// tile from one holding it, and how much room the atlas needs before every side grows again.
pub const FIT_HYSTERESIS: Def<f32> = def!(float "shadow.lamp.atlas.fit_hysteresis" = 1.5)
    .range(1.0, 4.0)
    .unit(Unit::Ratio)
    .help("Importance ratio a lamp needs to take a larger shadow tile from its holder; room ratio before all tiles grow back")
    .source(Source::Industry("Godot shadow_atlas_realloc_tolerance_msec: a light keeps its slot size until the change persists"))
    .group(Group::Shadows);

/// `shadow.lamp.queue_floor`: the least share of the frame's top importance a stale layer queues
/// with, so a lamp of no importance (fading out, far) still waits a bounded time.
pub const QUEUE_FLOOR: Def<f32> = def!(float "shadow.lamp.queue_floor" = 0.02)
    .range(0.001, 1.0)
    .unit(Unit::Ratio)
    .help("Least share of the top lamp importance a stale shadow face queues with; bounds every face's wait")
    .source(Source::Guess)
    .group(Group::Shadows);

/// Every def above, for registration.
pub const TUNABLES: &[&dyn AnyDef] = &[&V2, &DRAWS_PER_FRAME, &FIT_FILL, &FIT_HYSTERESIS, &QUEUE_FLOOR];
