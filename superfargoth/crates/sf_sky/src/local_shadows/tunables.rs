//! The policy's tunables (`docs/specs/local-shadows.md` §5, `docs/specs/tunables.md`).

use sf_tunables::{AnyDef, Def, Group, Source, Unit, def};

/// `shadow.lamp.v2`: lamp shadows through this policy (on) or the v1 lamp cache (off). Goes with
/// the v1 cache in slice L4.
pub const V2: Def<bool> = def!(bool "shadow.lamp.v2" = true)
    .help("Lamp shadows use the one-rule atlas policy (local-shadows v2) instead of the v1 lamp cache (off)")
    .source(Source::Owner("2026-11-30 SH-46/49/50/51 PASS: v2 more complete than v1 in the lab, a street, a tavern and a cave"))
    .group(Group::Shadows);

/// `shadow.lamp.draws_per_frame`: casters drawn into static lamp shadow layers per frame at most (a
/// layer's cost is the casters it draws; the first stale static layer of a frame always draws).
/// Dynamic layers neither wait for it nor use it up (BG-116, BG-235).
pub const DRAWS_PER_FRAME: Def<u32> = def!(count "shadow.lamp.draws_per_frame" = 256)
    .range(16, 4096)
    .unit(Unit::Count)
    .help("Static casters drawn into lamp shadow tiles per frame before static layers wait (longest-waiting and most important first); moving casters are always drawn and do not count")
    .source(Source::Guess)
    .group(Group::Shadows);

/// `shadow.lamp.static_faces_per_frame`: faces whose static layer is drawn per frame at most, beside
/// the caster budget above. Until its turn a face keeps showing what it last drew. The top of the range
/// is no limit, and the default until 4 is measured against it (BG-356). About 0.5 ms of the render thread a face (`docs/ledger/shadows.md` 2026-12-23).
pub const STATIC_FACES_PER_FRAME: Def<u32> = def!(count "shadow.lamp.static_faces_per_frame" = 384)
    .range(1, 384)
    .unit(Unit::Count)
    .help("Lamp shadow faces whose static part is redrawn per frame before the others wait (they keep their last picture); 384 = no limit. Each costs about half a millisecond of the render thread")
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
    .source(Source::Guess)
    .group(Group::Shadows);

/// `shadow.lamp.queue_floor`: the least share of the frame's top importance a stale layer queues
/// with, so a lamp of no importance (fading out, far) still waits a bounded time.
pub const QUEUE_FLOOR: Def<f32> = def!(float "shadow.lamp.queue_floor" = 0.02)
    .range(0.001, 1.0)
    .unit(Unit::Ratio)
    .help("Least share of the top lamp importance a stale shadow face queues with; bounds every face's wait")
    .source(Source::Guess)
    .group(Group::Shadows);

/// `shadow.lamp.mover_redraw.enabled`: off, what moves near a lamp that stands still is drawn into its shadow once and
/// stays there as it was ([`super::LocalShadows::hold_movers`]). To measure what the redraw costs, not a look.
pub const MOVER_REDRAW: Def<bool> = def!(bool "shadow.lamp.mover_redraw.enabled" = true)
    .help("Lamp shadows follow what moves, redrawn every frame; off: the shadow of a mover stays as first drawn until it leaves that side of the lamp (to measure the redraw)")
    .source(Source::Owner("2026-11-23"))
    .group(Group::Shadows);

/// Every def above, for registration.
pub const TUNABLES: &[&dyn AnyDef] = &[&V2, &DRAWS_PER_FRAME, &STATIC_FACES_PER_FRAME, &FIT_FILL, &FIT_HYSTERESIS, &QUEUE_FLOOR, &MOVER_REDRAW];
