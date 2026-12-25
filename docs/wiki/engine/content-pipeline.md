# Content pipeline: VFS, records, mods, adapters, bake

## What it does

Every piece of content (base game, DLC, mod) is a mod. Mods mount file layers into one VFS and apply record files into one
record database. Expensive derived assets (cooked meshes, textures, terrain, nav, far field, scripts) are produced once by
`bevyrrowind bake` into a content-addressed store and read by the game. Framework crates are game-agnostic (`sf_*`);
Morrowind formats plug in as adapters (`mw_*`).

## How it works

**VFS.** `VfsSource` (`superfargoth/crates/sf_vfs/src/lib.rs:37`) is the only extension point (loose dir `DirSource`, archives,
generated `mem.rs`). `VfsBuilder::mount` (`:101`) in priority order, last mounted wins; `build` (`:113`) makes an immutable
lock-free index. `Vfs::read` `:195`, `resolve_preferring` `:210`. Changed layers rebuild (`rebuild.rs`) and publish through
`SharedVfs` (`shared.rs`); `watch.rs` drives hot reload (feature `watch`).

**Records.** `RecordDb` (`sf_records/src/store.rs`) keeps the resolved value of every record plus provenance per source
(`Op` `:10`, `Touch` `:18`). Kinds are arbitrary Rust types; serde kinds also load from RON/TOML record files
(`apply_record_file`, `file.rs`; `register_serde`, or `register` then `add_serde_codec`), patched by field path (`PatchOp`, `patch.rs:14`), so the conflict report separates real
conflicts from disjoint-field merges (`report.rs`).

**Mods.** `ContentAdapter` (`sf_mods/src/adapter.rs:19`) synthesizes manifests and record loaders for legacy formats. Downloads: `add_mods` (`sf_mods/src/list.rs`) takes a folder, zip, 7z or rar; the start page shows the mods of one download as one row (`ModList::downloads`); a part of one is a mod with `choice`, off until switched on; `IssueKind::NotUsed` says what does nothing here, and with `asks` keeps a new mod off until the player confirms (`mod-install.md`).
`ModRepository::scan`, `Profile`, `resolve_load_order` (`order.rs:37`, keeps profile order where constraints allow), then
`load_profile` (`load.rs:179`) mounts the VFS, applies records and returns `LoadedProfile` with a `ModReport`. Manifest:
`ModManifest` (`manifest.rs:53`). Host-side game wiring: `mw_boot_bevy/src/mods.rs`, hot reload `hot_reload.rs`.

A folder without `mod.toml` is offered to the adapters (`ContentAdapter::folder_mods`): `mw_mods/src/folder.rs` finds the `Data Files` part of
an old Morrowind mod, and `MwAdapter` makes a mod per content file of it (specs/mods.md "Folders without a `mod.toml`"). Archives of such a
folder are labelled `<mod id>:<file>`; the bake knows no stat for them and hashes what it reads of them in every run.

**Morrowind adapters.**
- `mw_vfs`: `BsaSource` (`mw_vfs/src/lib.rs:17`) and `mount_install` (`:108`): `Morrowind.bsa`, then INI archives, then
  loose `Data Files`; loose beats archives.
- `mw_records`: ESM/ESP onto `RecordDb` (`load` `lib.rs:174`, `apply_plugin` `:244`); later files replace records, cells
  merge references (keyed by source id), INFO keyed under topic. The kind list (`tes3_kinds!`) and the serde codecs live in
  `mw_records_codec`, built unoptimized in dev (cold code); `mw_records` registers the kinds, then `add_serde_codecs`.
- `mw_mods`: `MwAdapter` (`mw_mods/src/lib.rs:263`), the builtin `mw` mod pinned first. It mounts the base content
  folders, `superfargoth/base/` then `bevyrrowind/base/` (`base_folders`, found by `sf_base`: `base/<name>` beside the
  exe, else the checkout it was built from), and applies every record file in `RECORD_FOLDERS`. Nothing of them is
  compiled in; dev builds watch them, so an edited or a new file shows in the running game.
- `mw_nif`: `parse` (`lib.rs:163`) and `convert` (`:171`) NIF to engine-neutral `sf_model::Model` (Y up, meters, properties
  inherited, controllers to tracks). `mw_bake::to_model` (`importer.rs:207`) adapts it for the bake.
