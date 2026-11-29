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

/// Every def above, for registration.
pub const TUNABLES: &[&dyn AnyDef] = &[&V2, &DRAWS_PER_FRAME];
