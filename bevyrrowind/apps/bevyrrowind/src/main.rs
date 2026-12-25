//! Bevyrrowind command line.
//!
//! Running with no subcommand launches the game: the world at the new-game start (Seyda Neen,
//! outside the Census and Excise Office) under the main menu ([`play`]). The subcommands are
//! dev and inspection tools over the user's Morrowind install (`view`, `scene`, `info`, ...).

mod playtest;
mod data_export;
mod level;
mod mods;
mod perf;
mod scenes;
mod setup_window;
mod sweep;
mod world;
mod world_content;
mod world_walk;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use mw_boot_bevy::bake::cache_root;
use mw_boot_bevy::first_start::{self, Setup};
use mw_devtools_bevy::perf::tunables::{OverrideSet, run_overrides};
use mw_boot_bevy::{load, mount};
use mw_devtools_bevy::perf::{Off, Part, Perf, PerfFlags};
use mw_environment_bevy::render::{RenderSettings, parse_sun_cascades};
use mw_environment_bevy::water::{WaterInputs, WaterMode};
use mw_environment_bevy::weather::{WeatherCommand, WeatherSetup, parse_weather};
use mw_exterior_bevy::exterior::{ExteriorOptions, Quality};
use mw_install::{MorrowindInstall, Origin};
use mw_records::{KindVisitor, LoadedContent};
use mw_viewers_bevy::view::{Baked, SkinnedView, ViewOptions};
use sf_diag_bevy::sf_diag::crash;
use sf_records::{RecordDb, RecordId};
use sf_ui::setup::{SetupRun, SetupState, SetupWhy};
use sf_vfs::{DirEntry, Vfs, VfsPath};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Morrowind install folder (or its Data Files). Overrides detection,
    /// including the `BEVYRROWIND_MORROWIND` environment variable.
    #[arg(long, global = true)]
    morrowind: Option<PathBuf>,
    /// Mod profile to load (`<user data>/profiles/<name>.toml`; `default`
    /// falls back to the install's own content when the file doesn't exist).
    #[arg(long, global = true, default_value = mw_mods::DEFAULT_PROFILE)]
    profile: String,
    /// User data folder holding `mods/` and `profiles/` (default: the
    /// `BEVYRROWIND_USER_DATA` environment variable, else `<local data dir>/bevyrrowind`).
    #[arg(long, global = true)]
    user_data: Option<PathBuf>,
    /// What a start without a command does first; one start of the program hands it to the next.
    #[arg(long, hide = true, value_parser = Setup::parse, default_value = "look")]
    setup: Setup,
    /// None: launch the game ([`play`]).
    #[command(subcommand)]
    command: Option<Command>,
}

