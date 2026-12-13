# Base content as a folder

> **Agent summary (2026-12-08).** Status: slices 1 to 6 built (1 to 3: 2026-12-08, 4 to 6: 2026-12-13); next step "Every base file
> through the VFS" (V1-V11) designed 2026-12-13, not built. Owner go 2026-12-08
> (audit `docs/reviews/data-vs-code-audit-2026-12-08.html`, step 2). Framework side: `superfargoth/docs/specs/mods.md`
> "Base content folders". No new research: that spec and the audit hold the sources.

## Goal

The game, the bake and the tests read the base content from one folder on disk. Done when:

1. editing any file in it, then building or testing, compiles nothing;
2. a new file in it is found without a line of Rust, also while a dev build runs;
3. an exe started outside the checkout finds the folder beside it, and says which places it looked in when it doesn't.

Not in this step: how the files are written. Graphs are written by hand since 2026-12-08 (animation.md "Short notation"); clips stay in one
manifest, kinds of object stay closed lists (later steps of the audit).

## What is there now

| Content | Compiled in at | Read through the mod system |
|---|---|---|
| 10 record files | `mw_mods/src/lib.rs:89` `BASE_RECORDS` | yes; dev builds lay the checkout's files over the copies |
| `sf_ai` concerns and drives | `sf_ai/src/concern_feed.rs:32`, `notice.rs:39`, listed in `BASE_RECORDS` | yes, but the disk copies are elsewhere, so no live edit |
| replies, checks, chat, lamp rounds | `mw_mods/src/lib.rs:123` `BUILTIN_DATA`, and a second copy in `mw_rpg`, `mw_ai` | yes |
| 3 graphs, 10 poses, the clip manifest | `mw_graphs/src/{lib.rs:34, poses.rs:17, sources.rs:28}` | yes; but `SourcesManifest::builtin()` and `POSES` are also read directly by the bake (`mw_bake/src/anim.rs:73, 103, 120, 181, 896`), past any mod |
| sword moveset, sparring schedule | nothing since slice 4 (2026-12-13): `bevyrrowind/base/combat/movesets/sword_1h.ron`, `base/combat/sparring.ron` | yes: `mw_player_bevy::PlayerFiles::from_vfs` (`combat.rs`, `lib.rs`, `dummy.rs` read it); tests and viewers use `mw_combat::SWORD_1H` / `SPARRING` (read from `mw_base::GAME`) |
| action rules | nothing since slice 4: `superfargoth/base/framework/rules/{base,traversal,seat}.ron` | yes: `PlayerFiles::from_vfs` -> `rules_with`; `sf_action` names only its paths (`BASE_RULES_PATH` ...), tests use `sf_action::BASE_RULES` (read from `sf_base::FRAMEWORK`) |
| weather extra presets | `mw_mods/src/lib.rs:67` | yes |
| levels, their kits, the scene list | nothing since slice 5 (2026-12-13): `bevyrrowind/base/levels/*.ron`, `*.kit.ron`, `base/scenes.ron`, read through `mw_base::GAME` | not the VFS: `level::find` / `names` and `scenes::load` read the folder directly (no mod layer yet) |

| the rest: lamp overrides, texture profiles, the theme rules, the English strings, groundcover, worldgen tables, difficulty, reactions, rock and climate classes | nothing since slice 6 (2026-12-13): `bevyrrowind/base/{bake,ui,l10n,data,worldgen}/`, `superfargoth/base/framework/{combat,ragdoll,rockgen,worldgen}/` | the lamp overrides yes (the bake reads `bake/lamp_emitters.ron` as a VFS file); the others no: read at run time through `mw_base::GAME` / `sf_base::FRAMEWORK` by the crate that needs them (`LazyLock` text and a `*_PATH` constant) |

About 35 test files also `include_str!` the same files, so a text edit rebuilds those test binaries too.

## Design

