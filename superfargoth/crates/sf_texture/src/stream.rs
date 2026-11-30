//! Texture mip streaming, the Bevy-free half (textures.md §6 "Part B: residency", slice S4).
//!
//! **Ported from `ByroRedux`** (MIT, copyright `ByroRedux` contributors, github.com/matiaszanolli/`ByroRedux`
//! at commit `f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2`; owner decision 2026-11-30 "really copy the
//! code"), design `docs/engine/texture-streaming.md` §3-§10 there. File map:
//! - [`residency`]: `crates/renderer/src/texture_registry/residency.rs` (floor rule, resident range,
//!   residency change and its level copies);
//! - [`budget`]: `crates/renderer/src/texture_registry/budget.rs` (`derive_budget`);
//! - [`registry`]: the streaming half of `crates/renderer/src/texture_registry/{mod,upload,release}.rs`
//!   (`StreamSource`, `apply_wanted`, `spend_budget`, `EvictionCursor`, `FundingPool`, promotion
//!   requests, reads in flight, `queue_promotion_bytes`, demotions, `promotion_take_count`,
//!   `note_change_landed`, release); their tests `crates/renderer/src/texture_registry_tests.rs`
//!   are translated in `registry/tests.rs`;
//! - [`wanted`]: `byroredux/src/texture_streamer.rs` `compute_wanted` and
//!   `crates/renderer/src/mesh.rs` `uv_texel_density` / `bounding_sphere`;
//! - [`settle`]: `byroredux/src/texture_streamer.rs` `SettleClock` and `tex_stream_bench_line`.
//!
//! What differs, and why (each also in the spec's "S4 as built"):
//! - Handles are a dense `u32` the host assigns per streamed image (theirs: the bindless slot).
//! - Level counts are a KTX2 file's (ours) instead of a DDS header's; a texture's finest level is
//!   also bounded by the load-time size cap ([`residency::Residency::finest`], textures.md S1),
//!   which `ByroRedux` doesn't have.
//! - Their ray-tracing case (`TlasOnly`) is kept as a case for a host whose secondary rays see
//!   textures; the raster path only sets `Drawn`.
//! - The archive-generation guard (#7167/#7169: BA2 replaced on disk) has no counterpart: our
//!   store is the VFS, whose cooked layer serves a file only while its fingerprint holds.
//! - Their constants are tunables here (CONTRIBUTING "No hardcoded tunables"), defaults = their
//!   values, source = `ByroRedux`.
//! - Warnings are returned (`WantedStats::floor_warning`) instead of logged: no logger here.

pub mod budget;
pub mod chart;
pub mod registry;
pub mod residency;
pub mod settle;
pub mod wanted;

pub use budget::{BudgetInputs, BudgetPolicy, BudgetSource, TextureBudget, derive_budget};
pub use registry::{
    FloorWarning, LevelUpload, PendingChange, PromotionLanding, PromotionRequest, StreamCounters, StreamPolicy,
    StreamRegistry, StreamSource, TextureHandle, WantedStats, promotion_take_count,
};
pub use residency::{LevelCopy, Residency, ResidencyChange, WantedCase, WantedMip, floor_first_level};
pub use settle::{SettleClock, SettleReading, StreamLine, StreamPose, bench_line};
pub use wanted::{WantedDraw, bounding_sphere, merge_wanted, px_per_unit_at_unit_depth, uv_texel_density, wanted_level};

use sf_tunables::{AnyDef, Def, Group, Lifetime, Net, Scope, Source, Unit, def};

/// The streamer in this run: floor loads and promotions by distance (`sf_texture_bevy`
/// `TextureStreamPlugin`). Off: every texture loads whole under `texture.max_size_px`. Read at
/// start (the loader is built with the floor). Off by default until the owner has seen the lab
/// (`texture-stream-lab`): the GPU level copy has not run on a GPU yet (CONTRIBUTING "Verdicts").
pub const ENABLED: Def<bool> = def!(bool "texture.stream.enabled" = false)
    .help("Texture mip streaming: textures load down to the floor and finer levels stream in by distance; read at start")
    .source(Source::Guess)
    .group(Group::Textures)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Restart);

/// `ByroRedux` `FLOOR_EDGE_PX`.
pub const FLOOR_PX: Def<u32> = def!(count "texture.stream.floor_px" = 256)
    .range(4, 4096)
    .unit(Unit::Texels)
    .help("Streamed textures always keep the mip levels whose larger side is at most this (the floor); larger levels stream in by distance")
    .source(Source::Reference("ByroRedux FLOOR_EDGE_PX (texture-streaming.md §3.3: last BA2 chunk tops out at 256 px)"))
    .group(Group::Textures)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Restart);