/// `<east>,<north>` in metres, e.g. `-200,-380` (one argument: its values may start with a minus sign).
fn parse_east_north(text: &str) -> std::result::Result<[f64; 2], String> {
    let parse = |part: &str| part.trim().parse::<f64>().map_err(|e| format!("`{part}`: {e}"));
    match text.split(',').collect::<Vec<_>>()[..] {
        [east, north] => Ok([parse(east)?, parse(north)?]),
        _ => Err(format!("`{text}`: expected <east>,<north>")),
    }
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant, reason = "parsed once at startup; the view flags are the big variant")]
enum Command {
    /// Show where detection looks and what it finds.
    Detect,
    /// The animation libraries the bake can use (animation-sources.md):
    /// the library folder, which manifest files are present, and per clip
    /// slot the source it would take or its fallback. Needs no install.
    AnimSources,
    /// Mount the VFS, load all content, and print a summary.
    Info {
        /// Conflicts to list per record kind.
        #[arg(long, default_value_t = 5)]
        conflicts: usize,
    },
    /// Print one record and the files that touched it.
    Record { kind: String, id: String },
    /// List record IDs of a kind, optionally containing a substring.
    Find {
        kind: String,
        pattern: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// List a VFS directory.
    Ls { dir: Option<String> },
    /// Worldgen WG-S1/WG-R2 (`docs/specs/worldgen-adapter.md`): the exterior's `LAND` as one height mosaic
    /// (raw f32, 16-bit PNG, mask) and the per-cell region map with its legend, plus the terrain stats and
    /// `markers.json` (named exterior cell groups and the summit, WG-V2).
    /// Derived from your own data: keep the output out of git.
    WorldgenDump {
        /// Output folder (created).
        #[arg(long)]
        out: PathBuf,
        /// Height histogram bin width, meters.
        #[arg(long, default_value_t = 100.0)]
        bin_m: f32,
    },
    /// Worldgen WG-X2 (`docs/specs/worldgen-adapter.md` "Same map at 10x"): the same map at S x as a complete
    /// guide folder: heights x S (or `--heights`, a reshaped guide of the same grid), regions, markers, the
    /// human-made anchors (`anchors.json`), their height stamps (`stamps.json` + `stamps.f32`) and
    /// `anchors-census.md`. Derived from your own data: keep the output out of git.
    WorldgenX10 {
        /// Output folder (created).
        #[arg(long)]
        out: PathBuf,
        /// A guide of the same grid (dims, spacing, origin) whose heights replace the plain scale.
        #[arg(long)]
        heights: Option<PathBuf>,
        /// A height transfer curve params file (e.g. `bevyrrowind/worldgen/x10-heights.toml`) applied after the
        /// scale: low land by the water, high ground and the deep sea unchanged. Not with `--heights`.
        #[arg(long, conflicts_with = "heights")]
        height_curve: Option<PathBuf>,
        /// Horizontal and vertical scale.
        #[arg(long, default_value_t = 10.0)]
        scale: f64,
    },
    /// Settlements ST-1 (scrib-worldgen `docs/specs/settlements.md` "Contract: files only"): a site folder
    /// (`site.json`, `heights.f32`, `water.u8`, `roads.u8`) of the vanilla exterior around one named settlement
    /// anchor (names as in `anchors-census.md`), with its members' ground footprints as the claim; prints the
    /// footprint count, crop, water and road cells. Derived from your own data: keep the output out of git.
    WorldgenSite {
        /// Anchor name (e.g. `Balmora`).
        #[arg(long)]
        anchor: String,
        /// Half edge of the square crop, metres (default: the declared `site.radius_m`, or `site.guide_radius_m`
        /// with `--guide`).
        #[arg(long)]
        radius_m: Option<f64>,
        /// ST-2: a 10x guide folder (e.g. `target/worldgen/x10s`): the site is a crop of the generated world as the
        /// game shows it, without the anchor's stamp, centred on the river reach nearest its mapped centre; no claim.
        #[arg(long)]
        guide: Option<PathBuf>,
        /// Raster spacing with `--guide`, metres (default: the declared `site.cell_m`).
        #[arg(long)]
        cell_m: Option<f64>,
        /// SC-1, with `--guide`: found the town `<east>,<north>` metres from the centre found (e.g. `-200,-380`: on
        /// the plain south-west of the river reach); the crop and `centre_m` follow.
        #[arg(long, allow_hyphen_values = true, value_parser = parse_east_north)]
        centre_offset_m: Option<[f64; 2]>,
        /// Output folder (created).
        #[arg(long)]
        out: PathBuf,
    },
    /// Settlements S1 (scrib-worldgen `docs/research/settlements-m2-placement-2026-11-24.md` 5a): the kit catalogue
    /// (`kit.json` format 1) of one or more named settlement anchors merged into one kit in one art style: per
    /// exterior model its ground hull, rectangle, height, base offset, reference count and its buildings' doors in
    /// the model's frame; kinds and style from `data/worldgen-kit.toml`. Prints kept/dropped counts per anchor, front
    /// and depth histograms per kind and the door counts. Derived from your own data: keep the output out of git.
    WorldgenKit {
        /// Anchor name (e.g. `Balmora`), as `worldgen-site` finds it; repeat for one merged kit
        /// (`--anchor Balmora --anchor Suran`).
        #[arg(long, required = true)]
        anchor: Vec<String>,
        /// Scale the anchors are clustered at (default: the declared `site.anchor_scale`).
        #[arg(long)]
        anchor_scale: Option<f64>,
        /// Output folder (created).
        #[arg(long)]
        out: PathBuf,
    },
    /// Settlements S3a (`mw_worldgen::town`): the settlement tool's `placements.json` as a native mod folder, one
    /// `sf.placement_group` record of the town in the exterior worldspace (bases from the kit's `base:` tags,
    /// resolved against your content; the flora frame conversion). Derived from your own data: keep it out of git.
    WorldgenTown {
        /// The tool's `placements.json`.
        #[arg(long)]
        placements: PathBuf,
        /// The folder of the `kit.json` the placements name (e.g. `target/worldgen/kit/balmora`).
        #[arg(long)]
        kit: PathBuf,
        /// The mod folder (created; e.g. `target/worldgen/mods/balmora2-medina`).
        #[arg(long)]
        out: PathBuf,
        /// Mod id (default: the folder's name).
        #[arg(long)]
        id: Option<String>,
        /// The tool's `streets.json` (road network v1, guide frame): copied into the mod as
        /// `data/worldgen/roads/<mod id>.json`, drawn with the guide's roads.
        #[arg(long)]
        streets: Option<PathBuf>,
        /// Temporary scaffold (owner 2026-11-24): trees and shrubs on the placements' garden features, species and
        /// spacing from this table (e.g. `bevyrrowind/worldgen/town-gardens.toml`; `mw_worldgen::garden`). Needs
        /// `--guide`.
        #[arg(long)]
        gardens: Option<PathBuf>,
        /// Scaffold switch: no garden plants, whatever `--gardens` says.
        #[arg(long)]
        no_gardens: bool,
        /// The guide folder whose ground the garden plants stand on (e.g. `target/worldgen/x10s-b2w`).
        #[arg(long)]
        guide: Option<PathBuf>,
    },
    /// Settlements S2: a guide folder derived from another (`mw_worldgen::derive`): copies `--guide` to `--out`,
    /// drops the named anchors (and their " 2", " 3", ... duplicates) with their stamps' weights set to 0 (stamp
    /// indices kept), appends the stamps of each `--add-stamp` folder (refused where they overlap one at weight >
    /// 0), and writes `derive.json`. No game data is read.
    WorldgenDerive {
        /// The source guide folder (e.g. `target/worldgen/x10s`).
        #[arg(long)]
        guide: PathBuf,
        /// Output folder (absent or empty; never the guide).
        #[arg(long)]
        out: PathBuf,
        /// Anchor name to drop (repeatable), as in `anchors-census.md`.
        #[arg(long = "drop-anchor")]
        drop_anchor: Vec<String>,
        /// A folder with `stamps.json` + `stamps.f32` (format v1) to append (repeatable).
        #[arg(long = "add-stamp")]
        add_stamp: Vec<PathBuf>,
        /// SP-1b: a `worldgen-site` folder; runs the valley-terrace operator around its centre on the derived guide,
        /// clips it off the existing stamps and appends it, writing `valley.json` (spec `site-prep.md`).
        #[arg(long)]
        valley: Option<PathBuf>,
        /// `--valley` extent radius, metres (default: tunable `derive.valley_reach_m`, 600 m).
        #[arg(long, requires = "valley")]
        valley_reach_m: Option<f64>,
        /// `--valley` town core radius, metres (default: the `derive.valley_core_m` tunable).
        #[arg(long, requires = "valley")]
        valley_core_m: Option<f64>,
    },
    /// Worldgen WG-X3 (`docs/specs/worldgen-adapter.md` "Same map at 10x" step 5): Morrowind's ground textures for
    /// a `worldgen-x10` guide (`layers.json` + `layers.u16`): the source `VTEX` grid scaled outside settlements and
    /// at 1:1 under each stamped anchor; prints palette, grid sizes, bytes and time.
    WorldgenLayers {
        /// The guide folder (e.g. `target/worldgen/x10s`).
        #[arg(long)]
        guide: PathBuf,
    },
    /// Worldgen WG-X5 (`docs/specs/worldgen-adapter.md` "Same map at 10x" step 6): the flora and rocks census of
    /// a `worldgen-x10` guide: rules learned per region from the content's own nature references, scattered on the
    /// guide; prints per region the top species, densities, full-density and budgeted counts, and run time, and
    /// writes `<guide>/flora-census.md`.
    WorldgenFlora {
        /// The guide folder (the source mosaic's grid scaled, e.g. `target/worldgen/x10s`).
        #[arg(long)]
        guide: PathBuf,
        /// Placement budget (default: the declared `scatter.budget`).
        #[arg(long)]
        budget: Option<f64>,
    },
    /// Worldgen WG-V: guide grids (format v1, `heights.f32` + `meta.json`) as 3D terrain in a live window.
    /// Each folder is an arm on keys 1-9 (a folder holding guide folders gives all of them, sorted); the
    /// camera stays put across a switch. Needs no install. Scale references (WG-V2): `--markers <markers.json>`,
    /// figures, trees, haze, contours. Keys: see `mw_viewers_bevy::worldgen_view`.
    WorldgenView {
        /// Guide folders (absolute paths when run from a copy of the exe).
        #[arg(required = true)]
        dirs: Vec<PathBuf>,
        #[command(flatten)]
        settings: mw_viewers_bevy::worldgen_view::WorldgenViewSettings,
    },
    /// Furniture and race census (motion-generation.md, MG4): seat, table,
    /// counter, bed and shelf heights from collision, weighted by placements,
    /// clustered into bands; writes the planner's `bands.json`.
    FurnitureCensus {
        /// Output (default: `<animation packs>/generated/bands.json`).
        #[arg(long)]
        json: Option<PathBuf>,
    },
    /// List cells that place a base record (most uses first).
    Uses {
        id: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Copy a file out of the VFS.
    Extract { path: String, out: PathBuf },
    /// Show which sources provide a file, winner last.
    Which { path: String },
    /// Print a NIF model's converted node tree and materials.
    Nif { path: String },
    /// Print a KF (or animated NIF) file's animation groups, sections, events
    /// and root travel (`mw_anim::report`).
    Anim {
        /// VFS path, e.g. `meshes/xbase_anim.kf` (`meshes/` is optional).
        path: String,
        /// One line per text-key event, not only per group.
        #[arg(long)]
        events: bool,
        /// Only this group (case-insensitive).
        #[arg(long)]
        group: Option<String>,
    },
    /// Convert every NIF in the VFS; report failures and unsupported features.
    NifSweep {
        /// Only NIFs whose path starts with this (e.g. "meshes/l/").
        #[arg(long, default_value = "")]
        prefix: String,
        /// Example files listed per unsupported type.
        #[arg(long, default_value_t = 3)]
        examples: usize,
        /// Also list fully supported types, with examples for every type.
        #[arg(long)]
        all: bool,
    },
    /// Weather records: forecasts per region (`weather.rs`).
    Weather {
        #[command(subcommand)]
        command: WeatherCommand,
    },
    /// Cook every model the records reference (meshes + LODs) into the bake cache.
    Bake {
        /// Cache root (default: `<local data dir>/bevyrrowind/bake`).
        #[arg(long)]
        cache: Option<PathBuf>,
        /// Look at every product even when nothing changed since the last bake.
        #[arg(long, conflicts_with = "only_map")]
        full: bool,
        /// Bake only the world map (reads the terrain and routes of the last bake, changes nothing else).
        #[arg(long)]
        only_map: bool,
        /// With `--only-map`: write the map into this folder instead of the cache (the cache is then only read).
        #[arg(long, requires = "only_map")]
        map_out: Option<PathBuf>,
        /// With `--only-map`: write the assembled whole-map pictures into this folder.
        #[arg(long, requires = "only_map")]
        map_png: Option<PathBuf>,
        /// Prepare the ground textures for this graphics preset (default: the options menu's, else high).
        #[arg(long, value_parser = parse_quality, conflicts_with = "only_map")]
        quality: Option<Quality>,
        /// Set a tunable the bake reads, `name=value` (repeatable), e.g. `ai.nav.link.enabled=true`.
        #[arg(long = "set", value_name = "NAME=VALUE", conflicts_with = "only_map")]
        set: Vec<String>,
        /// Tunables file (TOML), applied before `--set` (repeatable).
        #[arg(long = "tunables", value_name = "FILE", conflicts_with = "only_map")]
        tunables: Vec<PathBuf>,
    },
    /// Resolved data tables for offline tools (`data export object-use <file>`, interaction-object-use.md OU4).
    Data {
        #[command(subcommand)]
        command: data_export::DataCommand,
    },
    /// Mods and profiles: list, load order, report, enable/disable (`mods.md`).
    Mods {
        #[command(subcommand)]
        command: mods::ModsCommand,
    },
    /// Every declared tunable (name, default, unit, range, source, lifetime, net, scope, env alias,
    /// where): `--md` writes the index (a local file, not in git), `--json` prints JSON. Needs no
    /// install. Set one for a run with `view ... --set name=value` (tunables.md).
    Tunables {
        /// Write the Markdown index to `--out` (default: `docs/tunables-index.md` at the repo root, ignored by git,
        /// found from the current folder up).
        #[arg(long)]
        md: bool,
        /// Where `--md` writes.
        #[arg(long, requires = "md", value_name = "PATH")]
        out: Option<PathBuf>,
        /// Print every tunable as JSON.
        #[arg(long)]
        json: bool,
        /// Write or refresh the folder where you edit them, one file per system, and print its path. A dev
        /// build that you play does this at every start. Values other mods set show up if the game is found.
        #[arg(long)]
        my: bool,
    },
    /// Benchmarks: the suite runner, trace and Nsight summaries (`docs/perf.md`).
    Perf {
        #[command(subcommand)]
        command: perf::cli::PerfCommand,
    },
    /// Open a named test scene (`scenes.ron`, `docs/visual-checks.md`) in the
    /// interactive viewer; without a name (or with `--list`), list them.
    Scene {
        /// Scene name (or a unique prefix).
        name: Option<String>,
        /// List the scenes.
        #[arg(long)]
        list: bool,
        /// Scene registry to read instead of `scenes.ron` (else the base folder's).
        #[arg(long)]
        file: Option<PathBuf>,
        /// More `view` flags after the scene's own, e.g. `--off farfield`, `--dlss quality`.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        extra: Vec<String>,
    },
    /// Plays a file of `base/playtests/` (`m1`, `m3`, `quests/m2`) from its start and prints its steps and the result; exit code 1 on a red one.
    /// A folder (`quests`): every file in it, one after the other in one start of the game, with one line each.
    /// Without a window and as fast as it goes; a failed step's page goes to `target/playtest/`. Its saves are its own.
    Playtest {
        name: String,
        /// In the real window at normal speed, to be watched. A window closed before the last step is no pass.
        #[arg(long)]
        window: bool,
        /// The window stays open after the end, and the keys are yours.
        #[arg(long, requires = "window")]
        stay: bool,
        /// Each file of a folder in a start of the game of its own: slower, and none can lean on what another left behind.
        #[arg(long, conflicts_with = "window")]
        alone: bool,
        /// Cache root (default: `<local data dir>/bevyrrowind/bake`).
        #[arg(long)]
        cache: Option<PathBuf>,
    },
    /// Render a cell (interior name, or exterior grid as "x,y").
    // A repeated flag replaces the earlier one: `scene <name> --camera ...`
    // overrides the scene's own camera instead of a clap error.
    #[command(args_override_self = true)]
    View {
        /// Interior name, exterior grid "x,y", or with `--model` a NIF path.
        /// Hyphen values allowed so negative grids like "-4,-3" aren't read as flags.
        #[arg(allow_hyphen_values = true)]
        cell: String,
        /// Show a single model (at the origin) instead of a cell.
        #[arg(long)]
        model: bool,
        #[command(flatten)]
        flags: ViewFlags,
    },
    /// A lineup of dressed, idling actors (NPC_ / CREA ids; default: the M3 lineup).
    /// `id:naked` drops equipment, `@race,class[,f]` picks the first matching NPC.
    Character {
        ids: Vec<String>,
        /// Save a PNG once every character is dressed, then exit.
        #[arg(long)]
        screenshot: Option<PathBuf>,
        #[arg(long, default_value_t = 2.0)]
        settle: f32,
        /// Eye and target, "ex,ey,ez,tx,ty,tz" (meters).
        #[arg(long)]
        camera: Option<String>,
        #[arg(long)]
        cache: Option<PathBuf>,
        /// `vanilla` (default) or `smooth` bodies; B toggles live. Smooth is opt-in (owner 2026-10-22).
        #[arg(long, default_value = "vanilla", value_parser = parse_bodies)]
        bodies: sf_character_bevy::SmoothBodies,
        /// Robes and skirts: `authored` (default) or `robes` (simulated, opt-in).
        #[arg(long, default_value = "authored")]
        cloth: mw_physics::ClothMode,
        /// Walk in place from the start (1 toggles, 2 runs).
        #[arg(long)]
        walk: bool,
        /// Weapons drawn from the start (R toggles).
        #[arg(long)]
        drawn: bool,
        /// Night from the start: dark stage, torches lit (N toggles).
        #[arg(long)]
        night: bool,
    },
    /// Dev: render animation clips on a real NPC (flat floor, noon) into one MP4 per clip,
    /// cooked and retargeted in process (motion-generation.md MG5). Exits when done; `--browse`
    /// instead opens a live window over a folder of clips.
    #[cfg(feature = "dev")]
    ClipPreview(ClipPreviewArgs),
}

#[cfg(feature = "dev")]
#[derive(clap::Args)]
struct ClipPreviewArgs {
    /// glTF/GLB or BVH file: a path, or a file name in the animation sources folder.
    #[arg(long, required_unless_present_any = ["batch", "browse"])]
    clip: Option<String>,
    /// Clip name in the file (GLB packs hold many; default: the file's only clip).
    #[arg(long)]
    name: Option<String>,
    /// `sources.ron` source id (unit, up, root rules); default: the source listing the file.
    #[arg(long)]
    source: Option<String>,
    /// Clips to render in one process, one per line: `path[|name[|source]]` (`#` comments).
    #[arg(long)]
    batch: Option<PathBuf>,
    /// Browse every `.bvh` under this folder in a live window instead of capturing (MG10a):
    /// Left/Right clip, Up/Down activity (first folder under it), drag orbits, wheel zooms.
    /// Clips cook with `--source` (default `generated`).
    #[arg(long, conflicts_with_all = ["clip", "batch"])]
    browse: Option<PathBuf>,
    /// With `--browse`: the rating review (Y/N/M verdicts into `verdicts.toml`, reason tags, groups, filters, Tab). Without it
    /// the window only watches takes, driven from a button panel.
    #[arg(long, requires = "browse")]
    rate: bool,
    /// NPC_ record id.
    #[arg(long, default_value = mw_viewers_bevy::clip_preview::DEFAULT_NPC)]
    npc: String,
    /// `front`, `side` or `orbit`.
    #[arg(long, default_value = "front")]
    camera: mw_viewers_bevy::clip_preview::PreviewCamera,
    /// Output folder: `<out>/<clip id>.mp4`.
    #[arg(long, default_value = "shots/clip-preview")]
    out: PathBuf,
    #[arg(long, default_value_t = 30)]
    fps: u32,
    /// Frame size, `WxH` (even numbers: H.264 yuv420p).
    #[arg(long, default_value = "960x540", value_parser = parse_size)]
    size: (u32, u32),
    #[arg(long, default_value = "ffmpeg")]
    ffmpeg: PathBuf,
    /// Keep the PNG frames (`<out>/<clip id>/frames/`).
    #[arg(long)]
    keep_frames: bool,
    /// A placeable record (STAT, ACTI, CONT, ...) to stand in the scene with its real model,
    /// e.g. `furn_de_p_chair_01` for a seated clip (MG6).
    #[arg(long)]
    furniture: Option<String>,
    /// Where `--furniture` stands: `x,y,z[,yaw]`, meters and degrees in the scene frame (Y up,
    /// the NPC at the origin facing +Z).
    #[arg(long, default_value = "0,0,0,0", allow_hyphen_values = true)]
    at: mw_viewers_bevy::clip_preview::cook::At,
    /// An item the NPC holds, `<record id>[@<bone>]`, e.g. `misc_com_tankard_01`; default
    /// bone: the right hand's attach bone (`Weapon Bone`, else `Bip01 R Hand`).
    #[arg(long)]
    prop: Option<mw_viewers_bevy::clip_preview::cook::PropSpec>,
    /// The prop under its bone: `x,y,z[,rx,ry,rz]`, meters and degrees in the bone's frame.
    #[arg(long, default_value = "0,0,0", allow_hyphen_values = true)]
    prop_offset: mw_viewers_bevy::clip_preview::cook::PropOffset,
    #[arg(long)]
    cache: Option<PathBuf>,
}

#[derive(clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "independent command-line flags")]
struct ViewFlags {
    /// Save a screenshot here once loaded, then exit.
    #[arg(long)]
    screenshot: Option<PathBuf>,
    /// Take the screenshot even if the readiness gate times out (CPU loading or
    /// GPU pipelines still pending); by default a timeout logs an error and exits 1.
    #[arg(long)]
    screenshot_anyway: bool,
    /// Seconds to render after loading before the screenshot.
    #[arg(long, default_value_t = 2.0)]
    settle: f32,
    /// Camera eye and target in meters: "ex,ey,ez,tx,ty,tz". In exteriors a
    /// height written "+h" is h meters above the ground (or the sea).
    #[arg(long, allow_hyphen_values = true)]
    camera: Option<String>,
    /// Exteriors: pin a cloud genus (clear, fair, cumulus, stratocumulus, altocumulus,
    /// altostratus, cirrus, overcast, storm) over the weather's clouds (their wind stays the
    /// weather's). Default: the weather's. `--off clouds` drops them.
    #[arg(long, value_parser = parse_clouds)]
    clouds: Option<sf_atmos_bevy::sf_atmos::CloudPreset>,
    /// Exteriors: force a weather everywhere (clear, cloudy, foggy, overcast, rain, thunderstorm,
    /// ashstorm, blight, snow, blizzard, windy, or a mod's preset record id) instead of the
    /// regions' forecast (M6 WE3, `sf_weather_bevy`).
    #[arg(long, value_parser = parse_weather)]
    weather: Option<RecordId>,
    /// Exteriors: fixed aerosol haze (`sf_sky::Weather::haze`; 1 is a pristine Earth sky)
    /// instead of the weather's, without the morning curve (weather.md N1).
    #[arg(long)]
    haze: Option<f32>,
    /// Exteriors: fixed dust/ash density (0 none, ~6 an ash storm) instead of the weather's
    /// (weather.md N2).
    #[arg(long)]
    dust: Option<f32>,
    /// Exteriors: multiplier on the weather's fog (height fog and ground-fog banks;
    /// 0 none, 2 twice as dense), weather.md "Fog". `--off fog` drops the fog terms.
    #[arg(long)]
    fog: Option<f32>,
    /// Exteriors: the sea (M6 W2): `on` (FFT ocean), `scaffold` (old flat sea, A/B), `off`.
    #[arg(long, value_enum)]
    water: Option<WaterMode>,
    /// Exteriors: 10 m wind speed for the ocean, m/s (scaffold until `sf_wind`; default 7).
    #[arg(long)]
    water_wind: Option<f32>,
    /// Exteriors: time of day in hours (default 10; a level may set its own).
    #[arg(long)]
    hour: Option<f64>,
    /// Exteriors: game day (days since the sky's epoch; moon phases advance one step every 3 days).
    #[arg(long, default_value_t = 172.0)]
    day: f64,
    /// Exteriors: drawn sun disk diameter in degrees (Morrowind default 2.5; physical 0.53).
    #[arg(long)]
    sun_size: Option<f32>,
    /// Exteriors: the start level of the graphics preset `sf.graphics_preset`: extremely-low, low, medium,
    /// high (default), ultra (records `sg.*` in the builtin mod; switch live in the options menu's
    /// Graphics page or with `preset <level>`); view distance, shadows, lighting, post, textures,
    /// effects, water, sky (env `BEVYRROWIND_QUALITY`). Given, it wins over the menu's saved levels.
    #[arg(long, value_parser = parse_quality)]
    quality: Option<Quality>,
    /// Texture size cap in texels (largest side of level 0; `0`: none) instead of the quality
    /// preset's (Extremely low 256, Low 512, Medium 1024, High 2048, Ultra none), for A/B (textures.md S1).
    #[arg(long, value_name = "PX")]
    texture_cap: Option<u32>,
    /// Exteriors: color terrain patches by LOD.
    #[arg(long)]
    terrain_lod: bool,
    /// Exteriors: overlay the terrain's triangle edges.
    #[arg(long)]
    wire: bool,
    /// Exteriors: draw the streaming rings and resident cells.
    #[arg(long)]
    rings: bool,
    /// Exteriors and streamed interiors: draw the physics colliders around the camera (`G` toggles).
    #[arg(long)]
    physics_debug: bool,
    /// Exteriors: the benchmark path's heights are above the ground (or sea).
    #[arg(long, requires = "bench")]
    bench_ground: bool,
    /// Exteriors: R1 (near ring) load radius in meters, for calibration runs.
    #[arg(long)]
    near_ring: Option<f32>,
    /// Exteriors: R2 (far ring) load radius in meters, for calibration runs.
    #[arg(long)]
    far_ring: Option<f32>,
    /// Exteriors: spawn no point lights (calibration runs).
    #[arg(long)]
    no_lights: bool,
    /// Exteriors: tint far-field proxies by level (L1 green, L2 blue, L3 purple).
    #[arg(long)]
    far_tint: bool,
    /// Exteriors: depth + motion-vector prepass with occlusion culling (A/B
    /// experiment). The default has none: a depth-only prepass ignores the
    /// LOD crossfade dither in Bevy 0.20; motion vectors give it the fragment
    /// stage that applies it. `--dlss` adds the same prepass.
    #[arg(long)]
    prepass: bool,
    /// Exteriors: once the start has streamed in, walk through the nearest
    /// door in front of the camera (as pressing Space, the activate key);
    /// `--screenshot` then captures the other side. `--use-door 2` comes back out.
    #[arg(long, num_args = 0..=1, default_missing_value = "1")]
    use_door: Option<u32>,
    /// Run without sound: the master bus is muted for this run only, the saved volume
    /// settings are not touched (owner-check scenes, `tools/owner_launch.sh`).
    #[arg(long)]
    mute: bool,
    /// Exteriors and streamed interiors: once placements have streamed in,
    /// activate the placement under the crosshair N times, one a second (as
    /// pressing Space; mod scripts receive `activated`, M5 L2).
    #[arg(long, num_args = 0..=1, default_missing_value = "1")]
    activate: Option<u32>,
    /// Dev: open a UI screen at start for `--screenshot` checks of the theme (`journal`, or
    /// `message` for a sample message box, `inventory` with a few dev sample items). Interactive
    /// runs open them with J / I / scripts.
    #[arg(long)]
    open_ui: Option<String>,
    /// Characters: `vanilla` (default, owner 2026-10-22; segmented parts as authored) or `smooth`
    /// (opt-in: seams welded, weights blended across joints). B toggles live.
    #[arg(long, default_value = "vanilla", value_parser = parse_bodies)]
    bodies: sf_character_bevy::SmoothBodies,
    /// Robes and skirts: `authored` (default: their authored skin, as vanilla)
    /// or `robes` (simulated cloth, the opt-in; physics-adapter.md "Cloth").
    #[arg(long, default_value = "authored")]
    cloth: mw_physics::ClothMode,
    /// Interiors: the single-cell viewer (one cell, no streaming, no doors)
    /// instead of the streamed view. `--rt`, `--no-baked` and `--skinned`
    /// choose it too: the streamed view doesn't support them yet.
    #[arg(long)]
    single_cell: bool,
    #[command(flatten)]
    lighting: Box<Lighting>,
    #[command(flatten)]
    lab: Box<LabFlags>,
    /// Load every model from its NIF, ignoring cooked meshes.
    #[arg(long)]
    no_baked: bool,
    /// Bake cache root (default: `<local data dir>/bevyrrowind/bake`).
    #[arg(long)]
    cache: Option<PathBuf>,
    /// Tint cooked models by LOD level (green LOD0, yellow, orange, red, magenta).
    #[arg(long)]
    lod_tint: bool,
    /// No-op, kept for old scripts: the static scene (baked `scene.cells`) draws near statics by default
    /// since 2026-11-17 (owner); `--off scene` brings back the precombine for the A/B.
    #[arg(long)]
    scene: bool,
    /// Load skinned models (actors, creatures, body parts) from their cooked
    /// `Cooked::Skinned` product, bound by joint name to the NIF's skeleton
    /// (scaffold until actor spawning; keys: K cooked/NIF, M cycle a morph).
    #[arg(long)]
    skinned: bool,
    /// With `--skinned`: the NIF whose nodes are the skeleton (default: the
    /// model itself; body parts use `meshes/base_anim.nif`).
    #[arg(long)]
    skeleton: Option<String>,
    /// With `--skinned`: play the baked animation graph on an `sf_anim_bevy`
    /// rig instead of binding to the NIF skeleton (keys: see `anim_view`).
    #[arg(long, requires = "skinned")]
    animate: bool,
    /// Ray-traced lighting (Bevy Solari; build with `--features solari`).
    /// Falls back to raster on GPUs without ray tracing.
    #[arg(long)]
    rt: bool,
    /// Temporal resolve: `taa` (Bevy TAA, native resolution), DLSS (build with
    /// `--features dlss`; NVIDIA RTX, TAA elsewhere): auto, native (alias dlaa),
    /// quality, balanced, performance, ultra-performance; or `off` (MSAA). With
    /// `--rt` it sets the denoiser's (Ray Reconstruction) quality. Default on
    /// Medium and up: auto in builds with DLSS, taa otherwise; Low: off.
    /// Env: `BEVYRROWIND_DLSS`.
    #[arg(long, value_parser = sf_sky_bevy::sf_sky::Upscaling::parse)]
    dlss: Option<sf_sky_bevy::sf_sky::Upscaling>,
    /// Run an `sf_diag` benchmark scenario (JSON), then exit with its verdict.
    /// Reports go to `target/diag/`; the baseline is `baselines/<file>` next
    /// to the scenario.
    #[arg(long)]
    bench: Option<PathBuf>,
    /// Record this run as the scenario's baseline instead of comparing.
    #[arg(long, requires = "bench")]
    bench_update_baseline: bool,
    #[command(flatten)]
    perf: Box<PerfFlags>,
}

impl ViewFlags {
    /// `--hour`, else 10.
    fn hour(&self) -> f64 {
        self.hour.unwrap_or(10.0)
    }

    /// `vfs` with the packed menu frames (`mw_boot_bevy::ui_frames`, from the mods' pieces) and
    /// the de-lit texture layer on top unless `--off delight` (`mw_boot_bevy::delight`).
    fn delight(&self, install: &MorrowindInstall, vfs: Vfs, db: &RecordDb) -> Result<Vfs> {
        let enabled = !Off::from_flags(&self.perf.off)?.has(Part::Delight);
        let vfs = mw_boot_bevy::ui_frames::mount(vfs, &mw_boot_bevy::ui_frames::sets(db));
        Ok(mw_boot_bevy::delight::mount(install, vfs, self.cache.clone(), enabled))
    }

    fn options(
        self,
        install: &MorrowindInstall,
        title: String,
        placements: Vec<mw_world::Placement>,
        ambient: Option<[u8; 4]>,
    ) -> Result<ViewOptions> {
        let render = self.render()?;
        let baked = if self.no_baked {
            None
        } else {
            let store = sf_bake::Store::open(cache_root(self.cache)?)?;
            let manifest = store.load_manifest(&mw_bake::profile_name(install))?;
            if manifest.products.is_empty() {
                println!("no baked products for this install (run `bevyrrowind bake`); loading NIFs");
            }
            Some(Baked { store, manifest })
        };
        let meta = std::collections::BTreeMap::from([("cell".to_owned(), title.clone()), ("render".to_owned(), render.label())]);
        let perf = Perf::new(&self.perf, self.bench.as_deref(), self.bench_update_baseline, meta, |_| {})?;
        asset_switches(&perf.off, Quality::resolve(self.quality));
        Ok(ViewOptions {
            title,
            placements,
            ambient,
            screenshot: self.screenshot,
            screenshot_anyway: self.screenshot_anyway,
            settle: self.settle,
            camera: self.camera.as_deref().map(parse_camera).transpose()?,
            calibration: self.lighting.calibration(),
            baked,
            lod_tint: self.lod_tint,
            skinned: self.skinned.then(|| SkinnedView {
                skeleton: self.skeleton.as_deref().and_then(mw_world::model_path),
                animate: self.animate,
            }),
            render,
            perf,
        })
    }

    /// Whether an interior opens in the single-cell viewer.
    fn wants_single_cell(&self) -> bool {
        self.single_cell || self.rt || self.no_baked || self.skinned
    }

    /// Options for the streamed view starting at `start`.
    #[allow(clippy::too_many_lines)] // one field per option
    fn exterior_options(
        self,
        install: &MorrowindInstall,
        db: &RecordDb,
        title: String,
        start: StreamStart,
    ) -> Result<ExteriorOptions> {
        let hour = self.hour();
        mw_environment_bevy::water::set_mode(self.water.unwrap_or_default(), self.water_wind);
        if self.no_baked {
            return Err("the exterior streams from bake products; --no-baked is not available".into());
        }
        let render = self.render()?;
        let store = sf_bake::Store::open(cache_root(self.cache)?)?;
        let manifest = store.load_manifest(&mw_bake::profile_name(install))?;
        let mut heights = mw_world::terrain::HeightSampler::new(db);
        let placed = matches!(start, StreamStart::Placed { .. });
        // Interiors and made-up worlds have no ground in the records: "+h" heights are above 0.
        let mut ground = |x: f64, z: f64| if placed { 0.0 } else { ground_m(&mut heights, x, z) };
        let (eye, target) = match (&self.camera, &start) {
            (Some(raw), _) => parse_exterior_camera(raw, &mut ground)?,
            (None, StreamStart::Exterior(center)) => {
                // Default: 150 m south-east of the place, 60 m up, looking at it.
                let target = glam::DVec3::new(center.x, ground(center.x, center.y), center.y);
                let (ex, ez) = (center.x + 90.0, center.y + 120.0);
                (glam::DVec3::new(ex, ground(ex, ez).max(target.y) + 60.0, ez), target)
            }
            (None, StreamStart::Placed { eye, target, .. }) => (*eye, *target),
        };
        let worldspace = match start {
            StreamStart::Placed { worldspace, .. } => worldspace,
            StreamStart::Exterior(_) => mw_world::ids::exterior(),
        };
        let meta = std::collections::BTreeMap::from([
            ("cell".to_owned(), title.clone()),
            ("camera".to_owned(), format!("{eye:.1} -> {target:.1}")),
            ("bench_ground".to_owned(), self.bench_ground.to_string()),
            ("rings".to_owned(), format!("near {:?} far {:?}", self.near_ring, self.far_ring)),
            ("render".to_owned(), render.label()),
            ("prepass".to_owned(), self.prepass.to_string()),
        ]);
        let bench_ground = self.bench_ground;
        let mut perf = Perf::new(&self.perf, self.bench.as_deref(), self.bench_update_baseline, meta, |scenario| {
            if bench_ground && let sf_diag_bevy::sf_diag::Measure::Path { keyframes, .. } = &mut scenario.measure {
                for k in keyframes {
                    k.position.y += ground(k.position.x, k.position.z);
                }
            }
        })?;
        asset_switches(&perf.off, Quality::resolve(self.quality));
        if let Some((_, settings)) = &mut perf.bench {
            // big_space: the app converts the pose to grid coordinates.
            settings.apply_transform = false;
        }
        println!("camera {eye:.1} -> {target:.1}");
        let weather = WeatherSetup::build(db, eye, self.day * 24.0 + hour, self.weather.as_ref(), 0);
        if let Some(t) = &weather.start {
            println!("weather {t}{}", if self.weather.is_some() { " (forced)" } else { "" });
        }
        Ok(ExteriorOptions {
            title,
            eye,
            target,
            screenshot: self.screenshot.clone(),
            screenshot_anyway: self.screenshot_anyway,
            settle: self.settle,
            anim_hot: anim_hot_setup(&store, install),
            store,
            manifest,
            lod_tint: self.lod_tint,
            scene: self.scene,
            terrain_lod: self.terrain_lod,
            wireframe: self.wire,
            rings: self.rings,
            physics_debug: self.physics_debug,
            near_ring: self.near_ring,
            far_ring: self.far_ring,
            no_lights: self.no_lights || perf.off.has(Part::Lights),
            far_tint: self.far_tint,
            prepass: self.prepass,
            mute: self.mute,
            hour,
            day: self.day,
            sun_size: self.sun_size,
            clouds: self.clouds,
            haze: self.haze,
            dust: self.dust,
            fog: self.fog,
            weather: Some(weather),
            quality: Quality::resolve(self.quality),
            quality_set: self.quality.is_some() || std::env::var_os(Quality::ENV).is_some(),
            menu_graphics: self.bench.is_none() && self.screenshot.is_none(),
            texture_cap: self.texture_cap,
            perf,
            lights: light_infos(db),
            world: mw_doors_bevy::WorldLinks::build(db),
            water: WaterInputs::build(db),
            use_door: self.use_door.unwrap_or(0),
            activate: self.activate.unwrap_or(0),
            open_ui: self.open_ui.clone(),
            actors: None,
            level: None,
            worldgen: None,
            start_in_main_menu: false,
            prepare_again: false,
            movies: mw_exterior_bevy::main_menu::MenuMovies::from_ini(|key| install.ini.as_ref().and_then(|ini| ini.get("Movies", key))),
            questions: mw_exterior_bevy::exterior::IniQuestions::from_ini(|section, key| install.ini.as_ref().and_then(|ini| ini.get(section, key))),
            day_cycle: mw_exterior_bevy::ai_ambient::day_cycle(mw_weather::ambient::day_times(install.ini.as_ref())),
            bodies: self.bodies,
            cloth: self.cloth,
            worldspace,
            calibration: self.lighting.calibration(),
            render,
        })
    }

    /// `--rt`, `--dlss`, `--off denoiser`, `--off movershadows`, `--off cascadeencoders` and `--off cascadehold`.
    fn render(&self) -> Result<RenderSettings> {
        let off = Off::from_flags(&self.perf.off)?;
        let quality = Quality::resolve(self.quality);
        Ok(RenderSettings::new(self.rt, self.dlss, !off.has(Part::Denoiser), quality)?.with_point_shadows(self.lighting.point_shadows).with_sun_cascades(self.lighting.sun_cascades)
            .with_mover_shadows(!off.has(Part::MoverShadows))
            // F1 is opt-in (`--env BEVYRROWIND_CASCADE_ENCODERS=1`): no win measured with the far-cascade hold on
            // (ledger perf 2026-11-16, walk 11.42 on vs 11.26 off); `--off cascadeencoders` still forces it off.
            .with_cascade_encoders(
                std::env::var_os("BEVYRROWIND_CASCADE_ENCODERS").is_some_and(|v| v == "1") && !off.has(Part::CascadeEncoders),
            )
            .with_cascade_hold(!off.has(Part::CascadeHold)))
    }
}

/// MQ21: dev builds re-bake animation in play into this store and profile.
fn anim_hot_setup(store: &sf_bake::Store, install: &MorrowindInstall) -> Option<mw_bake::anim_hot::HotBakeSetup> {
    mw_boot_bevy::hot_reload::ENABLED
        .then(|| mw_bake::anim_hot::HotBakeSetup { store: store.clone(), profile: mw_bake::profile_name(install), install: install.clone() })
}

/// Where the streamed view starts.
enum StreamStart {
    /// An exterior place: its center (x, z) in world meters.
    Exterior(glam::DVec2),
    /// A worldspace with the default eye and target; its ground is not read.
    Placed { worldspace: sf_world::WorldspaceId, eye: glam::DVec3, target: glam::DVec3 },
}

/// The single-cell viewer's default framing of an interior (eye, target):
/// above and south of the center of its placements.
fn interior_view(placements: &[mw_world::Placement]) -> (glam::DVec3, glam::DVec3) {
    let points = placements.iter().filter(|p| p.model.is_some()).map(|p| glam::Vec3::from_array(p.transform.translation).as_dvec3());
    let (lo, hi) = points.fold((glam::DVec3::INFINITY, glam::DVec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
    if !lo.x.is_finite() {
        return (glam::DVec3::new(0.0, 2.0, 5.0), glam::DVec3::ZERO);
    }
    let center = (lo + hi) / 2.0;
    let extent = (hi - lo).max_element().max(4.0);
    (center + glam::DVec3::new(0.0, extent * 0.45, extent * 0.55), center)
}

/// Ground height (meters) at a world position: the terrain, or the sea
/// where the terrain is under water.
fn ground_m(heights: &mut mw_world::terrain::HeightSampler<'_>, x: f64, z: f64) -> f64 {
    let u = mw_world::convert::UNIT_METERS_F64;
    #[allow(clippy::cast_possible_truncation)]
    let h = heights.height((x / u) as f32, (-z / u) as f32).map_or(0.0, |h| f64::from(h) * u);
    h.max(0.0)
}

/// "ex,ey,ez,tx,ty,tz" in meters, where a y written "+h" is h above the ground.
fn parse_exterior_camera(
    raw: &str,
    ground: &mut dyn FnMut(f64, f64) -> f64,
) -> std::result::Result<(glam::DVec3, glam::DVec3), String> {
    let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
    let [ex, ey, ez, tx, ty, tz] = parts[..] else { return Err("expected six comma-separated values".into()) };
    let num = |v: &str| v.parse::<f64>().map_err(|e| format!("{v:?}: {e}"));
    let mut point = |x: &str, y: &str, z: &str| -> std::result::Result<glam::DVec3, String> {
        let (x, z) = (num(x)?, num(z)?);
        let y = match y.strip_prefix('+') {
            Some(h) => ground(x, z) + num(h)?,
            None => num(y)?,
        };
        Ok(glam::DVec3::new(x, y, z))
    };
    Ok((point(ex, ey, ez)?, point(tx, ty, tz)?))
}

/// Light parameters of every `LIGH` record, by lowercase id.
fn light_infos(db: &RecordDb) -> std::collections::HashMap<String, mw_world::LightInfo> {
    db.iter::<tes3::esp::Light>()
        .filter_map(|(id, _)| {
            let (_, _, light) = mw_world::resolve_base(db, id.as_str())?;
            Some((id.as_str().to_ascii_lowercase(), light?))
        })
        .collect()
}

/// An exterior place: grid "x,y" (its center) or the name of exterior
/// cells (the center of all cells with that name), in world meters (x, z).
fn exterior_place(db: &RecordDb, name: &str) -> Option<(String, glam::DVec2)> {
    let trimmed = name.trim().trim_start_matches('@');
    let grids: Vec<(i32, i32)> = if let Some((x, y)) = trimmed.split_once(',')
        && let (Ok(x), Ok(y)) = (x.trim().parse::<i32>(), y.trim().parse::<i32>())
    {
        vec![(x, y)]
    } else {
        db.iter::<tes3::esp::Cell>()
            .filter(|(_, c)| !c.is_interior() && c.name.eq_ignore_ascii_case(trimmed))
            .map(|(_, c)| c.data.grid)
            .collect()
    };
    if grids.is_empty() {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let n = grids.len() as f64;
    let (sx, sy) = grids.iter().fold((0.0, 0.0), |(a, b), &(x, y)| (a + f64::from(x) + 0.5, b + f64::from(y) + 0.5));
    let cell = mw_world::convert::CELL_UNITS * mw_world::convert::UNIT_METERS_F64;
    let label = if grids.len() == 1 { format!("{trimmed} {:?}", grids[0]) } else { format!("{trimmed} ({} cells)", grids.len()) };
    Some((label, glam::DVec2::new(sx / n * cell, -(sy / n) * cell)))
}

fn parse_camera(raw: &str) -> std::result::Result<(bevy::math::Vec3, bevy::math::Vec3), String> {
    let values: Vec<f32> =
        raw.split(',').map(|v| v.trim().parse::<f32>().map_err(|e| e.to_string())).collect::<std::result::Result<_, _>>()?;
    match values[..] {
        [ex, ey, ez, tx, ty, tz] => Ok((bevy::math::Vec3::new(ex, ey, ez), bevy::math::Vec3::new(tx, ty, tz))),
        _ => Err("expected six comma-separated numbers".into()),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    install_crash_report(&cli);
    let done = run(cli);
    crash::end();
    // After the end is marked: the next process would take this one's mark for a crash.
    let done = done.and_then(|()| first_start::restart());
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Before anything else can die (superfargoth diag.md "Crash report"): `<user data>/crashes`. Only the game itself, as a
/// player starts it, is a run whose end the next start is told about; a tool or a test view leaves a report of a panic.
fn install_crash_report(cli: &Cli) {
    let root = if matches!(cli.command, Some(Command::Playtest { .. })) {
        // Never the player's own folder.
        PathBuf::from(playtest::FOLDER)
    } else {
        mw_mods::UserDirs::detect(cli.user_data.as_deref()).map_or_else(|| PathBuf::from("userdata"), |dirs| dirs.root)
    };
    let root = std::path::absolute(&root).unwrap_or(root);
    let mut scrub = crash::Scrub::of_this_machine();
    scrub.folder(&root, "<user data>", crash::Tail::Whole);
    // Below it are the names the player gave their characters.
    scrub.folder(&root.join("saves"), "<saves>", crash::Tail::Nothing);
    crash::install(crash::CrashConfig {
        dir: root.join("crashes"),
        app: format!("Bevyrrowind {} (commit {})", env!("CARGO_PKG_VERSION"), option_env!("SCRIB_COMMIT").unwrap_or("unknown")),
        scrub,
        marked: cli.command.is_none(),
        settings: sf_diag_bevy::crash::defaults(),
    });
}

/// [`MorrowindInstall::detect`], and the crash report no longer says where the player keeps the game.
fn detect_install(explicit: Option<&std::path::Path>) -> Result<(MorrowindInstall, Origin)> {
    let found = MorrowindInstall::detect(explicit)?;
    name_install(&found.0);
    Ok(found)
}

fn name_install(install: &MorrowindInstall) {
    if let Some(crash) = crash::current() {
        for folder in [&install.data_files, &install.root] {
            crash.name_folder(&std::path::absolute(folder).unwrap_or_else(|_| folder.clone()), "<game data>", crash::Tail::Whole);
        }
    }
}

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[allow(clippy::too_many_lines, reason = "the subcommand dispatch: one short arm per command")]
fn run(cli: Cli) -> Result {
    first_start::remember_folder(cli.user_data.as_deref());
    if let Some(Command::Playtest { name, window, stay, alone, cache }) = &cli.command {
        // Before the profile below is chosen: a playthrough never touches the player's own folder.
        return playtest::run(cli.morrowind.as_deref(), &cli.profile, name, playtest::How { window: window.then_some(playtest::Window { stay: *stay }), alone: *alone, cache: cache.clone() });
    }
    mw_boot_bevy::mods::select(mw_boot_bevy::mods::Selection { user_data: cli.user_data, profile: cli.profile });
    if is_interactive(cli.command.as_ref())
        && let Some(dir) = mw_boot_bevy::mods::user_data()
    {
        mw_devtools_bevy::perf::tunables::set_user_file(dir.join(mw_devtools_bevy::perf::tunables::USER_FILE_NAME));
    }
    let page = start_page(cli.command.as_ref(), cli.setup, mw_devtools_bevy::perf::tunables::user_file());
    if let Some(write) = my_tunables_use(cli.command.as_ref())
        && mw_boot_bevy::mods::user_data().is_some()
    {
        mw_boot_bevy::mods::use_my_tunables(mw_boot_bevy::mods::MyTunables {
            namespaces: mw_boot_bevy::mods::TUNABLE_NAMESPACES,
            in_effect: mw_exterior_bevy::quality_presets::start_store,
            baked: mw_exterior_bevy::quality_presets::baked_tunables,
            write,
        });
    }
    let Some(command) = cli.command else {
        return start(cli.morrowind.as_deref(), cli.setup, page.as_deref());
    };
    let command = match command {
        Command::Detect => return detect(cli.morrowind.as_deref()),
        Command::AnimSources => {
            print!("{}", mw_bake::sources::AnimSources::local().check());
            return Ok(());
        }
        Command::Scene { name, list, file, extra } => {
            return scenes::run(cli.morrowind, name.as_deref(), list, file.as_deref(), extra);
        }
        Command::Perf { command } => return perf::cli::run(command),
        Command::Tunables { md, out, json, my } => {
            if my {
                write_my_tunables(cli.morrowind.as_deref())?;
            }
            return if my && !md && !json { Ok(()) } else { tunables_index(md, out, json) };
        }
        Command::WorldgenView { dirs, settings } => {
            let arms = mw_viewers_bevy::worldgen_view::arms::parse(&dirs)?;
            return if mw_viewers_bevy::worldgen_view::run(arms, settings) { Ok(()) } else { Err("worldgen-view failed".into()) };
        }
        Command::WorldgenDerive { guide, out, drop_anchor, add_stamp, valley, valley_reach_m, valley_core_m } => {
            let started = std::time::Instant::now();
            let stamp_samples_max = mw_worldgen::anchor::Params::default().stamp_samples_max;
            let valley = valley.map(|site| mw_worldgen::derive::ValleyArgs {
                site,
                reach_m: valley_reach_m,
                core_m: valley_core_m,
            });
            let args = mw_worldgen::derive::DeriveArgs {
                guide,
                out,
                drop_anchors: drop_anchor,
                add_stamps: add_stamp,
                stamp_samples_max,
                valley,
                sharp_scale: mw_exterior_bevy::worldgen::WORLDGEN_SHARP.default_value(),
            };
            print!("{}", mw_worldgen::derive::run(&args)?);
            println!("worldgen-derive: {:.1} s total", started.elapsed().as_secs_f64());
            return Ok(());
        }
        other => other,
    };
    let (install, origin) = detect_install(cli.morrowind.as_deref())?;
    match command {
        Command::Detect
        | Command::AnimSources
        | Command::Perf { .. }
        | Command::Playtest { .. }
        | Command::Scene { .. }
        | Command::Tunables { .. }
        | Command::WorldgenView { .. }
        | Command::WorldgenDerive { .. } => {
            unreachable!()
        }
        Command::Info { conflicts } => info(&install, &origin, conflicts),
        Command::Bake { cache, only_map: false, full, quality, set, tunables, .. } => {
            bake(&install, cache, full, quality, &set, &tunables, &mw_boot_bevy::prepare::printed())
        }
        Command::Bake { cache, only_map: true, map_out, map_png, .. } => mw_boot_bevy::bake::run_map(&install, cache, map_out, map_png),
        Command::Weather { command } => mw_environment_bevy::weather::run(&install, command),
        Command::Mods { command } => mods::run(&install, command),
        Command::Data { command } => data_export::run(&install, command),
        Command::Ls { dir } => {
            let vfs = mount(&install, false)?;
            ls(&vfs, dir.as_deref().unwrap_or(""));
            Ok(())
        }
        Command::FurnitureCensus { json } => {
            let (vfs, content) = load(&install, false)?;
            let census = mw_bake::census::run(&content.db, &vfs);
            print!("{census}");
            let path = json.unwrap_or_else(|| mw_bake::sources::local_dir().0.join("generated").join("bands.json"));
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&path, census.bands_json())?;
            println!("wrote {}", path.display());
            Ok(())
        }
        Command::WorldgenDump { out, bin_m } => {
            let started = std::time::Instant::now();
            let (_, content) = load(&install, false)?;
            print!("{}", mw_worldgen::run(&content.db, &out, bin_m)?);
            println!("worldgen-dump: {:.1} s total", started.elapsed().as_secs_f64());
            Ok(())
        }
        Command::WorldgenX10 { out, heights, height_curve, scale } => {
            let started = std::time::Instant::now();
            let (vfs, content) = load(&install, false)?;
            // Model bounds on demand (classification of rocks, member radii), cached per model.
            let cache = std::cell::RefCell::new(std::collections::HashMap::<String, Option<([f32; 3], [f32; 3])>>::new());
            let bounds = |model: &str| {
                if let Some(b) = cache.borrow().get(model) {
                    return *b;
                }
                let b = VfsPath::new(model)
                    .ok()
                    .and_then(|path| vfs.read(&path).ok())
                    .and_then(|bytes| mw_nif::load(&bytes).ok())
                    .and_then(|m| mw_nif::visible_bounds(&m));
                cache.borrow_mut().insert(model.to_owned(), b);
                b
            };
            let params = mw_worldgen::anchor::Params::default();
            let args = mw_worldgen::x10::X10Args { out, heights, height_curve, scale, params };
            print!("{}", mw_worldgen::x10::run(&content.db, &bounds, &args)?);
            println!("worldgen-x10: {:.1} s total", started.elapsed().as_secs_f64());
            Ok(())
        }
        Command::WorldgenSite { anchor, radius_m, guide: Some(guide), cell_m, centre_offset_m, out } => {
            let started = std::time::Instant::now();
            // The road table names LTEX records: the content gives their texture files.
            let (_, content) = load(&install, false)?;
            let mut params = mw_worldgen::site::SiteParams::default();
            if let Some(r) = radius_m {
                params.guide_radius_m = r;
            }
            if let Some(c) = cell_m {
                params.cell_m = c;
            }
            let sharp_scale = mw_exterior_bevy::worldgen::WORLDGEN_SHARP.default_value();
            let table = mw_worldgen::site::SiteTable::builtin()?;
            let centre_offset_m = centre_offset_m.unwrap_or([0.0, 0.0]);
            let args = mw_worldgen::site::SiteArgs { anchor, out, params, table, sharp_scale, centre_offset_m };
            print!("{}", mw_worldgen::site::run_guide(&content.db, &guide, &args)?);
            println!("worldgen-site: {:.1} s total", started.elapsed().as_secs_f64());
            Ok(())
        }
        Command::WorldgenSite { anchor, radius_m, guide: None, cell_m: _, centre_offset_m: _, out } => {
            let started = std::time::Instant::now();
            let (vfs, content) = load(&install, false)?;
            // Models on demand: bounds for every exterior reference (classification, member radii, as worldgen-x10),
            // visible vertices for the anchor's members only (their footprints).
            let model = |model: &str| {
                VfsPath::new(model).ok().and_then(|path| vfs.read(&path).ok()).and_then(|bytes| mw_nif::load(&bytes).ok())
            };
            let cache = std::cell::RefCell::new(std::collections::HashMap::<String, Option<([f32; 3], [f32; 3])>>::new());
            let bounds = |name: &str| {
                if let Some(b) = cache.borrow().get(name) {
                    return *b;
                }
                let b = model(name).and_then(|m| mw_nif::visible_bounds(&m));
                cache.borrow_mut().insert(name.to_owned(), b);
                b
            };
            let points = |name: &str| {
                let m = model(name)?;
                let world = mw_nif::world_transforms(&m);
                let mut out = Vec::new();
                for (node, transform) in m.nodes.iter().zip(&world) {
                    if let (true, Some(mesh)) = (node.visible, node.mesh) {
                        out.extend(m.meshes[mesh].positions.iter().map(|p| transform.transform_point3((*p).into()).to_array()));
                    }
                }
                Some(out)
            };
            let mut params = mw_worldgen::site::SiteParams::default();
            if let Some(r) = radius_m {
                params.radius_m = r;
            }
            let table = mw_worldgen::site::SiteTable::builtin()?;
            let args = mw_worldgen::site::SiteArgs { anchor, out, params, table, sharp_scale: 0.0, centre_offset_m: [0.0, 0.0] };
            print!("{}", mw_worldgen::site::run(&content.db, &bounds, &points, &args)?);
            println!("worldgen-site: {:.1} s total", started.elapsed().as_secs_f64());
            Ok(())
        }
        Command::WorldgenKit { anchor, anchor_scale, out } => {
            let started = std::time::Instant::now();
            let (vfs, content) = load(&install, false)?;
            // Bounds for every exterior reference (the anchor lookup, as worldgen-site); the members' meshes.
            let cache = std::cell::RefCell::new(std::collections::HashMap::<String, Option<([f32; 3], [f32; 3])>>::new());
            let bounds = |name: &str| {
                if let Some(b) = cache.borrow().get(name) {
                    return *b;
                }
                let b = VfsPath::new(name)
                    .ok()
                    .and_then(|path| vfs.read(&path).ok())
                    .and_then(|bytes| mw_nif::load(&bytes).ok())
                    .and_then(|m| mw_nif::visible_bounds(&m));
                cache.borrow_mut().insert(name.to_owned(), b);
                b
            };
            let meshes = |name: &str| {
                let bytes = VfsPath::new(name).ok().and_then(|path| vfs.read(&path).ok())?;
                let m = mw_nif::load(&bytes).ok()?;
                let world = mw_nif::world_transforms(&m);
                let mut points = Vec::new();
                for (node, transform) in m.nodes.iter().zip(&world) {
                    if let (true, Some(mesh)) = (node.visible, node.mesh) {
                        points.extend(m.meshes[mesh].positions.iter().map(|p| transform.transform_point3((*p).into()).to_array()));
                    }
                }
                Some(mw_worldgen::kit::KitMesh { points, blake3: mw_worldgen::kit::hash(&bytes) })
            };
            let mut site = mw_worldgen::site::SiteParams::default();
            if let Some(s) = anchor_scale {
                site.anchor_scale = s;
            }
            let table = mw_worldgen::kit::KitTable::builtin()?;
            let params = mw_worldgen::kit::KitParams::default();
            let args = mw_worldgen::kit::KitArgs { anchors: anchor, out, site, params, table };
            print!("{}", mw_worldgen::kit::run(&content.db, &bounds, &meshes, &args)?);
            println!("worldgen-kit: {:.1} s total", started.elapsed().as_secs_f64());
            Ok(())
        }
        Command::WorldgenTown { placements, kit, out, id, streets, gardens, no_gardens, guide } => {
            let started = std::time::Instant::now();
            let (_, content) = load(&install, false)?;
            let gardens = if no_gardens { None } else { gardens };
            let args = mw_worldgen::town::TownArgs { placements, kit, out, id, streets, gardens, guide };
            print!("{}", mw_worldgen::town::run(&args, |id| mw_world::source::resolve_base(&content.db, id))?);
            println!("worldgen-town: {:.1} s total", started.elapsed().as_secs_f64());
            Ok(())
        }
        Command::WorldgenLayers { guide } => {
            let started = std::time::Instant::now();
            let (_, content) = load(&install, false)?;
            print!("{}", mw_worldgen::layers::run(&content.db, &guide)?);
            println!("worldgen-layers: {:.1} s total", started.elapsed().as_secs_f64());
            Ok(())
        }
        Command::WorldgenFlora { guide, budget } => {
            let started = std::time::Instant::now();
            let (vfs, content) = load(&install, false)?;
            // Model bounds of the nature references (rock classification, the budget's size priority).
            let cache = std::cell::RefCell::new(std::collections::HashMap::<String, Option<([f32; 3], [f32; 3])>>::new());
            let bounds = |model: &str| {
                if let Some(b) = cache.borrow().get(model) {
                    return *b;
                }
                let b = VfsPath::new(model)
                    .ok()
                    .and_then(|path| vfs.read(&path).ok())
                    .and_then(|bytes| mw_nif::load(&bytes).ok())
                    .and_then(|m| mw_nif::visible_bounds(&m));
                cache.borrow_mut().insert(model.to_owned(), b);
                b
            };
            print!("{}", mw_worldgen::flora::run_census(&content.db, &bounds, &guide, budget)?);
            println!("worldgen-flora: {:.1} s total (wrote {})", started.elapsed().as_secs_f64(), guide.join("flora-census.md").display());
            Ok(())
        }
        Command::Uses { id, limit } => {
            let (_, content) = load(&install, false)?;
            for (cell, count) in mw_world::cells_using(&content.db, &id).into_iter().take(limit) {
                let name = mw_world::cell_label(cell);
                println!("{count:>4}  {name}");
            }
            Ok(())
        }
        Command::Extract { path, out } => {
            let vfs = mount(&install, false)?;
            std::fs::write(&out, vfs.read(&VfsPath::new(&path)?)?)?;
            Ok(())
        }
        Command::Which { path } => {
            let vfs = mount(&install, false)?;
            which(&vfs, &path)
        }
        Command::Nif { path } => {
            let vfs = mount(&install, false)?;
            nif(&vfs, &path)
        }
        Command::Anim { path, events, group } => {
            let vfs = mount(&install, false)?;
            let normalized = path.to_ascii_lowercase().replace('\\', "/");
            let path = if normalized.starts_with("meshes/") { normalized } else { format!("meshes/{normalized}") };
            let animation = mw_anim::Animation::from_file(&path, &vfs.read(&VfsPath::new(&path)?)?)?;
            print!("{}", mw_anim::report(&path, &animation, &mw_anim::ReportOptions { events, group }));
            Ok(())
        }
        Command::NifSweep { prefix, examples, all } => {
            let vfs = mount(&install, false)?;
            sweep::run(&vfs, &prefix, examples, all);
            Ok(())
        }
        Command::Record { kind, id } => {
            let (_, content) = load(&install, false)?;
            record(&content.db, &kind, &id)
        }
        Command::Find { kind, pattern, limit } => {
            let (_, content) = load(&install, false)?;
            find(&content.db, &kind, pattern.as_deref(), limit)
        }
        Command::View { cell, model: true, flags } => {
            let vfs = flags.delight(&install, mount(&install, false)?, &mw_mods::base_record_db())?;
            let path = mw_world::model_path(&cell).ok_or("empty model path")?;
            let placement = mw_world::Placement {
                base_id: path.clone(),
                kind: mw_world::BaseKind::Static,
                model: Some(path.clone()),
                transform: mw_nif::coords::Trs::IDENTITY,
                light: None,
                editor_only: false,
            };
            let options =
                flags.options(&install, format!("Bevyrrowind - {path}"), vec![placement], Some([160, 160, 160, 255]))?;
            mw_viewers_bevy::view::run(std::sync::Arc::new(vfs), options)
        }
        Command::View { cell, model: false, flags } => {
            view_cell(&install, &cell, flags)
        }
        Command::Character { ids, screenshot, settle, camera, cache, bodies, cloth, walk, drawn, night } => {
            let (vfs, content) = load(&install, false)?;
            let vfs = delight_from_env(&install, vfs, &content.db, cache.clone())?;
            let store = sf_bake::Store::open(cache_root(cache)?)?;
            let manifest = store.load_manifest(&mw_bake::profile_name(&install))?;
            let camera = camera.as_deref().map(parse_camera).transpose()?;
            let options = mw_viewers_bevy::character_view::CharacterViewOptions { ids, screenshot, settle, camera, bodies, cloth, walk, drawn, night };
            mw_viewers_bevy::character_view::run(std::sync::Arc::new(vfs), std::sync::Arc::new(content.db), store, manifest, options);
            Ok(())
        }
        #[cfg(feature = "dev")]
        Command::ClipPreview(args) => clip_preview(&install, args),
    }
}

/// Whether a command is an interactive game run, which reads the user dev file
/// `<user data>/tunables.toml` and the person's tunables folder ([`my_tunables_use`]): the game itself and `view` (so `scene`) without `--bench` or
/// `--screenshot`. Benchmarks and screenshots read only the `--tunables` files they are given, so a
/// stale local override can't skew a measurement or a baseline (tunables.md "User dev file").
fn is_interactive(command: Option<&Command>) -> bool {
    match command {
        None => true,
        Some(Command::View { flags, .. }) => flags.bench.is_none() && flags.screenshot.is_none(),
        Some(_) => false,
    }
}

/// Whether a command loads the person's tunables folder (`mw_boot_bevy::mods::MY_TUNABLES`), and then whether it writes it: a dev build's
/// game does. `bake` only reads it, as the setup screen's bake does: it prepares what the next start asks for ([`bake`], `next_start`).
fn my_tunables_use(command: Option<&Command>) -> Option<bool> {
    match command {
        Some(Command::Bake { .. }) => Some(false),
        other => is_interactive(other).then_some(cfg!(feature = "dev")),
    }
}

/// `tunables --my`: the folder a played dev run writes, without a window. Without an install the values are
/// the base game's.
fn write_my_tunables(morrowind: Option<&std::path::Path>) -> Result {
    use mw_boot_bevy::mods;
    let folder = mods::my_tunables_folder().ok_or("no user data folder; pass --user-data")?;
    let store = match detect_install(morrowind) {
        Ok((install, _)) => mw_exterior_bevy::quality_presets::start_store(&mods::load(&mods::open(&install, true)?).records)?,
        Err(e) => {
            eprintln!("the game was not found ({e}): the values are the base game's, without your other mods");
            mw_exterior_bevy::quality_presets::start_store(mw_environment_bevy::shadow_tunables::base_records())?
        }
    };
    folder.create().map_err(|e| format!("{}: {e}", folder.root.display()))?;
    let done = folder.refresh(&store);
    println!("{}", folder.files().display());
    println!("{} file(s) written; remove the # before a name and change its value", done.written.len());
    for (path, e) in &done.failed {
        eprintln!("error: {} is left as it is: {e}", path.display());
    }
    if done.failed.is_empty() { Ok(()) } else { Err(format!("{} file(s) not brought up to date", done.failed.len()).into()) }
}

/// `tunables --md [--out PATH]` / `--json`.
fn tunables_index(md: bool, out: Option<PathBuf>, json: bool) -> Result {
    use mw_devtools_bevy::perf::tunables::{index_json, index_markdown};
    let print_md = !json && !md;
    if json {
        println!("{}", index_json()?);
    }
    if md {
        let path = match out {
            Some(p) => p,
            None => repo_root()?.join("docs").join("tunables-index.md"),
        };
        std::fs::write(&path, index_markdown()?)?;
        println!("wrote {}", path.display());
    }
    if print_md {
        print!("{}", index_markdown()?);
    }
    Ok(())
}

/// The repo root: the first folder from the current one up that holds `docs/wiki/index.md`.
fn repo_root() -> Result<PathBuf> {
    let cwd = std::env::current_dir()?;
    cwd.ancestors()
        .find(|d| d.join("docs").join("wiki").join("index.md").is_file())
        .map(std::path::Path::to_path_buf)
        .ok_or_else(|| format!("no repo root (docs/wiki/index.md) above {}; pass --md <path>", cwd.display()).into())
}

/// `clip-preview`: the jobs from `--clip` and `--batch`, then the capture run.
#[cfg(feature = "dev")]
fn clip_preview(install: &MorrowindInstall, args: ClipPreviewArgs) -> Result {
    use mw_viewers_bevy::clip_preview::{BrowseOptions, ClipPreviewOptions, cook::ClipJob};
    let ClipPreviewArgs { clip, name, source, batch, browse, rate, npc, camera, out, fps, size, ffmpeg, keep_frames, furniture, at, prop, prop_offset, cache } = args;
    let browse = browse.map(|dir| BrowseOptions { dir, source: source.clone().unwrap_or_else(|| "generated".into()), rate });
    let defaults = ClipJob { file: clip.clone().unwrap_or_default(), name, source };
    let mut jobs = Vec::new();
    if clip.is_some() {
        jobs.push(defaults.clone());
    }
    if let Some(batch) = batch {
        let text = std::fs::read_to_string(&batch).map_err(|e| format!("{}: {e}", batch.display()))?;
        jobs.extend(text.lines().filter_map(|l| ClipJob::parse_line(l, &defaults)));
    }
    let (vfs, content) = load(install, false)?;
    let vfs = delight_from_env(install, vfs, &content.db, cache.clone())?;
    let store = sf_bake::Store::open(cache_root(cache)?)?;
    let manifest = store.load_manifest(&mw_bake::profile_name(install))?;
    let options = ClipPreviewOptions { jobs, npc, camera, out, fps, size, ffmpeg, keep_frames, furniture, at, prop, prop_offset, browse };
    if mw_viewers_bevy::clip_preview::run(std::sync::Arc::new(vfs), std::sync::Arc::new(content.db), store, manifest, options) {
        Ok(())
    } else {
        Err("clip-preview: a clip failed (see above)".into())
    }
}

#[cfg(feature = "dev")]
fn parse_size(s: &str) -> std::result::Result<(u32, u32), String> {
    let (w, h) = s.split_once('x').ok_or_else(|| format!("size {s:?}: WxH"))?;
    let (w, h): (u32, u32) = (w.trim().parse().map_err(|e| format!("width: {e}"))?, h.trim().parse().map_err(|e| format!("height: {e}"))?);
    if w < 16 || h < 16 || w % 2 == 1 || h % 2 == 1 {
        return Err(format!("size {s:?}: even numbers, at least 16"));
    }
    Ok((w, h))
}

/// The view flags' defaults (the release start takes no flags).
#[derive(Parser)]
struct DefaultFlags {
    #[command(flatten)]
    flags: ViewFlags,
}

/// `vfs` with the packed menu frames (`mw_boot_bevy::ui_frames`) and the de-lit texture layer
/// unless `BEVYRROWIND_OFF` names `delight` (commands without `--off`).
fn delight_from_env(install: &MorrowindInstall, vfs: Vfs, db: &RecordDb, cache: Option<PathBuf>) -> Result<Vfs> {
    let enabled = !Off::from_flags(&[])?.has(Part::Delight);
    let vfs = mw_boot_bevy::ui_frames::mount(vfs, &mw_boot_bevy::ui_frames::sets(db));
    Ok(mw_boot_bevy::delight::mount(install, vfs, cache, enabled))
}

/// The `bake` command, and the setup screen's work (then without flags, as [`Command::Bake`]'s defaults): `full` looks at every product.
fn bake(install: &MorrowindInstall, cache: Option<PathBuf>, full: bool, quality: Option<Quality>, set: &[String], tunables: &[PathBuf], progress: &sf_ui::progress::Progress) -> Result {
    use mw_devtools_bevy::perf::tunables::{USER_FILE_NAME, store_with};
    let store = store_with(&run_overrides(set, tunables, true, None)?)?;
    // The next start reads the user's own file too.
    let user_file = mw_boot_bevy::mods::user_data().map(|dir| dir.join(USER_FILE_NAME));
    let overrides = run_overrides(set, tunables, false, user_file.as_deref())?;
    let ground = |db: &RecordDb| {
        let (start, next) = mw_exterior_bevy::quality_presets::next_start(&store, db, quality, &overrides);
        mw_bake::world::ground_cap(start.texture_cap, &next)
    };
    mw_boot_bevy::bake::run(install, cache, &store, full, ground, progress)
}

/// Whether a start goes to the game without the setup screen: all is ready, or data made from other content is there that the game runs
/// with. The second is so after every update, for the game's own files count as content (BG-546); "Prepare the world again" is in the menu.
fn opens_the_game(state: &SetupState) -> bool {
    matches!(state, SetupState::Finished { .. } | SetupState::Ready { why: SetupWhy::Changed, without: true })
}

/// The values of the player's own `file`, when this start opens the start page: never one with a command.
fn start_page(command: Option<&Command>, setup: Setup, file: Option<&std::path::Path>) -> Option<Vec<OverrideSet>> {
    if command.is_some() || setup == Setup::Skip {
        return None;
    }
    // A file that does not read is no reason to stop here: the game stops at it.
    let own = run_overrides(&[], &[], false, file).unwrap_or_else(|e| {
        eprintln!("warning: {e}");
        Vec::new()
    });
    setup.opens_page(|| first_start::start_page_on(&own)).then_some(own)
}

/// No subcommand: the start page with `page` (the player's values for it), else the setup screen when the game cannot run with what is
/// prepared (`docs/specs/setup.md`), else the game, over the content the look has read.
fn start(morrowind: Option<&std::path::Path>, setup: Setup, page: Option<&[OverrideSet]>) -> Result {
    if setup == Setup::Skip {
        return play(&detect_install(morrowind)?.0, None);
    }
    // "Prepare again" looks at everything, also when nothing changed since the last finished bake.
    let again = setup == Setup::Again;
    let (plan, prepared) = first_start::plan(morrowind, again, move |install, progress| bake(install, None, again, None, &[], &[], progress));
    if let Some(own) = page {
        return setup_window::show_page(plan, own);
    }
    let run = SetupRun::start(plan);
    match run.folders().get(first_start::FOLDER_STEP) {
        Some(folder) if opens_the_game(run.state()) => {
            if !matches!(run.state(), SetupState::Finished { .. }) {
                println!("setup: the prepared data was made from other content; the game starts with it");
            }
            let install = MorrowindInstall::open(folder)?;
            name_install(&install);
            play(&install, prepared.take(folder))
        }
        _ => setup_window::show(run),
    }
}

/// The game. The streamed world in player mode where the records say a new game begins
/// ([`mw_world::start`]: feet on the place, facing its heading), under the main menu (`mw_exterior_bevy::main_menu`) until New game.
fn play(install: &MorrowindInstall, content: Option<(Vfs, LoadedContent)>) -> Result {
    let (vfs, mut options) = play_options(install, content, None)?;
    options.prepare_again = true;
    mw_exterior_bevy::exterior::run(vfs, options)
}

/// The flags of a start without any.
fn default_flags(cache: Option<PathBuf>) -> ViewFlags {
    ViewFlags { cache, ..DefaultFlags::parse_from(["bevyrrowind"]).flags }
}

/// The game as a player starts it, on its main menu; over `content` when it was read before.
fn play_options(install: &MorrowindInstall, content: Option<(Vfs, LoadedContent)>, cache: Option<PathBuf>) -> Result<(std::sync::Arc<Vfs>, ExteriorOptions)> {
    let (vfs, content) = content.map_or_else(|| load(install, false), Ok)?;
    let vfs = delight_from_env(install, vfs, &content.db, cache.clone())?;
    let starts = mw_world::start::places(&content.db);
    let start = starts.new_game()?;
    for (id, why) in starts.passed_over() {
        eprintln!("warning: a new game does not begin at {id}, its place is not in the content: {why}");
    }
    let facing = (mw_doors_bevy::arrival_rotation(start.pose.rotation) * bevy::math::Vec3::NEG_Z).as_dvec3();
    // The player drops in under the camera: the eye just above the place, looking its way.
    let eye = start.pose.pos.to_f64() + glam::DVec3::Y * 0.1;
    let from = StreamStart::Placed { worldspace: start.worldspace.clone(), eye, target: eye + facing * 10.0 };
    println!("new game: {} in {}, at {eye:.1} facing {facing:.2}", start.id, start.worldspace.as_str());
    let mut options = default_flags(cache).exterior_options(install, &content.db, "Bevyrrowind".to_owned(), from)?;
    options.start_in_main_menu = true;
    if let Some(w) = &mut options.weather {
        w.load_sounds(&content.db, &vfs);
    }
    options.water = std::mem::take(&mut options.water).with_running(&content.db, &options.store, &options.manifest).with_rivers(&vfs);
    options.actors = Some(std::sync::Arc::new(content.db));
    Ok((std::sync::Arc::new(vfs), options))
}

/// `view <cell>`: an exterior place or an interior, streamed; or an interior
/// in the single-cell viewer.
fn view_cell(install: &MorrowindInstall, cell: &str, flags: ViewFlags) -> Result {
    // Synthetic test levels (TS1): `level:<name>`.
    if let Some(name) = cell.strip_prefix(mw_exterior_bevy::level::PREFIX) {
        return level::view(install, name, flags);
    }
    // Generated worlds (worldgen G1): `world:<guide dir>`.
    if let Some(dir) = cell.strip_prefix(world::PREFIX) {
        return world::view(install, dir, flags);
    }
    let (vfs, content) = load(install, false)?;
    let vfs = flags.delight(install, vfs, &content.db)?;
    // Exterior cells (by grid "x,y" or by name) stream the whole exterior.
    let interior = mw_world::find_cell(&content.db, cell).filter(|c| c.is_interior());
    if interior.is_none()
        && let Some((label, center)) = exterior_place(&content.db, cell)
    {
        let options = exterior_start(install, &vfs, content.db, (&label, center), flags)?;
        return mw_exterior_bevy::exterior::run(std::sync::Arc::new(vfs), options);
    }
    let found = interior.ok_or_else(|| format!("no cell {cell:?}"))?;
    let (placements, skipped) = mw_world::cell_placements(&content.db, found);
    // Interiors stream like the exterior (doors work); the single-cell
    // viewer remains for what the streamed view lacks.
    if !flags.wants_single_cell() {
        let (eye, target) = interior_view(&placements);
        let start = StreamStart::Placed { worldspace: mw_world::ids::worldspace_of(found), eye, target };
        println!("interior {}: streamed view (--single-cell for the single-cell viewer)", found.name);
        let mut options = flags.exterior_options(install, &content.db, format!("Bevyrrowind - {}", found.name), start)?;
        if let Some(w) = &mut options.weather {
            w.load_sounds(&content.db, &vfs);
        }
        options.water = std::mem::take(&mut options.water).with_running(&content.db, &options.store, &options.manifest).with_rivers(&vfs);
        options.actors = Some(std::sync::Arc::new(content.db));
        return mw_exterior_bevy::exterior::run(std::sync::Arc::new(vfs), options);
    }
    if !skipped.is_empty() {
        eprintln!("warning: {} references with unknown base records", skipped.len());
    }
    println!("{}: {} placements", found.name, placements.len());
    let ambient = found.atmosphere_data.as_ref().map(|a| a.ambient_color);
    let options = flags.options(install, format!("Bevyrrowind - {}", found.name), placements, ambient)?;
    mw_viewers_bevy::view::run(std::sync::Arc::new(vfs), options)
}

fn detect(explicit: Option<&std::path::Path>) -> Result {
    for candidate in mw_install::candidates(explicit) {
        let verdict = match MorrowindInstall::open(&candidate.path) {
            Ok(_) => "OK",
            Err(_) => "-",
        };
        println!("{verdict:>3}  {:<40} {}", format!("{:?}", candidate.origin), candidate.path.display());
    }
    match MorrowindInstall::detect(explicit) {
        Ok((install, origin)) => {
            println!("\nusing {} ({origin:?})", install.root.display());
            println!("game files: {}", install.game_files().join(", "));
            println!("archives:   {}", install.archives().join(", "));
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

fn info(install: &MorrowindInstall, origin: &Origin, conflicts: usize) -> Result {
    println!("install: {} ({origin:?})", install.root.display());
    let (_, content) = load(install, true)?;
    let report = content.db.conflict_report();
    println!("\nrecords: {} live\n", report.total_live());
    print!("{}", report.render(&content.db, conflicts));
    Ok(())
}

fn ls(vfs: &Vfs, dir: &str) {
    for entry in vfs.read_dir(dir) {
        match entry {
            DirEntry::Dir(name) => println!("{name}/"),
            DirEntry::File(path) => {
                let winner = vfs.resolve(&path).map(|s| vfs.source(s).label().to_owned()).unwrap_or_default();
                println!("{:<48} {winner}", path.file_name());
            }
        }
    }
}

fn which(vfs: &Vfs, raw: &str) -> Result {
    let path = VfsPath::new(raw)?;
    let providers = vfs.providers(&path);
    if providers.is_empty() {
        return Err(format!("{path} is not in the VFS").into());
    }
    for source in providers {
        println!("{}", vfs.source(*source).label());
    }
    Ok(())
}

fn nif(vfs: &Vfs, raw: &str) -> Result {
    let path = match mw_world::model_path(raw) {
        Some(p) if !raw.to_ascii_lowercase().replace('\\', "/").starts_with("meshes/") => p,
        _ => raw.to_owned(),
    };
    let model = mw_nif::load(&vfs.read(&VfsPath::new(&path)?)?)?;
    println!("{path}: marker={} no_collision={} had_skin={}", model.marker, model.no_collision, model.had_skin);
    if let Some((lo, hi)) = mw_nif::visible_bounds(&model) {
        println!("bounds (engine meters): {lo:.2?} .. {hi:.2?}");
    }
    for (i, node) in model.nodes.iter().enumerate() {
        let depth = std::iter::successors(node.parent, |&p| model.nodes[p].parent).count();
        let mesh = node.mesh.map_or(String::new(), |m| {
            let mesh = &model.meshes[m];
            format!("  mesh#{m} {} tris, material#{}", mesh.indices.len() / 3, mesh.material)
        });
        let hidden = if node.visible { "" } else { "  [hidden]" };
        let t = node.transform;
        let transform = if t == mw_nif::coords::Trs::IDENTITY {
            String::new()
        } else {
            format!("  t={:.2?} r={:.2?} s={:.2}", t.translation, t.rotation, t.scale)
        };
        println!("{i:>3} {}{:?} {:?}{mesh}{hidden}{transform}", "  ".repeat(depth), node.kind, node.name);
    }
    for (i, m) in model.materials.iter().enumerate() {
        println!(
            "material#{i}: {:?} {:?} {:?} opacity={} diffuse={:?} emissive={:?} vertex_colors={:?}",
            m.base_texture, m.glow_texture, m.alpha_mode, m.alpha, m.diffuse, m.emissive, m.vertex_colors
        );
    }
    if !model.text_keys.is_empty() {
        println!("text keys: {:?}", model.text_keys);
    }
    for c in &model.controllers {
        let target = match &c.target {
            mw_nif::anim::Target::Transform { node, track } => format!(
                "transform node#{node} t={} r={} s={}",
                track.translation.is_some(),
                track.rotation.is_some(),
                track.scale.is_some()
            ),
            mw_nif::anim::Target::Visibility { node, .. } => format!("visibility node#{node}"),
            mw_nif::anim::Target::Alpha { material, .. } => format!("alpha material#{material}"),
            mw_nif::anim::Target::MaterialColor { material, slot, .. } => format!("{slot:?} color material#{material}"),
            mw_nif::anim::Target::Uv { material, track } => {
                format!("uv material#{material} at 0/0.25/0.5: {:?} {:?} {:?}", track.sample(0.0), track.sample(0.25), track.sample(0.5))
            }
        };
        let t = c.timing;
        println!(
            "controller: {target}  [{:.2}..{:.2}] x{} {:?} auto_play={} random_start={}",
            t.start, t.stop, t.frequency, t.cycle, c.auto_play, c.random_start
        );
    }
    for p in &model.particles {
        println!(
            "particles: node#{} emitter#{} material#{} max={} rate={:.1}/s life={:.2}+{:.2}s speed={:.2}m/s radius={:.3}m color={:?} auto_play={} modifiers={:?}",
            p.node,
            p.emitter,
            p.material,
            p.max_particles,
            p.birth_rate,
            p.lifespan,
            p.lifespan_variation,
            p.speed,
            p.initial_size,
            p.initial_color.to_array(),
            p.auto_play,
            p.modifiers.iter().map(|m| match m { mw_nif::particles::Modifier::Color(_) => "Color".to_owned(), other => format!("{other:?}") }).collect::<Vec<_>>()
        );
    }
    Ok(())
}

fn unknown_kind(kind: &str) -> Box<dyn std::error::Error> {
    format!("unknown record kind {kind:?}; known kinds: {}", mw_records::KINDS.join(" ")).into()
}

fn record(db: &RecordDb, kind: &str, id: &str) -> Result {
    struct Show<'a>(&'a RecordDb, RecordId);
    impl KindVisitor for Show<'_> {
        type Output = Option<String>;
        fn visit<T: std::fmt::Debug + Send + Sync + 'static>(self) -> Option<String> {
            let entry = self.0.entry::<T>(&self.1)?;
            let history: Vec<String> =
                entry.history.iter().map(|t| format!("{} ({})", self.0.source(t.source).name, sf_records::describe(t))).collect();
            let value = entry.value.as_ref().map_or_else(|| "<deleted>".to_owned(), |v| format!("{v:#?}"));
            Some(format!("{value}\n\nhistory: {}", history.join(" -> ")))
        }
    }
    let shown = mw_records::visit_kind(kind, Show(db, RecordId::new(id))).ok_or_else(|| unknown_kind(kind))?;
    println!("{}", shown.ok_or_else(|| format!("no {kind} record {id:?}"))?);
    Ok(())
}

fn find(db: &RecordDb, kind: &str, pattern: Option<&str>, limit: usize) -> Result {
    struct Find<'a>(&'a RecordDb, Option<String>, usize);
    impl KindVisitor for Find<'_> {
        type Output = (Vec<String>, usize);
        fn visit<T: std::fmt::Debug + Send + Sync + 'static>(self) -> (Vec<String>, usize) {
            let matches: Vec<String> = self
                .0
                .iter::<T>()
                .map(|(id, _)| id.to_string())
                .filter(|id| self.1.as_deref().is_none_or(|p| id.contains(p)))
                .collect();
            let total = matches.len();
            (matches.into_iter().take(self.2).collect(), total)
        }
    }
    let pattern = pattern.map(str::to_ascii_lowercase);
    let (ids, total) = mw_records::visit_kind(kind, Find(db, pattern, limit)).ok_or_else(|| unknown_kind(kind))?;
    for id in &ids {
        println!("{}", id.replace('\u{1f}', " / "));
    }
    if total > ids.len() {
        println!("... {} more (use --limit)", total - ids.len());
    }
    Ok(())
}

/// The `--off` parts read when model materials are built (leaf cutouts and transmission) or
/// applied to them (normal, ORM and depth maps, TX-lab), and the preset's parallax (tx-pom): set
/// before the app is built.
fn asset_switches(off: &Off, quality: Quality) {
    mw_assets::set_cutout_foliage(!off.has(Part::LeafMask));
    mw_assets::set_foliage_transmission(!off.has(Part::FoliageTransmission));
    mw_assets::set_material_maps(!off.has(Part::NormalMaps), !off.has(Part::Orm), !off.has(Part::Parallax));
    mw_assets::set_parallax(mw_exterior_bevy::quality_presets::level_parallax(quality));
}

/// Lighting calibration overrides (see `mw_assets::LightCalibration`).
#[derive(clap::Args)]
struct Lighting {
    /// Light power, lumens per square meter of light radius.
    #[arg(long)]
    lumens: Option<f32>,
    /// Light range cutoff as a multiple of its radius, for lamps holding a shadow map.
    #[arg(long)]
    range: Option<f32>,
    /// Light range cutoff as a multiple of its radius without a shadow map
    /// (A/B the reach-by-shadow-state rule: `--range-unshadowed 4` is the old reach).
    #[arg(long = "range-unshadowed")]
    range_unshadowed: Option<f32>,
    /// Ambient luminance (nits) for a white cell ambient.
    #[arg(long)]
    ambient: Option<f32>,
    /// Night exposure floor, EV100: the darkest exposure a view may take (alias of
    /// `--set exposure.min_ev100=<v>`, live tunable; default 4.5).
    #[arg(long)]
    exposure_floor: Option<f32>,
    /// Exterior ambient floor at night, nits (alias of `--set sky.night.ambient_nits=<v>`, live tunable).
    #[arg(long)]
    night_ambient: Option<f32>,
    /// Point lights casting shadows (the most important, `sf_sky_bevy::shadow_importance`; default by `--quality`;
    /// env `BEVYRROWIND_POINT_SHADOWS`).
    #[arg(long)]
    point_shadows: Option<usize>,
    /// Sun cascades `COUNT:METERS` instead of the preset's (A/B; env `BEVYRROWIND_SUN_CASCADES`).
    #[arg(long, value_parser = parse_sun_cascades)]
    sun_cascades: Option<(usize, f32)>,
}

/// Lab knobs. Light lab (`view level:light-lab`, docs/specs/test-levels.md "light-lab"): they edit the
/// level's parametric lights, so a perf sweep (`perf sweep`) steps one per run. Texture lab: what it shows.
#[derive(clap::Args)]
struct LabFlags {
    /// Levels with `lights`: this many lights instead of the level's count.
    #[arg(long = "lab-lights")]
    lights: Option<u32>,
    /// Levels with `lights`: lay them on a ring of this radius (m) around the rig center.
    #[arg(long = "lab-ring")]
    ring: Option<f32>,
    /// Levels with `lights`: the lights' radius, m (range = radius x `--range`).
    #[arg(long = "lab-radius")]
    radius: Option<f32>,
    /// Levels with `lights`: orbit the rig center at this rate, deg/s (moving lights).
    #[arg(long = "lab-orbit")]
    orbit: Option<f32>,
    /// Texture lab (`level:texture-lab`, or any level): these textures as swatches (comma list; bare
    /// names get `textures/` and `.dds`) instead of the lab's defaults.
    #[arg(long = "lab-textures", value_delimiter = ',')]
    textures: Option<Vec<String>>,
    /// Texture lab: these models (comma list, VFS paths under `meshes/`) on the turntable instead of the defaults.
    #[arg(long = "lab-models", value_delimiter = ',')]
    models: Option<Vec<String>>,
    /// Rock lab (`level:rock-lab`): these textures for the rocks (comma list; bare names get `textures/`
    /// and `.dds`; X cycles them) instead of the lab's defaults.
    #[arg(long = "rock-textures", value_delimiter = ',')]
    rock_textures: Option<Vec<String>>,
}

impl Lighting {
    fn calibration(&self) -> mw_assets::LightCalibration {
        let mut calibration = mw_assets::LightCalibration::default();
        calibration.lumens_per_radius_sq = self.lumens.unwrap_or(calibration.lumens_per_radius_sq);
        calibration.range_scale = self.range.unwrap_or(calibration.range_scale);
        calibration.unshadowed_range_scale = self.range_unshadowed.unwrap_or(calibration.unshadowed_range_scale);
        calibration.ambient_nits = self.ambient.unwrap_or(calibration.ambient_nits);
        calibration.exposure_floor_ev100 = self.exposure_floor.unwrap_or(calibration.exposure_floor_ev100);
        calibration.night_ambient_nits = self.night_ambient.unwrap_or(calibration.night_ambient_nits);
        calibration
    }
}

/// `--quality` values.
fn parse_quality(s: &str) -> std::result::Result<Quality, String> {
    Quality::parse(s).ok_or_else(|| format!("unknown quality {s:?}: extremely-low, low, medium, high, ultra"))
}

/// `--clouds` values (the `sf_atmos` cloud genera).
fn parse_clouds(s: &str) -> std::result::Result<sf_atmos_bevy::sf_atmos::CloudPreset, String> {
    sf_atmos_bevy::sf_atmos::CloudPreset::parse(s).ok_or_else(|| {
        let names: Vec<_> = sf_atmos_bevy::sf_atmos::CloudPreset::ALL.iter().map(|c| c.0).collect();
        format!("unknown clouds {s:?}: {}", names.join(", "))
    })
}

fn parse_bodies(s: &str) -> std::result::Result<sf_character_bevy::SmoothBodies, String> {
    match s.to_ascii_lowercase().as_str() {
        "smooth" => Ok(sf_character_bevy::SmoothBodies::Smooth),
        "vanilla" => Ok(sf_character_bevy::SmoothBodies::Vanilla),
        other => Err(format!("bodies {other:?}: smooth or vanilla")),
    }
}

/// What the streamed exterior starts with at `place` (its label and center).
fn exterior_start(
    install: &MorrowindInstall,
    vfs: &Vfs,
    db: RecordDb,
    (label, center): (&str, glam::DVec2),
    flags: ViewFlags,
) -> Result<ExteriorOptions> {
    println!("exterior at {label}: ({:.0}, {:.0}) m", center.x, center.y);
    let mut options = flags.exterior_options(install, &db, format!("Bevyrrowind - {label}"), StreamStart::Exterior(center))?;
    if let Some(w) = &mut options.weather {
        w.load_sounds(&db, vfs);
    }
    options.water = std::mem::take(&mut options.water).with_running(&db, &options.store, &options.manifest).with_rivers(vfs);
    options.actors = Some(std::sync::Arc::new(db));
    Ok(options)
}

#[cfg(test)]
#[path = "travel_reach_tests.rs"]
mod travel_reach_tests;

#[cfg(test)]
#[path = "quiet_scripts_tests.rs"]
mod quiet_scripts_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("bevyrrowind").chain(args.iter().copied())).expect("parses")
    }