**Two folders, one mod.** `superfargoth/base/` holds the framework's defaults, `bevyrrowind/base/` the game's. The
builtin mod `mw` mounts both as plain `DirSource` layers, framework first, in place of the compiled-in layers. One mod,
so no profile file changes.

```
superfargoth/base/framework/records/   sf_ai_concerns.ron, sf_ai_drives.ron
superfargoth/base/framework/rules/     base, traversal, seat (sf_action)
bevyrrowind/base/records/              activities, calendar, ... tunables, reactions
bevyrrowind/base/animation/            graphs/, poses/, sources.ron
bevyrrowind/base/dialogue/  ai/        replies, checks, chat; lamp_rounds
bevyrrowind/base/combat/               movesets/sword_1h.ron, sparring.ron   (built, slice 4)
bevyrrowind/base/weather/              extra-presets.ron
bevyrrowind/base/levels/ scenes.ron    test levels, kits (<name>.kit.ron), the scene list (slice 5)
```

VFS paths stay as they are, so mods that replace a file keep working. Exception: the two `sf_ai` files move from
`records/` to `framework/records/`; `content.records = ["framework/records/", "records/"]` applies them before the
game's `reactions.ron`, which overrides them. Within a folder the order is by name, and no two game files depend on it
(slice 2 proves it: the record set equals today's).

**Finding the folder.** A small crate without dependencies, `sf_base`, has one type:
`BaseFolder { name, checkout }` with `dir()`, `text(path)` and `files(prefix, extension)`. `dir()` takes `base/<name>`
beside the exe, then `checkout` (the source path compiled in), once per process. Neither there: an error that prints
both paths, and the game stops before opening a window. No compiled-in copy as a fallback: it would be the old problem
again, and would hide a broken package. `sf_base::FRAMEWORK` and `mw_base::GAME` are the two values.

**Who may read it directly.** Game code reads through the VFS, so a mod wins. `text()` is for tests, viewers and the
few defaults that exist before a VFS does. It reads at run time, so a test that uses it needs no rebuild.

**Lists that go.** `BASE_RECORDS`, `BUILTIN_DATA`, `mw_graphs::BUILTIN`, `POSES`, `ListedDir`, `BuiltinFolders`,
`embedded_with_disk`, and the `#[cfg(feature = "dev")]` disk mounts in `mw_boot_bevy/src/mods.rs:113-143`. The bake takes
the poses its manifest's slots play (`SourcesManifest::poses`), so a mod's pose needs no list. Dev and release then differ only in the watcher.

## Slices

| | What | Proof |
|---|---|---|
| 1 | `sf_mods`: a `content.records` entry ending in `/` means every record file below it, by path order, resolved again at each record step and in `LoadedProfile::route` | a made-up mod gains a second record file after loading; the route calls it a record and the reload applies it |
| 2 | `sf_base`, `mw_base`; move the records, dialogue, AI and weather files; mount the folders; tests read `text()` | `RecordDb` holds the same records before and after (dump compared once); a new file in `records/` is applied |
| 3 | `mw_graphs` files move; poses taken from the manifest's slots; the bake takes its manifest from the VFS it was given everywhere | bake product keys unchanged; a mod's pose file under a made-up name is baked |
| 4 (built 2026-12-13) | moveset, sparring and action rules read through the VFS: files moved, `include_str!` gone, `PlayerFiles` (in `PlayerClips`) carries them from the VFS to the sheet, the sparring resource and the rule set | `mw_player_bevy` `tests_files`: a made-up mod layer changes one attack's `stamina` (the loaded sheet), the sparring reach, and one rule's slots in the `RuleSet` |
| 5 (built 2026-12-13) | levels, kits and scenes listed from their folders. Moved to `bevyrrowind/base/levels/` and `base/scenes.ron`; `level::names()` lists the folder, `level::find` / `kit::find` read it, `scenes::load` reads `--file` else the folder (the cwd and exe-folder copies and the built-in lists are gone); tests read `mw_base::GAME.text(..)` | `level::tests::a_level_file_dropped_into_levels_is_listed_and_opens_by_name` (a made-up folder and level name) |

| 6 (built 2026-12-13) | the 15 content files the earlier slices left (the Luau runtime library is code and stays, opted out of the census) moved to the base folders and read at run time | `content-census --list embed` is 0; per reader, its lib tests; edit a moved file, `test -p <reader> --no-run`: no "Compiling" line |

After slices 2, 3, 4 and 6: edit one moved file, run `cargo_turn.sh test -p <crate that reads it> --no-run`, expect no
"Compiling" line. `node tools/content-census.mjs --update-baseline` locks in the lower `embed` count.

## Risks

- **An exe kept for a comparison reads today's files.** A release or bench exe used to carry its own content; now an
  older exe in a checkout reads the newer folder. Copy `base/` beside any exe kept for an A/B (`perf suite --exe`).
- **A file moves under a running game** when a session switches branch. Dev builds already live with this (they mount
  the checkout). A record file that doesn't parse applies nothing on a reload and is reported
  (`mw_boot_bevy/src/hot_reload.rs:53`); at start it is an error in the mod report.
- **First start after the change re-checks the bake:** the builtin mod's stamp changes from file contents to size and
  date (`sf_mods/src/load.rs:130`). The traces compare contents, so unchanged products are not rebuilt.
- **`mw_graphs/src/tests.rs:12`** compares and blesses the generated graphs: it must write to the new folder.
- **Slice 3 touches files `wt/joins` also changes** (`mw_graphs`, the graph files), so it starts from main after the merge.
- There is no packaging script yet. Whoever writes one copies both folders to `base/framework` and `base/game` beside the exe.

## Not moved here

Nothing is left (slice 6, 2026-12-13). Open: the slice 6 files are read at run time by the crate that needs them, not through
the VFS (no mod layer replaces them yet, except `bake/lamp_emitters.ron`); the plan is "Every base file through the VFS"
below. `mw_script/luau/mw.luau` stays compiled in: it is the Luau runtime library the emitted scripts call, code
(census opt-out).

## Every base file through the VFS

> Designed 2026-12-13 (owner: "we also want to have mod support in the end"). Not built. Line numbers at `0a25f71f`.

**Goal.** Every base file can be replaced, and every folder added to, by a mod, and a dev build picks the change up live
where the system can swap it. Done when the census guard (slice V10) counts no direct read in game, bake or app code.

**What is already true.** Every base file *is* in the VFS: the builtin mod mounts both base folders as `DirSource` layers
(`mw_mods/src/lib.rs:83`, `:272`), game files at their own path, framework files under `framework/`. A mod's file at the
same path wins. In dev builds the watcher covers those layers. A change that is not a record, script or style file
already arrives as `DataChanged { files, vfs }` (`mw_boot_bevy/src/hot_reload.rs:61`, routed at `:205-213` by
`LoadedProfile::route`, `sf_mods/src/hot.rs:39`). The readers below bypass all of it.

### Readers that bypass the VFS

| File (VFS path) | Reader, path:line | Why no VFS today | How it gets one |
|---|---|---|---|
| `levels/<name>.ron` | `mw_exterior_bevy/src/level.rs:152-193` (`file_text_in`, `names_in`, `find_in`); app `level.rs:16` | found before the content loads (app `level.rs:16`, load at `:26`) | load first, then `find(&vfs, name)`; `names(&vfs)` from `Vfs::read_dir("levels")` (`sf_vfs/src/lib.rs:274`). A `.ron` path argument stays a disk path |
| `levels/<name>.kit.ron` | `level/kit.rs:11-17` via `level::file_text`; `kit::add` at `level.rs:250` | read inside App build, no VFS passed | resolved in app `level.rs` beside the level and carried in `LevelSetup` |
| `scenes.ron` | app `scenes.rs:102-110` | `scene` runs before the install is found (`main.rs:968`) | detect the install, `mw_boot_bevy::mount`, read `scenes.ron` and every `scenes/*.ron` from the VFS (a mod adds a file, not an edit to ours) |
| `ui/morrowind/theme.css` | `mw_boot_bevy/src/ui_theme.rs:110`, pasted into the sheet at `:116-122` | the theme layer is built while the VFS is being built (`mods.rs:110-115`) | the sheet `@import`s the path instead of holding the text, as it does `frames.css` (`ui_theme.rs:101`) |
| `l10n/en/bevyrrowind.ftl` | `mw_controls_bevy/src/lib.rs:524-538` `strings()`; called at `:417`, `mw_rpg_bevy/src/dialogue/words.rs:74` | plugin build, no VFS handle (TODO at `:521`) | `strings(&vfs)`; the app holds the VFS before App build (`exterior::run(Arc<Vfs>, ..)`) |
| `bake/texture_profiles.ron` | `mw_bake/src/texture_profiles.rs:22-25` (`LazyLock`) | a static in a Bevy-free crate | parsed from `loaded.vfs` at `mw_boot_bevy/src/mods.rs:215` and passed to `TextureSources::from_mods` |
| `data/groundcover.ron` | `mw_world/src/groundcover.rs:21`, `:210`; used at `mw_exterior_bevy/src/groundcover.rs:368` | static; the system has no VFS | a resource parsed from `mw_assets::SharedVfs` (`mw_assets/src/lib.rs:101`) when the plugin is added |
| `framework/combat/difficulty.ron` | `sf_combat/src/difficulty.rs:47`, `:106`; `CombatDifficulty::default`, `sf_combat_bevy/src/settings.rs:56` | framework resource default | the game host inserts `CombatDifficulty` parsed from its VFS; the default stays for tests |
| `framework/ragdoll/reactions.ron` | `sf_ragdoll/src/react.rs:226`, `:234`; `RagdollConfig::default`, `sf_physics_bevy/src/ragdoll.rs:93` | same | same, `RagdollConfig.reactions` |
| `framework/rockgen/classes.toml` | `sf_rockgen/src/classes.rs:21`, `:71` (`&'static`); bake `mw_boot_bevy/src/bake.rs:303`; `rock_materials.rs:47`, `:127`; `level/rock_lab.rs:135`, `:341`; app `world.rs:327` | a `&'static` table used by bake and game alike | one `ClassTable` parsed from the VFS: an argument in the bake, a resource in the game; `RockTextureTable::parse` takes it |
| `worldgen/rock_textures.toml` | `mw_exterior_bevy/src/rock_materials.rs:19`, `:61`; `worldgen.rs:326` | static | `RockTextureTable::from_vfs` |
| `worldgen/` site and kit tables | `mw_worldgen/src/site.rs:83`, `:208`; `kit.rs:69`, `:298`; app `main.rs:1075`, `:1114`, `:1153`, `world.rs:168` | statics; every caller has loaded content | `SiteTable::from_vfs`, `KitTable::from_vfs` |
| `worldgen/geology.toml`, `worldgen/scatter_species.toml` | `mw_worldgen/src/flora_rocks.rs:60`, `:251`; `flora.rs:98`, `:692` (fallback after the guide folder's own copy); from app `world.rs:316`, `main.rs:1193` | static fallback | the fallback takes `&Vfs`: guide folder's copy, else the VFS |
| `animation/sources.ron` in 5 bake helpers | `mw_bake/src/anim.rs:72`, `:102`, `:119`, `:174`, `:230` (`SourcesManifest::builtin`) | helpers older than slice 3 | take `&SourcesManifest`, the bake's `from_vfs` copy (already at `anim.rs:613`) |
| `animation/poses/*.ron` for `AnimSet` | `mw_graphs/src/source.rs:208`, `:248` (`poses::builtin_pose`) | viewer and tool path | `AnimSet` gets a pose reader over its VFS |
| `framework/worldgen/{climate_classes,rock_regimes}.toml` | `sf_worldgen/src/climate_classes.rs:69`; `scatter_species.rs:1013`; `climate_map.rs:502` | generators with no install (`worldgen-derive`, `scrib-worldgen`) | stay: base folder or `--classes` (see "Tools") |

Already through the VFS, with a base-folder fallback on a VFS miss that stays as is: records, dialogue (`mw_rpg_bevy/src/dialogue.rs:1232`),
lamp rounds (`ai_ambient.rs:220`), AI lab data (`level/ai_lab_data.rs:45`), player files (`exterior.rs:855`), lamp overrides,
graphs, the clip manifest.

### Mechanism

The host that already holds the mounted VFS reads the file at its VFS path and hands the text, or the parsed value, to the
crate that uses it. Framework and Bevy-free crates keep only `PATH` and `parse(text)`, and gain no `sf_vfs` dependency.
This is slice 4's `PlayerFiles::from_vfs` (`mw_player_bevy/src/lib.rs:235`) made general. There is no second path and no
`ContentSource` trait: `Vfs` already is the source.

- **One helper:** `Vfs::read_text(&self, path: &str) -> io::Result<String>` in `sf_vfs` (path check, UTF-8, byte order mark
  stripped). It replaces the three copies at `mw_player_bevy/src/lib.rs:236`, `mw_exterior_bevy/src/ai_ambient.rs:220`,
  `mw_rpg_bevy/src/dialogue.rs:1233`.
- **Where the VFS is:** the game has it before App build (app `level.rs:49`, `exterior.rs:855`) and as
  `mw_assets::SharedVfs` (inserted `mw_assets/src/lib.rs:130`). The bake gets it from `load_content`
  (`mw_boot_bevy/src/bake.rs:26`). App subcommands with content use `mount`/`load` (`main.rs:1017`ff).
- **Order:** a reader runs after `mods::load` (`mw_boot_bevy/src/mods.rs:134`). The only moves are `level::find` (after
  `load`) and `scene` (mount first). Theme and strings stop being read during the mount.
- **Statics stay for tests and viewers.** `BaseFolder::text` and the `LazyLock` texts stay. Tests that check "the shipped
  file parses" keep reading `GAME.text()`. Game, bake and app paths stop calling them, and V10 counts them.
- **Tools:** generators with no install (`worldgen-derive`, `worldgen-view`, `scrib-worldgen`) and the owner's tools
  (`owner_brief.mjs:37` reads `base/scenes.ron`) see the base folder and their `--file` flags only. A profile needs an
  install, and the owner's checks are base scenes. A mod's generator table counts when a generator runs inside the game's
  profile (app subcommands with content).

### Hot reload (dev builds)

One game-side helper, `hot_reload::reload_file(app, PATH, parse, insert)`, generalises `reload_lamp_rounds`
(`ai_ambient.rs:246-280`). On a `DataChanged` naming `PATH`, it reads `PATH` from the message's snapshot, parses it and
replaces the resource. On a parse error it keeps the old value and warns. Framework resources are swapped by this
game-side system, so framework crates never see `DataChanged`.

| Kind | Live? | What happens |
|---|---|---|
| records, lamp rounds, clip manifest, graphs | yes (today) | `hot_reload.rs`, `ai_ambient.rs`, `anim_hot.rs` |
| moveset, sparring, action rules | yes (V4) | sheet, sparring resource and `RuleSet` rebuilt; the controller takes them at its next action |
| UI theme rules | yes (V2) | needs the CSS source on the watched `SharedVfs` (`ui_theme.rs:124` "not watched", TODO) |
| strings | yes (V3) | `UiLocalizer` rebuilt; text already spawned keeps its string until its screen reopens |
| difficulty, reactions | yes (V5) | resource swapped; the next hit or reaction uses it |
| groundcover | yes (V6) | rebuilt as when its inputs change (`groundcover.rs:360`) |
| level kit | yes (V1) | `ActiveKit` replaced; a row naming an action no lab registered is reported, not run |
| level | restart, then V11 | re-open the level; V11 reloads in place |
| rock classes, rock textures, texture profiles, lamp overrides | restart + bake | bake inputs: logged like a `.nif` change (`hot_reload.rs:206`) |
| worldgen tables | re-run the generator | products, not live state |
| `scenes.ron`, `scenes/*.ron` | next launch | a launch list, nothing running reads it |

### Levels and scenes as mod content

- **Add:** a mod drops `levels/<name>.ron`, with an optional `<name>.kit.ron`. `level::names(&vfs)` lists the VFS folder,
  so `view level:<name>` opens it. A scene for it goes in the mod's `scenes/<mod>.ron`.
- **Override:** the same path in a later layer wins, kit included. The log line names the winning layer (`VfsSource::label`).
- **Scene list:** `scenes.ron` first, then `scenes/*.ron` in VFS path order. A name that appears twice: the later wins, with a
  warning naming both files.

### Slices

Each slice: its test under a made-up mod (`Vfs::with_top_layer(MemSource)`, `sf_vfs/src/lib.rs:258`, over the two base
`DirSource`s). Build-speed check: edit the moved file, `cargo_turn.sh test -p <crate> --no-run`, expect no "Compiling" line.

| | What | Proof ("a mod layer `zz-mod` ...") |
|---|---|---|
| V1 | `Vfs::read_text`; levels and kits through the VFS; `find` after `load`; kit in `LevelSetup`; kit live | adds `levels/zz-dropped.ron` + kit: listed, opens, kit found; replacing `levels/ledges.ron` changes its object count |
| V2 | theme sheet `@import`s the rules; CSS source on the watched snapshot | replacing `ui/morrowind/theme.css` changes a styled node's value in a headless `UiCssPlugin` app |
| V3 | `strings(&vfs)`, live | replacing the `.ftl` changes one `keybind-*` label |
| V4 | `reload_file` helper; player files live | a `DataChanged` with a changed sword file changes the loaded sheet's `stamina` |
| V5 | difficulty and reactions inserted by the host, live | replacing `framework/combat/difficulty.ron` changes `CombatDifficulty` |
| V6 | groundcover from the VFS, live | replacing the file changes one species' density in `GroundcoverData` |
| V7 | rock classes and rock textures from the VFS; the bake reads and traces them | a row added to `classes.toml` gets a library product key |
| V8 | texture profiles from `loaded.vfs` | a profile added by a mod resolves for a mod's `[texture] profile` |
| V9 | worldgen tables, bake manifest helpers, `AnimSet` poses | replacing the site table changes `road_textures` |
| V10 | scenes from the VFS; census guard: direct base reads outside tests and viewers baselined at 0 | `scenes/zz-mod.ron` adds `zz-scene`; `content-census --check` fails on a new `GAME.text` in game code |
| V11 | level reload in place (dev): streaming index, actors, nav solids rebuilt behind the loading screen and its progress bar; camera and clock kept | editing the open level's object list respawns it in a headless `level::live` app |

Order: what the owner and players see first (levels, theme, strings), then live swaps, then bake inputs, which carry the
most risk. V11: owner go 2026-12-13, on one condition: while the level rebuilds, the player sees that something is
loading (the game's loading screen with its progress bar, reused, never a frozen frame).

### Risks

- **A level name typo errors after the content loads** (seconds, not instantly). `scene --list` needs an install.
- **Bake and game must agree:** rock classes and texture profiles shape bake products. The rock library step hashes the
  classes text into its trace. Otherwise a mod's row runs against a library baked without it.
- **A reader left on a static ignores mods without a word.** V10's guard closes this. Until it lands, each slice greps its
  crate.
- **A mod replacing the `.ftl` must carry every key.** Per-mod string files merge through `Localizer::from_profile`
  (`sf_ui/src/mods.rs:132`), the ui.md route, which is not part of this step.
- **Live rule swaps mid-action:** the rules apply from the next action on, so an action never changes halfway.
- **Session overlap:** V1 and V11 touch `mw_exterior_bevy/src/level*` and V4 touches `mw_player_bevy`. Check `.sessions/`
  first.