/// `ByroRedux` `DEMOTE_AFTER_FRAMES`.
pub const DEMOTE_AFTER_FRAMES: Def<u32> = def!(count "texture.stream.demote_after_frames" = 120)
    .range(1, 100_000)
    .unit(Unit::Count)
    .help("Frames a texture must be wanted coarser than resident, and since its last promotion, before it is demoted (hysteresis)")
    .source(Source::Reference("ByroRedux DEMOTE_AFTER_FRAMES (texture-streaming.md §6.3: zero churn on their benches)"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ByroRedux` `READ_FAILURE_RETRY_FRAMES`.
pub const READ_FAILURE_RETRY_FRAMES: Def<u32> = def!(count "texture.stream.read_retry_frames" = 600)
    .range(1, 1_000_000)
    .unit(Unit::Count)
    .help("Frames a texture whose level read failed waits before it is asked for again")
    .source(Source::Reference("ByroRedux READ_FAILURE_RETRY_FRAMES (#7129)"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ByroRedux` `MAX_PROMOTION_UPLOAD_BYTES_PER_FRAME`.
pub const UPLOAD_MIB_PER_FRAME: Def<u32> = def!(count "texture.stream.upload_mib_per_frame" = 32)
    .range(1, 4096)
    .unit(Unit::Count)
    .help("MiB of new mip levels uploaded per frame by promotions (the first change of a frame always goes)")
    .source(Source::Reference("ByroRedux MAX_PROMOTION_UPLOAD_BYTES_PER_FRAME (texture-streaming.md §6.2: a 4096² BC7 chain is ~21 MiB)"))
    .group(Group::Textures)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ByroRedux` `MAX_RESIDENCY_CHANGES_PER_FRAME`.
pub const CHANGES_PER_FRAME: Def<u32> = def!(count "texture.stream.changes_per_frame" = 64)
    .range(1, 100_000)
    .unit(Unit::Count)
    .help("Residency changes (image replacements) applied per frame, promotions and demotions together")
    .source(Source::Reference("ByroRedux MAX_RESIDENCY_CHANGES_PER_FRAME (texture-streaming.md §6.2)"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ByroRedux` `MAX_READS_IN_FLIGHT`.
pub const READS_IN_FLIGHT: Def<u32> = def!(count "texture.stream.reads_in_flight" = 4)
    .range(1, 256)
    .unit(Unit::Count)
    .help("Level reads running at once on the IO pool")
    .source(Source::Reference("ByroRedux MAX_READS_IN_FLIGHT (texture_streamer.rs: two per pool thread)"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ByroRedux` `BUDGET_FRACTION_PERMILLE`.
pub const BUDGET_FRACTION_PERMILLE: Def<u32> = def!(count "texture.stream.budget_fraction_permille" = 800)
    .range(1, 1000)
    .unit(Unit::Count)
    .help("Share of the device's memory, in parts per thousand, textures may use less everything else the process holds")
    .source(Source::Reference("ByroRedux BUDGET_FRACTION_PERMILLE (texture-streaming.md §7.1: their allocator's OOM line)"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ByroRedux` `MIN_DERIVED_BUDGET_BYTES`.
pub const MIN_BUDGET_MIB: Def<u32> = def!(count "texture.stream.min_budget_mib" = 128)
    .range(1, 65_536)
    .unit(Unit::Count)
    .help("Smallest derived texture budget, MiB: a transient non-texture spike never collapses it further")
    .source(Source::Reference("ByroRedux MIN_DERIVED_BUDGET_BYTES (texture-streaming.md §7.1)"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ByroRedux` `render.texture_budget_mib`.
pub const BUDGET_MIB: Def<u32> = def!(count "texture.stream.budget_mib" = 0)
    .range(0, 65_536)
    .unit(Unit::Count)
    .help("Texture pool budget in MiB; 0 derives it from the device memory (texture.stream.device_mib) less what else the process holds")
    .source(Source::Reference("ByroRedux render.texture_budget_mib (texture-streaming.md §8)"))
    .group(Group::Textures)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The capacity `ByroRedux` reads from `VK_EXT_memory_budget`: wgpu 30 exposes no device memory
/// budget (only this process's allocations, `Device::generate_allocator_report`), so it is declared.
pub const DEVICE_MIB: Def<u32> = def!(count "texture.stream.device_mib" = 8192)
    .range(256, 262_144)
    .unit(Unit::Count)
    .help("Device-local GPU memory, MiB, the derived texture budget is a fraction of (wgpu reports no live budget)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every `texture.stream.*` tunable.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &ENABLED,
    &FLOOR_PX,
    &DEMOTE_AFTER_FRAMES,
    &READ_FAILURE_RETRY_FRAMES,
    &UPLOAD_MIB_PER_FRAME,
    &CHANGES_PER_FRAME,
    &READS_IN_FLIGHT,
    &BUDGET_FRACTION_PERMILLE,
    &MIN_BUDGET_MIB,
    &BUDGET_MIB,
    &DEVICE_MIB,
];

/// The default policy from the tunables' defaults.
pub fn default_policy() -> StreamPolicy {
    StreamPolicy {
        demote_after_frames: u64::from(DEMOTE_AFTER_FRAMES.default_value()),
        read_failure_retry_frames: u64::from(READ_FAILURE_RETRY_FRAMES.default_value()),
    }
}