    #[test]
    fn view_takes_set_and_tunables_files() {
        let cli = parse(&["view", "-2,-9", "--set", "shadow.lamp.count=4", "--set", "select.gate=on", "--tunables", "a.toml"]);
        let Some(Command::View { flags, .. }) = &cli.command else { panic!("view") };
        assert_eq!(flags.perf.set, ["shadow.lamp.count=4", "select.gate=on"]);
        assert_eq!(flags.perf.tunables, [PathBuf::from("a.toml")]);
        assert!(is_interactive(cli.command.as_ref()));
    }

    /// T5b: `--quality` takes the five levels of `sf.graphics_preset`, `extremely-low` spelled either way.
    #[test]
    fn quality_takes_extremely_low() {
        for spelling in ["extremely-low", "extremely_low"] {
            let cli = parse(&["view", "-2,-9", "--quality", spelling]);
            let Some(Command::View { flags, .. }) = &cli.command else { panic!("view") };
            assert_eq!(flags.quality, Some(Quality::ExtremelyLow), "{spelling}");
        }
        assert!(Cli::try_parse_from(["bevyrrowind", "view", "-2,-9", "--quality", "epic"]).is_err());
    }

    /// BG-546: an update of the game's own files is no reason to stop the player; what the game cannot run with is, and so is "Prepare again".
    #[test]
    fn a_start_with_usable_data_goes_to_the_game() {
        let ready = |why, without| SetupState::Ready { why, without };
        assert!(opens_the_game(&ready(SetupWhy::Changed, true)));
        assert!(!opens_the_game(&ready(SetupWhy::Changed, false)));
        assert!(!opens_the_game(&ready(SetupWhy::Again, true)));
    }