- Damaged videos and textures: `sf_video/src/bink.rs` `check_header` and `sf_texture/src/level_cap.rs` (`level_entries`,
  `check_descriptor`) hold a file's counts and sizes against the file before anything is reserved.
- A mod's `.glb` at a `.nif`'s path is cooked under the `.nif`'s name (`sf_model/src/steps.rs` `ModelSwaps`, `mw_bake/src/lib.rs`
  `model_swaps`); collision and attach points stay the `.nif`'s, and what moves or is worn stays whole.
- Damaged models: `mw_nif/src/damage.rs` refuses loops of nodes, controllers or extra data, graphs too deep or repeated too
  often, and an object count the file has no bytes for (`ModelError::Damaged`). Keys and controller times that are no numbers
  are dropped (`anim.rs`). Text keys with wild times are left out (`kf.rs`). The player's combat and rule files fall
  back to the shipped one each (`PlayerFiles::from_vfs`).
- Damaged content elsewhere: a plugin cut off or with a record that does not parse keeps its other records
  (`mw_records` `read_plugin`); an unreadable folder costs its own files (`DirSource::unreadable`); `Vfs::read_parsed` takes
  the highest version of a file that parses (the bake's `animation/sources.ron` and move rules); a bake step that panics
  fails its own product (`sf_bake` `contained`). Each is one line naming the file and its mod, layer or product.
- NIF controllers play in `mw_assets/src/animation.rs`: node keyframes and visibility per instance (`animate_nodes` `:296`);
  material controllers (UV scroll, alpha, diffuse/emissive colour) once per model on the global clock, stepped at 30 Hz
  (`MATERIAL_ANIM_HZ` `:42`), a pure function of step time, writing a `StandardMaterial` only when the value differs
  (`animate_materials` `:172`, `apply_material_controller` `:223`). Every write is an asset change (re-prepare, bind-group
  slot rewrite). Live gate `mw.matctrl.gate`, on by default (owner 2026-11-17) (alias `BEVYRROWIND_MATCTRL_GATE`; CW-6; filled from spawned entities the first time it turns on): `MaterialUsers` (`:70`), kept by
  observers on `MeshMaterial3d<StandardMaterial>` and the `AnimatedMaterialUser` marker (`:59`, put on mesh nodes of animated
  materials, survives the fogged-copy swap), skips materials no entity drew last frame (`ViewVisibility`) and retries them
  every frame, so one coming into view is current one frame later. Untracked materials animate as before.

**Bake.** `sf_bake` is a build system with constructive traces over a blake3 store (spec: Build Systems a la Carte).
`Step` (`sf_bake/src/lib.rs:106`) has `plan` (known inputs) and `run` (reads recorded through `RunCx`); `ProductKey`
(step + subject) `:49`; `Baker` `:418` runs keys in parallel (rayon) and reuses a product when planned inputs and every
dynamic read still match. `Store` (`store.rs:56`): `objects/ab/cdef..`, `traces.log`, `profiles/` manifests; `FileHashMemo`
(`memo.rs`) caches file hashes by stat. `Baker::pin` (`pin.rs`) runs a step later over a finished bake's products, into another store. `VfsInputs` (`mw_bake/src/inputs.rs`) gives file and record fingerprints.
A file read to hash it (`Inputs::hash_file`) is handed to the step of the same build, so a cold bake reads it once and the
product is made of the bytes its hash is of (`handover.rs`: 256 MiB at most, dropped with the build). A few bytes behind a
large raw product: `RunCx::product_tail`.
Decoded products are shared by digest with a byte limit (`decoded.rs` `Decoded`, one per type in `Baker::shared`; a hit records the same
input as a miss). `sf_model::steps::read_cooked` reads cooked models that way (256 MiB; far field, static scene, demand); `mw_bake`
drops them after the far field and after the demand (`Baker::drop_shared`). A node decodes a submesh once (`sf_lod/src/submeshes.rs`).
`bevyrrowind bake` (`apps/bevyrrowind/src/main.rs:126,750`) runs `mw_boot_bevy/src/bake.rs:23` in this order: models
(`model.info`, `mesh.cook`, `mesh.rest`, `mesh.rig`) + `collision.cook`, `collision.surface` (`mw_bake/src/lib.rs:151`), exterior
(`terrain.*`, `world.*`), nav (`mw.nav.cell/links/space/agents`, `nav.tiles/links/routes`), actors
(skeleton/anim cook, graph compile), item bodies, scripts (MWScript to Luau), de-light and texture cook
(`texture.*`), static scene (`scene.cells`, `scene.chains`), demand, catalog; then the point below; then far field (`lod.*`),
rocks, map, running water. Cache root defaults to `<local data dir>/bevyrrowind/bake`.
It prints a `BakeSummary` and saves the profile manifest.
`FarBake::bake_worldspaces` (`sf_lod/src/bake.rs`) goes texture averages (`lod.texture`, one per texture and kind of mean),
policies, nodes: a product that several threads want at once is made by each of them, so what is shared comes first.

**Side by side.** A `Baker` clone is a handle on the same session, for independent chains on threads of their own (`sf_bake`
`side_by_side_tests.rs`; bake.md "Execution"). `sf_bake/src/chains.rs` `run_chains` runs a named list. `run` lists: ground (first) |
actors with interactables and lamps | scripts; nav, items and textures after the ground; scene with demand after the textures; catalog
after textures and actors; all end before the point below; behind it far | rocks, map, water. Models run alone (the summary counts them).
`bake --set bake.chains_at_once=1`: one after another, the same products; the line `side by side, ...` near the end has each chain's
seconds and start. A chain prints nothing: it returns what to say.

**The game may start before the end.** After the catalog the bake saves a first manifest and prints `the game may start now`
(`mw_bake/src/early.rs` `may_start`, `LATER`); far field, rocks, map and running water follow and the whole is saved again
(with `ai.nav.bake.start_first`, off, also the walking tiles away from the start: `mw_bake/src/nav/first.rs`). Without the
exterior's index or ground nothing is saved there and it says so. The first list also names the old products of the later steps
(`sf_bake/src/early.rs` `Store::save_early`), so a bake that is stopped takes no map or distance away. Until the end there is no stamp and
the stored fingerprint matches no profile: `mods report` says stale. A running game reads the manifest at its start: it sees the rest at
the next one.

**The preset decides one product.** `terrain.layers` is baked at the size the next start loads: `bake --quality`, else `BEVYRROWIND_QUALITY`,
else the options menu's saved picks (`machine.toml`), else High, found by the game's own code (`mw_exterior_bevy/src/quality_presets.rs`
`next_start`, `at_start`). The size is part of the stamp below, so a preset with larger ground textures makes the next bake look and add
the larger product; presets that need the same size do not. [Terrain](terrain.md).

**Nothing changed.** (A content file or archive that could not be read, `sf_mods` `ModIssue::unread`, leaves no stamp: the next bake looks again.) A bake that ends without a failure keeps a stamp of everything it read (`mw_bake/src/finish.rs` `stamp`:
profile fingerprint, executable, tunables, animation folders). The next bake ends right after `load_content` when the stamp,
the manifest, every object and the solved waters are still the same (`sf_bake/src/finish.rs` `Store::last_finish`); else it
says why it looks. A refusal that fails no bake (a rejected clip, a map) is told again by every skip; a disk error leaves no
stamp. A new build looks once.

## Bevy features used

None in the logic crates (Bevy-free by design). Bevy side: `sf_vfs/src/bevy.rs` (asset source for `baked://` and VFS paths),
`sf_model_bevy` reads cooked products. See [Render](../bevy/render-and-visibility.md) for what the products become.

## Switches and counters

`--cache <dir>`; `--full` looks at every product though nothing changed; `BakeReport`/`StepStats` (`lib.rs:341,359`) count hits, runs and time per step.
Re-run bake after changing animation slots or sources.

## Known limits

Game logs: see [streaming ledger](../../ledger/streaming.md) for load-side hitches.

## Specs

`superfargoth/docs/specs/bake.md` (Data model, Inventory, What bakes when, Execution), `mods.md` (Data model, Pipeline, Hot
reload, Bake cache interaction), `bake-mesh-cook.md`; `bevyrrowind/docs/specs/bake-adapter.md`, `nif-runtime.md`.