    #[test]
    fn the_setup_page_opens_when_asked_for_and_never_beside_a_command() {
        let folder = tempfile::tempdir().unwrap();
        let file = |text: &str| {
            let path = folder.path().join("tunables.toml");
            std::fs::write(&path, text).unwrap();
            path
        };
        let opens = |args: &[&str], text: Option<&str>| {
            let cli = parse(args);
            start_page(cli.command.as_ref(), cli.setup, text.map(file).as_deref()).is_some()
        };
        let on = Some("ui.setup.start_page = true\n");
        // Off, as shipped: the flag alone opens it.
        for text in [None, Some(""), Some("shadow.lamp.count = 4\n"), Some("ui.setup.start_page = false\n")] {
            assert!(!opens(&[], text) && !opens(&["--setup", "again"], text) && !opens(&["--setup", "skip"], text), "{text:?}");
            assert!(opens(&["--setup", "page"], text), "{text:?}");
        }
        // On: also "Prepare the world again", but what the page itself starts goes to the game.
        assert!(opens(&[], on) && opens(&["--setup", "again"], on) && opens(&["--setup", "page"], on));
        assert!(!opens(&["--setup", "skip"], on));
        // Another line of the file that is wrong is the game's to tell, and so is a file that does not read.
        assert!(opens(&[], Some("no.such = 4\nui.setup.start_page = true\n")));
        for broken in ["ui.setup.start_page = \"often\"\n", "ui.setup.start_page =\n"] {
            assert!(!opens(&[], Some(broken)) && opens(&["--setup", "page"], Some(broken)), "{broken}");
        }
        for command in [&["detect"][..], &["scene", "water"], &["view", "-2,-9"], &["playtest", "walk"], &["bake"]] {
            assert!(!opens(command, on), "{command:?}");
            assert!(!opens(&[&["--setup", "page"], command].concat(), on), "{command:?}");
        }
    }

    #[test]
    fn the_setup_flag_is_hidden_and_for_the_start_alone() {
        use clap::CommandFactory;
        assert_eq!(parse(&[]).setup, Setup::Look);
        for (word, setup) in [("skip", Setup::Skip), ("again", Setup::Again), ("page", Setup::Page)] {
            let cli = parse(&["--morrowind", "x", "--setup", word]);
            assert_eq!((cli.setup, cli.command.is_none()), (setup, true));
        }
        assert!(Cli::try_parse_from(["bevyrrowind", "--setup", "maybe"]).is_err());
        assert_eq!(parse(&["info"]).setup, Setup::Look);
        assert!(!Cli::command().render_long_help().to_string().contains("--setup"));
        // What a start hands to the next one parses.
        let args = first_start::restart_args(["--profile".into(), "p".into()], Setup::Skip, Some("a b".as_ref()));
        let next = Cli::try_parse_from(std::iter::once("bevyrrowind".into()).chain(args)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((next.setup, next.profile.as_str(), next.morrowind), (Setup::Skip, "p", Some("a b".into())));
    }

    #[test]
    fn only_interactive_runs_read_the_user_dev_file() {
        assert!(is_interactive(None));
        let bench = parse(&["view", "-2,-9", "--bench", "benchmarks/x.json"]);
        assert!(!is_interactive(bench.command.as_ref()));
        let shot = parse(&["view", "-2,-9", "--screenshot", "x.png"]);
        assert!(!is_interactive(shot.command.as_ref()));
        assert!(!is_interactive(parse(&["info"]).command.as_ref()));
        // The person's tunables folder: a bake reads what the next start will, and writes nothing; a measurement never loads it.
        let played = Some(cfg!(feature = "dev"));
        assert_eq!((my_tunables_use(None), my_tunables_use(parse(&["bake"]).command.as_ref())), (played, Some(false)));
        assert_eq!((my_tunables_use(bench.command.as_ref()), my_tunables_use(shot.command.as_ref())), (None, None));
    }

    #[test]
    fn tunables_index_flags() {
        let md = |cli: Cli| match cli.command {
            Some(Command::Tunables { md, out, json, .. }) => (md, out, json),
            _ => panic!("tunables"),
        };
        assert_eq!(md(parse(&["tunables", "--md"])), (true, None, false));
        assert_eq!(md(parse(&["tunables", "--md", "--out", "x.md"])), (true, Some(PathBuf::from("x.md")), false));
        assert!(Cli::try_parse_from(["bevyrrowind", "tunables", "--out", "x.md"]).is_err());
        assert_eq!(md(parse(&["tunables", "--json"])), (false, None, true));
        assert!(matches!(parse(&["tunables", "--my"]).command, Some(Command::Tunables { my: true, md: false, json: false, .. })));
    }
}
